//! Copies what a commit's tree refers to, children before parents.
//!
//! A blob is written only once everything it refers to is confirmed on the mirror, so a blob that
//! is there means its whole subtree is: the walk stops at the first node it finds already
//! mirrored, whichever device put it there, and needs no record of its own. Nodes and manifests
//! are read once, to find what they refer to, and held (they are small) until they are written;
//! chunks are only named by the walk and fetched, from the device's cache when it has them,
//! by the write.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::lease::{Gate, SMALL_TIMEOUT, put_timeout};
use super::packs::{PACK_BELOW, Packs};
use super::target::MirrorTarget;
use super::{Layout, require_hash};
use crate::crypto;
use crate::error::{Error, Result};
use crate::power;
use crate::tree::dir_tree::{DecodedNode, Leaf};
use crate::tree::node::{EntryKind, FileManifest, TreeEntry};
use crate::vault::{Op, Vault, checked};

/// Blobs held before they are written (a walk emits them in dependency order, so any prefix can
/// be written): at most this many, or this many bytes of the nodes and manifests among them.
const FLUSH_ITEMS: usize = 2048;
const FLUSH_BYTES: usize = 32 * 1024 * 1024;
/// Writes and existence checks in flight at once (one while saving energy).
const WORKERS: usize = 4;
const PROBE_WORKERS: usize = 8;

pub use crate::tree::children::{Children, TreeKind, children_of};

#[derive(Default)]
pub struct Stats {
    pub written: AtomicU64,
    pub bytes: AtomicU64,
    /// Blobs found on the mirror already.
    pub found: AtomicU64,
}

struct Item {
    hash: String,
    /// 0 for a chunk, 1 for a manifest, above that a node: one more than the highest thing it
    /// refers to that was not already mirrored. Everything of a lower height is written first.
    height: u32,
    body: Option<Vec<u8>>,
}

#[derive(Default)]
struct Pending {
    items: Vec<Item>,
    heights: HashMap<String, u32>,
    held: usize,
}

impl Pending {
    fn full(&self) -> bool {
        self.items.len() >= FLUSH_ITEMS || self.held >= FLUSH_BYTES
    }
}

pub struct Copier {
    vault: Arc<Vault>,
    target: Arc<dyn MirrorTarget>,
    layout: Layout,
    gate: Arc<dyn Gate>,
    packs: Arc<Packs>,
    op: Arc<Op>,
    present: Mutex<HashSet<String>>,
    absent: Mutex<HashSet<String>>,
    /// Blobs the vault has deleted for good: an older commit that refers to one is copied
    /// without it, since the server no longer has it.
    gone: HashSet<String>,
    pub stats: Stats,
}

impl Copier {
    pub fn new(
        vault: Arc<Vault>,
        target: Arc<dyn MirrorTarget>,
        layout: Layout,
        gate: Arc<dyn Gate>,
        packs: Arc<Packs>,
        op: Arc<Op>,
    ) -> Copier {
        Copier {
            vault,
            target,
            layout,
            gate,
            packs,
            op,
            present: Mutex::new(HashSet::new()),
            absent: Mutex::new(HashSet::new()),
            gone: HashSet::new(),
            stats: Stats::default(),
        }
    }

    pub fn with_gone(mut self, gone: HashSet<String>) -> Copier {
        self.gone = gone;
        self
    }

    /// The mirror no longer has `hash` (it was deleted there).
    pub fn forget(&self, hash: &str) {
        self.present.lock().unwrap().remove(hash);
        self.absent.lock().unwrap().insert(hash.to_string());
    }

    /// How many small blobs have been handed to the open pack, and how many of them are in packs
    /// that are written: a commit walked when the first had reached some number is on the mirror
    /// once the second has. Both are 0 with packing off, when everything is written as it goes.
    pub fn position(&self) -> u64 {
        self.packs.position()
    }

    pub fn durable(&self) -> u64 {
        self.packs.durable()
    }

    /// Writes the open pack: after this everything walked so far is on the mirror.
    pub fn finish(&self) -> Result<()> {
        self.packs.seal_all()
    }

    /// Makes sure the tree at `root`, and everything it refers to, is on the mirror (or, for small
    /// blobs, waiting in the open pack: see [Copier::finish]).
    pub fn mirror_tree(&self, root: &str, kind: TreeKind) -> Result<()> {
        let mut pending = Pending::default();
        self.walk_node(root, kind, &mut pending)?;
        self.flush(&mut pending)
    }

    /// Makes sure the folder `scope` of the vault root at `root`, and everything in it, is on the
    /// mirror, along with the nodes of the root that lead to it. The other entries of the root
    /// are not followed, so a root node on the mirror does not mean its other folders are: it is
    /// never taken as a reason to stop, and always read again.
    pub fn mirror_scope(&self, root: &str, scope: &str) -> Result<()> {
        let mut pending = Pending::default();
        self.walk_root(root, scope, &mut pending)?;
        self.flush(&mut pending)
    }

    fn walk_root(&self, hash: &str, scope: &str, pending: &mut Pending) -> Result<u32> {
        require_hash(hash)?;
        if let Some(height) = pending.heights.get(hash) {
            return Ok(*height);
        }
        self.op.check()?;
        let cipher = self.fetch(hash)?;
        let plain = crypto::decrypt_blob(&cipher, &self.vault.key)?;
        let mut height = 0;
        match TreeEntry::decode_node(hash, &plain)? {
            DecodedNode::Pointers(_, pointers) => {
                for pointer in pointers {
                    height = height.max(self.walk_root(&pointer.hash, scope, pending)?);
                }
            }
            DecodedNode::Leaves(entries) => {
                for TreeEntry { name, hash, kind, conflicts, .. } in entries {
                    if name != scope {
                        continue;
                    }
                    require_hash(&hash)?;
                    for version in &conflicts {
                        height = height.max(self.walk_file(&version.hash, pending)?);
                    }
                    height = height.max(match kind {
                        EntryKind::File => self.walk_file(&hash, pending)?,
                        EntryKind::Dir => self.walk_node(&hash, TreeKind::Dir, pending)?,
                        EntryKind::Index => self.walk_node(&hash, TreeKind::Index, pending)?,
                    });
                }
            }
        }
        let height = height + 1;
        self.push(pending, Item { hash: hash.to_string(), height, body: Some(cipher) })?;
        Ok(height)
    }

    fn is_present(&self, hash: &str) -> bool {
        self.present.lock().unwrap().contains(hash)
    }

    fn mark_present(&self, hash: &str) {
        self.absent.lock().unwrap().remove(hash);
        self.present.lock().unwrap().insert(hash.to_string());
    }

    /// Whether the mirror has `hash`, asking it only when this run has not learned the answer.
    /// A stale "not there" costs a repeated write of the same bytes, nothing more.
    fn probe(&self, hash: &str) -> Result<bool> {
        if self.is_present(hash) {
            return Ok(true);
        }
        if self.packs.contains(hash) {
            self.stats.found.fetch_add(1, Ordering::Relaxed);
            self.mark_present(hash);
            return Ok(true);
        }
        if self.absent.lock().unwrap().contains(hash) {
            return Ok(false);
        }
        self.gate.ensure(SMALL_TIMEOUT)?;
        let there = self.target.exists(&self.layout.blob(hash), SMALL_TIMEOUT)?;
        if there {
            self.stats.found.fetch_add(1, Ordering::Relaxed);
            self.present.lock().unwrap().insert(hash.to_string());
        } else {
            self.absent.lock().unwrap().insert(hash.to_string());
        }
        Ok(there)
    }

    /// [probe](Self::probe) for several at once, so a node's children are checked side by side.
    fn probe_many(&self, hashes: &[&str]) -> Result<()> {
        let unknown: Vec<&str> = {
            let (present, absent) = (self.present.lock().unwrap(), self.absent.lock().unwrap());
            hashes.iter().copied().filter(|h| !present.contains(*h) && !absent.contains(*h)).collect()
        };
        if unknown.len() < 2 {
            return Ok(());
        }
        self.parallel(&unknown, power::parallelism(PROBE_WORKERS), |hash| self.probe(hash).map(|_| ()))
    }

    fn parallel<T: Sync>(&self, items: &[T], workers: usize, work: impl Fn(&T) -> Result<()> + Sync) -> Result<()> {
        let next = AtomicUsize::new(0);
        let failure: Mutex<Option<Error>> = Mutex::new(None);
        std::thread::scope(|scope| {
            for _ in 0..workers.min(items.len()).max(1) {
                scope.spawn(|| {
                    loop {
                        if failure.lock().unwrap().is_some() {
                            return;
                        }
                        let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) else { return };
                        if let Err(e) = work(item) {
                            failure.lock().unwrap().get_or_insert(e);
                            return;
                        }
                    }
                });
            }
        });
        failure.into_inner().unwrap().map_or(Ok(()), Err)
    }

    fn fetch(&self, hash: &str) -> Result<Vec<u8>> {
        checked(hash, self.vault.blobs.get(hash)?)
    }

    fn push(&self, pending: &mut Pending, item: Item) -> Result<()> {
        pending.held += item.body.as_ref().map_or(0, Vec::len);
        pending.heights.insert(item.hash.clone(), item.height);
        pending.items.push(item);
        if pending.full() { self.flush(pending) } else { Ok(()) }
    }

    fn walk_node(&self, hash: &str, kind: TreeKind, pending: &mut Pending) -> Result<u32> {
        require_hash(hash)?;
        if self.gone.contains(hash) {
            return Ok(0);
        }
        if let Some(height) = pending.heights.get(hash) {
            return Ok(*height);
        }
        if self.probe(hash)? {
            return Ok(0);
        }
        self.op.check()?;
        let cipher = self.fetch(hash)?;
        let plain = crypto::decrypt_blob(&cipher, &self.vault.key)?;
        let children = children_of(hash, &plain, kind)?;
        let ids: Vec<&str> = children.files.iter().map(String::as_str).chain(children.nodes.iter().map(|(h, _)| h.as_str())).collect();
        self.probe_many(&ids)?;
        let mut height = 0;
        for file in &children.files {
            height = height.max(self.walk_file(file, pending)?);
        }
        for (child, child_kind) in &children.nodes {
            height = height.max(self.walk_node(child, *child_kind, pending)?);
        }
        let height = height + 1;
        self.push(pending, Item { hash: hash.to_string(), height, body: Some(cipher) })?;
        Ok(height)
    }

    fn walk_file(&self, hash: &str, pending: &mut Pending) -> Result<u32> {
        require_hash(hash)?;
        if self.gone.contains(hash) {
            return Ok(0);
        }
        if let Some(height) = pending.heights.get(hash) {
            return Ok(*height);
        }
        if self.probe(hash)? {
            return Ok(0);
        }
        self.op.check()?;
        let cipher = self.fetch(hash)?;
        let manifest: FileManifest = serde_json::from_slice(&crypto::decrypt_blob(&cipher, &self.vault.key)?)?;
        for chunk in &manifest.chunks {
            require_hash(chunk)?;
            if !pending.heights.contains_key(chunk) && !self.is_present(chunk) {
                self.push(pending, Item { hash: chunk.clone(), height: 0, body: None })?;
            }
        }
        self.push(pending, Item { hash: hash.to_string(), height: 1, body: Some(cipher) })?;
        Ok(1)
    }

    fn flush(&self, pending: &mut Pending) -> Result<()> {
        let items = std::mem::take(&mut pending.items);
        pending.heights.clear();
        pending.held = 0;
        let mut levels: BTreeMap<u32, Vec<Item>> = BTreeMap::new();
        for item in items {
            levels.entry(item.height).or_default().push(item);
        }
        for level in levels.into_values() {
            self.parallel(&level, power::parallelism(WORKERS), |item| self.write(item))?;
        }
        Ok(())
    }

    fn write(&self, item: &Item) -> Result<()> {
        self.op.check()?;
        if self.is_present(&item.hash) || self.gone.contains(&item.hash) {
            return Ok(());
        }
        self.gate.ensure(SMALL_TIMEOUT)?;
        if self.probe(&item.hash)? {
            return Ok(());
        }
        let fetched;
        let bytes: &[u8] = match &item.body {
            Some(body) => body,
            None => {
                fetched = self.fetch(&item.hash)?;
                &fetched
            }
        };
        if self.packs.enabled() {
            if bytes.len() < PACK_BELOW {
                self.packs.add(&item.hash, bytes.to_vec())?;
                self.stats.written.fetch_add(1, Ordering::Relaxed);
                self.stats.bytes.fetch_add(bytes.len() as u64, Ordering::Relaxed);
                self.op.add_done(bytes.len() as u64);
                return Ok(());
            }
            if item.height >= 1 {
                self.packs.seal_all()?;
            }
        }
        if crypto::hash_hex(bytes) != item.hash {
            return Err(Error::Format(format!("blob {} no longer matches its hash: not writing it", &item.hash[..12])));
        }
        let timeout = put_timeout(bytes.len());
        self.gate.ensure(timeout)?;
        self.target.put(&self.layout.blob(&item.hash), bytes, timeout)?;
        self.mark_present(&item.hash);
        self.stats.written.fetch_add(1, Ordering::Relaxed);
        self.stats.bytes.fetch_add(bytes.len() as u64, Ordering::Relaxed);
        self.op.add_done(bytes.len() as u64);
        Ok(())
    }
}
