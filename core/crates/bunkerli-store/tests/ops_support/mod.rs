#![allow(dead_code)]

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bunkerli_store::ops::*;
use bunkerli_store::*;
use rusqlite::Connection;
use serde_json::{Value, json};

/// What the test steps record.
#[derive(Default)]
pub struct World {
    pub log: Mutex<Vec<String>>,
    pub stamps: Mutex<Vec<(String, i64)>>,
    pub runs: Mutex<HashMap<String, usize>>,
    pub fails: Mutex<HashMap<String, usize>>,
    pub current: AtomicUsize,
    pub max_running: AtomicUsize,
    pub clock: AtomicI64,
    pub roots: AtomicUsize,
    pub posted: Mutex<Vec<(String, i64, String, Value, bool)>>,
    pub started: Mutex<Vec<String>>,
    pub gates: Mutex<HashMap<String, Arc<tokio::sync::Semaphore>>>,
    pub engine_calls: Mutex<Vec<(String, Value)>>,
}

impl World {
    /// Makes the probe step called `name` wait until [`World::open_gate`].
    pub fn gate(&self, name: &str) {
        self.gates.lock().unwrap().insert(name.into(), Arc::new(tokio::sync::Semaphore::new(0)));
    }

    pub fn open_gate(&self, name: &str) {
        self.gates.lock().unwrap()[name].add_permits(1);
    }

    pub fn started(&self) -> Vec<String> {
        self.started.lock().unwrap().clone()
    }

    pub fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }
    pub fn stamps(&self) -> Vec<i64> {
        self.stamps.lock().unwrap().iter().map(|s| s.1).collect()
    }
    pub fn runs(&self, tag: &str) -> usize {
        self.runs.lock().unwrap().get(tag).copied().unwrap_or(0)
    }
}

pub struct FakeDrafter {
    pub world: Arc<World>,
}

impl Drafter for FakeDrafter {
    fn draft_apply<'a>(&'a self, _base: Option<&'a str>, op: &'a str, requests: &'a [Value], root: &'a str, _batch: bool) -> BoxFuture<'a, Result<DraftResult>> {
        Box::pin(async move {
            let n = self.world.roots.fetch_add(1, Ordering::SeqCst) + 1;
            let mut edits = Vec::new();
            let mut edit_owners = Vec::new();
            for (i, request) in requests.iter().enumerate() {
                for file in request["files"].as_array().into_iter().flatten() {
                    let path: Vec<String> = file["path"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect();
                    edits.push(Edit {
                        root: root.into(),
                        target: Target::Path(path),
                        before: None,
                        after: json!({"hash": file["hash"]}).as_object().cloned(),
                    });
                    edit_owners.push(i as i64);
                }
            }
            let _ = op;
            Ok(DraftResult {
                root: Some(format!("root-{n}")),
                edits,
                edit_owners,
                results: vec![Value::Null; requests.len()],
                ..Default::default()
            })
        })
    }

    fn lookup<'a>(&'a self, _root: &'a str, _path: &'a [String]) -> BoxFuture<'a, Result<Option<Value>>> {
        Box::pin(async { Ok(None) })
    }

    fn read_dir<'a>(&'a self, _root: &'a str) -> BoxFuture<'a, Result<Vec<Value>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn item_changes<'a>(&'a self, _old: Option<&'a str>, _now: Option<&'a str>, _under: &'a [String]) -> BoxFuture<'a, Result<Vec<Value>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn call<'a>(&'a self, method: &'a str, args: Value) -> BoxFuture<'a, Result<Value>> {
        Box::pin(async move {
            self.world.engine_calls.lock().unwrap().push((method.to_string(), args));
            match method {
                "local_gc" => Ok(json!({ "nodes": 0, "blobs": 0 })),
                _ => Err(Error::Format(format!("the fake engine has no {method}"))),
            }
        })
    }

    fn local_blobs_delete<'a>(&'a self, _ops: &'a [String]) -> BoxFuture<'a, Result<()>> {
        Box::pin(async { Ok(()) })
    }

    /// An upload that never ends.
    fn send_blobs<'a>(&'a self, hashes: Vec<String>, _on_sent: Arc<dyn Fn(&[String]) + Send + Sync>) -> BoxFuture<'a, Result<Value>> {
        self.world.started.lock().unwrap().extend(hashes);
        Box::pin(std::future::pending())
    }
}

pub fn set_file(path: &[&str], hash: &str) -> Value {
    json!({"kind": "set_files", "files": [{"path": path, "hash": hash}]})
}

pub struct TestRegistry {
    pub world: Arc<World>,
}

fn resource_of(spec: &Value) -> Resource {
    match spec["resource"].as_str() {
        Some("cpu") => Resource::Cpu,
        Some("disk") => Resource::Disk,
        Some("network") => Resource::Network,
        _ => Resource::None,
    }
}

impl StepRegistry for TestRegistry {
    fn describe(&self, spec: &Value, _db: &Connection, _head: &LocalHead) -> Result<StepInfo> {
        let kind = spec["type"].as_str().unwrap_or("").to_string();
        let mut info = StepInfo {
            kind: kind.clone(),
            resource: Resource::None,
            core: false,
            ordered: false,
            after_children: false,
            max_batch: 1,
            touches: vec![],
            dependencies: spec.get("deps").and_then(|d| serde_json::from_value(d.clone()).ok()),
            host_input: None,
            optional: false,
        };
        match kind.as_str() {
            "log" => info.resource = resource_of(spec),
            "both" | "edit" | "probe" => info.resource = Resource::Disk,
            "entry" | "remove_entry" => {
                info.core = true;
                info.max_batch = if kind == "entry" { 100 } else { 1 };
                info.touches = vec![vec![spec["name"].as_str().unwrap().to_string()]];
            }
            "make_thumbnail" => {
                info.resource = Resource::Host;
                info.host_input = Some(spec["input"].clone());
                info.optional = spec["optional"] == true;
            }
            "setvar" | "checkvar" | "flaky" | "wait_charging" | "progress" | "panic" | "push" | "stage_file" | "upload_blobs" | "send_blobs" => {}
            other => return Err(Error::Format(format!("no step called {other}"))),
        }
        if let Some(touch) = spec.get("touch") {
            info.touches = vec![touch.as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect()];
        }
        Ok(info)
    }

    fn run<'a>(&'a self, spec: &'a Value, ctx: &'a mut StepContext) -> BoxFuture<'a, Result<Outcome>> {
        Box::pin(async move {
            let world = &self.world;
            let tag = spec["tag"].as_str().unwrap_or("").to_string();
            match spec["type"].as_str().unwrap() {
                "log" => {
                    let now = world.current.fetch_add(1, Ordering::SeqCst) + 1;
                    world.max_running.fetch_max(now, Ordering::SeqCst);
                    world.log.lock().unwrap().push(tag.clone());
                    world.stamps.lock().unwrap().push((tag, world.clock.load(Ordering::SeqCst)));
                    if let Some(ms) = spec["sleep_ms"].as_u64() {
                        tokio::time::sleep(Duration::from_millis(ms)).await;
                    }
                    world.current.fetch_sub(1, Ordering::SeqCst);
                    Ok(Outcome::Done)
                }
                "both" => {
                    *world.runs.lock().unwrap().entry(tag).or_default() += 1;
                    let n = spec["n"].as_i64().unwrap();
                    ctx.draft(vec![set_file(&[&format!("f{n}")], &format!("{n:064x}"))]).await?;
                    Ok(Outcome::Done)
                }
                "edit" => {
                    let path: Vec<String> = spec["path"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect();
                    let refs: Vec<&str> = path.iter().map(String::as_str).collect();
                    ctx.draft(vec![set_file(&refs, &format!("{:064x}", spec["n"].as_i64().unwrap()))]).await?;
                    Ok(Outcome::Done)
                }
                "probe" => {
                    let name = spec["name"].as_str().unwrap().to_string();
                    world.started.lock().unwrap().push(name.clone());
                    let gate = world.gates.lock().unwrap().get(&name).cloned();
                    if let Some(gate) = gate {
                        gate.acquire().await.unwrap().forget();
                    }
                    ctx.set_var(&name, "done");
                    Ok(Outcome::Done)
                }
                "entry" => {
                    let name = spec["name"].as_str().unwrap();
                    ctx.draft(vec![set_file(&[name], &format!("{:064x}", spec["n"].as_i64().unwrap_or(0)))]).await?;
                    Ok(Outcome::Done)
                }
                "remove_entry" => {
                    ctx.draft(vec![json!({"kind": "remove", "paths": [[spec["name"]]]})]).await?;
                    Ok(Outcome::Done)
                }
                "setvar" => {
                    ctx.set_var(spec["name"].as_str().unwrap(), spec["value"].as_str().unwrap());
                    Ok(Outcome::Done)
                }
                "checkvar" => {
                    let got = ctx.variable(spec["name"].as_str().unwrap()).map(String::from);
                    if got.as_deref() != spec["expect"].as_str() {
                        return Ok(Outcome::Fail(format!("variable was {got:?}")));
                    }
                    if let Some(next) = spec["then"].as_str() {
                        ctx.set_var(next, "seen");
                    }
                    Ok(Outcome::Done)
                }
                "flaky" => {
                    world.stamps.lock().unwrap().push((tag.clone(), world.clock.load(Ordering::SeqCst)));
                    let n = { *world.fails.lock().unwrap().get(&tag).unwrap_or(&0) };
                    if n < spec["times"].as_u64().unwrap() as usize {
                        world.fails.lock().unwrap().insert(tag, n + 1);
                        return match spec["how"].as_str() {
                            Some("network") => Err(Error::Network("down".into())),
                            Some("http") => Err(Error::Http { status: 503, message: "busy".into() }),
                            Some("full") => Err(Error::Http { status: 507, message: r#"{"code":"storage_limit_exceeded"}"#.into() }),
                            Some("fail") => Ok(Outcome::Fail("broken".into())),
                            _ => Ok(Outcome::RetryAfter(Duration::from_millis(1))),
                        };
                    }
                    Ok(Outcome::Done)
                }
                "wait_charging" => Ok(if ctx.condition(&Condition::Charging) { Outcome::Done } else { Outcome::WaitFor(Condition::Charging) }),
                "progress" => {
                    for i in 1..=100 {
                        ctx.progress(i, 100);
                    }
                    Ok(Outcome::Done)
                }
                "panic" => Err(Error::Format("boom".into())),
                "upload_blobs" => Ok(Outcome::Done),
                "send_blobs" => {
                    ctx.send_blobs(vec![tag], Arc::new(|_: &[String]| {})).await?;
                    Ok(Outcome::Done)
                }
                "stage_file" => {
                    world.log.lock().unwrap().push(format!("staged {}", spec["source"].as_str().unwrap_or("")));
                    Ok(Outcome::Done)
                }
                other => Err(Error::Format(format!("cannot run {other}"))),
            }
        })
    }
}

pub struct Poster(pub Arc<World>);

impl HostSteps for Poster {
    fn run(&self, op: &str, step: i64, step_type: &str, input: Value, optional: bool) {
        self.0.posted.lock().unwrap().push((op.into(), step, step_type.into(), input, optional));
    }
}

pub struct Rig {
    pub dir: tempfile::TempDir,
    pub store: Store,
    pub queue: Queue,
    pub ops: Ops,
    pub world: Arc<World>,
    pub clock: Arc<AtomicI64>,
    config: OpsConfig,
    hooks: Option<Arc<dyn Fn(&str, i64, CrashPoint) -> bool + Send + Sync>>,
}

pub fn step(spec: Value) -> Value {
    spec
}

pub fn log(tag: &str) -> Value {
    json!({"type": "log", "tag": tag})
}

pub fn log_on(tag: &str, resource: &str, sleep_ms: u64) -> Value {
    json!({"type": "log", "tag": tag, "resource": resource, "sleep_ms": sleep_ms})
}

pub fn op(kind: &str, steps: Vec<Value>) -> NewOperation {
    NewOperation::new(kind, steps)
}

impl Rig {
    pub fn open(config: OpsConfig) -> Rig {
        Self::open_with(config, None)
    }

    pub fn open_with(config: OpsConfig, hooks: Option<Arc<dyn Fn(&str, i64, CrashPoint) -> bool + Send + Sync>>) -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("store.sqlite3"), OpenOptions::default()).unwrap();
        let world = Arc::new(World::default());
        let clock = Arc::new(AtomicI64::new(1_000_000));
        let head = LocalHead::new("vault");
        store.write(|tx| head.ensure(tx, "vault")).unwrap();
        let c = clock.clone();
        let w = world.clone();
        let queue = Queue::new(store.clone(), head, Arc::new(TestRegistry { world: world.clone() })).with_clock({
            let c = c.clone();
            move || c.load(Ordering::SeqCst)
        });
        world.clock.store(clock.load(Ordering::SeqCst), Ordering::SeqCst);
        let _ = w;
        let ops = Self::make_ops(&dir, &queue, &world, &config, &hooks);
        Rig { dir, store, queue, ops, world, clock, config, hooks }
    }

    fn make_ops(
        dir: &tempfile::TempDir,
        queue: &Queue,
        world: &Arc<World>,
        config: &OpsConfig,
        hooks: &Option<Arc<dyn Fn(&str, i64, CrashPoint) -> bool + Send + Sync>>,
    ) -> Ops {
        let lock = VaultLock::new(dir.path()).unwrap().try_acquire("ops").unwrap().expect("the ops lock is free");
        let hooks = hooks.clone().map(|h| TestHooks { crash_at: Box::new(move |o, s, p| h(o, s, p)) });
        Ops::build(
            queue.clone(),
            Arc::new(FakeDrafter { world: world.clone() }),
            lock,
            config.clone(),
            tokio::runtime::Handle::current(),
            Some(Arc::new(Poster(world.clone()))),
            None,
            hooks,
            Box::new(|| 0.0),
        )
        .unwrap()
    }

    /// Another runner over the same store that runs only `queue`'s scope, as the other app's.
    pub fn scoped_runner(&self, queue: &Queue) -> Ops {
        let name = format!("ops.{}", queue.scope().unwrap());
        let lock = VaultLock::new(self.dir.path()).unwrap().try_acquire(&name).unwrap().expect("the scope's lock is free");
        Ops::build(
            queue.clone(),
            Arc::new(FakeDrafter { world: self.world.clone() }),
            lock,
            self.config.clone(),
            tokio::runtime::Handle::current(),
            Some(Arc::new(Poster(self.world.clone()))),
            None,
            None,
            Box::new(|| 0.0),
        )
        .unwrap()
    }

    pub fn scope_of(&self, op: &str) -> Option<String> {
        self.store.read(|db| Ok(db.query_row("SELECT scope FROM operations WHERE id = ?1", [op], |r| r.get(0))?)).unwrap()
    }

    /// A new runner over the same store, as after a crash or a quit.
    pub fn restart(&mut self) {
        let mut ops = Self::make_ops_placeholder();
        std::mem::swap(&mut self.ops, &mut ops);
        drop(ops);
        self.ops = Self::make_ops(&self.dir, &self.queue, &self.world, &self.config, &self.hooks);
    }

    fn make_ops_placeholder() -> Ops {
        // Replaced at once; only exists so the old runner (and its lock) can be dropped first.
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("p.sqlite3"), OpenOptions::default()).unwrap();
        let world = Arc::new(World::default());
        let head = LocalHead::new("vault");
        let queue = Queue::new(store, head, Arc::new(TestRegistry { world: world.clone() }));
        let lock = VaultLock::new(dir.path()).unwrap().try_acquire("ops").unwrap().unwrap();
        Ops::new(queue, Arc::new(FakeDrafter { world }), lock, OpsConfig::default(), tokio::runtime::Handle::current()).unwrap()
    }

    pub fn now(&self) -> i64 {
        self.clock.load(Ordering::SeqCst)
    }

    pub fn advance(&self, ms: i64) {
        self.clock.fetch_add(ms, Ordering::SeqCst);
        self.world.clock.store(self.now(), Ordering::SeqCst);
    }

    pub async fn idle(&self) {
        self.world.clock.store(self.now(), Ordering::SeqCst);
        self.ops.run_until_idle().await.unwrap();
    }

    pub fn state_of(&self, op: &str) -> String {
        self.store.read(|db| Ok(db.query_row("SELECT state FROM operations WHERE id = ?1", [op], |r| r.get(0))?)).unwrap()
    }

    pub fn finished(&self, op: &str) -> bool {
        matches!(self.state_of(op).as_str(), "finished" | "pushed")
    }

    pub fn step_state(&self, op: &str, idx: i64) -> String {
        self.store
            .read(|db| Ok(db.query_row("SELECT state FROM steps WHERE op = ?1 AND idx = ?2", rusqlite::params![op, idx], |r| r.get(0))?))
            .unwrap()
    }

    /// Moves the clock to the earliest retry time, as the scheduler's own wait would.
    pub fn advance_to_next_retry(&self) {
        let t: Option<i64> = self
            .store
            .read(|db| Ok(db.query_row("SELECT MIN(not_before) FROM steps WHERE state = 'pending' AND not_before IS NOT NULL", [], |r| r.get(0))?))
            .unwrap();
        if let Some(t) = t {
            if t > self.now() {
                self.clock.store(t, Ordering::SeqCst);
                self.world.clock.store(t, Ordering::SeqCst);
            }
        }
    }

    pub fn head(&self) -> LocalHead {
        self.queue.head.clone()
    }

    pub fn vars(&self, op: &str) -> BTreeMap<String, String> {
        self.queue.vars(op).unwrap()
    }
}
