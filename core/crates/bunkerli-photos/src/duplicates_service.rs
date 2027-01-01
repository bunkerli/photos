//! The duplicates job for the open vault (`duplicates_service.dart`), registered with the
//! scheduler (which says when it runs, with the same checks as every background job), and one
//! [DuplicatesController] per library for the screens.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::duplicates::{DUPLICATES_JOB, DuplicateWork, DuplicatesController, ScanProgress};
use super::library_job::LibraryJob;
use super::model::LibraryRef;
use bunkerli_app::jobs::gate::PowerPolicy;
use bunkerli_app::jobs::{Callback, JobState, Listeners, Listening};
use bunkerli_app::settings::{JobSettings, LocalVaultSettings, SettingsFile};
use bunkerli_app::vault::VaultApp;

pub struct DuplicatesService {
    app: Arc<VaultApp>,
    local: Arc<SettingsFile<LocalVaultSettings>>,
    controllers: Mutex<HashMap<String, Arc<DuplicatesController>>>,
    job: Arc<LibraryJob>,
    listeners: Arc<Listeners>,
    _status: Listening,
    me: std::sync::Weak<DuplicatesService>,
    /// Merges that can still be undone, while the app runs.
    pub merges: crate::duplicate_merge::MergeUndos,
}

impl DuplicatesService {
    /// Registers the duplicates job with the vault's scheduler (before it is started).
    pub fn new(app: Arc<VaultApp>, local: Arc<SettingsFile<LocalVaultSettings>>, power: Arc<PowerPolicy>) -> Arc<DuplicatesService> {
        Arc::new_cyclic(|me: &std::sync::Weak<DuplicatesService>| {
            let controllers_of = me.clone();
            let work = Arc::new(DuplicateWork { controller_for: Arc::new(move |lib: &LibraryRef| controllers_of.upgrade().expect("the service outlives its job").controller_for(lib)) });
            let settings_of = local.clone();
            let settings: Arc<dyn Fn() -> JobSettings + Send + Sync> = Arc::new(move || settings_of.value().duplicates);
            let job = LibraryJob::new(app.clone(), work, settings, power);
            app.jobs.register(job.clone());
            let listeners = Listeners::new();
            let relay = listeners.clone();
            let status = app.jobs.listen(Arc::new(move || relay.notify()));
            let changed = me.clone();
            local.add_listener(move || {
                if let Some(me) = changed.upgrade() {
                    me.job.settings_changed();
                    me.listeners.notify();
                }
            });
            DuplicatesService { app, local, controllers: Mutex::new(HashMap::new()), job, listeners, _status: status, me: me.clone(), merges: Default::default() }
        })
    }

    pub fn listen(&self, f: Callback) -> Listening {
        self.listeners.add(f)
    }

    pub fn settings(&self) -> JobSettings {
        self.local.value().duplicates
    }

    pub fn enabled(&self) -> bool {
        self.settings().enabled
    }

    /// Why nothing runs by itself right now, or none if something may.
    pub fn blocked_reason(&self) -> Option<String> {
        if !self.enabled() {
            return Some("Off".into());
        }
        bunkerli_app::jobs::Job::gate(&*self.job).held_reason(false)
    }

    pub fn controller_for(&self, lib: &LibraryRef) -> Arc<DuplicatesController> {
        let me = self.me.clone();
        self.controllers
            .lock()
            .unwrap()
            .entry(lib.id.clone())
            .or_insert_with(|| DuplicatesController::new(self.app.clone(), lib.clone(), Arc::new(move || me.upgrade().is_some_and(|s| s.blocked_reason().is_none()))))
            .clone()
    }

    pub fn running(&self) -> bool {
        self.app.jobs.status_of(DUPLICATES_JOB).state == JobState::Running
    }

    /// Whether the job runs now because of Run now.
    pub fn forced(&self) -> bool {
        self.app.jobs.is_forced(DUPLICATES_JOB)
    }

    /// Why the job is waiting rather than running, or how its last run ended.
    pub fn held_reason(&self) -> Option<String> {
        let status = self.app.jobs.status_of(DUPLICATES_JOB);
        match status.state {
            JobState::Waiting => status.note,
            JobState::Failed => Some(format!("The last run stopped: {}", status.note.unwrap_or_default())),
            _ => None,
        }
    }

    pub fn progress_for(&self, controller: &Arc<DuplicatesController>) -> Option<ScanProgress> {
        controller.scan_progress()
    }

    /// Looks at what the scheduler has to do now (the screen was opened).
    pub fn poke(&self) {
        self.app.jobs.poke();
    }

    pub fn run_now(&self) {
        self.app.jobs.run_now(DUPLICATES_JOB);
    }

    pub fn stop(&self) {
        self.app.jobs.stop(DUPLICATES_JOB);
    }

    pub fn dispose(&self) {
        self.app.jobs.unregister(DUPLICATES_JOB);
        for controller in self.controllers.lock().unwrap().values() {
            controller.dispose();
        }
    }
}
