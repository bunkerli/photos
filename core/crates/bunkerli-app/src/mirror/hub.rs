use std::sync::{Arc, Mutex, Weak};

use bunkerli_core::error::Error;

use super::destination::MirrorDestination;
use super::job::{MirrorSyncJob, MIRROR_JOB};
use super::MirrorScope;
use bunkerli_core::mirror::target::MirrorTarget;
use crate::jobs::gate::{NetworkPolicy, PowerPolicy};
use crate::settings::SettingsFile;
use crate::vault::{device_id, VaultApp};
use super::service::{test_destination, MirrorEnv, MirrorError, MirrorService, OpenTarget};
use crate::jobs::{Listeners, Listening};

/// The account's mirrors: as many second stores as the user wants, each kept up to date by its own
/// [MirrorService]. The settings of each are a sealed document on the server, so every device that
/// can open the vault has the same set.
pub struct MirrorHub {
    env: Arc<MirrorEnv>,
    mirrors: Mutex<Vec<Arc<MirrorService>>>,
    listeners: Arc<Listeners>,
    watches: Mutex<Vec<(String, Listening)>>,
    started: Mutex<bool>,
    refreshing: tokio::sync::Mutex<()>,
}

impl MirrorHub {
    /// The mirrors of the vault `app` has open, with their job registered to its scheduler. Call
    /// `start` once the app is ready for it.
    pub fn open(app: &Arc<VaultApp>, settings: Arc<SettingsFile<LocalDeviceSettings>>, scope: MirrorScope) -> Arc<MirrorHub> {
        Self::open_with(app, settings, scope, Arc::new(|s3| Ok(Arc::new(bunkerli_core::mirror::s3::S3Target::new(s3.clone())?) as Arc<dyn MirrorTarget>)))
    }

    /// [open](Self::open) with the stores opened by `open_target` (a stand-in in tests).
    pub fn open_with(app: &Arc<VaultApp>, settings: Arc<SettingsFile<LocalDeviceSettings>>, scope: MirrorScope, open_target: OpenTarget) -> Arc<MirrorHub> {
        let hub = Arc::new_cyclic(|me: &Weak<MirrorHub>| {
            let (ops, jobs, reload) = (app.ops.clone(), Arc::downgrade(&app.jobs), me.clone());
            let env = Arc::new(MirrorEnv {
                session: app.session.clone(),
                settings,
                power: PowerPolicy::instance(),
                network: NetworkPolicy::instance(),
                directory: app.session.dir.clone(),
                holder: device_id(&app.session.dir),
                scope,
                confirmed_root: Arc::new(move || ops.queue_confirmed().ok().flatten()),
                request_run: Arc::new(move |force| {
                    if let Some(jobs) = jobs.upgrade() {
                        if force { jobs.run_now(MIRROR_JOB) } else { jobs.poke() }
                    }
                }),
                open_target,
                reload_all: Arc::new(move || {
                    let hub = reload.upgrade();
                    Box::pin(async move {
                        if let Some(hub) = hub {
                            hub.refresh().await;
                        }
                    })
                }),
            });
            MirrorHub { env, mirrors: Mutex::new(Vec::new()), listeners: Listeners::new(), watches: Mutex::new(Vec::new()), started: Mutex::new(false), refreshing: tokio::sync::Mutex::new(()) }
        });
        app.jobs.register(MirrorSyncJob::new(hub.clone(), app.jobs.store.clone()));
        hub
    }

    pub fn env(&self) -> &Arc<MirrorEnv> {
        &self.env
    }

    pub fn listen(&self, f: crate::jobs::Callback) -> Listening {
        self.listeners.add(f)
    }

    pub fn mirrors(&self) -> Vec<Arc<MirrorService>> {
        self.mirrors.lock().unwrap().clone()
    }

    pub fn by_slot(&self, slot: &str) -> Option<Arc<MirrorService>> {
        self.mirrors.lock().unwrap().iter().find(|m| m.slot == slot).cloned()
    }

    pub fn is_running(&self) -> bool {
        self.mirrors().iter().any(|m| m.is_running())
    }

    /// Whether another mirror is already at `candidate`'s store (a second one would only repeat it).
    pub fn holds(&self, candidate: &MirrorDestination, except: Option<&str>) -> bool {
        self.mirrors().iter().any(|m| Some(m.slot.as_str()) != except && m.destination().is_some_and(|d| d.identity() == candidate.identity()))
    }

    fn create(self: &Arc<Self>, slot: &str) -> Arc<MirrorService> {
        let service = MirrorService::new(slot, self.env.clone());
        let hub = Arc::downgrade(self);
        let watch = service.listen(Arc::new(move || {
            if let Some(hub) = hub.upgrade() {
                hub.listeners.notify();
            }
        }));
        self.watches.lock().unwrap().push((slot.into(), watch));
        self.mirrors.lock().unwrap().push(service.clone());
        service
    }

    fn drop_service(&self, service: &Arc<MirrorService>) {
        self.mirrors.lock().unwrap().retain(|m| !Arc::ptr_eq(m, service));
        self.watches.lock().unwrap().retain(|(slot, _)| *slot != service.slot);
        service.dispose();
    }

    /// Proves the endpoint, bucket and keys of `candidate` work by reading its newest head and
    /// writing a small probe object. Returns how many versions it already holds.
    pub async fn test(&self, candidate: &MirrorDestination) -> Result<u64, Error> {
        test_destination(&self.env, candidate).await
    }

    /// Reads what this device remembers of each mirror, then asks the server which there are.
    pub async fn start(self: &Arc<Self>) {
        {
            let mut started = self.started.lock().unwrap();
            if *started {
                return;
            }
            *started = true;
        }
        if let Ok(entries) = std::fs::read_dir(&self.env.directory) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let Some(slot) = name.strip_prefix("mirror-").and_then(|n| n.strip_suffix(".json")) else { continue };
                if slot.is_empty() || slot.len() > 64 || !slot.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') || self.by_slot(slot).is_some() {
                    continue;
                }
                self.create(slot).start().await;
            }
        }
        self.refresh().await;
        (self.env.request_run)(false);
    }

    /// Fetches the mirrors' settings from the server: new ones appear, changed ones are taken, and
    /// ones removed elsewhere are forgotten here. Keeps what the device has when the server cannot
    /// be reached.
    pub async fn refresh(self: &Arc<Self>) {
        let _one_at_a_time = self.refreshing.lock().await;
        let records = match self.env.session.client.get_mirror_configs().await {
            Ok(records) => records,
            Err(bunkerli_client::ApiError::Network(_)) => return,
            Err(e) => {
                log::warn!("could not read the mirror settings: {e}");
                return;
            }
        };
        let gone: Vec<_> = self.mirrors().into_iter().filter(|m| !records.iter().any(|r| r.slot == m.slot)).collect();
        for service in gone {
            self.drop_service(&service);
            service.forget().await;
        }
        for record in &records {
            let service = match self.by_slot(&record.slot) {
                Some(service) => service,
                None => {
                    let service = self.create(&record.slot);
                    service.start().await;
                    service
                }
            };
            service.apply(record).await;
        }
        self.listeners.notify();
    }

    /// Adds a mirror at `destination` for every device and starts on it.
    pub async fn add(self: &Arc<Self>, destination: MirrorDestination) -> Result<Arc<MirrorService>, MirrorError> {
        let service = self.create(&new_slot());
        service.start().await;
        let was_on = self.env.settings.value().mirror_from_device;
        let _ = self.env.settings.update(|s| LocalDeviceSettings { mirror_from_device: true, ..s.clone() });
        if let Err(e) = service.save_destination(destination).await {
            self.drop_service(&service);
            if !was_on {
                let _ = self.env.settings.update(|s| LocalDeviceSettings { mirror_from_device: false, ..s.clone() });
            }
            return Err(e);
        }
        self.listeners.notify();
        Ok(service)
    }

    /// Forgets `service` for every device. What is already in its store stays there.
    pub async fn remove(&self, service: &Arc<MirrorService>) -> Result<(), MirrorError> {
        service.remove().await?;
        self.drop_service(service);
        self.listeners.notify();
        Ok(())
    }

    pub fn stop_all(&self, reason: &str) {
        for mirror in self.mirrors() {
            mirror.stop(reason);
        }
    }

    /// "Mirror now": the scheduler runs the mirror job at once, whatever the power state says.
    pub fn run_now(&self) {
        (self.env.request_run)(true);
    }

    /// The password or the recovery phrase changed: has this device's mirrors run, though no commit
    /// was made, so they hold the keys the new one opens.
    pub fn account_keys_changed(&self, jobs: &crate::jobs::store::JobStore) {
        for mirror in self.mirrors().into_iter().filter(|m| m.takes_part()) {
            jobs.finished(MIRROR_JOB, &mirror.slot, None, 0);
        }
        (self.env.request_run)(false);
    }

    pub fn dispose(&self) {
        for mirror in self.mirrors() {
            mirror.dispose();
        }
    }
}

use crate::settings::LocalDeviceSettings;

fn new_slot() -> String {
    let mut bytes = [0u8; 6];
    bunkerli_crypto::rng::fill(&mut bytes);
    hex::encode(bytes)
}
