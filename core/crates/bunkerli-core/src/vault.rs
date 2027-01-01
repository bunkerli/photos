use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use crate::fsx::File;
use std::future::Future;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::task::Poll;
use std::time::Duration;
use crate::time::Instant;


use crate::blobs::{Blobs, FetchTiming};
use crate::chunker::{Chunker, MAX_CHUNK};
use crate::crypto::{self, Key};
use crate::error::{Error, Result};
use crate::roots::nodes::{LocalNodes, NodeTable};
use crate::roots::placeholder::GuardedBlobs;
use crate::tree::dir_tree::{DEFAULT_ONE_IN, DiffEntry, DirEdit, DirRef, DirTree, IndexRecord, NodeStore, cmp_key};
use crate::tree::node::{EntryKind, FileManifest, TreeEntry, normalize_name};
use crate::tree::photo_index::{self, EditOutcome, PhotoOp, PhotoRecord};

/// Decrypted tree nodes kept in memory, by total size: a 100k-photo library's folders and
/// index are about 30 MB of nodes.
const NODE_CACHE_BYTES: usize = 64 * 1024 * 1024;
const UPLOAD_FLUSH_COUNT: usize = 64;
const UPLOAD_FLUSH_BYTES: usize = 24 * 1024 * 1024;
/// With packing on, blobs are held until the small ones fill a pack, but never more than this
/// many at once (the server answers at most 10,000 in one existence check or batch).
const UPLOAD_FLUSH_MAX_COUNT: usize = 4096;
/// The most small blobs sent in one batch request, whatever the pack size (the server refuses
/// batches over 64 MB).
const MAX_BATCH_BYTES: usize = 32 * 1024 * 1024;
const UPLOAD_THREADS: usize = 8;
const FILE_WORKERS: usize = 10;

/// The largest file [Engine::read_small_file_to] will read: it is assembled in memory.
const SMALL_FILE_LIMIT: u64 = 4 * 1024 * 1024;
/// Keep a bulk metadata read bounded even if a caller hands it an entire large library.
/// Each group is two batched blob requests in the usual one-chunk-per-file case: manifests,
/// then contents.
const SMALL_FILE_BATCH: usize = 256;
const SMALL_FILE_BATCH_BYTES: u64 = 64 * 1024 * 1024;
/// The most plaintext one [Engine::read_small_files_bytes] call returns, since it is all held in
/// memory (and then in the caller's) at once.
const SMALL_FILE_RETURN_BYTES: u64 = 16 * 1024 * 1024;

#[cfg(not(target_arch = "wasm32"))]
fn available_threads() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2)
}

#[cfg(target_arch = "wasm32")]
fn available_threads() -> usize {
    1
}

/// For CPU-bound work (chunk encryption within one file): more than the core count just adds
/// contention, since there's no I/O wait for the extra threads to hide behind.
pub(crate) fn worker_count() -> usize {
    crate::power::parallelism(available_threads().clamp(1, 4))
}

/// Downloads spend their time waiting on I/O. Keep foreground files concurrent even
/// on battery or on a single-core device; conserve background transfers separately.
fn download_workers(priority: crate::network::Priority, conserving: bool, chunks: usize) -> usize {
    let limit = if conserving && priority != crate::network::Priority::High { 1 } else { 4 };
    limit.min(chunks)
}

/// For the outer, per-file worker pool (`batch_add_files`): each file spends most of its time
/// waiting on its own network upload, not on this thread's CPU, so this deliberately isn't
/// tied to core count the way [worker_count] is — more workers in flight hides more of that
/// wait, until the network itself is the limit.
pub(crate) fn file_worker_count() -> usize {
    crate::power::parallelism(FILE_WORKERS)
}

/// One long-running operation's shared state: cancelled from one thread, its progress read from
/// another (polled, or told to `on_progress` as it moves).
#[derive(Default)]
pub struct Op {
    pub cancelled: AtomicBool,
    pub done: AtomicU64,
    pub total: AtomicU64,
    woken: tokio::sync::Notify,
    on_progress: std::sync::OnceLock<Box<dyn Fn(u64, u64) + Send + Sync>>,
}

thread_local! { static READ_OP: RefCell<Option<Arc<Op>>> = const { RefCell::new(None) }; }
pub(crate) struct ReadScope(Option<Arc<Op>>);
pub(crate) fn enter_read_op(op: Arc<Op>) -> ReadScope { ReadScope(READ_OP.with(|current| current.replace(Some(op)))) }
impl Drop for ReadScope {
    fn drop(&mut self) { READ_OP.with(|current| current.replace(self.0.take())); }
}
fn read_op() -> Arc<Op> { READ_OP.with(|current| current.borrow().clone()).unwrap_or_default() }

/// Runs `work` unless `op` is cancelled first, in which case `work` is dropped (a request in
/// flight is abandoned) and this is [Error::Cancelled].
pub async fn cancellable<T>(op: &Op, work: impl Future<Output = Result<T>>) -> Result<T> {
    let mut work = std::pin::pin!(work);
    let mut cancelled = std::pin::pin!(async {
        loop {
            let woken = op.woken.notified();
            tokio::pin!(woken);
            woken.as_mut().enable();
            if op.cancelled.load(Ordering::Acquire) {
                return;
            }
            woken.await;
        }
    });
    std::future::poll_fn(|cx| {
        if let Poll::Ready(result) = work.as_mut().poll(cx) {
            return Poll::Ready(result);
        }
        if cancelled.as_mut().poll(cx).is_ready() {
            return Poll::Ready(Err(Error::Cancelled));
        }
        Poll::Pending
    })
    .await
}

/// Writes `bytes` to `target` through a `.part` neighbour that is only renamed into place when
/// complete, so a failure never leaves a partial file that looks whole.
fn write_whole(target: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = target.parent() {
        crate::fsx::create_dir_all(parent)?;
    }
    let temp = PathBuf::from(format!("{}.{}.part", target.display(), random_id()));
    let written = crate::fsx::write(&temp, bytes).and_then(|()| crate::fsx::rename(&temp, target));
    if let Err(e) = written {
        let _ = crate::fsx::remove_file(&temp);
        return Err(e.into());
    }
    Ok(())
}

impl Op {
    /// Cancels the operation, waking any request [cancellable] is waiting on.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.woken.notify_waiters();
    }

    pub fn check(&self) -> Result<()> {
        if self.cancelled.load(Ordering::Relaxed) { Err(Error::Cancelled) } else { Ok(()) }
    }

    /// Calls `listener` with (done, total) each time either moves; only the first one set is kept.
    pub fn on_progress(&self, listener: impl Fn(u64, u64) + Send + Sync + 'static) {
        let _ = self.on_progress.set(Box::new(listener));
    }

    pub fn add_done(&self, n: u64) {
        self.done.fetch_add(n, Ordering::Relaxed);
        self.told();
    }

    pub fn add_total(&self, n: u64) {
        self.total.fetch_add(n, Ordering::Relaxed);
        self.told();
    }

    pub fn set_total(&self, n: u64) {
        self.total.store(n, Ordering::Relaxed);
        self.told();
    }

    fn told(&self) {
        if let Some(listener) = self.on_progress.get() {
            listener(self.done.load(Ordering::Relaxed), self.total.load(Ordering::Relaxed));
        }
    }
}

/// What one file read cost, summed over the blobs it fetched (the manifest, then the chunks,
/// which are fetched side by side, so `wait` and `body` can add up to more than the wall time).
/// `wait` and `body` are as in [FetchTiming]; `manifest` and `chunks` are wall time per phase.
#[derive(Clone, Copy, Default)]
pub struct ReadStats {
    pub blobs: u32,
    pub local: u32,
    pub wire_bytes: u64,
    pub wait: Duration,
    pub body: Duration,
    pub decrypt: Duration,
    pub in_flight: u32,
    pub http2: u32,
    pub manifest: Duration,
    pub chunks: Duration,
}

impl ReadStats {
    fn merge(&mut self, other: ReadStats) {
        self.blobs += other.blobs;
        self.local += other.local;
        self.wire_bytes += other.wire_bytes;
        self.wait += other.wait;
        self.body += other.body;
        self.decrypt += other.decrypt;
        self.in_flight = self.in_flight.max(other.in_flight);
        self.http2 += other.http2;
    }

    fn add(&mut self, timing: FetchTiming, decrypt: Duration) {
        self.blobs += 1;
        self.local += u32::from(timing.local);
        self.wire_bytes += timing.bytes as u64;
        self.wait += timing.wait;
        self.body += timing.body;
        self.decrypt += decrypt;
        self.in_flight = self.in_flight.max(timing.in_flight as u32);
        self.http2 += u32::from(timing.http2);
    }
}

pub struct Vault {
    pub key: Key,
    pub blobs: Arc<dyn Blobs>,
    chunker: Chunker,
    one_in: u32,
    node_cache: Mutex<NodeCache>,
    node_table: OnceLock<Arc<NodeTable>>,
    id_gen: Box<dyn Fn() -> String + Send + Sync>,
}

pub fn random_id() -> String {
    let mut bytes = [0u8; 16];
    crate::rng::fill(&mut bytes);
    hex::encode(bytes)
}

impl Vault {
    pub fn new(key: Key, blobs: Arc<dyn Blobs>) -> Arc<Vault> {
        Self::with_options(key, blobs, DEFAULT_ONE_IN, Box::new(random_id))
    }

    pub fn with_options(
        key: Key,
        blobs: Arc<dyn Blobs>,
        one_in: u32,
        id_gen: Box<dyn Fn() -> String + Send + Sync>,
    ) -> Arc<Vault> {
        Arc::new(Vault {
            key,
            blobs: Arc::new(GuardedBlobs(blobs)),
            chunker: Chunker::for_vault(&key),
            one_in,
            node_cache: Mutex::new(NodeCache::default()),
            node_table: OnceLock::new(),
            id_gen,
        })
    }

    pub(crate) fn new_id(&self) -> String {
        (self.id_gen)()
    }

    /// Makes the node table the place nodes are read from before the network, and the place
    /// nodes read from the network are kept. Only the first table attached is used.
    pub fn attach_nodes(&self, table: Arc<NodeTable>) {
        let _ = self.node_table.set(table);
    }

    pub fn nodes(&self) -> Option<&Arc<NodeTable>> {
        self.node_table.get()
    }

    /// Remembers a node that is on the server: in memory, and in the node table when there is one.
    fn remember(&self, hash: String, node: Arc<Vec<u8>>) {
        if let Some(table) = self.node_table.get() {
            let _ = table.cache(&hash, &node);
        }
        self.node_cache.lock().unwrap().insert(hash, node);
    }

    fn read_plain(&self, hash: &str) -> Result<Vec<u8>> {
        crypto::decrypt_blob(&checked(hash, self.blobs.get(hash)?)?, &self.key)
    }

    fn read_plain_timed(&self, hash: &str, stats: &mut ReadStats) -> Result<Vec<u8>> {
        let (cipher, timing) = self.blobs.get_timed(hash)?;
        let start = Instant::now();
        let plain = crypto::decrypt_blob(&checked(hash, cipher)?, &self.key)?;
        stats.add(timing, start.elapsed());
        Ok(plain)
    }

    fn read_plain_cancellable(&self, hash: &str, stats: &mut ReadStats, op: &Op) -> Result<Vec<u8>> {
        crate::blobs::runtime().block_on(crate::network::scope(
            crate::network::current(),
            cancellable(op, self.read_plain_timed_async(hash, stats)),
        ))
    }

    fn read_manifest_cancellable(&self, hash: &str, cache: Option<&Path>, stats: &mut ReadStats, op: &Op) -> Result<FileManifest> {
        crate::blobs::runtime().block_on(crate::network::scope(
            crate::network::current(),
            cancellable(op, self.read_manifest_timed_async(hash, cache, stats)),
        ))
    }

    async fn read_plain_timed_async(&self, hash: &str, stats: &mut ReadStats) -> Result<Vec<u8>> {
        let (cipher, timing) = self.blobs.get_timed_async(hash).await?;
        let start = Instant::now();
        let plain = crypto::decrypt_blob(&checked(hash, cipher)?, &self.key)?;
        stats.add(timing, start.elapsed());
        Ok(plain)
    }

    /// The manifest of file `hash`, from the copy at `cache` if there is a readable one there
    /// (see [Engine::read_file_to_cached]), otherwise fetched and then saved there.
    fn read_manifest_timed(&self, hash: &str, cache: Option<&Path>, stats: &mut ReadStats) -> Result<FileManifest> {
        if let Some(manifest) = cache.and_then(cached_manifest) {
            return Ok(manifest);
        }
        let plain = self.read_plain_timed(hash, stats)?;
        let manifest = serde_json::from_slice(&plain)?;
        if let Some(path) = cache {
            save_manifest(path, &plain);
        }
        Ok(manifest)
    }

    async fn read_manifest_timed_async(&self, hash: &str, cache: Option<&Path>, stats: &mut ReadStats) -> Result<FileManifest> {
        if let Some(manifest) = cache.and_then(cached_manifest) {
            return Ok(manifest);
        }
        let plain = self.read_plain_timed_async(hash, stats).await?;
        let manifest = serde_json::from_slice(&plain)?;
        if let Some(path) = cache {
            save_manifest(path, &plain);
        }
        Ok(manifest)
    }

    fn cached_node(&self, hash: &str) -> Result<Option<Arc<Vec<u8>>>> {
        if let Some(hit) = self.node_cache.lock().unwrap().get(hash) { return Ok(Some(hit)); }
        if let Some(plain) = self.node_table.get().map(|t| t.get(hash)).transpose()?.flatten() {
            let plain = Arc::new(plain);
            self.node_cache.lock().unwrap().insert(hash.to_string(), plain.clone());
            return Ok(Some(plain));
        }
        Ok(None)
    }

    fn prefetch_nodes(&self, hashes: &[String]) -> Result<()> {
        let op = read_op();
        op.check()?;
        let mut missing = Vec::new();
        let mut seen = HashSet::new();
        for hash in hashes {
            if seen.insert(hash) && self.cached_node(hash)?.is_none() { missing.push(hash.clone()); }
        }
        if missing.is_empty() { return Ok(()); }
        log::debug!("metadata frontier: nodes={}, cache_hits={}, missing={}", seen.len(), seen.len() - missing.len(), missing.len());
        self.blobs.get_many(&missing, &op, &mut |hash, cipher| {
            op.check()?;
            let plain = crypto::decrypt_blob(&checked(hash, cipher)?, &self.key)?;
            self.remember(hash.to_string(), Arc::new(plain));
            Ok(())
        })?;
        if let Some(table) = self.node_table.get() { table.flush()?; }
        Ok(())
    }

    fn read_node(&self, hash: &str) -> Result<Arc<Vec<u8>>> {
        read_op().check()?;
        if let Some(hit) = self.cached_node(hash)? { return Ok(hit); }
        self.prefetch_nodes(&[hash.to_string()])?;
        self.cached_node(hash)?.ok_or_else(|| Error::NotFound(hash.to_string()))
    }

}

/// Least recently used goes first once the nodes held pass [`NODE_CACHE_BYTES`].
#[derive(Default)]
struct NodeCache {
    nodes: HashMap<String, (Arc<Vec<u8>>, u64)>,
    by_use: BTreeMap<u64, String>,
    bytes: usize,
    tick: u64,
}

impl NodeCache {
    fn get(&mut self, hash: &str) -> Option<Arc<Vec<u8>>> {
        let (node, used) = self.nodes.get_mut(hash)?;
        self.by_use.remove(used);
        self.tick += 1;
        *used = self.tick;
        self.by_use.insert(self.tick, hash.to_string());
        Some(node.clone())
    }

    fn insert(&mut self, hash: String, node: Arc<Vec<u8>>) {
        if self.nodes.contains_key(&hash) {
            return;
        }
        self.tick += 1;
        self.bytes += node.len();
        self.by_use.insert(self.tick, hash.clone());
        self.nodes.insert(hash, (node, self.tick));
        while self.bytes > NODE_CACHE_BYTES && self.by_use.len() > 1 {
            let Some((_, oldest)) = self.by_use.pop_first() else { break };
            if let Some((node, _)) = self.nodes.remove(&oldest) {
                self.bytes -= node.len();
            }
        }
    }
}

/// A manifest saved by [save_manifest], or None if there is none or it can't be read (it is
/// then fetched again).
fn cached_manifest(path: &Path) -> Option<FileManifest> {
    serde_json::from_slice(&crate::fsx::read(path).ok()?).ok()
}

/// Saves a manifest's bytes at `path` for [cached_manifest], through a temporary neighbour so a
/// reader never sees half of it. Best effort: a manifest that can't be saved is just fetched
/// again next time.
fn save_manifest(path: &Path, plain: &[u8]) {
    let temp = PathBuf::from(format!("{}.{}.part", path.display(), random_id()));
    let saved = path
        .parent()
        .map_or(Ok(()), crate::fsx::create_dir_all)
        .and_then(|()| crate::fsx::write(&temp, plain))
        .and_then(|()| crate::fsx::rename(&temp, path));
    if saved.is_err() {
        let _ = crate::fsx::remove_file(&temp);
    }
}

/// `cipher`, if it is the blob asked for. Another of this vault's blobs would decrypt just as
/// well, so a server (or a pack index) handing back the wrong one is only caught here.
pub(crate) fn checked(hash: &str, cipher: Vec<u8>) -> Result<Vec<u8>> {
    if crypto::hash_hex(&cipher) == hash {
        Ok(cipher)
    } else {
        Err(Error::Format(format!("blob {} came back with different content", &hash[..hash.len().min(12)])))
    }
}

struct Nodes {
    vault: Arc<Vault>,
    sink: Option<Arc<UploadBatch>>,
    local: Option<Arc<LocalNodes>>,
}

impl NodeStore for Nodes {
    fn prefetch(&self, hashes: &[String]) -> Result<()> {
        let missing: Vec<_> = hashes.iter().filter(|h| self.local.as_ref().and_then(|l| l.get(h)).is_none()).cloned().collect();
        self.vault.prefetch_nodes(&missing)
    }

    fn read(&self, hash: &str) -> Result<Vec<u8>> {
        if let Some(plain) = self.local.as_ref().and_then(|l| l.get(hash)) {
            return Ok(plain);
        }
        Ok(self.vault.read_node(hash)?.as_ref().clone())
    }

    /// A node written is also remembered once it is on the server, so reading the new version
    /// of a folder after a commit costs no request for the nodes this device wrote.
    fn write(&self, plaintext: &[u8]) -> Result<String> {
        let enc = crypto::content_encrypt(plaintext, &self.vault.key);
        if let Some(local) = &self.local {
            local.put(enc.hash.clone(), plaintext.to_vec());
            return Ok(enc.hash);
        }
        let node = (enc.hash.clone(), Arc::new(plaintext.to_vec()));
        match &self.sink {
            Some(sink) => {
                sink.put(enc.hash.clone(), enc.bytes)?;
                sink.written_nodes.lock().unwrap().push(node);
            }
            None => {
                self.vault.blobs.put(&enc.hash, &enc.bytes)?;
                self.vault.remember(node.0, node.1);
            }
        }
        Ok(enc.hash)
    }
}

#[derive(Default)]
struct Pending {
    items: Vec<(String, Vec<u8>)>,
    bytes: usize,
    /// Of [bytes](Self::bytes), those of blobs smaller than the server's pack size.
    small: usize,
}

/// One request's worth of [UploadBatch::send]: a blob on its own, or small blobs sent together.
enum Job<'a> {
    One(&'a (String, Vec<u8>)),
    Batch(Vec<&'a (String, Vec<u8>)>),
}

/// Collects encrypted blobs and sends only those the server doesn't already
/// have, in bulk. Nothing is guaranteed stored until [`UploadBatch::flush`].
pub struct UploadBatch {
    blobs: Arc<dyn Blobs>,
    pending: Mutex<Pending>,
    seen: Mutex<HashSet<String>>,
    /// Bytes of encrypted blobs handed to this batch, and how many of them are on the server
    /// (sent, or already there). Polled from another thread to show upload progress.
    to_send: AtomicU64,
    sent: AtomicU64,
    /// Decrypted tree nodes written through this batch, for the node cache once they are on
    /// the server: a node that never got there must not be readable as if it had.
    written_nodes: Mutex<Vec<(String, Arc<Vec<u8>>)>>,
}

#[derive(Default, Debug)]
pub struct UploadStats {
    pub uploaded: usize,
    pub deduped: usize,
}

impl UploadBatch {
    fn new(blobs: Arc<dyn Blobs>) -> UploadBatch {
        UploadBatch {
            blobs,
            pending: Mutex::new(Pending::default()),
            seen: Mutex::new(HashSet::new()),
            to_send: AtomicU64::new(0),
            sent: AtomicU64::new(0),
            written_nodes: Mutex::new(Vec::new()),
        }
    }

    /// `(sent, to_send)` in bytes.
    pub fn progress(&self) -> (u64, u64) {
        (self.sent.load(Ordering::Relaxed), self.to_send.load(Ordering::Relaxed))
    }

    fn put(&self, hash: String, bytes: Vec<u8>) -> Result<()> {
        if !self.seen.lock().unwrap().insert(hash.clone()) {
            return Ok(());
        }
        self.to_send.fetch_add(bytes.len() as u64, Ordering::Relaxed);
        let pack = self.blobs.pack_size();
        let ready = {
            let mut p = self.pending.lock().unwrap();
            p.bytes += bytes.len();
            if pack.is_some_and(|size| bytes.len() < size) {
                p.small += bytes.len();
            }
            p.items.push((hash, bytes));
            let full = match pack {
                // Small blobs wait until they fill a pack: the server then stores them as one.
                Some(size) => p.small >= size.min(MAX_BATCH_BYTES) || p.items.len() >= UPLOAD_FLUSH_MAX_COUNT,
                None => p.items.len() >= UPLOAD_FLUSH_COUNT,
            };
            if full || p.bytes >= UPLOAD_FLUSH_BYTES {
                Some(std::mem::take(&mut *p))
            } else {
                None
            }
        };
        match ready {
            Some(p) => self.send(p.items, None, &Op::default()).map(|_| ()),
            None => Ok(()),
        }
    }

    pub fn flush(&self) -> Result<UploadStats> {
        let p = std::mem::take(&mut *self.pending.lock().unwrap());
        self.send(p.items, None, &Op::default())
    }

    /// Sends `items` now, past the buffer, telling `on_sent` the hashes of each blob (or pack of
    /// small ones) as soon as the server has it, so progress can follow blob by blob. Cancelling
    /// `op` abandons the requests in flight and starts no more.
    fn send_reporting(&self, items: Vec<(String, Vec<u8>)>, on_sent: &(dyn Fn(&[String]) + Sync), op: &Op) -> Result<UploadStats> {
        self.to_send.fetch_add(items.iter().map(|(_, b)| b.len() as u64).sum(), Ordering::Relaxed);
        self.send(items, Some(on_sent), op)
    }

    /// Sends one blob right away, on the calling thread, skipping the buffer and the check for
    /// what the server already has (storing a blob it has is a no-op there). Cancelling `op`
    /// abandons the request in flight.
    fn put_now(&self, hash: String, bytes: Vec<u8>, op: &Op) -> Result<()> {
        if !self.seen.lock().unwrap().insert(hash.clone()) {
            return Ok(());
        }
        self.to_send.fetch_add(bytes.len() as u64, Ordering::Relaxed);
        if let Err(e) = self.blobs.put_cancellable(&hash, &bytes, op) {
            self.seen.lock().unwrap().remove(&hash);
            return Err(e);
        }
        self.sent.fetch_add(bytes.len() as u64, Ordering::Relaxed);
        Ok(())
    }

    fn send(&self, items: Vec<(String, Vec<u8>)>, on_sent: Option<&(dyn Fn(&[String]) + Sync)>, op: &Op) -> Result<UploadStats> {
        if items.is_empty() {
            return Ok(UploadStats::default());
        }
        op.check()?;
        let hashes: Vec<String> = items.iter().map(|(h, _)| h.clone()).collect();
        let existing = self.blobs.existing(&hashes)?;
        let deduped = items.iter().filter(|(h, _)| existing.contains(h)).count();
        let already: usize = items.iter().filter(|(h, _)| existing.contains(h)).map(|(_, b)| b.len()).sum();
        self.sent.fetch_add(already as u64, Ordering::Relaxed);
        if let Some(on_sent) = on_sent {
            let present: Vec<String> = hashes.iter().filter(|h| existing.contains(*h)).cloned().collect();
            if !present.is_empty() {
                on_sent(&present);
            }
        }
        let missing: Vec<&(String, Vec<u8>)> = items.iter().filter(|(h, _)| !existing.contains(h)).collect();
        let jobs = Self::jobs(&missing, self.blobs.pack_size());

        let next = std::sync::atomic::AtomicUsize::new(0);
        let failure: Mutex<Option<Error>> = Mutex::new(None);
        let network_context = crate::network::current();
        crate::threads::scope(|s| {
            for _ in 0..crate::power::parallelism(UPLOAD_THREADS).min(jobs.len()) {
                s.spawn(|| {
                    let _network = crate::network::enter(network_context.clone());
                    loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= jobs.len() || failure.lock().unwrap().is_some() {
                        break;
                    }
                    let (result, bytes) = match &jobs[i] {
                        Job::One(item) => (self.blobs.put_cancellable(&item.0, &item.1, op), item.1.len()),
                        Job::Batch(group) => (self.blobs.put_batch_cancellable(group, op), group.iter().map(|item| item.1.len()).sum::<usize>()),
                    };
                    match result {
                        Ok(()) => {
                            self.sent.fetch_add(bytes as u64, Ordering::Relaxed);
                            if let Some(on_sent) = on_sent {
                                let done: Vec<String> = match &jobs[i] {
                                    Job::One(item) => vec![item.0.clone()],
                                    Job::Batch(group) => group.iter().map(|item| item.0.clone()).collect(),
                                };
                                on_sent(&done);
                            }
                        }
                        Err(e) => {
                            failure.lock().unwrap().get_or_insert(e);
                        }
                    }
                    }
                });
            }
        });
        if let Some(e) = failure.into_inner().unwrap() {
            return Err(e);
        }
        Ok(UploadStats { uploaded: missing.len(), deduped })
    }

    /// With a pack size, blobs smaller than it are grouped into batches of about a pack each (the
    /// last may be smaller: the server stages it until more arrive); everything else goes alone.
    fn jobs<'a>(missing: &[&'a (String, Vec<u8>)], pack: Option<usize>) -> Vec<Job<'a>> {
        let mut jobs = Vec::new();
        let mut group = Vec::new();
        let mut group_bytes = 0;
        for &item in missing {
            match pack {
                Some(size) if item.1.len() < size => {
                    group_bytes += item.1.len();
                    group.push(item);
                    if group_bytes >= size.min(MAX_BATCH_BYTES) {
                        jobs.push(Job::Batch(std::mem::take(&mut group)));
                        group_bytes = 0;
                    }
                }
                _ => jobs.push(Job::One(item)),
            }
        }
        if !group.is_empty() {
            jobs.push(Job::Batch(group));
        }
        jobs
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Removed,
    Modified,
}

/// Files with identical content: [Engine::find_duplicates].
pub struct DuplicateGroup {
    pub hash: String,
    pub size: u64,
    pub paths: Vec<Vec<String>>,
}

pub struct TreeChange {
    pub path: String,
    pub kind: ChangeKind,
    pub old: Option<TreeEntry>,
    pub new: Option<TreeEntry>,
}

/// What [`Batch`] does with a file's encrypted blobs as it reads the file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ingest {
    /// Nothing: only the hash is wanted.
    Hash,
    /// Buffered and sent in bulk, when enough has gathered or at [`Batch::flush`].
    Stage,
    /// Sent one by one as soon as each is encrypted, so the first bytes go out while the rest of
    /// the file is still being read.
    Send,
    /// Written to the batch's blob directory, to be sent later (see [`Batch::encrypt_file_local`]).
    Local,
}

pub struct FileAdded {
    pub hash: String,
    pub size: u64,
}

pub struct PathEntry {
    pub path: Vec<String>,
    pub entry: TreeEntry,
}

pub struct OfflinePlan {
    pub files: Vec<Option<Vec<TreeEntry>>>,
    pub metadata: Vec<String>,
}

/// Everything read-only: listings, lookups, diffs, downloads.
pub struct Engine {
    vault: Arc<Vault>,
}

impl Engine {
    pub fn new(vault: Arc<Vault>) -> Engine {
        Engine { vault }
    }

    pub fn vault(&self) -> &Arc<Vault> {
        &self.vault
    }

    fn tree(&self) -> DirTree {
        DirTree::new(Arc::new(Nodes { vault: self.vault.clone(), sink: None, local: None }), self.vault.one_in)
    }

    pub fn read_dir(&self, root: &str) -> Result<Vec<TreeEntry>> { self.tree().read_all(root) }
    pub fn read_dirs(&self, roots: &[String]) -> Result<Vec<Vec<TreeEntry>>> { self.tree().read_many(roots) }
    pub fn prefetch_nodes(&self, hashes: &[String]) -> Result<()> { self.vault.prefetch_nodes(hashes) }
    pub(crate) fn node(&self, hash: &str) -> Result<Arc<Vec<u8>>> { self.vault.read_node(hash) }
    pub fn photo_reads(&self, roots: &[String]) -> Result<Vec<Vec<PhotoRecord>>> { self.photo_tree().read_many(roots) }


    /// The leaves of the directory at `root` in order, with the decrypted bytes of each one
    /// that is not in `known` (the caller keeps leaves by hash, and a leaf never changes). Only
    /// the internal nodes and the missing leaves are read.
    pub fn read_dir_leaves(&self, root: &str, known: &HashSet<String>) -> Result<Vec<(String, Option<Arc<Vec<u8>>>)>> {
        let tree = self.tree();
        let hashes = tree.leaf_hashes(root)?;
        tree.prefetch(hashes.iter().filter(|h| !known.contains(*h)).map(String::as_str))?;
        hashes
            .into_iter()
            .map(|h| {
                let bytes = if known.contains(&h) { None } else { Some(self.vault.read_node(&h)?) };
                Ok((h, bytes))
            })
            .collect()
    }

    pub fn dir_count(&self, root: &str) -> Result<u64> {
        self.tree().count(root)
    }

    pub fn dir_lookup(&self, root: &str, name: &str) -> Result<Option<TreeEntry>> {
        self.tree().lookup(root, name)
    }

    pub fn diff(&self, old: Option<&str>, new: Option<&str>) -> Result<Vec<DiffEntry>> {
        self.tree().diff(old, new)
    }

    fn index_tree(&self) -> DirTree<IndexRecord> {
        DirTree::new(Arc::new(Nodes { vault: self.vault.clone(), sink: None, local: None }), self.vault.one_in)
    }

    /// Up to `limit` records of an index tree in key order, strictly after `after`.
    pub fn index_scan(&self, root: &str, after: Option<&str>, limit: usize) -> Result<Vec<IndexRecord>> {
        self.index_tree().scan(root, after, limit)
    }

    pub fn index_get(&self, root: &str, key: &str) -> Result<Option<IndexRecord>> {
        self.index_tree().lookup(root, key)
    }

    fn photo_tree(&self) -> DirTree<PhotoRecord> {
        DirTree::new(Arc::new(Nodes { vault: self.vault.clone(), sink: None, local: None }), self.vault.one_in)
    }

    pub fn photo_index_get(&self, root: &str, key: &str) -> Result<Option<PhotoRecord>> {
        self.photo_tree().lookup(root, key)
    }

    /// Every record of a photo index, in key order (newest first).
    pub fn photo_index_read(&self, root: &str) -> Result<Vec<PhotoRecord>> {
        self.photo_tree().read_all(root)
    }

    /// The records that differ between two versions of a photo index, reading only the leaves
    /// that changed.
    pub fn photo_index_diff(&self, old: Option<&str>, new: Option<&str>) -> Result<Vec<DiffEntry<PhotoRecord>>> {
        self.photo_tree().diff(old, new)
    }

    /// The entry at `path` under `root`, reading only the nodes on the way.
    pub fn lookup_path(&self, root: &str, path: &[String]) -> Result<Option<TreeEntry>> {
        let tree = self.tree();
        let mut dir = root.to_string();
        for (i, name) in path.iter().enumerate() {
            if i == path.len() - 1 {
                return tree.lookup(&dir, name);
            }
            let Some(entry) = tree.lookup_dir(&dir, name)? else { return Ok(None) };
            dir = entry.hash;
        }
        Ok(None)
    }

    /// Everything that differs between two versions of the whole tree, by
    /// path, descending only into directories whose hashes differ.
    pub fn tree_diff(&self, old: Option<&str>, new: Option<&str>) -> Result<Vec<TreeChange>> {
        let tree = self.tree();
        let mut out = Vec::new();
        Self::diff_dir(&tree, old, new, "", &mut out)?;
        Ok(out)
    }

    fn diff_dir(tree: &DirTree, old: Option<&str>, new: Option<&str>, prefix: &str, out: &mut Vec<TreeChange>) -> Result<()> {
        if old == new {
            return Ok(());
        }
        for d in tree.diff(old, new)? {
            let name = &d.old.as_ref().or(d.new.as_ref()).expect("a diff entry has a side").name;
            let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
            match (d.old, d.new) {
                (None, Some(n)) => out.push(TreeChange { path, kind: ChangeKind::Added, old: None, new: Some(n) }),
                (Some(o), None) => out.push(TreeChange { path, kind: ChangeKind::Removed, old: Some(o), new: None }),
                (Some(o), Some(n)) if o.kind == EntryKind::Dir && n.kind == EntryKind::Dir => {
                    Self::diff_dir(tree, Some(&o.hash), Some(&n.hash), &path, out)?;
                }
                (Some(o), Some(n)) => out.push(TreeChange { path, kind: ChangeKind::Modified, old: Some(o), new: Some(n) }),
                (None, None) => {}
            }
        }
        Ok(())
    }

    /// How many entries [`Self::tree_diff`] would list, counting up to `limit` and then stopping
    /// without reading any more of the tree. Entries named in `skip` (at any depth) are not
    /// counted, nor is anything below them.
    pub fn tree_diff_size(&self, old: Option<&str>, new: Option<&str>, limit: usize, skip: &[String]) -> Result<usize> {
        let tree = self.tree();
        let mut count = 0;
        Self::count_diff(&tree, old, new, limit, skip, &mut count)?;
        Ok(count.min(limit))
    }

    fn count_diff(tree: &DirTree, old: Option<&str>, new: Option<&str>, limit: usize, skip: &[String], count: &mut usize) -> Result<()> {
        use std::ops::ControlFlow;
        if old == new || *count >= limit {
            return Ok(());
        }
        // A file replaced by a folder arrives as a removal and an addition; `diff` pairs them into one change.
        let mut one_sided: HashMap<String, bool> = HashMap::new();
        let mut failed = None;
        tree.diff_each(old, new, |d| {
            let name = d.old.as_ref().or(d.new.as_ref()).expect("a diff entry has a side").name.clone();
            if skip.contains(&name) {
                return ControlFlow::Continue(());
            }
            match (d.old, d.new) {
                (Some(o), Some(n)) if o.kind == EntryKind::Dir && n.kind == EntryKind::Dir => {
                    if let Err(e) = Self::count_diff(tree, Some(&o.hash), Some(&n.hash), limit, skip, count) {
                        failed = Some(e);
                        return ControlFlow::Break(());
                    }
                }
                (None, None) => {}
                (o, n) if o.is_some() != n.is_some() => {
                    let added = n.is_some();
                    if one_sided.get(&name) == Some(&!added) {
                        one_sided.remove(&name);
                    } else {
                        one_sided.insert(name, added);
                        *count += 1;
                    }
                }
                _ => *count += 1,
            }
            if *count >= limit { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
        })?;
        failed.map_or(Ok(()), Err)
    }

    /// Files under `base` in `root` whose content is identical: file entries with the same hash
    /// (the same bytes always give the same hash within a vault). Paths are relative to `base`.
    /// Folders named in `skip` (e.g. `.thumbs`), indexes and empty files are left out. Groups
    /// come biggest file first. Reports each folder read as progress on `op`, and stops when
    /// it is cancelled.
    pub fn find_duplicates(&self, root: &str, base: &[String], skip: &[String], op: &Op) -> Result<Vec<DuplicateGroup>> {
        Ok(self.files_by_content(root, base, skip, op)?.into_iter().filter(|g| g.paths.len() > 1).collect())
    }

    /// Every non-empty file under `base` in `root`, grouped by content (one group per hash, a
    /// single path for a file with no copies), in the same order and with the same rules as
    /// [`Self::find_duplicates`]. What an app keeps to bring duplicates up to date from a tree
    /// diff instead of walking everything again.
    pub fn files_by_content(&self, root: &str, base: &[String], skip: &[String], op: &Op) -> Result<Vec<DuplicateGroup>> {
        let start = if base.is_empty() {
            root.to_string()
        } else {
            match self.lookup_path(root, base)? {
                Some(e) if e.kind == EntryKind::Dir => e.hash,
                _ => return Ok(Vec::new()),
            }
        };
        let mut by_hash: HashMap<String, (u64, Vec<Vec<String>>)> = HashMap::new();
        let mut folders = vec![(start, Vec::<String>::new())];
        while let Some((dir, path)) = folders.pop() {
            op.check()?;
            for entry in self.read_dir(&dir)? {
                let mut child = path.clone();
                child.push(entry.name.clone());
                match entry.kind {
                    EntryKind::Dir if !skip.contains(&entry.name) => folders.push((entry.hash, child)),
                    EntryKind::File => match entry.size {
                        Some(size) if size > 0 => by_hash.entry(entry.hash).or_insert_with(|| (size, Vec::new())).1.push(child),
                        _ => {}
                    },
                    _ => {}
                }
            }
            op.add_done(1);
        }
        let mut groups: Vec<DuplicateGroup> = by_hash
            .into_iter()
            .map(|(hash, (size, mut paths))| {
                paths.sort();
                DuplicateGroup { hash, size, paths }
            })
            .collect();
        groups.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.paths[0].cmp(&b.paths[0])));
        Ok(groups)
    }

    /// How many files, and how many bytes of them, are in the folder `root` and everything under
    /// it. Indexes are not counted. Reports each folder read as progress on `op`.
    pub fn subtree_stats(&self, root: &str, op: &Op) -> Result<(u64, u64)> {
        let (mut files, mut bytes) = (0u64, 0u64);
        let mut folders = vec![root.to_string()];
        while let Some(dir) = folders.pop() {
            op.check()?;
            for entry in self.read_dir(&dir)? {
                match entry.kind {
                    EntryKind::Dir => folders.push(entry.hash),
                    EntryKind::File => {
                        files += 1;
                        bytes += entry.size.unwrap_or(0);
                    }
                    EntryKind::Index => {}
                }
            }
            op.add_done(1);
        }
        Ok((files, bytes))
    }

    pub fn offline_plan(&self, root: &str, paths: &[Vec<String>], op: &Op) -> Result<OfflinePlan> {
        let tree = self.tree();
        let mut files = vec![None; paths.len()];
        let mut pending = Vec::new();
        for (owner, path) in paths.iter().enumerate() {
            op.check()?;
            let mut hash = root.to_string();
            let mut found = None;
            for (i, name) in path.iter().enumerate() {
                found = tree.lookup(&hash, name)?;
                match &found {
                    Some(entry) if i + 1 == path.len() => {}
                    Some(entry) if entry.kind == EntryKind::Dir => hash = entry.hash.clone(),
                    _ => { found = None; break; }
                }
            }
            if path.is_empty() {
                files[owner] = Some(Vec::new());
                pending.push((owner, root.to_string()));
            } else if let Some(entry) = found {
                files[owner] = Some(Vec::new());
                match entry.kind {
                    EntryKind::File => files[owner].as_mut().unwrap().push(entry),
                    EntryKind::Dir => pending.push((owner, entry.hash)),
                    EntryKind::Index => {}
                }
            }
        }
        while !pending.is_empty() {
            op.check()?;
            let entries = tree.read_many(&pending.iter().map(|(_, h)| h.clone()).collect::<Vec<_>>())?;
            let mut next = Vec::new();
            for ((owner, _), entries) in pending.into_iter().zip(entries) {
                for entry in entries {
                    match entry.kind {
                        EntryKind::File => files[owner].as_mut().unwrap().push(entry),
                        EntryKind::Dir => next.push((owner, entry.hash)),
                        EntryKind::Index => {}
                    }
                }
            }
            pending = next;
        }
        let mut metadata: Vec<_> = tree.read_hashes().into_iter().collect();
        metadata.sort();
        Ok(OfflinePlan { files, metadata })
    }

    pub fn cache_blobs(&self, hashes: &[String], dir: &Path, op: &Op) -> Result<Vec<(String, u64)>> {
        let mut missing = Vec::new();
        let mut sizes = Vec::new();
        let mut seen = HashSet::new();
        for hash in hashes {
            op.check()?;
            if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
                return Err(Error::Format("invalid offline blob hash".into()));
            }
            if !seen.insert(hash) { continue; }
            let path = dir.join(&hash[..2]).join(hash);
            match crate::fsx::read(path) {
                Ok(cipher) => {
                    let size = cipher.len() as u64;
                    crypto::decrypt_blob(&checked(hash, cipher)?, &self.vault.key)?;
                    sizes.push((hash.clone(), size));
                }
                Err(_) => missing.push(hash.clone()),
            }
        }
        self.vault.blobs.get_many(&missing, op, &mut |hash, cipher| {
            op.check()?;
            let cipher = checked(hash, cipher)?;
            crypto::decrypt_blob(&cipher, &self.vault.key)?;
            let path = dir.join(&hash[..2]).join(hash);
            crate::fsx::create_dir_all(path.parent().unwrap())?;
            let temp = path.with_extension(format!("{}.part", random_id()));
            let saved = crate::fsx::write(&temp, &cipher).and_then(|()| crate::fsx::rename(&temp, &path));
            if let Err(error) = saved { let _ = crate::fsx::remove_file(temp); return Err(error.into()); }
            sizes.push((hash.to_string(), cipher.len() as u64));
            Ok(())
        })?;
        Ok(sizes)
    }

    pub fn offline_cache_file(&self, hash: &str, dir: &Path, op: &Op) -> Result<Vec<(String, u64)>> {
        let mut sizes = self.cache_blobs(&[hash.to_string()], dir, op)?;
        let cipher = crate::fsx::read(dir.join(&hash[..2]).join(hash))?;
        let manifest: FileManifest = serde_json::from_slice(&crypto::decrypt_blob(&checked(hash, cipher)?, &self.vault.key)?)?;
        sizes.extend(self.cache_blobs(&manifest.chunks, dir, op)?);
        Ok(sizes)
    }

    pub fn read_manifest(&self, hash: &str) -> Result<FileManifest> {
        let mut stats = ReadStats::default();
        self.vault.read_manifest_timed(hash, None, &mut stats)
    }

    /// Fetches the manifest of file `hash` (the list of its chunks, which has to be read before
    /// the first chunk can be asked for) and saves it at `cache`, where
    /// [read_file_to_cached](Self::read_file_to_cached) finds it. Does nothing if it is there
    /// already. A future for a task on [crate::blobs::runtime], like
    /// [read_small_file_to](Self::read_small_file_to): it holds no thread while it waits, and a
    /// cancel drops the request in flight.
    pub async fn prefetch_manifest(&self, hash: &str, cache: &Path, op: &Op) -> Result<()> {
        op.check()?;
        let mut stats = ReadStats::default();
        cancellable(op, self.vault.read_manifest_timed_async(hash, Some(cache), &mut stats)).await?;
        Ok(())
    }

    /// Decrypts a file to `target`, streaming through a `.part` neighbour that
    /// is only renamed into place when complete — so a cancel, a lost
    /// connection or a crash never leaves a partial file that looks whole.
    /// Does nothing if `target` already exists.
    pub fn read_file_to(&self, hash: &str, target: &Path, op: &Op) -> Result<ReadStats> {
        self.read_file_to_cached(hash, target, None, op)
    }

    /// [read_file_to](Self::read_file_to) that takes the file's manifest from `manifest` when
    /// there is one there, and saves it there when there is not, so a later read (or a
    /// [prefetch_manifest](Self::prefetch_manifest) before it) skips that fetch.
    pub fn read_file_to_cached(&self, hash: &str, target: &Path, manifest: Option<&Path>, op: &Op) -> Result<ReadStats> {
        let mut stats = ReadStats::default();
        if crate::fsx::exists(target) {
            return Ok(stats);
        }
        if let Some(parent) = target.parent() {
            crate::fsx::create_dir_all(parent)?;
        }
        let start = Instant::now();
        let manifest = self.vault.read_manifest_cancellable(hash, manifest, &mut stats, op)?;
        stats.manifest = start.elapsed();
        op.set_total(manifest.size);

        let temp = PathBuf::from(format!("{}.part", target.display()));
        let start = Instant::now();
        let result = self.write_chunks(&manifest, &temp, op, &mut stats);
        stats.chunks = start.elapsed();
        match result {
            Ok(()) => crate::fsx::rename(&temp, target).map(|()| stats).map_err(Error::from),
            Err(e) => {
                let _ = crate::fsx::remove_file(&temp);
                Err(e)
            }
        }
    }

    /// [read_file_to](Self::read_file_to) for a small file (a thumbnail: at most
    /// [SMALL_FILE_LIMIT]) as a future for a task on [crate::blobs::runtime]: it holds no thread
    /// while it waits on the network, so any number can be under way, and a cancel drops the
    /// request in flight (over HTTP/2 that ends its stream) instead of waiting for it to
    /// finish. Only the last step, writing the file, runs on a blocking thread, briefly. It reads
    /// the whole file into memory, so a larger one is refused: use `read_file_to`.
    pub async fn read_small_file_to(&self, hash: &str, target: &Path, op: &Op) -> Result<ReadStats> {
        let mut stats = ReadStats::default();
        if crate::fsx::exists(target) {
            return Ok(stats);
        }
        op.check()?;
        let start = Instant::now();
        let manifest_bytes = cancellable(op, self.vault.read_plain_timed_async(hash, &mut stats)).await?;
        let manifest: FileManifest = serde_json::from_slice(&manifest_bytes)?;
        stats.manifest = start.elapsed();
        if manifest.size > SMALL_FILE_LIMIT {
            return Err(Error::Format(format!("{} bytes is too large to read as a small file", manifest.size)));
        }
        op.set_total(manifest.size);

        let start = Instant::now();
        let mut plain = Vec::with_capacity(manifest.size as usize);
        for chunk in &manifest.chunks {
            let piece = cancellable(op, self.vault.read_plain_timed_async(chunk, &mut stats)).await?;
            op.add_done(piece.len() as u64);
            plain.extend_from_slice(&piece);
        }
        stats.chunks = start.elapsed();

        let target = target.to_path_buf();
        tokio::task::spawn_blocking(move || write_whole(&target, &plain))
            .await
            .map_err(|e| Error::Io(e.to_string()))??;
        Ok(stats)
    }

    /// Materializes many small files with batched blob reads. Unlike calling
    /// [read_small_file_to](Self::read_small_file_to) repeatedly, this fetches a group's
    /// manifests together and then all of their content chunks together. Existing targets are
    /// left alone and every new target is written through a `.part` neighbour.
    pub fn read_small_files_to(&self, files: &[(String, PathBuf)], op: &Op) -> Result<()> {
        let pending = files
            .iter()
            .filter(|(_, target)| !crate::fsx::exists(target))
            .collect::<Vec<_>>();
        let hashes = pending.iter().map(|(hash, _)| hash.clone()).collect::<Vec<_>>();
        self.read_small_files_with(&hashes, op, &mut |i, plain| write_whole(&pending[i].1, &plain))
    }

    /// [read_small_files_to](Self::read_small_files_to) that hands each file's plaintext to
    /// `sink` (with its index in `hashes`) instead of writing it, so nothing touches the disk.
    /// The files' total size must not exceed [SMALL_FILE_RETURN_BYTES]: the caller splits a
    /// larger list into calls, as the plaintext of every file in `hashes` is not held at once
    /// by this method but a caller collecting them would.
    pub fn read_small_files_bytes(&self, hashes: &[String], op: &Op) -> Result<Vec<Vec<u8>>> {
        let mut out = vec![Vec::new(); hashes.len()];
        let mut held = 0u64;
        self.read_small_files_with(hashes, op, &mut |i, plain| {
            held += plain.len() as u64;
            if held > SMALL_FILE_RETURN_BYTES {
                return Err(Error::Format(format!(
                    "the small files total more than {SMALL_FILE_RETURN_BYTES} bytes: read fewer at a time"
                )));
            }
            out[i] = plain;
            Ok(())
        })?;
        Ok(out)
    }

    fn read_small_files_with(
        &self,
        hashes: &[String],
        op: &Op,
        sink: &mut dyn FnMut(usize, Vec<u8>) -> Result<()>,
    ) -> Result<()> {
        let indexed = hashes.iter().enumerate().collect::<Vec<_>>();
        for group in indexed.chunks(SMALL_FILE_BATCH) {
            op.check()?;
            let mut seen_manifests = HashSet::new();
            let manifest_hashes = group
                .iter()
                .map(|(_, hash)| (*hash).clone())
                .filter(|hash| seen_manifests.insert(hash.clone()))
                .collect::<Vec<_>>();
            let mut manifest_bytes = HashMap::new();
            self.vault.blobs.get_many(&manifest_hashes, op, &mut |hash, cipher| {
                op.check()?;
                let plain = crypto::decrypt_blob(&checked(hash, cipher)?, &self.vault.key)?;
                manifest_bytes.insert(hash.to_string(), plain);
                Ok(())
            })?;

            let mut manifests = Vec::with_capacity(group.len());
            for (_, hash) in group {
                let bytes = manifest_bytes
                    .get(*hash)
                    .ok_or_else(|| Error::NotFound((*hash).clone()))?;
                let manifest: FileManifest = serde_json::from_slice(bytes)?;
                if manifest.size > SMALL_FILE_LIMIT {
                    return Err(Error::Format(format!(
                        "{} bytes is too large to read as a small file",
                        manifest.size
                    )));
                }
                op.add_total(manifest.size);
                manifests.push(manifest);
            }

            let mut start = 0;
            while start < manifests.len() {
                let mut end = start;
                let mut bytes = 0;
                while end < manifests.len()
                    && (end == start || bytes + manifests[end].size <= SMALL_FILE_BATCH_BYTES)
                {
                    bytes += manifests[end].size;
                    end += 1;
                }

                let mut chunk_hashes = Vec::new();
                let mut seen_chunks = HashSet::new();
                for manifest in &manifests[start..end] {
                    for chunk in &manifest.chunks {
                        if seen_chunks.insert(chunk.clone()) {
                            chunk_hashes.push(chunk.clone());
                        }
                    }
                }
                let mut chunks = HashMap::new();
                self.vault.blobs.get_many(&chunk_hashes, op, &mut |hash, cipher| {
                    op.check()?;
                    let plain = crypto::decrypt_blob(&checked(hash, cipher)?, &self.vault.key)?;
                    chunks.insert(hash.to_string(), plain);
                    Ok(())
                })?;

                for ((index, _), manifest) in group[start..end].iter().zip(&manifests[start..end]) {
                    op.check()?;
                    let mut plain = Vec::with_capacity(manifest.size as usize);
                    for chunk in &manifest.chunks {
                        plain.extend_from_slice(
                            chunks
                                .get(chunk)
                                .ok_or_else(|| Error::NotFound(chunk.clone()))?,
                        );
                    }
                    if plain.len() as u64 != manifest.size {
                        return Err(Error::Format(format!(
                            "small file has {} bytes, manifest says {}",
                            plain.len(),
                            manifest.size
                        )));
                    }
                    let len = plain.len() as u64;
                    sink(*index, plain)?;
                    op.add_done(len);
                }
                start = end;
            }
        }
        Ok(())
    }

    /// The perceptual hash and size of the small picture `hash`, decrypted and decoded in memory:
    /// its plaintext never reaches the disk or the caller.
    pub fn phash_vault_file(&self, hash: &str, op: &Op) -> Result<crate::phash::Hashed> {
        let bytes = self.read_small_files_bytes(&[hash.to_string()], op)?.remove(0);
        crate::phash::hash_bytes(&bytes)
    }

    /// [phash::compare_files](crate::phash::compare_files) for two small pictures by vault hash.
    pub fn compare_vault_files(&self, a: &str, b: &str, op: &Op) -> Result<crate::phash::Comparison> {
        let files = self.read_small_files_bytes(&[a.to_string(), b.to_string()], op)?;
        crate::phash::compare_bytes(&files[0], &files[1])
    }

    /// The pixel size of the picture `hash` from the first megabyte of its first chunk, without
    /// reading the rest or writing anything.
    pub fn image_size_vault_file(&self, hash: &str, op: &Op) -> Result<Option<(u32, u32)>> {
        Ok(self.head_vault_file(hash, op)?.and_then(|head| crate::phash::image_size(&head)))
    }

    /// The first megabyte of the file `hash` (of its first chunk), without reading the rest or
    /// writing anything: what its header says (its size, format and metadata).
    pub fn head_vault_file(&self, hash: &str, op: &Op) -> Result<Option<Vec<u8>>> {
        let manifest = self.read_manifest(hash)?;
        let Some(first) = manifest.chunks.first() else { return Ok(None) };
        op.check()?;
        let mut plain = self.vault.read_plain(first)?;
        plain.truncate(1 << 20);
        Ok(Some(plain))
    }

    /// Decrypts one chunk of a file (a hash from its manifest) to `target`, through a `.part`
    /// neighbour like [`read_file_to`](Self::read_file_to), and returns its length. A chunk that
    /// is already at `target` is not fetched again. This is what lets a caller start on a
    /// video's first chunk and its last (where a non-fast-start MP4 keeps its index) without
    /// reading the ones between, which a manifest can't locate: it holds no chunk lengths.
    pub fn read_chunk_to(&self, chunk: &str, target: &Path, op: &Op) -> Result<u64> {
        if let Ok(existing) = crate::fsx::metadata(target) {
            return Ok(existing.len());
        }
        op.check()?;
        if let Some(parent) = target.parent() {
            crate::fsx::create_dir_all(parent)?;
        }
        let plain = self.vault.read_plain(chunk)?;
        op.check()?;
        let temp = PathBuf::from(format!("{}.part", target.display()));
        let written = crate::fsx::write(&temp, &plain).and_then(|()| crate::fsx::rename(&temp, target));
        if let Err(e) = written {
            let _ = crate::fsx::remove_file(&temp);
            return Err(e.into());
        }
        op.add_done(plain.len() as u64);
        Ok(plain.len() as u64)
    }

    #[cfg(target_arch = "wasm32")]
    fn write_chunks(&self, manifest: &FileManifest, temp: &Path, op: &Op, stats: &mut ReadStats) -> Result<()> {
        let mut out = File::create(temp)?;
        for chunk in &manifest.chunks {
            op.check()?;
            let mut one = ReadStats::default();
            let plain = self.vault.read_plain_cancellable(chunk, &mut one, op)?;
            stats.merge(one);
            out.write_all(&plain)?;
            op.add_done(plain.len() as u64);
        }
        out.flush()?;
        op.check()
    }

    #[cfg(not(target_arch = "wasm32"))]
    /// Fetches the chunks on up to [worker_count] threads and writes them in order as they
    /// arrive. A slow chunk holds up only the writes behind it, not the fetches after it, and
    /// the fetching never runs more than twice the worker count ahead of what is written.
    fn write_chunks(&self, manifest: &FileManifest, temp: &Path, op: &Op, stats: &mut ReadStats) -> Result<()> {
        type Fetched = Result<(Vec<u8>, ReadStats)>;
        struct Window {
            next: usize,
            written: usize,
            failed: bool,
            ready: BTreeMap<usize, Fetched>,
        }

        let mut out = File::create(temp)?;
        let count = manifest.chunks.len();
        let network_context = crate::network::current();
        let priority = network_context.priority();
        let conserving = crate::power::conserving();
        let workers = download_workers(priority, conserving, count);
        log::debug!("file chunk download: chunks={count}, workers={workers}, priority={priority:?}, conserving={conserving}");
        let ahead = workers * 2;
        let window = Mutex::new(Window { next: 0, written: 0, failed: false, ready: BTreeMap::new() });
        let changed = Condvar::new();

        crate::threads::scope(|s| {
            for _ in 0..workers {
                s.spawn(|| {
                    let _network = crate::network::enter(network_context.clone());
                    loop {
                        let index = {
                            let mut w = window.lock().unwrap();
                            loop {
                                if w.failed || w.next >= count {
                                    return;
                                }
                                if w.next < w.written + ahead {
                                    w.next += 1;
                                    break w.next - 1;
                                }
                                w = changed.wait(w).unwrap();
                            }
                        };
                        let fetched: Fetched = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            op.check()?;
                            let mut one = ReadStats::default();
                            let plain = self.vault.read_plain_cancellable(&manifest.chunks[index], &mut one, op)?;
                            Ok((plain, one))
                        }))
                        .unwrap_or_else(|_| Err(Error::Io("worker panicked".into())));
                        window.lock().unwrap().ready.insert(index, fetched);
                        changed.notify_all();
                    }
                });
            }

            let written = (|| -> Result<()> {
                for index in 0..count {
                    let fetched = {
                        let mut w = window.lock().unwrap();
                        loop {
                            if let Some(f) = w.ready.remove(&index) {
                                break f;
                            }
                            w = changed.wait(w).unwrap();
                        }
                    };
                    let (plain, one) = fetched?;
                    stats.merge(one);
                    out.write_all(&plain)?;
                    op.add_done(plain.len() as u64);
                    window.lock().unwrap().written = index + 1;
                    changed.notify_all();
                }
                Ok(())
            })();
            window.lock().unwrap().failed = written.is_err();
            changed.notify_all();
            written
        })?;
        out.flush()?;
        op.check()
    }

    pub fn batch(&self) -> Batch {
        let sink = Arc::new(UploadBatch::new(self.vault.blobs.clone()));
        let store = Arc::new(Nodes { vault: self.vault.clone(), sink: Some(sink.clone()), local: None });
        self.batch_over(sink, store, None)
    }

    /// A batch whose nodes stay on this device: they are encrypted as a commit would encrypt
    /// them (so the hashes are the same) but sent nowhere. See [`Batch::take_local_nodes`].
    pub fn local_batch(&self) -> Batch {
        let local = Arc::new(LocalNodes::default());
        let sink = Arc::new(UploadBatch::new(self.vault.blobs.clone()));
        let store = Arc::new(Nodes { vault: self.vault.clone(), sink: None, local: Some(local.clone()) });
        self.batch_over(sink, store, Some(local))
    }

    fn batch_over(&self, sink: Arc<UploadBatch>, store: Arc<Nodes>, local: Option<Arc<LocalNodes>>) -> Batch {
        Batch {
            vault: self.vault.clone(),
            sink,
            local,
            local_blobs: Mutex::new(LocalBlobs::default()),
            tree: Mutex::new(DirTree::new(store.clone(), self.vault.one_in)),
            index: Mutex::new(DirTree::new(store.clone(), self.vault.one_in)),
            photos: Mutex::new(DirTree::new(store, self.vault.one_in)),
        }
    }
}

/// Edits made through one batch see each other's results (nodes it wrote are
/// readable immediately) and are uploaded together on [`Batch::flush`].
pub struct Batch {
    vault: Arc<Vault>,
    sink: Arc<UploadBatch>,
    local: Option<Arc<LocalNodes>>,
    local_blobs: Mutex<LocalBlobs>,
    tree: Mutex<DirTree>,
    index: Mutex<DirTree<IndexRecord>>,
    photos: Mutex<DirTree<PhotoRecord>>,
}

#[derive(Default)]
struct LocalBlobs {
    dir: Option<PathBuf>,
    written: Vec<(String, u64)>,
}

/// What [`Batch::photo_index_edit`] did: the new vault root (unchanged when nothing changed).
pub struct PhotoIndexEdit {
    pub root: Option<String>,
    pub changed: bool,
    pub outcome: EditOutcome,
}

impl Batch {
    pub fn flush(&self) -> Result<UploadStats> {
        let stats = self.sink.flush()?;
        let written = std::mem::take(&mut *self.sink.written_nodes.lock().unwrap());
        for (hash, node) in written {
            self.vault.remember(hash, node);
        }
        if let Some(table) = self.vault.nodes() { table.flush()?; }
        Ok(stats)
    }

    /// The nodes a [local batch](Engine::local_batch) has written since the last call, to be
    /// stored with the edits they belong to.
    pub fn take_local_nodes(&self) -> Vec<(String, Vec<u8>)> {
        self.local.as_ref().map(|l| l.take()).unwrap_or_default()
    }

    /// `(sent, to_send)` bytes of encrypted blobs, for polling while files are added and flushed.
    pub fn upload_progress(&self) -> (u64, u64) {
        self.sink.progress()
    }

    pub fn add_directory(&self, entries: Vec<TreeEntry>) -> Result<DirRef> {
        self.tree.lock().unwrap().build(entries)
    }

    /// Keyed upserts and deletes on one directory, rewriting only the nodes
    /// they touch.
    pub fn apply_edits(&self, root: Option<&str>, edits: Vec<DirEdit>, keep_existing_ids: bool) -> Result<DirRef> {
        self.tree.lock().unwrap().apply(root, edits, keep_existing_ids)
    }

    /// Keyed upserts and deletes on an index tree (`None` value deletes).
    pub fn index_apply(&self, root: Option<&str>, edits: Vec<DirEdit<IndexRecord>>) -> Result<DirRef> {
        self.index.lock().unwrap().apply(root, edits, false)
    }

    /// Applies `ops` to the photo index at `index_path` under `root` (creating the index if the
    /// library has none) and sets its new root there, in one pass: the index's changed nodes,
    /// then the folders on the way to it. See [`photo_index::apply_ops`] for how each edit
    /// meets what the server has.
    pub fn photo_index_edit(&self, root: Option<&str>, index_path: &[String], ops: Vec<PhotoOp>) -> Result<PhotoIndexEdit> {
        let (index_root, _) = self.photo_index_entry(root, index_path)?;
        let (changed, outcome) = {
            let photos = self.photos.lock().unwrap();
            photo_index::apply_ops(ops, |key| match &index_root {
                Some(r) => photos.lookup(r, key),
                None => Ok(None),
            })?
        };
        if changed.is_empty() {
            return Ok(PhotoIndexEdit { root: root.map(str::to_string), changed: false, outcome });
        }
        let root = self.photo_index_put(root, index_path, changed, None)?;
        Ok(PhotoIndexEdit { root, changed: true, outcome })
    }

    fn photo_index_entry(&self, root: Option<&str>, index_path: &[String]) -> Result<(Option<String>, Option<TreeEntry>)> {
        let Some(name) = index_path.last() else {
            return Err(Error::Format("an index path needs at least its own name".into()));
        };
        let existing = self.lookup_entry(root, index_path)?;
        if let Some(e) = &existing {
            if e.kind != EntryKind::Index {
                return Err(Error::Format(format!("\"{name}\" already exists and is not an index")));
            }
        }
        Ok((existing.as_ref().map(|e| e.hash.clone()), existing))
    }

    /// The record with `key` in the photo index at `index_path`, if the index and record exist.
    pub fn photo_record(&self, root: Option<&str>, index_path: &[String], key: &str) -> Result<Option<PhotoRecord>> {
        match self.photo_index_entry(root, index_path)?.0 {
            Some(index_root) => self.photos.lock().unwrap().lookup(&index_root, key),
            None => Ok(None),
        }
    }

    /// Sets (or, for `None`, removes) records of the photo index at `index_path`, creating the
    /// index if there is none, and returns the new vault root. A new index entry gets `new_id`,
    /// or a fresh one.
    pub fn photo_index_put(
        &self,
        root: Option<&str>,
        index_path: &[String],
        changes: Vec<(String, Option<PhotoRecord>)>,
        new_id: Option<String>,
    ) -> Result<Option<String>> {
        let (index_root, existing) = self.photo_index_entry(root, index_path)?;
        if changes.is_empty() {
            return Ok(root.map(str::to_string));
        }
        let name = index_path.last().expect("checked by photo_index_entry").clone();
        let photos = self.photos.lock().unwrap();
        let edits = changes.into_iter().map(|(name, entry)| DirEdit { name, entry }).collect();
        let index = photos.apply(index_root.as_deref(), edits, false)?;
        drop(photos);
        let entry = TreeEntry {
            name,
            hash: index.hash,
            kind: EntryKind::Index,
            size: None,
            count: Some(index.count),
            id: existing.as_ref().and_then(|e| e.id.clone()).or(new_id),
            modified: None,
            created: None,
            conflicts: Vec::new(),
            extra: existing.map(|e| e.extra).unwrap_or_default(),
        };
        Ok(Some(self.set_entries(root, vec![PathEntry { path: index_path.to_vec(), entry }], true)?))
    }

    /// Three-way merge of a photo index that both heads of a fork changed: `other`'s changes
    /// since `ancestor` applied on top of `base`. Returns the merged index and how many fields
    /// both sides changed to different values (`base` kept those).
    pub fn photo_index_merge(&self, ancestor: Option<&str>, base: Option<&str>, other: Option<&str>) -> Result<(DirRef, usize)> {
        let photos = self.photos.lock().unwrap();
        let base_diff = photos.diff(ancestor, base)?;
        let other_diff = photos.diff(ancestor, other)?;
        let (edits, conflicts) = photo_index::merge_edits(base_diff, other_diff);
        let edits: Vec<DirEdit<PhotoRecord>> = edits.into_iter().map(|(name, entry)| DirEdit { name, entry }).collect();
        let merged = match base {
            Some(b) if edits.is_empty() => DirRef { hash: b.to_string(), count: photos.count(b)? },
            _ => photos.apply(base, edits, false)?,
        };
        Ok((merged, conflicts))
    }

    fn encrypt_and_put(&self, plain: &[u8], mode: Ingest, chunk: bool, op: &Op) -> Result<String> {
        let enc = if chunk { crypto::content_encrypt_chunk(plain, &self.vault.key) } else { crypto::content_encrypt(plain, &self.vault.key) };
        match mode {
            Ingest::Hash => {}
            Ingest::Stage => self.sink.put(enc.hash.clone(), enc.bytes)?,
            Ingest::Send => self.sink.put_now(enc.hash.clone(), enc.bytes, op)?,
            Ingest::Local => self.write_local_blob(&enc.hash, &enc.bytes)?,
        }
        Ok(enc.hash)
    }

    fn write_local_blob(&self, hash: &str, bytes: &[u8]) -> Result<()> {
        let dir = {
            let blobs = self.local_blobs.lock().unwrap();
            let Some(dir) = blobs.dir.clone() else {
                return Err(Error::Format("this batch has no directory for local blobs".into()));
            };
            if blobs.written.iter().any(|(h, _)| h == hash) {
                return Ok(());
            }
            dir
        };
        let target = dir.join(&hash[..2]).join(hash);
        if !crate::fsx::exists(&target) {
            write_whole(&target, bytes)?;
        }
        let mut blobs = self.local_blobs.lock().unwrap();
        if !blobs.written.iter().any(|(h, _)| h == hash) {
            blobs.written.push((hash.to_string(), bytes.len() as u64));
        }
        Ok(())
    }

    /// Chunks and encrypts the file at `path` like [`Batch::add_file`], but writes each encrypted
    /// blob (chunks and manifest) to `dir/<first two hex digits>/<hash>` instead of sending it.
    /// Returns the file's hash and size and the blobs written. Running it again on the same file
    /// writes nothing new.
    pub fn encrypt_file_local(&self, path: &Path, dir: &Path, op: &Op) -> Result<(FileAdded, Vec<(String, u64)>)> {
        {
            let mut blobs = self.local_blobs.lock().unwrap();
            blobs.dir = Some(dir.to_path_buf());
            blobs.written.clear();
        }
        let added = self.ingest_file(path, op, Ingest::Local)?;
        let written = std::mem::take(&mut self.local_blobs.lock().unwrap().written);
        Ok((added, written))
    }

    /// Sends `items` (hash and encrypted bytes) to the server in bulk, skipping those it has.
    pub fn send_blobs(&self, items: Vec<(String, Vec<u8>)>) -> Result<UploadStats> {
        for (hash, bytes) in items {
            self.sink.put(hash, bytes)?;
        }
        self.sink.flush()
    }

    /// [`Self::send_blobs`], telling `on_sent` the hashes of each blob as the server takes it.
    /// Cancelling `op` abandons the requests in flight.
    pub fn send_blobs_reporting(&self, items: Vec<(String, Vec<u8>)>, on_sent: &(dyn Fn(&[String]) + Sync), op: &Op) -> Result<UploadStats> {
        self.sink.flush()?;
        self.sink.send_reporting(items, on_sent, op)
    }

    fn encrypt_window(&self, chunks: Vec<Vec<u8>>, hashes: &mut Vec<String>, op: &Op, mode: Ingest) -> Result<()> {
        if chunks.len() == 1 {
            hashes.push(self.encrypt_and_put(&chunks[0], mode, true, op)?);
            op.add_done(chunks[0].len() as u64);
            return Ok(());
        }
        let network_context = crate::network::current();
        let results: Vec<Result<String>> = crate::threads::scope(|s| {
            let handles: Vec<_> = chunks
                .iter()
                .map(|c| {
                    let context = network_context.clone();
                    s.spawn(move || {
                        let _network = crate::network::enter(context);
                        op.check()?;
                        let h = self.encrypt_and_put(c, mode, true, op)?;
                        op.add_done(c.len() as u64);
                        Ok(h)
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Err(Error::Io("worker panicked".into())))).collect()
        });
        for r in results {
            hashes.push(r?);
        }
        Ok(())
    }

    /// Chunks, encrypts and stages one file from disk, streaming it so a big
    /// file is never held whole. Returns the manifest hash (a file entry's hash).
    pub fn add_file(&self, path: &Path, op: &Op) -> Result<FileAdded> {
        self.ingest_file(path, op, Ingest::Stage)
    }

    /// [`Batch::add_file`], but every blob is on the server by the time this returns: each is
    /// sent as soon as it is encrypted, while the rest of the file is still being read.
    pub fn upload_file(&self, path: &Path, op: &Op) -> Result<FileAdded> {
        self.ingest_file(path, op, Ingest::Send)
    }

    /// The hash [`Batch::add_file`] would return for the file at `path`, without staging
    /// anything: the chunks are encrypted (the hash is of the ciphertext) and thrown away, so
    /// nothing is uploaded and the batch is left as it was.
    pub fn hash_file(&self, path: &Path, op: &Op) -> Result<FileAdded> {
        self.ingest_file(path, op, Ingest::Hash)
    }

    pub fn ingest_file(&self, path: &Path, op: &Op, mode: Ingest) -> Result<FileAdded> {
        let mut file = File::open(path)?;
        op.add_total(file.metadata()?.len());

        let window = worker_count();
        let mut buf: Vec<u8> = Vec::new();
        let mut eof = false;
        let mut size: u64 = 0;
        let mut hashes: Vec<String> = Vec::new();
        let mut batch: Vec<Vec<u8>> = Vec::new();

        loop {
            op.check()?;
            while !eof && buf.len() < MAX_CHUNK {
                let start = buf.len();
                buf.resize(MAX_CHUNK, 0);
                let n = file.read(&mut buf[start..])?;
                buf.truncate(start + n);
                if n == 0 {
                    eof = true;
                }
            }
            while !buf.is_empty() && (eof || buf.len() >= MAX_CHUNK) {
                let len = self.vault.chunker.next_len(&buf, eof).expect("a full buffer or eof always decides");
                let chunk: Vec<u8> = buf.drain(..len).collect();
                size += chunk.len() as u64;
                batch.push(chunk);
                if batch.len() >= window {
                    self.encrypt_window(std::mem::take(&mut batch), &mut hashes, op, mode)?;
                }
            }
            if eof {
                break;
            }
        }
        if !batch.is_empty() {
            self.encrypt_window(batch, &mut hashes, op, mode)?;
        }

        let manifest = serde_json::to_vec(&FileManifest { chunks: hashes, size })?;
        Ok(FileAdded { hash: self.encrypt_and_put(&manifest, mode, false, op)?, size })
    }

    pub fn lookup_entry(&self, root: Option<&str>, path: &[String]) -> Result<Option<TreeEntry>> {
        let Some(mut dir) = root.map(str::to_string) else { return Ok(None) };
        if path.is_empty() {
            return Ok(None);
        }
        let tree = self.tree.lock().unwrap();
        for (i, name) in path.iter().enumerate() {
            if i == path.len() - 1 {
                return tree.lookup(&dir, name);
            }
            let Some(entry) = tree.lookup_dir(&dir, name)? else { return Ok(None) };
            dir = entry.hash;
        }
        Ok(None)
    }

    pub fn set_entries(&self, root: Option<&str>, entries: Vec<PathEntry>, keep_existing_ids: bool) -> Result<String> {
        if entries.is_empty() {
            return Err(Error::Format("entries must not be empty".into()));
        }
        if entries.iter().any(|e| e.path.is_empty()) {
            return Err(Error::Format("a path must contain at least the entry's own name".into()));
        }
        let tree = self.tree.lock().unwrap();
        Ok(self.set_many(&tree, root, entries, keep_existing_ids)?.hash)
    }

    fn set_many(&self, tree: &DirTree, dir: Option<&str>, items: Vec<PathEntry>, keep_ids: bool) -> Result<DirRef> {
        let mut leaf_sets: HashMap<String, TreeEntry> = HashMap::new();
        let mut nested: Vec<(String, Vec<PathEntry>)> = Vec::new();
        for item in items {
            let mut path = item.path;
            let first = normalize_name(&path.remove(0)).into_owned();
            if path.is_empty() {
                let entry = if item.entry.id.is_none() { item.entry.with_id(Some(self.vault.new_id())) } else { item.entry };
                leaf_sets.insert(first, entry);
            } else {
                match nested.iter_mut().find(|(n, _)| *n == first) {
                    Some((_, v)) => v.push(PathEntry { path, entry: item.entry }),
                    None => nested.push((first, vec![PathEntry { path, entry: item.entry }])),
                }
            }
        }

        let mut edits: Vec<DirEdit> =
            leaf_sets.iter().map(|(n, e)| DirEdit { name: n.clone(), entry: Some(e.clone()) }).collect();

        for (name, child_items) in nested {
            let existing = match leaf_sets.get(&name) {
                Some(e) => Some(e.clone()),
                None => match dir {
                    Some(d) => tree.lookup(d, &name)?,
                    None => None,
                },
            };
            if let Some(e) = &existing {
                if e.kind != EntryKind::Dir {
                    return Err(Error::Format(format!("\"{name}\" already exists as a file, not a directory")));
                }
            }
            let child = self.set_many(tree, existing.as_ref().map(|e| e.hash.as_str()), child_items, keep_ids)?;
            edits.push(DirEdit {
                name: name.clone(),
                entry: Some(TreeEntry {
                    name,
                    hash: child.hash,
                    kind: EntryKind::Dir,
                    size: None,
                    count: Some(child.count),
                    id: Some(existing.as_ref().and_then(|e| e.id.clone()).unwrap_or_else(|| self.vault.new_id())),
                    modified: None,
                    created: None,
                    conflicts: Vec::new(),
                    extra: existing.map(|e| e.extra).unwrap_or_default(),
                }),
            });
        }
        tree.apply(dir, edits, keep_ids)
    }

    pub fn remove_entries(&self, root: Option<&str>, paths: Vec<Vec<String>>) -> Result<String> {
        if paths.iter().any(|p| p.is_empty()) {
            return Err(Error::Format("paths must not contain an empty path".into()));
        }
        let tree = self.tree.lock().unwrap();
        let Some(root) = root else { return Ok(tree.build(Vec::new())?.hash) };
        Ok(self.remove_many(&tree, root, paths)?.hash)
    }

    fn remove_many(&self, tree: &DirTree, dir: &str, paths: Vec<Vec<String>>) -> Result<DirRef> {
        let mut removed: HashSet<String> = HashSet::new();
        let mut nested: Vec<(String, Vec<Vec<String>>)> = Vec::new();
        for mut path in paths {
            let first = normalize_name(&path.remove(0)).into_owned();
            if path.is_empty() {
                removed.insert(first);
            } else {
                match nested.iter_mut().find(|(n, _)| *n == first) {
                    Some((_, v)) => v.push(path),
                    None => nested.push((first, vec![path])),
                }
            }
        }

        let mut names: Vec<&String> = removed.iter().collect();
        names.sort_by(|a, b| cmp_key(a, b));
        let mut edits: Vec<DirEdit> = names.into_iter().map(|n| DirEdit { name: n.clone(), entry: None }).collect();

        for (name, child_paths) in nested {
            if removed.contains(&name) {
                continue;
            }
            let Some(existing) = tree.lookup(dir, &name)? else { continue };
            if existing.kind != EntryKind::Dir {
                return Err(Error::Format(format!("\"{name}\" is a file, cannot descend into it")));
            }
            let child = self.remove_many(tree, &existing.hash, child_paths)?;
            if child.hash == existing.hash {
                continue;
            }
            edits.push(DirEdit {
                name: name.clone(),
                entry: Some(TreeEntry {
                    name,
                    hash: child.hash,
                    kind: EntryKind::Dir,
                    size: None,
                    count: Some(child.count),
                    id: existing.id,
                    modified: None,
                    created: None,
                    conflicts: Vec::new(),
                    extra: existing.extra,
                }),
            });
        }
        if edits.is_empty() {
            return Ok(DirRef { hash: dir.to_string(), count: tree.count(dir)? });
        }
        tree.apply(Some(dir), edits, true)
    }
}

#[cfg(test)]
mod download_worker_tests {
    use super::download_workers;
    use crate::network::Priority;

    #[test]
    fn foreground_chunks_remain_concurrent_while_conserving() {
        assert_eq!(download_workers(Priority::High, true, 3), 3);
        assert_eq!(download_workers(Priority::High, true, 10), 4);
        assert_eq!(download_workers(Priority::High, false, 3), 3);
    }

    #[test]
    fn background_chunks_obey_conservation_and_file_bounds() {
        assert_eq!(download_workers(Priority::Low, true, 3), 1);
        assert_eq!(download_workers(Priority::Medium, true, 3), 1);
        assert_eq!(download_workers(Priority::Low, false, 3), 3);
        assert_eq!(download_workers(Priority::High, true, 1), 1);
        assert_eq!(download_workers(Priority::High, true, 0), 0);
    }
}
