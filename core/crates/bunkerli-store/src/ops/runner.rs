use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use serde_json::Value;
use tokio::sync::Notify;

use crate::change::{ChangeSet, Dep};
use crate::edits::{DraftResult, OpEdit, Substitution, Target};
use crate::hub::Subscription;
use crate::lock::{LockGuard, VaultLock};
use crate::ops::context::StepContext;
use crate::ops::db::{self, marks};
use crate::ops::model::*;
use crate::ops::registry::{Drafter, HeadKind, Prepared, Projections, StepRegistry};
use crate::ops::{Progress, Queue, note_changed};
use crate::store::Tx;
use crate::{Error, Result};

const LANES: [&str; 6] = ["core", "none", "cpu", "disk", "network", "host"];

const READY_STEPS_SQL: &str = "
SELECT s.op, s.idx, s.spec FROM steps s INDEXED BY {index}
JOIN operations o ON o.id = s.op
WHERE s.lane = ?1 AND s.state = 'pending' AND s.remaining = 0
  AND o.state = 'open' AND (s.not_before IS NULL OR s.not_before <= ?2)
  AND (?4 IS NULL OR o.scope = ?4)
  AND (s.after_children = 0 OR (o.closed = 1 AND NOT EXISTS (
    SELECT 1 FROM operations child WHERE child.parent = s.op
      AND child.state NOT IN ('finished', 'pushed', 'discarded', 'failed'))))
  AND (s.has_touches = 0 OR (NOT EXISTS (
    SELECT 1 FROM step_touches t JOIN step_touches b INDEXED BY touch_blockers
      ON b.path_key = t.path_key AND b.exact = 1 AND b.op_rowid < s.op_rowid
    JOIN operations bo ON bo.id = b.op
    WHERE t.op = s.op AND t.step = s.idx AND bo.state = 'open')
  AND NOT EXISTS (
    SELECT 1 FROM step_touches t JOIN step_touches b INDEXED BY touch_descendants
      ON b.path_key = t.path_key AND b.op_rowid < s.op_rowid
    JOIN operations bo ON bo.id = b.op
    WHERE t.op = s.op AND t.step = s.idx AND t.exact = 1 AND bo.state = 'open')))
ORDER BY {order} LIMIT ?3";

/// The lock held by the process that runs a scope's operations (all of them without one).
fn lead_lock(scope: Option<&str>) -> String {
    match scope {
        Some(scope) => format!("ops.{scope}"),
        None => "ops".into(),
    }
}

/// How many steps of each resource run at once.
#[derive(Clone, Debug)]
pub struct Limits {
    pub cpu: usize,
    pub disk: usize,
    pub network: usize,
    pub host: usize,
    pub none: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            cpu: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
            disk: 2,
            network: 4,
            host: 2,
            none: 64,
        }
    }
}

impl Limits {
    pub fn of(&self, resource: Resource) -> usize {
        match resource {
            Resource::None => self.none,
            Resource::Cpu => self.cpu,
            Resource::Disk => self.disk,
            Resource::Network => self.network,
            Resource::Host => self.host,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Lane {
    pub concurrency: usize,
    pub max_batch: usize,
}

#[derive(Clone)]
pub struct OpsConfig {
    pub limits: Limits,
    pub lanes: HashMap<String, Lane>,
    pub backoff_base: Duration,
    pub backoff_max: Duration,
    pub staging_dir: Option<PathBuf>,
    pub preview_dir: Option<PathBuf>,
    /// Names this device in conflicted copies.
    pub device_id: String,
    pub paused: bool,
}

impl Default for OpsConfig {
    fn default() -> Self {
        OpsConfig {
            limits: Limits::default(),
            lanes: HashMap::new(),
            backoff_base: Duration::from_secs(5),
            backoff_max: Duration::from_secs(300),
            staging_dir: None,
            preview_dir: None,
            device_id: "device".into(),
            paused: false,
        }
    }
}

/// Where a test may stop the runner dead, as if the process had been killed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrashPoint {
    BeforeRun,
    AfterRun,
    AfterCommit,
}

pub struct TestHooks {
    pub crash_at: Box<dyn Fn(&str, i64, CrashPoint) -> bool + Send + Sync>,
}

/// What runs the steps only the host can: it is told to, and answers with `Ops::step_done` or
/// `Ops::step_failed`.
pub trait HostSteps: Send + Sync + 'static {
    fn run(&self, op: &str, step: i64, step_type: &str, input: Value, optional: bool);
}

#[derive(Default)]
struct State {
    counts: HashMap<Resource, usize>,
    inflight: HashSet<(String, i64)>,
    dirty: HashSet<&'static str>,
    core_busy: bool,
    turn: Option<(String, i64)>,
    bytes: HashMap<String, (i64, i64)>,
    byte_parents: HashMap<String, Option<String>>,
    child_bytes: HashMap<String, (i64, i64)>,
}

pub(crate) struct Inner {
    pub(crate) queue: Queue,
    pub(crate) drafter: Arc<dyn Drafter>,
    pub(crate) config: OpsConfig,
    jitter: Box<dyn Fn() -> f64 + Send + Sync>,
    hooks: Option<TestHooks>,
    host: Option<Arc<dyn HostSteps>>,
    pub(crate) projections: Option<Arc<dyn Projections>>,
    flags: Mutex<Flags>,
    state: Mutex<State>,
    pub(crate) head_lock: Arc<HeadLock>,
    wake: Notify,
    idle: Notify,
    active: AtomicUsize,
    closing: AtomicBool,
    dead: AtomicBool,
    paused: AtomicBool,
    handle: tokio::runtime::Handle,
    /// The `ops` lock (`ops.<scope>` for a scoped queue): held by the one process that runs the
    /// vault's operations, or its scope's.
    lead: Mutex<Option<LockGuard>>,
    locks: Option<VaultLock>,
    leading: tokio::sync::watch::Sender<bool>,
    /// Set while the app is in the background ([`Ops::suspend`]): no step starts and no file lock
    /// is taken.
    suspended: tokio::sync::watch::Sender<bool>,
    /// A task is waiting for the `ops` lock to become the lead.
    seeking: AtomicBool,
    /// Held while steps are being started, so a suspension sees every step that started.
    dispatching: Mutex<()>,
    /// Taken before the `commit` file lock, so a suspension can wait for a commit in flight and
    /// keep new ones from starting.
    commit_gate: Arc<tokio::sync::Mutex<()>>,
    /// The commit gate and the head lock's mutex, held while suspended.
    held: Mutex<Vec<tokio::sync::OwnedMutexGuard<()>>>,
}

/// The `commit` file lock ([`Ops::commit_lock`]).
pub struct CommitGuard {
    _gate: tokio::sync::OwnedMutexGuard<()>,
    _file: Option<LockGuard>,
}

/// The local head, held while a step or a discard reads and moves it. Every process that opens
/// the vault takes the `head` file lock too, so a discard in one never interleaves with a step
/// in the one that runs the operations.
pub(crate) struct HeadLock {
    mutex: Arc<tokio::sync::Mutex<()>>,
    file: Option<VaultLock>,
}

pub(crate) struct HeadGuard {
    _held: tokio::sync::OwnedMutexGuard<()>,
    _file: Option<LockGuard>,
}

impl HeadLock {
    pub(crate) async fn lock_owned(self: Arc<Self>) -> HeadGuard {
        let held = self.mutex.clone().lock_owned().await;
        let file = match self.file.clone() {
            Some(locks) => tokio::task::spawn_blocking(move || locks.acquire("head").ok()).await.ok().flatten(),
            None => None,
        };
        HeadGuard { _held: held, _file: file }
    }
}

/// The runner of a vault's operations: priority then age, with limits per resource, backoff,
/// conditions, and host steps handed to the platform. A scoped queue's runner runs only its scope's
/// operations, so each app works on its own folder of one shared store. Only the process that holds the `ops` lock
/// runs them, because it resets the steps a dead runner left running. Another process that opens
/// the vault ([`Ops::open`]) follows: it queues operations, which the lead runs, and takes over
/// when the lead goes.
#[derive(Clone)]
pub struct Ops {
    pub(crate) inner: Arc<Inner>,
    _watch: Arc<Subscription>,
}

impl std::ops::Deref for Ops {
    type Target = Queue;
    fn deref(&self) -> &Queue {
        &self.inner.queue
    }
}

struct Ready {
    op: String,
    idx: i64,
    spec: Value,
    info: StepInfo,
}

impl Ops {
    pub fn new(
        queue: Queue,
        drafter: Arc<dyn Drafter>,
        lead: LockGuard,
        config: OpsConfig,
        handle: tokio::runtime::Handle,
    ) -> Result<Ops> {
        Self::build(queue, drafter, lead, config, handle, None, None, None, Box::new(|| rand_unit()))
    }

    /// Opens the vault's runner in this process: the lead when no other process runs the
    /// operations, otherwise a follower that becomes the lead once that process lets go.
    pub fn open(
        queue: Queue,
        drafter: Arc<dyn Drafter>,
        locks: VaultLock,
        config: OpsConfig,
        handle: tokio::runtime::Handle,
        host: Option<Arc<dyn HostSteps>>,
        projections: Arc<dyn Projections>,
    ) -> Result<Ops> {
        let t = std::time::Instant::now(); // LAUNCHDBG
        let lead = locks.try_acquire(&lead_lock(queue.scope()))?;
        log::debug!("LAUNCHDBG ops lead lock {}ms", t.elapsed().as_millis()); // LAUNCHDBG
        if lead.is_none() {
            log::info!("another process runs this vault's operations; following it");
        }
        Self::assemble(queue, drafter, lead, Some(locks), config, handle, host, Some(projections), None, Box::new(|| rand_unit()))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build(
        queue: Queue,
        drafter: Arc<dyn Drafter>,
        lead: LockGuard,
        config: OpsConfig,
        handle: tokio::runtime::Handle,
        host: Option<Arc<dyn HostSteps>>,
        projections: Option<Arc<dyn Projections>>,
        hooks: Option<TestHooks>,
        jitter: Box<dyn Fn() -> f64 + Send + Sync>,
    ) -> Result<Ops> {
        Self::assemble(queue, drafter, Some(lead), None, config, handle, host, projections, hooks, jitter)
    }

    #[allow(clippy::too_many_arguments)]
    fn assemble(
        queue: Queue,
        drafter: Arc<dyn Drafter>,
        lead: Option<LockGuard>,
        locks: Option<VaultLock>,
        config: OpsConfig,
        handle: tokio::runtime::Handle,
        host: Option<Arc<dyn HostSteps>>,
        projections: Option<Arc<dyn Projections>>,
        hooks: Option<TestHooks>,
        jitter: Box<dyn Fn() -> f64 + Send + Sync>,
    ) -> Result<Ops> {
        if let Some(core) = config.lanes.get("core") {
            if core.concurrency != 1 {
                return Err(Error::Format("the core lane has exactly one writer".into()));
            }
        }
        let paused = config.paused;
        let inner = Arc::new(Inner {
            queue,
            drafter,
            config,
            jitter,
            hooks,
            host,
            projections,
            flags: Mutex::new(Flags::default()),
            state: Mutex::new(State { dirty: LANES.into_iter().collect(), ..Default::default() }),
            head_lock: Arc::new(HeadLock { mutex: Arc::new(tokio::sync::Mutex::new(())), file: locks.clone() }),
            wake: Notify::new(),
            idle: Notify::new(),
            active: AtomicUsize::new(0),
            closing: AtomicBool::new(false),
            dead: AtomicBool::new(false),
            paused: AtomicBool::new(paused),
            handle,
            leading: tokio::sync::watch::Sender::new(lead.is_some()),
            lead: Mutex::new(None),
            locks,
            suspended: tokio::sync::watch::Sender::new(false),
            seeking: AtomicBool::new(false),
            dispatching: Mutex::new(()),
            commit_gate: Arc::new(tokio::sync::Mutex::new(())),
            held: Mutex::new(Vec::new()),
        });
        if let Some(lead) = lead {
            inner.take_lead(lead)?;
        }
        let weak = Arc::downgrade(&inner);
        let watch = inner.queue.store.subscribe(vec![Dep::Summary], move || {
            if let Some(inner) = weak.upgrade() {
                inner.wake_all();
            }
        });
        Ok(Ops { inner, _watch: Arc::new(watch) })
    }

    pub fn pause(&self) {
        self.inner.paused.store(true, Ordering::SeqCst);
    }

    pub fn resume(&self) {
        self.inner.paused.store(false, Ordering::SeqCst);
        self.inner.wake_all();
    }

    pub fn flags(&self) -> Flags {
        *self.inner.flags.lock().unwrap()
    }

    /// Whether the server refused a blob for storage. Clearing it lets the steps waiting on
    /// [Condition::StorageAvailable] try again; one still refused sets it again.
    pub fn set_storage_full(&self, full: bool) -> Result<()> {
        {
            let mut flags = self.inner.flags.lock().unwrap();
            if flags.storage_full == full {
                return Ok(());
            }
            flags.storage_full = full;
        }
        self.inner.queue.store.write(|tx| {
            tx.summary();
            Ok(())
        })?;
        self.inner.wake_all();
        Ok(())
    }

    /// Tells every process on the store to look at its operations again.
    pub fn wake_lead(&self) -> Result<()> {
        self.inner.queue.store.write(|tx| {
            tx.summary();
            Ok(())
        })
    }

    /// Updates what the host knows about the device. Coming online puts retries to work at once.
    pub fn set_conditions(&self, online: Option<bool>, uploads_allowed: Option<bool>, charging: Option<bool>) -> Result<()> {
        let was_online = {
            let mut flags = self.inner.flags.lock().unwrap();
            let was = flags.online;
            flags.online = online.unwrap_or(flags.online);
            flags.uploads_allowed = uploads_allowed.unwrap_or(flags.uploads_allowed);
            flags.charging = charging.unwrap_or(flags.charging);
            was
        };
        if self.flags().online && !was_online {
            self.inner.queue.store.write(|tx| {
                tx.execute("UPDATE steps SET not_before = NULL WHERE state = 'pending'", [])?;
                Ok(())
            })?;
        }
        self.inner.queue.store.write(|tx| {
            tx.summary();
            Ok(())
        })?;
        self.inner.wake_all();
        Ok(())
    }

    /// The host finished a host step; its output object becomes variables.
    pub fn step_done(&self, op: &str, step: i64, output: &serde_json::Map<String, Value>) -> Result<()> {
        let done = self.inner.queue.store.write(|tx| {
            let state: Option<String> =
                tx.query_row("SELECT state FROM steps WHERE op = ?1 AND idx = ?2", params![op, step], |r| r.get(0)).optional()?;
            if state.as_deref() != Some("running") {
                return Ok(false);
            }
            for (name, value) in output {
                let text = match value {
                    Value::String(s) => s.clone(),
                    other => serde_json::to_string(other)?,
                };
                tx.execute("INSERT OR REPLACE INTO vars (op, name, value) VALUES (?1, ?2, ?3)", params![op, name, text])?;
            }
            tx.execute("UPDATE steps SET state = 'done', error = NULL WHERE op = ?1 AND idx = ?2", params![op, step])?;
            db::try_finish(tx, op)?;
            note_changed(tx, op)?;
            Ok(true)
        })?;
        if done {
            self.inner.unreserve(Resource::Host, op, step);
        }
        Ok(())
    }

    /// The host could not finish a host step. With `retry` it is tried again after a backoff;
    /// without, the operation fails (unless the step is optional).
    pub fn step_failed(&self, op: &str, step: i64, error: &str, retry: bool) -> Result<()> {
        if !retry {
            let spec: Option<String> =
                self.inner.queue.store.read(|db| Ok(db.query_row("SELECT spec FROM steps WHERE op = ?1 AND idx = ?2", params![op, step], |r| r.get(0)).optional()?))?;
            if let Some(spec) = spec {
                let spec: Value = serde_json::from_str(&spec)?;
                let info = self.inner.queue.store.read(|db| self.inner.queue.registry.describe(&spec, db, &self.inner.queue.head))?;
                if info.host_input.is_some() && info.optional {
                    return self.step_done(op, step, &serde_json::Map::new());
                }
            }
        }
        self.inner.step_failed(op, step, error, retry)?;
        self.inner.unreserve(Resource::Host, op, step);
        Ok(())
    }

    /// Runs the scheduler in the background until [`Ops::shutdown`]; a follower first waits to
    /// become the lead.
    pub fn run(&self) -> tokio::task::JoinHandle<()> {
        if self.is_lead() {
            let inner = self.inner.clone();
            return self.inner.handle.spawn(async move { inner.run_loop().await });
        }
        self.seek_lead().unwrap_or_else(|| self.inner.handle.spawn(async {}))
    }

    /// Waits for the `ops` lock and then runs the scheduler, unless a task already waits for it.
    /// A lock got while suspended is let go at once and waited for again after.
    fn seek_lead(&self) -> Option<tokio::task::JoinHandle<()>> {
        let locks = self.inner.locks.clone()?;
        if self.inner.seeking.swap(true, Ordering::SeqCst) {
            return None;
        }
        let weak = Arc::downgrade(&self.inner);
        let name = lead_lock(self.inner.queue.scope());
        let mut awake = self.inner.suspended.subscribe();
        Some(self.inner.handle.spawn(async move {
            loop {
                if awake.wait_for(|suspended| !*suspended).await.is_err() {
                    return;
                }
                let (send, got) = tokio::sync::oneshot::channel();
                let (locks, name, suspended) = (locks.clone(), name.clone(), awake.clone());
                std::thread::spawn(move || {
                    let lead = locks.acquire(&name).map(|lead| (!*suspended.borrow()).then_some(lead));
                    let _ = send.send(lead);
                });
                let Ok(Ok(lead)) = got.await else { break };
                let Some(inner) = weak.upgrade() else { return };
                if inner.cancelled() {
                    break;
                }
                let Some(lead) = lead else { continue };
                match inner.take_lead(lead) {
                    Ok(true) => {}
                    Ok(false) => continue,
                    Err(e) => {
                        log::warn!("could not take over this vault's operations: {e}");
                        break;
                    }
                }
                inner.seeking.store(false, Ordering::SeqCst);
                log::info!("this process now runs the vault's operations");
                inner.run_loop().await;
                return;
            }
            if let Some(inner) = weak.upgrade() {
                inner.seeking.store(false, Ordering::SeqCst);
            }
        }))
    }

    /// Lets go of every file lock this process holds on the vault, so the system can suspend it
    /// (iOS ends a suspended app that holds a lock in a shared container): starts no more steps,
    /// waits for a commit in flight and for the running steps, keeps commits and head moves from
    /// starting, and gives up the lead, which another process may take meanwhile (a runner built
    /// without the vault's locks keeps it, having no way to take it back). Dropping the future
    /// before it ends keeps the lead. Undone by [`Ops::unsuspend`].
    pub async fn suspend(&self) {
        let inner = &self.inner;
        inner.suspended.send_replace(true);
        inner.wake.notify_one();
        drop(inner.dispatching.lock().unwrap());
        let commit = inner.commit_gate.clone().lock_owned().await;
        loop {
            let notified = inner.idle.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if inner.active.load(Ordering::SeqCst) == 0 && inner.state.lock().unwrap().inflight.is_empty() {
                break;
            }
            notified.await;
        }
        let head = inner.head_lock.mutex.clone().lock_owned().await;
        *inner.held.lock().unwrap() = vec![commit, head];
        if inner.locks.is_none() {
            return;
        }
        let mut lead = inner.lead.lock().unwrap();
        *lead = None;
        inner.leading.send_replace(false);
        drop(lead);
        inner.wake.notify_one();
    }

    /// Back from [`Ops::suspend`]: steps start again, and this process takes the lead back when
    /// no other process has it, or follows until it does.
    pub fn unsuspend(&self) {
        self.inner.held.lock().unwrap().clear();
        self.inner.suspended.send_replace(false);
        if self.is_lead() {
            self.inner.wake_all();
        } else {
            self.seek_lead();
        }
    }

    pub fn is_suspended(&self) -> bool {
        *self.inner.suspended.borrow()
    }

    /// Resolves once this process is not suspended.
    pub async fn awake(&self) {
        let mut suspended = self.inner.suspended.subscribe();
        let _ = suspended.wait_for(|suspended| !*suspended).await;
    }

    /// Held while this process makes commits or takes another device's head in, so another
    /// process on the store (the other app's lead) never rebases under a commit in flight.
    pub async fn commit_lock(&self) -> CommitGuard {
        let gate = self.inner.commit_gate.clone().lock_owned().await;
        let file = match self.inner.locks.clone() {
            Some(locks) => tokio::task::spawn_blocking(move || locks.acquire("commit").ok()).await.ok().flatten(),
            None => None,
        };
        CommitGuard { _gate: gate, _file: file }
    }

    /// Whether this process runs the vault's operations.
    pub fn is_lead(&self) -> bool {
        *self.inner.leading.borrow()
    }

    /// Resolves once this process runs the vault's operations.
    pub async fn lead(&self) {
        let mut watch = self.inner.leading.subscribe();
        let _ = watch.wait_for(|leading| *leading).await;
    }

    /// Dispatches what can run and waits for it, again and again, until nothing more can run
    /// now. For tests, which drive the scheduler themselves and move the clock by hand.
    pub async fn run_until_idle(&self) -> Result<()> {
        let inner = &self.inner;
        inner.mark_all_dirty();
        while !inner.dead.load(Ordering::SeqCst) && !inner.closing.load(Ordering::SeqCst) {
            let notified = inner.idle.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            inner.release_waiting()?;
            let started = inner.dispatch()?;
            if inner.active.load(Ordering::SeqCst) == 0 {
                // A step that finished since the dispatch has marked the lanes it unblocked.
                if started == 0 && inner.state.lock().unwrap().dirty.is_empty() {
                    return Ok(());
                }
                continue;
            }
            notified.await;
        }
        Ok(())
    }

    /// Stops starting steps, waits for the running ones, and lets another process take the lead.
    pub async fn shutdown(&self) {
        self.inner.closing.store(true, Ordering::SeqCst);
        self.inner.wake.notify_one();
        while self.inner.active.load(Ordering::SeqCst) > 0 {
            let notified = self.inner.idle.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.inner.active.load(Ordering::SeqCst) == 0 {
                break;
            }
            notified.await;
        }
        *self.inner.lead.lock().unwrap() = None;
        self.inner.leading.send_replace(false);
    }

    /// [shutdown](Self::shutdown) in the background, for a caller that cannot wait.
    pub fn close(&self) {
        let ops = self.clone();
        self.inner.handle.spawn(async move { ops.shutdown().await });
    }

    /// What a running step reports through its context, for the host's own transfers.
    pub fn report_progress(&self, op: &str, done: i64, total: i64) {
        self.inner.progress(op, done, total);
    }

    /// Reads what other processes committed, so work they enqueued is seen at once.
    pub fn queue_store_catch_up(&self) {
        let _ = self.inner.queue.store.catch_up();
    }

    /// Removes the engine's nodes not on the server that no root this store refers to reaches, and
    /// the local blobs of operations that are over. Roots kept: both heads, and any root a commit
    /// is waiting with. Holds the commit and head locks, so no process drafts or rebases meanwhile.
    pub async fn collect_garbage(&self) -> Result<Value> {
        let inner = &self.inner;
        let _commit = self.commit_lock().await;
        let _held = inner.head_lock.clone().lock_owned().await;
        let store = &inner.queue.store;
        let head = &inner.queue.head;
        let _ = store.catch_up();
        log::info!("item statuses: {}", store.read(|db| head.status_census(db))?);
        let swept = store.write(|tx| head.sweep_statuses(tx))?;
        if swept > 0 {
            log::info!("removed {swept} item status(es) nothing stands behind");
        }
        let (roots, index_roots, ops) = store.read(|db| {
            let mut roots: Vec<String> = [head.confirmed(db)?, head.local(db)?].into_iter().flatten().collect();
            let mut q = db.prepare("SELECT value FROM vars WHERE name = 'push_root'")?;
            roots.extend(q.query_map([], |r| r.get::<_, String>(0))?.collect::<std::result::Result<Vec<_>, _>>()?);
            // A projection another process left behind diffs from its position when it catches up.
            let mut q = db.prepare("SELECT position FROM projections WHERE position IS NOT NULL")?;
            roots.extend(q.query_map([], |r| r.get::<_, String>(0))?.collect::<std::result::Result<Vec<_>, _>>()?);
            // Unpushed edits are replayed onto the confirmed head (commit, rebase), so the folders
            // and indexes they set must stay even once the local head no longer reaches them.
            let mut index_roots = Vec::new();
            for stored in head.unpushed_edits(db, None)? {
                for entry in [&stored.edit.edit.before, &stored.edit.edit.after].into_iter().flatten() {
                    let Some(hash) = entry.get("hash").and_then(Value::as_str) else { continue };
                    match entry.get("type").and_then(Value::as_str) {
                        Some("dir") => roots.push(hash.to_string()),
                        Some("index") => index_roots.push(hash.to_string()),
                        _ => {}
                    }
                }
            }
            let mut q = db.prepare("SELECT id FROM operations WHERE state NOT IN ('pushed', 'discarded')")?;
            let ops: Vec<String> = q.query_map([], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
            Ok((roots, index_roots, ops))
        })?;
        let answer = inner
            .drafter
            .call("local_gc", serde_json::json!({ "keep_roots": roots, "keep_index_roots": index_roots, "keep_ops": ops }))
            .await?;
        log::info!("swept: {answer}");
        Ok(answer)
    }

    /// The server's head as this device last confirmed it.
    pub fn queue_confirmed(&self) -> Result<Option<String>> {
        let queue = &self.inner.queue;
        queue.store.read(|db| queue.head.confirmed(db))
    }

    pub fn is_dead(&self) -> bool {
        self.inner.dead.load(Ordering::SeqCst)
    }

    /// The bytes sent and to send for `op` and its children, as the running steps report them.
    /// Only this process, the one running the steps, knows them.
    pub fn bytes_of(&self, op: &str) -> (i64, i64) {
        let state = self.inner.state.lock().unwrap();
        let own = state.bytes.get(op).copied().unwrap_or((0, 0));
        let child = state.child_bytes.get(op).copied().unwrap_or((0, 0));
        (own.0 + child.0, own.1 + child.1)
    }

    pub fn progress_of(&self, op: &str) -> Result<Progress> {
        let bytes = self.bytes_of(op);
        self.inner.queue.store.read(|db| db::progress(db, op, bytes))
    }

    /// Undoes an operation and its children: their edits are reversed where the head still has
    /// what they made (anything else is left as it is and flagged), their local blobs go, and no
    /// more of their steps run.
    pub async fn discard(&self, op: &str) -> Result<()> {
        let inner = &self.inner;
        let _held = inner.head_lock.clone().lock_owned().await;
        let store = &inner.queue.store;
        let head = &inner.queue.head;
        let ids = store.read(|db| db::op_tree(db, op))?;
        let stored = store.read(|db| head.unpushed_edits(db, Some(&ids)))?;
        let edits: Vec<_> = stored.iter().map(|s| s.edit.edit.clone()).collect();
        let resolved = resolve_placeholders(&edits, &substitutions_of(&edits));
        let reversed: Vec<Value> =
            resolved.iter().rev().map(|e| serde_json::to_value(e.reversed())).collect::<std::result::Result<_, _>>()?;
        let base = store.read(|db| head.local(db))?;
        let made = inner
            .drafter
            .draft_apply(base.as_deref(), op, &[serde_json::json!({"kind": "apply_untracked", "edits": reversed})], &head.root, false)
            .await?;
        let mismatches: Vec<Value> = made
            .results
            .first()
            .and_then(|r| r.get("mismatches"))
            .and_then(|m| m.as_array())
            .cloned()
            .unwrap_or_default();
        let prepared = match &inner.projections {
            Some(p) => p.prepare(&head.root, HeadKind::Local, base.as_deref(), made.root.as_deref()).await?,
            None => None,
        };
        store.write(|tx| {
            if head.local(tx)? != base {
                return Err(Error::Busy("the local head moved while discarding".into()));
            }
            head.set_local(tx, made.root.as_deref())?;
            if let Some(p) = &inner.projections {
                p.apply(tx, &prepared)?;
            }
            head.note_everything(tx);
            let m = marks(ids.len());
            tx.execute(&format!("DELETE FROM item_status WHERE op IN ({m})"), params_from_iter(&ids))?;
            for mismatch in &mismatches {
                let Ok(edit) = serde_json::from_value::<crate::edits::Edit>(mismatch["edit"].clone()) else { continue };
                let path = match edit.target {
                    Target::Path(p) => p,
                    Target::Record { mut index, key } => {
                        index.push(key);
                        index
                    }
                    Target::Substitute(_) => continue,
                };
                head.set_status(
                    tx,
                    &format!("path:{}", path.join("/")),
                    &path,
                    "conflicted",
                    op,
                    Some("changed since it was made, so it was left as it is"),
                )?;
            }
            head.mark_discarded(tx, &ids)?;
            tx.execute(
                &format!("UPDATE steps SET state = 'failed', error = 'discarded' WHERE state != 'done' AND op IN ({m})"),
                params_from_iter(&ids),
            )?;
            tx.execute(&format!("DELETE FROM step_touches WHERE op IN ({m})"), params_from_iter(&ids))?;
            tx.execute(
                &format!("UPDATE operations SET state = 'discarded', error = NULL WHERE id IN ({m})"),
                params_from_iter(&ids),
            )?;
            let parent: Option<String> = tx.query_row("SELECT parent FROM operations WHERE id = ?1", [op], |r| r.get(0))?;
            if let Some(parent) = parent {
                db::try_finish(tx, &parent)?;
            }
            note_changed(tx, op)
        })?;
        inner.drafter.local_blobs_delete(&ids).await?;
        inner.wake_all();
        Ok(())
    }
}

fn rand_unit() -> f64 {
    let mut b = [0u8; 4];
    bunkerli_crypto::rng::fill(&mut b);
    u32::from_le_bytes(b) as f64 / u32::MAX as f64
}

/// `edits` with every placeholder that a substitution among `subs` resolves replaced by the real
/// hash (and size), and the substitutions themselves left out.
pub fn resolve_placeholders(edits: &[crate::edits::Edit], subs: &[Substitution]) -> Vec<crate::edits::Edit> {
    let by: HashMap<&str, &Substitution> = subs.iter().map(|s| (s.placeholder.as_str(), s)).collect();
    let swap = |v: &mut serde_json::Map<String, Value>| {
        let Some(sub) = v.get("hash").and_then(|h| h.as_str()).and_then(|h| by.get(h)) else { return };
        v.insert("hash".into(), Value::String(sub.hash.clone()));
        if let Some(size) = sub.size {
            v.insert("size".into(), Value::from(size));
        }
    };
    let resolve = |value: &Option<crate::edits::Json>| -> Option<crate::edits::Json> {
        let mut out = value.as_ref()?.clone();
        swap(&mut out);
        if let Some(versions) = out.get_mut("conflicts").and_then(Value::as_array_mut) {
            versions.iter_mut().filter_map(Value::as_object_mut).for_each(swap);
        }
        Some(out)
    };
    edits
        .iter()
        .filter(|e| !matches!(e.target, Target::Substitute(_)))
        .map(|e| {
            let is_path = matches!(e.target, Target::Path(_));
            crate::edits::Edit {
                root: e.root.clone(),
                target: e.target.clone(),
                before: if is_path { resolve(&e.before) } else { e.before.clone() },
                after: if is_path { resolve(&e.after) } else { e.after.clone() },
            }
        })
        .collect()
}

/// The real hash and size of each placeholder a substitute target among `edits` resolves.
pub fn substitutions_of(edits: &[crate::edits::Edit]) -> Vec<Substitution> {
    edits
        .iter()
        .filter_map(|e| match (&e.target, &e.after) {
            (Target::Substitute(p), Some(after)) => after
                .get("hash")
                .and_then(|h| h.as_str())
                .map(|hash| Substitution { placeholder: p.clone(), hash: hash.into(), size: after.get("size").and_then(|s| s.as_i64()) }),
            _ => None,
        })
        .collect()
}

impl Inner {
    fn now(&self) -> i64 {
        self.queue.now()
    }

    fn registry(&self) -> &dyn StepRegistry {
        &*self.queue.registry
    }

    /// Becomes the process that runs the operations: the steps the last runner left running
    /// start again, and the scheduler's tables are built from what is queued.
    /// False, with the lock let go, when this process was suspended meanwhile.
    fn take_lead(&self, lead: LockGuard) -> Result<bool> {
        let scope = self.queue.scope();
        let t = std::time::Instant::now(); // LAUNCHDBG
        self.queue.store.write(|tx| {
            if let Some(scope) = scope {
                tx.execute("UPDATE operations SET scope = ?1 WHERE scope IS NULL AND state NOT IN ('pushed', 'discarded')", [scope])?;
            }
            log::debug!("LAUNCHDBG take_lead: scope update at {}ms", t.elapsed().as_millis()); // LAUNCHDBG
            tx.execute(
                "UPDATE steps SET state = 'pending' WHERE state = 'running' AND (?1 IS NULL OR op IN (SELECT id FROM operations WHERE scope = ?1))",
                [scope],
            )?;
            Ok(())
        })?;
        let reset_ms = t.elapsed().as_millis(); // LAUNCHDBG
        self.queue.store.write(|tx| {
            self.rebuild_scheduler(tx)?;
            log::debug!("LAUNCHDBG take_lead: steps reset at {reset_ms}ms, scheduler rebuilt at {}ms", t.elapsed().as_millis()); // LAUNCHDBG
            tx.summary();
            Ok(())
        })?;
        log::debug!("LAUNCHDBG take_lead: done at {}ms", t.elapsed().as_millis()); // LAUNCHDBG
        let mut slot = self.lead.lock().unwrap();
        if *self.suspended.borrow() {
            return Ok(false);
        }
        *slot = Some(lead);
        self.leading.send_replace(true);
        drop(slot);
        self.mark_all_dirty();
        Ok(true)
    }

    pub(crate) fn cancelled(&self) -> bool {
        self.closing.load(Ordering::SeqCst) || self.dead.load(Ordering::SeqCst)
    }

    pub(crate) fn suspending(&self) -> bool {
        *self.suspended.borrow()
    }

    /// Resolves once [`Ops::suspend`] has begun.
    pub(crate) async fn suspension(&self) {
        let mut suspended = self.suspended.subscribe();
        let _ = suspended.wait_for(|suspended| *suspended).await;
    }

    pub(crate) fn condition(&self, condition: &Condition) -> bool {
        if let Some(flag) = self.flags.lock().unwrap().holds(condition) {
            return flag;
        }
        if let Condition::OperationPushed { op } = condition {
            let state: Option<String> = self
                .queue
                .store
                .read(|db| Ok(db.query_row("SELECT state FROM operations WHERE id = ?1", [op], |r| r.get(0)).optional()?))
                .unwrap_or(None);
            return matches!(state.as_deref(), Some("pushed") | Some("discarded"));
        }
        if let Condition::ChildrenChanged { op, seen } = condition {
            return self.queue.store.read(|db| db::children_seen(db, op)).map(|now| now != *seen).unwrap_or(true);
        }
        if let Condition::GroupAtPush { ops } = condition {
            return self.queue.store.read(|db| db::group_at_push(db, ops)).unwrap_or(true);
        }
        false
    }

    pub(crate) fn progress(&self, op: &str, done: i64, total: i64) {
        let parent = {
            let mut state = self.state.lock().unwrap();
            let previous = state.bytes.insert(op.to_string(), (done, total)).unwrap_or((0, 0));
            if !state.byte_parents.contains_key(op) {
                let parent: Option<String> = self
                    .queue
                    .store
                    .read(|db| Ok(db.query_row("SELECT parent FROM operations WHERE id = ?1", [op], |r| r.get(0)).optional()?.flatten()))
                    .unwrap_or(None);
                state.byte_parents.insert(op.to_string(), parent);
            }
            let parent = state.byte_parents[op].clone();
            if let Some(parent) = &parent {
                let sum = state.child_bytes.get(parent).copied().unwrap_or((0, 0));
                state.child_bytes.insert(parent.clone(), (sum.0 + done - previous.0, sum.1 + total - previous.1));
            }
            parent
        };
        let mut changes = ChangeSet::default();
        changes.progress.insert(op.to_string());
        if let Some(parent) = parent {
            changes.progress.insert(parent);
        }
        self.queue.store.publish_local(&changes);
    }

    pub(crate) fn pushable_tree(&self, op: &str) -> Result<Vec<String>> {
        self.queue.store.read(|db| {
            let mut out = Vec::new();
            for id in db::op_tree(db, op)? {
                let state: String = db.query_row("SELECT state FROM operations WHERE id = ?1", [&id], |r| r.get(0))?;
                if id == op || state == "finished" {
                    out.push(id);
                }
            }
            Ok(out)
        })
    }

    /// Closed, with every child finished, failed or discarded.
    pub(crate) fn children_settled(&self, op: &str) -> Result<bool> {
        self.queue.store.read(|db| {
            let closed: i64 = db.query_row("SELECT closed FROM operations WHERE id = ?1", [op], |r| r.get(0))?;
            let open: i64 = db.query_row(
                "SELECT count(*) FROM operations WHERE parent = ?1 AND state NOT IN ('finished', 'pushed', 'discarded', 'failed')",
                [op],
                |r| r.get(0),
            )?;
            Ok(closed == 1 && open == 0)
        })
    }

    /// How many of this runner's steps wait on `condition` (`except` left out).
    pub(crate) fn waiting_on_except(&self, condition: &Condition, except: Option<&str>) -> Result<i64> {
        self.queue.store.read(|db| {
            Ok(db.query_row(
                "SELECT count(*) FROM steps WHERE state = 'waiting' AND wait = ?1 AND op IS NOT ?3
                   AND (?2 IS NULL OR op IN (SELECT id FROM operations WHERE scope = ?2))",
                params![condition.key(), self.queue.scope(), except],
                |r| r.get(0),
            )?)
        })
    }

    fn waiting_on(&self, condition: &Condition) -> Result<i64> {
        self.waiting_on_except(condition, None)
    }

    pub(crate) fn takes_turn(&self, op: &str, idx: i64) -> Result<bool> {
        let holder = self.state.lock().unwrap().turn.clone();
        if let Some((hop, hidx)) = holder {
            return Ok(hop == op && hidx == idx);
        }
        let queued = self.waiting_on(&Condition::DriverTurn)?;
        if queued > 0 {
            return Ok(false);
        }
        self.state.lock().unwrap().turn = Some((op.to_string(), idx));
        Ok(true)
    }

    fn crash(&self, op: &str, step: i64, point: CrashPoint) -> bool {
        if self.hooks.as_ref().is_some_and(|h| (h.crash_at)(op, step, point)) {
            self.dead.store(true, Ordering::SeqCst);
            self.wake.notify_one();
            return true;
        }
        false
    }

    fn guard(&self) -> Result<()> {
        if self.dead.load(Ordering::SeqCst) { Err(Error::Cancelled) } else { Ok(()) }
    }

    fn mark_all_dirty(&self) {
        self.state.lock().unwrap().dirty.extend(LANES);
    }

    pub(crate) fn wake_all(&self) {
        self.mark_all_dirty();
        self.wake.notify_one();
    }

    fn wake_lanes(&self, lanes: impl IntoIterator<Item = String>) {
        {
            let mut state = self.state.lock().unwrap();
            for lane in lanes {
                if let Some(l) = LANES.iter().find(|l| **l == lane) {
                    state.dirty.insert(l);
                }
            }
        }
        self.wake.notify_one();
    }

    // ---- scheduler tables

    fn describe_text(&self, db: &Connection, text: &str) -> Result<(Value, StepInfo)> {
        let spec: Value = serde_json::from_str(text)?;
        let info = self.registry().describe(&spec, db, &self.queue.head)?;
        Ok((spec, info))
    }

    /// Writes the scheduler's rows again for the steps that can still run: those of operations
    /// that are neither pushed nor discarded. A discarded operation's steps stay failed for good.
    pub(crate) fn rebuild_scheduler(&self, tx: &mut Tx) -> Result<()> {
        const LIVE: &str = "state != 'done' AND op IN (SELECT id FROM operations WHERE state NOT IN ('pushed', 'discarded'))";
        tx.execute(&format!("DELETE FROM step_deps WHERE (op, step) IN (SELECT op, idx FROM steps WHERE {LIVE})"), [])?;
        tx.execute("DELETE FROM step_touches", [])?;
        let rows: Vec<(String, i64, String, Option<String>)> = {
            let mut stmt = tx.prepare(&format!("SELECT op, idx, spec, deps FROM steps WHERE {LIVE} ORDER BY op, idx"))?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<std::result::Result<_, _>>()?
        };
        for (op, idx, spec, _deps) in rows {
            match self.describe_text(tx, &spec) {
                Ok((_, info)) => db::scheduler_metadata(tx, &op, idx, &info)?,
                Err(error) => self.mark_failed(tx, &op, idx, &format!("unreadable step: {error}"))?,
            }
        }
        tx.execute(
            &format!(
                "UPDATE steps SET remaining = (
               SELECT COUNT(*) FROM step_deps d JOIN steps p ON p.op = d.op AND p.idx = d.dependency
               WHERE d.op = steps.op AND d.step = steps.idx AND p.state != 'done')
             WHERE {LIVE}"
            ),
            [],
        )?;
        Ok(())
    }

    // ---- the loop

    async fn run_loop(self: Arc<Self>) {
        while !self.cancelled() && *self.leading.borrow() {
            let _ = self.queue.store.catch_up();
            if !self.paused.load(Ordering::SeqCst) && !*self.suspended.borrow() {
                let result = self.release_waiting().and_then(|_| self.dispatch());
                if let Err(error) = result {
                    log::warn!("the scheduler met an error and goes on: {error}");
                }
            }
            let wait = self.next_wake();
            let _ = tokio::time::timeout(wait, self.wake.notified()).await;
            self.mark_all_dirty();
        }
    }

    fn next_wake(&self) -> Duration {
        let t: Option<i64> = self
            .queue
            .store
            .read(|db| {
                Ok(db
                    .query_row(
                        "SELECT MIN(not_before) FROM steps INDEXED BY steps_retry_time WHERE state = 'pending' AND not_before IS NOT NULL
                           AND (?1 IS NULL OR op IN (SELECT id FROM operations WHERE scope = ?1))",
                        [self.queue.scope()],
                        |r| r.get(0),
                    )?)
            })
            .unwrap_or(None);
        match t {
            None => Duration::from_secs(1),
            Some(t) => Duration::from_millis((t - self.now()).clamp(1, 1000) as u64),
        }
    }

    fn release_waiting(&self) -> Result<()> {
        let waiting: Vec<(String, i64, String)> = self.queue.store.read(|db| {
            let mut stmt = db.prepare(
                "SELECT op, idx, wait FROM steps WHERE state = 'waiting' AND wait IS NOT NULL
                   AND (?1 IS NULL OR op IN (SELECT id FROM operations WHERE scope = ?1))",
            )?;
            Ok(stmt.query_map([self.queue.scope()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<std::result::Result<_, _>>()?)
        })?;
        for (op, idx, wait) in waiting {
            let Some(condition) = Condition::parse(&wait) else { continue };
            if self.condition(&condition) {
                self.queue.store.write(|tx| {
                    tx.execute(
                        "UPDATE steps SET state = 'pending', wait = NULL WHERE op = ?1 AND idx = ?2 AND state = 'waiting'",
                        params![op, idx],
                    )?;
                    Ok(())
                })?;
            }
        }
        self.release_next_turn()
    }

    /// Lets the commit that queued first start, once the one before it has gone on: it is making
    /// its commit (waiting on the driver), or has ended or waits for something else.
    fn release_next_turn(&self) -> Result<()> {
        let holder = self.state.lock().unwrap().turn.clone();
        if let Some((op, idx)) = holder {
            let state: Option<String> = self
                .queue
                .store
                .read(|db| Ok(db.query_row("SELECT state FROM steps WHERE op = ?1 AND idx = ?2", params![op, idx], |r| r.get(0)).optional()?))?;
            if matches!(state.as_deref(), Some("pending") | Some("running")) {
                return Ok(());
            }
            self.state.lock().unwrap().turn = None;
        }
        let in_flight = self.waiting_on(&Condition::Driver)?;
        if in_flight > 0 {
            return Ok(());
        }
        let next: Option<(String, i64)> = self.queue.store.read(|db| {
            Ok(db
                .query_row(
                    "SELECT op, idx FROM steps WHERE state = 'waiting' AND wait = ?1
                       AND (?2 IS NULL OR op IN (SELECT id FROM operations WHERE scope = ?2))
                     ORDER BY op_rowid, idx LIMIT 1",
                    params![Condition::DriverTurn.key(), self.queue.scope()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?)
        })?;
        let Some((op, idx)) = next else { return Ok(()) };
        self.queue.store.write(|tx| {
            tx.execute(
                "UPDATE steps SET state = 'pending', wait = NULL WHERE op = ?1 AND idx = ?2 AND state = 'waiting'",
                params![op, idx],
            )?;
            Ok(())
        })?;
        self.state.lock().unwrap().turn = Some((op, idx));
        Ok(())
    }

    fn candidates(&self, lane: &str, capacity: usize) -> Result<Vec<(String, i64, String)>> {
        let sql = if lane == "core" {
            READY_STEPS_SQL.replace("{index}", "steps_ready").replace("{order}", "s.op_rowid, s.idx")
        } else {
            READY_STEPS_SQL.replace("{index}", "steps_resource_ready").replace("{order}", "s.priority DESC, s.op_rowid, s.idx")
        };
        let now = self.now();
        self.queue.store.read(|db| {
            let mut stmt = db.prepare_cached(&sql)?;
            let rows = stmt.query_map(params![lane, now, capacity as i64, self.queue.scope()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            Ok(rows.collect::<std::result::Result<_, _>>()?)
        })
    }

    fn reserve(&self, resource: Resource, op: &str, idx: i64) -> bool {
        let mut state = self.state.lock().unwrap();
        if state.inflight.contains(&(op.to_string(), idx)) {
            return false;
        }
        let count = state.counts.get(&resource).copied().unwrap_or(0);
        let limit = self.config.lanes.get(resource.lane()).map(|l| l.concurrency).unwrap_or_else(|| self.config.limits.of(resource));
        if count >= limit {
            return false;
        }
        state.counts.insert(resource, count + 1);
        state.inflight.insert((op.to_string(), idx));
        true
    }

    pub(crate) fn unreserve(&self, resource: Resource, op: &str, idx: i64) {
        {
            let mut state = self.state.lock().unwrap();
            if state.inflight.remove(&(op.to_string(), idx)) {
                let n = state.counts.get(&resource).copied().unwrap_or(1);
                state.counts.insert(resource, n.saturating_sub(1));
            }
        }
        self.idle.notify_waiters();
        self.wake_after_step(op, idx, resource.lane());
    }

    fn wake_after_step(&self, op: &str, idx: i64, lane: &str) {
        let lanes: Result<Vec<String>> = self.queue.store.read(|db| {
            let (state, parent, has_touches): (String, Option<String>, i64) = db.query_row(
                "SELECT o.state, o.parent, s.has_touches FROM operations o JOIN steps s ON s.op = o.id WHERE o.id = ?1 AND s.idx = ?2",
                params![op, idx],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            let settled = state != "open";
            let mut lanes: Vec<String> = vec![lane.to_string()];
            let mut stmt = db.prepare_cached(
                "SELECT DISTINCT s.lane FROM step_deps d JOIN steps s ON s.op = d.op AND s.idx = d.step
                 WHERE d.op = ?1 AND d.dependency = ?2 AND s.remaining = 0 AND s.state = 'pending'",
            )?;
            lanes.extend(stmt.query_map(params![op, idx], |r| r.get::<_, String>(0))?.collect::<std::result::Result<Vec<_>, _>>()?);
            if has_touches == 1 || settled {
                lanes.extend(LANES.iter().map(|l| l.to_string()));
            }
            if settled {
                if let Some(parent) = parent {
                    let mut stmt = db.prepare_cached(
                        "SELECT DISTINCT lane FROM steps WHERE op = ?1 AND state = 'pending' AND after_children = 1",
                    )?;
                    lanes.extend(stmt.query_map([parent], |r| r.get::<_, String>(0))?.collect::<std::result::Result<Vec<_>, _>>()?);
                }
            }
            Ok(lanes)
        });
        match lanes {
            Ok(lanes) => self.wake_lanes(lanes),
            Err(_) => self.wake_all(),
        }
    }

    /// Starts every step that can start. Returns how many it started or handed to the host.
    pub(crate) fn dispatch(self: &Arc<Self>) -> Result<usize> {
        let _turn = self.dispatching.lock().unwrap();
        if *self.suspended.borrow() {
            return Ok(0);
        }
        let mut started = 0;
        for lane in LANES {
            if !self.state.lock().unwrap().dirty.remove(lane) {
                continue;
            }
            if self.cancelled() {
                break;
            }
            let resource = match lane {
                "cpu" => Resource::Cpu,
                "disk" => Resource::Disk,
                "network" => Resource::Network,
                "host" => Resource::Host,
                _ => Resource::None,
            };
            if resource == Resource::Network && !self.flags.lock().unwrap().online {
                continue;
            }
            let setting = self.config.lanes.get(lane).copied().unwrap_or_else(|| {
                if lane == "core" { Lane { concurrency: 1, max_batch: 100 } } else { Lane { concurrency: self.config.limits.of(resource), max_batch: 1 } }
            });
            let capacity = if lane == "core" {
                if self.state.lock().unwrap().core_busy { 0 } else { setting.max_batch }
            } else {
                setting.concurrency.saturating_sub(self.state.lock().unwrap().counts.get(&resource).copied().unwrap_or(0))
            };
            if capacity == 0 {
                continue;
            }
            let candidates = self.candidates(lane, capacity)?;
            let mut ready = Vec::new();
            for (op, idx, text) in candidates {
                match self.queue.store.read(|db| self.describe_text(db, &text)) {
                    Ok((spec, info)) => {
                        if info.after_children && !self.children_settled(&op)? {
                            continue;
                        }
                        ready.push(Ready { op, idx, spec, info });
                    }
                    Err(error) => self.step_failed(&op, idx, &format!("unreadable step: {error}"), false)?,
                }
            }
            if lane == "core" {
                let mut batch: Vec<Ready> = Vec::new();
                for entry in ready {
                    if !batch.is_empty() && (entry.info.max_batch == 1 || batch[0].info.max_batch == 1) {
                        break;
                    }
                    if batch.len() >= entry.info.max_batch {
                        break;
                    }
                    batch.push(entry);
                }
                if !batch.is_empty() {
                    self.state.lock().unwrap().core_busy = true;
                    started += batch.len();
                    let me = self.clone();
                    self.spawn(async move {
                        let keys: Vec<(String, i64)> = batch.iter().map(|b| (b.op.clone(), b.idx)).collect();
                        me.execute_core(batch).await;
                        me.state.lock().unwrap().core_busy = false;
                        for (op, idx) in keys {
                            me.wake_after_step(&op, idx, "core");
                        }
                    });
                }
            } else {
                let mut reserved: Vec<Ready> = Vec::new();
                for entry in ready {
                    if self.reserve(entry.info.resource, &entry.op, entry.idx) {
                        reserved.push(entry);
                    }
                }
                if reserved.is_empty() {
                    continue;
                }
                let keys: Vec<(String, i64)> = reserved.iter().map(|e| (e.op.clone(), e.idx)).collect();
                let marked = self.queue.store.write(|tx| mark_batch_running(tx, &keys))?;
                for entry in reserved {
                    if !marked.contains(&(entry.op.clone(), entry.idx)) {
                        self.unreserve(entry.info.resource, &entry.op, entry.idx);
                        continue;
                    }
                    started += 1;
                    if let Some(input) = entry.info.host_input.clone() {
                        self.post_host(&entry, input);
                        continue;
                    }
                    let me = self.clone();
                    self.spawn(async move {
                        me.execute(&entry.op, entry.idx, &entry.spec, &entry.info, true).await;
                        me.unreserve(entry.info.resource, &entry.op, entry.idx);
                    });
                }
            }
        }
        Ok(started)
    }

    fn spawn(self: &Arc<Self>, work: impl std::future::Future<Output = ()> + Send + 'static) {
        self.active.fetch_add(1, Ordering::SeqCst);
        let me = self.clone();
        self.handle.spawn(async move {
            work.await;
            me.active.fetch_sub(1, Ordering::SeqCst);
            me.idle.notify_waiters();
            me.wake.notify_one();
        });
    }

    fn post_host(&self, entry: &Ready, input: Value) {
        if self.crash(&entry.op, entry.idx, CrashPoint::BeforeRun) {
            return;
        }
        let vars = self.queue.vars(&entry.op).unwrap_or_default();
        match resolve_vars(&input, &vars) {
            Ok(input) => match &self.host {
                Some(host) => host.run(&entry.op, entry.idx, entry.spec["type"].as_str().unwrap_or(""), input, entry.info.optional),
                None => {
                    let _ = self.step_failed(&entry.op, entry.idx, "no host to run the step", false);
                    self.unreserve(Resource::Host, &entry.op, entry.idx);
                }
            },
            Err(error) => {
                let _ = self.step_failed(&entry.op, entry.idx, &error.to_string(), false);
                self.unreserve(Resource::Host, &entry.op, entry.idx);
            }
        }
    }

    async fn execute_core(self: &Arc<Self>, batch: Vec<Ready>) {
        if batch.len() == 1 || batch[0].info.max_batch == 1 {
            self.execute(&batch[0].op, batch[0].idx, &batch[0].spec, &batch[0].info, false).await;
            return;
        }
        match self.execute_batch(&batch).await {
            Ok(()) => {}
            Err(Error::Cancelled) if self.dead.load(Ordering::SeqCst) => {}
            Err(error) => {
                if self.dead.load(Ordering::SeqCst) {
                    return;
                }
                for entry in &batch {
                    let _ = self.set_pending(&entry.op, entry.idx, None, false);
                }
                if matches!(error, Error::Busy(_)) {
                    return;
                }
                let middle = batch.len() / 2;
                let mut first = batch;
                let second = first.split_off(middle);
                Box::pin(self.execute_core(first)).await;
                if !self.dead.load(Ordering::SeqCst) {
                    Box::pin(self.execute_core(second)).await;
                }
            }
        }
    }

    async fn execute_batch(self: &Arc<Self>, batch: &[Ready]) -> Result<()> {
        for entry in batch {
            if self.crash(&entry.op, entry.idx, CrashPoint::BeforeRun) {
                return Err(Error::Cancelled);
            }
        }
        let keys: Vec<(String, i64)> = batch.iter().map(|b| (b.op.clone(), b.idx)).collect();
        let marked = self.queue.store.write(|tx| mark_batch_running(tx, &keys))?;
        if marked.len() != batch.len() {
            return Err(Error::Busy("an operation closed".into()));
        }
        let mut owner = StepContext::new(self.clone(), &batch[0].op, batch[0].idx, Default::default());
        owner.lock_head().await?;
        let base = owner.base.clone();
        let mut contexts: Vec<StepContext> = Vec::new();
        for entry in batch {
            let vars = self.queue.vars(&entry.op)?;
            let mut ctx = StepContext::new(self.clone(), &entry.op, entry.idx, vars);
            ctx.batch = true;
            ctx.base = base.clone();
            ctx.root = base.clone();
            contexts.push(ctx);
        }
        let outcomes = {
            let steps: Vec<(Value, &mut StepContext)> = batch.iter().map(|b| b.spec.clone()).zip(contexts.iter_mut()).collect();
            self.registry().run_batch(steps).await?
        };
        if outcomes.len() != contexts.len() || outcomes.iter().any(|o| !matches!(o, Outcome::Done)) {
            return Err(Error::Format("a core batch must finish".into()));
        }
        let mut requests = Vec::new();
        let mut request_owners = Vec::new();
        for (i, ctx) in contexts.iter().enumerate() {
            requests.extend(ctx.batch_requests.iter().cloned());
            request_owners.extend(std::iter::repeat_n(i, ctx.batch_requests.len()));
        }
        if requests.is_empty() {
            for entry in batch {
                if self.crash(&entry.op, entry.idx, CrashPoint::AfterRun) {
                    return Err(Error::Cancelled);
                }
            }
            self.finish_batch(&mut contexts, &None)?;
            for entry in batch {
                self.crash(&entry.op, entry.idx, CrashPoint::AfterCommit);
            }
            return Ok(());
        }
        let result = self.drafter.draft_apply(base.as_deref(), &owner.op, &requests, &self.queue.head.root, true).await?;
        if result.edit_owners.len() != result.edits.len() || result.status_owners.len() != result.status_changes.len() {
            return Err(Error::Format("native draft lacks edit ownership".into()));
        }
        for (i, ctx) in contexts.iter_mut().enumerate() {
            let mine = DraftResult {
                root: result.root.clone(),
                edits: result.edits.iter().enumerate().filter(|(e, _)| request_owners[result.edit_owners[*e] as usize] == i).map(|(_, x)| x.clone()).collect(),
                status_changes: result
                    .status_changes
                    .iter()
                    .enumerate()
                    .filter(|(c, _)| request_owners[result.status_owners[*c] as usize] == i)
                    .map(|(_, x)| x.clone())
                    .collect(),
                ..Default::default()
            };
            ctx.base = base.clone();
            ctx.root = result.root.clone();
            ctx.drafts.push(mine);
        }
        for entry in batch {
            if self.crash(&entry.op, entry.idx, CrashPoint::AfterRun) {
                return Err(Error::Cancelled);
            }
        }
        let prepared = match &self.projections {
            Some(p) => p.prepare(&self.queue.head.root, HeadKind::Local, base.as_deref(), result.root.as_deref()).await?,
            None => None,
        };
        self.finish_batch(&mut contexts, &prepared)?;
        for entry in batch {
            self.crash(&entry.op, entry.idx, CrashPoint::AfterCommit);
        }
        Ok(())
    }

    async fn execute(self: &Arc<Self>, op: &str, idx: i64, spec: &Value, _info: &StepInfo, reserved: bool) {
        if self.crash(op, idx, CrashPoint::BeforeRun) {
            return;
        }
        if !reserved && !self.mark_running(op, idx).unwrap_or(false) {
            return;
        }
        let attempts: i64 = self
            .queue
            .store
            .read(|db| Ok(db.query_row("SELECT attempts FROM steps WHERE op = ?1 AND idx = ?2", params![op, idx], |r| r.get(0))?))
            .unwrap_or(0);
        let vars = self.queue.vars(op).unwrap_or_default();
        let mut ctx = StepContext::new(self.clone(), op, idx, vars);
        let outcome = self.registry().run(spec, &mut ctx).await;
        if self.crash(op, idx, CrashPoint::AfterRun) {
            ctx.release_head();
            return;
        }
        let result = self.settle(op, idx, &mut ctx, outcome, attempts).await;
        ctx.release_head();
        if let Err(error) = result {
            if !self.dead.load(Ordering::SeqCst) {
                log::warn!("step {op}:{idx} could not be settled: {error}");
            }
        }
    }

    async fn settle(self: &Arc<Self>, op: &str, idx: i64, ctx: &mut StepContext, outcome: Result<Outcome>, attempts: i64) -> Result<()> {
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(error) => {
                ctx.release_head();
                return self.on_thrown(op, idx, error, attempts);
            }
        };
        match outcome {
            Outcome::Done => {
                let prepared = if ctx.drafts.is_empty() {
                    None
                } else {
                    match &self.projections {
                        Some(p) => p.prepare(&self.queue.head.root, HeadKind::Local, ctx.base.as_deref(), ctx.root.as_deref()).await?,
                        None => None,
                    }
                };
                match self.finish_batch(std::slice::from_mut(ctx), &prepared) {
                    Err(Error::Busy(_)) => self.set_pending(op, idx, None, false)?,
                    other => other?,
                }
                self.crash(op, idx, CrashPoint::AfterCommit);
            }
            Outcome::RetryAfter(delay) => self.set_pending(op, idx, Some(self.now() + delay.as_millis() as i64), false)?,
            Outcome::WaitFor(condition) => {
                self.guard()?;
                self.queue.store.write(|tx| {
                    tx.execute(
                        "UPDATE steps SET state = 'waiting', wait = ?1 WHERE op = ?2 AND idx = ?3 AND state = 'running'",
                        params![condition.key(), op, idx],
                    )?;
                    note_changed(tx, op)
                })?;
            }
            Outcome::Fail(error) => self.step_failed(op, idx, &error, false)?,
        }
        Ok(())
    }

    fn on_thrown(&self, op: &str, idx: i64, error: Error, attempts: i64) -> Result<()> {
        if self.dead.load(Ordering::SeqCst) {
            return Ok(());
        }
        match &error {
            Error::Cancelled => self.set_pending(op, idx, None, false),
            e if e.is_storage_limit() => {
                self.flags.lock().unwrap().storage_full = true;
                self.guard()?;
                self.queue.store.write(|tx| {
                    tx.execute(
                        "UPDATE steps SET state = 'waiting', wait = ?1 WHERE op = ?2 AND idx = ?3 AND state = 'running'",
                        params![Condition::StorageAvailable.key(), op, idx],
                    )?;
                    tx.summary();
                    note_changed(tx, op)
                })
            }
            Error::Network(_) => {
                self.flags.lock().unwrap().online = false;
                self.set_pending(op, idx, Some(self.retry_at(attempts + 1)), true)
            }
            Error::Http { status, .. } if *status >= 500 || *status == 429 || *status == 408 => {
                self.set_pending(op, idx, Some(self.retry_at(attempts + 1)), true)
            }
            _ => self.step_failed(op, idx, &error.to_string(), false),
        }
    }

    fn retry_at(&self, attempt: i64) -> i64 {
        self.now() + backoff_delay(self.config.backoff_base, self.config.backoff_max, attempt as u32, (self.jitter)()).as_millis() as i64
    }

    fn mark_running(&self, op: &str, idx: i64) -> Result<bool> {
        self.queue.store.write(|tx| {
            let state: Option<String> = tx.query_row("SELECT state FROM operations WHERE id = ?1", [op], |r| r.get(0)).optional()?;
            if state.as_deref() != Some("open") {
                return Ok(false);
            }
            let changed = tx.execute("UPDATE steps SET state = 'running' WHERE op = ?1 AND idx = ?2 AND state = 'pending'", params![op, idx])?;
            if changed == 1 {
                tx.summary();
            }
            Ok(changed == 1)
        })
    }

    fn set_pending(&self, op: &str, idx: i64, not_before: Option<i64>, count_attempt: bool) -> Result<()> {
        self.guard()?;
        self.queue.store.write(|tx| {
            tx.execute(
                "UPDATE steps SET state = 'pending', not_before = ?1, attempts = attempts + ?2 WHERE op = ?3 AND idx = ?4 AND state IN ('running', 'pending')",
                params![not_before, count_attempt as i64, op, idx],
            )?;
            note_changed(tx, op)
        })
    }

    fn mark_failed(&self, tx: &mut Tx, op: &str, idx: i64, message: &str) -> Result<()> {
        tx.execute("UPDATE steps SET state = 'failed', error = ?1 WHERE op = ?2 AND idx = ?3", params![message, op, idx])?;
        tx.execute("UPDATE operations SET state = 'failed', error = ?1 WHERE id = ?2 AND state = 'open'", params![message, op])?;
        tx.execute("UPDATE item_status SET state = 'failed', error = ?1 WHERE op = ?2", params![message, op])?;
        note_changed(tx, op)
    }

    /// Marks a step failed for good, and its operation with it; or, with `retry`, sets the step
    /// to run again after a backoff.
    pub(crate) fn step_failed(&self, op: &str, idx: i64, message: &str, retry: bool) -> Result<()> {
        self.guard()?;
        if retry {
            let attempts: i64 = self
                .queue
                .store
                .read(|db| Ok(db.query_row("SELECT attempts FROM steps WHERE op = ?1 AND idx = ?2", params![op, idx], |r| r.get(0))?))?;
            return self.set_pending(op, idx, Some(self.retry_at(attempts + 1)), true);
        }
        self.queue.store.write(|tx| self.mark_failed(tx, op, idx, message))
    }

    fn finish_batch(&self, contexts: &mut [StepContext], prepared: &Prepared) -> Result<()> {
        self.guard()?;
        let head = &self.queue.head;
        let ran = self.queue.store.write(|tx| {
            for ctx in contexts.iter() {
                let state: Option<String> =
                    tx.query_row("SELECT state FROM operations WHERE id = ?1", [&ctx.op], |r| r.get(0)).optional()?;
                if state.as_deref() != Some("open") {
                    if contexts.len() > 1 {
                        return Err(Error::Busy("an operation closed".into()));
                    }
                    return Ok(false);
                }
            }
            let drafted: Vec<&StepContext> = contexts.iter().filter(|c| !c.drafts.is_empty()).collect();
            if let Some(first) = drafted.first() {
                if head.local(tx)? != first.base {
                    return Err(Error::Busy("the local head moved".into()));
                }
                head.set_local(tx, drafted.last().unwrap().root.as_deref())?;
                if let Some(p) = &self.projections {
                    p.apply(tx, prepared)?;
                }
            }
            for ctx in contexts.iter() {
                for draft in &ctx.drafts {
                    let edits: Vec<OpEdit> =
                        draft.edits.iter().map(|e| OpEdit { op: ctx.op.clone(), step: ctx.index, edit: e.clone() }).collect();
                    head.insert_edits(tx, &edits)?;
                    head.apply_status_changes(tx, &draft.status_changes)?;
                    head.note_edits(tx, &draft.edits);
                }
                for s in &ctx.statuses {
                    head.set_status(tx, &s.item, &s.path, &s.state, &ctx.op, s.error.as_deref())?;
                }
                for item in &ctx.cleared {
                    head.clear_status(tx, item)?;
                }
                for (name, value) in &ctx.new_vars {
                    tx.execute("INSERT OR REPLACE INTO vars (op, name, value) VALUES (?1, ?2, ?3)", params![ctx.op, name, value])?;
                }
                tx.execute(
                    "UPDATE steps SET state = 'done', error = NULL, wait = NULL, not_before = NULL WHERE op = ?1 AND idx = ?2",
                    params![ctx.op, ctx.index],
                )?;
            }
            let ops: std::collections::BTreeSet<&str> = contexts.iter().map(|c| c.op.as_str()).collect();
            for op in ops {
                db::try_finish(tx, op)?;
                note_changed(tx, op)?;
            }
            Ok(true)
        })?;
        if ran {
            for ctx in contexts.iter_mut() {
                for path in ctx.after_commit.drain(..) {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
        Ok(())
    }
}

fn mark_batch_running(tx: &mut Tx, entries: &[(String, i64)]) -> Result<HashSet<(String, i64)>> {
    if entries.is_empty() {
        return Ok(HashSet::new());
    }
    let values = vec!["(?, ?)"; entries.len()].join(",");
    let args: Vec<rusqlite::types::Value> =
        entries.iter().flat_map(|(op, idx)| [rusqlite::types::Value::Text(op.clone()), rusqlite::types::Value::Integer(*idx)]).collect();
    let mut stmt = tx.prepare(&format!(
        "UPDATE steps SET state = 'running'
         WHERE (op, idx) IN (VALUES {values}) AND state = 'pending'
           AND EXISTS (SELECT 1 FROM operations o WHERE o.id = steps.op AND o.state = 'open')
         RETURNING op, idx"
    ))?;
    let marked: HashSet<(String, i64)> =
        stmt.query_map(params_from_iter(args), |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?;
    drop(stmt);
    if !marked.is_empty() {
        tx.summary();
    }
    Ok(marked)
}

/// Replaces `{"$var": "name"}` anywhere in `input` with that variable's value.
pub fn resolve_vars(input: &Value, vars: &std::collections::BTreeMap<String, String>) -> Result<Value> {
    match input {
        Value::Object(map) => {
            if map.len() == 1 {
                if let Some(Value::String(name)) = map.get("$var") {
                    return vars.get(name).map(|v| Value::String(v.clone())).ok_or_else(|| Error::Format(format!("variable {name} is not set")));
                }
            }
            let mut out = serde_json::Map::new();
            for (k, v) in map {
                out.insert(k.clone(), resolve_vars(v, vars)?);
            }
            Ok(Value::Object(out))
        }
        Value::Array(items) => Ok(Value::Array(items.iter().map(|v| resolve_vars(v, vars)).collect::<Result<_>>()?)),
        other => Ok(other.clone()),
    }
}
