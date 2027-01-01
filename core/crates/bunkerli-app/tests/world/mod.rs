#![allow(dead_code)]

//! The Rust twin of the Flutter tests' `OpsWorld`: a real engine over an in-memory server, a
//! store, the operations runner with the app's steps, a commit log standing in for the server's,
//! and a "UI" that answers the host's thumbnail steps. The clock is moved by hand.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use bunkerli_app::CoreDrafter;
use bunkerli_app::kinds::AppSteps;
use bunkerli_core::blobs::{LocalFirst, MemoryBlobs};
use bunkerli_core::roots::nodes::{DEFAULT_BUDGET, NodeTable};
use bunkerli_core::vault::{Engine, Op, Vault};
use bunkerli_store::ops::*;
use bunkerli_store::*;
use serde_json::{Value, json};

pub const KEY: [u8; 32] = [9; 32];
static IDS: AtomicUsize = AtomicUsize::new(0);

#[derive(Default)]
pub struct CommitLog {
    pub commits: Mutex<Vec<(Option<String>, String)>>,
    /// The note each commit the driver made carried, in order.
    pub notes: Mutex<Vec<Option<String>>>,
}

impl CommitLog {
    pub fn head(&self) -> Option<String> {
        self.commits.lock().unwrap().last().map(|c| c.1.clone())
    }

    pub fn len(&self) -> usize {
        self.commits.lock().unwrap().len()
    }

    pub fn commit(&self, parent: Option<&str>, root: &str) -> bool {
        if self.head().as_deref() != parent {
            return false;
        }
        self.commits.lock().unwrap().push((parent.map(String::from), root.into()));
        true
    }

    pub fn remote(&self, root: &str) {
        let head = self.head();
        assert!(self.commit(head.as_deref(), root));
    }
}

#[derive(Clone)]
pub struct Posted {
    pub op: String,
    pub step: i64,
    pub input: Value,
}

struct Poster(Arc<Mutex<Vec<Posted>>>);

impl HostSteps for Poster {
    fn run(&self, op: &str, step: i64, _type: &str, input: Value, _optional: bool) {
        self.0.lock().unwrap().push(Posted { op: op.into(), step, input });
    }
}

pub struct World {
    pub dir: tempfile::TempDir,
    pub mem: Arc<MemoryBlobs>,
    pub vault: Arc<Vault>,
    pub store: Store,
    pub head: LocalHead,
    pub queue: Queue,
    pub ops: Ops,
    pub drafter: Arc<CoreDrafter>,
    pub log: Arc<CommitLog>,
    pub clock: Arc<AtomicI64>,
    pub posted: Arc<Mutex<Vec<Posted>>>,
    answered: Mutex<std::collections::HashSet<String>>,
    pub ui_mode: Mutex<&'static str>,
    hooks: Option<Arc<dyn Fn(&str, i64, CrashPoint) -> bool + Send + Sync>>,
    limits: Option<Limits>,
}

pub fn file(name: &str, hash: &str) -> Value {
    json!({"name": name, "hash": hash, "type": "file", "size": 1})
}

pub fn file_id(name: &str, hash: &str, id: &str) -> Value {
    json!({"name": name, "hash": hash, "type": "file", "size": 1, "id": id})
}

pub fn fake_hash(n: u64) -> String {
    format!("a{n:063x}")
}

pub fn p(path: &[&str]) -> Vec<String> {
    path.iter().map(|s| s.to_string()).collect()
}

pub fn is_placeholder(hash: &str) -> bool {
    hash.len() == 64 && hash.starts_with(&"0".repeat(32))
}

impl World {
    pub fn open() -> World {
        Self::open_with(None, None)
    }

    pub fn open_with(hooks: Option<Arc<dyn Fn(&str, i64, CrashPoint) -> bool + Send + Sync>>, limits: Option<Limits>) -> World {
        let dir = tempfile::tempdir().unwrap();
        let mem = MemoryBlobs::new();
        let counter = Arc::new(AtomicUsize::new(0));
        let blobs: Arc<dyn bunkerli_core::blobs::Blobs> = Arc::new(LocalFirst { dir: dir.path().join("core-blobs"), inner: mem.clone() });
        let vault = Vault::with_options(
            KEY,
            blobs,
            128,
            Box::new(move || format!("gen-{}-{}", IDS.fetch_add(1, Ordering::Relaxed), counter.fetch_add(1, Ordering::Relaxed))),
        );
        let core = Arc::new(bunkerli_core::store::Store::open(&dir.path().join("core.sqlite3")).unwrap());
        vault.attach_nodes(Arc::new(NodeTable::new(core.clone(), DEFAULT_BUDGET).unwrap()));
        let drafter = Arc::new(CoreDrafter::new(vault.clone(), core, Some(dir.path().join("core-blobs"))));
        let store = Store::open(&dir.path().join("store.sqlite3"), OpenOptions::default()).unwrap();
        let head = LocalHead::new("vault");
        store.write(|tx| head.ensure(tx, "vault")).unwrap();
        let clock = Arc::new(AtomicI64::new(1_000_000));
        let c = clock.clone();
        let queue = Queue::new(store.clone(), head.clone(), Arc::new(AppSteps::default())).with_clock(move || c.load(Ordering::SeqCst));
        let posted = Arc::new(Mutex::new(Vec::new()));
        let mut w = World {
            dir,
            mem,
            vault,
            store,
            head,
            queue: queue.clone(),
            ops: Self::placeholder(&queue),
            drafter,
            log: Arc::new(CommitLog::default()),
            clock,
            posted,
            answered: Mutex::new(Default::default()),
            ui_mode: Mutex::new("answer"),
            hooks,
            limits,
        };
        w.ops = w.make_ops(false);
        w
    }

    fn placeholder(queue: &Queue) -> Ops {
        // Replaced at once; the lock it takes is dropped with it.
        let dir = tempfile::tempdir().unwrap();
        let lock = VaultLock::new(dir.path()).unwrap().try_acquire("ops").unwrap().unwrap();
        let world = World::drafter_only();
        Ops::new(queue.clone(), world, lock, OpsConfig::default(), tokio::runtime::Handle::current()).unwrap_or_else(|_| unreachable!())
    }

    fn drafter_only() -> Arc<dyn Drafter> {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::new(KEY, MemoryBlobs::new());
        let core = Arc::new(bunkerli_core::store::Store::open(&dir.path().join("c.sqlite3")).unwrap());
        vault.attach_nodes(Arc::new(NodeTable::new(core.clone(), DEFAULT_BUDGET).unwrap()));
        Arc::new(CoreDrafter::new(vault, core, None))
    }

    fn make_ops(&self, paused: bool) -> Ops {
        let lock = VaultLock::new(self.dir.path()).unwrap().try_acquire("ops").unwrap().expect("the ops lock is free");
        let hooks = self.hooks.clone().map(|h| TestHooks { crash_at: Box::new(move |o, s, p| h(o, s, p)) });
        let config = OpsConfig {
            staging_dir: Some(self.dir.path().join("staging")),
            preview_dir: Some(self.dir.path().join("previews")),
            device_id: "dev-a".into(),
            limits: self.limits.clone().unwrap_or_default(),
            paused,
            ..Default::default()
        };
        Ops::build(
            self.queue.clone(),
            self.drafter.clone(),
            lock,
            config,
            tokio::runtime::Handle::current(),
            Some(Arc::new(Poster(self.posted.clone()))),
            None,
            hooks,
            Box::new(|| 0.0),
        )
        .unwrap()
    }

    /// A new runner over the same store, as after a crash or a quit.
    pub async fn restart(&mut self) {
        self.restart_with(false).await;
    }

    pub async fn restart_with(&mut self, paused: bool) {
        self.ops.shutdown().await;
        let old = std::mem::replace(&mut self.ops, Self::placeholder(&self.queue));
        drop(old);
        self.posted.lock().unwrap().clear();
        self.answered.lock().unwrap().clear();
        self.ops = self.make_ops(paused);
    }

    pub async fn idle(&self) {
        self.ops.run_until_idle().await.unwrap();
    }

    pub fn set_confirmed(&self, root: Option<&str>) {
        self.store.write(|tx| self.head.set_confirmed(tx, root)).unwrap();
    }

    pub fn set_local(&self, root: Option<&str>) {
        self.store.write(|tx| self.head.set_local(tx, root)).unwrap();
    }

    /// A second device's engine: no store of its own, reading only what is on the server.
    pub fn fresh(&self) -> Engine {
        Engine::new(Vault::with_options(KEY, self.mem.clone(), 128, Box::new(|| "fresh".to_string())))
    }

    /// Everything under `root` as a second device reads it, from the server's blobs alone.
    pub fn listing_from_server(&self, root: &str) -> BTreeMap<String, (String, String)> {
        let engine = self.fresh();
        let mut out = BTreeMap::new();
        fn walk(engine: &Engine, dir: &str, path: &[String], out: &mut BTreeMap<String, (String, String)>) {
            for e in engine.read_dir(dir).unwrap() {
                let mut p = path.to_vec();
                p.push(e.name.clone());
                let kind = serde_json::to_value(&e).unwrap()["type"].as_str().unwrap().to_string();
                out.insert(p.join("/"), (kind.clone(), e.hash.clone()));
                if kind == "dir" {
                    walk(engine, &e.hash, &p, out);
                }
            }
        }
        off(|| walk(&engine, root, &[], &mut out));
        out
    }

    pub fn now(&self) -> i64 {
        self.clock.load(Ordering::SeqCst)
    }

    pub fn engine(&self) -> Engine {
        Engine::new(self.vault.clone())
    }

    pub fn state_of(&self, op: &str) -> String {
        self.queue.info(op).unwrap().state
    }

    pub fn failures(&self) -> String {
        self.queue.list().unwrap().iter().filter(|o| o.state == "failed").map(|o| format!("{}: {:?}", o.kind, o.error)).collect::<Vec<_>>().join("; ")
    }

    pub fn source(&self, name: &str, text: &str) -> String {
        let path = self.dir.path().join("src").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path.to_string_lossy().into_owned()
    }

    pub fn advance_to_next_retry(&self) {
        let t: Option<i64> = self
            .store
            .read(|db| Ok(db.query_row("SELECT MIN(not_before) FROM steps WHERE state = 'pending' AND not_before IS NOT NULL", [], |r| r.get(0))?))
            .unwrap();
        if let Some(t) = t {
            if t > self.now() {
                self.clock.store(t, Ordering::SeqCst);
            }
        }
    }

    pub fn local(&self) -> Option<String> {
        self.store.read(|db| self.head.local(db)).unwrap()
    }

    pub fn confirmed(&self) -> Option<String> {
        self.store.read(|db| self.head.confirmed(db)).unwrap()
    }

    pub fn statuses_under(&self, prefix: &[&str]) -> Vec<ItemStatus> {
        self.store.read(|db| self.head.statuses_under(db, &p(prefix))).unwrap()
    }

    pub fn status_of(&self, item: &str) -> Option<ItemStatus> {
        self.store.read(|db| self.head.status_of(db, item)).unwrap()
    }

    pub fn unpushed(&self) -> Vec<StoredEdit> {
        self.store.read(|db| self.head.unpushed_edits(db, None)).unwrap()
    }

    pub fn edits_of(&self, op: &str) -> Vec<StoredEdit> {
        self.store.read(|db| self.head.edits_of(db, op)).unwrap()
    }

    /// The entry at `path` in the local head, as JSON.
    pub fn entry(&self, path: &[&str]) -> Option<Value> {
        let local = self.local()?;
        let engine = self.engine();
        let path = p(path);
        off(move || engine.lookup_path(&local, &path).unwrap().map(|e| serde_json::to_value(e).unwrap()))
    }

    /// Makes the commits the store asks for, as the app's sync engine does. Returns how many.
    pub async fn drive(&self) -> usize {
        let mut made = 0;
        loop {
            let Some(next) = self.ops.push_next().unwrap() else { return made };
            if self.log.head().as_deref() == Some(next.root.as_str()) {
                self.ops.push_done(&next.op, &next.root).await.unwrap();
            } else if self.log.commit(next.parent.as_deref(), &next.root) {
                self.log.notes.lock().unwrap().push(next.note.clone());
                self.ops.push_done(&next.op, &next.root).await.unwrap();
            } else {
                self.ops.base_moved(self.log.head().as_deref()).await.unwrap();
                self.ops.push_conflict(&next.op).unwrap();
            }
            made += 1;
        }
    }

    /// Answers the host steps not yet answered, like the app would.
    pub fn answer_ui(&self) -> usize {
        let mut n = 0;
        let posted = self.posted.lock().unwrap().clone();
        for e in posted {
            let key = format!("{}:{}", e.op, e.step);
            if self.answered.lock().unwrap().contains(&key) {
                continue;
            }
            match *self.ui_mode.lock().unwrap() {
                "answer" => {
                    self.answered.lock().unwrap().insert(key);
                    n += 1;
                    let source = e.input["source"].as_str().unwrap_or("").to_string();
                    let thumb = self.dir.path().join(format!("thumb-{}", e.op));
                    let text = std::fs::read_to_string(&source).unwrap_or_default();
                    std::fs::write(&thumb, format!("thumb of {text}")).unwrap();
                    self.ops.step_done(&e.op, e.step, json!({"thumb": thumb.to_string_lossy()}).as_object().unwrap()).unwrap();
                }
                "refuse" => {
                    self.answered.lock().unwrap().insert(key);
                    n += 1;
                    self.ops.step_failed(&e.op, e.step, "cannot draw this", false).unwrap();
                }
                _ => {}
            }
        }
        n
    }

    fn fingerprint(&self) -> String {
        self.store
            .read(|db| {
                let steps: String = db
                    .prepare("SELECT op, idx, state FROM steps ORDER BY op, idx")?
                    .query_map([], |r| Ok(format!("{}{}{}", r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))?
                    .collect::<std::result::Result<String, _>>()?;
                let ops: String = db
                    .prepare("SELECT id, state FROM operations ORDER BY id")?
                    .query_map([], |r| Ok(format!("{}{}", r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
                    .collect::<std::result::Result<String, _>>()?;
                let vars: i64 = db.query_row("SELECT count(*) FROM vars", [], |r| r.get(0))?;
                Ok(format!("{steps}|{ops}|{vars}|{}|{}|{}", self.log.len(), self.posted.lock().unwrap().len(), self.mem.len()))
            })
            .unwrap()
    }

    /// Runs, drives, answers the UI and moves the clock to the next retry until nothing changes.
    pub async fn settle(&self) {
        let mut quiet = 0;
        for _ in 0..60 {
            let before = self.fingerprint();
            self.ops.run_until_idle().await.unwrap();
            self.drive().await;
            self.answer_ui();
            self.ops.run_until_idle().await.unwrap();
            self.advance_to_next_retry();
            if self.fingerprint() == before {
                quiet += 1;
                if quiet >= 2 {
                    return;
                }
            } else {
                quiet = 0;
            }
        }
        panic!("the store never settled: {:?}", self.queue.list().unwrap().iter().map(|o| format!("{}:{}", o.kind, o.state)).collect::<Vec<_>>());
    }

    /// Makes `files` the vault as another device left it: on the server and both heads.
    pub async fn seed(&self, files: Vec<(Vec<String>, Value)>) -> String {
        let requests = vec![json!({"kind": "set_files", "files": files.iter().map(|(p, e)| json!({"path": p, "entry": e})).collect::<Vec<_>>()})];
        let confirmed = self.confirmed();
        let made = self.drafter.draft_apply(confirmed.as_deref(), "seed", &requests, "vault", false).await.unwrap();
        let root = made.root.clone().unwrap();
        self.drafter.call("push_upload", json!({"root": root})).await.unwrap();
        self.store
            .write(|tx| {
                self.head.set_confirmed(tx, Some(&root))?;
                self.head.set_local(tx, Some(&root))
            })
            .unwrap();
        self.log.remote(&root);
        root
    }

    /// The tree under `root` (default: the local head) as path -> (type, hash).
    pub fn listing(&self, root: Option<&str>) -> BTreeMap<String, (String, String)> {
        let top = root.map(String::from).or_else(|| self.local());
        let mut out = BTreeMap::new();
        let Some(top) = top else { return out };
        fn walk(engine: &Engine, dir: &str, path: &[String], out: &mut BTreeMap<String, (String, String)>) {
            for e in engine.read_dir(dir).unwrap() {
                let mut p = path.to_vec();
                p.push(e.name.clone());
                let v = serde_json::to_value(&e).unwrap();
                let kind = v["type"].as_str().unwrap().to_string();
                out.insert(p.join("/"), (kind.clone(), e.hash.clone()));
                if kind == "dir" {
                    walk(engine, &e.hash, &p, out);
                }
            }
        }
        let engine = self.engine();
        off(|| walk(&engine, &top, &[], &mut out));
        out
    }

    pub fn read_back(&self, hash: &str) -> String {
        let target: PathBuf = self.dir.path().join(format!("readback-{hash}"));
        let engine = self.engine();
        off(|| engine.read_file_to(hash, &target, &Op::default()).unwrap());
        std::fs::read_to_string(target).unwrap()
    }

    /// Another device's commit on top of the server's head, made by `work` from that head.
    pub fn theirs(&self, work: impl FnOnce(&bunkerli_core::vault::Batch, Option<&str>) -> String + Send) -> String {
        let engine = self.engine();
        let head = self.log.head();
        let root = off(|| {
            let batch = engine.batch();
            let root = work(&batch, head.as_deref());
            batch.flush().unwrap();
            root
        });
        self.log.remote(&root);
        root
    }
}

/// Runs engine calls on a plain thread: the engine blocks on its own runtime, which tokio refuses
/// on its threads (a `#[tokio::test]` body included).
pub fn off<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| s.spawn(work).join().unwrap())
}

pub fn exists(path: &Path) -> bool {
    path.exists()
}
