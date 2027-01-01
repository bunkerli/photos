#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use bunkerli_core::blobs::MemoryBlobs;
use bunkerli_core::roots::nodes::{DEFAULT_BUDGET, NodeTable};
use bunkerli_core::store::Store;
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_core::vault::{Engine, Vault};

pub const KEY: [u8; 32] = [9; 32];

pub fn strs(p: &[&str]) -> Vec<String> {
    p.iter().map(|s| s.to_string()).collect()
}

pub fn file(name: &str, hash: &str) -> TreeEntry {
    TreeEntry {
        name: name.into(),
        hash: hash.into(),
        kind: EntryKind::File,
        size: Some(1),
        count: None,
        id: None,
        modified: None,
        created: None,
        conflicts: Vec::new(),
        extra: Default::default(),
    }
}

pub fn fake_hash(n: u64) -> String {
    format!("a{:063x}", n)
}

static DIRS: AtomicUsize = AtomicUsize::new(0);

pub fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("bunkerli_{name}_{}_{}", std::process::id(), DIRS.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

pub struct Rig {
    pub mem: Arc<MemoryBlobs>,
    pub vault: Arc<Vault>,
    pub store: Arc<Store>,
    pub dir: PathBuf,
    counter: Arc<AtomicUsize>,
}

fn vault(mem: &Arc<MemoryBlobs>, counter: &Arc<AtomicUsize>) -> Arc<Vault> {
    let counter = counter.clone();
    Vault::with_options(KEY, mem.clone(), 32, Box::new(move || format!("gen-{}", counter.fetch_add(1, Ordering::Relaxed))))
}

impl Rig {
    pub fn new(name: &str) -> Rig {
        let dir = temp_dir(name);
        Rig::open(dir, MemoryBlobs::new(), Arc::new(AtomicUsize::new(0)))
    }

    fn open(dir: PathBuf, mem: Arc<MemoryBlobs>, counter: Arc<AtomicUsize>) -> Rig {
        let vault = vault(&mem, &counter);
        let store = Arc::new(Store::open(&dir.join("core.sqlite3")).unwrap());
        vault.attach_nodes(Arc::new(NodeTable::new(store.clone(), DEFAULT_BUDGET).unwrap()));
        Rig { mem, vault, store, dir, counter }
    }

    /// The same directory and blobs, with a new store, vault and head (as after a restart).
    pub fn reopen(self) -> Rig {
        let Rig { mem, dir, counter, vault, store } = self;
        drop((vault, store));
        Rig::open(dir, mem, counter)
    }

    /// Puts `entries` in the vault as another device's commit and returns its root.
    pub fn seed(&self, entries: Vec<(Vec<String>, TreeEntry)>) -> String {
        let batch = self.engine().batch();
        let root = batch
            .set_entries(None, entries.into_iter().map(|(path, entry)| bunkerli_core::vault::PathEntry { path, entry }).collect(), false)
            .unwrap();
        batch.flush().unwrap();
        root
    }

    pub fn engine(&self) -> Engine {
        Engine::new(self.vault.clone())
    }
}
