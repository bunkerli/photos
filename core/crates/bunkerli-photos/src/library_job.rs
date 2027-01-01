//! A job that works through each photo library on its own (`library_job.dart`): finding people,
//! finding duplicates.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};

use super::duplicate_check::discover_libraries;
use super::library::PhotoLibrary;
use super::model::LibraryRef;
use bunkerli_app::jobs::coordination::JobCoordination;
use bunkerli_app::jobs::gate::{AllGates, JobGate, PowerGate, PowerPolicy, SettingGate};
use bunkerli_app::jobs::{ActivityProgress, BoxFuture, CancelToken, Heads, Job, JobRun, ProgressFn, WorkUnit};
use bunkerli_app::settings::JobSettings;
use bunkerli_app::vault::VaultApp;

/// What one library job does with a library; [LibraryJob] decides which libraries are behind.
pub trait LibraryWork: Send + Sync {
    fn name(&self) -> String;

    /// What it is doing for `unit` ("Looking for faces in Main library").
    fn describe(&self, unit: &WorkUnit) -> String;

    /// Changes when the derived output contract changes (a different face model). It is part of
    /// the shared completion revision, so completion from another device is only adopted for
    /// compatible output.
    fn coordination_version(&self) -> String {
        "1".into()
    }

    /// How far the scan of `lib` has got, read while it runs.
    fn scan_progress(&self, _lib: &LibraryRef) -> ActivityProgress {
        ActivityProgress::Indeterminate
    }

    /// Reads the derived output and returns the work still missing for `library`. Inline imports
    /// can make this zero even though the photo index changed. None when it cannot tell cheaply.
    fn coverage_backlog<'a>(&'a self, _lib: &'a LibraryRef, _library: &'a Arc<PhotoLibrary>, _cancel: &'a Arc<CancelToken>) -> BoxFuture<'a, Result<Option<i64>, String>> {
        Box::pin(async { Ok(None) })
    }

    /// Libraries to scan besides the ones whose photo index moved, given the local head `local`
    /// and the units already chosen (search also follows the thumbnails, which live outside the
    /// index).
    fn more_units<'a>(&'a self, _local: &'a str, _units: &'a [WorkUnit]) -> BoxFuture<'a, Result<Vec<WorkUnit>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    /// Another device finished `units` for this revision: take up what it made.
    fn adopted<'a>(&'a self, _units: &'a [WorkUnit]) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }

    /// Works through one library, its photos loaded; stops between photos when the run says so.
    fn scan<'a>(&'a self, lib: &'a LibraryRef, library: &'a Arc<PhotoLibrary>, run: JobRun) -> BoxFuture<'a, Result<(), String>>;
}

/// A library is behind when its photo index in the local head is not the one its last complete
/// pass worked from. The photo index holds what photos there are and nothing the jobs write, so a
/// job's own results never make it look behind, and nor does pushing pending changes later (the
/// confirmed head moves, the local head's index does not). A pass that was stopped records
/// nothing, so the library is still behind.
///
/// Held while the job is switched off, in Low Power Mode, and on battery when
/// `only_while_charging` is on; started only while this device is not sending changes.
pub struct LibraryJob {
    app: Arc<VaultApp>,
    work: Arc<dyn LibraryWork>,
    settings: Arc<dyn Fn() -> JobSettings + Send + Sync>,
    setting_gate: Arc<SettingGate>,
    gate: Arc<AllGates>,
    seen: Mutex<HashMap<String, String>>,
}

impl LibraryJob {
    pub fn new(app: Arc<VaultApp>, work: Arc<dyn LibraryWork>, settings: Arc<dyn Fn() -> JobSettings + Send + Sync>, power: Arc<PowerPolicy>) -> Arc<LibraryJob> {
        let enabled = settings.clone();
        let setting_gate = SettingGate::new(Arc::new(move || enabled().enabled));
        let charger = settings.clone();
        let power_gate = PowerGate::new(power, Arc::new(move || charger().only_while_charging));
        let gate = Arc::new(AllGates(vec![setting_gate.clone() as Arc<dyn JobGate>, power_gate]));
        Arc::new(LibraryJob { app, work, settings, setting_gate, gate, seen: Mutex::new(HashMap::new()) })
    }

    /// The job's switches moved: tells the scheduler to look again.
    pub fn settings_changed(&self) {
        self.setting_gate.notify_changed();
    }

    fn done_at(&self, unit: &str) -> Option<String> {
        self.seen.lock().unwrap().get(unit).cloned()
    }

    async fn run_unit(&self, run: &JobRun, unit: &WorkUnit, lib: &LibraryRef) -> Result<(), String> {
        let name = self.work.name();
        let store = self.app.jobs.store.clone();
        let library = PhotoLibrary::new(self.app.clone(), lib.clone());
        let mut completed = false;
        let mut interrupted = false;
        let progress: ProgressFn = {
            let (work, lib) = (self.work.clone(), lib.clone());
            Arc::new(move || work.scan_progress(&lib))
        };
        (run.start_unit)(unit, Some(progress));
        let result = async {
            let loading = library.clone();
            tokio::task::spawn_blocking(move || loading.reload()).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
            if !run.should_continue() || !library.loaded() {
                return Ok(());
            }
            let backlog = self.work.coverage_backlog(lib, &library, &run.cancel).await?;
            if backlog == Some(0) && run.should_continue() {
                store.finished(&name, &unit.id, self.done_at(&unit.id), 0);
                completed = true;
                return Ok(());
            }
            let snapshot = CancelToken::new();
            let stop = snapshot.clone();
            let hook = run.cancel.on_cancel(move || stop.cancel());
            let watching = watch_photo_inputs(&self.app, lib, snapshot.clone()).await;
            let scan_run = {
                let (outer, inner) = (run.should_continue.clone(), snapshot.clone());
                JobRun { cancel: snapshot.clone(), should_continue: Arc::new(move || outer() && !inner.is_cancelled()), ..run.clone() }
            };
            let scanned = self.work.scan(lib, &library, scan_run.clone()).await;
            interrupted = snapshot.is_cancelled();
            drop(watching);
            run.cancel.remove_on_cancel(hook);
            if let Err(e) = scanned {
                if !interrupted {
                    return Err(e);
                }
            }
            if scan_run.should_continue() {
                store.finished(&name, &unit.id, self.done_at(&unit.id), 0);
                completed = true;
            }
            Ok(())
        }
        .await;
        library.dispose();
        if completed || interrupted || !run.should_continue() {
            (run.finish_unit)(unit);
        }
        result
    }
}

/// Cancels `token` when the photos of `lib` change under a scan: the original files at its root
/// or the photo index (not the indexes the jobs write).
async fn watch_photo_inputs(app: &Arc<VaultApp>, lib: &LibraryRef, token: Arc<CancelToken>) -> bunkerli_store::Subscription {
    let fingerprint = {
        let (app, lib) = (app.clone(), lib.clone());
        move || -> Option<String> {
            let root = app.local_root().ok()??;
            let index = super::library::futures_block(app.cx.engine.lookup(&root, &lib.index())).ok().flatten();
            let listing = super::library::futures_block(app.listing_for(&lib.root)).ok()?;
            let mut files: Vec<String> = listing.iter().filter(|i| !i.is_dir && !i.name.starts_with('.')).map(|i| format!("{}={}", i.name, i.hash.clone().unwrap_or_default())).collect();
            files.sort();
            Some(format!("{}|{}", index.and_then(|v| v["hash"].as_str().map(String::from)).unwrap_or_default(), files.join("/")))
        }
    };
    let first = fingerprint.clone();
    let start = tokio::task::spawn_blocking(move || first()).await.ok().flatten();
    let deps = vec![bunkerli_store::Dep::Head { root: "vault".into() }];
    app.store.subscribe(deps, move || {
        if token.is_cancelled() {
            return;
        }
        let (fingerprint, start, token) = (fingerprint.clone(), start.clone(), token.clone());
        std::thread::spawn(move || {
            if fingerprint() != start {
                token.cancel();
            }
        });
    })
}

impl Job for LibraryJob {
    fn name(&self) -> String {
        self.work.name()
    }

    fn wants_background(&self) -> bool {
        let settings = (self.settings)();
        settings.enabled && settings.background
    }

    fn gate(&self) -> Arc<dyn JobGate> {
        self.gate.clone()
    }

    fn start_gate(&self) -> Option<Arc<dyn JobGate>> {
        Some(self.app.sync_idle.clone())
    }

    fn describe(&self, unit: &WorkUnit) -> String {
        self.work.describe(unit)
    }

    fn quiet_for_small_changes(&self) -> bool {
        true
    }

    fn enriched_inline(&self) -> bool {
        true
    }

    fn needs_run<'a>(&'a self, heads: &'a Heads, forced: bool) -> BoxFuture<'a, Result<Vec<WorkUnit>, String>> {
        Box::pin(async move {
            let Some(local) = &heads.local else { return Ok(Vec::new()) };
            if !(self.settings)().enabled {
                return Ok(Vec::new());
            }
            let name = self.work.name();
            let mut units = Vec::new();
            for lib in discover_libraries(&self.app).await.map_err(|e| e.to_string())? {
                let index = self.app.cx.engine.lookup(local, &lib.index()).await.map_err(|e| e.to_string())?;
                let Some(hash) = index.and_then(|v| v["hash"].as_str().map(String::from)) else { continue };
                self.seen.lock().unwrap().insert(lib.id.clone(), hash.clone());
                if forced || Some(&hash) != self.app.jobs.store.of(&name, &lib.id).done_at.as_ref() {
                    units.push(WorkUnit::new(lib.id.clone(), lib.name.clone()));
                }
            }
            let more = self.work.more_units(local, &units).await?;
            units.extend(more);
            Ok(units)
        })
    }

    fn coordination_for<'a>(&'a self, _heads: &'a Heads, units: &'a [WorkUnit]) -> BoxFuture<'a, Option<JobCoordination>> {
        Box::pin(async move {
            if units.is_empty() {
                return None;
            }
            let mut inputs: Vec<String> = units.iter().map(|u| self.done_at(&u.id).unwrap_or_default()).collect();
            inputs.sort();
            let revision = hex::encode(Sha256::digest(format!("{}|{}", self.work.coordination_version(), inputs.join("|")).as_bytes()));
            Some(JobCoordination::new(format!("{}-v1", self.work.name()), revision))
        })
    }

    fn adopt_remote_completion<'a>(&'a self, _heads: &'a Heads, units: &'a [WorkUnit]) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            for unit in units {
                self.app.jobs.store.finished(&self.work.name(), &unit.id, self.done_at(&unit.id), 0);
            }
            self.work.adopted(units).await;
        })
    }

    fn before_coordinated_complete<'a>(&'a self, run: JobRun) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move { if self.app.wait_for_sync_settled(&run.cancel).await { Ok(()) } else { Err(bunkerli_app::jobs::STORAGE_FULL.to_string()) } })
    }

    fn run<'a>(&'a self, run: JobRun, units: Vec<WorkUnit>) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let libraries: HashMap<String, LibraryRef> = discover_libraries(&self.app).await.map_err(|e| e.to_string())?.into_iter().map(|l| (l.id.clone(), l)).collect();
            for unit in &units {
                if !run.should_continue() {
                    break;
                }
                let Some(lib) = libraries.get(&unit.id) else { continue };
                self.run_unit(&run, unit, lib).await?;
            }
            Ok(())
        })
    }
}
