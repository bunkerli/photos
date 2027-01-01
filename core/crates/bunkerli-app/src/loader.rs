//! Fetches thumbnails with a few workers, in the order the grid wants them: tiles in the viewport
//! before the ones outside it, and among equals the one asked for last first (the one the user
//! has scrolled to). A request can be cancelled, and is when its tile goes off screen.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use bunkerli_core::vault::{Engine, Op};
use bunkerli_crypto::{Error, Result};


/// What a worker does for a request: fetches what `key` names and returns where it is (or the
/// answer itself, for a fetch that makes no file).
pub type Fetch = Arc<dyn Fn(&str, &Arc<Op>) -> bunkerli_crypto::Result<String> + Send + Sync>;

/// Told, from a worker thread, how a request ended.
pub trait ThumbSink: Send + Sync {
    fn loaded(&self, hash: &str, path: &str);
    fn failed(&self, hash: &str, message: &str);
}

struct Job {
    hash: String,
    rank: f64,
    seq: u64,
    op: Arc<Op>,
    sink: Arc<dyn ThumbSink>,
    cancelled: Arc<AtomicBool>,
}

#[derive(Default)]
struct Queue {
    jobs: Vec<Job>,
    stopped: bool,
}

struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
    fetch: Fetch,
    seq: AtomicU64,
    running: AtomicU64,
}

/// A request in flight; cancelling it stops the fetch if it has not finished.
pub struct Ticket {
    cancelled: Arc<AtomicBool>,
    op: Arc<Op>,
}

impl Ticket {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.op.cancel();
    }
}

pub struct Loader {
    shared: Arc<Shared>,
}

impl Loader {
    pub fn new(store: Arc<ThumbnailStore>, workers: usize) -> Loader {
        Loader::with_fetch("thumbs", workers, Arc::new(move |hash: &str, op: &Arc<Op>| store.fetch(hash, op).map(|p| p.to_string_lossy().into_owned())))
    }

    /// A loader whose `workers` (named `name`) run `fetch` instead of fetching a thumbnail.
    pub fn with_fetch(name: &str, workers: usize, fetch: Fetch) -> Loader {
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue::default()),
            wake: Condvar::new(),
            fetch,
            seq: AtomicU64::new(0),
            running: AtomicU64::new(0),
        });
        for n in 0..workers.max(1) {
            let shared = shared.clone();
            std::thread::Builder::new().name(format!("{name}-{n}")).spawn(move || worker(shared)).expect("a thread can be started");
        }
        Loader { shared }
    }

    /// Asks for the thumbnail with content hash `hash`; lower `rank` goes first.
    pub fn request(&self, hash: &str, rank: f64, sink: Arc<dyn ThumbSink>) -> Ticket {
        let cancelled = Arc::new(AtomicBool::new(false));
        let op = Arc::new(Op::default());
        let job = Job {
            hash: hash.into(),
            rank,
            seq: self.shared.seq.fetch_add(1, Ordering::SeqCst),
            op: op.clone(),
            sink,
            cancelled: cancelled.clone(),
        };
        self.shared.queue.lock().unwrap().jobs.push(job);
        self.shared.wake.notify_one();
        Ticket { cancelled, op }
    }

    pub fn queued(&self) -> usize {
        self.shared.queue.lock().unwrap().jobs.len()
    }

    pub fn running(&self) -> u64 {
        self.shared.running.load(Ordering::SeqCst)
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.shared.queue.lock().unwrap().stopped = true;
        self.shared.wake.notify_all();
    }
}

fn next(shared: &Shared) -> Option<Job> {
    let mut queue = shared.queue.lock().unwrap();
    loop {
        if queue.stopped {
            return None;
        }
        queue.jobs.retain(|j| !j.cancelled.load(Ordering::SeqCst));
        let best = queue
            .jobs
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.rank.partial_cmp(&b.rank).unwrap_or(std::cmp::Ordering::Equal).then(b.seq.cmp(&a.seq)))
            .map(|(i, _)| i);
        if let Some(i) = best {
            return Some(queue.jobs.swap_remove(i));
        }
        queue = shared.wake.wait(queue).unwrap();
    }
}

fn worker(shared: Arc<Shared>) {
    while let Some(job) = next(&shared) {
        if job.cancelled.load(Ordering::SeqCst) {
            continue;
        }
        shared.running.fetch_add(1, Ordering::SeqCst);
        let result = (shared.fetch)(&job.hash, &job.op);
        shared.running.fetch_sub(1, Ordering::SeqCst);
        if job.cancelled.load(Ordering::SeqCst) {
            continue;
        }
        match result {
            Ok(path) => job.sink.loaded(&job.hash, &path),
            Err(error) => job.sink.failed(&job.hash, &error.to_string()),
        }
    }
}

/// A thumbnail on disk, fetched from the vault the first time.
pub struct ThumbnailStore {
    engine: Engine,
    dir: PathBuf,
}

impl ThumbnailStore {
    pub fn new(engine: Engine, dir: PathBuf) -> ThumbnailStore {
        ThumbnailStore { engine, dir }
    }

    pub fn path_of(&self, hash: &str) -> PathBuf {
        self.dir.join(&hash[..2]).join(format!("{hash}.jpg"))
    }

    pub fn cached(&self, hash: &str) -> Option<PathBuf> {
        let path = self.path_of(hash);
        path.exists().then_some(path)
    }

    pub fn fetch(&self, hash: &str, op: &Op) -> Result<PathBuf> {
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::Format("not a thumbnail hash".into()));
        }
        if let Some(path) = self.cached(hash) {
            return Ok(path);
        }
        op.check()?;
        let mut bytes = self.engine.read_small_files_bytes(&[hash.to_string()], op)?;
        let bytes = bytes.pop().ok_or_else(|| Error::NotFound(hash.into()))?;
        op.check()?;
        let path = self.path_of(hash);
        std::fs::create_dir_all(path.parent().unwrap())?;
        let tmp = path.with_extension(format!("tmp{}", std::process::id()));
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, &path)?;
        Ok(path)
    }
}
