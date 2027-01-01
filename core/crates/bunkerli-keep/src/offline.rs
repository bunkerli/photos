//! "Make available offline" (`offline_manager.dart`, `local_blob_store.dart`): keeps chosen files
//! and folders readable with no connection, and the directory listings needed to get to them.
//!
//! Everything kept is the same ciphertext the server holds, in a [LocalBlobStore] at
//! `<data root>/offline/<vault id>/<hash[0..2]>/<hash>`, which the vault's reader consults before
//! the network. A pinned file's manifest and chunks make its content readable; every directory
//! node on the path to a pin and under a pinned folder makes those folders browsable.
//!
//! A [refresh](OfflineManager::refresh) walks the pins from the server's head, fetches what is
//! missing and deletes what no pin needs any more. Nodes and blobs are immutable and addressed by
//! hash, so a refresh when nothing changed touches only the local disk. Refresh downloads make no
//! commits.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant};

use bunkerli_core::blobs::runtime;
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_core::vault::{ChangeKind, Engine, TreeChange, Vault};
use bunkerli_crypto::{Error, Result};
use bunkerli_store::{Dep, Store, Subscription};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use bunkerli_app::jobs::{CancelToken, Listeners, Listening};
use bunkerli_app::vault::VaultApp;

pub mod pins;

pub use pins::PinList;

const DOWNLOAD_CONCURRENCY: usize = 3;

pub use bunkerli_app::session::offline_blob_dir as blob_dir;

/// A file or folder the user asked to keep available offline. Folders cover everything inside
/// them, including things added later. `id` is the item's stable id when it was pinned, used to
/// follow it if another device moves or renames it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfflinePin {
    pub path: Vec<String>,
    #[serde(rename = "type")]
    pub kind: EntryKind,
    #[serde(default)]
    pub id: Option<String>,
}

impl OfflinePin {
    pub fn key(&self) -> String {
        self.path.join("/")
    }

    pub fn name(&self) -> &str {
        self.path.last().map(String::as_str).unwrap_or("")
    }

    fn at(&self, path: Vec<String>) -> OfflinePin {
        OfflinePin { path, kind: self.kind, id: self.id.clone() }
    }
}

/// How available one pinned item is, as of the last refresh.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinStats {
    pub files: u64,
    #[serde(rename = "ready")]
    pub files_ready: u64,
    pub bytes: u64,
    #[serde(default)]
    pub missing: bool,
}

impl PinStats {
    pub fn is_complete(&self) -> bool {
        !self.missing && self.files_ready == self.files
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfflineMark {
    None,
    Waiting,
    Ready,
}

/// A directory of blobs kept on this device, addressed by hash exactly as on the server and
/// holding the same ciphertext. `sizes` is the index of what is stored (persisted by the
/// [OfflineManager]); the files are only touched to read, write or delete a blob.
pub struct LocalBlobStore {
    pub dir: PathBuf,
    sizes: Mutex<HashMap<String, u64>>,
}

impl LocalBlobStore {
    pub fn new(dir: PathBuf, sizes: HashMap<String, u64>) -> LocalBlobStore {
        LocalBlobStore { dir, sizes: Mutex::new(sizes) }
    }

    pub fn sizes(&self) -> HashMap<String, u64> {
        self.sizes.lock().unwrap().clone()
    }

    pub fn total_bytes(&self) -> u64 {
        self.sizes.lock().unwrap().values().sum()
    }

    pub fn count(&self) -> usize {
        self.sizes.lock().unwrap().len()
    }

    pub fn has(&self, hash: &str) -> bool {
        self.sizes.lock().unwrap().contains_key(hash)
    }

    fn file(&self, hash: &str) -> PathBuf {
        self.dir.join(&hash[..2.min(hash.len())]).join(hash)
    }

    fn add_all(&self, sizes: impl IntoIterator<Item = (String, u64)>) {
        self.sizes.lock().unwrap().extend(sizes);
    }

    /// The blob, or None if it isn't stored (or its file has gone missing, in which case the
    /// index forgets it so it will be fetched again).
    pub fn read(&self, hash: &str) -> Option<Vec<u8>> {
        if !self.has(hash) {
            return None;
        }
        match std::fs::read(self.file(hash)) {
            Ok(bytes) => Some(bytes),
            Err(_) => {
                self.sizes.lock().unwrap().remove(hash);
                None
            }
        }
    }

    /// Written to a temporary name and renamed, so a crash mid-write never leaves a truncated
    /// blob that would later be trusted.
    pub fn write(&self, hash: &str, bytes: &[u8]) -> Result<()> {
        if self.has(hash) {
            return Ok(());
        }
        let file = self.file(hash);
        std::fs::create_dir_all(file.parent().unwrap())?;
        let temp = file.with_extension("tmp");
        std::fs::write(&temp, bytes)?;
        std::fs::rename(&temp, &file)?;
        self.sizes.lock().unwrap().insert(hash.to_string(), bytes.len() as u64);
        Ok(())
    }

    /// Deletes every stored blob not in `keep`; returns the bytes freed.
    pub fn retain_only(&self, keep: &HashSet<String>) -> u64 {
        let gone: Vec<(String, u64)> = {
            let mut sizes = self.sizes.lock().unwrap();
            let gone: Vec<String> = sizes.keys().filter(|h| !keep.contains(*h)).cloned().collect();
            gone.into_iter().map(|h| { let n = sizes.remove(&h).unwrap_or(0); (h, n) }).collect()
        };
        let mut freed = 0;
        for (hash, size) in gone {
            freed += size;
            let _ = std::fs::remove_file(self.file(&hash));
        }
        freed
    }
}

fn write_atomic(file: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temp = file.with_extension("json.tmp");
    std::fs::write(&temp, bytes)?;
    std::fs::rename(&temp, file)?;
    Ok(())
}

/// One kept item as the Available offline screen shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct OfflineItem {
    pub pin: OfflinePin,
    pub stats: Option<PinStats>,
}

/// Everything the Available offline screen shows: the items with their progress, the refresh in
/// progress, the bytes on this device and how much the pins hold in all.
#[derive(Clone, Debug, PartialEq)]
pub struct OfflineSnapshot {
    pub items: Vec<OfflineItem>,
    pub refreshing: bool,
    pub files_done: u64,
    pub files_total: u64,
    pub bytes_on_device: u64,
    pub total_bytes: u64,
    pub last_error: Option<String>,
}

pub type HeadFn = Arc<dyn Fn() -> Result<Option<String>> + Send + Sync>;
pub type CheckFn = Arc<dyn Fn() -> bool + Send + Sync>;
pub type PinsChangedFn = Arc<dyn Fn(&[Vec<String>]) + Send + Sync>;

/// What an [OfflineManager] works with.
pub struct OfflineConfig {
    pub vault: Arc<Vault>,
    /// The root of the server's head (not the local one: pins are kept as the server has them).
    pub head: HeadFn,
    pub blob_dir: PathBuf,
    /// Where the pins, the downloaded files and their blobs are remembered (`offline.json`).
    pub index_file: PathBuf,
    /// Refreshing needs the server; while this says it can't be reached, refresh leaves
    /// everything as it is.
    pub is_offline: CheckFn,
    /// Downloading is paused ("Pause sync on hotspots"); call refresh when it ends.
    pub is_paused: CheckFn,
    /// The shared store whose [pins] table holds the pins, for every process on the vault; none
    /// keeps them in the index, for this manager alone.
    pub pins: Option<Store>,
    /// Told the pinned paths whenever they change (and once at load).
    pub on_pins_changed: Option<PinsChangedFn>,
}

#[derive(Default)]
struct State {
    pins: Vec<OfflinePin>,
    /// Fully downloaded files: content hash → every blob it needs (manifest and chunks).
    files: HashMap<String, Vec<String>>,
    stats: HashMap<String, PinStats>,
    refreshing: bool,
    files_done: u64,
    files_total: u64,
    last_error: Option<String>,
}

#[derive(Default)]
struct Running {
    active: bool,
    again: bool,
    generation: u64,
}

#[derive(Deserialize)]
struct IndexFile {
    #[serde(default)]
    pins: Vec<OfflinePin>,
    #[serde(default)]
    files: HashMap<String, Vec<String>>,
    #[serde(default)]
    stats: HashMap<String, PinStats>,
    #[serde(default)]
    blobs: HashMap<String, u64>,
}

pub struct OfflineManager {
    me: Weak<OfflineManager>,
    vault: Arc<Vault>,
    head: HeadFn,
    is_offline: CheckFn,
    is_paused: CheckFn,
    pub store: LocalBlobStore,
    index_file: PathBuf,
    pin_store: Option<Store>,
    pins_watch: Mutex<Option<Subscription>>,
    on_pins_changed: Option<PinsChangedFn>,
    published: Mutex<Option<String>>,
    state: Mutex<State>,
    running: Mutex<Running>,
    finished: Condvar,
    cancel: Mutex<Option<Arc<CancelToken>>>,
    debounce: AtomicU64,
    disposed: AtomicBool,
    listeners: Arc<Listeners>,
    last_notify: Mutex<Instant>,
    watching: Mutex<Vec<Subscription>>,
    watching_network: Mutex<Option<Listening>>,
    seen_root: Mutex<Option<String>>,
}

/// Adds the pins not already there, after the others.
pub fn add_pins(pins: &mut Vec<OfflinePin>, new_pins: Vec<OfflinePin>) {
    for pin in new_pins {
        if !pins.iter().any(|p| p.path == pin.path) {
            pins.push(pin);
        }
    }
}

fn starts_with(path: &[String], prefix: &[String]) -> bool {
    path.len() >= prefix.len() && path.iter().zip(prefix).all(|(a, b)| a == b)
}

fn is_network(e: &Error) -> bool {
    matches!(e, Error::Network(_))
}

impl OfflineManager {
    /// Loads the pins and what was downloaded. A damaged index only costs re-downloading; one
    /// whose blob folder is gone (cleared, or moved) keeps its pins and forgets the rest.
    pub fn load(config: OfflineConfig) -> Arc<OfflineManager> {
        let mut index = std::fs::read(&config.index_file)
            .ok()
            .and_then(|b| serde_json::from_slice::<IndexFile>(&b).ok())
            .unwrap_or(IndexFile { pins: Vec::new(), files: HashMap::new(), stats: HashMap::new(), blobs: HashMap::new() });
        if !config.blob_dir.exists() {
            index.files.clear();
            index.stats.clear();
            index.blobs.clear();
        }
        if let Some(store) = &config.pins {
            let loaded = pins::ensure(store).and_then(|_| pins::import(store, &index.pins)).and_then(|_| pins::list(store));
            match loaded {
                Ok(list) => index.pins = list,
                Err(e) => log::warn!("could not read the offline pins: {e}"),
            }
        }
        let manager = Arc::new_cyclic(|me| OfflineManager {
            me: me.clone(),
            vault: config.vault,
            head: config.head,
            is_offline: config.is_offline,
            is_paused: config.is_paused,
            store: LocalBlobStore::new(config.blob_dir, index.blobs),
            index_file: config.index_file,
            pin_store: config.pins.clone(),
            pins_watch: Mutex::new(None),
            on_pins_changed: config.on_pins_changed,
            published: Mutex::new(None),
            state: Mutex::new(State { pins: index.pins, files: index.files, stats: index.stats, ..State::default() }),
            running: Mutex::new(Running::default()),
            finished: Condvar::new(),
            cancel: Mutex::new(None),
            debounce: AtomicU64::new(0),
            disposed: AtomicBool::new(false),
            listeners: Listeners::new(),
            last_notify: Mutex::new(Instant::now() - Duration::from_secs(1)),
            watching: Mutex::new(Vec::new()),
            watching_network: Mutex::new(None),
            seen_root: Mutex::new(None),
        });
        if let Some(store) = &config.pins {
            let me = manager.me.clone();
            *manager.pins_watch.lock().unwrap() = Some(store.subscribe(vec![pins::dep()], move || {
                let Some(me) = me.upgrade() else { return };
                runtime().spawn_blocking(move || me.pins_changed_elsewhere());
            }));
        }
        manager.publish_pins();
        manager
    }

    /// Another process (or this one) changed the pins table: take what it holds now.
    fn pins_changed_elsewhere(&self) {
        if self.disposed.load(Ordering::Acquire) || !self.reload_pins() {
            return;
        }
        self.save();
        self.notify();
        self.request_refresh(Duration::ZERO);
    }

    /// Reads the pins table into memory; true when that changed what this manager had.
    fn reload_pins(&self) -> bool {
        let Some(store) = &self.pin_store else { return false };
        let list = match pins::list(store) {
            Ok(list) => list,
            Err(e) => {
                log::warn!("could not read the offline pins: {e}");
                return false;
            }
        };
        let mut state = self.state.lock().unwrap();
        if state.pins == list {
            return false;
        }
        state.pins = list;
        true
    }

    /// Changes the pins with `f`: in the shared table when there is one, else in memory. True when
    /// they changed.
    fn change_pins(&self, f: impl FnOnce(&mut Vec<OfflinePin>)) -> bool {
        let Some(store) = &self.pin_store else {
            let mut state = self.state.lock().unwrap();
            let before = state.pins.clone();
            f(&mut state.pins);
            return state.pins != before;
        };
        match pins::change(store, f) {
            Ok(changed) => {
                self.reload_pins();
                changed
            }
            Err(e) => {
                log::warn!("could not change the offline pins: {e}");
                false
            }
        }
    }

    /// The manager of a signed-in vault: blobs in `<data root>/offline/<vault id>`, the index in
    /// the vault's folder, `pins.json` for Finder at the data root. Pins follow moves seen in the
    /// local head, and a refresh is asked for when the head moves, when this device's changes have
    /// all reached the server, when the server answers again and when a hotspot pause ends.
    pub fn for_app(app: &Arc<VaultApp>, settings: Arc<bunkerli_app::settings::SettingsFile<bunkerli_app::settings::LocalDeviceSettings>>) -> Arc<OfflineManager> {
        let session = app.session.clone();
        let head_session = session.clone();
        let ops = app.ops.clone();
        let paused_settings = settings.clone();
        if app.read_only {
            // A window onto a mirror keeps nothing offline and must not touch the vault's copies.
            return OfflineManager::load(OfflineConfig {
                vault: session.vault.clone(),
                head: Arc::new(|| Ok(None)),
                blob_dir: session.dir.join("offline-blobs"),
                index_file: session.dir.join("offline.json"),
                is_offline: Arc::new(|| true),
                is_paused: Arc::new(|| true),
                pins: None,
                on_pins_changed: None,
            });
        }
        let manager = OfflineManager::load(OfflineConfig {
            vault: session.vault.clone(),
            head: Arc::new(move || head_session.head_root()),
            blob_dir: blob_dir(&session.root, &session.vault_id),
            index_file: session.dir.join("offline.json"),
            is_offline: Arc::new(move || !ops.flags().online),
            is_paused: Arc::new(move || paused_on_hotspot(&paused_settings)),
            pins: Some(app.store.clone()),
            on_pins_changed: None,
        });
        manager.watch(app, settings);
        manager.request_refresh(Duration::from_secs(2));
        manager
    }

    fn watch(&self, app: &Arc<VaultApp>, settings: Arc<bunkerli_app::settings::SettingsFile<bunkerli_app::settings::LocalDeviceSettings>>) {
        *self.seen_root.lock().unwrap() = app.local_root().ok().flatten();
        let me = self.me.clone();
        app.sync.read_ahead_under(move || match me.upgrade() {
            Some(me) if me.pins().iter().any(|p| p.id.is_some()) => vec![Vec::new()],
            _ => Vec::new(),
        });
        let (me, weak_app) = (self.me.clone(), Arc::downgrade(app));
        let head = app.store.subscribe(vec![Dep::Head { root: "vault".into() }], move || {
            let (Some(me), Some(app)) = (me.upgrade(), weak_app.upgrade()) else { return };
            runtime().spawn_blocking(move || me.head_moved(&app));
        });
        let me = self.me.clone();
        let ops = app.ops.clone();
        let last = Mutex::new((app.queue.summary().map(|s| s.open).unwrap_or(0), ops.flags().online));
        let summary = app.store.subscribe(vec![Dep::Summary], move || {
            let Some(me) = me.upgrade() else { return };
            me.cancel_if_stopped();
            let open = ops.summary().map(|s| s.open).unwrap_or(0);
            let online = ops.flags().online;
            let mut last = last.lock().unwrap();
            if (open == 0 && last.0 > 0) || (online && !last.1) {
                me.request_refresh(Duration::from_secs(2));
            }
            *last = (open, online);
        });
        *self.watching.lock().unwrap() = vec![head, summary];
        let me = self.me.clone();
        settings.add_listener(move || {
            if let Some(me) = me.upgrade() {
                me.cancel_if_stopped();
            }
        });
        let me = self.me.clone();
        let was_paused = AtomicBool::new(paused_on_hotspot(&settings));
        let listening = bunkerli_app::jobs::gate::NetworkPolicy::instance().listen(Arc::new(move || {
            let Some(me) = me.upgrade() else { return };
            me.cancel_if_stopped();
            let paused = paused_on_hotspot(&settings);
            if was_paused.swap(paused, Ordering::AcqRel) && !paused {
                me.request_refresh(Duration::ZERO);
            }
        }));
        *self.watching_network.lock().unwrap() = Some(listening);
    }

    /// Something (this device or another) moved the head: pinned items moved or renamed keep
    /// their id and are found again at their new path, and the set is refreshed.
    fn head_moved(&self, app: &VaultApp) {
        let Ok(now) = app.local_root() else { return };
        let before = std::mem::replace(&mut *self.seen_root.lock().unwrap(), now.clone());
        if before == now {
            return;
        }
        let follows_ids = self.pins().iter().any(|p| p.id.is_some());
        if let (Some(before), Some(now), true) = (before, now, follows_ids) {
            if let Ok(changes) = app.session.engine().tree_diff(Some(&before), Some(&now)) {
                let moved = moves_in(&changes);
                if !moved.is_empty() {
                    self.follow_moves(&moved);
                }
            }
        }
        self.request_refresh(Duration::from_secs(2));
    }

    pub fn engine(&self) -> Engine {
        Engine::new(self.vault.clone())
    }

    // ---- what's pinned

    pub fn pins(&self) -> Vec<OfflinePin> {
        self.state.lock().unwrap().pins.clone()
    }

    pub fn last_error(&self) -> Option<String> {
        self.state.lock().unwrap().last_error.clone()
    }

    pub fn bytes_on_device(&self) -> u64 {
        self.store.total_bytes()
    }

    pub fn stats_for(&self, pin: &OfflinePin) -> Option<PinStats> {
        self.state.lock().unwrap().stats.get(&pin.key()).copied()
    }

    pub fn is_pinned(&self, path: &[String]) -> bool {
        self.state.lock().unwrap().pins.iter().any(|p| p.path == path)
    }

    /// Whether `path` is a pinned item or inside a pinned folder.
    pub fn is_covered(&self, path: &[String]) -> bool {
        self.state.lock().unwrap().pins.iter().any(|p| starts_with(path, &p.path))
    }

    /// The row's offline icon: a file is ready once all its blobs are here; a folder while the
    /// last refresh went through.
    pub fn mark_for(&self, path: &[String], kind: EntryKind, hash: Option<&str>) -> OfflineMark {
        if !self.is_covered(path) {
            return OfflineMark::None;
        }
        let state = self.state.lock().unwrap();
        if kind == EntryKind::File {
            return if hash.is_some_and(|h| self.file_ready(&state, h)) { OfflineMark::Ready } else { OfflineMark::Waiting };
        }
        if state.refreshing || state.last_error.is_some() { OfflineMark::Waiting } else { OfflineMark::Ready }
    }

    fn file_ready(&self, state: &State, hash: &str) -> bool {
        state.files.get(hash).is_some_and(|blobs| blobs.iter().all(|b| self.store.has(b)))
    }

    /// What the Available offline screen shows now.
    pub fn snapshot(&self) -> OfflineSnapshot {
        let state = self.state.lock().unwrap();
        let items: Vec<OfflineItem> = state.pins.iter().map(|p| OfflineItem { pin: p.clone(), stats: state.stats.get(&p.key()).copied() }).collect();
        let total_bytes = items.iter().filter_map(|i| i.stats).map(|s| s.bytes).sum();
        OfflineSnapshot {
            items,
            refreshing: state.refreshing,
            files_done: state.files_done,
            files_total: state.files_total,
            bytes_on_device: self.store.total_bytes(),
            total_bytes,
            last_error: state.last_error.clone(),
        }
    }

    /// Calls `f` with every new [snapshot](Self::snapshot) until the returned handle is dropped.
    pub fn subscribe(&self, f: impl Fn(OfflineSnapshot) + Send + Sync + 'static) -> Listening {
        let me = self.me.clone();
        self.listeners.add(Arc::new(move || {
            if let Some(me) = me.upgrade() {
                f(me.snapshot());
            }
        }))
    }

    // ---- changing pins

    /// Pins a selection: one change to the set, one refresh.
    pub fn pin(&self, new_pins: Vec<OfflinePin>) {
        self.change_pins(|pins| add_pins(pins, new_pins));
        self.save();
        self.notify();
        self.request_refresh(Duration::ZERO);
    }

    /// Unpins; the next refresh frees what no remaining pin needs (once the server answers).
    pub fn unpin(&self, paths: &[Vec<String>]) {
        self.change_pins(|pins| pins.retain(|p| !paths.contains(&p.path)));
        self.save();
        self.notify();
        self.request_refresh(Duration::ZERO);
    }

    /// This device moved or renamed something: pins under it follow.
    pub fn on_moved(&self, from: &[String], to: &[String]) {
        let changed = self.change_pins(|pins| {
            for pin in pins.iter_mut() {
                if starts_with(&pin.path, from) {
                    let mut path = to.to_vec();
                    path.extend_from_slice(&pin.path[from.len()..]);
                    *pin = pin.at(path);
                }
            }
        });
        if changed {
            self.save();
            self.notify();
        }
    }

    /// This device deleted something: pins under it have nothing left to keep.
    pub fn on_deleted(&self, path: &[String]) {
        let changed = self.change_pins(|pins| pins.retain(|p| !starts_with(&p.path, path)));
        if changed {
            self.save();
            self.notify();
            self.request_refresh(Duration::from_secs(2));
        }
    }

    /// Another device moved or renamed things: pinned items are found again by their id at
    /// `new_paths` (id → new path).
    pub fn follow_moves(&self, new_paths: &HashMap<String, Vec<String>>) {
        let changed = self.change_pins(|pins| {
            for pin in pins.iter_mut() {
                if let Some(moved) = pin.id.as_ref().and_then(|id| new_paths.get(id)) {
                    *pin = pin.at(moved.clone());
                }
            }
        });
        if changed {
            self.save();
            self.notify();
        }
    }

    // ---- refreshing

    /// Asks for a refresh after `delay`. Repeated requests within it become one.
    pub fn request_refresh(&self, delay: Duration) {
        let generation = self.debounce.fetch_add(1, Ordering::AcqRel) + 1;
        let me = self.me.clone();
        runtime().spawn(async move {
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            let Some(manager) = me.upgrade() else { return };
            if manager.debounce.load(Ordering::Acquire) != generation {
                return;
            }
            let _ = tokio::task::spawn_blocking(move || manager.refresh()).await;
        });
    }

    /// Runs a refresh and returns when it, and any asked for while it ran, is done. A call made
    /// mid-refresh doesn't start a second one: it asks for one more pass and waits for it.
    pub fn refresh(&self) {
        {
            let mut running = self.running.lock().unwrap();
            if running.active {
                running.again = true;
                let generation = running.generation;
                let _waited = self.finished.wait_while(running, |r| r.generation == generation).unwrap();
                return;
            }
            running.active = true;
        }
        loop {
            self.running.lock().unwrap().again = false;
            let again = self.refresh_once();
            let mut running = self.running.lock().unwrap();
            if !(again || running.again) || self.disposed.load(Ordering::Acquire) {
                running.active = false;
                running.generation += 1;
                self.finished.notify_all();
                return;
            }
        }
    }

    fn stopped(&self) -> bool {
        self.disposed.load(Ordering::Acquire) || (self.is_offline)() || (self.is_paused)()
    }

    /// Going offline or pausing stops a refresh in flight; told by the store and network listeners.
    fn cancel_if_stopped(&self) {
        if self.stopped() {
            if let Some(cancel) = self.cancel.lock().unwrap().as_ref() {
                cancel.cancel();
            }
        }
    }

    /// One pass; true when the pins changed under it and it has to run again.
    fn refresh_once(&self) -> bool {
        if self.stopped() {
            return false;
        }
        let cancel = CancelToken::new();
        *self.cancel.lock().unwrap() = Some(cancel.clone());
        {
            let mut state = self.state.lock().unwrap();
            state.refreshing = true;
            state.last_error = None;
            state.files_done = 0;
            state.files_total = 0;
        }
        self.notify();
        let result = self.pass(&cancel);
        let again = match result {
            Ok(again) => again,
            Err(e) => {
                let message = if cancel.is_cancelled() || matches!(e, Error::Cancelled) {
                    None
                } else if is_network(&e) {
                    Some("Offline".to_string())
                } else {
                    Some(e.to_string())
                };
                log::info!("offline refresh stopped: {e}");
                self.state.lock().unwrap().last_error = message;
                false
            }
        };
        *self.cancel.lock().unwrap() = None;
        self.state.lock().unwrap().refreshing = false;
        self.save();
        self.notify();
        again
    }

    fn pass(&self, cancel: &Arc<CancelToken>) -> Result<bool> {
        let Some(head) = (self.head)()? else { return Ok(false) };
        let op = cancel.op();
        let engine = self.engine();
        let pins = self.pins();
        let paths: Vec<Vec<String>> = pins.iter().map(|p| p.path.clone()).collect();
        let plan = engine.offline_plan(&head, &paths, &op)?;
        let needed: Mutex<HashSet<String>> = Mutex::new(plan.metadata.iter().cloned().collect());
        self.store.add_all(engine.cache_blobs(&plan.metadata, &self.store.dir, &op)?);
        let mut by_hash: BTreeMap<String, TreeEntry> = BTreeMap::new();
        let mut files_of_pin: HashMap<String, Vec<TreeEntry>> = HashMap::new();
        let mut missing: HashSet<String> = HashSet::new();
        for (pin, files) in pins.iter().zip(plan.files) {
            let Some(files) = files else {
                missing.insert(pin.key());
                continue;
            };
            for file in &files {
                by_hash.insert(file.hash.clone(), file.clone());
            }
            files_of_pin.insert(pin.key(), files);
        }
        self.state.lock().unwrap().files_total = by_hash.len() as u64;
        self.notify();

        let pending: Vec<&TreeEntry> = by_hash.values().collect();
        let next = AtomicUsize::new(0);
        let failure: Mutex<Option<Error>> = Mutex::new(None);
        let workers = (if bunkerli_core::power::conserving() { 1 } else { DOWNLOAD_CONCURRENCY }).min(pending.len());
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    while !(self.is_paused)() && failure.lock().unwrap().is_none() {
                        let i = next.fetch_add(1, Ordering::AcqRel);
                        let Some(entry) = pending.get(i) else { break };
                        match self.ensure_file(&engine, entry, &needed, &op) {
                            Ok(()) => {
                                self.state.lock().unwrap().files_done += 1;
                                self.notify_throttled();
                            }
                            Err(e) => {
                                failure.lock().unwrap().get_or_insert(e);
                                break;
                            }
                        }
                    }
                });
            }
        });
        if let Some(e) = failure.into_inner().unwrap() {
            return Err(e);
        }
        if self.stopped() {
            cancel.cancel();
        }
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let keys = |pins: &[OfflinePin]| pins.iter().map(OfflinePin::key).collect::<Vec<_>>().join("\n");
        if keys(&pins) != keys(&self.pins()) {
            return Ok(true);
        }
        let needed = needed.into_inner().unwrap();
        let mut state = self.state.lock().unwrap();
        state.files.retain(|hash, _| by_hash.contains_key(hash));
        let mut keep = needed;
        for blobs in state.files.values() {
            keep.extend(blobs.iter().cloned());
        }
        let freed = self.store.retain_only(&keep);
        let stats: HashMap<String, PinStats> = state
            .pins
            .iter()
            .map(|pin| {
                let key = pin.key();
                let stats = match files_of_pin.get(&key) {
                    Some(files) if !missing.contains(&key) => PinStats {
                        files: files.len() as u64,
                        files_ready: files.iter().filter(|f| self.file_ready(&state, &f.hash)).count() as u64,
                        bytes: files.iter().map(|f| f.size.unwrap_or(0)).sum(),
                        missing: false,
                    },
                    _ => PinStats { missing: true, ..PinStats::default() },
                };
                (key, stats)
            })
            .collect();
        state.stats = stats;
        log::info!(
            "refreshed offline set: {} file(s), {} blob(s), {} bytes on device, {}",
            by_hash.len(),
            self.store.count(),
            self.store.total_bytes(),
            if freed > 0 { format!("{freed} bytes freed") } else { "nothing to free".into() }
        );
        Ok(false)
    }

    fn ensure_file(&self, engine: &Engine, entry: &TreeEntry, needed: &Mutex<HashSet<String>>, op: &bunkerli_core::vault::Op) -> Result<()> {
        let known = self.state.lock().unwrap().files.get(&entry.hash).cloned();
        if let Some(known) = known.filter(|k| k.iter().all(|b| self.store.has(b))) {
            needed.lock().unwrap().extend(known);
            return Ok(());
        }
        let blobs = engine.offline_cache_file(&entry.hash, &self.store.dir, op)?;
        let hashes: Vec<String> = blobs.iter().map(|(h, _)| h.clone()).collect();
        self.store.add_all(blobs);
        needed.lock().unwrap().extend(hashes.iter().cloned());
        self.state.lock().unwrap().files.insert(entry.hash.clone(), hashes);
        Ok(())
    }

    fn notify(&self) {
        if !self.disposed.load(Ordering::Acquire) {
            self.listeners.notify();
        }
    }

    fn notify_throttled(&self) {
        {
            let mut last = self.last_notify.lock().unwrap();
            if last.elapsed() < Duration::from_millis(250) {
                return;
            }
            *last = Instant::now();
        }
        self.notify();
    }

    fn encode(&self) -> Value {
        let state = self.state.lock().unwrap();
        let mut index = json!({"files": state.files, "stats": state.stats, "blobs": self.store.sizes()});
        if self.pin_store.is_none() {
            index["pins"] = json!(state.pins);
        }
        index
    }

    fn save(&self) {
        let encoded = self.encode();
        if let Err(e) = serde_json::to_vec(&encoded).map_err(Error::from).and_then(|b| write_atomic(&self.index_file, &b)) {
            log::warn!("could not save the offline index: {e}");
        }
        self.publish_pins();
    }

    fn publish_pins(&self) {
        let paths: Vec<Vec<String>> = self.pins().into_iter().map(|p| p.path).collect();
        let encoded = serde_json::to_string(&paths).unwrap_or_default();
        {
            let mut published = self.published.lock().unwrap();
            if published.as_deref() == Some(encoded.as_str()) {
                return;
            }
            *published = Some(encoded);
        }
        if let Some(callback) = &self.on_pins_changed {
            callback(&paths);
        }
    }

    /// Stops a refresh in flight and the watching; what was downloaded stays.
    pub fn dispose(&self) {
        self.disposed.store(true, Ordering::Release);
        if let Some(cancel) = self.cancel.lock().unwrap().as_ref() {
            cancel.cancel();
        }
        self.debounce.fetch_add(1, Ordering::AcqRel);
        self.watching.lock().unwrap().clear();
        self.watching_network.lock().unwrap().take();
        self.pins_watch.lock().unwrap().take();
        self.save();
    }
}

/// "Pause sync on hotspots" is on and the Mac is on one. Cellular does not pause it.
pub fn paused_on_hotspot(settings: &bunkerli_app::settings::SettingsFile<bunkerli_app::settings::LocalDeviceSettings>) -> bool {
    settings.value().pause_sync_on_hotspot && bunkerli_app::jobs::gate::NetworkPolicy::instance().on_hotspot()
}

/// Items `changes` moved or renamed: removed at one path and added at another with the same id
/// (id → new path).
pub fn moves_in(changes: &[TreeChange]) -> HashMap<String, Vec<String>> {
    let removed: HashSet<&str> = changes.iter().filter(|c| c.kind == ChangeKind::Removed).filter_map(|c| c.old.as_ref()?.id.as_deref()).collect();
    changes
        .iter()
        .filter(|c| c.kind == ChangeKind::Added)
        .filter_map(|c| {
            let id = c.new.as_ref()?.id.as_deref()?;
            removed.contains(id).then(|| (id.to_string(), c.path.split('/').map(String::from).collect()))
        })
        .collect()
}
