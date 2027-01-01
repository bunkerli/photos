//! The people feature for the open vault (`people_service.dart`): the face recognition job
//! (registered with the vault's scheduler, which says when it runs: never unless turned on, by
//! default only while plugged in and not in Low Power Mode) and one [PeopleController] per
//! library for the screens.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::importer::FaceImportHook;
use super::library_job::LibraryJob;
use super::model::LibraryRef;
use super::people::{FACES_JOB, FaceAnalysis, FaceAnalyzer, FaceRecognitionWork, PeopleController, ScanProgress};
use bunkerli_app::jobs::gate::PowerPolicy;
use bunkerli_app::jobs::{Callback, JobState, Listeners, Listening};
use bunkerli_app::settings::JobSettings;
use bunkerli_app::synced_settings::SyncedSettings;
use bunkerli_app::vault::VaultApp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeopleState {
    Off,
    Waiting,
    Scanning,
    Idle,
}

/// The analyzer the platform hands over once it has started: until then nothing can be analysed.
#[derive(Default)]
pub struct AnalyzerSlot(Mutex<Option<Arc<dyn FaceAnalyzer>>>);

impl AnalyzerSlot {
    pub fn set(&self, analyzer: Arc<dyn FaceAnalyzer>) {
        *self.0.lock().unwrap() = Some(analyzer);
    }

    fn get(&self) -> Option<Arc<dyn FaceAnalyzer>> {
        self.0.lock().unwrap().clone()
    }
}

impl FaceAnalyzer for AnalyzerSlot {
    fn model(&self) -> Option<String> {
        self.get()?.model()
    }

    fn analyze(&self, path: Option<String>, bytes: Option<Vec<u8>>, max_side: u32) -> Option<FaceAnalysis> {
        self.get()?.analyze(path, bytes, max_side)
    }
}

pub struct PeopleService {
    app: Arc<VaultApp>,
    synced: Arc<SyncedSettings>,
    pub analyzer: Arc<AnalyzerSlot>,
    controllers: Mutex<HashMap<String, Arc<PeopleController>>>,
    active: Arc<Mutex<Option<Arc<PeopleController>>>>,
    reanalyse: Arc<AtomicBool>,
    job: Arc<LibraryJob>,
    was_enabled: AtomicBool,
    listeners: Arc<Listeners>,
    _watching: Mutex<Vec<Listening>>,
    me: std::sync::Weak<PeopleService>,
}

impl PeopleService {
    /// Registers the face recognition job with the vault's scheduler (before it is started).
    pub fn new(app: Arc<VaultApp>, synced: Arc<SyncedSettings>, power: Arc<PowerPolicy>) -> Arc<PeopleService> {
        Arc::new_cyclic(|me: &std::sync::Weak<PeopleService>| {
            let analyzer = Arc::new(AnalyzerSlot::default());
            let active: Arc<Mutex<Option<Arc<PeopleController>>>> = Arc::new(Mutex::new(None));
            let reanalyse = Arc::new(AtomicBool::new(false));
            let controllers_of = me.clone();
            let notify_of = me.clone();
            let active_slot = active.clone();
            let take = reanalyse.clone();
            let work = Arc::new(FaceRecognitionWork {
                controller_for: Arc::new(move |lib: &LibraryRef| controllers_of.upgrade().expect("the service outlives its job").controller_for(lib)),
                analyzer: analyzer.clone(),
                take_reanalyse: Arc::new(move || take.swap(false, Ordering::SeqCst)),
                on_active: Arc::new(move |controller: Option<Arc<PeopleController>>| {
                    *active_slot.lock().unwrap() = controller.clone();
                    if let Some(me) = notify_of.upgrade() {
                        let mut watching = me._watching.lock().unwrap();
                        watching.truncate(1);
                        if let Some(controller) = controller {
                            let relay = me.listeners.clone();
                            watching.push(controller.listen(Arc::new(move || relay.notify())));
                        }
                        drop(watching);
                        me.listeners.notify();
                    }
                }),
            });
            let settings_of = synced.clone();
            let settings: Arc<dyn Fn() -> JobSettings + Send + Sync> = Arc::new(move || settings_of.settings.value().people_settings());
            let job = LibraryJob::new(app.clone(), work, settings, power);
            app.jobs.register(job.clone());
            let listeners = Listeners::new();
            let relay = listeners.clone();
            let status = app.jobs.listen(Arc::new(move || relay.notify()));
            let changed = me.clone();
            synced.settings.add_listener(move || {
                if let Some(me) = changed.upgrade() {
                    me.preferences_changed();
                }
            });
            let enabled = synced.settings.value().people_settings().enabled;
            PeopleService {
                app,
                synced,
                analyzer,
                controllers: Mutex::new(HashMap::new()),
                active,
                reanalyse,
                job,
                was_enabled: AtomicBool::new(enabled),
                listeners,
                _watching: Mutex::new(vec![status]),
                me: me.clone(),
            }
        })
    }

    pub fn listen(&self, f: Callback) -> Listening {
        self.listeners.add(f)
    }

    pub fn settings(&self) -> JobSettings {
        self.synced.settings.value().people_settings()
    }

    pub fn enabled(&self) -> bool {
        self.settings().enabled
    }

    pub fn controller_for(&self, lib: &LibraryRef) -> Arc<PeopleController> {
        self.controllers.lock().unwrap().entry(lib.id.clone()).or_insert_with(|| PeopleController::new(self.app.clone(), self.synced.clone(), lib.clone())).clone()
    }

    pub fn state(&self) -> PeopleState {
        if !self.enabled() {
            return PeopleState::Off;
        }
        match self.app.jobs.status_of(FACES_JOB).state {
            JobState::Running => PeopleState::Scanning,
            JobState::Waiting => PeopleState::Waiting,
            _ => PeopleState::Idle,
        }
    }

    pub fn note(&self) -> Option<String> {
        let status = self.app.jobs.status_of(FACES_JOB);
        match status.state {
            JobState::Waiting => status.note,
            JobState::Failed => Some(format!("The last run stopped: {}", status.note.unwrap_or_default())),
            _ => None,
        }
    }

    /// Why nothing runs by itself right now, or none if something may.
    pub fn blocked_reason(&self) -> Option<String> {
        if !self.enabled() {
            return Some("Off".into());
        }
        bunkerli_app::jobs::Job::gate(&*self.job).held_reason(false)
    }

    /// One line for the screens.
    pub fn status_line(&self) -> String {
        match self.state() {
            PeopleState::Off => "Off".into(),
            PeopleState::Waiting => self.note().unwrap_or_else(|| "Waiting".into()),
            PeopleState::Scanning => "Looking for faces…".into(),
            PeopleState::Idle => self.note().unwrap_or_else(|| "Up to date".into()),
        }
    }

    /// How far the scan has got, when the library being worked on is `controller`'s own.
    pub fn progress_for(&self, controller: &Arc<PeopleController>) -> Option<ScanProgress> {
        let active = self.active.lock().unwrap().clone()?;
        Arc::ptr_eq(&active, controller).then(|| controller.scan_progress()).flatten()
    }

    /// Whether the job runs now because of Run now.
    pub fn forced(&self) -> bool {
        self.app.jobs.is_forced(FACES_JOB)
    }

    pub fn running(&self) -> bool {
        self.app.jobs.status_of(FACES_JOB).state == JobState::Running
    }

    /// Why the job is waiting rather than running, or how its last run ended (`JobView.heldReason`).
    pub fn held_reason(&self) -> Option<String> {
        self.note()
    }

    pub fn poke(&self) {
        self.app.jobs.poke();
    }

    /// Stops the scan in progress between photos; what it has found so far is kept.
    pub fn stop(&self) {
        self.app.jobs.stop(FACES_JOB);
    }

    /// Scans now whatever the power state says, until that pass is done.
    pub fn run_now(&self) {
        self.app.jobs.run_now(FACES_JOB);
    }

    /// Analyses every photo again with the chosen model.
    pub fn reanalyse(&self) {
        self.reanalyse.store(true, Ordering::SeqCst);
        self.run_now();
    }

    /// Turns the feature on or off. Turning it off also forgets what this device cached; the
    /// vault's files stay, so turning it on again picks them up. Slow: call off the main thread.
    pub fn set_enabled(&self, on: bool) -> Result<(), String> {
        self.synced.update(|s, stamp| bunkerli_app::synced_settings::SyncedVaultSettings { people_enabled: Some(stamp.of(on)), ..s.clone() }).map_err(|e| e.to_string())
    }

    pub fn set_background(&self, on: bool) -> Result<(), String> {
        self.synced.update(|s, stamp| bunkerli_app::synced_settings::SyncedVaultSettings { people_background: Some(stamp.of(on)), ..s.clone() }).map_err(|e| e.to_string())
    }

    pub fn set_only_while_charging(&self, on: bool) -> Result<(), String> {
        self.synced.update(|s, stamp| bunkerli_app::synced_settings::SyncedVaultSettings { people_only_while_charging: Some(stamp.of(on)), ..s.clone() }).map_err(|e| e.to_string())
    }

    fn preferences_changed(&self) {
        let now = self.enabled();
        if self.was_enabled.swap(now, Ordering::SeqCst) && !now {
            let controllers: Vec<Arc<PeopleController>> = self.controllers.lock().unwrap().values().cloned().collect();
            for controller in controllers {
                controller.pause();
                controller.clear_local();
            }
            self.app.jobs.store.forget(FACES_JOB, None);
        }
        self.job.settings_changed();
        self.listeners.notify();
    }

    pub fn dispose(&self) {
        self.app.jobs.unregister(FACES_JOB);
        for controller in self.controllers.lock().unwrap().values() {
            controller.dispose();
        }
    }
}

impl FaceImportHook for PeopleService {
    fn detect_for_import(&self, source_path: &str) -> Option<Vec<u8>> {
        if !self.enabled() || self.blocked_reason().is_some() {
            return None;
        }
        let analysis = self.analyzer.analyze(Some(source_path.into()), None, 1600)?;
        Some(analysis.face_file("original").encode_bytes())
    }
}

/// The import hook, handed to the libraries before the service exists.
#[derive(Default)]
pub struct FaceHookSlot(pub Mutex<Option<std::sync::Weak<PeopleService>>>);

impl FaceImportHook for FaceHookSlot {
    fn detect_for_import(&self, source_path: &str) -> Option<Vec<u8>> {
        let service = self.0.lock().unwrap().as_ref()?.upgrade()?;
        service.detect_for_import(source_path)
    }
}

impl PeopleService {
    /// The handle the import hook reaches this service by.
    pub fn weak(&self) -> std::sync::Weak<PeopleService> {
        self.me.clone()
    }
}
