//! The vault's `Files` folder as an operating system's file provider sees it (Finder and the
//! Files app; later Windows Cloud Files or an Android documents provider): items, listings,
//! changes since an anchor, and writes. It is a thin adapter over the shared store: listings come
//! from the local head with their upload states, and every write is an operation, so Keep and the
//! provider show the same thing at once whichever of them made the change.
//!
//! Writes go into one upload batch held by the provider (owner [OWNER]): each shows as waiting as
//! soon as it is stored, its bytes go up as they are encrypted, and the whole batch is committed
//! as one version once the system has nothing more to hand over: its pending set is empty (the
//! host says so, [Finder::set_pending_empty]) and no write has come for [QUIET]. Both are needed:
//! new files copied in are never in the pending set, so it reads empty during a long copy, and the
//! quiet alone would commit while the system still holds changes. The next write opens a new
//! batch. A batch left open when the process ends is carried on by the next one.
//!
//! Paths given and returned are relative to the `Files` folder.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use bunkerli_core::conflict::naming::{conflicted_name, format_stamp};
use bunkerli_core::tree::node::{EntryKind, TreeEntry, normalize_name};
use bunkerli_core::vault::random_id;
use bunkerli_store::{Dep, Error, Result, Subscription};
use serde::{Deserialize, Serialize};
use serde_json::json;

use bunkerli_app::files::FILES_FOLDER;
use bunkerli_app::kinds::{FolderSpec, MoveSpec, SetFile, Step, generic};
use bunkerli_app::listing::BrowserItem;
use bunkerli_app::names::unique_name;
use crate::offline::{OfflinePin, PinList, add_pins, pins};
use bunkerli_app::system::{THUMBS_FOLDER_NAME, is_hidden_path, is_system_file, is_system_folder, thumbnail_kind_for, thumbnail_name_for};
use bunkerli_app::uploads::{UploadBatch, UploadRequest, file_times};
use bunkerli_app::vault::VaultApp;

/// Who holds the provider's upload batch.
pub const OWNER: &str = "finder";
/// How long no write may have come before a held batch is committed.
pub const QUIET: std::time::Duration = std::time::Duration::from_secs(3);
/// Anchors kept to answer [Finder::changes] from; an older one starts the listing over.
const KEPT_ANCHORS: usize = 32;
/// Thumbnails read in one request (the core refuses more than 16 MB of plaintext a call).
const THUMB_BATCH: usize = 64;

/// An item of the `Files` folder: its entry in the local head and the state of a change to it.
#[derive(Clone, Debug, PartialEq)]
pub struct FinderItem {
    pub path: Vec<String>,
    pub is_dir: bool,
    /// None for a file whose content is still being encrypted.
    pub hash: Option<String>,
    pub id: Option<String>,
    pub size: Option<i64>,
    pub count: Option<i64>,
    pub modified: Option<i64>,
    pub created: Option<i64>,
    /// `pending` while a change to it is not on the server, `failed` or `conflicted` when it is stuck.
    pub status: Option<String>,
    pub error: Option<String>,
    /// The id of the folder it is in; none at the top level or for a folder without one.
    pub parent_id: Option<String>,
}

impl FinderItem {
    /// What says the content changed, the same before and after the content is encrypted, so
    /// the system does not fetch a file it has just handed over: the identity, size and date.
    pub fn content_version(&self) -> String {
        if self.is_dir {
            return "dir".into();
        }
        format!("{}:{}:{}", self.id.as_deref().unwrap_or(""), self.size.unwrap_or(-1), self.modified.unwrap_or(-1))
    }

    fn of(parent: &[String], item: &BrowserItem, parent_id: Option<String>) -> FinderItem {
        FinderItem {
            path: [parent, std::slice::from_ref(&item.name)].concat(),
            is_dir: item.is_dir,
            hash: item.hash.clone(),
            id: item.id.clone(),
            size: item.size_bytes,
            count: item.child_count,
            modified: item.modified,
            created: item.created,
            status: item.pending_status.clone(),
            error: item.pending_error.clone(),
            parent_id,
        }
    }

    fn of_entry(path: Vec<String>, entry: &TreeEntry, status: Option<&Status>, parent_id: Option<String>) -> FinderItem {
        let is_dir = entry.kind == EntryKind::Dir;
        FinderItem {
            path,
            is_dir,
            hash: Some(entry.hash.clone()).filter(|h| !bunkerli_core::roots::placeholder::is_placeholder(h)),
            id: entry.id.clone(),
            size: if is_dir { None } else { entry.size.map(|s| s as i64) },
            count: if is_dir { entry.count.map(|c| c as i64) } else { None },
            modified: entry.modified.map(|m| m as i64),
            created: entry.created.map(|c| c as i64),
            status: status.map(|s| s.state.clone()),
            error: status.and_then(|s| s.error.clone()),
            parent_id,
        }
    }
}

/// What changed since an anchor: items added, changed, moved (reported once, where they are now)
/// or whose state moved; items gone, by id and path; and the anchor to ask from next.
#[derive(Debug, Default)]
pub struct FinderChanges {
    pub updated: Vec<FinderItem>,
    pub deleted: Vec<(Option<String>, Vec<String>)>,
    pub anchor: String,
}

/// How [Finder::write_file] treats something already at the path.
pub enum WriteMode {
    /// A new item: it takes a free name beside what is there.
    Create,
    /// New content for the item whose content version was `base`: if it holds something else
    /// now, this content goes beside it as a conflicted copy.
    Replace { base: Option<String> },
    /// Offered again after the location was reset: an item of the same size and date is taken
    /// to be the same; anything else goes beside it as a conflicted copy.
    Reimport,
}

/// The item written and, when it lost to a newer version, the item kept at the path.
pub struct Written {
    pub item: FinderItem,
    pub kept: Option<FinderItem>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Status {
    state: String,
    error: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Anchor {
    seq: u64,
    root: Option<String>,
    /// The states under `Files` then, by path joined with `/`.
    statuses: BTreeMap<String, Status>,
}

#[derive(Default, Serialize, Deserialize)]
struct Anchors {
    next: u64,
    kept: Vec<Anchor>,
}

pub struct Finder {
    app: Arc<VaultApp>,
    batch: Mutex<Option<UploadBatch>>,
    ids: Mutex<HashMap<String, Vec<String>>>,
    anchors: Mutex<Anchors>,
    anchors_file: PathBuf,
    inbox: PathBuf,
    /// Serialises the writes, so a name chosen as free is still free when it is used.
    writes: tokio::sync::Mutex<()>,
    /// What the host last said of the system's pending set; empty until it says otherwise.
    pending_empty: std::sync::atomic::AtomicBool,
    last_write: Mutex<Option<std::time::Instant>>,
    me: std::sync::Weak<Finder>,
}

fn full(path: &[String]) -> Vec<String> {
    [&[FILES_FOLDER.to_string()], path].concat()
}

fn hidden_child(name: &str, is_dir: bool) -> bool {
    if is_dir { is_system_folder(name) || name == THUMBS_FOLDER_NAME || is_hidden_path(&[name.to_string()]) } else { is_system_file(name) || is_hidden_path(&[name.to_string()]) }
}

/// Whether a file provider must keep `name` out of the vault: system clutter and the apps' own.
pub fn is_excluded(name: &str, is_dir: bool) -> bool {
    hidden_child(name, is_dir)
}

impl Finder {
    pub fn open(app: Arc<VaultApp>) -> Result<Arc<Finder>> {
        let dir = app.session.dir.join("finder");
        std::fs::create_dir_all(dir.join("inbox"))?;
        let anchors_file = dir.join("anchors.json");
        let anchors = std::fs::read(&anchors_file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let batch = app.queue.open_batches(Some(OWNER))?.into_iter().next().map(|op| {
            app.open_batch_ops.lock().unwrap().insert(op.clone());
            UploadBatch { id: op.clone(), owner: Some(OWNER.into()), op }
        });
        pins::ensure(&app.store)?;
        Ok(Arc::new_cyclic(|me| Finder {
            me: me.clone(),
            pending_empty: std::sync::atomic::AtomicBool::new(true),
            last_write: Mutex::new(None),
            app,
            batch: Mutex::new(batch),
            ids: Mutex::new(HashMap::new()),
            anchors: Mutex::new(anchors),
            anchors_file,
            inbox: dir.join("inbox"),
            writes: tokio::sync::Mutex::new(()),
        }))
    }

    /// Commits a held batch now that the system has had nothing to hand over for a while.
    pub fn start(&self) {
        self.wrote_at(None);
    }

    pub fn app(&self) -> &Arc<VaultApp> {
        &self.app
    }

    /// Calls `callback` whenever what the provider shows may have changed: the local head moved
    /// (this device's change, another's commit), a change's state did (sent, failed) or the pins
    /// did (here, in Keep).
    pub fn on_changed(&self, callback: impl Fn() + Send + Sync + 'static) -> Subscription {
        let deps = vec![Dep::Head { root: "vault".into() }, Dep::Status { root: "vault".into(), path: vec![FILES_FOLDER.into()] }, pins::dep()];
        self.app.store.subscribe(deps, callback)
    }

    /// The pinned ("available offline") paths, the version of that list, and the paths unpinned
    /// lately (their download policy changed).
    pub fn pins(&self) -> PinList {
        let mut pins = pins::snapshot(&self.app.store).unwrap_or_else(|e| {
            log::warn!("could not read the offline pins: {e}");
            PinList::default()
        });
        let relative = |paths: Vec<Vec<String>>| -> Vec<Vec<String>> {
            paths.into_iter().filter_map(|p| if p.first().map(String::as_str) == Some(FILES_FOLDER) { Some(p[1..].to_vec()) } else { None }).filter(|p| !p.is_empty()).collect()
        };
        pins.paths = relative(std::mem::take(&mut pins.paths));
        pins.removed = relative(std::mem::take(&mut pins.removed));
        pins
    }

    /// Keeps the items at `paths` downloaded ("Keep Downloaded"), folders with everything inside:
    /// the same pins as Keep's Available offline, as one change.
    pub async fn pin(&self, paths: &[Vec<String>]) -> Result<()> {
        let mut new_pins = Vec::new();
        for path in paths {
            let item = self.item(path).await?;
            new_pins.push(OfflinePin { path: full(path), kind: if item.is_dir { EntryKind::Dir } else { EntryKind::File }, id: item.id });
        }
        pins::change(&self.app.store, |pins| add_pins(pins, new_pins))?;
        Ok(())
    }

    /// Stops keeping the items at `paths`, as one change; Keep frees their space.
    pub fn unpin(&self, paths: &[Vec<String>]) -> Result<()> {
        let full: Vec<Vec<String>> = paths.iter().map(|p| full(p)).collect();
        pins::change(&self.app.store, |pins| pins.retain(|p| !full.contains(&p.path)))?;
        Ok(())
    }

    // Reading.

    /// The entries of the folder at `path`, without hidden items.
    pub async fn list(&self, path: &[String]) -> Result<Vec<FinderItem>> {
        let parent_id = if path.is_empty() { None } else { self.app.lookup_local(&full(path)).await?.and_then(|e| e["id"].as_str().map(String::from)) };
        let rows = self.app.listing_for(&full(path)).await?;
        let items: Vec<FinderItem> = rows.iter().filter(|r| !r.is_index && !hidden_child(&r.name, r.is_dir)).map(|r| FinderItem::of(path, r, parent_id.clone())).collect();
        self.remember(&items);
        Ok(items)
    }

    /// The item at `path`.
    pub async fn item(&self, path: &[String]) -> Result<FinderItem> {
        let Some((name, parent)) = path.split_last() else { return Err(Error::NotFound("the root".into())) };
        let found = self.list(parent).await?.into_iter().find(|i| i.path.last() == Some(name));
        found.ok_or_else(|| Error::NotFound(path.join("/")))
    }

    /// The item whose identity is `id`: where it was last seen, or else found by walking the
    /// local head.
    pub async fn locate(&self, id: &str) -> Result<FinderItem> {
        let cached = self.ids.lock().unwrap().get(id).cloned();
        if let Some(path) = cached {
            if let Ok(item) = self.item(&path).await {
                if item.id.as_deref() == Some(id) {
                    return Ok(item);
                }
            }
        }
        let mut todo = vec![Vec::<String>::new()];
        while let Some(dir) = todo.pop() {
            for item in self.list(&dir).await? {
                if item.id.as_deref() == Some(id) {
                    return Ok(item);
                }
                if item.is_dir {
                    todo.push(item.path.clone());
                }
            }
        }
        Err(Error::NotFound(id.to_string()))
    }

    fn remember(&self, items: &[FinderItem]) {
        let mut ids = self.ids.lock().unwrap();
        for item in items {
            if let Some(id) = &item.id {
                ids.insert(id.clone(), item.path.clone());
            }
        }
    }

    fn statuses(&self) -> Result<BTreeMap<String, Status>> {
        let all = self.app.store.read(|db| self.app.head.statuses_under(db, &[FILES_FOLDER.to_string()]))?;
        Ok(all
            .into_iter()
            .filter(|s| s.path.len() > 1)
            .map(|s| (s.path[1..].join("/"), Status { state: s.state, error: s.error }))
            .collect())
    }

    /// The anchor for what the provider is shown now: `<local root>|<n>`.
    pub fn anchor(&self) -> Result<String> {
        let root = self.app.local_root()?;
        let statuses = self.statuses()?;
        let mut anchors = self.anchors.lock().unwrap();
        if let Some(last) = anchors.kept.last() {
            if last.root == root && last.statuses == statuses {
                return Ok(format!("{}|{}", root.unwrap_or_default(), last.seq));
            }
        }
        anchors.next += 1;
        let seq = anchors.next;
        anchors.kept.push(Anchor { seq, root: root.clone(), statuses });
        let excess = anchors.kept.len().saturating_sub(KEPT_ANCHORS);
        anchors.kept.drain(..excess);
        if let Ok(bytes) = serde_json::to_vec(&*anchors) {
            let temp = self.anchors_file.with_extension("tmp");
            if std::fs::write(&temp, bytes).is_ok() {
                let _ = std::fs::rename(&temp, &self.anchors_file);
            }
        }
        Ok(format!("{}|{seq}", root.unwrap_or_default()))
    }

    /// What changed since `anchor`; None when it is too old (or not one of this vault's) to
    /// answer from, and everything must be listed again.
    pub async fn changes(&self, anchor: &str) -> Result<Option<FinderChanges>> {
        let Some((_, seq)) = anchor.rsplit_once('|') else { return Ok(None) };
        let Ok(seq) = seq.parse::<u64>() else { return Ok(None) };
        let Some(old) = self.anchors.lock().unwrap().kept.iter().find(|a| a.seq == seq).cloned() else { return Ok(None) };
        let next = self.anchor()?;
        let root = self.app.local_root()?;
        let statuses = self.statuses()?;
        let mut updated: Vec<(Vec<String>, TreeEntry)> = Vec::new();
        let mut removed: Vec<(Vec<String>, TreeEntry)> = Vec::new();
        if old.root != root {
            let engine = self.app.session.engine();
            let (from, to) = (old.root.clone(), root.clone());
            let diff = tokio::task::spawn_blocking(move || engine.tree_diff(from.as_deref(), to.as_deref()))
                .await
                .map_err(|e| Error::Format(e.to_string()))?;
            let diff = match diff {
                Ok(diff) => diff,
                Err(Error::NotFound(_)) => return Ok(None),
                Err(e) => return Err(e),
            };
            let engine = self.app.session.engine();
            for change in diff {
                let path: Vec<String> = change.path.split('/').filter(|p| !p.is_empty()).map(String::from).collect();
                if path.first().map(String::as_str) != Some(FILES_FOLDER) {
                    continue;
                }
                let rel = path[1..].to_vec();
                if rel.is_empty() {
                    match (&change.old, &change.new) {
                        (None, Some(dir)) if dir.kind == EntryKind::Dir => {
                            for child in engine.read_dir(&dir.hash)? {
                                updated.push((vec![child.name.clone()], child));
                            }
                        }
                        (Some(_), None) => return Ok(None),
                        _ => {}
                    }
                    continue;
                }
                if rel[..rel.len() - 1].iter().any(|n| hidden_child(n, true)) {
                    continue;
                }
                match (change.old, change.new) {
                    (_, Some(new)) => {
                        if !hidden_child(&new.name, new.kind == EntryKind::Dir) {
                            updated.push((rel, new));
                        }
                    }
                    (Some(old), None) => removed.push((rel, old)),
                    (None, None) => {}
                }
            }
        }
        let now_ids: HashSet<String> = updated.iter().filter_map(|(_, e)| e.id.clone()).collect();
        let mut deleted = Vec::new();
        for (path, entry) in &removed {
            if entry.id.as_ref().is_none_or(|id| !now_ids.contains(id)) {
                deleted.push((entry.id.clone(), path.clone()));
            }
        }
        let mut items: Vec<FinderItem> = Vec::new();
        let mut parents: HashMap<Vec<String>, Option<String>> = HashMap::new();
        for (path, entry) in &updated {
            let parent = path[..path.len() - 1].to_vec();
            let parent_id = match parents.get(&parent) {
                Some(id) => id.clone(),
                None => {
                    let id = if parent.is_empty() { None } else { self.app.lookup_local(&full(&parent)).await?.and_then(|e| e["id"].as_str().map(String::from)) };
                    parents.insert(parent.clone(), id.clone());
                    id
                }
            };
            items.push(FinderItem::of_entry(path.clone(), entry, statuses.get(&path.join("/")), parent_id));
        }
        let seen: BTreeSet<String> = items.iter().map(|i| i.path.join("/")).collect();
        let moved_state: BTreeSet<&String> = old.statuses.keys().chain(statuses.keys()).filter(|k| old.statuses.get(*k) != statuses.get(*k)).collect();
        for key in moved_state {
            if seen.contains(key) {
                continue;
            }
            let path: Vec<String> = key.split('/').map(String::from).collect();
            if let Ok(item) = self.item(&path).await {
                items.push(item);
            }
        }
        self.remember(&items);
        Ok(Some(FinderChanges { updated: items, deleted, anchor: next }))
    }

    // Writing.

    fn batch(&self) -> Result<UploadBatch> {
        self.wrote_at(Some(std::time::Instant::now()));
        let mut held = self.batch.lock().unwrap();
        if let Some(batch) = held.as_ref() {
            if self.app.queue.open_batches(Some(OWNER))?.contains(&batch.op) {
                return Ok(batch.clone());
            }
        }
        let batch = self.app.open_upload_batch(None, Some(OWNER.into()))?;
        *held = Some(batch.clone());
        Ok(batch)
    }

    /// What the system's pending set holds now: when it is empty and no write has come for
    /// [QUIET], the held batch is committed.
    pub fn set_pending_empty(&self, empty: bool) {
        self.pending_empty.store(empty, std::sync::atomic::Ordering::SeqCst);
        if empty {
            self.try_commit();
        }
    }

    /// A write was stored (or, with none, the provider started): look again once it may be quiet.
    fn wrote_at(&self, at: Option<std::time::Instant>) {
        if at.is_some() {
            *self.last_write.lock().unwrap() = at;
        }
        let me = self.me.clone();
        bunkerli_core::blobs::runtime().spawn(async move {
            tokio::time::sleep(QUIET).await;
            if let Some(finder) = me.upgrade() {
                finder.try_commit();
            }
        });
    }

    fn try_commit(&self) {
        if !self.pending_empty.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        if self.last_write.lock().unwrap().is_some_and(|at| at.elapsed() < QUIET) {
            return;
        }
        let batch = self.batch.lock().unwrap().take();
        if let Some(batch) = batch {
            log::info!("finder: nothing more to hand over; committing batch {}", batch.op);
            if let Err(e) = self.app.close_batch(&batch) {
                log::warn!("finder: committing batch {} failed: {e}", batch.op);
                *self.batch.lock().unwrap() = Some(batch);
            }
        }
    }

    /// Whether a batch holds writes that wait for [settled](Self::settled).
    pub fn holding(&self) -> bool {
        self.batch.lock().unwrap().is_some()
    }

    /// Waits until `op` has been carried out on this device (stored, and a file encrypted): what
    /// the system needs before it is told a write worked. The process leading the store runs it,
    /// this one or the other app; the store says when its state moves.
    async fn carried_out(&self, op: &str) -> Result<()> {
        let wake = Arc::new(tokio::sync::Notify::new());
        let notify = wake.clone();
        let _watch = self.app.store.subscribe(vec![Dep::Summary], move || notify.notify_one());
        loop {
            let info = self.app.queue.infos(&[op.to_string()])?.into_iter().find(|i| i.id == op);
            match info {
                Some(i) if i.state == "open" => {}
                Some(i) if i.state == "failed" => return Err(Error::Format(i.error.unwrap_or_else(|| format!("{} could not be stored", i.kind)))),
                _ => return Ok(()),
            }
            wake.notified().await;
        }
    }

    async fn taken(&self, parent: &[String]) -> Result<BTreeSet<String>> {
        Ok(self.app.best_effort_listing(&full(parent)).await?.into_iter().map(|i| i.name).collect())
    }

    async fn free_path(&self, parent: &[String], desired: &str, is_dir: bool) -> Result<Vec<String>> {
        let name = normalize_name(desired).into_owned();
        let taken = self.taken(parent).await?;
        let name = if taken.contains(&name) { unique_name(&name, &taken, is_dir) } else { name };
        Ok([parent, &[name]].concat())
    }

    async fn copy_path(&self, parent: &[String], desired: &str, is_dir: bool) -> Result<Vec<String>> {
        let taken = self.taken(parent).await?;
        let device = bunkerli_app::vault::device_id(&self.app.session.dir);
        let stamp = format_stamp(now_ms());
        for attempt in 1.. {
            let name = normalize_name(&conflicted_name(desired, is_dir, &device, &stamp, attempt)).into_owned();
            if !taken.contains(&name) {
                return Ok([parent, &[name]].concat());
            }
        }
        unreachable!("an unbounded range")
    }

    fn pending(path: Vec<String>, is_dir: bool, id: String, size: Option<i64>, modified: Option<i64>, created: Option<i64>, parent_id: Option<String>) -> FinderItem {
        FinderItem { path, is_dir, hash: None, id: Some(id), size, count: if is_dir { Some(0) } else { None }, modified, created, status: Some("pending".into()), error: None, parent_id }
    }

    async fn parent_id(&self, parent: &[String]) -> Result<Option<String>> {
        if parent.is_empty() {
            return Ok(None);
        }
        Ok(self.app.lookup_local(&full(parent)).await?.and_then(|e| e["id"].as_str().map(String::from)))
    }

    /// Puts the file at `source` at `path` (`modified`/`created` in Unix ms, as the system has
    /// them; a date it has not set yet is taken from `source`). It is moved aside first, so the system may delete `source` once this returns; the
    /// write is stored before it returns, and uploads from then on.
    pub async fn write_file(&self, path: &[String], source: &Path, mode: WriteMode, modified: Option<i64>, created: Option<i64>) -> Result<Written> {
        let Some((name, parent)) = path.split_last() else { return Err(Error::Format("a file needs a name".into())) };
        if is_excluded(name, false) {
            return Err(Error::Format(format!("{name} is a system file and is not uploaded")));
        }
        let write = self.writes.lock().await;
        let size = std::fs::metadata(source)?.len() as i64;
        let current = self.item(path).await.ok().filter(|i| !i.is_dir);
        let (target, id, kept) = match (mode, current) {
            (WriteMode::Create, _) => (self.free_path(parent, name, false).await?, random_id(), None),
            (WriteMode::Replace { base }, Some(now)) => {
                if base.as_ref().is_some_and(|b| *b != now.content_version()) {
                    (self.copy_path(parent, name, false).await?, random_id(), Some(now))
                } else {
                    (path.to_vec(), now.id.clone().unwrap_or_else(random_id), None)
                }
            }
            (WriteMode::Replace { .. }, None) => (self.free_path(parent, name, false).await?, random_id(), None),
            (WriteMode::Reimport, Some(now)) => {
                if now.size == Some(size) && (modified.is_none() || now.modified == modified) {
                    return Ok(Written { item: now, kept: None });
                }
                (self.copy_path(parent, name, false).await?, random_id(), Some(now))
            }
            (WriteMode::Reimport, None) => (path.to_vec(), random_id(), None),
        };
        let (disk_modified, disk_created) = file_times(&source.to_string_lossy());
        let (modified, created) = (modified.or(disk_modified), created.or(disk_created));
        let staged = self.inbox.join(random_id());
        std::fs::copy(source, &staged)?;
        let staged_path = staged.to_string_lossy().into_owned();
        let batch = self.batch()?;
        let (t_parent, t_name) = (target[..target.len() - 1].to_vec(), target.last().unwrap().clone());
        let request = UploadRequest { parent_path: full(&t_parent), name: t_name, local_source_path: staged_path.clone() };
        let key = full(&target).join("/");
        let ids = HashMap::from([(key, id.clone())]);
        let times = HashMap::from([(staged_path, (modified, created))]);
        let added = self.app.add_file_operations(&batch, &[request], &ids, &times, &HashSet::new(), false, true, None, &HashMap::new(), true, true).await?;
        drop(write);
        if let Some(failure) = added.failed.first() {
            let _ = std::fs::remove_file(&staged);
            return Err(Error::Format(failure.clone()));
        }
        for op in &added.ops {
            self.carried_out(op).await?;
        }
        let parent_id = self.parent_id(&t_parent).await?;
        let item = Self::pending(target, false, id, Some(size), modified, created, parent_id);
        self.remember(std::slice::from_ref(&item));
        Ok(Written { item, kept })
    }

    /// New dates for the file at `path`, its content as it is.
    pub async fn set_dates(&self, path: &[String], modified: Option<i64>, created: Option<i64>) -> Result<FinderItem> {
        let write = self.writes.lock().await;
        let Some(mut entry) = self.app.lookup_local(&full(path)).await? else { return Err(Error::NotFound(path.join("/"))) };
        if entry["type"] != "file" {
            return self.item(path).await;
        }
        if let Some(m) = modified {
            entry["modified"] = json!(m);
        }
        if let Some(c) = created {
            entry["created"] = json!(c);
        }
        let batch = self.batch()?;
        let op = self.app.queue.start(&generic("set_dates", vec![Step::SetFiles { files: vec![SetFile { path: full(path), entry }] }]), Some(&batch.op))?;
        drop(write);
        self.carried_out(&op).await?;
        self.item(path).await
    }

    /// A folder at `path`; with `reimport`, one already there is taken as it is.
    pub async fn create_folder(&self, path: &[String], reimport: bool) -> Result<FinderItem> {
        let Some((name, parent)) = path.split_last() else { return Err(Error::Format("a folder needs a name".into())) };
        if is_excluded(name, true) {
            return Err(Error::Format(format!("{name} is a system folder and is not uploaded")));
        }
        let write = self.writes.lock().await;
        if reimport {
            if let Ok(existing) = self.item(path).await {
                if existing.is_dir {
                    return Ok(existing);
                }
            }
        }
        let target = self.free_path(parent, name, true).await?;
        let id = random_id();
        let batch = self.batch()?;
        let spec = FolderSpec { path: full(&target), item_id: id.clone() };
        let op = self.app.queue.start(&generic("create_folder", vec![Step::CreateFolder { folders: vec![spec], contents: vec![] }]), Some(&batch.op))?;
        drop(write);
        self.carried_out(&op).await?;
        let item = Self::pending(target, true, id, None, None, None, self.parent_id(parent).await?);
        self.remember(std::slice::from_ref(&item));
        Ok(item)
    }

    /// Moves (or renames) the item at `from` into `to` as `name`; a name taken there becomes
    /// "name (2)".
    pub async fn move_item(&self, from: &[String], to: &[String], name: &str) -> Result<FinderItem> {
        let write = self.writes.lock().await;
        let current = self.item(from).await?;
        let target = [to, &[normalize_name(name).into_owned()]].concat();
        if target == from {
            return Ok(current);
        }
        let target = if self.item(&target).await.is_ok() { self.free_path(to, name, current.is_dir).await? } else { target };
        let batch = self.batch()?;
        let spec = MoveSpec { source: full(from), destination: full(to), name: target.last().unwrap().clone() };
        let op = self.app.queue.start(&generic("move", vec![Step::Move { moves: vec![spec] }]), Some(&batch.op))?;
        drop(write);
        self.carried_out(&op).await?;
        let mut item = current;
        item.path = target;
        item.parent_id = self.parent_id(to).await?;
        item.status = Some("pending".into());
        self.remember(std::slice::from_ref(&item));
        Ok(item)
    }

    /// Removes the item at `path` (it stays in the vault's history and Lost & found). False, and
    /// nothing done, for a folder with something in it unless `recursive`.
    pub async fn remove(&self, path: &[String], recursive: bool) -> Result<bool> {
        let write = self.writes.lock().await;
        let current = self.item(path).await?;
        if current.is_dir && !recursive && !self.list(path).await?.is_empty() {
            return Ok(false);
        }
        let batch = self.batch()?;
        let op = self.app.queue.start(&generic("delete", vec![Step::Remove { paths: vec![full(path)] }]), Some(&batch.op))?;
        drop(write);
        self.carried_out(&op).await?;
        Ok(true)
    }

    /// The thumbnails Keep and Photos made for the files `(path, id)`, in order, as JPEG bytes:
    /// `<folder>/.thumbs/<id>.jpg`, from the preview cache or else read in batches by hash. None
    /// for a file without one.
    pub fn thumbnails(&self, files: &[(Vec<String>, String)], op: &bunkerli_core::vault::Op) -> Result<Vec<Option<Vec<u8>>>> {
        let mut out: Vec<Option<Vec<u8>>> = vec![None; files.len()];
        let mut by_folder: BTreeMap<Vec<String>, Vec<usize>> = BTreeMap::new();
        for (i, (path, _)) in files.iter().enumerate() {
            if let Some((name, parent)) = path.split_last() {
                if thumbnail_kind_for(name).is_some() {
                    by_folder.entry(parent.to_vec()).or_default().push(i);
                }
            }
        }
        for (folder, indices) in by_folder {
            op.check()?;
            let mut thumbs_path = full(&folder);
            thumbs_path.push(THUMBS_FOLDER_NAME.into());
            let thumbs: HashMap<String, String> = match bunkerli_core::blobs::runtime().block_on(self.app.listing_for(&thumbs_path)) {
                Ok(rows) => rows.into_iter().filter_map(|r| Some((r.name, r.hash?))).collect(),
                Err(_) => continue,
            };
            let mut missing: Vec<(usize, String)> = Vec::new();
            for i in indices {
                let Some(hash) = thumbs.get(&thumbnail_name_for(&files[i].1)) else { continue };
                let cached = self.app.previews.preview_path_for(hash, &thumbnail_name_for(&files[i].1), false);
                match std::fs::read(&cached) {
                    Ok(bytes) if self.app.previews.preview_cached(&cached) => out[i] = Some(bytes),
                    _ => missing.push((i, hash.clone())),
                }
            }
            for batch in missing.chunks(THUMB_BATCH) {
                let hashes: Vec<String> = batch.iter().map(|(_, h)| h.clone()).collect();
                match self.app.previews.read_small_files(&hashes, op) {
                    Ok(all) => {
                        for ((i, _), bytes) in batch.iter().zip(all) {
                            out[*i] = Some(bytes).filter(|b| !b.is_empty());
                        }
                    }
                    Err(Error::Cancelled) => return Err(Error::Cancelled),
                    Err(e) => log::warn!("could not read {} thumbnails for Finder: {e}", batch.len()),
                }
            }
        }
        Ok(out)
    }

    /// Decrypts the file `hash` to `target`: the preview cache, then this device's blobs, the
    /// offline store, the network.
    pub fn fetch(&self, hash: &str, name: &str, target: &Path, op: &bunkerli_core::vault::Op) -> Result<()> {
        let cached = self.app.previews.preview_path_for(hash, name, false);
        if cached.exists() && std::fs::copy(&cached, target).is_ok() {
            return Ok(());
        }
        self.app.session.engine().read_file_to(hash, target, op)?;
        Ok(())
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}
