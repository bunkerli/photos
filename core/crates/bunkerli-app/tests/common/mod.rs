#![allow(dead_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bunkerli_app::CoreDrafter;
use bunkerli_core::blobs::MemoryBlobs;
use bunkerli_core::roots::nodes::{DEFAULT_BUDGET, NodeTable};
use bunkerli_core::vault::Vault;
use bunkerli_store::live::QueryCx;
use bunkerli_store::ops::{Drafter, Projections, Queue, StepRegistry};
use bunkerli_store::projections::{HeadKind, ProjectionRunner};
use bunkerli_store::*;
use serde_json::{Value, json};

static IDS: AtomicUsize = AtomicUsize::new(0);

pub struct NoSteps;

impl StepRegistry for NoSteps {
    fn describe(&self, _spec: &Value, _db: &rusqlite::Connection, _head: &LocalHead) -> Result<ops::StepInfo> {
        Err(Error::Format("this rig has no steps".into()))
    }

    fn run<'a>(&'a self, _spec: &'a Value, _ctx: &'a mut ops::StepContext) -> ops::BoxFuture<'a, Result<ops::Outcome>> {
        Box::pin(async { Err(Error::Format("this rig has no steps".into())) })
    }
}

/// A real engine, a node store, the vault's store, a local head and a projection runner.
pub struct Rig {
    pub dir: tempfile::TempDir,
    pub drafter: Arc<CoreDrafter>,
    pub store: Store,
    pub head: LocalHead,
    pub runner: Arc<ProjectionRunner>,
    pub queue: Queue,
}

pub fn fake_hash(n: u64) -> String {
    format!("a{n:063x}")
}

pub fn file(name: &str, hash: &str, id: &str) -> Value {
    json!({"name": name, "hash": hash, "type": "file", "size": 1, "id": id})
}

impl Rig {
    pub fn new() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let counter = Arc::new(AtomicUsize::new(0));
        let vault = Vault::with_options(
            [9; 32],
            MemoryBlobs::new(),
            32,
            Box::new(move || format!("gen-{}-{}", IDS.fetch_add(1, Ordering::Relaxed), counter.fetch_add(1, Ordering::Relaxed))),
        );
        let core = Arc::new(bunkerli_core::store::Store::open(&dir.path().join("core.sqlite3")).unwrap());
        vault.attach_nodes(Arc::new(NodeTable::new(core.clone(), DEFAULT_BUDGET).unwrap()));
        let drafter = Arc::new(CoreDrafter::new(vault, core, None));
        let store = Store::open(&dir.path().join("store.sqlite3"), OpenOptions::default()).unwrap();
        let head = LocalHead::new("vault");
        store.write(|tx| head.ensure(tx, "vault")).unwrap();
        let runner = ProjectionRunner::new(store.clone(), drafter.clone());
        let queue = Queue::new(store.clone(), head.clone(), Arc::new(NoSteps));
        Rig { dir, drafter, store, head, runner, queue }
    }

    pub fn cx(&self) -> QueryCx {
        QueryCx {
            store: self.store.clone(),
            head: self.head.clone(),
            engine: self.drafter.clone(),
            queue: self.queue.clone(),
            bytes: Arc::new(|_| (0, 0)),
        }
    }

    /// Makes `requests` to the local head and brings the projections with it, in one transaction.
    pub async fn change(&self, requests: Vec<Value>, step: i64) {
        let base = self.store.read(|db| self.head.local(db)).unwrap();
        let result = self.drafter.draft_apply(base.as_deref(), "t", &requests, "vault", false).await.unwrap();
        let prepared = self.runner.prepare("vault", HeadKind::Local, base.as_deref(), result.root.as_deref()).await.unwrap();
        let draft = PendingDraft { base, op: "t".into(), step, result };
        self.store
            .write(|tx| {
                self.head.record(tx, &draft)?;
                self.runner.apply(tx, &prepared)
            })
            .unwrap();
    }

    pub async fn add(&self, path: &[&str], n: u64) {
        let id = format!("id-{}", path.join("-"));
        self.change(vec![json!({"kind": "set_files", "files": [{"path": path, "entry": file(path.last().unwrap(), &fake_hash(n), &id)}]})], n as i64).await;
    }
}
