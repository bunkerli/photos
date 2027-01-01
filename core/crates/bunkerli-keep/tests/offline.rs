//! Ported from `keep/test/offline_manager_test.dart`, over an in-memory blob server that counts
//! reads, can be taken down, and can hold reads.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bunkerli_keep::offline::{OfflineConfig, OfflineManager, OfflineMark, OfflinePin, pins};
use bunkerli_core::blobs::{BoxFuture, Blobs, FetchTiming, LocalFirst};
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_core::vault::{Engine, Op, PathEntry, Vault};
use bunkerli_crypto::{Error, Result};
use serde_json::json;

#[derive(Default)]
struct Server {
    map: Mutex<HashMap<String, Vec<u8>>>,
    gets: AtomicUsize,
    started: AtomicUsize,
    down: AtomicBool,
    hold: AtomicBool,
}

impl Server {
    fn fetch(&self, hash: &str) -> Result<Vec<u8>> {
        if self.down.load(Ordering::SeqCst) {
            return Err(Error::Network("server down".into()));
        }
        self.gets.fetch_add(1, Ordering::SeqCst);
        self.map.lock().unwrap().get(hash).cloned().ok_or_else(|| Error::NotFound(hash.into()))
    }
}

impl Blobs for Server {
    fn get(&self, hash: &str) -> Result<Vec<u8>> {
        self.fetch(hash)
    }

    fn get_timed_async<'a>(&'a self, hash: &'a str) -> BoxFuture<'a, Result<(Vec<u8>, FetchTiming)>> {
        Box::pin(async move {
            self.started.fetch_add(1, Ordering::SeqCst);
            while self.hold.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            let bytes = self.fetch(hash)?;
            Ok((bytes, FetchTiming::default()))
        })
    }

    fn put(&self, hash: &str, bytes: &[u8]) -> Result<()> {
        self.map.lock().unwrap().insert(hash.into(), bytes.to_vec());
        Ok(())
    }

    fn existing(&self, hashes: &[String]) -> Result<HashSet<String>> {
        let map = self.map.lock().unwrap();
        Ok(hashes.iter().filter(|h| map.contains_key(*h)).cloned().collect())
    }
}

fn key() -> bunkerli_crypto::crypto::Key {
    std::array::from_fn(|i| i as u8)
}

struct World {
    tmp: tempfile::TempDir,
    server: Arc<Server>,
    writer: Arc<Vault>,
    reader: Mutex<Arc<Vault>>,
    root: Arc<Mutex<Option<String>>>,
    offline: Arc<AtomicBool>,
    pins: bunkerli_store::Store,
}

impl World {
    fn new() -> World {
        let server = Arc::new(Server::default());
        let tmp = tempfile::tempdir().unwrap();
        let world = World {
            writer: Vault::new(key(), server.clone()),
            reader: Mutex::new(Vault::new(key(), Arc::new(LocalFirst { dir: tmp.path().join("blobs"), inner: server.clone() }))),
            pins: bunkerli_store::Store::open(&tmp.path().join("store.sqlite3"), bunkerli_store::OpenOptions::default()).unwrap(),
            tmp,
            server,
            root: Arc::new(Mutex::new(None)),
            offline: Arc::new(AtomicBool::new(false)),
        };
        world.commit(vec![
            (vec!["docs", "a.txt"], world.file("a.txt", "alpha")),
            (vec!["docs", "deep", "b.txt"], world.file("b.txt", "bravo")),
            (vec!["other", "c.txt"], world.file("c.txt", "charlie")),
            (vec!["top.txt"], world.file("top.txt", "tango")),
        ]);
        world
    }

    fn file(&self, name: &str, text: &str) -> TreeEntry {
        let source = self.tmp.path().join(format!("src-{name}"));
        std::fs::write(&source, text).unwrap();
        let batch = Engine::new(self.writer.clone()).batch();
        let added = batch.add_file(&source, &Op::default()).unwrap();
        batch.flush().unwrap();
        serde_json::from_value(json!({"name": name, "hash": added.hash, "type": "file", "size": added.size, "id": format!("id-{name}")})).unwrap()
    }

    fn commit(&self, entries: Vec<(Vec<&str>, TreeEntry)>) {
        let batch = Engine::new(self.writer.clone()).batch();
        let root = self.root.lock().unwrap().clone();
        let entries = entries.into_iter().map(|(path, entry)| PathEntry { path: path.into_iter().map(String::from).collect(), entry }).collect();
        let next = batch.set_entries(root.as_deref(), entries, false).unwrap();
        batch.flush().unwrap();
        *self.root.lock().unwrap() = Some(next);
    }

    fn remove(&self, path: &[&str]) {
        let batch = Engine::new(self.writer.clone()).batch();
        let root = self.root.lock().unwrap().clone();
        let next = batch.remove_entries(root.as_deref(), vec![path.iter().map(|s| s.to_string()).collect()]).unwrap();
        batch.flush().unwrap();
        *self.root.lock().unwrap() = Some(next);
    }

    fn blob_dir(&self) -> PathBuf {
        self.tmp.path().join("blobs")
    }

    fn reopen_reader(&self) {
        *self.reader.lock().unwrap() = Vault::new(key(), Arc::new(LocalFirst { dir: self.blob_dir(), inner: self.server.clone() }));
    }

    fn engine(&self) -> Engine {
        Engine::new(self.reader.lock().unwrap().clone())
    }

    fn manager_with(&self, on_pins_changed: Option<bunkerli_keep::offline::PinsChangedFn>) -> Arc<OfflineManager> {
        let (root, offline) = (self.root.clone(), self.offline.clone());
        OfflineManager::load(OfflineConfig {
            vault: self.reader.lock().unwrap().clone(),
            head: Arc::new(move || Ok(root.lock().unwrap().clone())),
            blob_dir: self.blob_dir(),
            index_file: self.tmp.path().join("offline.json"),
            is_offline: Arc::new(move || offline.load(Ordering::SeqCst)),
            is_paused: Arc::new(|| false),
            pins: Some(self.pin_store()),
            on_pins_changed,
        })
    }

    fn pin_store(&self) -> bunkerli_store::Store {
        self.pins.clone()
    }

    /// The same store as another process opens it.
    fn other_process(&self) -> bunkerli_store::Store {
        bunkerli_store::Store::open(&self.tmp.path().join("store.sqlite3"), bunkerli_store::OpenOptions::default()).unwrap()
    }

    fn manager(&self) -> Arc<OfflineManager> {
        self.manager_with(None)
    }

    fn root(&self) -> String {
        self.root.lock().unwrap().clone().unwrap()
    }

    fn gets(&self) -> usize {
        self.server.gets.load(Ordering::SeqCst)
    }

    fn read_text(&self, hash: &str) -> String {
        let target = self.tmp.path().join(format!("read-{hash}"));
        self.engine().read_file_to(hash, &target, &Op::default()).unwrap();
        std::fs::read_to_string(target).unwrap()
    }

    fn lookup(&self, path: &[&str]) -> TreeEntry {
        let path: Vec<String> = path.iter().map(|s| s.to_string()).collect();
        Engine::new(self.writer.clone()).lookup_path(&self.root(), &path).unwrap().unwrap()
    }
}

fn path(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

fn pin_of(parts: &[&str], kind: EntryKind) -> OfflinePin {
    OfflinePin { path: path(parts), kind, id: Some(format!("pin-{}", parts.join("/"))) }
}

#[test]
fn pin_retention_includes_metadata_served_from_native_caches_and_survives_restart_offline() {
    let w = World::new();
    let paths = vec![path(&["docs"])];
    let warm = w.engine().offline_plan(&w.root(), &paths, &Op::default()).unwrap();
    assert!(!warm.metadata.is_empty());
    assert!(!w.blob_dir().exists());
    let m = w.manager();
    m.pin(vec![pin_of(&["docs"], EntryKind::Dir)]);
    m.refresh();
    assert_eq!(m.last_error(), None);
    assert!(warm.metadata.iter().all(|h| m.store.has(h)));
    let before = w.gets();
    m.refresh();
    assert_eq!(w.gets(), before);
    assert!(warm.metadata.iter().all(|h| m.store.has(h)));
    m.dispose();
    w.server.down.store(true, Ordering::SeqCst);
    w.offline.store(true, Ordering::SeqCst);
    w.reopen_reader();
    let reopened = w.manager();
    let plan = w.engine().offline_plan(&w.root(), &paths, &Op::default()).unwrap();
    assert_eq!(plan.metadata.iter().collect::<HashSet<_>>(), warm.metadata.iter().collect::<HashSet<_>>());
    let files = plan.files[0].as_ref().unwrap();
    assert_eq!(files.len(), 2);
    assert!(["alpha", "bravo"].contains(&w.read_text(&files[0].hash).as_str()));
    assert_eq!(w.gets(), before);
    reopened.dispose();
}

#[test]
fn cancelled_pin_refresh_retains_the_previous_complete_offline_set() {
    let w = World::new();
    let m = w.manager();
    m.pin(vec![pin_of(&["docs"], EntryKind::Dir)]);
    m.refresh();
    let kept: Vec<String> = m.store.sizes().into_keys().collect();
    w.commit(vec![(vec!["docs", "later.txt"], w.file("later.txt", "new content"))]);
    w.engine().offline_plan(&w.root(), &[path(&["docs"])], &Op::default()).unwrap();
    w.server.hold.store(true, Ordering::SeqCst);
    let before = w.server.started.load(Ordering::SeqCst);
    let running = m.clone();
    let refresh = std::thread::spawn(move || running.refresh());
    while w.server.started.load(Ordering::SeqCst) == before {
        std::thread::sleep(Duration::from_millis(10));
    }
    m.dispose();
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while !refresh.is_finished() {
        assert!(std::time::Instant::now() < deadline, "the refresh did not stop");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(kept.iter().all(|h| m.store.has(h)));
    w.server.hold.store(false, Ordering::SeqCst);
}

#[test]
fn a_pinned_folder_keeps_its_files_and_every_folder_on_the_way_to_them_readable_with_no_server() {
    let w = World::new();
    let m = w.manager();
    m.pin(vec![pin_of(&["docs"], EntryKind::Dir)]);
    m.refresh();
    assert_eq!(m.last_error(), None);

    w.server.down.store(true, Ordering::SeqCst);
    w.reopen_reader();
    let engine = w.engine();
    let top: HashMap<String, TreeEntry> = engine.read_dir(&w.root()).unwrap().into_iter().map(|e| (e.name.clone(), e)).collect();
    assert!(["docs", "other", "top.txt"].iter().all(|n| top.contains_key(*n)));
    let docs: HashMap<String, TreeEntry> = engine.read_dir(&top["docs"].hash).unwrap().into_iter().map(|e| (e.name.clone(), e)).collect();
    assert_eq!(w.read_text(&docs["a.txt"].hash), "alpha");
    let deep: HashMap<String, TreeEntry> = engine.read_dir(&docs["deep"].hash).unwrap().into_iter().map(|e| (e.name.clone(), e)).collect();
    assert_eq!(w.read_text(&deep["b.txt"].hash), "bravo");
}

#[test]
fn the_pinned_paths_are_published_at_load_and_on_every_change_and_only_when_they_change() {
    let w = World::new();
    let published: Arc<Mutex<Vec<Vec<Vec<String>>>>> = Arc::default();
    let sink = published.clone();
    let m = w.manager_with(Some(Arc::new(move |paths: &[Vec<String>]| sink.lock().unwrap().push(paths.to_vec()))));
    assert_eq!(*published.lock().unwrap(), vec![Vec::<Vec<String>>::new()]);

    m.pin(vec![pin_of(&["docs"], EntryKind::Dir)]);
    m.refresh();
    m.pin(vec![pin_of(&["docs"], EntryKind::Dir)]);
    m.unpin(&[path(&["docs"])]);

    assert_eq!(*published.lock().unwrap(), vec![vec![], vec![path(&["docs"])], vec![]]);
    let list = pins::snapshot(&w.pin_store()).unwrap();
    assert_eq!(list.paths, Vec::<Vec<String>>::new());
    assert_eq!(list.removed, vec![path(&["docs"])]);
    assert_eq!(list.version, 2);
}

#[test]
fn a_pin_another_process_makes_is_taken_and_a_change_in_one_transaction_does_not_undo_another() {
    let w = World::new();
    let m = w.manager();
    m.pin(vec![pin_of(&["docs"], EntryKind::Dir)]);
    let other = w.other_process();
    pins::change(&other, |p| p.push(pin_of(&["other", "c.txt"], EntryKind::File))).unwrap();

    w.pin_store().catch_up().unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while m.pins().len() < 2 && std::time::Instant::now() < deadline {
        std::thread::yield_now();
    }
    assert_eq!(m.pins().len(), 2, "the other process's pin is heard of");
    m.unpin(&[path(&["docs"])]);

    assert_eq!(pins::list(&other).unwrap(), vec![pin_of(&["other", "c.txt"], EntryKind::File)]);
    assert_eq!(m.pins(), vec![pin_of(&["other", "c.txt"], EntryKind::File)]);
}

#[test]
fn pins_kept_in_an_older_index_move_into_the_store_once() {
    let w = World::new();
    std::fs::write(w.tmp.path().join("offline.json"), r#"{"pins":[{"path":["docs"],"type":"dir","id":"pin-docs"}]}"#).unwrap();
    let m = w.manager();
    assert_eq!(pins::list(&w.pin_store()).unwrap(), vec![pin_of(&["docs"], EntryKind::Dir)]);
    m.unpin(&[path(&["docs"])]);
    m.dispose();

    let m = w.manager();
    assert!(m.pins().is_empty());
}

#[test]
fn an_index_that_claims_blobs_the_blob_folder_no_longer_has_is_dropped_keeping_the_pins() {
    let w = World::new();
    let m = w.manager();
    m.pin(vec![pin_of(&["docs"], EntryKind::Dir)]);
    m.refresh();
    m.dispose();
    std::fs::remove_dir_all(w.blob_dir()).unwrap();

    let m = w.manager();
    assert_eq!(m.pins().into_iter().map(|p| p.path).collect::<Vec<_>>(), vec![path(&["docs"])]);
    assert_eq!(m.store.count(), 0);
}

#[test]
fn only_what_was_pinned_is_kept_and_it_is_stored_as_ciphertext() {
    let w = World::new();
    let m = w.manager();
    m.pin(vec![pin_of(&["docs", "a.txt"], EntryKind::File)]);
    m.refresh();

    assert!(!m.store.has(&w.lookup(&["other", "c.txt"]).hash), "a file nobody pinned");
    assert_eq!(m.mark_for(&path(&["docs", "a.txt"]), EntryKind::File, Some(&w.lookup(&["docs", "a.txt"]).hash)), OfflineMark::Ready);
    for hash in m.store.sizes().keys() {
        let bytes = m.store.read(hash).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("alpha"), "plaintext must not be on disk");
    }
}

#[test]
fn a_refresh_with_nothing_changed_downloads_nothing_a_change_downloads_only_what_is_new() {
    let w = World::new();
    let m = w.manager();
    m.pin(vec![pin_of(&["docs"], EntryKind::Dir)]);
    m.refresh();

    let before = w.gets();
    m.refresh();
    assert_eq!(w.gets(), before, "everything needed is already local");

    w.commit(vec![(vec!["docs", "new.txt"], w.file("new.txt", "brand new"))]);
    let before = w.gets();
    m.refresh();
    assert!(w.gets() - before < 10, "the changed nodes and the new file, not the whole folder: {}", w.gets() - before);
    let hash = w.lookup(&["docs", "new.txt"]).hash;
    w.server.down.store(true, Ordering::SeqCst);
    assert_eq!(w.read_text(&hash), "brand new");
}

#[test]
fn unpinning_frees_the_space_but_a_file_another_pin_still_needs_stays() {
    let w = World::new();
    let m = w.manager();
    m.pin(vec![pin_of(&["docs"], EntryKind::Dir), pin_of(&["docs", "a.txt"], EntryKind::File)]);
    m.refresh();
    let with_both = m.bytes_on_device();

    m.unpin(&[path(&["docs"])]);
    m.refresh();
    assert!(m.bytes_on_device() < with_both);
    assert_eq!(m.mark_for(&path(&["docs", "deep", "b.txt"]), EntryKind::File, Some("x")), OfflineMark::None);
    assert_eq!(m.mark_for(&path(&["docs", "a.txt"]), EntryKind::File, Some(&w.lookup(&["docs", "a.txt"]).hash)), OfflineMark::Ready);

    m.unpin(&[path(&["docs", "a.txt"])]);
    m.refresh();
    assert_eq!(m.store.count(), 0, "nothing pinned, nothing kept");
}

#[test]
fn nothing_is_fetched_or_deleted_while_the_server_is_unreachable() {
    let w = World::new();
    let m = w.manager();
    m.pin(vec![pin_of(&["docs"], EntryKind::Dir)]);
    m.refresh();
    let before = m.store.count();

    w.offline.store(true, Ordering::SeqCst);
    let gets = w.gets();
    m.refresh();
    assert_eq!(w.gets(), gets);
    assert_eq!(m.store.count(), before);
}

#[test]
fn a_refresh_that_loses_the_connection_halfway_keeps_what_it_has_and_finishes_next_time() {
    let w = World::new();
    w.reopen_reader();
    let m = w.manager();
    w.server.down.store(true, Ordering::SeqCst);
    m.pin(vec![pin_of(&["docs"], EntryKind::Dir)]);
    m.refresh();
    assert_eq!(m.last_error().as_deref(), Some("Offline"));

    w.server.down.store(false, Ordering::SeqCst);
    m.refresh();
    assert_eq!(m.last_error(), None);
    assert!(m.stats_for(&m.pins()[0]).unwrap().is_complete());
}

#[test]
fn a_pin_whose_item_has_been_deleted_is_reported_missing_and_frees_its_space() {
    let w = World::new();
    let m = w.manager();
    m.pin(vec![pin_of(&["top.txt"], EntryKind::File)]);
    m.refresh();
    assert!(m.store.count() > 0);

    w.remove(&["top.txt"]);
    m.refresh();
    assert!(m.stats_for(&m.pins()[0]).unwrap().missing);
}

#[test]
fn pins_follow_a_move_or_rename_made_here_and_go_away_when_the_item_is_deleted() {
    let w = World::new();
    let m = w.manager();
    m.pin(vec![pin_of(&["docs", "deep"], EntryKind::Dir), pin_of(&["top.txt"], EntryKind::File)]);

    m.on_moved(&path(&["docs"]), &path(&["archive", "docs"]));
    let mut keys: Vec<String> = m.pins().iter().map(|p| p.key()).collect();
    keys.sort();
    assert_eq!(keys, vec!["archive/docs/deep", "top.txt"]);

    m.on_deleted(&path(&["archive"]));
    assert_eq!(m.pins().iter().map(|p| p.key()).collect::<Vec<_>>(), vec!["top.txt"]);
}

#[test]
fn pins_follow_a_move_made_on_another_device_by_id() {
    let w = World::new();
    let m = w.manager();
    m.pin(vec![OfflinePin { path: path(&["top.txt"]), kind: EntryKind::File, id: Some("id-top.txt".into()) }]);
    m.follow_moves(&HashMap::from([("id-top.txt".to_string(), path(&["renamed.txt"])), ("unrelated".to_string(), path(&["x"]))]));
    assert_eq!(m.pins()[0].path, path(&["renamed.txt"]));
}

#[test]
fn pins_readiness_and_stored_blobs_survive_a_restart() {
    let w = World::new();
    let m = w.manager();
    m.pin(vec![pin_of(&["docs"], EntryKind::Dir)]);
    m.refresh();
    m.dispose();

    let again = w.manager();
    assert_eq!(again.pins()[0].path, path(&["docs"]));
    assert!(again.store.count() > 0);
    assert!(again.stats_for(&again.pins()[0]).unwrap().is_complete());
    let snapshot = again.snapshot();
    assert_eq!(snapshot.items.len(), 1);
    assert_eq!(snapshot.bytes_on_device, again.bytes_on_device());
    assert_eq!(snapshot.total_bytes, 10);
}
