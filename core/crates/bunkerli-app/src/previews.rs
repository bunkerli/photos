//! The decrypted copies of files kept on this device (thumbnails, originals opened to look at):
//! where each lives, fetching one, who is waiting on it, keeping the cache within its size limit
//! (`previews.dart`, `preview_cache.dart`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, SystemTime};

use bunkerli_core::network::{self, Priority};
use bunkerli_core::vault::{Engine, Op};
use bunkerli_crypto::{Error, Result};

/// The fixed size of the cache of the thumbnails the Albums and People screens show.
pub const BROWSE_CACHE_LIMIT: u64 = 50 * 1024 * 1024;
pub const DEFAULT_PREVIEW_CACHE_LIMIT: u64 = 2 * 1024 * 1024 * 1024;

/// How much of a vault's preview cache to keep, as offered in Settings (bytes; 0 is no limit).
pub const PREVIEW_CACHE_LIMITS: [u64; 6] = [512 << 20, 1 << 30, 2 << 30, 5 << 30, 10 << 30, 0];

/// A file bigger than this is taken to be a decrypted original rather than a thumbnail, so it
/// goes before any thumbnail: it is expensive to keep, and cheap to fetch again.
const ORIGINAL_FROM: u64 = 300 * 1024;

/// Files touched more recently than this are never removed: one may have just been fetched for a
/// tile that has not drawn it yet.
const RECENT: Duration = Duration::from_secs(60);

#[derive(Debug, Default, PartialEq, Eq)]
pub struct TrimResult {
    pub removed_files: u64,
    pub removed_bytes: u64,
    pub remaining_bytes: u64,
}

struct Running {
    done: Mutex<bool>,
    wake: Condvar,
    op: Arc<Op>,
}

pub struct Previews {
    engine: Engine,
    preview_dir: PathBuf,
    browse_dir: PathBuf,
    fetches: Mutex<HashMap<String, Arc<Running>>>,
    /// Bumped when the cache gained or lost files, for whoever draws from it.
    pub changes: AtomicU64,
    me: Weak<Previews>,
    /// The preview cache's size limit from Settings (0: none); none is kept until it is set.
    limit: AtomicU64,
    limited: AtomicBool,
    fetched_since_trim: AtomicU64,
    trimming: AtomicBool,
}

#[derive(Clone, Default)]
pub struct PrepareOptions {
    pub cancel: Option<Arc<Op>>,
    pub small: bool,
    pub browse: bool,
    pub priority: Option<Priority>,
}

fn touch_if_old(path: &Path, modified: SystemTime) {
    if SystemTime::now().duration_since(modified).unwrap_or_default() > Duration::from_secs(6 * 3600) {
        if let Ok(f) = std::fs::OpenOptions::new().write(true).open(path) {
            let _ = f.set_modified(SystemTime::now());
        }
    }
}

impl Previews {
    pub fn new(engine: Engine, preview_dir: PathBuf, browse_dir: PathBuf) -> Arc<Previews> {
        Arc::new_cyclic(|me| Previews {
            engine,
            preview_dir,
            browse_dir,
            fetches: Mutex::new(HashMap::new()),
            changes: AtomicU64::new(0),
            me: me.clone(),
            limit: AtomicU64::new(0),
            limited: AtomicBool::new(false),
            fetched_since_trim: AtomicU64::new(0),
            trimming: AtomicBool::new(false),
        })
    }

    /// Keeps the caches within `limit` (the Settings value, 0 for none) from now on: trims them on
    /// a thread of their own now, and again whenever about a tenth of the smaller limit (this or
    /// the browse cache's) has been fetched since the last time.
    pub fn set_limit(&self, limit: u64) {
        self.limit.store(limit, Ordering::SeqCst);
        self.limited.store(true, Ordering::SeqCst);
        self.trim_in_background();
    }

    fn fetched(&self, bytes: u64) {
        if !self.limited.load(Ordering::SeqCst) {
            return;
        }
        let limit = match self.limit.load(Ordering::SeqCst) {
            0 => BROWSE_CACHE_LIMIT,
            limit => limit.min(BROWSE_CACHE_LIMIT),
        };
        if self.fetched_since_trim.fetch_add(bytes, Ordering::SeqCst) + bytes >= limit / 10 {
            self.trim_in_background();
        }
    }

    fn trim_in_background(&self) {
        let Some(me) = self.me.upgrade() else { return };
        if self.trimming.swap(true, Ordering::SeqCst) {
            return;
        }
        self.fetched_since_trim.store(0, Ordering::SeqCst);
        let spawned = std::thread::Builder::new().name("preview-trim".into()).spawn(move || {
            let result = me.trim_caches(me.limit.load(Ordering::SeqCst));
            if result.removed_files > 0 {
                log::info!("preview cache: removed {} file(s), {} bytes; {} bytes left", result.removed_files, result.removed_bytes, result.remaining_bytes);
            }
            me.trimming.store(false, Ordering::SeqCst);
        });
        if spawned.is_err() {
            self.trimming.store(false, Ordering::SeqCst);
        }
    }

    /// Whether a trim started by [`Self::set_limit`] or by fetching is running.
    pub fn is_trimming(&self) -> bool {
        self.trimming.load(Ordering::SeqCst)
    }

    pub fn cache_changed(&self) {
        self.changes.fetch_add(1, Ordering::SeqCst);
    }

    /// Where `prepare_preview` keeps the decrypted copy of `hash`, so a screen can tell without
    /// asking whether it is already on this device.
    pub fn preview_path_for(&self, hash: &str, filename: &str, browse: bool) -> PathBuf {
        (if browse { &self.browse_dir } else { &self.preview_dir }).join(hash).join(filename)
    }

    /// Where the manifest of `hash`'s file is kept, in the preview cache beside the decrypted copy.
    pub fn manifest_path_for(&self, hash: &str) -> PathBuf {
        self.preview_dir.join(hash).join(".manifest")
    }

    /// Whether the file at `path` is on this device. If it is, it is marked as used just now (when
    /// more than a few hours old), so trimming removes it later than one nobody has looked at.
    pub fn preview_cached(&self, path: &Path) -> bool {
        match std::fs::metadata(path) {
            Ok(m) if m.is_file() => {
                if let Ok(modified) = m.modified() {
                    touch_if_old(path, modified);
                }
                true
            }
            _ => false,
        }
    }

    /// Fetches the manifest of `hash`'s file ahead of a `prepare_preview` of it, unless this device
    /// has it already.
    pub fn prefetch_manifest(&self, hash: &str) -> Result<()> {
        let path = self.manifest_path_for(hash);
        if self.preview_cached(&path) {
            return Ok(());
        }
        let op = Op::default();
        bunkerli_core::blobs::runtime().block_on(self.engine.prefetch_manifest(hash, &path, &op))
    }

    /// Decrypts `hash` to a local file named after `filename` and returns its path. Cached in a
    /// directory keyed by the content hash, so showing the same file again doesn't decrypt and
    /// rewrite it every time. Must be called off the runtime's threads.
    pub fn prepare_preview(&self, hash: &str, filename: &str, options: &PrepareOptions) -> Result<PathBuf> {
        let target = self.preview_path_for(hash, filename, options.browse);
        let key = target.to_string_lossy().into_owned();
        let priority = options.priority.unwrap_or(Priority::Low);
        loop {
            if let Ok(m) = std::fs::metadata(&target) {
                if m.is_file() {
                    if let Ok(modified) = m.modified() {
                        touch_if_old(&target, modified);
                    }
                    return Ok(target);
                }
            }
            let running = self.fetches.lock().unwrap().get(&key).cloned();
            let Some(running) = running else { break };
            // Someone else is already fetching this file (a tile and a prefetch, say): wait for
            // that instead of writing the same `.part` file twice, and raise its priority to ours.
            network::promote(&key, priority);
            let mut done = running.done.lock().unwrap();
            while !*done {
                done = running.wake.wait(done).unwrap();
            }
            if options.cancel.as_ref().is_some_and(|c| c.check().is_err()) {
                return Err(Error::Cancelled);
            }
        }
        let op = options.cancel.clone().unwrap_or_default();
        let running = Arc::new(Running { done: Mutex::new(false), wake: Condvar::new(), op: op.clone() });
        {
            let mut fetches = self.fetches.lock().unwrap();
            if fetches.contains_key(&key) {
                drop(fetches);
                return self.prepare_preview(hash, filename, options);
            }
            fetches.insert(key.clone(), running.clone());
        }
        let manifest = if options.small { None } else { Some(self.manifest_path_for(hash)) };
        let result = {
            let _scope = network::enter(network::context(Some(&key), priority));
            self.engine.read_file_to_cached(hash, &target, manifest.as_deref(), &op)
        };
        self.fetches.lock().unwrap().remove(&key);
        *running.done.lock().unwrap() = true;
        running.wake.notify_all();
        result?;
        self.cache_changed();
        self.fetched(std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0));
        Ok(target)
    }

    /// How much of `hash`'s file, 0 to 1, a `prepare_preview` under way has fetched: none while
    /// there is none, 0 until the fetch begins and the file's size is known.
    pub fn progress(&self, hash: &str, filename: &str) -> Option<f64> {
        let key = self.preview_path_for(hash, filename, false).to_string_lossy().into_owned();
        let running = self.fetches.lock().unwrap().get(&key).cloned()?;
        let total = running.op.total.load(Ordering::Relaxed);
        Some(if total == 0 { 0.0 } else { (running.op.done.load(Ordering::Relaxed) as f64 / total as f64).clamp(0.0, 1.0) })
    }

    /// Raises or lowers the priority of the `prepare_preview` of this file that is under way, if
    /// there is one: the viewer's page that is left keeps downloading behind the new one.
    pub fn set_preview_priority(&self, hash: &str, filename: &str, priority: Priority) {
        let key = self.preview_path_for(hash, filename, false).to_string_lossy().into_owned();
        if !self.fetches.lock().unwrap().contains_key(&key) {
            return;
        }
        if priority == Priority::High {
            network::promote(&key, priority);
        } else {
            network::demote(&key, priority);
        }
    }

    /// The chunks of `hash`'s file, in order, and its size.
    pub fn read_manifest(&self, hash: &str) -> Result<(Vec<String>, u64)> {
        let _scope = network::enter(network::context(None, Priority::High));
        let manifest = self.engine.read_manifest(hash)?;
        Ok((manifest.chunks, manifest.size))
    }

    /// Decrypts one chunk of a file to `target` and returns its length (see `Engine::read_chunk_to`).
    pub fn read_chunk(&self, chunk: &str, target: &Path, op: &Op) -> Result<u64> {
        let _scope = network::enter(network::context(None, Priority::High));
        self.engine.read_chunk_to(chunk, target, op)
    }

    /// The plaintexts of the small files `hashes`, in order, nothing kept in the preview cache.
    pub fn read_small_files(&self, hashes: &[String], cancel: &Op) -> Result<Vec<Vec<u8>>> {
        let _scope = network::enter(network::context(None, Priority::Low));
        self.engine.read_small_files_bytes(hashes, cancel)
    }

    /// The plaintext of the small file `hash` (a thumbnail), nothing kept in the preview cache.
    pub fn read_small_file(&self, hash: &str, cancel: &Op) -> Result<Vec<u8>> {
        let _scope = network::enter(network::context(None, Priority::Low));
        let mut bytes = self.engine.read_small_files_bytes(&[hash.to_string()], cancel)?;
        bytes.pop().ok_or_else(|| Error::NotFound(hash.into()))
    }

    pub fn clear(&self) -> Result<()> {
        for dir in [&self.preview_dir, &self.browse_dir] {
            if dir.exists() {
                std::fs::remove_dir_all(dir)?;
            }
        }
        self.cache_changed();
        Ok(())
    }

    /// Brings the files under `dir` down to 90% of `max_bytes` if they add up to more than
    /// `max_bytes`, removing originals before thumbnails and the least recently used first.
    /// Downloads in progress (`.part`) are left alone.
    pub fn trim(dir: &Path, max_bytes: u64) -> TrimResult {
        fn walk(dir: &Path, out: &mut Vec<(PathBuf, u64, SystemTime)>) {
            let Ok(entries) = std::fs::read_dir(dir) else { return };
            for e in entries.flatten() {
                let path = e.path();
                match e.file_type() {
                    Ok(t) if t.is_dir() => walk(&path, out),
                    Ok(t) if t.is_file() => {
                        if path.extension().is_some_and(|x| x == "part") {
                            continue;
                        }
                        if let Ok(m) = e.metadata() {
                            out.push((path, m.len(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
                        }
                    }
                    _ => {}
                }
            }
        }
        if !dir.exists() {
            return TrimResult::default();
        }
        let mut files = Vec::new();
        walk(dir, &mut files);
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        if total <= max_bytes {
            return TrimResult { removed_files: 0, removed_bytes: 0, remaining_bytes: total };
        }
        files.sort_by(|a, b| {
            let (ao, bo) = (a.1 > ORIGINAL_FROM, b.1 > ORIGINAL_FROM);
            if ao != bo {
                return if ao { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater };
            }
            a.2.cmp(&b.2)
        });
        let target = max_bytes * 9 / 10;
        let protect = SystemTime::now() - RECENT;
        let mut result = TrimResult::default();
        for (path, size, modified) in files {
            if total <= target {
                break;
            }
            if modified > protect {
                continue;
            }
            if std::fs::remove_file(&path).is_err() {
                continue;
            }
            total -= size;
            result.removed_files += 1;
            result.removed_bytes += size;
            if let Some(parent) = path.parent() {
                if parent != dir && std::fs::read_dir(parent).map(|mut d| d.next().is_none()).unwrap_or(false) {
                    let _ = std::fs::remove_dir(parent);
                }
            }
        }
        result.remaining_bytes = total;
        result
    }

    /// Keeps the caches within their limits (`_trimPreviewCache`).
    pub fn trim_caches(&self, limit: u64) -> TrimResult {
        Self::trim(&self.browse_dir, BROWSE_CACHE_LIMIT);
        if limit == 0 {
            return TrimResult::default();
        }
        let result = Self::trim(&self.preview_dir, limit);
        self.cache_changed();
        result
    }
}
