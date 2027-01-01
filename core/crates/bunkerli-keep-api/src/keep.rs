//! The Files app's (Keep's) surface: sign in, a folder's rows, changing files and folders,
//! uploads, previews, Available offline, Lost & found, a file's versions and duplicates. Shared
//! screens (Sync, History, Settings, links, imports) go through `core()`. Everything that does
//! work blocks until it is done: call it off the UI thread.

use crate::foreign::*;
use std::sync::{Arc, Mutex};

use bunkerli_keep::file_versions;
use bunkerli_app::files::FILES_FOLDER;
use bunkerli_keep::files_view::archives::{archive_prompt, archives_among, archives_left_out};
use bunkerli_keep::files_view::conflicts::{FileConflict, file_conflicts, resolve, watch_file_conflicts};
use bunkerli_keep::files_view::contents::{file_count, file_count_label, watch_file_count, DuplicatesView, FileProjections};
use bunkerli_keep::files_view::drop::{DropConflict, DropPlan, DropPlanner, DropStep, DropUploads};
use bunkerli_keep::files_view::folder::{FileViewSettings, FolderRow, FolderView, FolderViews};
use bunkerli_keep::files_view::options::{FileDensity, FileLayout, FileSort, FileViewOptions};
use bunkerli_app::listing::BrowserItem;
use bunkerli_app::lost_found::{DeletedFilesJob, DeletedIndex, DeletedItem, LostAndFound, LostAndFoundList};
use bunkerli_keep::offline::{OfflineManager, OfflineMark, OfflinePin, OfflineSnapshot};
use bunkerli_app::session::VaultSession;
use bunkerli_app::vault::VaultApp;
use bunkerli_core::blobs::runtime;
use bunkerli_core::tree::node::EntryKind;
use bunkerli_store::Subscription;

use bunkerli_api::{failed, message, recover_session, register_session, resume_session, sign_in_session, AppKind, Credentials, VaultCore};
use bunkerli_api::{ApiError, LibraryListener};

fn store_failed(e: bunkerli_store::Error) -> ApiError {
    ApiError::from(e)
}

/// One row of a folder as the file list shows it (`BrowserItem` and what the row looked up).
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct FileRowInfo {
    pub name: String,
    /// How the folder names this row in `names`, `position_of` and `item`: its name, or for a
    /// search result from a subfolder its path from the folder (`sub/folder/name`).
    pub key: String,
    /// The folder it is in, from the folder shown: empty for the folder's own items.
    pub parent: Vec<String>,
    pub is_dir: bool,
    /// None for a file not yet uploaded.
    pub hash: Option<String>,
    pub id: Option<String>,
    pub size_bytes: Option<i64>,
    /// "pending", "syncing" or "failed"; none when it is on the server with nothing waiting.
    pub pending_status: Option<String>,
    pub pending_error: Option<String>,
    /// The operation to retry or discard when the change failed.
    pub op_id: Option<String>,
    /// Changes waiting inside a folder.
    pub pending_inside: i64,
    pub modified: Option<i64>,
    pub created: Option<i64>,
    /// The thumbnail on this device, when the row has one and it is here.
    pub thumbnail: Option<String>,
    /// "none", "waiting" (kept offline, still coming down) or "ready".
    pub offline: String,
    /// Kept offline in its own right (not only as part of a kept folder).
    pub pinned: bool,
    /// Kept offline as part of something pinned (itself or a folder above it).
    pub covered: bool,
    /// Deleted for good (a tombstone): listed, but its content is gone.
    pub purged: bool,
}

/// How many items moved, and a token for `VaultCore::undo_change`.
#[derive(Clone, Debug, uniffi::Record)]
pub struct MovedItems {
    pub count: u64,
    pub undo: Option<String>,
}

/// Items of one folder (from the vault root) by name, for an action on several folders' items.
#[derive(Clone, Debug, uniffi::Record)]
pub struct ItemsIn {
    pub parent: Vec<String>,
    pub names: Vec<String>,
}

/// How every folder is sorted and shown (`fileView`, this device only).
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct FileViewOptionsInfo {
    /// "name", "kind", "size" or "modified".
    pub sort: String,
    pub ascending: bool,
    /// "list" or "icons".
    pub layout: String,
    /// "comfortable" or "compact".
    pub density: String,
    pub show_thumbnails: bool,
}

fn options_info(o: &FileViewOptions) -> FileViewOptionsInfo {
    FileViewOptionsInfo {
        sort: o.sort.name().into(),
        ascending: o.ascending,
        layout: if o.layout == FileLayout::Icons { "icons" } else { "list" }.into(),
        density: if o.density == FileDensity::Compact { "compact" } else { "comfortable" }.into(),
        show_thumbnails: o.show_thumbnails,
    }
}

fn options_of(info: &FileViewOptionsInfo) -> FileViewOptions {
    FileViewOptions {
        sort: FileSort::ALL.into_iter().find(|s| s.name() == info.sort).unwrap_or(FileSort::Name),
        ascending: info.ascending,
        layout: if info.layout == "icons" { FileLayout::Icons } else { FileLayout::List },
        density: if info.density == "compact" { FileDensity::Compact } else { FileDensity::Comfortable },
        show_thumbnails: info.show_thumbnails,
    }
}

fn mark_name(mark: OfflineMark) -> String {
    match mark {
        OfflineMark::None => "none",
        OfflineMark::Waiting => "waiting",
        OfflineMark::Ready => "ready",
    }
    .into()
}

/// An open folder, kept live: its rows sorted and filtered by the core. `listener` hears every
/// change; the view reads `count` and `window` again. Dropped (or `close`d) when the screen goes.
#[derive(uniffi::Object)]
pub struct FolderHandle {
    view: Mutex<Option<FolderView>>,
    offline: Arc<OfflineManager>,
    purged: Arc<bunkerli_app::purge::PurgedSet>,
}

impl FolderHandle {
    fn with<T>(&self, f: impl FnOnce(&FolderView) -> T) -> Option<T> {
        self.view.lock().unwrap().as_ref().map(f)
    }

    fn row(&self, path: &[String], row: FolderRow) -> FileRowInfo {
        let item = row.item;
        let full: Vec<String> = path.iter().chain(&row.parent).cloned().chain(std::iter::once(item.name.clone())).collect();
        let key = if row.parent.is_empty() { item.name.clone() } else { format!("{}/{}", row.parent.join("/"), item.name) };
        let kind = if item.is_dir { EntryKind::Dir } else { EntryKind::File };
        let offline = mark_name(self.offline.mark_for(&full, kind, item.hash.as_deref()));
        let purged = item.hash.as_deref().is_some_and(|h| self.purged.is_purged(item.id.as_deref(), h));
        FileRowInfo {
            name: item.name,
            key,
            parent: row.parent,
            is_dir: item.is_dir,
            hash: item.hash,
            id: item.id,
            size_bytes: row.size_bytes,
            pending_status: item.pending_status,
            pending_error: item.pending_error,
            op_id: item.op_id,
            pending_inside: item.pending_inside,
            modified: item.modified,
            created: item.created,
            thumbnail: row.thumbnail,
            offline,
            pinned: self.offline.is_pinned(&full),
            covered: self.offline.is_covered(&full),
            purged,
        }
    }
}

#[uniffi::export]
impl FolderHandle {
    /// The folder's path from the vault root (`["Files", …]`).
    pub fn path(&self) -> Vec<String> {
        self.with(|v| v.path().to_vec()).unwrap_or_default()
    }

    pub fn count(&self) -> u64 {
        self.with(|v| v.count() as u64).unwrap_or(0)
    }

    pub fn window(&self, start: u64, len: u64) -> Vec<FileRowInfo> {
        let Some((path, rows)) = self.with(|v| (v.path().to_vec(), v.window(start as usize, len as usize))) else { return Vec::new() };
        rows.into_iter().map(|r| self.row(&path, r)).collect()
    }

    pub fn names(&self, start: u64, len: u64) -> Vec<String> {
        self.with(|v| v.names(start as usize, len as usize)).unwrap_or_default()
    }

    pub fn position_of(&self, name: String) -> Option<u64> {
        self.with(|v| v.position_of(&name).map(|i| i as u64)).flatten()
    }

    pub fn error(&self) -> Option<String> {
        self.with(|v| v.error()).flatten()
    }

    pub fn set_filter(&self, text: String) {
        self.with(|v| v.set_filter(&text));
    }

    /// Rows `start..end` are on screen: those that stay there look up their size and thumbnail.
    pub fn set_visible(&self, start: u64, end: u64) {
        self.with(|v| v.set_visible(start as usize, end as usize));
    }

    /// Reads the folder again now, without waiting for a change.
    pub async fn reload(self: Arc<Self>) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            let Some(view) = self.view.lock().unwrap().take() else { return Ok(()) };
            let result = runtime().block_on(view.reload());
            *self.view.lock().unwrap() = Some(view);
            result.map_err(store_failed)
        })
        .await
    }

    /// Stops following the folder and cancels its lookups.
    pub fn close(&self) {
        self.view.lock().unwrap().take();
    }
}

/// A drop (or a picked folder) being planned: answer each question until it is ready, then
/// upload (`DropPlanner`).
#[derive(uniffi::Object)]
pub struct DropSession {
    planner: Mutex<Option<DropPlanner>>,
    plan: Mutex<Option<DropPlan>>,
}

/// What a drop needs next: a question, or nothing because it is ready or was stopped.
#[derive(Clone, Debug, uniffi::Record)]
pub struct DropStepInfo {
    /// "ask", "ready" or "stopped".
    pub state: String,
    pub title: Option<String>,
    pub message: Option<String>,
    /// The choices to offer, in order: "stop", "merge", "overwrite", "skip".
    pub choices: Vec<String>,
    pub apply_all_label: Option<String>,
    /// For "ready": how many files and folders it will add.
    pub files: u64,
    pub folders: u64,
}

fn conflict_name(c: DropConflict) -> String {
    match c {
        DropConflict::Stop => "stop",
        DropConflict::Merge => "merge",
        DropConflict::Overwrite => "overwrite",
        DropConflict::Skip => "skip",
    }
    .into()
}

fn conflict_of(name: &str) -> DropConflict {
    match name {
        "merge" => DropConflict::Merge,
        "overwrite" => DropConflict::Overwrite,
        "skip" => DropConflict::Skip,
        _ => DropConflict::Stop,
    }
}

/// The "Upload these archives?" question, when a selection holds big archives.
#[derive(Clone, Debug, uniffi::Record)]
pub struct ArchivePromptInfo {
    pub title: String,
    /// At most four, with their sizes when known.
    pub named: Vec<ArchiveNameInfo>,
    pub more: u64,
    pub message: String,
    pub skip_label: String,
    pub upload_label: String,
    pub dont_remind_label: String,
    /// The local paths left out when the answer is Skip.
    pub archive_paths: Vec<String>,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct ArchiveNameInfo {
    pub name: String,
    pub bytes: Option<i64>,
}

/// One file to upload: the name it gets and where it is on this device.
#[derive(Clone, Debug, uniffi::Record)]
pub struct LocalFileInfo {
    pub name: String,
    pub path: String,
}

/// One kept item on the Available offline screen.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct OfflineItemInfo {
    pub path: Vec<String>,
    pub name: String,
    pub is_dir: bool,
    pub files: u64,
    pub files_ready: u64,
    pub bytes: u64,
    pub complete: bool,
    /// The item is gone from the vault.
    pub missing: bool,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct OfflineSnapshotInfo {
    pub items: Vec<OfflineItemInfo>,
    pub refreshing: bool,
    pub files_done: u64,
    pub files_total: u64,
    pub bytes_on_device: u64,
    pub total_bytes: u64,
    pub last_error: Option<String>,
}

fn snapshot_info(s: &OfflineSnapshot) -> OfflineSnapshotInfo {
    OfflineSnapshotInfo {
        items: s
            .items
            .iter()
            .map(|i| {
                let stats = i.stats.clone().unwrap_or_default();
                OfflineItemInfo {
                    path: i.pin.path.clone(),
                    name: i.pin.name().to_string(),
                    is_dir: i.pin.kind == EntryKind::Dir,
                    files: stats.files,
                    files_ready: stats.files_ready,
                    bytes: stats.bytes,
                    complete: i.stats.as_ref().is_some_and(|s| s.is_complete()),
                    missing: stats.missing,
                }
            })
            .collect(),
        refreshing: s.refreshing,
        files_done: s.files_done,
        files_total: s.files_total,
        bytes_on_device: s.bytes_on_device,
        total_bytes: s.total_bytes,
        last_error: s.last_error.clone(),
    }
}

/// An item some commit deleted, as Lost & found lists it.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct DeletedItemInfo {
    pub key: String,
    pub name: String,
    pub is_dir: bool,
    pub size: Option<u64>,
    pub hash: String,
    /// Where it was, from the vault root.
    pub parent_path: Vec<String>,
    /// UTC ISO-8601.
    pub deleted_at: String,
}

fn deleted_info(d: &DeletedItem) -> DeletedItemInfo {
    DeletedItemInfo {
        key: d.key(),
        name: d.name().to_string(),
        is_dir: d.is_dir(),
        size: d.entry.size,
        hash: d.entry.hash.clone(),
        parent_path: d.parent_path.clone(),
        deleted_at: d.deleted_at.clone(),
    }
}

/// The Lost & found screen's list, read a page at a time from the deletions index.
#[derive(uniffi::Object)]
pub struct LostFoundHandle {
    list: Mutex<LostAndFoundList>,
    app: Arc<VaultApp>,
}

#[uniffi::export]
impl LostFoundHandle {
    pub fn items(&self) -> Vec<DeletedItemInfo> {
        self.list.lock().unwrap().items().iter().map(deleted_info).collect()
    }

    pub fn exhausted(&self) -> bool {
        self.list.lock().unwrap().exhausted()
    }

    pub async fn load_more(self: Arc<Self>) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            self.list.lock().unwrap().load_more().map_err(failed)
        })
        .await
    }

    /// Brings the items back where they were ("name (2)" when the name is taken). Returns the
    /// names they came back under.
    pub async fn restore(self: Arc<Self>, keys: Vec<String>) -> Result<Vec<String>, ApiError> {
        bunkerli_api::blocking(move || {
            let mut list = self.list.lock().unwrap();
            let chosen: Vec<DeletedItem> = list.items().iter().filter(|i| keys.contains(&i.key())).cloned().collect();
            list.restore(&self.app, &chosen).map_err(failed)
        })
        .await
    }

    /// Whether the server allows deleting items for good.
    pub fn can_purge(&self) -> bool {
        self.app.purger.allowed().unwrap_or(false)
    }

    /// Deletes the items for good, as one operation: they leave the list at once. Every version
    /// of them becomes "Permanently deleted".
    pub async fn purge(self: Arc<Self>, keys: Vec<String>) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            let mut list = self.list.lock().unwrap();
            let chosen: Vec<DeletedItem> = list.items().iter().filter(|i| keys.contains(&i.key())).cloned().collect();
            list.purge(&self.app, &chosen).map_err(failed)
        })
        .await
    }
}

/// One version of a file (`file_history_screen.dart`).
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct FileVersionInfo {
    pub ts: String,
    pub seq: u64,
    pub root_hash: String,
    /// "added", "removed" or "modified".
    pub kind: String,
    /// The content then; none for a removal.
    pub hash: Option<String>,
    pub size: Option<u64>,
    /// The file has been deleted for good: this version can't be opened or restored as content.
    pub purged: bool,
}

/// A group of identical files (Duplicates).
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct DuplicateFilesInfo {
    pub hash: String,
    pub size: i64,
    /// Each copy's path relative to `Files`.
    pub paths: Vec<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct DuplicateFilesPage {
    pub groups: Vec<DuplicateFilesInfo>,
    pub total: i64,
    pub has_more: bool,
    /// "N identical copies".
    pub summary: String,
}

/// The Duplicates screen's groups, kept live: `listener` hears each change.
#[derive(uniffi::Object)]
pub struct DuplicatesHandle {
    view: Arc<DuplicatesView>,
}

#[uniffi::export]
impl DuplicatesHandle {
    pub fn page(&self) -> DuplicateFilesPage {
        let p = self.view.page();
        DuplicateFilesPage {
            groups: p.groups.iter().map(|g| DuplicateFilesInfo { hash: g.hash.clone(), size: g.size, paths: g.paths.clone() }).collect(),
            total: p.total,
            has_more: p.has_more(),
            summary: p.summary(),
        }
    }

    pub async fn load_more(self: Arc<Self>) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            runtime().block_on(self.view.load_more()).map_err(store_failed)
        })
        .await
    }
}

/// Cancels a long call (a download for a preview, a Nextcloud sign-in) when the screen that asked
/// has gone.
#[derive(uniffi::Object)]
pub struct WorkTicket {
    pub(crate) cancel: Arc<bunkerli_app::jobs::CancelToken>,
    pub(crate) op: Arc<bunkerli_core::vault::Op>,
}

#[uniffi::export]
impl WorkTicket {
    #[uniffi::constructor]
    pub fn new() -> Arc<WorkTicket> {
        Arc::new(WorkTicket { cancel: bunkerli_app::jobs::CancelToken::new(), op: Arc::new(bunkerli_core::vault::Op::default()) })
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
        self.op.cancel();
    }

    /// Calls `listener` from the reading thread as the bytes of the call under way come in.
    pub fn watch(&self, listener: Arc<dyn TicketListener>) {
        self.op.on_progress(move |done, total| listener.progress(done, total));
    }
}

/// One version of a file two devices changed apart.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct FileConflictVersionInfo {
    pub hash: String,
    pub size: Option<u64>,
    pub modified: Option<i64>,
    /// The version the file shows now.
    pub shown: bool,
}

/// A file with unresolved versions: where it is inside the Files folder, and its versions, the
/// shown one first, then the others newest first.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct FileConflictInfo {
    pub path: Vec<String>,
    pub name: String,
    pub versions: Vec<FileConflictVersionInfo>,
}

impl FileConflictInfo {
    fn of(c: &FileConflict) -> FileConflictInfo {
        let e = &c.entry;
        let mut others: Vec<FileConflictVersionInfo> = e
            .conflicts
            .iter()
            .map(|v| FileConflictVersionInfo { hash: v.hash.clone(), size: v.size, modified: v.modified.map(|m| m as i64), shown: false })
            .collect();
        others.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| b.hash.cmp(&a.hash)));
        let shown = FileConflictVersionInfo { hash: e.hash.clone(), size: e.size, modified: e.modified.map(|m| m as i64), shown: true };
        FileConflictInfo { path: c.path.iter().skip(1).cloned().collect(), name: e.name.clone(), versions: std::iter::once(shown).chain(others).collect() }
    }
}

#[derive(uniffi::Object)]
pub struct KeepApp {
    pub(crate) core: Arc<VaultCore>,
    views: Arc<FolderViews>,
    pub(crate) offline: Arc<OfflineManager>,
    deleted: Arc<DeletedIndex>,
    _deleted_job: Arc<DeletedFilesJob>,
    count_watch: Mutex<Option<Subscription>>,
    conflicts_watch: Mutex<Option<Subscription>>,
    offline_watch: Mutex<Option<bunkerli_app::jobs::Listening>>,
    duplicates_open: Mutex<Option<Arc<DuplicatesView>>>,
    finder_watch: Mutex<Option<bunkerli_store::Subscription>>,
    finder_pins_watch: Mutex<Option<bunkerli_app::jobs::Listening>>,
    pub(crate) login_flow: Mutex<Option<bunkerli_keep::nextcloud::client::NextcloudLoginFlow>>,
    pub(crate) notes: std::sync::OnceLock<Arc<bunkerli_keep::notes::Notes>>,
}

impl KeepApp {
    fn build(session: VaultSession) -> Result<Arc<KeepApp>, ApiError> {
        Self::build_over(VaultCore::open(session, AppKind::Files)?)
    }

    fn build_over(core: Arc<VaultCore>) -> Result<Arc<KeepApp>, ApiError> {
        let vault = core.vault.clone();
        runtime().block_on(vault.register_file_projections()).map_err(store_failed)?;
        let views = FolderViews::new(vault.cx.clone(), vault.previews.clone(), FileViewSettings::new(core.device.clone()));
        let offline = OfflineManager::for_app(&vault, core.device.clone());
        let deleted = DeletedIndex::new(vault.session.clone());
        let deleted_job = DeletedFilesJob::register(&vault, deleted.clone(), core.device.clone());
        Ok(Arc::new(KeepApp {
            core,
            views,
            offline,
            deleted,
            _deleted_job: deleted_job,
            count_watch: Mutex::new(None),
            conflicts_watch: Mutex::new(None),
            offline_watch: Mutex::new(None),
            duplicates_open: Mutex::new(None),
            finder_watch: Mutex::new(None),
            finder_pins_watch: Mutex::new(None),
            login_flow: Mutex::new(None),
            notes: std::sync::OnceLock::new(),
        }))
    }

    pub(crate) fn vault(&self) -> &Arc<VaultApp> {
        &self.core.vault
    }

    fn listing(&self, parent: &[String], names: &[String]) -> Result<Vec<BrowserItem>, ApiError> {
        let items = runtime().block_on(self.vault().listing_for(parent)).map_err(store_failed)?;
        Ok(items.into_iter().filter(|i| names.contains(&i.name)).collect())
    }
}

impl Drop for KeepApp {
    fn drop(&mut self) {
        self.offline.dispose();
    }
}

#[uniffi::export]
impl KeepApp {
    /// Signs in (slow: the password is stretched with Argon2) and opens the vault.
    #[uniffi::constructor]
    pub async fn sign_in(server_url: String, username: String, password: String, data_dir: String) -> Result<Arc<KeepApp>, ApiError> {
        bunkerli_api::blocking(move || {
            Self::build(sign_in_session(&server_url, &username, &password, &data_dir)?)
        })
        .await
    }

    #[uniffi::constructor]
    pub async fn register(server_url: String, username: String, password: String, invite_code: Option<String>, data_dir: String) -> Result<Arc<KeepApp>, ApiError> {
        bunkerli_api::blocking(move || {
            Self::build(register_session(&server_url, &username, &password, invite_code.as_deref(), &data_dir)?)
        })
        .await
    }

    #[uniffi::constructor]
    pub async fn recover(server_url: String, username: String, phrase: String, new_password: String, data_dir: String) -> Result<Arc<KeepApp>, ApiError> {
        bunkerli_api::blocking(move || {
            Self::build(recover_session(&server_url, &username, &phrase, &new_password, &data_dir)?)
        })
        .await
    }

    #[uniffi::constructor]
    pub async fn resume(credentials: Credentials, data_dir: String) -> Result<Arc<KeepApp>, ApiError> {
        bunkerli_api::blocking(move || {
            Self::build(resume_session(&credentials, &data_dir)?)
        })
        .await
    }

    /// Opens a mirror with its storage details and the recovery phrase, without an account or the
    /// server: a window as [open_mirror](Self::open_mirror) makes, empty until
    /// `core().show_newest_mirror()`. `core().delete_signed_out()` deletes what it kept.
    #[uniffi::constructor]
    pub async fn open_mirror_with_phrase(destination: bunkerli_api::MirrorDestinationInfo, phrase: String, data_dir: String) -> Result<Arc<KeepApp>, ApiError> {
        bunkerli_api::blocking(move || Self::build_over(VaultCore::open_mirror_with_phrase(&destination, &phrase, &data_dir, AppKind::Files)?)).await
    }

    /// What both apps share: settings, sync, history, mirrors, links, imports.
    pub fn core(&self) -> Arc<VaultCore> {
        self.core.clone()
    }

    /// A window onto mirror `slot`: the Files folder as the mirror holds it, read-only, read only
    /// from the mirror, in a store of its own. Empty until `core().show_newest_mirror()`. Slow:
    /// call off the main thread.
    pub async fn open_mirror(self: Arc<Self>, slot: String) -> Result<Arc<KeepApp>, ApiError> {
        bunkerli_api::blocking(move || {
            let (browse, vault) = self.core.open_browse(&slot)?;
            Self::build_over(VaultCore::around(vault, AppKind::Files, Some(browse))?)
        })
        .await
    }

    /// What reading these items of `parent` would cost in a window onto a mirror (nothing
    /// anywhere else). A folder counts a manifest per item in it and a chunk per MiB.
    pub async fn mirror_cost_of_items(self: Arc<Self>, parent: Vec<String>, names: Vec<String>) -> Result<bunkerli_api::MirrorCostInfo, ApiError> {
        bunkerli_api::blocking(move || {
            if !self.core.is_mirror() {
                return Ok(bunkerli_api::MirrorCostInfo { requests: 0, bytes: 0, needs_asking: false });
            }
            let items = self.listing(&parent, &names)?;
            let files: Vec<(String, u64)> = items.iter().filter(|i| !i.is_dir).filter_map(|i| Some((i.hash.clone()?, i.size_bytes.unwrap_or(0).max(0) as u64))).collect();
            let mut cost = self.core.mirror_cost_of_files(&files);
            for dir in items.iter().filter(|i| i.is_dir) {
                let size = dir.size_bytes.unwrap_or(0).max(0) as u64;
                cost.requests += dir.child_count.unwrap_or(0).max(0) as u64 + size.div_ceil(bunkerli_crypto::chunker::MIN_CHUNK as u64);
                cost.bytes += size;
            }
            cost.needs_asking = bunkerli_core::mirror::read::MirrorCost { requests: cost.requests, bytes: cost.bytes }.needs_asking();
            Ok(cost)
        })
        .await
    }

    /// The vault folder Keep shows: `["Files"]`.
    pub fn root(&self) -> Vec<String> {
        vec![FILES_FOLDER.to_string()]
    }

    /// Follows the server's head now (a network round trip).
    pub async fn refresh(self: Arc<Self>) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            self.vault().sync_now().map_err(failed)
        })
        .await
    }

    // --- folders --------------------------------------------------------------------------------

    /// Opens the folder at `path` (from the vault root): its rows are read from the device at once
    /// and kept up to date; `listener` hears every change.
    pub async fn open_folder(self: Arc<Self>, path: Vec<String>, listener: Arc<dyn LibraryListener>) -> Result<Arc<FolderHandle>, ApiError> {
        bunkerli_api::blocking(move || {
            let views = self.views.clone();
            let view = runtime().block_on(async move { views.open(path, move || listener.changed()).await }).map_err(store_failed)?;
            Ok(Arc::new(FolderHandle { view: Mutex::new(Some(view)), offline: self.offline.clone(), purged: self.vault().purger.purged.clone() }))
        })
        .await
    }

    pub fn view_options(&self) -> FileViewOptionsInfo {
        options_info(&self.views.settings().options())
    }

    /// Changes how every folder is sorted and shown; open folders re-sort at once.
    pub async fn set_view_options(self: Arc<Self>, options: FileViewOptionsInfo) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            self.views.settings().set(options_of(&options)).map_err(|e| message(&e.to_string()))
        })
        .await
    }

    // --- changing things ----------------------------------------------------------------------

    pub async fn create_folder(self: Arc<Self>, parent: Vec<String>, name: String) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            self.vault().create_folder(&parent, &name).map_err(failed)
        })
        .await
    }

    pub async fn rename(self: Arc<Self>, parent: Vec<String>, old_name: String, new_name: String) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            self.vault().rename(&parent, &old_name, &new_name).map_err(failed)
        })
        .await
    }

    /// Deletes the items (they stay in History and Lost & found), as one change. Returns a token
    /// for `VaultCore::undo_change`, none when one of them was still uploading.
    pub async fn delete_items(self: Arc<Self>, groups: Vec<ItemsIn>) -> Result<Option<String>, ApiError> {
        bunkerli_api::blocking(move || {
            let groups: Vec<(Vec<String>, Vec<String>)> = groups.into_iter().map(|g| (g.parent, g.names)).collect();
            self.vault().delete_with_undo(&groups).map_err(failed)
        })
        .await
    }

    /// Moves the items into `destination` ("name (2)" when the name is taken), as one change.
    pub async fn move_items(self: Arc<Self>, groups: Vec<ItemsIn>, destination: Vec<String>) -> Result<MovedItems, ApiError> {
        bunkerli_api::blocking(move || {
            let groups = groups.into_iter().map(|g| Ok((g.parent.clone(), self.listing(&g.parent, &g.names)?))).collect::<Result<Vec<_>, ApiError>>()?;
            let (count, undo) = runtime().block_on(self.vault().move_with_undo(&groups, &destination)).map_err(failed)?;
            Ok(MovedItems { count: count as u64, undo })
        })
        .await
    }

    /// Puts a failed change back to work.
    pub async fn retry_change(self: Arc<Self>, op_id: String) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            self.vault().queue.retry(&op_id).map_err(store_failed)?;
            self.vault().sync.kick();
            Ok(())
        })
        .await
    }

    /// Undoes a failed change on this device.
    pub async fn discard_change(self: Arc<Self>, op_id: String) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            runtime().block_on(self.vault().ops.discard(&op_id)).map_err(store_failed)
        })
        .await
    }

    // --- uploads --------------------------------------------------------------------------------

    /// The archives question for these files, if any of them needs asking about (and the device
    /// still asks).
    pub async fn archive_prompt(self: Arc<Self>, files: Vec<LocalFileInfo>) -> Option<ArchivePromptInfo> {
        bunkerli_api::blocking(move || {
            let pairs: Vec<(String, String)> = files.into_iter().map(|f| (f.name, f.path)).collect();
            let archives = archives_among(&pairs);
            let prompt = archive_prompt(&archives, self.core.device.value().warn_about_archives)?;
            Some(ArchivePromptInfo {
                title: prompt.title,
                named: prompt.named.iter().map(|a| ArchiveNameInfo { name: a.name.clone(), bytes: a.bytes }).collect(),
                more: prompt.more as u64,
                message: prompt.message,
                skip_label: prompt.skip_label,
                upload_label: prompt.upload_label,
                dont_remind_label: prompt.dont_remind_label,
                archive_paths: archives_left_out(&archives, false),
            })
        })
        .await
    }

    /// Stops asking about archives on this device (the tick in the archives question).
    pub async fn stop_asking_about_archives(self: Arc<Self>) {
        bunkerli_api::blocking(move || {
            let _ = self.core.device.update(|s| bunkerli_app::settings::LocalDeviceSettings { warn_about_archives: false, ..s.clone() });
        })
        .await
    }

    /// Uploads picked or shared files into `parent` as one version. Returns the names that could
    /// not be read.
    pub async fn upload_files(self: Arc<Self>, parent: Vec<String>, files: Vec<LocalFileInfo>) -> Result<Vec<String>, ApiError> {
        bunkerli_api::blocking(move || {
            let pairs: Vec<(String, String)> = files.into_iter().map(|f| (f.name, f.path)).collect();
            Ok(runtime().block_on(self.vault().upload_files(&parent, &pairs)).map_err(failed)?.failed)
        })
        .await
    }

    /// [upload_files](Self::upload_files) of copies made for it (what the share extension staged):
    /// each is deleted once the core has its own copy.
    pub async fn upload_staged_files(self: Arc<Self>, parent: Vec<String>, files: Vec<LocalFileInfo>) -> Result<Vec<String>, ApiError> {
        bunkerli_api::blocking(move || {
            let pairs: Vec<(String, String)> = files.into_iter().map(|f| (f.name, f.path)).collect();
            Ok(runtime().block_on(self.vault().upload_staged_files(&parent, &pairs)).map_err(failed)?.failed)
        })
        .await
    }

    /// Starts planning a drop of `files` (name, local path) and `folders` (local paths) into
    /// `parent`; ask `next` until it is ready.
    pub fn plan_drop(&self, parent: Vec<String>, files: Vec<LocalFileInfo>, folders: Vec<String>) -> Arc<DropSession> {
        let pairs: Vec<(String, String)> = files.into_iter().map(|f| (f.name, f.path)).collect();
        Arc::new(DropSession { planner: Mutex::new(Some(DropPlanner::new(parent, pairs, folders))), plan: Mutex::new(None) })
    }

    /// The drop's next step, given the answer to the last question (a choice and "for all").
    pub async fn drop_next(self: Arc<Self>, session: Arc<DropSession>, choice: Option<String>, apply_all: bool) -> Result<DropStepInfo, ApiError> {
        bunkerli_api::blocking(move || {
            let answer = choice.map(|c| (conflict_of(&c), apply_all));
            let vault = self.vault().clone();
            let mut planner = session.planner.lock().unwrap().take().ok_or_else(|| message("the drop is being planned"))?;
            let step = runtime().block_on(planner.next(vault.as_ref(), answer));
            *session.planner.lock().unwrap() = Some(planner);
            let step = step.map_err(failed)?;
            Ok(match step {
                DropStep::Ask(q) => DropStepInfo {
                    state: "ask".into(),
                    title: Some(q.title()),
                    message: Some(q.message()),
                    choices: q.choices().into_iter().map(conflict_name).collect(),
                    apply_all_label: Some(q.apply_all_label().into()),
                    files: 0,
                    folders: 0,
                },
                DropStep::Stopped => DropStepInfo { state: "stopped".into(), title: None, message: None, choices: Vec::new(), apply_all_label: None, files: 0, folders: 0 },
                DropStep::Ready(plan) => {
                    let (files, folders) = (plan.files.len() as u64, plan.folders.len() as u64);
                    *session.plan.lock().unwrap() = Some(plan);
                    DropStepInfo { state: "ready".into(), title: None, message: None, choices: Vec::new(), apply_all_label: None, files, folders }
                }
            })
        })
        .await
    }

    /// The local files of a ready drop, for the archives question.
    pub async fn drop_files(self: Arc<Self>, session: Arc<DropSession>) -> Vec<LocalFileInfo> {
        bunkerli_api::blocking(move || {
            session.plan.lock().unwrap().as_ref().map(|p| p.sources().into_iter().map(|(name, path)| LocalFileInfo { name, path }).collect()).unwrap_or_default()
        })
        .await
    }

    /// Uploads a ready drop as one version, leaving out `skip` (local paths). Returns the names
    /// that could not be read.
    pub async fn upload_drop(self: Arc<Self>, session: Arc<DropSession>, skip: Vec<String>) -> Result<Vec<String>, ApiError> {
        bunkerli_api::blocking(move || {
            let Some(mut plan) = session.plan.lock().unwrap().take() else { return Err(message("the drop is not ready")) };
            plan.leave_out(&skip);
            Ok(runtime().block_on(self.vault().upload_plan(&plan)).map_err(failed)?.failed)
        })
        .await
    }

    // --- files ----------------------------------------------------------------------------------

    /// The decrypted file, downloaded to the preview cache (slow for a big file; `ticket` stops it).
    pub async fn prepare_file(self: Arc<Self>, hash: String, name: String, ticket: Arc<WorkTicket>) -> Result<String, ApiError> {
        bunkerli_api::blocking(move || {
            let options = bunkerli_app::previews::PrepareOptions { cancel: Some(ticket.op.clone()), ..Default::default() };
            self.vault().previews.prepare_preview(&hash, &name, &options).map(|p| p.to_string_lossy().into_owned()).map_err(failed)
        })
        .await
    }

    /// Saves the file as `name` in this vault's downloads folder and returns where.
    pub async fn download_file(self: Arc<Self>, hash: String, name: String, ticket: Arc<WorkTicket>) -> Result<String, ApiError> {
        bunkerli_api::blocking(move || {
            let dir = self.vault().session.dir.join("downloads");
            std::fs::create_dir_all(&dir).map_err(|e| message(&e.to_string()))?;
            let target = dir.join(&name);
            let _ = std::fs::remove_file(&target);
            self.vault().session.engine().read_file_to(&hash, &target, &ticket.op).map_err(failed)?;
            Ok(target.to_string_lossy().into_owned())
        })
        .await
    }

    /// How much of `hash` a running download has fetched, 0 to 1.
    pub fn file_progress(&self, hash: String, name: String) -> Option<f64> {
        self.vault().previews.progress(&hash, &name)
    }

    /// Whether the file is in the preview cache already (no download dialog needed).
    pub fn file_is_here(&self, hash: String, name: String) -> bool {
        let previews = &self.vault().previews;
        previews.preview_cached(&previews.preview_path_for(&hash, &name, false))
    }

    /// "1,234 files": every file in the vault's Files folder, `.thumbs` and clutter left out.
    pub fn file_count_label(&self) -> Result<String, ApiError> {
        Ok(file_count_label(file_count(&self.vault().store).map_err(store_failed)?))
    }

    /// Calls `listener` whenever the file count may have changed.
    pub fn watch_file_count(&self, listener: Arc<dyn LibraryListener>) {
        *self.count_watch.lock().unwrap() = Some(watch_file_count(&self.vault().store, move || listener.changed()));
    }

    /// Calls `listener` whenever what Finder shows may have changed (the local head, or the state
    /// of a change in the Files folder), so the app can ask the system to look while the File
    /// Provider extension is not running.
    pub fn watch_finder(&self, listener: Arc<dyn bunkerli_api::ChangeListener>) {
        let deps = vec![bunkerli_store::Dep::Head { root: "vault".into() }, bunkerli_store::Dep::Status { root: "vault".into(), path: vec![FILES_FOLDER.into()] }];
        let on_pins = listener.clone();
        *self.finder_watch.lock().unwrap() = Some(self.vault().store.subscribe(deps, move || listener.changed()));
        let offline = Arc::downgrade(&self.offline);
        let paths = |m: &OfflineManager| m.pins().into_iter().map(|p| p.path).collect::<Vec<_>>();
        let seen = Mutex::new(paths(&self.offline));
        *self.finder_pins_watch.lock().unwrap() = Some(self.offline.subscribe(move |_| {
            let Some(offline) = offline.upgrade() else { return };
            let now = paths(&offline);
            let mut seen = seen.lock().unwrap();
            if *seen != now {
                *seen = now;
                on_pins.changed();
            }
        }));
    }

    pub fn unwatch_finder(&self) {
        self.finder_watch.lock().unwrap().take();
        self.finder_pins_watch.lock().unwrap().take();
    }

    pub fn unwatch_file_count(&self) {
        self.count_watch.lock().unwrap().take();
    }

    // --- conflicting edits ----------------------------------------------------------------------

    /// Every file two devices changed apart that still has unresolved versions.
    pub async fn file_conflicts(self: Arc<Self>) -> Result<Vec<FileConflictInfo>, ApiError> {
        bunkerli_api::blocking(move || {
            Ok(file_conflicts(&self.vault().store).map_err(store_failed)?.iter().map(FileConflictInfo::of).collect())
        })
        .await
    }

    /// Calls `listener` whenever [Self::file_conflicts] may have changed.
    pub fn watch_file_conflicts(&self, listener: Arc<dyn LibraryListener>) {
        *self.conflicts_watch.lock().unwrap() = Some(watch_file_conflicts(&self.vault().store, move || listener.changed()));
    }

    pub fn unwatch_file_conflicts(&self) {
        self.conflicts_watch.lock().unwrap().take();
    }

    /// Keeps version `keep` (a hash) of the file at `path` (inside the Files folder), or every
    /// version as its own file when `keep` is none. `seen` is the versions' hashes as shown; if
    /// the file has others now, nothing is done and the call fails.
    pub async fn resolve_file_conflict(self: Arc<Self>, path: Vec<String>, keep: Option<String>, seen: Vec<String>) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            let full: Vec<String> = std::iter::once(FILES_FOLDER.to_string()).chain(path).collect();
            let listed = file_conflicts(&self.vault().store).map_err(store_failed)?;
            let Some(conflict) = listed.into_iter().find(|c| c.path == full) else { return Err(message("the file has no unresolved versions")) };
            let mut now = FileConflictInfo::of(&conflict).versions.into_iter().map(|v| v.hash).collect::<Vec<_>>();
            let mut seen = seen;
            now.sort();
            seen.sort();
            if now != seen {
                return Err(message("the file's versions changed since they were shown"));
            }
            resolve(self.vault(), &conflict, keep).map_err(store_failed)
        })
        .await
    }

    // --- available offline ----------------------------------------------------------------------

    /// Keeps the items (by name in `parent`) on this device, folders with everything inside.
    pub async fn pin(self: Arc<Self>, groups: Vec<ItemsIn>) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            let mut pins = Vec::new();
            for g in groups {
                for i in self.listing(&g.parent, &g.names)? {
                    pins.push(OfflinePin { path: g.parent.iter().cloned().chain(std::iter::once(i.name.clone())).collect(), kind: if i.is_dir { EntryKind::Dir } else { EntryKind::File }, id: i.id });
                }
            }
            self.offline.pin(pins);
            Ok(())
        })
        .await
    }

    /// Stops keeping the items at `paths` (from the vault root); their space is freed.
    pub async fn unpin(self: Arc<Self>, paths: Vec<Vec<String>>) {
        bunkerli_api::blocking(move || {
            self.offline.unpin(&paths);
        })
        .await
    }

    pub fn offline_snapshot(&self) -> OfflineSnapshotInfo {
        snapshot_info(&self.offline.snapshot())
    }

    /// Calls `listener` whenever what is kept, or its progress, changes.
    pub fn watch_offline(&self, listener: Arc<dyn LibraryListener>) {
        *self.offline_watch.lock().unwrap() = Some(self.offline.subscribe(move |_| listener.changed()));
    }

    pub fn unwatch_offline(&self) {
        self.offline_watch.lock().unwrap().take();
    }

    /// Fetches what kept items lack now (when the network allows).
    pub async fn offline_refresh(self: Arc<Self>) {
        bunkerli_api::blocking(move || {
            self.offline.request_refresh(std::time::Duration::ZERO);
        })
        .await
    }

    // --- lost & found ---------------------------------------------------------------------------

    /// Brings the deletions index up to date with the commit log (slow the first time).
    pub async fn lost_found_catch_up(self: Arc<Self>) -> bool {
        bunkerli_api::blocking(move || {
            self.deleted.catch_up(&|| true)
        })
        .await
    }

    /// How far a running catch-up has got; None when none runs.
    /// How much of the vault's history the deleted-items index covers (none until it is built).
    pub fn lost_found_coverage(&self) -> Option<bunkerli_api::IndexProgress> {
        self.deleted.coverage().map(|c| bunkerli_api::IndexProgress { done: c.covered, total: c.total })
    }

    pub fn lost_found_progress(&self) -> Option<bunkerli_api::IndexProgress> {
        self.deleted.progress().map(|p| bunkerli_api::IndexProgress { done: p.covered, total: p.total })
    }

    /// The Lost & found list: shown from the device's cache when the head has not moved, else
    /// read again from the index.
    pub async fn open_lost_found(self: Arc<Self>) -> Result<Arc<LostFoundHandle>, ApiError> {
        bunkerli_api::blocking(move || {
            let service = LostAndFound::new(self.deleted.clone(), vec![FILES_FOLDER.to_string()]).with_purged(self.vault().purger.purged.clone());
            let list = LostAndFoundList::open(service).map_err(failed)?;
            Ok(Arc::new(LostFoundHandle { list: Mutex::new(list), app: self.vault().clone() }))
        })
        .await
    }

    // --- a file's versions ----------------------------------------------------------------------

    /// Every version of the file at `path`, newest first.
    pub async fn file_versions(self: Arc<Self>, path: Vec<String>, ticket: Arc<WorkTicket>) -> Result<Vec<FileVersionInfo>, ApiError> {
        bunkerli_api::blocking(move || {
            let versions = file_versions::file_history(&self.vault().session, &[FILES_FOLDER.to_string()], &path, Some(&ticket.cancel)).map_err(failed)?;
            Ok(versions
                .iter()
                .map(|v| FileVersionInfo {
                    ts: v.commit.ts.clone(),
                    seq: v.commit.seq,
                    root_hash: v.commit.root_hash.clone(),
                    kind: bunkerli_app::history::change_kind_name(v.change.kind).into(),
                    hash: v.change.new.as_ref().map(|e| e.hash.clone()),
                    size: v.size,
                    purged: v.change.new.as_ref().or(v.change.old.as_ref()).is_some_and(|e| self.vault().purger.purged.is_tombstone(e)),
                })
                .collect())
        })
        .await
    }

    /// Puts the file at `path` back to the version made in commit `seq`.
    pub async fn restore_file_version(self: Arc<Self>, path: Vec<String>, seq: u64) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            let versions = file_versions::file_history(&self.vault().session, &[FILES_FOLDER.to_string()], &path, None).map_err(failed)?;
            let version = versions.iter().find(|v| v.commit.seq == seq && v.change.new.is_some()).ok_or_else(|| message("that version is not in the file's history"))?;
            file_versions::restore(self.vault(), &path, version).map_err(failed)
        })
        .await
    }

    // --- duplicates -----------------------------------------------------------------------------

    /// The groups of identical files, kept live while the handle is held.
    pub async fn open_duplicates(self: Arc<Self>, listener: Arc<dyn LibraryListener>) -> Result<Arc<DuplicatesHandle>, ApiError> {
        bunkerli_api::blocking(move || {
            let cx = self.vault().cx.clone();
            let view = runtime().block_on(DuplicatesView::open(cx, move || listener.changed())).map_err(store_failed)?;
            *self.duplicates_open.lock().unwrap() = Some(view.clone());
            Ok(Arc::new(DuplicatesHandle { view }))
        })
        .await
    }

    /// Deletes one copy (the normal delete: it stays in History and Lost & found).
    pub fn delete_duplicate(&self, path: Vec<String>) -> Result<(), ApiError> {
        self.vault().delete_duplicate(&path).map_err(failed)
    }
}
