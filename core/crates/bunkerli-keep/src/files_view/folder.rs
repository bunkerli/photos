//! A folder as a file list shows it, held live: the `dir_listing` of the folder and of its
//! `.thumbs`, sorted, filtered and with the hidden items left out, read by the host a window at a
//! time (`browse_screen.dart`, `browser_list_row.dart`, `thumbnail_loader.dart`). Missing sizes and
//! thumbnails are fetched only for rows that stay in view (see [`dwell`](super::dwell)), through the
//! ranked [`Loader`]; nothing here runs on the host's thread but reading what is already worked out.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use bunkerli_core::network::Priority;
use bunkerli_core::vault::Op;
use bunkerli_store::live::{DirListing, LiveQuery, QueryCx};
use bunkerli_store::{Result, Subscription};

use super::dwell::{DWELL, Dwell};
use super::options::{FileViewOptions, compare_items, is_shown, matches_filter, sort_items};
use super::search::{Found, SEARCH_LIMIT, names_dep, search_below};
use bunkerli_app::listing::{BrowserItem, items_of};
use bunkerli_app::loader::{Fetch, Loader, ThumbSink, Ticket};
use bunkerli_app::previews::{PrepareOptions, Previews};
use bunkerli_app::settings::{LocalDeviceSettings, SettingsFile};
use bunkerli_app::system::{THUMBS_FOLDER_NAME, thumbnail_kind_for, thumbnail_name_for};

/// How many missing sizes are looked up at once (`_lazyFetches`).
pub const SIZE_WORKERS: usize = 4;
/// How many thumbnails are fetched at once (`FileThumbnails._gate`).
pub const THUMB_WORKERS: usize = 6;

/// A thumbnail already on this device, by the thumbnail entry's hash and name.
pub type CachedThumb = Arc<dyn Fn(&str, &str) -> Option<String> + Send + Sync>;

/// One row of a window.
#[derive(Clone, Debug, PartialEq)]
pub struct FolderRow {
    pub item: BrowserItem,
    /// Its folder from this one, for a search result found in a subfolder; empty for this
    /// folder's own items.
    pub parent: Vec<String>,
    /// The listing's size, or the one looked up for this row.
    pub size_bytes: Option<i64>,
    /// The thumbnail on this device, when the row has one and it is here.
    pub thumbnail: Option<String>,
}

/// The `fileView` device setting, followed by every open folder: a change re-sorts them at once.
pub struct FileViewSettings {
    file: Arc<SettingsFile<LocalDeviceSettings>>,
    views: Mutex<Vec<Weak<Inner>>>,
}

impl FileViewSettings {
    pub fn new(file: Arc<SettingsFile<LocalDeviceSettings>>) -> Arc<FileViewSettings> {
        let me = Arc::new(FileViewSettings { file: file.clone(), views: Mutex::new(Vec::new()) });
        let weak = Arc::downgrade(&me);
        file.add_listener(move || {
            if let Some(me) = weak.upgrade() {
                me.changed();
            }
        });
        me
    }

    pub fn options(&self) -> FileViewOptions {
        FileViewOptions::of_settings(&self.file.value())
    }

    /// Stores `options` as the device's `fileView`; every open folder follows.
    pub fn set(&self, options: FileViewOptions) -> std::io::Result<()> {
        self.file.update(|s| options.store_in(s))
    }

    fn changed(&self) {
        let options = self.options();
        let views: Vec<Arc<Inner>> = {
            let mut views = self.views.lock().unwrap();
            views.retain(|v| v.strong_count() > 0);
            views.iter().filter_map(Weak::upgrade).collect()
        };
        for v in views {
            v.set_options(options);
        }
    }
}

/// What every folder view of a vault shares: the store, the loaders and the setting.
pub struct FolderViews {
    cx: QueryCx,
    settings: Arc<FileViewSettings>,
    sizes: Loader,
    thumbs: Loader,
    cached: CachedThumb,
    dwell: Duration,
}

impl FolderViews {
    /// Sizes are read from the file's manifest, thumbnails fetched into the preview cache, where a
    /// thumbnail this device uploaded already is.
    pub fn new(cx: QueryCx, previews: Arc<Previews>, settings: Arc<FileViewSettings>) -> Arc<FolderViews> {
        let p = previews.clone();
        let size: Fetch = Arc::new(move |hash: &str, _op: &Arc<Op>| p.read_manifest(hash).map(|(_, size)| size.to_string()));
        let p = previews.clone();
        let thumb: Fetch = Arc::new(move |key: &str, op: &Arc<Op>| {
            let (hash, name) = split_key(key);
            let options = PrepareOptions { cancel: Some(op.clone()), small: true, browse: false, priority: Some(Priority::High) };
            p.prepare_preview(hash, name, &options).map(|path| path.to_string_lossy().into_owned())
        });
        let p = previews;
        let cached: CachedThumb = Arc::new(move |hash: &str, name: &str| {
            let path = p.preview_path_for(hash, name, false);
            p.preview_cached(&path).then(|| path.to_string_lossy().into_owned())
        });
        FolderViews::with_fetchers(cx, settings, size, thumb, cached, DWELL)
    }

    /// With the fetches given, for tests and hosts without a preview cache.
    pub fn with_fetchers(cx: QueryCx, settings: Arc<FileViewSettings>, size: Fetch, thumb: Fetch, cached: CachedThumb, dwell: Duration) -> Arc<FolderViews> {
        Arc::new(FolderViews {
            cx,
            settings,
            sizes: Loader::with_fetch("file-sizes", SIZE_WORKERS, size),
            thumbs: Loader::with_fetch("file-thumbs", THUMB_WORKERS, thumb),
            cached,
            dwell,
        })
    }

    pub fn settings(&self) -> &Arc<FileViewSettings> {
        &self.settings
    }

    /// Opens the folder at `path`, read once before this returns, so the first frame has its
    /// rows. `changed` is called, on a worker thread, whenever what a window shows may differ.
    pub async fn open(self: &Arc<Self>, path: Vec<String>, changed: impl Fn() + Send + Sync + 'static) -> Result<FolderView> {
        let inner = Arc::new(Inner {
            views: self.clone(),
            path: path.clone(),
            changed: Box::new(changed),
            state: Mutex::new(State::new(self.settings.options(), self.dwell)),
            reload: Mutex::new(ReloadState::default()),
            subs: Mutex::new(Vec::new()),
        });
        let mut thumbs_path = path.clone();
        thumbs_path.push(THUMBS_FOLDER_NAME.into());
        let mut deps = DirListing { root: "vault".into(), path }.deps();
        deps.extend(DirListing { root: "vault".into(), path: thumbs_path }.deps());
        let weak = Arc::downgrade(&inner);
        let sub = self.cx.store.subscribe(deps, move || {
            if let Some(inner) = weak.upgrade() {
                kick(&inner);
            }
        });
        inner.subs.lock().unwrap().push(sub);
        let weak = Arc::downgrade(&inner);
        let names = self.cx.store.subscribe(vec![names_dep()], move || {
            if let Some(inner) = weak.upgrade() {
                if !inner.state.lock().unwrap().filter.is_empty() {
                    search(&inner);
                }
            }
        });
        inner.subs.lock().unwrap().push(names);
        self.settings.views.lock().unwrap().push(Arc::downgrade(&inner));
        inner.reload_once().await?;
        Ok(FolderView { inner })
    }
}

fn split_key(key: &str) -> (&str, &str) {
    key.split_once('/').unwrap_or((key, ""))
}

#[derive(Default)]
struct ReloadState {
    running: bool,
    again: bool,
}

struct State {
    /// The shown items, sorted.
    items: Vec<BrowserItem>,
    /// What is shown, in order: positions in `items`, then (from `items.len()`) in `found`.
    order: Vec<usize>,
    /// What a search found in the subfolders.
    found: Vec<Found>,
    /// Bumped by every search, so only the latest one's answer is kept.
    search: u64,
    by_name: HashMap<String, usize>,
    /// The folder's `.thumbs`, by name.
    thumbs: HashMap<String, BrowserItem>,
    options: FileViewOptions,
    filter: String,
    error: Option<String>,
    sizes: HashMap<String, i64>,
    /// Thumbnails on this device, by `<hash>/<name>` of the thumbnail entry.
    thumb_paths: HashMap<String, String>,
    visible: (usize, usize),
    size_dwell: Dwell<String>,
    thumb_dwell: Dwell<String>,
    size_tickets: HashMap<String, Ticket>,
    thumb_tickets: HashMap<String, Ticket>,
    wake_at: Option<Instant>,
}

impl State {
    fn new(options: FileViewOptions, dwell: Duration) -> State {
        State {
            items: Vec::new(),
            order: Vec::new(),
            found: Vec::new(),
            search: 0,
            by_name: HashMap::new(),
            thumbs: HashMap::new(),
            options,
            filter: String::new(),
            error: None,
            sizes: HashMap::new(),
            thumb_paths: HashMap::new(),
            visible: (0, 0),
            size_dwell: Dwell::new(dwell),
            thumb_dwell: Dwell::new(dwell),
            size_tickets: HashMap::new(),
            thumb_tickets: HashMap::new(),
            wake_at: None,
        }
    }

    fn resort(&mut self, raw: Vec<BrowserItem>) {
        let shown: Vec<BrowserItem> = raw.into_iter().filter(is_shown).collect();
        self.items = sort_items(&shown, &self.options);
        self.by_name = self.items.iter().enumerate().map(|(i, item)| (item.name.clone(), i)).collect();
        self.refilter();
    }

    fn refilter(&mut self) {
        let needle = self.filter.to_lowercase();
        if needle.is_empty() {
            self.found.clear();
        }
        let n = self.items.len();
        let mut order: Vec<usize> = (0..n).filter(|&i| matches_filter(&self.items[i], &needle)).collect();
        let found: Vec<usize> = (0..self.found.len()).filter(|&i| matches_filter(&self.found[i].item, &needle)).map(|i| n + i).collect();
        if !found.is_empty() {
            order.extend(found);
            order.sort_by(|&a, &b| compare_items(self.at(a), self.at(b), &self.options).then(a.cmp(&b)));
        }
        self.order = order;
    }

    fn at(&self, i: usize) -> &BrowserItem {
        if i < self.items.len() { &self.items[i] } else { &self.found[i - self.items.len()].item }
    }

    fn parent_at(&self, i: usize) -> &[String] {
        if i < self.items.len() { &[] } else { &self.found[i - self.items.len()].parent }
    }

    /// How the host names a row: its name, or for a result from a subfolder its path from here.
    fn key_at(&self, i: usize) -> String {
        let name = &self.at(i).name;
        let parent = self.parent_at(i);
        if parent.is_empty() { name.clone() } else { format!("{}/{name}", parent.join("/")) }
    }

    fn index_of(&self, key: &str) -> Option<usize> {
        if let Some(&i) = self.by_name.get(key) {
            return Some(i);
        }
        let n = self.items.len();
        self.found.iter().position(|f| key.len() > f.item.name.len() && key.ends_with(&f.item.name) && key[..key.len() - f.item.name.len() - 1] == f.parent.join("/")).map(|i| n + i)
    }

    /// The thumbnail entry of `item`'s thumbnail, when thumbnails are shown and it has one with
    /// content on the server (one not yet uploaded has no hash to find it by).
    fn thumb_key(&self, item: &BrowserItem) -> Option<String> {
        if !self.options.show_thumbnails || item.is_dir || thumbnail_kind_for(&item.name).is_none() {
            return None;
        }
        let thumb = self.thumbs.get(&thumbnail_name_for(item.id.as_deref()?))?;
        Some(format!("{}/{}", thumb.hash.as_deref()?, thumb.name))
    }

    /// A row whose listing has no size: a file on the server whose entry predates sizes.
    fn size_key(&self, item: &BrowserItem) -> Option<String> {
        let wants = item.pending_status.is_none() && !item.is_dir && !item.is_index && item.size_bytes.is_none();
        let hash = item.hash.as_ref().filter(|_| wants)?;
        (!self.sizes.contains_key(hash)).then(|| hash.clone())
    }

    fn row(&self, i: usize) -> FolderRow {
        let item = self.at(i);
        FolderRow {
            item: item.clone(),
            parent: self.parent_at(i).to_vec(),
            size_bytes: item.size_bytes.or_else(|| item.hash.as_ref().and_then(|h| self.sizes.get(h).copied())),
            thumbnail: self.thumb_key(item).and_then(|k| self.thumb_paths.get(&k).cloned()),
        }
    }
}

struct Inner {
    views: Arc<FolderViews>,
    path: Vec<String>,
    changed: Box<dyn Fn() + Send + Sync>,
    state: Mutex<State>,
    reload: Mutex<ReloadState>,
    subs: Mutex<Vec<Subscription>>,
}

/// Looks for the filter below the folder on a worker; a newer search's answer replaces it.
fn search(inner: &Arc<Inner>) {
    let (needle, id) = {
        let mut s = inner.state.lock().unwrap();
        s.search += 1;
        (s.filter.to_lowercase(), s.search)
    };
    if needle.is_empty() {
        return;
    }
    let weak = Arc::downgrade(inner);
    let store = inner.views.cx.store.clone();
    let path = inner.path.clone();
    bunkerli_core::blobs::runtime().spawn_blocking(move || {
        let found = search_below(&store, &path, &needle, SEARCH_LIMIT);
        let Some(inner) = weak.upgrade() else { return };
        {
            let mut s = inner.state.lock().unwrap();
            if s.search != id {
                return;
            }
            match found {
                Ok(found) => s.found = found,
                Err(e) => log::warn!("searching below /{} failed: {e}", path.join("/")),
            }
            s.refilter();
        }
        inner.refresh_visible();
        (inner.changed)();
    });
}

/// Reads the folder again on a worker; a change that comes while it reads runs it once more.
fn kick(inner: &Arc<Inner>) {
    {
        let mut r = inner.reload.lock().unwrap();
        if r.running {
            r.again = true;
            return;
        }
        r.running = true;
    }
    let inner = inner.clone();
    bunkerli_core::blobs::runtime().spawn(async move {
        loop {
            if let Err(e) = inner.reload_once().await {
                log::warn!("reading /{} failed: {e}", inner.path.join("/"));
                inner.state.lock().unwrap().error = Some(e.to_string());
                (inner.changed)();
            }
            let mut r = inner.reload.lock().unwrap();
            if r.again {
                r.again = false;
                continue;
            }
            r.running = false;
            break;
        }
    });
}

enum Kind {
    Size,
    Thumb,
}

struct Sink {
    inner: Weak<Inner>,
    kind: Kind,
}

impl ThumbSink for Sink {
    fn loaded(&self, key: &str, value: &str) {
        let Some(inner) = self.inner.upgrade() else { return };
        {
            let mut s = inner.state.lock().unwrap();
            match self.kind {
                Kind::Size => {
                    s.size_tickets.remove(key);
                    s.size_dwell.finished(&key.to_string());
                    if let Ok(size) = value.parse() {
                        s.sizes.insert(key.into(), size);
                    }
                }
                Kind::Thumb => {
                    s.thumb_tickets.remove(key);
                    s.thumb_dwell.finished(&key.to_string());
                    s.thumb_paths.insert(key.into(), value.into());
                }
            }
        }
        (inner.changed)();
    }

    fn failed(&self, key: &str, message: &str) {
        let Some(inner) = self.inner.upgrade() else { return };
        let mut s = inner.state.lock().unwrap();
        match self.kind {
            Kind::Size => {
                s.size_tickets.remove(key);
                log::debug!("the size of {key} could not be read: {message}");
            }
            Kind::Thumb => {
                s.thumb_tickets.remove(key);
                log::debug!("thumbnail {key} could not be fetched: {message}");
            }
        }
    }
}

impl Inner {
    async fn reload_once(self: &Arc<Self>) -> Result<()> {
        let cx = &self.views.cx;
        let listing = DirListing { root: "vault".into(), path: self.path.clone() }.run(cx).await?;
        let mut thumbs_path = self.path.clone();
        thumbs_path.push(THUMBS_FOLDER_NAME.into());
        let thumbs = items_of(&DirListing { root: "vault".into(), path: thumbs_path }.run(cx).await?);
        let known: Vec<String> = self.state.lock().unwrap().thumb_paths.keys().cloned().collect();
        let mut found = HashMap::new();
        for t in &thumbs {
            let Some(hash) = &t.hash else { continue };
            let key = format!("{hash}/{}", t.name);
            if !known.contains(&key) {
                if let Some(path) = (self.views.cached)(hash, &t.name) {
                    found.insert(key, path);
                }
            }
        }
        {
            let mut s = self.state.lock().unwrap();
            s.thumbs = thumbs.into_iter().map(|t| (t.name.clone(), t)).collect();
            s.thumb_paths.extend(found);
            s.error = None;
            s.resort(items_of(&listing));
        }
        self.refresh_visible();
        (self.changed)();
        Ok(())
    }

    fn set_options(self: &Arc<Self>, options: FileViewOptions) {
        {
            let mut s = self.state.lock().unwrap();
            if s.options == options {
                return;
            }
            s.options = options;
            let items = std::mem::take(&mut s.items);
            s.resort(items);
        }
        self.refresh_visible();
        (self.changed)();
    }

    /// Tells the dwell which rows are in view now, cancels what rows that left asked for, and
    /// wakes when the next row has stayed long enough.
    fn refresh_visible(self: &Arc<Self>) {
        let now = Instant::now();
        let wake = {
            let mut s = self.state.lock().unwrap();
            let (start, end) = s.visible;
            let rows: Vec<&BrowserItem> = s.order[start.min(s.order.len())..end.min(s.order.len())].iter().map(|&i| s.at(i)).collect();
            let size_keys: Vec<String> = rows.iter().filter_map(|i| s.size_key(i)).collect();
            let thumb_keys: Vec<String> = rows.iter().filter_map(|i| s.thumb_key(i)).filter(|k| !s.thumb_paths.contains_key(k)).collect();
            for gone in s.size_dwell.show(size_keys, now) {
                if let Some(t) = s.size_tickets.remove(&gone) {
                    t.cancel();
                }
            }
            for gone in s.thumb_dwell.show(thumb_keys, now) {
                if let Some(t) = s.thumb_tickets.remove(&gone) {
                    t.cancel();
                }
            }
            let next = [s.size_dwell.next_due(), s.thumb_dwell.next_due()].into_iter().flatten().min();
            match (next, s.wake_at) {
                (Some(next), Some(at)) if at <= next => None,
                (Some(next), _) => {
                    s.wake_at = Some(next);
                    Some(next)
                }
                (None, _) => None,
            }
        };
        if let Some(at) = wake {
            let weak = Arc::downgrade(self);
            bunkerli_core::blobs::runtime().spawn(async move {
                tokio::time::sleep_until(at.into()).await;
                if let Some(inner) = weak.upgrade() {
                    inner.state.lock().unwrap().wake_at = None;
                    inner.dispatch();
                }
            });
        }
    }

    /// Asks the loaders for what rows that stayed in view want, nearest the top of the view first.
    fn dispatch(self: &Arc<Self>) {
        let now = Instant::now();
        {
            let mut s = self.state.lock().unwrap();
            let (start, end) = (s.visible.0.min(s.order.len()), s.visible.1.min(s.order.len()));
            let mut ranks: HashMap<String, f64> = HashMap::new();
            for (n, &i) in s.order[start..end].iter().enumerate() {
                let item = s.at(i);
                for key in [s.size_key(item), s.thumb_key(item)].into_iter().flatten() {
                    ranks.entry(key).or_insert(n as f64);
                }
            }
            for key in s.size_dwell.due(now) {
                let rank = ranks.get(&key).copied().unwrap_or(f64::MAX);
                let ticket = self.views.sizes.request(&key, rank, Arc::new(Sink { inner: Arc::downgrade(self), kind: Kind::Size }));
                s.size_tickets.insert(key, ticket);
            }
            for key in s.thumb_dwell.due(now) {
                let rank = ranks.get(&key).copied().unwrap_or(f64::MAX);
                let ticket = self.views.thumbs.request(&key, rank, Arc::new(Sink { inner: Arc::downgrade(self), kind: Kind::Thumb }));
                s.thumb_tickets.insert(key, ticket);
            }
        }
        self.refresh_visible();
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        let s = self.state.get_mut().unwrap();
        for t in s.size_tickets.values().chain(s.thumb_tickets.values()) {
            t.cancel();
        }
    }
}

/// An open folder. Dropping it stops following the folder and cancels what it asked for.
pub struct FolderView {
    inner: Arc<Inner>,
}

impl FolderView {
    pub fn path(&self) -> &[String] {
        &self.inner.path
    }

    /// How many rows are shown (after the filter).
    pub fn count(&self) -> usize {
        self.inner.state.lock().unwrap().order.len()
    }

    /// Rows `start..start + len` of what is shown, clamped to it.
    pub fn window(&self, start: usize, len: usize) -> Vec<FolderRow> {
        let s = self.inner.state.lock().unwrap();
        let end = start.saturating_add(len).min(s.order.len());
        s.order[start.min(end)..end].iter().map(|&i| s.row(i)).collect()
    }

    /// Where the row named `key` (see [`names`](Self::names)) is shown, if it is.
    pub fn position_of(&self, key: &str) -> Option<usize> {
        let s = self.inner.state.lock().unwrap();
        let i = s.index_of(key)?;
        s.order.iter().position(|&o| o == i)
    }

    /// The keys of rows `start..start + len`, for selecting a range or all: an item's name, or
    /// for a search result from a subfolder its path from here (`sub/folder/name`).
    pub fn names(&self, start: usize, len: usize) -> Vec<String> {
        let s = self.inner.state.lock().unwrap();
        let end = start.saturating_add(len).min(s.order.len());
        s.order[start.min(end)..end].iter().map(|&i| s.key_at(i)).collect()
    }

    /// Every item of the folder, filter or not, and every search result, by key.
    pub fn item(&self, key: &str) -> Option<BrowserItem> {
        let s = self.inner.state.lock().unwrap();
        s.index_of(key).map(|i| s.at(i).clone())
    }

    /// Why the folder could not be read last time, if it could not.
    pub fn error(&self) -> Option<String> {
        self.inner.state.lock().unwrap().error.clone()
    }

    pub fn options(&self) -> FileViewOptions {
        self.inner.state.lock().unwrap().options
    }

    /// Shows only the items whose name contains `text`, in any case, here and in every
    /// subfolder: this folder's at once, the subfolders' when the search answers.
    pub fn set_filter(&self, text: &str) {
        {
            let mut s = self.inner.state.lock().unwrap();
            if s.filter == text {
                return;
            }
            s.filter = text.to_string();
            s.refilter();
        }
        self.inner.refresh_visible();
        (self.inner.changed)();
        search(&self.inner);
    }

    /// The rows `start..end` are in view. Rows that stay there for the dwell look up a missing
    /// size and fetch their thumbnail; rows that leave cancel theirs.
    pub fn set_visible(&self, start: usize, end: usize) {
        self.inner.state.lock().unwrap().visible = (start, end.max(start));
        self.inner.refresh_visible();
    }

    /// Reads the folder again now (a pull to refresh), without waiting for a change.
    pub async fn reload(&self) -> Result<()> {
        self.inner.reload_once().await
    }

    /// How many size and thumbnail requests this view has with the loaders.
    pub fn in_flight(&self) -> (usize, usize) {
        let s = self.inner.state.lock().unwrap();
        (s.size_tickets.len(), s.thumb_tickets.len())
    }
}

impl Drop for FolderView {
    fn drop(&mut self) {
        self.inner.subs.lock().unwrap().clear();
    }
}
