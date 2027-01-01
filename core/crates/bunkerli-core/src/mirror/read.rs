//! Reading a vault straight from its mirror, for a window that browses it without the server.
//!
//! Requests to an object store are slow and billed one by one, so everything here is counted, and
//! after [BUDGET_STEP] requests the next one waits until the user says to go on
//! ([MirrorBudget::grant]) or to stop ([MirrorBudget::stop]). A small blob is read by fetching its
//! whole pack when the pack is at most [WHOLE_PACK_MAX], so the other members of the pack cost
//! nothing more when they are wanted; every blob read is kept in a cache of the window's own.
//! Nothing is ever written to the mirror: [MirrorBlobs::put] keeps a blob in that cache only.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::Duration;

use super::packs::{OPEN, PackIndex};
use super::target::MirrorTarget;
use super::{Head, Layout, is_hash};
use crate::blobs::{Blobs, FetchTiming};
use crate::crypto;
use crate::error::{Error, Result};

/// A pack up to this size is read whole for any of its members.
pub const WHOLE_PACK_MAX: u64 = 1 << 20;
/// An action estimated to need more requests than this is asked about first.
pub const ASK_ABOVE_REQUESTS: u64 = 200;
/// An action estimated to read more bytes than this is asked about first.
pub const ASK_ABOVE_BYTES: u64 = 250 << 20;
/// How many requests may go out before the user is asked whether to go on.
pub const BUDGET_STEP: u64 = 500;

const READ_TIMEOUT: Duration = Duration::from_secs(60);
const LIST_TIMEOUT: Duration = Duration::from_secs(60);
const LIST_PAGE: u64 = 1000;

/// What an action would cost on the mirror.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MirrorCost {
    pub requests: u64,
    pub bytes: u64,
}

impl MirrorCost {
    /// Whether the user should be asked before it goes ahead.
    pub fn needs_asking(&self) -> bool {
        self.requests > ASK_ABOVE_REQUESTS || self.bytes > ASK_ABOVE_BYTES
    }
}

/// What has been asked of the mirror so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MirrorStats {
    pub gets: u64,
    pub ranges: u64,
    pub heads: u64,
    pub lists: u64,
    pub bytes: u64,
}

impl MirrorStats {
    pub fn requests(&self) -> u64 {
        self.gets + self.ranges + self.heads + self.lists
    }
}

#[derive(Default)]
struct BudgetState {
    used: u64,
    allowed: u64,
    paused: bool,
    /// Bumped by every stop, so the requests waiting when it came fail and later ones ask again.
    stops: u64,
    closed: bool,
}

/// How many requests may still go out, shared by every reader of one browsing window.
pub struct MirrorBudget {
    state: Mutex<BudgetState>,
    changed: Condvar,
    on_pause: Mutex<Option<Arc<dyn Fn(u64) + Send + Sync>>>,
}

impl Default for MirrorBudget {
    fn default() -> Self {
        MirrorBudget {
            state: Mutex::new(BudgetState { allowed: BUDGET_STEP, ..Default::default() }),
            changed: Condvar::new(),
            on_pause: Mutex::new(None),
        }
    }
}

impl MirrorBudget {
    pub fn new() -> Arc<MirrorBudget> {
        Arc::new(MirrorBudget::default())
    }

    /// Called (once per pause) with the requests made so far when the budget runs out.
    pub fn on_pause(&self, f: impl Fn(u64) + Send + Sync + 'static) {
        *self.on_pause.lock().unwrap() = Some(Arc::new(f));
    }

    pub fn is_paused(&self) -> bool {
        self.state.lock().unwrap().paused
    }

    pub fn used(&self) -> u64 {
        self.state.lock().unwrap().used
    }

    /// Lets `more` requests go out beyond those made so far (the user said to go on, or agreed
    /// to an action estimated at that many).
    pub fn grant(&self, more: u64) {
        let mut s = self.state.lock().unwrap();
        s.allowed = s.allowed.max(s.used + more);
        s.paused = false;
        self.changed.notify_all();
    }

    /// Lets everything go until [restart](Self::restart): work the user has already agreed to as a
    /// whole (connecting, after its cost was asked about).
    pub fn unlimited(&self) {
        self.grant(u64::MAX / 4);
    }

    /// A full step of requests from now before the user is asked again.
    pub fn restart(&self) {
        let mut s = self.state.lock().unwrap();
        s.allowed = s.used + BUDGET_STEP;
        s.paused = false;
        self.changed.notify_all();
    }

    /// Fails the requests waiting for the user; the next request asks again.
    pub fn stop(&self) {
        let mut s = self.state.lock().unwrap();
        s.stops += 1;
        s.paused = false;
        self.changed.notify_all();
    }

    /// Fails every waiting and later request (the window closed).
    pub fn close(&self) {
        let mut s = self.state.lock().unwrap();
        s.closed = true;
        self.changed.notify_all();
    }

    /// Takes one request from the budget, waiting for the user when there is none left.
    fn take(&self) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        let stops = s.stops;
        let mut told = false;
        loop {
            if s.closed || s.stops != stops {
                return Err(Error::Cancelled);
            }
            if s.used < s.allowed {
                s.used += 1;
                return Ok(());
            }
            if !s.paused {
                s.paused = true;
                told = true;
            }
            if told {
                told = false;
                let used = s.used;
                drop(s);
                if let Some(f) = self.on_pause.lock().unwrap().clone() {
                    f(used);
                }
                s = self.state.lock().unwrap();
                continue;
            }
            s = self.changed.wait(s).unwrap();
        }
    }
}

/// A [MirrorTarget] that only reads, counts every request and takes each from a [MirrorBudget].
pub struct MeteredTarget {
    inner: Arc<dyn MirrorTarget>,
    budget: Arc<MirrorBudget>,
    gets: AtomicU64,
    ranges: AtomicU64,
    heads: AtomicU64,
    lists: AtomicU64,
    bytes: AtomicU64,
}

impl MeteredTarget {
    pub fn new(inner: Arc<dyn MirrorTarget>, budget: Arc<MirrorBudget>) -> Arc<MeteredTarget> {
        Arc::new(MeteredTarget {
            inner,
            budget,
            gets: AtomicU64::new(0),
            ranges: AtomicU64::new(0),
            heads: AtomicU64::new(0),
            lists: AtomicU64::new(0),
            bytes: AtomicU64::new(0),
        })
    }

    pub fn budget(&self) -> &Arc<MirrorBudget> {
        &self.budget
    }

    pub fn stats(&self) -> MirrorStats {
        MirrorStats {
            gets: self.gets.load(Ordering::Relaxed),
            ranges: self.ranges.load(Ordering::Relaxed),
            heads: self.heads.load(Ordering::Relaxed),
            lists: self.lists.load(Ordering::Relaxed),
            bytes: self.bytes.load(Ordering::Relaxed),
        }
    }

    fn got(&self, body: &Option<Vec<u8>>) {
        self.bytes.fetch_add(body.as_ref().map_or(0, |b| b.len() as u64), Ordering::Relaxed);
    }
}

impl MirrorTarget for MeteredTarget {
    fn exists(&self, key: &str, timeout: Duration) -> Result<bool> {
        self.budget.take()?;
        self.heads.fetch_add(1, Ordering::Relaxed);
        self.inner.exists(key, timeout)
    }

    fn get(&self, key: &str, timeout: Duration) -> Result<Option<Vec<u8>>> {
        self.budget.take()?;
        self.gets.fetch_add(1, Ordering::Relaxed);
        let body = self.inner.get(key, timeout)?;
        self.got(&body);
        Ok(body)
    }

    fn put(&self, _key: &str, _bytes: &[u8], _timeout: Duration) -> Result<()> {
        Err(Error::Io("the mirror is read-only here".into()))
    }

    fn get_range(&self, key: &str, offset: u64, len: u64, timeout: Duration) -> Result<Option<Vec<u8>>> {
        self.budget.take()?;
        self.ranges.fetch_add(1, Ordering::Relaxed);
        let body = self.inner.get_range(key, offset, len, timeout)?;
        self.got(&body);
        Ok(body)
    }

    fn list(&self, prefix: &str, timeout: Duration) -> Result<Vec<String>> {
        self.budget.take()?;
        self.lists.fetch_add(1, Ordering::Relaxed);
        let keys = self.inner.list(prefix, timeout)?;
        // A listing is one request per page of a thousand keys; the first was taken above.
        let pages = (keys.len() as u64).div_ceil(LIST_PAGE).max(1);
        for _ in 1..pages {
            self.budget.take()?;
            self.lists.fetch_add(1, Ordering::Relaxed);
        }
        Ok(keys)
    }
}

/// What connecting to a mirror costs: listing its pack indexes and its heads, reading the ones
/// `known` does not have, and the newest head. Lists the pack indexes to find out, a request
/// that is counted.
pub fn connect_cost(target: &dyn MirrorTarget, layout: &Layout, known: &PackIndex) -> Result<MirrorCost> {
    let listed = target.list(&layout.pack_index_dir(), LIST_TIMEOUT)?;
    let unknown = listed.iter().filter_map(|key| key.rsplit('/').next()).filter(|name| is_hash(name) && !known.knows(name)).count() as u64;
    let sets = if unknown as usize >= super::packs::SET_WORTH { super::packs::current_sets(&super::packs::list_sets(target, layout)?).len() as u64 } else { 0 };
    // Heads listing and the newest head, the open pack's index, the pack sets' listing, and the
    // pack indexes (the sets that hold them, when there are sets to take).
    Ok(MirrorCost { requests: 2 + 1 + 1 + if sets > 0 { sets } else { unknown }, bytes: unknown * 4096 })
}

/// [crate::blobs::Blobs] over a mirror, read-only.
pub struct MirrorBlobs {
    target: Arc<MeteredTarget>,
    layout: Layout,
    index: RwLock<PackIndex>,
    cache: PathBuf,
    reading: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

impl MirrorBlobs {
    /// Brings `known` (what the device already knows of the pack indexes, possibly nothing) in
    /// step with the mirror and reads through it, keeping what it reads under `cache`.
    pub fn open(target: Arc<MeteredTarget>, layout: Layout, mut known: PackIndex, cache: &Path) -> Result<Arc<MirrorBlobs>> {
        known.sync(&*target, &layout)?;
        std::fs::create_dir_all(cache)?;
        Ok(Arc::new(MirrorBlobs { target, layout, index: RwLock::new(known), cache: cache.to_path_buf(), reading: Mutex::new(HashMap::new()) }))
    }

    pub fn target(&self) -> &Arc<MeteredTarget> {
        &self.target
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// The newest head of the mirror (of the layout's scope).
    pub fn head(&self) -> Result<Option<Head>> {
        super::run::read_frontier(&*self.target, &self.layout)
    }

    /// Keeps what is known of the pack indexes, for the next time.
    pub fn save_index(&self, path: &Path) -> Result<()> {
        self.index.read().unwrap().save(path)
    }

    fn cached_path(&self, hash: &str) -> PathBuf {
        self.cache.join(&hash[..2]).join(hash)
    }

    fn cached(&self, hash: &str) -> Option<Vec<u8>> {
        crate::fsx::read(self.cached_path(hash)).ok()
    }

    fn keep(&self, hash: &str, bytes: &[u8]) {
        let path = self.cached_path(hash);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("part");
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }

    /// How many requests and bytes reading `hashes` would take, from what the cache and the
    /// pack indexes say. Makes no request.
    pub fn estimate(&self, hashes: &[String], loose_bytes: impl Fn(&str) -> u64) -> MirrorCost {
        let index = self.index.read().unwrap();
        let mut packs = HashSet::new();
        let mut cost = MirrorCost::default();
        for hash in hashes {
            if !is_hash(hash) || self.cached_path(hash).exists() {
                continue;
            }
            match index.locate(hash) {
                Some((pack, _, len)) => {
                    let whole = index.pack_len(pack).unwrap_or(u64::MAX);
                    if whole <= WHOLE_PACK_MAX {
                        if packs.insert(pack.to_string()) {
                            cost.requests += 1;
                            cost.bytes += whole;
                        }
                    } else {
                        cost.requests += 1;
                        cost.bytes += u64::from(len);
                    }
                }
                None => {
                    cost.requests += 1;
                    cost.bytes += loose_bytes(hash);
                }
            }
        }
        cost
    }

    fn pack_key(&self, pack: &str) -> String {
        if pack == OPEN { self.layout.open_pack() } else { self.layout.pack(pack) }
    }

    fn read(&self, hash: &str) -> Result<Vec<u8>> {
        if !is_hash(hash) {
            return Err(Error::Format("invalid blob hash".into()));
        }
        if let Some(bytes) = self.cached(hash) {
            return Ok(bytes);
        }
        let place = self.index.read().unwrap().locate(hash).map(|(p, o, l)| (p.to_string(), o, l));
        let bytes = match place {
            Some((pack, offset, len)) => {
                let whole = self.index.read().unwrap().pack_len(&pack).unwrap_or(u64::MAX);
                if whole <= WHOLE_PACK_MAX {
                    return self.read_whole_pack(&pack, whole, hash);
                }
                self.target.get_range(&self.pack_key(&pack), offset, u64::from(len), READ_TIMEOUT)?
            }
            None => self.target.get(&self.layout.blob(hash), READ_TIMEOUT)?,
        };
        let bytes = bytes.ok_or_else(|| Error::NotFound(hash.to_string()))?;
        if crypto::hash_hex(&bytes) != hash {
            return Err(Error::Format(format!("blob {} came back from the mirror with different content", &hash[..12])));
        }
        self.keep(hash, &bytes);
        Ok(bytes)
    }

    /// Reads pack `pack` whole once (others asking for it meanwhile wait for that read) and keeps
    /// every member that checks out.
    fn read_whole_pack(&self, pack: &str, len: u64, hash: &str) -> Result<Vec<u8>> {
        let lock = self.reading.lock().unwrap().entry(pack.to_string()).or_default().clone();
        let _held = lock.lock().unwrap();
        if let Some(bytes) = self.cached(hash) {
            return Ok(bytes);
        }
        let key = self.pack_key(pack);
        let body = if pack == OPEN { self.target.get_range(&key, 0, len, READ_TIMEOUT)? } else { self.target.get(&key, READ_TIMEOUT)? };
        let body = body.ok_or_else(|| Error::NotFound(format!("pack {pack}")))?;
        let members = self.index.read().unwrap().members(pack).map(<[_]>::to_vec).unwrap_or_default();
        let mut wanted = None;
        for e in members {
            let (from, to) = (e.offset as usize, e.offset as usize + e.len as usize);
            let Some(bytes) = body.get(from..to) else { continue };
            let name = hex::encode(e.hash);
            if crypto::hash_hex(bytes) != name {
                continue;
            }
            self.keep(&name, bytes);
            if name == hash {
                wanted = Some(bytes.to_vec());
            }
        }
        self.reading.lock().unwrap().remove(pack);
        wanted.ok_or_else(|| Error::Format(format!("blob {} is not in its pack on the mirror", &hash[..12])))
    }
}

impl Blobs for MirrorBlobs {
    fn get(&self, hash: &str) -> Result<Vec<u8>> {
        self.read(hash)
    }

    fn get_timed(&self, hash: &str) -> Result<(Vec<u8>, FetchTiming)> {
        let local = self.cached_path(hash).exists();
        let start = std::time::Instant::now();
        let bytes = self.read(hash)?;
        Ok((bytes.clone(), FetchTiming { wait: start.elapsed(), bytes: bytes.len(), local, ..FetchTiming::default() }))
    }

    fn get_timed_async<'a>(&'a self, hash: &'a str) -> crate::blobs::BoxFuture<'a, Result<(Vec<u8>, FetchTiming)>> {
        // The store's requests block on the network runtime, so this one gives up its worker.
        Box::pin(async move { tokio::task::block_in_place(|| self.get_timed(hash)) })
    }

    fn get_many(&self, hashes: &[String], op: &crate::vault::Op, receive: &mut dyn FnMut(&str, Vec<u8>) -> Result<()>) -> Result<()> {
        for hash in hashes {
            op.check()?;
            receive(hash, self.read(hash)?)?;
        }
        Ok(())
    }

    /// Kept in the window's cache only, never sent to the mirror: what the window itself makes
    /// (its root limited to the app's folder).
    fn put(&self, hash: &str, bytes: &[u8]) -> Result<()> {
        if !is_hash(hash) || crypto::hash_hex(bytes) != hash {
            return Err(Error::Format("a blob does not match its hash".into()));
        }
        self.keep(hash, bytes);
        Ok(())
    }

    fn existing(&self, hashes: &[String]) -> Result<HashSet<String>> {
        let index = self.index.read().unwrap();
        Ok(hashes.iter().filter(|h| index.contains(h) || self.cached_path(h).exists()).cloned().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mirror::packs::{build_pack, encode_index};
    use crate::mirror::target::MemoryTarget;

    fn blob(n: u8, size: usize) -> (String, Vec<u8>) {
        let bytes = vec![n; size];
        (crypto::hash_hex(&bytes), bytes)
    }

    fn mirror_with(packed: &[(String, Vec<u8>)], loose: &[(String, Vec<u8>)]) -> (Arc<MemoryTarget>, Layout) {
        let target = MemoryTarget::new();
        let layout = Layout::new("", "0123456789abcdef0123456789abcdef");
        let built = build_pack(packed.to_vec()).unwrap();
        target.insert(&layout.pack(&built.name), &built.bytes);
        target.insert(&layout.pack_index(&built.name), &encode_index(&built.entries));
        for (hash, bytes) in loose {
            target.insert(&layout.blob(hash), bytes);
        }
        (target, layout)
    }

    struct Dir(PathBuf);

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn open(target: Arc<MemoryTarget>, layout: Layout, budget: Arc<MirrorBudget>) -> (Arc<MirrorBlobs>, Dir) {
        let dir = Dir(std::env::temp_dir().join(format!("bunkerli_mirror_read_{}", crate::vault::random_id())));
        let metered = MeteredTarget::new(target, budget);
        (MirrorBlobs::open(metered, layout, PackIndex::default(), &dir.0).unwrap(), dir)
    }

    #[test]
    fn a_small_pack_is_read_once_for_all_its_members() {
        let packed: Vec<_> = (0..20).map(|n| blob(n, 300)).collect();
        let (target, layout) = mirror_with(&packed, &[]);
        let (blobs, _dir) = open(target, layout, MirrorBudget::new());
        let connected = blobs.target().stats().requests();
        for (hash, bytes) in &packed {
            assert_eq!(&blobs.get(hash).unwrap(), bytes);
        }
        assert_eq!(blobs.target().stats().requests() - connected, 1);
        assert_eq!(blobs.estimate(&packed.iter().map(|b| b.0.clone()).collect::<Vec<_>>(), |_| 0), MirrorCost::default());
    }

    #[test]
    fn estimates_count_packs_once_and_loose_blobs_each() {
        let packed: Vec<_> = (0..5).map(|n| blob(n, 100)).collect();
        let loose: Vec<_> = (10..13).map(|n| blob(n, 2000)).collect();
        let (target, layout) = mirror_with(&packed, &loose);
        let (blobs, _dir) = open(target, layout, MirrorBudget::new());
        let all: Vec<String> = packed.iter().chain(&loose).map(|b| b.0.clone()).collect();
        let cost = blobs.estimate(&all, |_| 2000);
        assert_eq!(cost.requests, 4);
        let before = blobs.target().stats().requests();
        for hash in &all {
            blobs.get(hash).unwrap();
        }
        assert_eq!(blobs.target().stats().requests() - before, cost.requests);
    }

    #[test]
    fn puts_stay_on_the_device_and_a_missing_blob_is_not_found() {
        let (target, layout) = mirror_with(&[blob(1, 10)], &[]);
        let (blobs, _dir) = open(target.clone(), layout, MirrorBudget::new());
        let keys = target.keys().len();
        let (hash, bytes) = blob(2, 10);
        assert!(blobs.put(&hash, b"x").is_err());
        blobs.put(&hash, &bytes).unwrap();
        assert_eq!(blobs.get(&hash).unwrap(), bytes);
        assert!(matches!(blobs.get(&blob(3, 10).0), Err(Error::NotFound(_))));
        assert_eq!(target.keys().len(), keys);
    }

    #[test]
    fn the_budget_pauses_until_granted_or_stopped() {
        let loose: Vec<_> = (0..4).map(|n| blob(n, 50)).collect();
        let (target, layout) = mirror_with(&[blob(99, 10)], &loose);
        let budget = MirrorBudget::new();
        let (blobs, _dir) = open(target, layout, budget.clone());
        let used = budget.used();
        {
            let mut s = budget.state.lock().unwrap();
            s.allowed = used + 1;
        }
        let paused = Arc::new(AtomicU64::new(0));
        let heard = paused.clone();
        let granter = budget.clone();
        budget.on_pause(move |_| {
            if heard.fetch_add(1, Ordering::SeqCst) == 0 {
                granter.grant(1);
            } else {
                granter.stop();
            }
        });
        blobs.get(&loose[0].0).unwrap();
        blobs.get(&loose[1].0).unwrap();
        assert!(matches!(blobs.get(&loose[2].0), Err(Error::Cancelled)));
        assert_eq!(paused.load(Ordering::SeqCst), 2);
        budget.close();
        assert!(matches!(blobs.get(&loose[3].0), Err(Error::Cancelled)));
        assert!(blobs.get(&loose[0].0).is_ok(), "what is cached needs no request");
    }
}
