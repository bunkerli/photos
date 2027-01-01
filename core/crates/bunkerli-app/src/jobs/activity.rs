//! What Sync > Activity lists (`sync_activity.dart`'s registry, as far as the jobs use it): one
//! row per piece of background work, queued, running, failed or just done.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{Callback, Listeners, Listening, ProgressFn};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityKind {
    Job,
    Projection,
    Import,
    /// This device sending its changes to the server.
    SyncUpload,
    /// This device applying changes other devices made.
    SyncDownload,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityState {
    Queued,
    Running,
    Failed,
    Done,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ActivityProgress {
    None,
    Indeterminate,
    Count { done: u64, total: u64, unit: String },
}

impl ActivityProgress {
    pub fn fraction(&self) -> Option<f64> {
        match self {
            ActivityProgress::Count { done, total, .. } if *total > 0 => Some((*done as f64 / *total as f64).clamp(0.0, 1.0)),
            _ => None,
        }
    }
}

/// One row as the screens read it.
#[derive(Clone, Debug, PartialEq)]
pub struct ActivityRow {
    pub id: String,
    pub kind: ActivityKind,
    pub description: String,
    pub state: ActivityState,
    pub waiting_for: Option<String>,
    pub error: Option<String>,
    pub progress: ActivityProgress,
    pub can_run_now: bool,
    pub can_stop: bool,
}

/// One row: how to describe it and what it is doing now, plus Run now and Stop for a job's.
pub struct Activity {
    pub id: String,
    pub kind: ActivityKind,
    pub describe: Arc<dyn Fn() -> String + Send + Sync>,
    pub state: ActivityState,
    pub waiting_for: Option<String>,
    pub error: Option<String>,
    pub progress: Option<ProgressFn>,
    pub run_now: Option<Callback>,
    pub stop: Option<Callback>,
}

impl Activity {
    fn row(&self) -> ActivityRow {
        ActivityRow {
            id: self.id.clone(),
            kind: self.kind,
            description: (self.describe)(),
            state: self.state,
            waiting_for: self.waiting_for.clone(),
            error: self.error.clone(),
            progress: match (&self.progress, self.state) {
                (Some(p), ActivityState::Running) => p(),
                (None, ActivityState::Running) => ActivityProgress::Indeterminate,
                _ => ActivityProgress::None,
            },
            can_run_now: self.run_now.is_some(),
            can_stop: self.stop.is_some(),
        }
    }
}

/// The rows, in the order they were added. A row removed as done stays a moment ([linger]).
pub struct ActivityRegistry {
    items: Mutex<Vec<Activity>>,
    listeners: Arc<Listeners>,
    linger: Duration,
}

impl ActivityRegistry {
    pub fn new() -> Arc<ActivityRegistry> {
        Arc::new(ActivityRegistry { items: Mutex::new(Vec::new()), listeners: Listeners::new(), linger: Duration::from_secs(3) })
    }

    pub fn listen(&self, f: Callback) -> Listening {
        self.listeners.add(f)
    }

    pub fn all(&self) -> Vec<ActivityRow> {
        self.items.lock().unwrap().iter().map(Activity::row).collect()
    }

    pub fn by_id(&self, id: &str) -> Option<ActivityRow> {
        self.items.lock().unwrap().iter().find(|a| a.id == id).map(Activity::row)
    }

    pub fn state_of(&self, id: &str) -> Option<ActivityState> {
        self.items.lock().unwrap().iter().find(|a| a.id == id).map(|a| a.state)
    }

    pub fn any_running(&self, kind: ActivityKind) -> bool {
        self.items.lock().unwrap().iter().any(|a| a.kind == kind && a.state == ActivityState::Running)
    }

    /// Runs the job behind row `id` now (its Run now / Try again button).
    pub fn run_now(&self, id: &str) {
        let call = self.items.lock().unwrap().iter().find(|a| a.id == id).and_then(|a| a.run_now.clone());
        if let Some(call) = call {
            call();
        }
    }

    /// Stops the work behind row `id`.
    pub fn stop(&self, id: &str) {
        let call = self.items.lock().unwrap().iter().find(|a| a.id == id).and_then(|a| a.stop.clone());
        if let Some(call) = call {
            call();
        }
    }

    /// Adds `activity`, replacing one with its id.
    pub fn add(&self, activity: Activity) {
        {
            let mut items = self.items.lock().unwrap();
            match items.iter_mut().find(|a| a.id == activity.id) {
                Some(existing) => *existing = activity,
                None => items.push(activity),
            }
        }
        self.listeners.notify();
    }

    /// Changes the row `id`, if there is one.
    pub fn update(&self, id: &str, change: impl FnOnce(&mut Activity)) {
        {
            let mut items = self.items.lock().unwrap();
            let Some(activity) = items.iter_mut().find(|a| a.id == id) else { return };
            change(activity);
        }
        self.listeners.notify();
    }

    /// A running row's progress moved: tells listeners to read the rows again.
    pub fn progressed(&self) {
        self.listeners.notify();
    }

    /// Takes the row away; with `done` it shows as done for a moment first.
    pub fn remove(self: &Arc<Self>, id: &str, done: bool) {
        if !done {
            self.items.lock().unwrap().retain(|a| a.id != id);
            self.listeners.notify();
            return;
        }
        self.update(id, |a| {
            a.state = ActivityState::Done;
            a.waiting_for = None;
            a.progress = None;
        });
        let (me, id) = (Arc::downgrade(self), id.to_string());
        let linger = self.linger;
        let remove = async move {
            tokio::time::sleep(linger).await;
            if let Some(me) = me.upgrade() {
                let removed = {
                    let mut items = me.items.lock().unwrap();
                    let before = items.len();
                    items.retain(|a| !(a.id == id && a.state == ActivityState::Done));
                    items.len() != before
                };
                if removed {
                    me.listeners.notify();
                }
            }
        };
        match tokio::runtime::Handle::try_current() {
            Ok(handle) => {
                handle.spawn(remove);
            }
            Err(_) => {
                bunkerli_core::blobs::runtime().spawn(remove);
            }
        }
    }
}
