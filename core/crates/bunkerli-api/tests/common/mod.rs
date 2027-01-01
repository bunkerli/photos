#![allow(dead_code)]

#[path = "../../../bunkerli-client/tests/backend/mod.rs"]
pub mod backend;

use bunkerli_api::Wait;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bunkerli_api::{LibraryListener, OriginalSink, PhotosApp, TileSink};

pub fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(90);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// `wait`, saying what `read` last returned when it gives up.
pub fn wait_until<T: std::fmt::Debug>(what: &str, mut read: impl FnMut() -> T, done: impl Fn(&T) -> bool) -> T {
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        let value = read();
        if done(&value) {
            return value;
        }
        assert!(Instant::now() < deadline, "never: {what}; last {value:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub struct Server {
    pub backend: backend::Backend,
    pub data: tempfile::TempDir,
}

impl Server {
    pub fn start() -> Server {
        Server { backend: tokio::runtime::Runtime::new().unwrap().block_on(backend::Backend::start()), data: tempfile::tempdir().unwrap() }
    }

    pub fn url(&self) -> String {
        self.backend.url.clone()
    }

    pub fn dir(&self, name: &str) -> String {
        self.data.path().join(name).to_string_lossy().into_owned()
    }

    pub fn photos(&self, user: &str, device: &str) -> Arc<PhotosApp> {
        PhotosApp::register(self.url(), user.into(), "a good password".into(), None, self.dir(device)).wait().unwrap()
    }
}

#[derive(Default)]
pub struct Heard(pub AtomicUsize);

impl LibraryListener for Heard {
    fn changed(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

impl Heard {
    pub fn count(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Debug, PartialEq)]
pub enum Tile {
    Loaded(String, String),
    Deferred,
    Failed(String, String),
    Started,
    Original(String),
    OriginalFailed(String),
    Withheld,
}

pub struct Sink(pub Mutex<Sender<Tile>>);

impl Sink {
    pub fn new() -> (Arc<Sink>, Receiver<Tile>) {
        let (tx, rx) = channel();
        (Arc::new(Sink(Mutex::new(tx))), rx)
    }
    fn send(&self, t: Tile) {
        let _ = self.0.lock().unwrap().send(t);
    }
}

impl TileSink for Sink {
    fn loaded(&self, hash: String, path: String) {
        self.send(Tile::Loaded(hash, path));
    }
    fn deferred(&self) {
        self.send(Tile::Deferred);
    }
    fn failed(&self, hash: String, message: String) {
        self.send(Tile::Failed(hash, message));
    }
}

impl OriginalSink for Sink {
    fn started(&self) {
        self.send(Tile::Started);
    }
    fn loaded(&self, path: String) {
        self.send(Tile::Original(path));
    }
    fn failed(&self, message: String) {
        self.send(Tile::OriginalFailed(message));
    }
    fn withheld(&self) {
        self.send(Tile::Withheld);
    }
}

/// The first answer that is not `Started`.
pub fn answer(rx: &Receiver<Tile>) -> Tile {
    loop {
        match rx.recv_timeout(Duration::from_secs(60)).expect("an answer") {
            Tile::Started => continue,
            other => return other,
        }
    }
}

pub fn jpeg(dir: &std::path::Path, name: &str, shade: u8) -> String {
    let path = dir.join(name);
    image::RgbImage::from_fn(64, 48, |x, y| image::Rgb([shade, (x * 3) as u8, (y * 5) as u8])).save(&path).unwrap();
    path.to_string_lossy().into_owned()
}

#[path = "../../../bunkerli-core/tests/s3/mod.rs"]
pub mod s3;

#[derive(Default)]
pub struct Passes {
    pub progressed: AtomicUsize,
    pub ended: AtomicUsize,
}

impl bunkerli_api::JobListener for Passes {
    fn progressed(&self, _done: u64, _total: u64) {
        self.progressed.fetch_add(1, Ordering::SeqCst);
    }
    fn ended(&self) {
        self.ended.fetch_add(1, Ordering::SeqCst);
    }
}
