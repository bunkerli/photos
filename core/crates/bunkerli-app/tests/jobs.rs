//! Ported from `keep/test/job_scheduler_test.dart`.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bunkerli_app::jobs::activity::{ActivityProgress, ActivityRegistry, ActivityState};
use bunkerli_app::jobs::coordination::{CoordinatedClaim, CoordinatedLease, JobCoordination, JobCoordinator};
use bunkerli_app::jobs::gate::{AllGates, CatchUp, DeviceCaughtUpGate, JobGate, PowerGate, PowerPolicy, SettingGate};
use bunkerli_app::jobs::scheduler::{JobScheduler, SchedulerOptions};
use bunkerli_app::jobs::store::{JobRecord, JobStore};
use bunkerli_app::jobs::{BoxFuture, Callback, CancelToken, Heads, Job, JobRun, JobState, Listeners, Listening, WorkUnit};
use tokio::sync::Notify;

/// A one-shot signal (`Completer<void>`).
#[derive(Default)]
struct Latch {
    done: AtomicBool,
    notify: Notify,
}

impl Latch {
    fn new() -> Arc<Latch> {
        Arc::new(Latch::default())
    }

    fn complete(&self) {
        self.done.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    async fn wait(&self) {
        loop {
            let woken = self.notify.notified();
            tokio::pin!(woken);
            woken.as_mut().enable();
            if self.done.load(Ordering::SeqCst) {
                return;
            }
            woken.await;
        }
    }
}

/// A switch whose changes the scheduler hears; with `power` it behaves like the power checks.
struct Toggle {
    reason: Mutex<Option<String>>,
    power: bool,
    listeners: Arc<Listeners>,
}

impl Toggle {
    fn new(reason: Option<&str>, power: bool) -> Arc<Toggle> {
        Arc::new(Toggle { reason: Mutex::new(reason.map(String::from)), power, listeners: Listeners::new() })
    }

    fn set(&self, value: Option<&str>) {
        *self.reason.lock().unwrap() = value.map(String::from);
        self.listeners.notify();
    }
}

impl JobGate for Toggle {
    fn held_reason(&self, forced: bool) -> Option<String> {
        if forced && self.power { None } else { self.reason.lock().unwrap().clone() }
    }

    fn listen(&self, f: Callback) -> Vec<Listening> {
        vec![self.listeners.add(f)]
    }
}

type Body = Arc<dyn Fn(JobRun) -> BoxFuture<'static, Result<(), String>> + Send + Sync>;

#[derive(Default)]
struct Tracker {
    current: AtomicUsize,
    max: AtomicUsize,
}

/// Needs to run whenever `watch` of the heads differs from what it last finished, like the real
/// jobs; `log` records the order and overlap of runs.
struct FakeJob {
    name: String,
    gate: Arc<dyn JobGate>,
    store: Arc<JobStore>,
    watch: fn(&Heads) -> Option<String>,
    log: Arc<Mutex<Vec<String>>>,
    tracker: Arc<Tracker>,
    body: Mutex<Option<Body>>,
    runs: AtomicUsize,
    asked: AtomicUsize,
    quiet: AtomicBool,
    coordination: Mutex<Option<JobCoordination>>,
    adopted: AtomicUsize,
    before_complete: AtomicUsize,
    start: Mutex<Option<Arc<dyn JobGate>>>,
    watched_now: Mutex<Option<String>>,
}

impl FakeJob {
    fn body(&self, body: impl Fn(JobRun) -> BoxFuture<'static, Result<(), String>> + Send + Sync + 'static) {
        *self.body.lock().unwrap() = Some(Arc::new(body));
    }

    fn watched(&self, value: &str) {
        *self.watched_now.lock().unwrap() = Some(value.into());
    }

    fn runs(&self) -> usize {
        self.runs.load(Ordering::SeqCst)
    }
}

impl Job for FakeJob {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn gate(&self) -> Arc<dyn JobGate> {
        self.gate.clone()
    }

    fn start_gate(&self) -> Option<Arc<dyn JobGate>> {
        self.start.lock().unwrap().clone()
    }

    fn describe(&self, _unit: &WorkUnit) -> String {
        format!("Running {}", self.name)
    }

    fn quiet_for_small_changes(&self) -> bool {
        self.quiet.load(Ordering::SeqCst)
    }

    fn needs_run<'a>(&'a self, heads: &'a Heads, _forced: bool) -> BoxFuture<'a, Result<Vec<WorkUnit>, String>> {
        Box::pin(async move {
            self.asked.fetch_add(1, Ordering::SeqCst);
            let seen = (self.watch)(heads);
            Ok(if seen == self.store.of(&self.name, "u").done_at { Vec::new() } else { vec![WorkUnit::new("u", "unit")] })
        })
    }

    fn run<'a>(&'a self, run: JobRun, units: Vec<WorkUnit>) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.runs.fetch_add(1, Ordering::SeqCst);
            self.log.lock().unwrap().push(format!("start {}", self.name));
            let at = self.watched_now.lock().unwrap().clone();
            let now = self.tracker.current.fetch_add(1, Ordering::SeqCst) + 1;
            self.tracker.max.fetch_max(now, Ordering::SeqCst);
            (run.start_unit)(&units[0], None);
            let body = self.body.lock().unwrap().clone();
            let result = match body {
                Some(body) => body(run.clone()).await,
                None => Ok(()),
            };
            if result.is_ok() {
                self.store.finished(&self.name, "u", at, 0);
                (run.finish_unit)(&units[0]);
            }
            self.tracker.current.fetch_sub(1, Ordering::SeqCst);
            self.log.lock().unwrap().push(format!("end {}", self.name));
            result
        })
    }

    fn coordination_for<'a>(&'a self, _heads: &'a Heads, _units: &'a [WorkUnit]) -> BoxFuture<'a, Option<JobCoordination>> {
        Box::pin(async move { self.coordination.lock().unwrap().clone() })
    }

    fn adopt_remote_completion<'a>(&'a self, _heads: &'a Heads, _units: &'a [WorkUnit]) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.adopted.fetch_add(1, Ordering::SeqCst);
            let at = self.watched_now.lock().unwrap().clone();
            self.store.finished(&self.name, "u", at, 0);
        })
    }

    fn before_coordinated_complete<'a>(&'a self, _run: JobRun) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.before_complete.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
    }
}

struct FakeLease {
    valid: AtomicBool,
    completed: AtomicUsize,
    released: AtomicUsize,
    listeners: Arc<Listeners>,
}

impl FakeLease {
    fn new() -> Arc<FakeLease> {
        Arc::new(FakeLease { valid: AtomicBool::new(true), completed: AtomicUsize::new(0), released: AtomicUsize::new(0), listeners: Listeners::new() })
    }

    fn lose(&self) {
        self.valid.store(false, Ordering::SeqCst);
        self.listeners.notify();
    }
}

impl CoordinatedLease for FakeLease {
    fn valid(&self) -> bool {
        self.valid.load(Ordering::SeqCst)
    }

    fn listen(&self, f: Callback) -> Listening {
        self.listeners.add(f)
    }

    fn complete(&self) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async move {
            if !self.valid() {
                return Err("lost".into());
            }
            self.completed.fetch_add(1, Ordering::SeqCst);
            self.valid.store(false, Ordering::SeqCst);
            Ok(())
        })
    }

    fn release(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.released.fetch_add(1, Ordering::SeqCst);
            self.valid.store(false, Ordering::SeqCst);
        })
    }
}

struct FakeCoordinator {
    answer: Box<dyn Fn() -> CoordinatedClaim + Send + Sync>,
    claimed: Mutex<Vec<JobCoordination>>,
}

impl JobCoordinator for FakeCoordinator {
    fn claim<'a>(&'a self, work: &'a JobCoordination) -> BoxFuture<'a, Result<CoordinatedClaim, String>> {
        Box::pin(async move {
            self.claimed.lock().unwrap().push(work.clone());
            Ok((self.answer)())
        })
    }
}

fn local(h: &Heads) -> Option<String> {
    h.local.clone()
}

fn confirmed(h: &Heads) -> Option<String> {
    h.confirmed.clone()
}

fn heads(confirmed: &str, local: &str) -> Heads {
    Heads { confirmed: Some(confirmed.into()), local: Some(local.into()) }
}

/// The setup every test shares (`setUp`).
struct World {
    heads: Arc<Mutex<Heads>>,
    store: Arc<JobStore>,
    log: Arc<Mutex<Vec<String>>>,
    tracker: Arc<Tracker>,
}

impl World {
    fn new() -> World {
        World { heads: Arc::new(Mutex::new(heads("C1", "L1"))), store: Arc::new(JobStore::in_memory()), log: Arc::new(Mutex::new(Vec::new())), tracker: Arc::new(Tracker::default()) }
    }

    fn options(&self, settle: Duration) -> SchedulerOptions {
        let shared = self.heads.clone();
        let mut options = SchedulerOptions::new(
            Arc::new(move || {
                let h = shared.lock().unwrap().clone();
                Box::pin(async move { Ok(h) })
            }),
            self.store.clone(),
            tokio::runtime::Handle::current(),
        );
        options.settle = settle;
        options
    }

    fn scheduler(&self) -> Arc<JobScheduler> {
        JobScheduler::new(self.options(Duration::ZERO))
    }

    fn job(&self, name: &str) -> Arc<FakeJob> {
        self.job_with(name, None, local)
    }

    fn job_with(&self, name: &str, gate: Option<Arc<dyn JobGate>>, watch: fn(&Heads) -> Option<String>) -> Arc<FakeJob> {
        let at = watch(&self.heads.lock().unwrap());
        Arc::new(FakeJob {
            name: name.into(),
            gate: gate.unwrap_or_else(|| Toggle::new(None, false)),
            store: self.store.clone(),
            watch,
            log: self.log.clone(),
            tracker: self.tracker.clone(),
            body: Mutex::new(None),
            runs: AtomicUsize::new(0),
            asked: AtomicUsize::new(0),
            quiet: AtomicBool::new(false),
            coordination: Mutex::new(None),
            adopted: AtomicUsize::new(0),
            before_complete: AtomicUsize::new(0),
            start: Mutex::new(None),
            watched_now: Mutex::new(at),
        })
    }

    fn set_heads(&self, confirmed: &str, local: &str) {
        *self.heads.lock().unwrap() = heads(confirmed, local);
    }

    fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }
}

async fn sleep_ms(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

#[test]
fn the_job_store_keeps_what_each_unit_finished_across_launches_and_a_damaged_file_means_none() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("jobs.json");
    let first = JobStore::load(file.clone());
    assert_eq!(first.of("faces", "Photos").done_at, None);
    first.finished("faces", "Photos", Some("abc".into()), 3);
    first.failed("mirror", "a", "offline");

    let second = JobStore::load(file.clone());
    assert_eq!(second.of("faces", "Photos").done_at.as_deref(), Some("abc"));
    assert_eq!(second.of("faces", "Photos").backlog, 3);
    assert!(second.of("faces", "Photos").last_run.is_some());
    assert_eq!(second.of("mirror", "a").last_error.as_deref(), Some("offline"));
    assert_eq!(second.of("faces", "Other").done_at, None);

    second.forget("faces", Some("Photos"));
    assert_eq!(second.of("faces", "Photos").done_at, None);

    std::fs::write(&file, "not json").unwrap();
    assert_eq!(JobStore::load(file).of("faces", "Photos").done_at, None);
}

#[test]
fn the_power_gate_is_held_on_battery_or_in_low_power_mode_and_run_now_opens_it() {
    let policy = PowerPolicy::new();
    policy.set(true, false);
    let gate = PowerGate::new(policy.clone(), Arc::new(|| true));
    assert_eq!(gate.held_reason(false).as_deref(), Some("Waiting for the charger"));
    assert_eq!(gate.held_reason(true), None);
    policy.set(false, true);
    assert_eq!(gate.held_reason(false).as_deref(), Some("Waiting for Low Power Mode to end"));
    policy.set(false, false);
    assert_eq!(gate.held_reason(false), None);
}

#[test]
fn the_power_gate_lets_a_job_run_on_battery_when_it_does_not_require_the_charger() {
    let policy = PowerPolicy::new();
    policy.set(true, false);
    let gate = PowerGate::new(policy, Arc::new(|| false));
    assert_eq!(gate.held_reason(false), None);
}

#[test]
fn a_conserving_power_gate_holds_only_while_conserve_energy_on_battery_is_on() {
    let policy = PowerPolicy::new();
    policy.set(true, false);
    let gate = PowerGate::when_conserving(policy.clone());
    assert_eq!(gate.held_reason(false), None);
    policy.set_conserve_setting(true);
    assert_eq!(gate.held_reason(false).as_deref(), Some("Waiting for the charger"));
    assert_eq!(gate.held_reason(true), None);
    policy.set(false, true);
    assert_eq!(gate.held_reason(false).as_deref(), Some("Waiting for Low Power Mode to end"));
    policy.set_conserve_setting(false);
    assert_eq!(gate.held_reason(false), None);
}

#[test]
fn the_power_gate_tells_its_listeners_when_the_charger_goes_in() {
    let policy = PowerPolicy::new();
    policy.set(true, false);
    let gate = PowerGate::new(policy.clone(), Arc::new(|| true));
    let told = Arc::new(AtomicUsize::new(0));
    let counter = told.clone();
    let _listening = gate.listen(Arc::new(move || {
        counter.fetch_add(1, Ordering::SeqCst);
    }));
    policy.set(false, false);
    assert!(told.load(Ordering::SeqCst) > 0);
}

#[test]
fn all_gates_must_be_open_reporting_the_first_that_is_not() {
    let off: Arc<dyn JobGate> = SettingGate::new(Arc::new(|| false));
    let held: Arc<dyn JobGate> = Toggle::new(Some("Waiting for the charger"), false);
    let open = || -> Arc<dyn JobGate> { Toggle::new(None, false) };
    assert_eq!(AllGates(vec![off, held.clone()]).held_reason(false).as_deref(), Some("Off"));
    assert_eq!(AllGates(vec![open(), held]).held_reason(false).as_deref(), Some("Waiting for the charger"));
    assert_eq!(AllGates(vec![open(), open()]).held_reason(false), None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn jobs_run_in_the_order_they_were_registered_one_at_a_time() {
    let w = World::new();
    let scheduler = w.scheduler();
    for name in ["faces", "duplicates", "deleted", "mirror"] {
        let job = w.job(name);
        job.body(|_| Box::pin(async {
            tokio::task::yield_now().await;
            Ok(())
        }));
        scheduler.register(job);
    }
    scheduler.start();
    scheduler.when_idle().await;
    assert_eq!(w.log(), ["start faces", "end faces", "start duplicates", "end duplicates", "start deleted", "end deleted", "start mirror", "end mirror"]);
    assert_eq!(w.tracker.max.load(Ordering::SeqCst), 1);
    scheduler.dispose();
}

fn coordinated(w: &World, answer: impl Fn() -> CoordinatedClaim + Send + Sync + 'static) -> (Arc<JobScheduler>, Arc<FakeCoordinator>) {
    let coordinator = Arc::new(FakeCoordinator { answer: Box::new(answer), claimed: Mutex::new(Vec::new()) });
    let mut options = w.options(Duration::ZERO);
    options.coordinator = Some(coordinator.clone());
    (JobScheduler::new(options), coordinator)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn coordination_claims_publishes_completion_and_releases_a_successful_pass() {
    let w = World::new();
    let lease = FakeLease::new();
    let granted = lease.clone();
    let (scheduler, coordinator) = coordinated(&w, move || CoordinatedClaim::Granted(granted.clone()));
    let faces = w.job("faces");
    *faces.coordination.lock().unwrap() = Some(JobCoordination::new("faces-v1", "photos-1"));
    scheduler.register(faces.clone());
    scheduler.start();
    scheduler.when_idle().await;
    assert_eq!(faces.runs(), 1);
    assert_eq!(faces.before_complete.load(Ordering::SeqCst), 1);
    assert_eq!(lease.completed.load(Ordering::SeqCst), 1);
    assert_eq!(lease.released.load(Ordering::SeqCst), 1);
    let claimed = coordinator.claimed.lock().unwrap().clone();
    assert_eq!(claimed, [JobCoordination::new("faces-v1", "photos-1")]);
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn coordination_adopts_an_exact_remote_completion_without_executing() {
    let w = World::new();
    let (scheduler, _) = coordinated(&w, || CoordinatedClaim::Complete);
    let faces = w.job("faces");
    *faces.coordination.lock().unwrap() = Some(JobCoordination::new("faces-v1", "photos-1"));
    scheduler.register(faces.clone());
    scheduler.start();
    scheduler.when_idle().await;
    assert_eq!(faces.runs(), 0);
    assert_eq!(faces.adopted.load(Ordering::SeqCst), 1);
    assert_eq!(w.store.of("faces", "u").done_at.as_deref(), Some("L1"));
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unavailable_lease_service_waits_that_job_and_continues_the_queue() {
    let w = World::new();
    let (scheduler, _) = coordinated(&w, || CoordinatedClaim::Unavailable(Duration::from_secs(30)));
    let faces = w.job("faces");
    *faces.coordination.lock().unwrap() = Some(JobCoordination::new("faces-v1", "photos-1"));
    let deleted = w.job("deleted");
    scheduler.register(faces.clone());
    scheduler.register(deleted.clone());
    scheduler.start();
    scheduler.when_idle().await;
    assert_eq!(faces.runs(), 0);
    assert_eq!(scheduler.status_of("faces").note.as_deref(), Some("Waiting for lease service"));
    assert_eq!(deleted.runs(), 1);
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lost_lease_cancels_the_pass_and_is_never_completed() {
    let w = World::new();
    let lease = FakeLease::new();
    let granted = lease.clone();
    let (scheduler, _) = coordinated(&w, move || CoordinatedClaim::Granted(granted.clone()));
    let (entered, leave) = (Latch::new(), Latch::new());
    let continued = Arc::new(AtomicBool::new(true));
    let faces = w.job("faces");
    *faces.coordination.lock().unwrap() = Some(JobCoordination::new("faces-v1", "photos-1"));
    {
        let (entered, leave, continued) = (entered.clone(), leave.clone(), continued.clone());
        faces.body(move |run| {
            let (entered, leave, continued) = (entered.clone(), leave.clone(), continued.clone());
            Box::pin(async move {
                entered.complete();
                leave.wait().await;
                continued.store(run.should_continue(), Ordering::SeqCst);
                Ok(())
            })
        });
    }
    scheduler.register(faces);
    scheduler.start();
    entered.wait().await;
    lease.lose();
    leave.complete();
    scheduler.when_idle().await;
    assert!(!continued.load(Ordering::SeqCst));
    assert_eq!(lease.completed.load(Ordering::SeqCst), 0);
    assert_eq!(lease.released.load(Ordering::SeqCst), 1);
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_gate_that_follows_the_scheduler_does_not_keep_it_running_passes() {
    let w = World::new();
    let scheduler = w.scheduler();
    let echo = Toggle::new(None, false);
    let relay = echo.clone();
    let _listening = scheduler.listen(Arc::new(move || relay.set(None)));
    let faces = w.job_with("faces", Some(echo), local);
    w.store.finished("faces", "u", Some("L1".into()), 0);
    scheduler.register(faces.clone());
    scheduler.register(w.job("duplicates"));
    scheduler.start();
    scheduler.when_idle().await;
    let settled = faces.asked.load(Ordering::SeqCst);
    sleep_ms(200).await;
    scheduler.when_idle().await;
    assert_eq!(faces.asked.load(Ordering::SeqCst), settled);
    assert!(settled < 10);
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_job_with_nothing_to_do_is_skipped_and_never_run() {
    let w = World::new();
    let scheduler = w.scheduler();
    let done = w.job("faces");
    w.store.finished("faces", "u", Some("L1".into()), 0);
    scheduler.register(done.clone());
    scheduler.register(w.job("duplicates"));
    scheduler.start();
    scheduler.when_idle().await;
    assert_eq!(done.runs(), 0);
    assert_eq!(w.log(), ["start duplicates", "end duplicates"]);
    assert_eq!(scheduler.status_of("faces").state, JobState::Idle);
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_held_job_waits_with_its_reason_the_others_still_run_and_it_runs_when_its_gate_opens() {
    let w = World::new();
    let scheduler = w.scheduler();
    let charger = Toggle::new(Some("Waiting for the charger"), false);
    let faces = w.job_with("faces", Some(charger.clone()), local);
    scheduler.register(faces.clone());
    scheduler.register(w.job("duplicates"));
    scheduler.start();
    scheduler.when_idle().await;
    assert_eq!(faces.runs(), 0);
    assert_eq!(scheduler.status_of("faces").state, JobState::Waiting);
    assert_eq!(scheduler.status_of("faces").note.as_deref(), Some("Waiting for the charger"));
    assert_eq!(w.log(), ["start duplicates", "end duplicates"]);

    charger.set(None);
    scheduler.when_idle().await;
    assert_eq!(faces.runs(), 1);
    assert_eq!(scheduler.status_of("faces").state, JobState::Idle);
    assert_eq!(w.log().iter().filter(|e| *e == "start duplicates").count(), 1);
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_push_of_pending_changes_does_not_run_a_local_head_job_but_a_confirmed_head_job_runs() {
    let w = World::new();
    let scheduler = w.scheduler();
    let faces = w.job("faces");
    let mirror = w.job_with("mirror", None, confirmed);
    scheduler.register(faces.clone());
    scheduler.register(mirror.clone());
    scheduler.start();
    scheduler.when_idle().await;
    assert_eq!((faces.runs(), mirror.runs()), (1, 1));

    w.set_heads("C2", "L1");
    faces.watched("L1");
    mirror.watched("C2");
    scheduler.heads_changed();
    scheduler.when_idle().await;
    assert_eq!((faces.runs(), mirror.runs()), (1, 2));
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn another_devices_commit_moves_the_local_head_and_runs_both() {
    let w = World::new();
    let scheduler = w.scheduler();
    let faces = w.job("faces");
    scheduler.register(faces.clone());
    scheduler.start();
    scheduler.when_idle().await;
    w.set_heads("C2", "L2");
    faces.watched("L2");
    scheduler.heads_changed();
    scheduler.when_idle().await;
    assert_eq!(faces.runs(), 2);
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_head_that_moves_during_a_run_does_not_interrupt_it_and_the_queue_runs_again_after() {
    let w = World::new();
    let scheduler = w.scheduler();
    let release = Latch::new();
    let mirror = w.job_with("mirror", None, confirmed);
    let faces = w.job("faces");
    {
        let release = release.clone();
        faces.body(move |_| {
            let release = release.clone();
            Box::pin(async move {
                release.wait().await;
                Ok(())
            })
        });
    }
    scheduler.register(mirror.clone());
    scheduler.register(faces.clone());
    scheduler.start();
    sleep_ms(10).await;
    assert_eq!(scheduler.running_job().as_deref(), Some("faces"));

    w.set_heads("C2", "L2");
    faces.watched("L2");
    mirror.watched("C2");
    scheduler.heads_changed();
    sleep_ms(10).await;
    assert_eq!(w.log(), ["start mirror", "end mirror", "start faces"]);

    release.complete();
    scheduler.when_idle().await;
    assert_eq!(faces.runs(), 2);
    assert_eq!(mirror.runs(), 2);
    assert_eq!(w.tracker.max.load(Ordering::SeqCst), 1);
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failing_job_is_marked_failed_the_next_still_runs_and_it_is_tried_at_the_next_pass() {
    let w = World::new();
    let scheduler = w.scheduler();
    let fail = Arc::new(AtomicBool::new(true));
    let faces = w.job("faces");
    {
        let fail = fail.clone();
        faces.body(move |_| {
            let fail = fail.load(Ordering::SeqCst);
            Box::pin(async move { if fail { Err("boom".into()) } else { Ok(()) } })
        });
    }
    let dupes = w.job("duplicates");
    scheduler.register(faces.clone());
    scheduler.register(dupes.clone());
    scheduler.start();
    scheduler.when_idle().await;
    assert_eq!(scheduler.status_of("faces").state, JobState::Failed);
    assert!(scheduler.status_of("faces").note.unwrap().contains("boom"));
    assert!(w.store.of("faces", "u").last_error.unwrap().contains("boom"));
    assert_eq!(dupes.runs(), 1);

    fail.store(false, Ordering::SeqCst);
    scheduler.heads_changed();
    scheduler.when_idle().await;
    assert_eq!(faces.runs(), 2);
    assert_eq!(scheduler.status_of("faces").state, JobState::Idle);
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_head_change_that_fails_to_load_the_heads_leaves_the_queue_alone() {
    let w = World::new();
    let faces = w.job("faces");
    let fail = Arc::new(AtomicBool::new(true));
    let (shared, failing) = (w.heads.clone(), fail.clone());
    let mut options = SchedulerOptions::new(
        Arc::new(move || {
            let result = if failing.load(Ordering::SeqCst) { Err("no heads".to_string()) } else { Ok(shared.lock().unwrap().clone()) };
            Box::pin(async move { result })
        }),
        w.store.clone(),
        tokio::runtime::Handle::current(),
    );
    options.settle = Duration::ZERO;
    let scheduler = JobScheduler::new(options);
    scheduler.register(faces.clone());
    scheduler.start();
    scheduler.when_idle().await;
    assert_eq!(faces.runs(), 0);

    fail.store(false, Ordering::SeqCst);
    scheduler.heads_changed();
    scheduler.when_idle().await;
    assert_eq!(faces.runs(), 1);
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn run_now_opens_the_power_checks_but_not_the_others() {
    let w = World::new();
    let scheduler = w.scheduler();
    let power: Arc<dyn JobGate> = Toggle::new(Some("Waiting for the charger"), true);
    let setting: Arc<dyn JobGate> = SettingGate::new(Arc::new(|| false));
    let faces = w.job_with("faces", Some(Arc::new(AllGates(vec![power, setting]))), local);
    scheduler.register(faces.clone());
    scheduler.start();
    scheduler.when_idle().await;
    scheduler.run_now("faces");
    scheduler.when_idle().await;
    assert_eq!(faces.runs(), 0);
    assert_eq!(scheduler.status_of("faces").note.as_deref(), Some("Off"));
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn run_now_runs_a_held_job_once_then_holds_it_again() {
    let w = World::new();
    let scheduler = w.scheduler();
    let policy = PowerPolicy::new();
    policy.set(true, false);
    let faces = w.job_with("faces", Some(PowerGate::new(policy, Arc::new(|| true))), local);
    scheduler.register(faces.clone());
    scheduler.start();
    scheduler.when_idle().await;
    assert_eq!(faces.runs(), 0);
    assert_eq!(scheduler.status_of("faces").note.as_deref(), Some("Waiting for the charger"));

    scheduler.run_now("faces");
    scheduler.when_idle().await;
    assert_eq!(faces.runs(), 1);

    w.set_heads("C2", "L2");
    faces.watched("L2");
    scheduler.heads_changed();
    scheduler.when_idle().await;
    assert_eq!(faces.runs(), 1);
    assert_eq!(scheduler.status_of("faces").state, JobState::Waiting);
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn run_now_and_wait_returns_once_the_pass_has_ended() {
    let w = World::new();
    let scheduler = w.scheduler();
    let release = Latch::new();
    let faces = w.job("faces");
    {
        let release = release.clone();
        faces.body(move |_| {
            let release = release.clone();
            Box::pin(async move {
                release.wait().await;
                Ok(())
            })
        });
    }
    let off: Arc<dyn JobGate> = SettingGate::new(Arc::new(|| false));
    let duplicates = w.job_with("duplicates", Some(off), local);
    scheduler.register(faces.clone());
    scheduler.register(duplicates.clone());
    let cancel = CancelToken::new();
    let within = |f| tokio::time::timeout(Duration::from_secs(5), f);

    within(scheduler.run_now_and_wait("faces", &cancel)).await.expect("not started: no wait");
    scheduler.start();
    let waiting = {
        let (scheduler, cancel) = (scheduler.clone(), cancel.clone());
        tokio::spawn(async move { scheduler.run_now_and_wait("faces", &cancel).await })
    };
    sleep_ms(50).await;
    assert_eq!(scheduler.status_of("faces").state, JobState::Running);
    assert!(!waiting.is_finished(), "still running: still waiting");
    release.complete();
    tokio::time::timeout(Duration::from_secs(5), waiting).await.expect("the pass ended").unwrap();
    assert_ne!(scheduler.status_of("faces").state, JobState::Running);
    scheduler.when_idle().await;

    let stalled = CancelToken::new();
    let release_again = Latch::new();
    {
        let release_again = release_again.clone();
        faces.body(move |_| {
            let release_again = release_again.clone();
            Box::pin(async move {
                release_again.wait().await;
                Ok(())
            })
        });
    }
    let waiting = {
        let (scheduler, stalled) = (scheduler.clone(), stalled.clone());
        tokio::spawn(async move { scheduler.run_now_and_wait("faces", &stalled).await })
    };
    sleep_ms(50).await;
    stalled.cancel();
    tokio::time::timeout(Duration::from_secs(5), waiting).await.expect("cancelled: no longer waiting").unwrap();
    release_again.complete();
    scheduler.when_idle().await;

    within(scheduler.run_now_and_wait("duplicates", &cancel)).await.expect("held by its setting");
    assert_eq!(duplicates.runs(), 0);
    within(scheduler.run_now_and_wait("nothing", &cancel)).await.expect("no such job");
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn run_now_goes_first_when_another_job_is_running() {
    let w = World::new();
    let scheduler = w.scheduler();
    let release = Latch::new();
    let faces = w.job("faces");
    {
        let release = release.clone();
        faces.body(move |_| {
            let release = release.clone();
            Box::pin(async move {
                release.wait().await;
                Ok(())
            })
        });
    }
    scheduler.register(faces);
    scheduler.register(w.job("duplicates"));
    scheduler.register(w.job_with("mirror", Some(Toggle::new(Some("Waiting for the charger"), true)), local));
    scheduler.start();
    sleep_ms(10).await;
    scheduler.run_now("mirror");
    release.complete();
    scheduler.when_idle().await;
    let starts: Vec<String> = w.log().into_iter().filter(|e| e.starts_with("start")).collect();
    assert_eq!(starts, ["start faces", "start mirror", "start duplicates"]);
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_ends_the_pass_between_items_and_keeps_the_job_able_to_run_later() {
    let w = World::new();
    let scheduler = w.scheduler();
    let started = Latch::new();
    let items = Arc::new(AtomicUsize::new(0));
    let faces = w.job("faces");
    {
        let (started, items) = (started.clone(), items.clone());
        faces.body(move |run| {
            let (started, items) = (started.clone(), items.clone());
            Box::pin(async move {
                while run.should_continue() {
                    items.fetch_add(1, Ordering::SeqCst);
                    started.complete();
                    sleep_ms(1).await;
                }
                Ok(())
            })
        });
    }
    scheduler.register(faces);
    scheduler.start();
    started.wait().await;
    scheduler.stop("faces");
    scheduler.when_idle().await;
    assert!(items.load(Ordering::SeqCst) > 0);
    assert_eq!(scheduler.status_of("faces").state, JobState::Idle);
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_job_stops_between_items_when_its_gate_closes_mid_run() {
    let w = World::new();
    let scheduler = w.scheduler();
    let gate = Toggle::new(None, false);
    let items = Arc::new(AtomicUsize::new(0));
    let faces = w.job_with("faces", Some(gate.clone()), local);
    {
        let (gate, items) = (gate.clone(), items.clone());
        faces.body(move |run| {
            let (gate, items) = (gate.clone(), items.clone());
            Box::pin(async move {
                while run.should_continue() {
                    if items.fetch_add(1, Ordering::SeqCst) + 1 == 3 {
                        gate.set(Some("Waiting for the charger"));
                    }
                    tokio::task::yield_now().await;
                }
                Ok(())
            })
        });
    }
    scheduler.register(faces);
    scheduler.start();
    scheduler.when_idle().await;
    assert_eq!(items.load(Ordering::SeqCst), 3);
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_burst_of_head_changes_inside_the_settle_is_one_pass() {
    let w = World::new();
    let scheduler = JobScheduler::new(w.options(Duration::from_millis(40)));
    let mirror = w.job_with("mirror", None, confirmed);
    scheduler.register(mirror.clone());
    scheduler.start();
    scheduler.when_idle().await;
    assert_eq!(mirror.runs(), 1);
    for i in 2..7 {
        w.set_heads(&format!("C{i}"), &format!("L{i}"));
        mirror.watched(&format!("C{i}"));
        scheduler.heads_changed();
        sleep_ms(5).await;
    }
    assert_eq!(mirror.runs(), 1);
    scheduler.when_idle().await;
    assert_eq!(mirror.runs(), 2);
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_head_change_just_after_start_does_not_hold_the_first_pass_back() {
    let w = World::new();
    let scheduler = JobScheduler::new(w.options(Duration::from_secs(30)));
    let faces = w.job("faces");
    scheduler.register(faces.clone());
    scheduler.start();
    scheduler.heads_changed();
    sleep_ms(50).await;
    assert_eq!(faces.runs(), 1);
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_processing_window_runs_every_job_once_with_the_power_checks_open_and_resolves_when_done() {
    let w = World::new();
    let scheduler = JobScheduler::new(w.options(Duration::from_secs(30)));
    let faces = w.job_with("faces", Some(Toggle::new(Some("Waiting for the charger"), true)), local);
    let mirror = w.job_with("mirror", Some(Toggle::new(Some("Off"), false)), local);
    scheduler.register(faces.clone());
    scheduler.register(mirror.clone());
    tokio::time::timeout(Duration::from_secs(5), scheduler.run_window()).await.unwrap();
    assert_eq!(faces.runs(), 1);
    assert_eq!(mirror.runs(), 0);
    assert_eq!(scheduler.status_of("mirror").note.as_deref(), Some("Off"));
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_all_ends_the_running_job_between_items_and_drops_the_rest() {
    let w = World::new();
    let scheduler = w.scheduler();
    let started = Latch::new();
    let faces = w.job("faces");
    {
        let started = started.clone();
        faces.body(move |run| {
            let started = started.clone();
            Box::pin(async move {
                started.complete();
                while run.should_continue() {
                    sleep_ms(1).await;
                }
                Ok(())
            })
        });
    }
    scheduler.register(faces.clone());
    scheduler.register(w.job("mirror"));
    let window = {
        let scheduler = scheduler.clone();
        tokio::spawn(async move { scheduler.run_window().await })
    };
    started.wait().await;
    scheduler.stop_all();
    tokio::time::timeout(Duration::from_secs(5), window).await.unwrap().unwrap();
    assert_eq!(faces.runs(), 1);
    scheduler.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_runs_before_start_whatever_the_gates_do() {
    let w = World::new();
    let scheduler = w.scheduler();
    let gate = Toggle::new(Some("Off"), false);
    let faces = w.job_with("faces", Some(gate.clone()), local);
    scheduler.register(faces.clone());
    gate.set(None);
    scheduler.heads_changed();
    scheduler.when_idle().await;
    assert_eq!(faces.runs(), 0);
    scheduler.dispose();
}

fn with_activities(w: &World) -> (Arc<JobScheduler>, Arc<ActivityRegistry>) {
    let registry = ActivityRegistry::new();
    let mut options = w.options(Duration::ZERO);
    options.activities = Some(registry.clone());
    (JobScheduler::new(options), registry)
}

fn states(registry: &ActivityRegistry, state: ActivityState) -> Vec<String> {
    registry.all().into_iter().filter(|a| a.state == state).map(|a| a.description).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn activities_jobs_waiting_behind_the_running_one_are_queued_in_run_order() {
    let w = World::new();
    let (queued, registry) = with_activities(&w);
    let gate = Latch::new();
    let faces = w.job("faces");
    {
        let gate = gate.clone();
        faces.body(move |_| {
            let gate = gate.clone();
            Box::pin(async move {
                gate.wait().await;
                Ok(())
            })
        });
    }
    queued.register(faces);
    queued.register(w.job("duplicates"));
    queued.register(w.job("deleted"));
    queued.start();
    sleep_ms(50).await;
    assert_eq!(states(&registry, ActivityState::Running), ["Running faces"]);
    assert_eq!(states(&registry, ActivityState::Queued), ["Running duplicates", "Running deleted"]);
    assert_eq!(registry.by_id("job:duplicates:u").unwrap().waiting_for.as_deref(), Some("After Running faces"));
    assert_eq!(registry.by_id("job:deleted:u").unwrap().waiting_for.as_deref(), Some("After Running duplicates"));
    assert_eq!(registry.by_id("job:duplicates:u").unwrap().progress, ActivityProgress::None);

    gate.complete();
    queued.when_idle().await;
    assert!(states(&registry, ActivityState::Queued).is_empty());
    assert!(states(&registry, ActivityState::Running).is_empty());
    queued.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_start_gate_keeps_a_job_queued_with_the_reason_until_it_opens() {
    let w = World::new();
    let (queued, registry) = with_activities(&w);
    let sending = Toggle::new(Some("Waiting for your changes to finish syncing"), false);
    let faces = w.job("faces");
    *faces.start.lock().unwrap() = Some(sending.clone());
    queued.register(faces);
    queued.start();
    queued.when_idle().await;
    assert_eq!(states(&registry, ActivityState::Queued), ["Running faces"]);
    assert_eq!(registry.by_id("job:faces:u").unwrap().waiting_for.as_deref(), Some("Waiting for your changes to finish syncing"));
    assert!(w.log().is_empty());

    sending.set(None);
    queued.when_idle().await;
    assert_eq!(w.log(), ["start faces", "end faces"]);
    queued.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn run_now_opens_a_start_gate() {
    let w = World::new();
    let (queued, _registry) = with_activities(&w);
    let faces = w.job("faces");
    *faces.start.lock().unwrap() = Some(Toggle::new(Some("busy"), true));
    queued.register(faces.clone());
    queued.start();
    queued.when_idle().await;
    assert_eq!(faces.runs(), 0);
    queued.run_now("faces");
    queued.when_idle().await;
    assert_eq!(faces.runs(), 1);
    queued.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closing_the_start_gate_while_the_job_runs_does_not_stop_it() {
    let w = World::new();
    let (queued, _registry) = with_activities(&w);
    let sending = Toggle::new(None, false);
    let release = Latch::new();
    let continued = Arc::new(AtomicBool::new(true));
    let faces = w.job("faces");
    *faces.start.lock().unwrap() = Some(sending.clone());
    {
        let (sending, release, continued) = (sending.clone(), release.clone(), continued.clone());
        faces.body(move |run| {
            let (sending, release, continued) = (sending.clone(), release.clone(), continued.clone());
            Box::pin(async move {
                sending.set(Some("busy"));
                release.wait().await;
                continued.store(run.should_continue(), Ordering::SeqCst);
                Ok(())
            })
        });
    }
    queued.register(faces);
    queued.start();
    sleep_ms(50).await;
    release.complete();
    queued.when_idle().await;
    assert!(continued.load(Ordering::SeqCst));
    queued.dispose();
}

/// What a job registered as quiet shows while it runs (`shownWhileRunning`), with the diff size
/// answering `changed`; also what was asked of the diff.
async fn shown_while_running(w: &World, changed: usize, seeded: bool, quiet: bool, name: &str) -> (Vec<String>, Vec<(String, String, usize)>, Arc<ActivityRegistry>) {
    let registry = ActivityRegistry::new();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut options = w.options(Duration::ZERO);
    options.activities = Some(registry.clone());
    let record = asked.clone();
    options.diff_size = Some(Arc::new(move |old, new, limit| {
        record.lock().unwrap().push((old, new, limit));
        Box::pin(async move { Ok(changed) })
    }));
    let quietly = JobScheduler::new(options);
    if seeded {
        w.store.put(name, "~root", JobRecord::done_at("L0"));
    }
    let shown = Arc::new(Mutex::new(Vec::new()));
    let job = w.job(name);
    job.quiet.store(quiet, Ordering::SeqCst);
    {
        let (registry, shown) = (registry.clone(), shown.clone());
        job.body(move |_| {
            let all: Vec<String> = registry.all().into_iter().map(|a| a.description).collect();
            shown.lock().unwrap().extend(all);
            Box::pin(async { Ok(()) })
        });
    }
    quietly.register(job);
    quietly.start();
    quietly.when_idle().await;
    quietly.dispose();
    let shown = shown.lock().unwrap().clone();
    let asked = asked.lock().unwrap().clone();
    (shown, asked, registry)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_job_is_not_listed_when_the_commit_changed_10_entries_or_fewer() {
    let w = World::new();
    let (shown, asked, registry) = shown_while_running(&w, 10, true, true, "faces").await;
    assert!(shown.is_empty());
    assert_eq!(asked, [("L0".to_string(), "L1".to_string(), 11)]);
    assert!(registry.all().is_empty());
    assert_eq!(w.store.of("faces", "~root").done_at.as_deref(), Some("L1"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_job_is_listed_when_the_commit_changed_more_than_10() {
    let w = World::new();
    let (shown, _, _) = shown_while_running(&w, 11, true, true, "faces").await;
    assert_eq!(shown, ["Running faces"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_job_with_no_record_of_where_it_caught_up_is_listed() {
    let w = World::new();
    let (shown, asked, _) = shown_while_running(&w, 0, false, true, "faces").await;
    assert_eq!(shown, ["Running faces"]);
    assert!(asked.is_empty());
    assert_eq!(w.store.of("faces", "~root").done_at.as_deref(), Some("L1"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_job_that_does_not_ask_to_be_quiet_is_always_listed() {
    let w = World::new();
    let (shown, _, _) = shown_while_running(&w, 0, true, false, "mirror").await;
    assert_eq!(shown, ["Running mirror"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_quiet_job_that_fails_is_listed_as_failed() {
    let w = World::new();
    let registry = ActivityRegistry::new();
    let mut options = w.options(Duration::ZERO);
    options.activities = Some(registry.clone());
    options.diff_size = Some(Arc::new(|_, _, _| Box::pin(async { Ok(0) })));
    let quietly = JobScheduler::new(options);
    w.store.put("faces", "~root", JobRecord::done_at("L0"));
    let faces = w.job("faces");
    faces.quiet.store(true, Ordering::SeqCst);
    faces.body(|_| Box::pin(async { Err("boom".to_string()) }));
    quietly.register(faces);
    quietly.start();
    quietly.when_idle().await;
    assert_eq!(states(&registry, ActivityState::Failed), ["Running faces"]);
    quietly.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_held_job_is_queued_with_the_reason_it_has_not_started() {
    let w = World::new();
    let (queued, registry) = with_activities(&w);
    queued.register(w.job_with("faces", Some(Toggle::new(Some("Waiting for the charger"), false)), local));
    queued.start();
    queued.when_idle().await;
    assert_eq!(states(&registry, ActivityState::Queued), ["Running faces"]);
    assert_eq!(registry.by_id("job:faces:u").unwrap().waiting_for.as_deref(), Some("Waiting for the charger"));
    queued.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_job_stays_listed_as_failed_with_its_error() {
    let w = World::new();
    let (queued, registry) = with_activities(&w);
    let faces = w.job("faces");
    faces.body(|_| Box::pin(async { Err("boom".to_string()) }));
    queued.register(faces);
    queued.start();
    queued.when_idle().await;
    assert_eq!(states(&registry, ActivityState::Failed), ["Running faces"]);
    assert!(registry.by_id("job:faces:u").unwrap().error.unwrap().contains("boom"));
    queued.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn run_now_stops_the_running_job_and_puts_the_asked_one_first() {
    let w = World::new();
    let (queued, registry) = with_activities(&w);
    let faces = w.job("faces");
    {
        let runs = Arc::downgrade(&faces);
        faces.body(move |run| {
            let first = runs.upgrade().is_some_and(|f| f.runs() == 1);
            Box::pin(async move {
                if !first {
                    return Ok(());
                }
                run.cancel.cancelled().await;
                Err("stopped".into())
            })
        });
    }
    queued.register(faces);
    queued.register(w.job("duplicates"));
    queued.start();
    sleep_ms(50).await;
    assert_eq!(states(&registry, ActivityState::Running), ["Running faces"]);

    queued.run_now("duplicates");
    queued.when_idle().await;
    let log = w.log();
    let duplicates = log.iter().position(|e| e == "start duplicates").unwrap();
    let last_faces = log.iter().rposition(|e| e == "start faces").unwrap();
    assert!(duplicates < last_faces);
    queued.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_job_that_depends_on_the_device_being_caught_up_is_queued_with_why_until_it_is_then_runs() {
    let w = World::new();
    let (queued, registry) = with_activities(&w);
    let caught_up = DeviceCaughtUpGate::new(CatchUp::Applying);
    let backup = w.job_with("backup", Some(caught_up.clone()), local);
    queued.register(backup.clone());
    queued.start();
    queued.when_idle().await;
    assert_eq!(backup.runs(), 0);
    assert_eq!(registry.by_id("job:backup:u").unwrap().waiting_for.as_deref(), Some("Catching up with your vault"));

    caught_up.set(CatchUp::Unknown);
    queued.when_idle().await;
    assert_eq!(registry.by_id("job:backup:u").unwrap().waiting_for.as_deref(), Some("Waiting to check your vault"));

    caught_up.set(CatchUp::Current);
    queued.when_idle().await;
    assert_eq!(backup.runs(), 1);
    queued.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn run_now_does_not_skip_the_caught_up_gate() {
    let w = World::new();
    let (queued, registry) = with_activities(&w);
    let backup = w.job_with("backup", Some(DeviceCaughtUpGate::new(CatchUp::Applying)), local);
    queued.register(backup.clone());
    queued.start();
    queued.when_idle().await;
    queued.run_now("backup");
    queued.when_idle().await;
    assert_eq!(backup.runs(), 0);
    assert_eq!(registry.by_id("job:backup:u").unwrap().state, ActivityState::Queued);
    queued.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_job_stops_between_items_when_the_device_falls_behind_again() {
    let w = World::new();
    let (queued, _registry) = with_activities(&w);
    let caught_up = DeviceCaughtUpGate::new(CatchUp::Current);
    let backup = w.job_with("backup", Some(caught_up.clone()), local);
    let behind = Arc::new(Mutex::new(None));
    {
        let (caught_up, behind) = (caught_up.clone(), behind.clone());
        backup.body(move |run| {
            caught_up.set(CatchUp::Applying);
            *behind.lock().unwrap() = Some(run.should_continue());
            Box::pin(async { Ok(()) })
        });
    }
    queued.register(backup);
    queued.start();
    queued.when_idle().await;
    assert_eq!(*behind.lock().unwrap(), Some(false));
    queued.dispose();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_suspended_scheduler_ends_the_running_pass_starts_none_and_runs_again_after() {
    let w = World::new();
    let scheduler = w.scheduler();
    let started = Latch::new();
    let faces = w.job("faces");
    {
        let (started, first) = (started.clone(), Arc::new(AtomicBool::new(true)));
        faces.body(move |run| {
            let (started, first) = (started.clone(), first.swap(false, Ordering::SeqCst));
            Box::pin(async move {
                started.complete();
                while first && run.should_continue() {
                    sleep_ms(1).await;
                }
                Ok(())
            })
        });
    }
    scheduler.register(faces.clone());
    scheduler.start();
    started.wait().await;
    tokio::time::timeout(Duration::from_secs(5), scheduler.suspend()).await.unwrap();
    assert_eq!(faces.runs(), 1);
    w.set_heads("C2", "L2");
    scheduler.heads_changed();
    scheduler.poke();
    scheduler.when_idle().await;
    assert_eq!(faces.runs(), 1, "no pass starts while suspended");
    scheduler.unsuspend();
    scheduler.when_idle().await;
    assert_eq!(faces.runs(), 2);
    scheduler.dispose();
}
