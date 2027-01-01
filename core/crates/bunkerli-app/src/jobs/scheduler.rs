//! Runs the heavier background jobs one at a time, in the order they were registered
//! (`job_scheduler.dart`).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use tokio::runtime::Handle;
use tokio::sync::oneshot;

use super::activity::{Activity, ActivityKind, ActivityRegistry, ActivityState};
use super::coordination::{CoordinatedClaim, CoordinatedLease, JobCoordinator};
use super::store::{JobRecord, JobStore};
use super::{BoxFuture, CancelToken, Callback, Heads, Job, JobPriority, JobRun, JobState, JobStatus, Listeners, Listening, ProgressFn, WorkUnit};

pub type HeadsFn = Arc<dyn Fn() -> BoxFuture<'static, Result<Heads, String>> + Send + Sync>;

/// How many entries the local head moved since `old` (at most `limit`), ignoring the folders the
/// apps generate.
pub type DiffSizeFn = Arc<dyn Fn(String, String, usize) -> BoxFuture<'static, Result<usize, String>> + Send + Sync>;

const ROOT_UNIT: &str = "~root";

#[derive(Default)]
struct State {
    jobs: Vec<Arc<dyn Job>>,
    status: HashMap<String, JobStatus>,
    /// What each held job was last logged as waiting for, so a pass logs only a change.
    logged_waits: HashMap<String, String>,
    gate_listening: HashMap<String, Vec<Listening>>,
    forced: HashSet<String>,
    woken: HashSet<String>,
    idle_waiters: Vec<oneshot::Sender<()>>,
    /// Who asked for a Run now and waits for that pass to end, by job.
    pass_waiters: HashMap<String, Vec<oneshot::Sender<()>>>,
    retry_gen: HashMap<String, u64>,
    settle_gen: u64,
    settle_pending: bool,
    pass: bool,
    again: bool,
    begin_queued: bool,
    halted: bool,
    suspended: bool,
    started: bool,
    disposed: bool,
    quiet: HashMap<String, bool>,
    running: Option<String>,
    token: Option<Arc<CancelToken>>,
    running_forced: bool,
    units: HashSet<String>,
}

impl State {
    fn is_idle(&self) -> bool {
        !self.pass && !self.settle_pending && !self.begin_queued
    }
}

pub struct SchedulerOptions {
    pub heads: HeadsFn,
    pub store: Arc<JobStore>,
    pub coordinator: Option<Arc<dyn JobCoordinator>>,
    /// How long after the head moves a pass waits.
    pub settle: Duration,
    pub activities: Option<Arc<ActivityRegistry>>,
    /// A job that is quiet for small changes shows nothing in the activity list when the local
    /// head moved by at most this many entries since it last caught up.
    pub quiet_entries: usize,
    pub diff_size: Option<DiffSizeFn>,
    pub handle: Handle,
    /// Called when a job fails because the account's storage is full.
    pub on_storage_full: Option<Callback>,
}

impl SchedulerOptions {
    pub fn new(heads: HeadsFn, store: Arc<JobStore>, handle: Handle) -> SchedulerOptions {
        SchedulerOptions { heads, store, coordinator: None, settle: Duration::from_secs(45), activities: None, quiet_entries: 10, diff_size: None, handle, on_storage_full: None }
    }
}

/// Runs the heavier background jobs: one at a time, in the order they were registered.
///
/// A pass of the queue starts at [start](Self::start), when the vault's head changed
/// ([heads_changed](Self::heads_changed), after the settle so a bulk import is one pass, not one
/// per commit) and when a job's gate changes (the charger goes in). Nothing runs on a clock. For
/// each job in turn it asks [Job::needs_run]; a job with nothing to do is skipped, a job whose gate
/// is closed waits (and is tried again when the gate changes), anything else runs to its end. A
/// job that fails is marked failed and the queue goes on; it is tried again at the next pass.
pub struct JobScheduler {
    heads: HeadsFn,
    pub store: Arc<JobStore>,
    coordinator: Option<Arc<dyn JobCoordinator>>,
    settle: Mutex<Duration>,
    activities: Option<Arc<ActivityRegistry>>,
    quiet_entries: usize,
    diff_size: Option<DiffSizeFn>,
    handle: Handle,
    on_storage_full: Option<Callback>,
    state: Mutex<State>,
    listeners: Arc<Listeners>,
    me: Weak<JobScheduler>,
}

impl JobScheduler {
    pub fn new(options: SchedulerOptions) -> Arc<JobScheduler> {
        Arc::new_cyclic(|me| JobScheduler {
            heads: options.heads,
            store: options.store,
            coordinator: options.coordinator,
            settle: Mutex::new(options.settle),
            activities: options.activities,
            quiet_entries: options.quiet_entries,
            diff_size: options.diff_size,
            handle: options.handle,
            on_storage_full: options.on_storage_full,
            state: Mutex::new(State::default()),
            listeners: Listeners::new(),
            me: me.clone(),
        })
    }

    fn me(&self) -> Arc<JobScheduler> {
        self.me.upgrade().expect("the scheduler is alive while it runs")
    }

    /// Hears every change of a job's status.
    /// Tells the listeners something about the jobs changed that is not a status (a notice was
    /// dismissed).
    pub fn notify(&self) {
        self.listeners.notify();
    }

    pub fn listen(&self, f: Callback) -> Listening {
        self.listeners.add(f)
    }

    pub fn jobs(&self) -> Vec<Arc<dyn Job>> {
        self.state.lock().unwrap().jobs.clone()
    }

    /// Whether any job wants processing windows from the system.
    pub fn wants_background(&self) -> bool {
        self.jobs().iter().any(|j| j.wants_background())
    }

    pub fn status_of(&self, name: &str) -> JobStatus {
        self.state.lock().unwrap().status.get(name).cloned().unwrap_or_else(JobStatus::idle)
    }

    /// The name of the job running now, if any.
    pub fn running_job(&self) -> Option<String> {
        self.state.lock().unwrap().running.clone()
    }

    /// Whether `name` is running because of Run now.
    pub fn is_forced(&self, name: &str) -> bool {
        let s = self.state.lock().unwrap();
        s.running.as_deref() == Some(name) && s.running_forced
    }

    /// Adds `job` to the end of the queue. Register all of them before [start](Self::start).
    pub fn register(&self, job: Arc<dyn Job>) {
        let name = job.name();
        let weak = self.me.clone();
        let changed: Callback = Arc::new(move || {
            if let Some(me) = weak.upgrade() {
                me.trigger(Duration::ZERO);
            }
        });
        let mut listening = job.gate().listen(changed.clone());
        if let Some(start) = job.start_gate() {
            listening.extend(start.listen(changed));
        }
        let mut s = self.state.lock().unwrap();
        debug_assert!(!s.jobs.iter().any(|j| j.name() == name), "duplicate job {name}");
        s.jobs.push(job);
        s.gate_listening.insert(name, listening);
    }

    /// Takes `name` out of the queue: a run in progress is stopped, and its gates are let go.
    pub fn unregister(&self, name: &str) {
        let (job, listening) = {
            let mut s = self.state.lock().unwrap();
            if s.disposed {
                return;
            }
            let Some(index) = s.jobs.iter().position(|j| j.name() == name) else { return };
            let job = s.jobs.remove(index);
            if s.running.as_deref() == Some(name) {
                if let Some(token) = &s.token {
                    token.cancel();
                }
            }
            s.status.remove(name);
            s.forced.remove(name);
            (job, s.gate_listening.remove(name))
        };
        drop(listening);
        job.dispose();
    }

    /// The first pass, now that the vault is open.
    pub fn start(&self) {
        {
            let mut s = self.state.lock().unwrap();
            if s.started || s.disposed {
                return;
            }
            s.started = true;
        }
        self.trigger(Duration::ZERO);
    }

    /// The vault's head moved, whether this device's own commit or another's: a pass after the
    /// settle. Jobs that depend on what did not change find nothing to do.
    pub fn heads_changed(&self) {
        let settle = *self.settle.lock().unwrap();
        log::debug!("the vault's head changed: a job pass in {}s", settle.as_secs());
        self.trigger(settle);
    }

    /// Something a job's answer depends on changed (a setting): a pass now.
    pub fn poke(&self) {
        self.trigger(Duration::ZERO);
    }

    /// A job has new work: runs it next, and a running job of lower priority yields to it.
    pub fn wake(&self, name: &str) {
        {
            let mut s = self.state.lock().unwrap();
            if s.disposed || !s.jobs.iter().any(|j| j.name() == name) {
                return;
            }
            s.woken.insert(name.into());
        }
        self.trigger(Duration::ZERO);
    }

    /// Runs `name` next with its power checks opened for one pass ("Run now"). A job running
    /// without having been asked for is stopped (it keeps what it did and queues again) so this
    /// one goes first.
    pub fn run_now(&self, name: &str) {
        {
            let mut s = self.state.lock().unwrap();
            if s.disposed || !s.jobs.iter().any(|j| j.name() == name) {
                return;
            }
            s.forced.insert(name.into());
            if s.running.as_deref().is_some_and(|r| r != name) && !s.running_forced {
                if let Some(token) = &s.token {
                    token.cancel();
                }
            }
        }
        self.trigger(Duration::ZERO);
    }

    /// [`Self::run_now`], resolving once the pass it asked for has ended: it ran, or found nothing
    /// to do, or something holds it (a setting, another device), or it was stopped. Stops waiting
    /// (the run still happens) when `cancel` is cancelled.
    pub async fn run_now_and_wait(&self, name: &str, cancel: &CancelToken) {
        let rx = {
            let mut s = self.state.lock().unwrap();
            if !s.started || s.disposed || !s.jobs.iter().any(|j| j.name() == name) {
                return;
            }
            let (tx, rx) = oneshot::channel();
            s.pass_waiters.entry(name.into()).or_default().push(tx);
            rx
        };
        self.run_now(name);
        tokio::select! {
            _ = rx => {}
            _ = cancel.cancelled() => {}
        }
    }

    /// A processing window the system gave the app: every job runs once with its power checks
    /// open, and this resolves when the queue is done (or [stop_all](Self::stop_all) was called).
    pub async fn run_window(&self) {
        {
            let mut s = self.state.lock().unwrap();
            if s.disposed {
                return;
            }
            s.started = true;
            let names: Vec<String> = s.jobs.iter().map(|j| j.name()).collect();
            s.forced.extend(names);
        }
        self.trigger(Duration::ZERO);
        self.when_idle().await;
    }

    /// Ends whatever is running between items, starts nothing else and drops every pending Run
    /// now. The next trigger starts a pass again.
    pub fn stop_all(&self) {
        let mut s = self.state.lock().unwrap();
        s.forced.clear();
        s.pass_waiters.clear();
        s.halted = true;
        if let Some(token) = &s.token {
            token.cancel();
        }
    }

    /// Ends the pass of `name` between items (or drops its Run now); what it did is kept.
    pub fn stop(&self, name: &str) {
        let mut s = self.state.lock().unwrap();
        s.forced.remove(name);
        s.pass_waiters.remove(name);
        if s.running.as_deref() == Some(name) {
            if let Some(token) = &s.token {
                token.cancel();
            }
        }
    }

    /// The app is going to the background: the running pass ends between items and none starts
    /// until [unsuspend](Self::unsuspend). Resolves when no pass runs.
    pub async fn suspend(&self) {
        {
            let mut s = self.state.lock().unwrap();
            s.suspended = true;
            s.halted = true;
            s.settle_gen += 1;
            s.settle_pending = false;
            if let Some(token) = &s.token {
                token.cancel();
            }
        }
        self.when_idle().await;
    }

    /// Back from [suspend](Self::suspend): a pass now, for what was stopped or asked for meanwhile.
    pub fn unsuspend(&self) {
        self.state.lock().unwrap().suspended = false;
        self.trigger(Duration::ZERO);
    }

    /// Resolves when no pass is running or waiting to start.
    pub async fn when_idle(&self) {
        let rx = {
            let mut s = self.state.lock().unwrap();
            if s.is_idle() || s.disposed {
                return;
            }
            let (tx, rx) = oneshot::channel();
            s.idle_waiters.push(tx);
            rx
        };
        let _ = rx.await;
    }

    fn release_idle_waiters(&self) {
        let waiters = {
            let mut s = self.state.lock().unwrap();
            if !s.is_idle() && !s.disposed {
                return;
            }
            std::mem::take(&mut s.idle_waiters)
        };
        for waiter in waiters {
            let _ = waiter.send(());
        }
    }

    /// A pass now (a start, a gate change) is never pushed back by a later head change waiting out
    /// the settle; a head change inside the settle restarts the wait.
    fn trigger(&self, after: Duration) {
        let mut s = self.state.lock().unwrap();
        if !s.started || s.disposed || s.suspended {
            return;
        }
        if s.pass {
            s.again = true;
            return;
        }
        if after.is_zero() {
            s.settle_gen += 1;
            s.settle_pending = false;
            if !s.begin_queued {
                s.begin_queued = true;
                let me = self.me();
                self.handle.spawn(async move {
                    let begun = me.begin(|s| {
                        s.begin_queued = false;
                        !s.disposed
                    });
                    if !begun {
                        me.release_idle_waiters();
                    }
                });
            }
            return;
        }
        if s.begin_queued {
            return;
        }
        s.settle_gen += 1;
        let generation = s.settle_gen;
        s.settle_pending = true;
        let me = self.me();
        self.handle.spawn(async move {
            tokio::time::sleep(after).await;
            me.begin(|s| {
                if s.settle_gen != generation {
                    return false;
                }
                s.settle_pending = false;
                true
            });
        });
    }

    /// Starts a pass, or asks the running one to go again, if `claim` (which clears the flag that
    /// queued this start) says to. Both happen under one lock, so `when_idle` never sees the moment
    /// between the start being queued and the pass running as idle. False when `claim` declined.
    fn begin(&self, claim: impl FnOnce(&mut State) -> bool) -> bool {
        {
            let mut s = self.state.lock().unwrap();
            if !claim(&mut s) || s.suspended {
                return false;
            }
            if s.pass {
                s.again = true;
                return true;
            }
            s.halted = false;
            s.pass = true;
        }
        log::debug!("job pass starts");
        let me = self.me();
        self.handle.spawn(async move {
            me.run_passes().await;
            me.state.lock().unwrap().pass = false;
            me.release_idle_waiters();
        });
        true
    }

    fn flag(&self, read: impl FnOnce(&State) -> bool) -> bool {
        read(&self.state.lock().unwrap())
    }

    async fn run_passes(&self) {
        loop {
            self.state.lock().unwrap().again = false;
            if let Err(e) = self.run_queue().await {
                log::warn!("job queue stopped: {e}");
            }
            if !self.flag(|s| s.again && !s.disposed && !s.halted) {
                return;
            }
        }
    }

    async fn run_queue(&self) -> Result<(), String> {
        let heads = match (self.heads)().await {
            Ok(heads) => heads,
            Err(e) => {
                log::info!("heads unavailable: {e}");
                return Ok(());
            }
        };
        let mut visited = HashSet::new();
        let mut failed = HashSet::new();
        self.state.lock().unwrap().quiet.clear();
        self.survey(&heads, &failed, &visited).await;
        loop {
            if self.flag(|s| s.disposed || s.halted) {
                return Ok(());
            }
            let Some(job) = self.next(&visited) else { return Ok(()) };
            let name = job.name();
            visited.insert(name.clone());
            if !self.consider(&job, &heads).await? {
                failed.insert(name);
            }
            if self.flag(|s| s.disposed || s.halted) {
                return Ok(());
            }
            self.survey(&heads, &failed, &visited).await;
        }
    }

    /// Looks at every job that has not run yet this pass and publishes what is waiting: runnable
    /// work as queued in the order it will run, held work with why, nothing for a job with none.
    async fn survey(&self, heads: &Heads, failed: &HashSet<String>, skip: &HashSet<String>) {
        let (jobs, forced) = {
            let s = self.state.lock().unwrap();
            (s.jobs.clone(), s.forced.clone())
        };
        let order: Vec<Arc<dyn Job>> = jobs.iter().filter(|j| forced.contains(&j.name())).chain(jobs.iter().filter(|j| !forced.contains(&j.name()))).cloned().collect();
        let mut previous: Option<String> = None;
        for job in order {
            let name = job.name();
            if skip.contains(&name) || failed.contains(&name) {
                continue;
            }
            let is_forced = forced.contains(&name);
            let units = match job.needs_run(heads, is_forced).await {
                Ok(units) => units,
                Err(e) => {
                    log::warn!("{name}: needs_run failed: {e}");
                    self.set(&name, JobStatus::with(JobState::Failed, Some(e), Vec::new()));
                    continue;
                }
            };
            if units.is_empty() {
                self.set(&name, JobStatus::idle());
                self.publish(&job, &[], ActivityState::Queued, None, None);
                continue;
            }
            let quiet = self.is_quiet(&job, heads, is_forced).await;
            let shown: &[WorkUnit] = if quiet || self.hidden_by_import(&job) { &[] } else { &units };
            if let Some(held) = self.held_before_start(&job, is_forced) {
                self.set(&name, JobStatus::with(JobState::Waiting, Some(held.clone()), units.clone()));
                self.publish(&job, shown, ActivityState::Queued, Some(held), None);
                continue;
            }
            let running = self.state.lock().unwrap().running.clone();
            let ahead = previous.clone().or_else(|| running.filter(|r| *r != name).and_then(|r| self.describe_running(&r)));
            self.set(&name, JobStatus::with(JobState::Queued, None, units.clone()));
            self.publish(&job, shown, ActivityState::Queued, Some(ahead.map(|a| format!("After {a}")).unwrap_or_else(|| "Next".into())), None);
            if !quiet {
                previous = Some(job.describe(&units[0]));
            }
        }
    }

    fn describe_running(&self, name: &str) -> Option<String> {
        let registry = self.activities.as_ref()?;
        let prefix = format!("job:{name}:");
        registry.all().into_iter().find(|a| a.id.starts_with(&prefix) && a.state == ActivityState::Running).map(|a| a.description)
    }

    fn hidden_by_import(&self, job: &Arc<dyn Job>) -> bool {
        job.enriched_inline() && self.activities.as_ref().is_some_and(|a| a.any_running(ActivityKind::Import))
    }

    fn publish(&self, job: &Arc<dyn Job>, units: &[WorkUnit], state: ActivityState, waiting_for: Option<String>, error: Option<String>) {
        let Some(registry) = &self.activities else { return };
        let name = job.name();
        let prefix = format!("job:{name}:");
        let keep: HashSet<String> = units.iter().map(|u| format!("{prefix}{}", u.id)).collect();
        let stale: Vec<String> = {
            let s = self.state.lock().unwrap();
            s.units.iter().filter(|id| id.starts_with(&prefix) && !keep.contains(*id)).cloned().collect()
        };
        for id in stale {
            self.drop_unit(&id, false);
        }
        for unit in units {
            let id = format!("{prefix}{}", unit.id);
            let new = self.state.lock().unwrap().units.insert(id.clone());
            if new {
                let (described, about) = (job.clone(), unit.clone());
                let (now, stop) = (self.me.clone(), self.me.clone());
                let (for_now, for_stop) = (name.clone(), name.clone());
                registry.add(Activity {
                    id: id.clone(),
                    kind: ActivityKind::Job,
                    describe: Arc::new(move || described.describe(&about)),
                    state: ActivityState::Queued,
                    waiting_for: None,
                    error: None,
                    progress: None,
                    run_now: Some(Arc::new(move || {
                        if let Some(me) = now.upgrade() {
                            me.run_now(&for_now);
                        }
                    })),
                    stop: Some(Arc::new(move || {
                        if let Some(me) = stop.upgrade() {
                            me.stop(&for_stop);
                        }
                    })),
                });
            }
            if registry.state_of(&id) == Some(ActivityState::Running) && state == ActivityState::Queued {
                continue;
            }
            let (waiting_for, error) = (waiting_for.clone(), error.clone());
            registry.update(&id, |a| {
                a.state = state;
                a.waiting_for = waiting_for;
                a.error = error;
                a.progress = None;
            });
        }
    }

    fn drop_unit(&self, id: &str, done: bool) {
        if !self.state.lock().unwrap().units.remove(id) {
            return;
        }
        if let Some(registry) = &self.activities {
            registry.remove(id, done);
        }
    }

    fn start_unit(&self, job: &str, unit: &WorkUnit, progress: Option<ProgressFn>) {
        let id = format!("job:{job}:{}", unit.id);
        if !self.state.lock().unwrap().units.contains(&id) {
            return;
        }
        if let Some(registry) = &self.activities {
            registry.update(&id, |a| {
                a.state = ActivityState::Running;
                a.waiting_for = None;
                a.error = None;
                a.progress = progress;
            });
        }
    }

    fn finish_unit(&self, job: &str, unit: &WorkUnit, completed: bool) {
        let id = format!("job:{job}:{}", unit.id);
        if !self.state.lock().unwrap().units.contains(&id) {
            return;
        }
        if completed {
            self.drop_unit(&id, true);
        } else if let Some(registry) = &self.activities {
            registry.update(&id, |a| {
                a.state = ActivityState::Queued;
                a.waiting_for = Some("Next".into());
                a.progress = None;
            });
        }
    }

    fn next(&self, visited: &HashSet<String>) -> Option<Arc<dyn Job>> {
        let s = self.state.lock().unwrap();
        let open = |j: &&Arc<dyn Job>| !visited.contains(&j.name());
        s.jobs
            .iter()
            .filter(open)
            .find(|j| s.forced.contains(&j.name()))
            .or_else(|| s.jobs.iter().filter(open).find(|j| j.priority() == JobPriority::High))
            .or_else(|| s.jobs.iter().find(open))
            .cloned()
    }

    async fn consider(&self, job: &Arc<dyn Job>, heads: &Heads) -> Result<bool, String> {
        let name = job.name();
        let (forced, _waiters) = {
            let mut s = self.state.lock().unwrap();
            s.woken.remove(&name);
            let forced = s.forced.remove(&name);
            (forced, if forced { s.pass_waiters.remove(&name).unwrap_or_default() } else { Vec::new() })
        };
        let units = match job.needs_run(heads, forced).await {
            Ok(units) => units,
            Err(e) => {
                log::warn!("{name}: needs_run failed: {e}");
                self.set(&name, JobStatus::with(JobState::Failed, Some(e), Vec::new()));
                return Ok(false);
            }
        };
        if units.is_empty() {
            log::debug!("{name}: nothing to do");
            self.state.lock().unwrap().logged_waits.remove(&name);
            self.set(&name, JobStatus::idle());
            self.publish(job, &[], ActivityState::Queued, None, None);
            self.caught_up(job, heads);
            return Ok(true);
        }
        let quiet = self.is_quiet(job, heads, forced).await;
        let shown = |me: &Self| if quiet || me.hidden_by_import(job) { Vec::new() } else { units.clone() };
        if let Some(held) = self.held_before_start(job, forced) {
            let line = format!("{} unit(s) waiting: {held}", units.len());
            if self.state.lock().unwrap().logged_waits.insert(name.clone(), line.clone()).as_ref() != Some(&line) {
                log::info!("{name}: {line}");
            }
            self.set(&name, JobStatus::with(JobState::Waiting, Some(held.clone()), units.clone()));
            self.publish(job, &shown(self), ActivityState::Queued, Some(held), None);
            return Ok(true);
        }
        let mut lease: Option<Arc<dyn CoordinatedLease>> = None;
        if let (Some(coordination), Some(coordinator)) = (job.coordination_for(heads, &units).await, &self.coordinator) {
            match coordinator.claim(&coordination).await? {
                CoordinatedClaim::Complete => {
                    job.adopt_remote_completion(heads, &units).await;
                    self.set(&name, JobStatus::idle());
                    self.publish(job, &[], ActivityState::Queued, None, None);
                    self.caught_up(job, heads);
                    return Ok(true);
                }
                CoordinatedClaim::Held(retry) => {
                    self.wait_for_coordination(job, &units, &shown(self), "Running on another device", retry);
                    return Ok(true);
                }
                CoordinatedClaim::Unavailable(retry) => {
                    self.wait_for_coordination(job, &units, &shown(self), "Waiting for lease service", retry);
                    return Ok(true);
                }
                CoordinatedClaim::Granted(granted) => lease = Some(granted),
            }
        }
        Ok(self.execute(job, units, forced, heads, quiet, lease).await)
    }

    fn wait_for_coordination(&self, job: &Arc<dyn Job>, units: &[WorkUnit], shown: &[WorkUnit], note: &str, retry: Duration) {
        let name = job.name();
        self.set(&name, JobStatus::with(JobState::Waiting, Some(note.into()), units.to_vec()));
        self.publish(job, shown, ActivityState::Queued, Some(note.into()), None);
        let requested = if retry.is_zero() { Duration::from_secs(1) } else { retry };
        let delay = requested.min(Duration::from_secs(30));
        let generation = {
            let mut s = self.state.lock().unwrap();
            let generation = s.retry_gen.entry(name.clone()).or_default();
            *generation += 1;
            *generation
        };
        let me = self.me.clone();
        self.handle.spawn(async move {
            tokio::time::sleep(delay).await;
            let Some(me) = me.upgrade() else { return };
            if me.state.lock().unwrap().retry_gen.get(&name) == Some(&generation) {
                me.trigger(Duration::ZERO);
            }
        });
    }

    fn held_before_start(&self, job: &Arc<dyn Job>, forced: bool) -> Option<String> {
        job.gate().held_reason(forced).or_else(|| job.start_gate().and_then(|g| g.held_reason(forced)))
    }

    /// Whether `job` is left out of the activity list for now: it asked for that, and the vault's
    /// local head has changed by few enough entries since it last caught up. Worked out once per
    /// pass. With no record of where it caught up, or when the difference cannot be measured, it
    /// shows.
    async fn is_quiet(&self, job: &Arc<dyn Job>, heads: &Heads, forced: bool) -> bool {
        let (Some(measure), Some(local)) = (&self.diff_size, &heads.local) else { return false };
        if forced || !job.quiet_for_small_changes() {
            return false;
        }
        let name = job.name();
        if let Some(known) = self.state.lock().unwrap().quiet.get(&name) {
            return *known;
        }
        let mut quiet = false;
        if let Some(baseline) = self.store.of(&name, ROOT_UNIT).done_at {
            match measure(baseline.clone(), local.clone(), self.quiet_entries + 1).await {
                Ok(size) => quiet = size <= self.quiet_entries,
                Err(e) => log::debug!("{name}: could not measure the change since {baseline}: {e}"),
            }
        }
        self.state.lock().unwrap().quiet.insert(name, quiet);
        quiet
    }

    /// Notes that `job` has nothing left to do at the local head.
    fn caught_up(&self, job: &Arc<dyn Job>, heads: &Heads) {
        let Some(local) = &heads.local else { return };
        if !job.quiet_for_small_changes() {
            return;
        }
        let name = job.name();
        if self.store.of(&name, ROOT_UNIT).done_at.as_ref() == Some(local) {
            return;
        }
        self.store.put(&name, ROOT_UNIT, JobRecord::done_at(local));
    }

    async fn execute(&self, job: &Arc<dyn Job>, units: Vec<WorkUnit>, forced: bool, heads: &Heads, quiet: bool, lease: Option<Arc<dyn CoordinatedLease>>) -> bool {
        let name = job.name();
        let token = CancelToken::new();
        {
            let mut s = self.state.lock().unwrap();
            s.token = Some(token.clone());
            s.running = Some(name.clone());
            s.running_forced = forced;
        }
        let lease_listening = lease.as_ref().map(|l| {
            let (weak, token) = (Arc::downgrade(l), token.clone());
            l.listen(Arc::new(move || {
                if weak.upgrade().is_some_and(|l| !l.valid()) {
                    token.cancel();
                }
            }))
        });
        let shown = if quiet || self.hidden_by_import(job) { Vec::new() } else { units.clone() };
        self.publish(job, &shown, ActivityState::Queued, Some("Next".into()), None);
        self.set(&name, JobStatus::with(JobState::Running, None, units.clone()));
        let started = Instant::now();
        self.state.lock().unwrap().logged_waits.remove(&name);
        log::info!("{name}: running {} unit(s){}", units.len(), if forced { " (run now)" } else { "" });
        let lease_valid = {
            let lease = lease.clone();
            move || lease.as_ref().is_none_or(|l| l.valid())
        };
        let run = {
            let weak = self.me.clone();
            let (gate, token_c, valid) = (job.gate(), token.clone(), lease_valid.clone());
            let low = job.priority() == JobPriority::Low;
            let should_continue: Arc<dyn Fn() -> bool + Send + Sync> = Arc::new(move || {
                let Some(me) = weak.upgrade() else { return false };
                let (disposed, forced, yielding) = {
                    let s = me.state.lock().unwrap();
                    (s.disposed, s.running_forced, low && s.jobs.iter().any(|j| j.priority() == JobPriority::High && s.woken.contains(&j.name())))
                };
                !disposed && !yielding && !token_c.is_cancelled() && valid() && gate.held_reason(forced).is_none()
            });
            let (start, finish, report) = (self.me.clone(), self.me.clone(), self.me.clone());
            let (job_s, job_f, job_r, units_r) = (name.clone(), name.clone(), name.clone(), units.clone());
            let token_f = token.clone();
            JobRun {
                cancel: token.clone(),
                should_continue,
                report: Arc::new(move |done, total| {
                    let Some(me) = report.upgrade() else { return };
                    if me.state.lock().unwrap().running.as_deref() == Some(job_r.as_str()) {
                        me.set(&job_r, JobStatus { state: JobState::Running, note: None, progress: Some((done, total)), units: units_r.clone() });
                        if let Some(registry) = &me.activities {
                            registry.progressed();
                        }
                    }
                }),
                start_unit: Arc::new(move |unit, progress| {
                    if let Some(me) = start.upgrade() {
                        me.start_unit(&job_s, unit, progress);
                    }
                }),
                finish_unit: Arc::new(move |unit| {
                    if let Some(me) = finish.upgrade() {
                        me.finish_unit(&job_f, unit, !token_f.is_cancelled());
                    }
                }),
                forced,
            }
        };
        let outcome: Result<(), String> = async {
            job.run(run, units.clone()).await?;
            if !token.is_cancelled() && lease_valid() {
                let valid = lease_valid.clone();
                let token_c = token.clone();
                job.before_coordinated_complete(JobRun::new(token.clone(), Arc::new(move || !token_c.is_cancelled() && valid()))).await?;
                if !token.is_cancelled() && lease_valid() {
                    if let Some(lease) = &lease {
                        lease.complete().await?;
                    }
                }
            }
            Ok(())
        }
        .await;
        let succeeded = match outcome {
            Ok(()) => {
                log::info!("{name}: {} after {}s", if token.is_cancelled() { "stopped" } else { "finished" }, started.elapsed().as_secs());
                self.set(&name, JobStatus::idle());
                if !token.is_cancelled() {
                    self.publish(job, &[], ActivityState::Queued, None, None);
                    self.caught_up(job, heads);
                }
                true
            }
            Err(e) => {
                log::warn!("{name} failed: {e}");
                let e = if super::is_storage_full(&e) {
                    if let Some(f) = &self.on_storage_full {
                        f();
                    }
                    super::STORAGE_FULL.to_string()
                } else {
                    e
                };
                for unit in &units {
                    self.store.failed(&name, &unit.id, &e);
                }
                self.set(&name, JobStatus::with(JobState::Failed, Some(e.clone()), units.clone()));
                self.publish(job, &units, ActivityState::Failed, None, Some(e));
                false
            }
        };
        drop(lease_listening);
        if let Some(lease) = &lease {
            lease.release().await;
        }
        let mut s = self.state.lock().unwrap();
        s.running = None;
        s.token = None;
        s.running_forced = false;
        succeeded
    }

    fn set(&self, name: &str, status: JobStatus) {
        {
            let mut s = self.state.lock().unwrap();
            if s.status.get(name).cloned().unwrap_or_else(JobStatus::idle) == status {
                return;
            }
            s.status.insert(name.into(), status);
            if s.disposed {
                return;
            }
        }
        self.listeners.notify();
    }

    pub fn dispose(&self) {
        let (jobs, listening, units) = {
            let mut s = self.state.lock().unwrap();
            if s.disposed {
                return;
            }
            s.disposed = true;
            s.pass_waiters.clear();
            s.settle_gen += 1;
            s.settle_pending = false;
            s.retry_gen.clear();
            if let Some(token) = &s.token {
                token.cancel();
            }
            (std::mem::take(&mut s.jobs), std::mem::take(&mut s.gate_listening), s.units.iter().cloned().collect::<Vec<_>>())
        };
        self.release_idle_waiters();
        for id in units {
            self.drop_unit(&id, false);
        }
        drop(listening);
        for job in jobs {
            job.dispose();
        }
    }
}
