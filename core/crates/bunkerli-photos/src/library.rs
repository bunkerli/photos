//! One library of the open vault as the UI reads it (`PhotoLibrary` in `photo_library.dart` and
//! `library_view_worker.dart`): its photos joined with their records, as a timeline of stacks, the
//! favourites, the months they fall in, and its albums.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use bunkerli_store::live::{LiveQuery, TableRange, listing_of};
use bunkerli_store::LocalHead;
use rusqlite::OptionalExtension;
use bunkerli_store::{Dep, KeyRange, Result, Subscription};
use serde_json::Value;

use super::device_overlay::DeviceOverlay;
use super::model::*;
use super::projections::{PhotoOrder, photo_order, photo_projection_prefix};
use super::record::PhotoRecord;
use bunkerli_app::listing::{BrowserItem, items_of};
use bunkerli_app::vault::VaultApp;

/// A run of the timeline that is one month: `len` photos from `start`.
#[derive(Clone, Debug, PartialEq)]
pub struct Month {
    pub title: String,
    pub start: usize,
    pub len: usize,
}

fn joined<T>(read: std::thread::ScopedJoinHandle<'_, Result<T>>) -> Result<T> {
    read.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// Everything the library shows, built whole from the store and handed over whole.
#[derive(Clone)]
pub struct LibraryView {
    pub photos: Vec<Arc<Photo>>,
    pub by_key: HashMap<String, usize>,
    pub by_record_id: HashMap<String, usize>,
    /// `photos` with each stack shown as one photo (its primary, else its newest).
    pub timeline: Vec<Arc<Photo>>,
    /// The photos of each stack of two or more, by stack id, newest first.
    pub stacks: HashMap<String, Vec<Arc<Photo>>>,
    pub months: Vec<Month>,
    pub favorites: Vec<Arc<Photo>>,
    pub favorite_months: Vec<Month>,
    pub albums: Vec<AlbumSummary>,
    /// Whether some photo's stack was never looked for in its sidecar.
    pub stacks_need_index: bool,
    pub records: Arc<RecordIndex>,
}

impl LibraryView {
    /// Adds photos that are on their way (newest first) to the photos and the timeline.
    fn add_pending(&mut self, extra: Vec<Photo>) {
        if extra.is_empty() {
            return;
        }
        for photo in extra {
            let photo = Arc::new(photo);
            self.by_key.insert(photo.key(), self.photos.len());
            self.photos.push(photo.clone());
            let at = self.timeline.partition_point(|p| p.captured_ms >= photo.captured_ms);
            self.timeline.insert(at, photo);
        }
        self.months = months_of(&self.timeline);
    }
}

impl Default for LibraryView {
    fn default() -> Self {
        LibraryView {
            photos: Vec::new(), by_key: HashMap::new(), by_record_id: HashMap::new(), timeline: Vec::new(), stacks: HashMap::new(), months: Vec::new(),
            favorites: Vec::new(), favorite_months: Vec::new(), albums: Vec::new(), stacks_need_index: false, records: Arc::new(RecordIndex::new(HashMap::new())),
        }
    }
}

impl PartialEq for LibraryView {
    fn eq(&self, other: &Self) -> bool {
        self.photos == other.photos && self.timeline == other.timeline && self.favorites == other.favorites && self.albums == other.albums
    }
}

/// Whether `p`'s record lacks what only its sidecar says (its stack, and with `locations` its
/// location).
pub fn photo_needs_sidecar_read(p: &Photo, locations: bool) -> bool {
    p.has_meta && (!p.stack_checked || (locations && !p.geo_checked)) && p.record.is_some() && !p.is_pending()
}

fn months_of(photos: &[Arc<Photo>]) -> Vec<Month> {
    let mut months: Vec<Month> = Vec::new();
    let mut at = 0;
    for group in group_by_month(&photos.iter().map(|p| (**p).clone()).collect::<Vec<_>>()) {
        months.push(Month { title: group.title, start: at, len: group.photos.len() });
        at += group.photos.len();
    }
    months
}

/// Joins visible file rows with the projected order and records (`buildPhotoTimeline`).
pub fn build_photo_timeline(originals: &[BrowserItem], by_id: HashMap<String, PhotoRecord>, timeline_keys: &[String], favorite_keys: &[String]) -> LibraryView {
    let mut records = RecordIndex::new(by_id);
    let photos: Vec<Photo> = build_photos(originals, &records);
    records.learn(photos.iter());
    let photos: Vec<Arc<Photo>> = photos.into_iter().map(Arc::new).collect();
    let mut stacks: HashMap<String, Vec<Arc<Photo>>> = HashMap::new();
    for photo in &photos {
        if let Some(stack) = &photo.stack {
            stacks.entry(stack.clone()).or_default().push(photo.clone());
        }
    }
    stacks.retain(|_, members| members.len() >= 2);
    let by_key: HashMap<String, usize> = photos.iter().enumerate().map(|(i, p)| (p.key(), i)).collect();
    let by_record_id: HashMap<String, usize> = photos.iter().enumerate().filter_map(|(i, p)| p.record_id().map(|id| (id.to_string(), i))).collect();
    let pick = |keys: &[String]| -> Vec<Arc<Photo>> { keys.iter().filter_map(|k| by_key.get(k).map(|&i| photos[i].clone())).collect() };
    let timeline = pick(timeline_keys);
    let favorites = pick(favorite_keys);
    LibraryView {
        stacks_need_index: photos.iter().any(|p| photo_needs_sidecar_read(p, false)),
        months: months_of(&timeline),
        favorite_months: months_of(&favorites),
        photos,
        by_key,
        by_record_id,
        timeline,
        stacks,
        favorites,
        albums: Vec::new(),
        records: Arc::new(records),
    }
}

/// How far a bulk piece of work over the library's photos has got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportProgress {
    pub done: usize,
    pub total: usize,
}

pub const INDEXING_LABEL: &str = "Reading photo details";

/// What the last [`PhotoLibrary::build`] read, kept so a change to the folder's listing alone
/// re-reads only the listing, and a listing with the same photos builds nothing.
#[derive(Clone)]
struct Inputs {
    by_id: HashMap<String, PhotoRecord>,
    order: PhotoOrder,
    albums: Vec<AlbumSummary>,
    /// The folder's photos and videos, as listed.
    media: Vec<BrowserItem>,
}

/// What has changed since the view was last built, as the library's watch heard it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stale {
    Nothing,
    /// The folder's listing: its files, their upload states, or the indexes kept beside them.
    Listing,
    All,
}

struct Working {
    progress: Option<ImportProgress>,
    /// What `progress` is counting, for its bar: "Preparing" while files are added.
    label: String,
}

pub struct PhotoLibrary {
    pub app: Arc<VaultApp>,
    pub lib: LibraryRef,
    view: Mutex<Option<Arc<LibraryView>>>,
    working: Mutex<Working>,
    listeners: Arc<bunkerli_app::jobs::Listeners>,
    disposed: std::sync::atomic::AtomicBool,
    /// Photos of albums the UI has read, found again by their own keys (an album's entry for a
    /// photo has an id of its own).
    extras: Mutex<HashMap<String, Arc<Photo>>>,
    overlay: Mutex<Option<Arc<DeviceOverlay>>>,
    inputs: Mutex<Option<Inputs>>,
    stale: Arc<Mutex<Stale>>,
    /// Alive while a watch is following the store, so `stale` can be trusted.
    watched: Mutex<std::sync::Weak<()>>,
}

impl PhotoLibrary {
    pub fn new(app: Arc<VaultApp>, lib: LibraryRef) -> Arc<PhotoLibrary> {
        Arc::new(PhotoLibrary {
            app,
            lib,
            view: Mutex::new(None),
            working: Mutex::new(Working { progress: None, label: "Preparing".into() }),
            listeners: bunkerli_app::jobs::Listeners::new(),
            disposed: std::sync::atomic::AtomicBool::new(false),
            extras: Mutex::new(HashMap::new()),
            overlay: Mutex::new(None),
            inputs: Mutex::new(None),
            stale: Arc::new(Mutex::new(Stale::All)),
            watched: Mutex::new(std::sync::Weak::new()),
        })
    }

    /// Shows the device's photos that are not backed up yet among this library's.
    pub fn set_overlay(&self, overlay: Arc<DeviceOverlay>) {
        *self.overlay.lock().unwrap() = Some(overlay);
    }

    pub fn overlay(&self) -> Option<Arc<DeviceOverlay>> {
        self.overlay.lock().unwrap().clone()
    }

    pub fn is_disposed(&self) -> bool {
        self.disposed.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub fn dispose(&self) {
        self.disposed.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// Calls `listener` whenever the library's progress changes, until what it returns is dropped.
    pub fn listen(&self, listener: impl Fn() + Send + Sync + 'static) -> bunkerli_app::jobs::Listening {
        self.listeners.add(Arc::new(listener))
    }

    fn notify(&self) {
        if !self.is_disposed() {
            self.listeners.notify();
        }
    }

    pub fn import_progress(&self) -> Option<ImportProgress> {
        self.working.lock().unwrap().progress
    }

    pub fn progress_label(&self) -> String {
        self.working.lock().unwrap().label.clone()
    }

    /// Shows `progress` (none when the work is over) and, with `label`, what it is counting;
    /// listeners hear of it unless `notify` is false.
    pub fn set_import_progress(&self, progress: Option<ImportProgress>, label: Option<&str>, notify: bool) {
        {
            let mut w = self.working.lock().unwrap();
            w.progress = progress;
            if let Some(l) = label {
                w.label = l.to_string();
            }
        }
        if notify {
            self.notify();
        }
    }

    /// A folder for work files of one action, in the vault's own area.
    pub fn scratch_directory(&self) -> std::io::Result<std::path::PathBuf> {
        let dir = self.app.session.dir.join("thumb_tmp").join(bunkerli_core::vault::random_id());
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    pub fn discard(&self, directory: &std::path::Path) {
        let _ = std::fs::remove_dir_all(directory);
    }

    pub fn loaded(&self) -> bool {
        self.view.lock().unwrap().is_some()
    }

    pub fn view(&self) -> Arc<LibraryView> {
        self.view.lock().unwrap().clone().unwrap_or_default()
    }

    /// A library's projected records, with edits that have yet to upload.
    pub fn projected_records(&self) -> Result<HashMap<String, PhotoRecord>> {
        projected_photo_records(&self.app, &self.lib)
    }

    /// The folder's photos and videos, as listed.
    fn read_media(&self) -> Result<Vec<BrowserItem>> {
        Ok(items_of(&self.projected_listing()?).into_iter().filter(|i| !i.is_dir && super::is_media_file(&i.name)).collect())
    }

    /// Everything the view is built from, each read on a thread of its own: they share nothing, and
    /// the first grid of a launch waits for all of them. A change between two
    /// of the reads is heard by the watch, which has the library read again.
    fn read_inputs(&self) -> Result<Inputs> {
        std::thread::scope(|scope| {
            let media = scope.spawn(|| self.read_media());
            let order = scope.spawn(|| self.app.store.read(|db| photo_order(db, &self.lib.root)));
            let albums = scope.spawn(|| self.read_albums());
            let by_id = self.projected_records();
            Ok(Inputs {
                media: joined(media)?,
                order: joined(order)?,
                albums: joined(albums)?,
                by_id: by_id?,
            })
        })
    }

    /// Builds the view from the store: the folder's listing, the projected records and the order.
    pub fn build(&self) -> Result<LibraryView> {
        Ok(self.build_from(false, false)?.unwrap_or_default())
    }

    /// [`Self::build`], reusing the last inputs instead of reading them when `reuse`. None when
    /// `keep_if_same` and the folder lists the same photos as last time: the view would not change.
    fn build_from(&self, reuse: bool, keep_if_same: bool) -> Result<Option<LibraryView>> {
        let t = std::time::Instant::now(); // LAUNCHDBG
        let inputs = if reuse && self.inputs.lock().unwrap().is_some() {
            let media = self.read_media()?;
            let last = match self.inputs.lock().unwrap().as_ref() {
                Some(last) if keep_if_same && last.media == media => return Ok(None),
                last => last.cloned(),
            };
            match last {
                Some(last) => Inputs { media, ..last },
                None => self.read_inputs()?,
            }
        } else {
            self.read_inputs()?
        };
        let build_start = t.elapsed().as_millis(); // LAUNCHDBG
        let mut view = build_photo_timeline(&inputs.media, inputs.by_id.clone(), &inputs.order.timeline, &inputs.order.favorites);
        view.albums = inputs.albums.clone();
        let built_ms = t.elapsed().as_millis(); // LAUNCHDBG
        let media_count = inputs.media.len(); // LAUNCHDBG
        *self.inputs.lock().unwrap() = Some(inputs);
        if let Some(overlay) = self.overlay() {
            let missing: Vec<String> = overlay.item_ids().into_iter().filter(|id| !view.by_key.contains_key(id)).collect();
            let elsewhere = self.held_in_other_libraries(&missing)?;
            view.add_pending(overlay.photos(|id| view.by_key.contains_key(id) || elsewhere.contains(id)));
        }
        log::debug!("LAUNCHDBG library build: media={media_count}, timeline {build_start}..{built_ms}ms, overlay done at {}ms", t.elapsed().as_millis()); // LAUNCHDBG
        Ok(Some(view))
    }

    /// Which of `ids` another library (Archive, Hidden, …) holds, from the files projection: a
    /// backed-up photo moved out of the main library must not come back as waiting to upload.
    fn held_in_other_libraries(&self, ids: &[String]) -> Result<HashSet<String>> {
        if ids.is_empty() {
            return Ok(HashSet::new());
        }
        let libraries = format!("{}/{}/", super::PHOTOS_FOLDER, super::LIBRARIES_FOLDER);
        self.app.store.read(|db| {
            let mut first = db.prepare_cached("SELECT lib FROM p_photo_files_items WHERE key >= ?1 AND key < ?2 ORDER BY key LIMIT 1")?;
            let mut roots = Vec::new();
            let mut from = libraries.clone();
            let end = format!("{libraries}\u{ffff}");
            while let Some(lib) = first.query_row([&from, &end], |r| r.get::<_, String>(0)).optional()? {
                from = format!("{lib}\u{1}");
                roots.push(lib);
            }
            let mut held = db.prepare_cached("SELECT 1 FROM p_photo_files_items WHERE key = ?1")?;
            let mut out = HashSet::new();
            for id in ids {
                for lib in &roots {
                    if held.exists([format!("{lib}{}{id}", super::KEY_SEPARATOR)])? {
                        out.insert(id.clone());
                        break;
                    }
                }
            }
            Ok(out)
        })
    }

    /// The folder's listing as `DirListing` gives it, from the files projection and the upload
    /// states: only what is stored, never the tree's nodes.
    fn projected_listing(&self) -> Result<Value> {
        let (lib, path) = (self.lib.root.join("/"), self.lib.root.clone());
        self.app.store.read(|db| {
            let head = LocalHead::new("vault");
            let mut stmt = db.prepare_cached("SELECT entry FROM p_photo_files_items WHERE lib = ?1 ORDER BY name")?;
            let entries: Vec<Value> = stmt.query_map([&lib], |r| r.get::<_, String>(0))?.filter_map(|e| serde_json::from_str(&e.ok()?).ok()).collect();
            Ok(listing_of(head.local(db)?, &path, &entries, &head.statuses_under(db, &path)?))
        })
    }

    /// The library's albums from the album folders projection: only what is stored, never the
    /// tree's nodes. A folder whose entry has no count counts the album's photos.
    fn read_albums(&self) -> Result<Vec<AlbumSummary>> {
        let prefix = photo_projection_prefix(&self.lib.albums());
        let mut albums = self.app.store.read(|db| {
            let mut folders = db.prepare_cached("SELECT name, entry FROM p_photo_albums_items WHERE key >= ?1 AND key < ?2")?;
            let mut photos = db.prepare_cached("SELECT count(*) FROM p_album_photos_items WHERE key >= ?1 AND key < ?2")?;
            let rows = folders.query_map([&prefix, &format!("{prefix}\u{ffff}")], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<std::result::Result<Vec<_>, _>>()?;
            let mut out = Vec::new();
            for (name, entry) in rows {
                let count = match serde_json::from_str::<Value>(&entry).ok().and_then(|e| e["count"].as_i64()) {
                    Some(c) => c,
                    None => {
                        let album = photo_projection_prefix(&self.lib.album_path(&name));
                        photos.query_row([&album, &format!("{album}\u{ffff}")], |r| r.get(0))?
                    }
                };
                out.push(AlbumSummary { name, count: Some(count) });
            }
            Ok(out)
        })?;
        albums.sort_by(|a, b| compare_names(&a.name.to_lowercase(), &b.name.to_lowercase()));
        Ok(albums)
    }

    /// Reads the library again. Returns whether what it shows changed.
    /// When a watch is following the store and heard nothing but the folder's listing change since
    /// the last read (or nothing at all), re-reads just the listing, and builds nothing when it
    /// lists the same photos.
    pub fn reload(&self) -> Result<bool> {
        self.reload_with(false)
    }

    /// [`Self::reload`] after the device's photos not yet in the vault changed: builds the view
    /// even when the folder lists the same photos.
    pub fn reload_overlay(&self) -> Result<bool> {
        self.reload_with(true)
    }

    /// Whether the view is what the store holds: a watch is following it and has heard nothing
    /// since the last read.
    pub fn is_current(&self) -> bool {
        self.loaded() && self.watched.lock().unwrap().strong_count() > 0 && *self.stale.lock().unwrap() == Stale::Nothing
    }

    fn reload_with(&self, overlay_changed: bool) -> Result<bool> {
        let stale = std::mem::replace(&mut *self.stale.lock().unwrap(), Stale::Nothing);
        let watched = self.watched.lock().unwrap().strong_count() > 0;
        let reuse = stale == Stale::Listing || (stale == Stale::Nothing && watched);
        let next = match self.build_from(reuse, !overlay_changed && self.loaded()) {
            Ok(Some(next)) => next,
            Ok(None) => return Ok(false),
            Err(e) => {
                *self.stale.lock().unwrap() = Stale::All;
                return Err(e);
            }
        };
        let shown = self.view.lock().unwrap().clone();
        let changed = shown.as_ref().is_none_or(|v| **v != next);
        if changed {
            *self.view.lock().unwrap() = Some(Arc::new(next));
        }
        Ok(changed)
    }

    /// Calls `callback` at once whenever something this library shows may have changed: its files
    /// or their upload states, its records, its albums. The folder's own tree also changes when a
    /// job writes an index beside the photos, so that only marks the listing to be read again.
    pub fn watch(&self, callback: impl Fn() + Send + Sync + 'static) -> Subscription {
        let callback = Arc::new(callback);
        let prefix = photo_projection_prefix(&self.lib.root);
        let albums = photo_projection_prefix(&self.lib.albums());
        let listing = [
            Dep::Tree { root: "vault".into(), path: self.lib.root.clone() },
            Dep::Status { root: "vault".into(), path: self.lib.root.clone() },
            Dep::Table { table: "p_photo_files_items".into(), range: KeyRange { from: Some(prefix.clone()), to: Some(format!("{prefix}\u{ffff}")) } },
        ];
        let structure = vec![
            Dep::Tree { root: "vault".into(), path: self.lib.albums() },
            Dep::Table { table: "p_photo_records_items".into(), range: KeyRange { from: Some(prefix.clone()), to: Some(format!("{prefix}\u{ffff}")) } },
            Dep::Table { table: "p_photo_albums_items".into(), range: KeyRange { from: Some(albums.clone()), to: Some(format!("{albums}\u{ffff}")) } },
            Dep::Table { table: "p_photo_timeline_order".into(), range: KeyRange::all() },
            Dep::Table { table: "p_photo_timeline_favorites".into(), range: KeyRange::all() },
        ];
        let mut deps = structure.clone();
        deps.extend(listing);
        let stale = self.stale.clone();
        *stale.lock().unwrap() = Stale::All;
        let alive = Arc::new(());
        *self.watched.lock().unwrap() = Arc::downgrade(&alive);
        self.app.store.subscribe_changes(deps, move |changes| {
            let _alive = &alive;
            {
                let mut stale = stale.lock().unwrap();
                *stale = if structure.iter().any(|d| d.hit(changes)) { Stale::All } else { (*stale).max(Stale::Listing) };
            }
            callback()
        })
    }

    /// The photos of `photo`'s stack, newest first, or none when it is not in one.
    pub fn stack_of(&self, photo: &Photo) -> Option<Vec<Arc<Photo>>> {
        let view = self.view();
        view.stacks.get(photo.stack.as_ref()?).cloned()
    }

    pub fn photo_by_key(&self, key: &str) -> Option<Arc<Photo>> {
        let view = self.view();
        view.by_key.get(key).map(|&i| view.photos[i].clone()).or_else(|| self.extras.lock().unwrap().get(key).cloned())
    }

    /// Makes photos that are not in the timeline (an album's) findable by their keys.
    pub fn remember_photos(&self, photos: &[Arc<Photo>]) {
        let mut extras = self.extras.lock().unwrap();
        if extras.len() > 20_000 {
            extras.clear();
        }
        for p in photos {
            extras.insert(p.key(), p.clone());
        }
    }

    pub fn photo_of_record(&self, id: &str) -> Option<Arc<Photo>> {
        let view = self.view();
        view.by_record_id.get(id).map(|&i| view.photos[i].clone())
    }

    /// The photos in `album`, newest first (`photosInAlbum`).
    pub fn photos_in_album(&self, album: &str) -> Result<Vec<Photo>> {
        let items = futures_block(self.app.listing_for(&self.lib.album_path(album)))?;
        let originals = futures_block(self.app.listing_for(&self.lib.root))?;
        let by_id = self.projected_records()?;
        let mut records = RecordIndex::new(by_id);
        let learned: Vec<Photo> = originals.iter().map(|i| photo_for(i, &records)).collect();
        records.learn(learned.iter());
        let mut result: Vec<Photo> = items.iter().filter(|i| !i.is_dir && super::is_media_file(&i.name)).map(|i| photo_for(i, &records)).collect();
        result.sort_by(compare_photos);
        Ok(result)
    }
}

/// A library's projected records, with edits that have yet to upload (`projectedPhotoRecords`).
pub async fn projected_photo_records_async(app: &VaultApp, lib: &LibraryRef) -> Result<HashMap<String, PhotoRecord>> {
    let prefix = photo_projection_prefix(&lib.root);
    let to = format!("{prefix}\u{ffff}");
    let mut rows = HashMap::new();
    let mut after: Option<String> = None;
    loop {
        let query = TableRange { table: "p_photo_records_items".into(), from: Some(after.clone().unwrap_or_else(|| prefix.clone())), to: Some(to.clone()), limit: 1000 };
        let result = query.run(&app.cx).await?;
        let page = result["rows"].as_array().cloned().unwrap_or_default();
        for row in &page {
            if row["key"].as_str() == after.as_deref() {
                continue;
            }
            let Some(json) = row["record"].as_str().and_then(|r| serde_json::from_str::<Value>(r).ok()) else { continue };
            if let Some(record) = PhotoRecord::from_json(&json) {
                rows.insert(record.id().to_string(), record);
            }
        }
        if page.len() < 1000 {
            break;
        }
        after = page.last().and_then(|r| r["key"].as_str()).map(String::from);
    }
    Ok(rows)
}

pub fn projected_photo_records(app: &VaultApp, lib: &LibraryRef) -> Result<HashMap<String, PhotoRecord>> {
    futures_block(projected_photo_records_async(app, lib))
}

pub use bunkerli_app::vault::futures_block;
