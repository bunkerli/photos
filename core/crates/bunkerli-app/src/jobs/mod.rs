//! Heavier background work nobody is waiting for (`services/jobs/`): finding people, finding
//! duplicates, indexing history. A [scheduler::JobScheduler] decides when each [Job] runs, one at
//! a time; [gate]s say whether one may run now; a [store::JobStore] remembers what each finished;
//! [coordination] keeps two devices from doing the same pass; [activity] is what Sync > Activity
//! lists.

pub mod activity;
pub mod coordination;
pub mod gate;
pub mod scheduler;
pub mod store;

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use bunkerli_core::vault::Op;

pub use activity::ActivityProgress;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A job's error when what it made cannot reach the server because the account's storage is full.
pub const STORAGE_FULL: &str = "Vault full";

/// Whether a job's error says the account's storage is full: its own [STORAGE_FULL], or the
/// server's refusal of a blob carried up as text.
pub fn is_storage_full(error: &str) -> bool {
    error == STORAGE_FULL || error.contains("storage_limit_exceeded")
}
pub type Callback = Arc<dyn Fn() + Send + Sync>;

/// Who to tell when something changes (`ChangeNotifier`).
#[derive(Default)]
pub struct Listeners {
    next: AtomicU64,
    items: Mutex<Vec<(u64, Callback)>>,
}

impl Listeners {
    pub fn new() -> Arc<Listeners> {
        Arc::new(Listeners::default())
    }

    /// Calls `f` on every change until the returned [Listening] is dropped.
    pub fn add(self: &Arc<Self>, f: Callback) -> Listening {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.items.lock().unwrap().push((id, f));
        let weak: Weak<Listeners> = Arc::downgrade(self);
        Listening::new(move || {
            if let Some(me) = weak.upgrade() {
                me.items.lock().unwrap().retain(|(i, _)| *i != id);
            }
        })
    }

    pub fn notify(&self) {
        let items: Vec<Callback> = self.items.lock().unwrap().iter().map(|(_, f)| f.clone()).collect();
        for f in items {
            f();
        }
    }
}

/// A listener that stops listening when dropped.
pub struct Listening(Option<Box<dyn FnOnce() + Send + Sync>>);

impl Listening {
    pub fn new(stop: impl FnOnce() + Send + Sync + 'static) -> Listening {
        Listening(Some(Box::new(stop)))
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        if let Some(stop) = self.0.take() {
            stop();
        }
    }
}

/// What stops a pass (`CancelToken`): checked between items, and handed to engine reads as an
/// [Op] so a fetch in flight stops too.
#[derive(Default)]
pub struct CancelToken {
    op: Arc<Op>,
    next: AtomicU64,
    callbacks: Mutex<Vec<(u64, Box<dyn FnOnce() + Send>)>>,
    woken: tokio::sync::Notify,
}

impl CancelToken {
    pub fn new() -> Arc<CancelToken> {
        Arc::new(CancelToken::default())
    }

    pub fn cancel(&self) {
        if self.op.cancelled.swap(true, Ordering::AcqRel) {
            return;
        }
        self.op.cancel();
        let callbacks = std::mem::take(&mut *self.callbacks.lock().unwrap());
        for (_, f) in callbacks {
            f();
        }
        self.woken.notify_waiters();
    }

    pub fn is_cancelled(&self) -> bool {
        self.op.cancelled.load(Ordering::Acquire)
    }

    pub fn op(&self) -> Arc<Op> {
        self.op.clone()
    }

    /// Calls `f` once when cancelled (at once if it already is). The id removes it.
    pub fn on_cancel(&self, f: impl FnOnce() + Send + 'static) -> u64 {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        if self.is_cancelled() {
            f();
            return id;
        }
        self.callbacks.lock().unwrap().push((id, Box::new(f)));
        if self.is_cancelled() {
            let callbacks = std::mem::take(&mut *self.callbacks.lock().unwrap());
            for (_, f) in callbacks {
                f();
            }
        }
        id
    }

    pub fn remove_on_cancel(&self, id: u64) {
        self.callbacks.lock().unwrap().retain(|(i, _)| *i != id);
    }

    /// Resolves when cancelled.
    pub async fn cancelled(&self) {
        loop {
            let woken = self.woken.notified();
            tokio::pin!(woken);
            woken.as_mut().enable();
            if self.is_cancelled() {
                return;
            }
            woken.await;
        }
    }
}

/// The vault's two heads as the scheduler last saw them: the one the server has, and that plus
/// this device's pending changes. Jobs read whichever they depend on and compare it with what
/// they last finished; the scheduler never interprets them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Heads {
    pub confirmed: Option<String>,
    pub local: Option<String>,
}

/// The thing a job keeps up to date on its own: a photo library, a mirror destination, the whole
/// vault. `id` is stable and keys the job's [store::JobStore] records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkUnit {
    pub id: String,
    pub label: String,
    /// Items waiting in this unit, when the job knows without scanning.
    pub backlog: Option<i64>,
}

impl WorkUnit {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> WorkUnit {
        WorkUnit { id: id.into(), label: label.into(), backlog: None }
    }
}

pub type ProgressFn = Arc<dyn Fn() -> ActivityProgress + Send + Sync>;

/// What one pass of a job is handed: the token that stops it, whether it may carry on (not
/// stopped, the vault still open, the gate still open), asked between items, and where to report
/// how far it has got.
#[derive(Clone)]
pub struct JobRun {
    pub cancel: Arc<CancelToken>,
    pub should_continue: Arc<dyn Fn() -> bool + Send + Sync>,
    pub report: Arc<dyn Fn(usize, usize) + Send + Sync>,
    /// Called as work on a unit begins: its activity turns running and reads its progress from
    /// the function given. Units not started stay queued.
    pub start_unit: Arc<dyn Fn(&WorkUnit, Option<ProgressFn>) + Send + Sync>,
    /// Called when work on a unit is over, whether it finished or was stopped.
    pub finish_unit: Arc<dyn Fn(&WorkUnit) + Send + Sync>,
    /// "Run now": the power checks were opened for this pass.
    pub forced: bool,
}

impl JobRun {
    pub fn new(cancel: Arc<CancelToken>, should_continue: Arc<dyn Fn() -> bool + Send + Sync>) -> JobRun {
        JobRun { cancel, should_continue, report: Arc::new(|_, _| {}), start_unit: Arc::new(|_, _| {}), finish_unit: Arc::new(|_| {}), forced: false }
    }

    pub fn should_continue(&self) -> bool {
        (self.should_continue)()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobState {
    Idle,
    Queued,
    Waiting,
    Running,
    Failed,
}

/// A job as the screens see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobStatus {
    pub state: JobState,
    /// Why it is not running when waiting; the error when it failed.
    pub note: Option<String>,
    pub progress: Option<(usize, usize)>,
    /// The units a pass was started for, or is waiting to start for.
    pub units: Vec<WorkUnit>,
}

impl JobStatus {
    pub fn idle() -> JobStatus {
        JobStatus::of(JobState::Idle)
    }

    pub fn of(state: JobState) -> JobStatus {
        JobStatus { state, note: None, progress: None, units: Vec::new() }
    }

    pub fn with(state: JobState, note: Option<String>, units: Vec<WorkUnit>) -> JobStatus {
        JobStatus { state, note, progress: None, units }
    }
}

/// Heavier work nobody is waiting for. The scheduler decides when it runs; the job knows what it
/// has to do. Errors are plain text, shown as they are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum JobPriority {
    High,
    Low,
}

pub trait Job: Send + Sync {
    /// High jobs are picked before low ones, and a running low job yields at its next safe point
    /// when a high job is woken with new work (backing up a photo just taken must not wait for
    /// face analysis).
    fn priority(&self) -> JobPriority {
        JobPriority::Low
    }

    /// Stable: keys the job's records and status ("faces", "duplicates", "deleted", "mirror").
    fn name(&self) -> String;

    /// What must hold for it to run.
    fn gate(&self) -> Arc<dyn gate::JobGate>;

    /// Checked only before the job starts, never while it runs (so work of its own that has to be
    /// sent does not stop it).
    fn start_gate(&self) -> Option<Arc<dyn gate::JobGate>> {
        None
    }

    /// What the job is doing for `unit`, in plain English and present tense ("Looking for faces
    /// in Main library"); shown in Sync > Activity.
    fn describe(&self, unit: &WorkUnit) -> String;

    /// Quickly, from what it recorded and the heads alone (no scan): the units that are behind.
    /// With `forced` (Run now) it also lists units it believes are up to date.
    fn needs_run<'a>(&'a self, heads: &'a Heads, forced: bool) -> BoxFuture<'a, Result<Vec<WorkUnit>, String>>;

    /// Brings `units` up to date. Restartable: it stops between items when the run says so and
    /// keeps what it has done.
    fn run<'a>(&'a self, run: JobRun, units: Vec<WorkUnit>) -> BoxFuture<'a, Result<(), String>>;

    /// Distributed identity for a catch-up pass.
    fn coordination_for<'a>(&'a self, _heads: &'a Heads, _units: &'a [WorkUnit]) -> BoxFuture<'a, Option<coordination::JobCoordination>> {
        Box::pin(async { None })
    }

    /// Accepts completion of this exact input revision by another device.
    fn adopt_remote_completion<'a>(&'a self, _heads: &'a Heads, _units: &'a [WorkUnit]) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }

    /// Makes sure its outputs are on the server before shared completion is published; an error
    /// ends the pass as failed, with nothing published.
    fn before_coordinated_complete<'a>(&'a self, _run: JobRun) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    /// Whether its rows are left out of Sync > Activity while the vault has changed by only a few
    /// files since it last caught up.
    fn quiet_for_small_changes(&self) -> bool {
        false
    }

    /// Whether its ordinary work may be done inside an import.
    fn enriched_inline(&self) -> bool {
        false
    }

    /// Whether it wants the system to give the app processing windows while it is not open (iOS:
    /// charging and idle), to run in [JobScheduler::run_window](scheduler::JobScheduler::run_window).
    fn wants_background(&self) -> bool {
        false
    }

    /// Lets go of the gates and listeners it made.
    fn dispose(&self) {}
}
