//! Backs up the photos and videos of this device's own library (the camera roll) into the vault's
//! main Photos library (`device_photo_sync.dart`, `device_backup_job.dart`). The host reads the
//! library (PhotoKit) through [DevicePhotoLibrary] and tells the controller when it changed; the
//! backup job, behind the vault's scheduler, makes a pass over what changed since the cursor.
//!
//! A pass holds one upload batch: each photo is queued into it as a pending entry as soon as it is
//! staged (the grid shows it at once) and the pass is one commit when the batch is closed. If the
//! app dies first, the open batch is committed when the vault next opens. The cursor (the capture
//! time before which everything is done or skipped) is saved as photos complete, so a stopped pass
//! picks up close to where it left off; the item id derived from the asset's identifier is what
//! keeps a photo from being imported twice. A photo whose copy was deleted from Photos (on any
//! device) is not backed up again: each pass first brings the vault's deleted-items index up to
//! date and treats the ids it lists as already done.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

use bunkerli_core::vault::{Op, random_id};
use bunkerli_store::{Error, Result};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};

use super::capture_time::{CaptureInputs, DateSource, resolve_capture_time};
use super::device_overlay::DeviceOverlay;
use super::duplicate_check::{DuplicateChecker, DuplicateVerdict, PhotoMetadata, describe_conflict, discover_libraries};
use super::importer::{FaceImportHook, SemanticImportHook};
use super::model::*;
use super::record::*;
use super::xmp::{SidecarData, build_xmp};
use super::{flag, is_valid_coordinate};
use bunkerli_app::files::IndexEdits;
use bunkerli_app::jobs::gate::{AllGates, CatchUp, JobGate, PowerPolicy, SettingGate};
use bunkerli_app::lost_found::DeletedIndex;
use bunkerli_app::jobs::{ActivityProgress, BoxFuture, Callback, Heads, Job, JobPriority, JobRun, JobState, Listeners, Listening, ProgressFn, WorkUnit};
use bunkerli_app::settings::{LocalDeviceSettings, LocalVaultSettings, SettingsFile};
use bunkerli_app::thumbnailer::{PLACEHOLDER_THUMBNAIL, render_thumbnail};
use bunkerli_app::uploads::{UploadOptions, UploadRequest};
use bunkerli_app::vault::VaultApp;

pub const BACKUP_JOB: &str = "backup";
const UNIT: &str = "device";
const MAX_CONFLICTS: usize = 200;
/// How much the backed-up photos still on the device must come to before deleting them is offered.
pub const CLEAN_UP_MINIMUM_BYTES: i64 = 100_000_000;
const CLEAN_UP_INTERVAL_MS: i64 = 24 * 3600 * 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceAuthStatus {
    Authorized,
    Limited,
    Denied,
    NotDetermined,
    Unavailable,
}

impl DeviceAuthStatus {
    fn usable(self) -> bool {
        matches!(self, DeviceAuthStatus::Authorized | DeviceAuthStatus::Limited)
    }
}

/// One photo or video of the device's library. `id` is `PHAsset.localIdentifier`: stable across
/// launches on this device, not across devices or a library restore.
#[derive(Clone, Debug)]
pub struct DeviceAsset {
    pub id: String,
    pub file_name: String,
    pub created_seconds: f64,
    pub is_video: bool,
    pub is_live_photo: bool,
    pub favorite: bool,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub duration_seconds: Option<f64>,
    pub hidden: bool,
    /// The name of the edited version Photos keeps beside the original, if there is one.
    pub edited_file_name: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceResource {
    Original,
    LiveClip,
    Edited,
}

/// An album of the device's library.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceAlbum {
    pub id: String,
    pub title: String,
}

/// The device's own photo library, as the host reads it. Called from background threads.
pub trait DevicePhotoLibrary: Send + Sync {
    /// Whether the app may read the library; with `ask`, shows the system prompt first if it has
    /// not been answered yet.
    fn authorization(&self, _ask: bool) -> DeviceAuthStatus {
        DeviceAuthStatus::Authorized
    }
    /// The albums the person made.
    fn albums(&self) -> Vec<DeviceAlbum> {
        Vec::new()
    }
    /// What the person calls this device ("Alex's iPhone"), for the history.
    fn device_name(&self) -> Option<String> {
        None
    }
    /// The ids of the assets in album `id`.
    fn album_asset_ids(&self, _id: &str) -> Vec<String> {
        Vec::new()
    }
    /// Everything created on or after `cursor_seconds` (all of it for none), oldest first.
    fn changes_since(&self, cursor_seconds: Option<f64>) -> Vec<DeviceAsset>;
    /// Every photo and video, oldest first; with `include_hidden` the Hidden album's too.
    fn all_assets(&self, include_hidden: bool) -> Vec<DeviceAsset>;
    /// Writes the asset's `resource` to `destination`. False on failure, or when there is no
    /// such resource (a photo that is not live has no clip).
    fn materialize(&self, id: &str, destination: &str, resource: DeviceResource) -> bool;
    /// Writes a small JPEG of the asset to `destination`, from what is on the device (never
    /// downloads). False when there is none.
    fn thumbnail(&self, _id: &str, _destination: &str) -> bool {
        false
    }
}

/// The library the host hands over once it is ready; until then nothing is read.
#[derive(Default)]
pub struct DeviceLibrarySlot(Mutex<Option<Arc<dyn DevicePhotoLibrary>>>);

impl DeviceLibrarySlot {
    pub fn set(&self, library: Arc<dyn DevicePhotoLibrary>) {
        *self.0.lock().unwrap() = Some(library);
    }

    pub fn get(&self) -> Option<Arc<dyn DevicePhotoLibrary>> {
        self.0.lock().unwrap().clone()
    }
}

/// The 128-bit item id a backed-up photo gets, derived from its `localIdentifier`: the same asset
/// always yields the same id, so a rescan never imports it twice. Stable only on this device.
pub fn item_id_from_local_identifier(local_identifier: &str) -> String {
    hex::encode(Sha1::digest(local_identifier.as_bytes()))[..32].to_string()
}

/// A random 8-hex-character id made once per install (`DeviceId`), kept beside the vaults.
pub fn install_id(root: &Path) -> String {
    let path = root.join("device_id.txt");
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let existing = existing.trim();
        if existing.len() == 8 {
            return existing.to_string();
        }
    }
    let fresh = random_id()[..8].to_string();
    let _ = std::fs::create_dir_all(root);
    let _ = std::fs::write(&path, &fresh);
    fresh
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceBackupStatus {
    Off,
    NeedsPermission,
    Waiting,
    Watching,
    Syncing,
}

/// A device photo that was not backed up because the vault already holds the same bytes with
/// different metadata. Kept until dismissed, since the backup does not try it again.
#[derive(Clone, Debug, PartialEq)]
pub struct BackupConflict {
    pub asset_id: String,
    pub message: String,
    pub at_ms: i64,
}

impl BackupConflict {
    fn from_json(v: &Value) -> Option<BackupConflict> {
        Some(BackupConflict { asset_id: v.get("assetId")?.as_str()?.into(), message: v.get("message")?.as_str()?.into(), at_ms: v.get("at")?.as_i64()? })
    }

    fn to_json(&self) -> Value {
        json!({ "assetId": self.asset_id, "message": self.message, "at": self.at_ms })
    }
}

#[derive(Default)]
struct State {
    auth: Option<DeviceAuthStatus>,
    found: usize,
    imported: usize,
    skipped: usize,
    failed: usize,
    error: Option<String>,
    conflicts: Vec<BackupConflict>,
    cursor: Option<f64>,
    failed_floor: Option<f64>,
    dirty: bool,
    /// Assets a pass decided not to upload (the vault holds them already, or they clash), which
    /// the timeline must not keep showing as waiting.
    settled: HashSet<String>,
    watching: bool,
    clean_up_assets: Vec<String>,
    clean_up_bytes: i64,
}

/// How far a pass has got and what it left, for the screens.
#[derive(Clone, Debug)]
pub struct DeviceBackupSnapshot {
    pub enabled: bool,
    pub ask_to_clean_up: bool,
    pub auth: DeviceAuthStatus,
    pub status: DeviceBackupStatus,
    pub waiting_reason: Option<String>,
    pub found: usize,
    pub imported: usize,
    pub skipped: usize,
    pub failed: usize,
    pub error: Option<String>,
    pub conflicts: Vec<BackupConflict>,
}

pub struct DeviceBackupController {
    app: Arc<VaultApp>,
    local: Arc<SettingsFile<LocalVaultSettings>>,
    device: Arc<SettingsFile<LocalDeviceSettings>>,
    pub library: Arc<DeviceLibrarySlot>,
    pub overlay: Arc<DeviceOverlay>,
    /// Whether backed-up photos may be offered for deletion from this device (the phones'
    /// clean-up); off elsewhere.
    pub offers_clean_up: AtomicBool,
    refreshing: AtomicBool,
    refresh_again: AtomicBool,
    faces: Option<Arc<dyn FaceImportHook>>,
    semantic: Option<Arc<dyn SemanticImportHook>>,
    state: Mutex<State>,
    enabled_gate: Arc<SettingGate>,
    access_gate: Arc<SettingGate>,
    listeners: Arc<Listeners>,
    install_id: String,
    deleted: Arc<DeletedIndex>,
    deleted_ids: Mutex<DeletedIds>,
    initialized: AtomicBool,
    disposed: AtomicBool,
    _watching: Mutex<Vec<Listening>>,
}

/// The ids of files the deleted-items index lists as removed from Photos, read up to `root`;
/// `top` is the newest record read, so a later read only adds what was indexed since.
#[derive(Default)]
struct DeletedIds {
    root: Option<String>,
    top: Option<String>,
    ids: HashSet<String>,
}

struct Prepared {
    uploads: Vec<UploadRequest>,
    item_ids: Vec<(String, String)>,
    record_op: Option<Value>,
    duplicate_op: Option<Value>,
    semantic_op: Option<Value>,
    faces_op: Option<Value>,
    verdict: Option<DuplicateVerdict>,
}

impl DeviceBackupController {
    /// Registers the backup job with the vault's scheduler (before it is started).
    pub fn new(
        app: Arc<VaultApp>,
        local: Arc<SettingsFile<LocalVaultSettings>>,
        device: Arc<SettingsFile<LocalDeviceSettings>>,
        faces: Option<Arc<dyn FaceImportHook>>,
        semantic: Option<Arc<dyn SemanticImportHook>>,
    ) -> Arc<DeviceBackupController> {
        Arc::new_cyclic(|me: &Weak<DeviceBackupController>| {
            let enabled_of = local.clone();
            let enabled_gate = SettingGate::new(Arc::new(move || enabled_of.value().device_backup));
            let access_of = me.clone();
            let access_gate = SettingGate::with_reason(Arc::new(move || access_of.upgrade().is_some_and(|c| c.auth().usable())), "Waiting on Photos access");
            let gate: Arc<dyn JobGate> = Arc::new(AllGates(vec![enabled_gate.clone(), access_gate.clone(), app.sync.caught_up.clone(), app.storage_gate.clone()]));
            app.jobs.register(Arc::new(DeviceBackupJob { controller: me.clone(), gate }));
            let listeners = Listeners::new();
            let relay = listeners.clone();
            let status = app.jobs.listen(Arc::new(move || relay.notify()));
            let install_id = install_id(&app.session.root);
            let deleted = DeletedIndex::new(app.session.clone());
            DeviceBackupController {
                app,
                local,
                device,
                library: Arc::new(DeviceLibrarySlot::default()),
                overlay: DeviceOverlay::new(),
                offers_clean_up: AtomicBool::new(cfg!(any(target_os = "ios", target_os = "android"))),
                refreshing: AtomicBool::new(false),
                refresh_again: AtomicBool::new(false),
                faces,
                semantic,
                state: Mutex::new(State { dirty: true, ..Default::default() }),
                enabled_gate,
                access_gate,
                listeners,
                install_id,
                deleted,
                deleted_ids: Mutex::new(DeletedIds::default()),
                initialized: AtomicBool::new(false),
                disposed: AtomicBool::new(false),
                _watching: Mutex::new(vec![status]),
            }
        })
    }

    pub fn listen(&self, f: Callback) -> Listening {
        self.listeners.add(f)
    }

    fn notify(&self) {
        if !self.disposed.load(Ordering::SeqCst) {
            self.listeners.notify();
        }
    }

    fn gates_changed(&self) {
        self.enabled_gate.notify_changed();
        self.access_gate.notify_changed();
    }

    pub fn enabled(&self) -> bool {
        self.local.value().device_backup
    }

    pub fn ask_to_clean_up(&self) -> bool {
        self.local.value().ask_to_clean_up
    }

    pub fn auth(&self) -> DeviceAuthStatus {
        self.state.lock().unwrap().auth.unwrap_or(DeviceAuthStatus::NotDetermined)
    }

    fn state_file(&self) -> PathBuf {
        self.app.session.dir.join("device_backup.json")
    }

    fn scratch_root(&self) -> PathBuf {
        self.app.session.dir.join("device_backup_tmp")
    }

    /// What backup is doing now: off, needing Photos access, waiting its turn, backing up, or
    /// watching for new photos.
    pub fn status(&self) -> DeviceBackupStatus {
        if !self.enabled() {
            return DeviceBackupStatus::Off;
        }
        if !self.auth().usable() {
            return DeviceBackupStatus::NeedsPermission;
        }
        match self.app.jobs.status_of(BACKUP_JOB).state {
            JobState::Running => DeviceBackupStatus::Syncing,
            JobState::Waiting | JobState::Queued => DeviceBackupStatus::Waiting,
            _ => DeviceBackupStatus::Watching,
        }
    }

    /// Why a waiting backup has not started ("Catching up with your vault").
    pub fn waiting_reason(&self) -> Option<String> {
        let job = self.app.jobs.status_of(BACKUP_JOB);
        if job.state == JobState::Waiting { job.note } else { None }
    }

    pub fn snapshot(&self) -> DeviceBackupSnapshot {
        let (enabled, ask, status, waiting) = (self.enabled(), self.ask_to_clean_up(), self.status(), self.waiting_reason());
        let s = self.state.lock().unwrap();
        DeviceBackupSnapshot {
            enabled,
            ask_to_clean_up: ask,
            auth: s.auth.unwrap_or(DeviceAuthStatus::NotDetermined),
            status,
            waiting_reason: waiting,
            found: s.found,
            imported: s.imported,
            skipped: s.skipped,
            failed: s.failed,
            error: s.error.clone(),
            conflicts: s.conflicts.clone(),
        }
    }

    /// Whether the job has a pass to make: backup is on, may read the device's photos, and the
    /// library changed (or this is the first look) since the last pass finished.
    pub fn has_work(&self) -> bool {
        self.enabled() && self.auth().usable() && self.state.lock().unwrap().dirty
    }

    fn mark_dirty(&self) {
        self.state.lock().unwrap().dirty = true;
        self.app.jobs.wake(BACKUP_JOB);
    }

    /// Reads this vault's saved cursor and conflicts and, if backup was left on and access still
    /// holds, starts watching. `auth` is the access the host has now. Call once, after the vault
    /// opens.
    pub fn init(self: &Arc<Self>, auth: DeviceAuthStatus) {
        if self.initialized.swap(true, Ordering::SeqCst) {
            return;
        }
        match std::fs::read_to_string(self.state_file()) {
            Ok(text) => match serde_json::from_str::<Value>(&text) {
                Ok(json) => {
                    let mut s = self.state.lock().unwrap();
                    s.conflicts = json.get("conflicts").and_then(Value::as_array).map(|a| a.iter().filter_map(BackupConflict::from_json).collect()).unwrap_or_default();
                    s.cursor = json.get("cursorSeconds").and_then(Value::as_f64).map(|c| c.min(now_ms() as f64 / 1000.0));
                }
                Err(e) => log::warn!("could not read device backup state: {e}"),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => log::warn!("could not read device backup state: {e}"),
        }
        let _ = std::fs::remove_dir_all(self.scratch_root());
        if self.disposed.load(Ordering::SeqCst) {
            return;
        }
        self.state.lock().unwrap().auth = Some(auth);
        if self.enabled() && auth.usable() {
            self.start_watching();
        }
        self.gates_changed();
        self.notify();
        self.refresh_overlay();
    }

    /// Turns backup on or off. `auth` is the access the host got (it asks first when turning on);
    /// without access it stays off.
    pub async fn set_enabled(self: &Arc<Self>, value: bool, auth: DeviceAuthStatus) -> Result<()> {
        if value {
            self.state.lock().unwrap().auth = Some(auth);
            if !auth.usable() {
                self.gates_changed();
                self.notify();
                return Ok(());
            }
        }
        if value == self.enabled() {
            self.gates_changed();
            self.notify();
            return Ok(());
        }
        self.local.update(|s| LocalVaultSettings { device_backup: value, ..s.clone() })?;
        if value {
            self.discard_failed_uploads().await;
            self.state.lock().unwrap().cursor = None;
            self.save();
            self.start_watching();
        } else {
            self.state.lock().unwrap().watching = false;
        }
        self.gates_changed();
        self.notify();
        self.refresh_overlay();
        Ok(())
    }

    /// The access the host has now, after it was asked again (the app came back to the front).
    pub fn set_auth(self: &Arc<Self>, auth: DeviceAuthStatus) {
        let changed = {
            let mut s = self.state.lock().unwrap();
            let changed = s.auth != Some(auth);
            s.auth = Some(auth);
            changed
        };
        if !changed {
            return;
        }
        if self.enabled() && auth.usable() {
            self.start_watching();
        }
        self.gates_changed();
        self.notify();
        self.refresh_overlay();
    }

    /// Uploads of earlier passes whose staged copies were gone before they were read stay failed
    /// in the outbox and hold back any new upload of the same photos; undo them so this pass
    /// starts clean.
    async fn discard_failed_uploads(&self) {
        let scratch = self.scratch_root().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let ops = match self.app.queue.list() {
            Ok(ops) => ops,
            Err(e) => {
                log::warn!("could not clear failed uploads: {e}");
                return;
            }
        };
        for info in ops {
            if info.state != "failed" || info.kind != "add_file" || !info.error.as_deref().unwrap_or("").contains(&scratch) {
                continue;
            }
            if let Err(e) = self.app.ops.discard(&info.id).await {
                log::warn!("could not discard failed upload {}: {e}", info.id);
            }
        }
    }

    /// Reads what the device has since the cursor and shows what the vault does not hold yet in
    /// the timeline as pending photos, without waiting for the backup job's turn.
    pub fn refresh_overlay(self: &Arc<Self>) {
        if self.disposed.load(Ordering::SeqCst) {
            return;
        }
        if self.refreshing.swap(true, Ordering::SeqCst) {
            self.refresh_again.store(true, Ordering::SeqCst);
            return;
        }
        let me = self.clone();
        bunkerli_core::blobs::runtime().spawn(async move {
            loop {
                me.refresh_again.store(false, Ordering::SeqCst);
                let host = me.library.get().filter(|_| me.enabled() && me.auth().usable() && !me.disposed.load(Ordering::SeqCst));
                let cursor = me.state.lock().unwrap().cursor;
                let mut assets = match host {
                    Some(host) => tokio::task::spawn_blocking(move || host.changes_since(cursor)).await.unwrap_or_default(),
                    None => Vec::new(),
                };
                {
                    let s = me.state.lock().unwrap();
                    assets.retain(|a| !s.settled.contains(&a.id));
                }
                let overlay = me.overlay.clone();
                let _ = tokio::task::spawn_blocking(move || overlay.set(assets)).await;
                if !me.refresh_again.load(Ordering::SeqCst) {
                    break;
                }
            }
            me.refreshing.store(false, Ordering::SeqCst);
            if me.refresh_again.load(Ordering::SeqCst) {
                me.refresh_overlay();
            }
        });
    }

    fn start_watching(&self) {
        self.state.lock().unwrap().watching = true;
        self.mark_dirty();
    }

    /// The host's library changed (a new capture, an iCloud download, a deletion).
    pub fn library_changed(self: &Arc<Self>) {
        if self.state.lock().unwrap().watching {
            self.refresh_overlay();
            self.mark_dirty();
        }
    }

    /// Catches up on anything that changed while the app was not watching: the app coming to the
    /// front is the one moment every platform guarantees this runs.
    pub fn check_now(self: &Arc<Self>) {
        if self.enabled() && self.auth().usable() {
            self.refresh_overlay();
            self.mark_dirty();
        }
    }

    fn save(&self) {
        let json = {
            let s = self.state.lock().unwrap();
            let mut map = serde_json::Map::new();
            if let Some(cursor) = s.cursor {
                map.insert("cursorSeconds".into(), json!(cursor));
            }
            if !s.conflicts.is_empty() {
                map.insert("conflicts".into(), Value::Array(s.conflicts.iter().map(BackupConflict::to_json).collect()));
            }
            Value::Object(map)
        };
        let path = self.state_file();
        let written = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&path, json.to_string()));
        if let Err(e) = written {
            log::warn!("could not save device backup state: {e}");
        }
    }

    /// Whether the timeline may offer to delete backed-up photos from this device now: the setting
    /// is on, there is enough to delete, backup is idle with access to the library, this device has
    /// the vault's latest and nothing is being sent, and neither the offer nor another deletion of
    /// device photos was put to the person in the last day.
    pub fn clean_up_due(&self) -> bool {
        if !self.offers_clean_up.load(Ordering::Relaxed) || !self.enabled() || !self.auth().usable() || !self.ask_to_clean_up() {
            return false;
        }
        if self.state.lock().unwrap().clean_up_bytes < CLEAN_UP_MINIMUM_BYTES {
            return false;
        }
        if self.status() != DeviceBackupStatus::Watching || self.app.sync.caught_up.state() != CatchUp::Current || self.app.sync_idle.is_sending() {
            return false;
        }
        now_ms() - self.device.value().clean_up_dismissed_at >= CLEAN_UP_INTERVAL_MS
    }

    /// The device assets the last pass found backed up: in any library, Archive and Hidden
    /// included, and fully uploaded.
    pub fn clean_up_assets(&self) -> Vec<String> {
        self.state.lock().unwrap().clean_up_assets.clone()
    }

    /// Which device assets are in the vault for good, read again now.
    pub async fn find_clean_up_assets(&self) -> Vec<String> {
        self.backed_up_assets().await.into_iter().map(|(id, _)| id).collect()
    }

    /// Those assets, each with the size of its photo in the vault, a live photo's clip included.
    async fn backed_up_assets(&self) -> Vec<(String, i64)> {
        let mut uploaded: HashMap<String, i64> = HashMap::new();
        let mut clips: HashMap<String, i64> = HashMap::new();
        if let Ok(libraries) = discover_libraries(&self.app).await {
            for library in libraries {
                match self.app.listing_for(&library.root).await {
                    Ok(items) => uploaded.extend(items.into_iter().filter(|i| i.pending_status.is_none()).filter_map(|i| Some((i.id?, i.size_bytes.unwrap_or(0))))),
                    Err(e) => log::warn!("{} not checked for photos to clean up: {e}", library.name),
                }
                // Named after their photo. Without them the size is only too low.
                for clip in self.app.listing_for(&library.live()).await.unwrap_or_default() {
                    let Some((photo, _)) = clip.name.rsplit_once('.') else { continue };
                    clips.insert(photo.to_string(), clip.size_bytes.unwrap_or(0));
                }
            }
        }
        let Some(host) = self.library.get() else { return Vec::new() };
        let assets = tokio::task::spawn_blocking(move || host.all_assets(true)).await.unwrap_or_default();
        let backed_up = |asset: DeviceAsset| {
            let photo = item_id_from_local_identifier(&asset.id);
            let size = uploaded.get(&photo)?;
            Some((asset.id, size + clips.get(&photo).unwrap_or(&0)))
        };
        assets.into_iter().filter_map(backed_up).collect()
    }

    async fn refresh_clean_up(&self) {
        if !self.offers_clean_up.load(Ordering::Relaxed) || !self.ask_to_clean_up() {
            return;
        }
        let found = self.backed_up_assets().await;
        let mut state = self.state.lock().unwrap();
        state.clean_up_bytes = found.iter().map(|(_, size)| size).sum();
        state.clean_up_assets = found.into_iter().map(|(id, _)| id).collect();
    }

    pub fn mark_clean_up_dismissed(&self) -> Result<()> {
        let now = now_ms();
        self.device.update(|s| LocalDeviceSettings { clean_up_dismissed_at: now, ..s.clone() })?;
        self.notify();
        Ok(())
    }

    pub fn set_ask_to_clean_up(&self, value: bool) -> Result<()> {
        self.local.update(|s| LocalVaultSettings { ask_to_clean_up: value, ..s.clone() })?;
        self.notify();
        Ok(())
    }

    pub fn dismiss_conflicts(&self) {
        self.state.lock().unwrap().conflicts.clear();
        self.save();
        self.notify();
    }

    /// The device assets of `photos` (each photo's key to its asset id), for deleting them from
    /// the device too: by the item id backup gave them, else by the asset id their sidecar records
    /// (`sidecar_asset`, read only for the ones not found). Empty unless backup is on.
    /// Blocking: call off the runtime.
    pub fn device_assets_for(&self, photos: &[(String, Option<String>)], sidecar_asset: impl Fn(&str) -> Option<String>) -> Vec<(String, String)> {
        if !self.offers_clean_up.load(Ordering::Relaxed) || !self.enabled() {
            return Vec::new();
        }
        let Some(host) = self.library.get() else { return Vec::new() };
        let assets = host.all_assets(true);
        let by_item: std::collections::HashMap<String, String> = assets.iter().map(|a| (item_id_from_local_identifier(&a.id), a.id.clone())).collect();
        let ids: HashSet<&str> = assets.iter().map(|a| a.id.as_str()).collect();
        let mut matches = Vec::new();
        for (key, item_id) in photos {
            let found = item_id.as_ref().and_then(|id| by_item.get(id).cloned()).or_else(|| sidecar_asset(key).filter(|a| ids.contains(a.as_str())));
            if let Some(asset) = found {
                matches.push((key.clone(), asset));
            }
        }
        matches
    }

    /// One pass over the device's photos that changed since the cursor, as the backup job runs
    /// it. The job only runs while this device has the vault's latest, so what the vault already
    /// holds is recognised as such; it stops between photos when `run` says so, keeping the cursor.
    pub async fn run_pass(self: &Arc<Self>, run: &JobRun) -> Result<()> {
        if self.disposed.load(Ordering::SeqCst) || !self.enabled() {
            return Ok(());
        }
        let cursor = {
            let mut s = self.state.lock().unwrap();
            s.dirty = false;
            s.found = 0;
            s.imported = 0;
            s.skipped = 0;
            s.failed = 0;
            s.error = None;
            s.failed_floor = None;
            s.cursor
        };
        self.notify();
        let result: Result<()> = async {
            let host = self.library.get().ok_or_else(|| Error::Format("the device's photo library is not available".into()))?;
            let assets = tokio::task::spawn_blocking(move || host.changes_since(cursor)).await.map_err(|e| Error::Io(e.to_string()))?;
            self.state.lock().unwrap().found = assets.len();
            self.notify();
            log::info!("device backup pass: {} asset(s) since {cursor:?}, access {:?}", assets.len(), self.auth());
            if !assets.is_empty() {
                let checker = Arc::new(DuplicateChecker::load(self.app.clone(), &LibraryRef::main()).await);
                self.import_all(assets, checker, run).await?;
            }
            if !run.should_continue() {
                self.state.lock().unwrap().dirty = true;
            } else {
                self.refresh_clean_up().await;
            }
            let s = self.state.lock().unwrap();
            log::info!("device backup pass done: {} imported, {} already there, {} failed, {} conflict(s)", s.imported, s.skipped, s.failed, s.conflicts.len());
            Ok(())
        }
        .await;
        if let Err(e) = &result {
            let mut s = self.state.lock().unwrap();
            s.error = Some(e.to_string());
            s.dirty = true;
            log::warn!("device backup pass failed: {e}");
        }
        self.notify();
        self.refresh_overlay();
        result
    }

    async fn ids_in_other_libraries(&self) -> HashSet<String> {
        let mut ids = HashSet::new();
        match discover_libraries(&self.app).await {
            Ok(libraries) => {
                for library in libraries.into_iter().filter(|l| *l != LibraryRef::main()) {
                    match self.app.listing_for(&library.root).await {
                        Ok(items) => ids.extend(items.into_iter().filter_map(|i| i.id)),
                        Err(e) => log::warn!("{} not checked for backed-up photos: {e}", library.name),
                    }
                }
            }
            Err(e) => log::warn!("could not list the libraries for backed-up photos: {e}"),
        }
        ids
    }

    /// Adds to `ids` every file deleted from Photos in a past commit, after bringing the
    /// deleted-items index up to date. False when it could not be (stopped, offline).
    async fn add_deleted_ids(&self, ids: &mut HashSet<String>, run: &JobRun) -> Result<bool> {
        let blocking = |e: tokio::task::JoinError| Error::Io(e.to_string());
        let read = |e: bunkerli_crypto::Error| Error::Format(e.to_string());
        let (index, go) = (self.deleted.clone(), run.should_continue.clone());
        if !tokio::task::spawn_blocking(move || index.catch_up(&*go)).await.map_err(blocking)? {
            return Ok(false);
        }
        let index = self.deleted.clone();
        let Some(root) = tokio::task::spawn_blocking(move || index.current_root()).await.map_err(blocking)?.map_err(read)? else { return Ok(true) };
        let top = {
            let known = self.deleted_ids.lock().unwrap();
            if known.root.as_deref() == Some(root.as_str()) {
                ids.extend(known.ids.iter().cloned());
                return Ok(true);
            }
            known.top.clone()
        };
        let (index, at) = (self.deleted.clone(), root.clone());
        let (items, top) = tokio::task::spawn_blocking(move || index.deleted_since(top.as_deref(), &at)).await.map_err(blocking)?.map_err(read)?;
        let photos = LibraryRef::main().root;
        let mut known = self.deleted_ids.lock().unwrap();
        let before = known.ids.len();
        known.ids.extend(items.into_iter().filter(|i| !i.is_dir() && i.parent_path.starts_with(&photos)).filter_map(|i| i.entry.id));
        log::info!("device backup: {} photo(s) deleted from Photos in past commits ({} new)", known.ids.len(), known.ids.len() - before);
        (known.root, known.top) = (Some(root), top);
        ids.extend(known.ids.iter().cloned());
        Ok(true)
    }

    fn mark_failed(&self, asset: &DeviceAsset) {
        let mut s = self.state.lock().unwrap();
        s.failed += 1;
        if s.failed_floor.is_none_or(|floor| asset.created_seconds < floor) {
            s.failed_floor = Some(asset.created_seconds);
        }
    }

    async fn import_all(self: &Arc<Self>, assets: Vec<DeviceAsset>, checker: Arc<DuplicateChecker>, run: &JobRun) -> Result<()> {
        let main = LibraryRef::main();
        let items = self.app.listing_for(&main.root).await?;
        let mut existing: HashSet<String> = items.iter().filter_map(|i| i.id.clone()).collect();
        existing.extend(self.ids_in_other_libraries().await);
        if !self.add_deleted_ids(&mut existing, run).await? {
            if run.should_continue() {
                return Err(Error::Format("could not check which photos were deleted".into()));
            }
            return Ok(());
        }
        let pass = Mutex::new(Pass {
            existing,
            done: vec![false; assets.len()],
            contiguous: 0,
            next: 0,
            since_save: 0,
            conflicts_changed: false,
            queued_any: false,
        });
        let device = self.library.get().and_then(|l| l.device_name());
        let batch = self.app.open_upload_batch_noted(None, None, Some(bunkerli_app::history_events::CommitNote::Backup { device }))?;
        let assets = Arc::new(assets);
        let worker = || self.worker(&assets, &checker, &batch, &pass, run);
        if bunkerli_core::power::parallelism(3) > 1 {
            tokio::join!(worker(), worker(), worker());
        } else {
            worker().await;
        }
        let pass = pass.into_inner().unwrap();
        if pass.queued_any {
            self.app.close_batch(&batch)?;
        } else if let Err(e) = self.app.close_batch(&batch) {
            log::debug!("could not close the empty backup batch: {e}");
        }
        if pass.since_save > 0 || pass.conflicts_changed {
            self.save();
        }
        Ok(())
    }

    async fn worker(self: &Arc<Self>, assets: &Arc<Vec<DeviceAsset>>, checker: &Arc<DuplicateChecker>, batch: &bunkerli_app::uploads::UploadBatch, pass: &Mutex<Pass>, run: &JobRun) {
        loop {
            if !self.enabled() || self.disposed.load(Ordering::SeqCst) || !run.should_continue() {
                return;
            }
            let (index, id, name) = {
                let mut p = pass.lock().unwrap();
                if p.next >= assets.len() {
                    return;
                }
                let index = p.next;
                p.next += 1;
                let id = item_id_from_local_identifier(&assets[index].id);
                if !p.existing.insert(id.clone()) {
                    (index, id, None)
                } else {
                    let name = original_name_for(&id, &assets[index].file_name);
                    (index, id, Some(name))
                }
            };
            let asset = assets[index].clone();
            match name {
                None => self.settle(&asset),
                Some(name) => self.back_up(&asset, &id, &name, checker, batch, pass).await,
            }
            self.finish(index, assets, pass);
        }
    }

    async fn back_up(self: &Arc<Self>, asset: &DeviceAsset, id: &str, name: &str, checker: &Arc<DuplicateChecker>, batch: &bunkerli_app::uploads::UploadBatch, pass: &Mutex<Pass>) {
        let scratch = self.scratch_root().join(random_id());
        let mut queued = false;
        let built = {
            let (me, asset, id, name, checker, scratch) = (self.clone(), asset.clone(), id.to_string(), name.to_string(), checker.clone(), scratch.clone());
            tokio::task::spawn_blocking(move || {
                std::fs::create_dir_all(&scratch)?;
                me.prepare_one(&asset, &id, &name, &scratch, &checker)
            })
            .await
            .map_err(|e| Error::Io(e.to_string()))
            .and_then(|r| r)
        };
        match built {
            Err(e) => {
                self.mark_failed(asset);
                log::warn!("device photo {} failed: {e}", asset.file_name);
            }
            Ok(Prepared { verdict: Some(DuplicateVerdict::Duplicate(_)), .. }) => self.settle(asset),
            Ok(Prepared { verdict: Some(DuplicateVerdict::Conflict(known, fields)), .. }) => {
                self.settle_conflict(asset);
                self.add_conflict(asset, describe_conflict(&known, &fields, &asset.file_name));
                pass.lock().unwrap().conflicts_changed = true;
            }
            Ok(built) => {
                pass.lock().unwrap().queued_any = true;
                let main = LibraryRef::main();
                let bundles = built.uploads.iter().map(|u| ([u.parent_path.as_slice(), std::slice::from_ref(&u.name)].concat().join("/"), id.to_string())).collect();
                let mut edits = Vec::new();
                for (index_path, op) in [(main.index(), built.record_op), (main.dupes(), built.duplicate_op), (main.faces_index(), built.faces_op), (main.search(), built.semantic_op)] {
                    if let Some(op) = op {
                        edits.push((id.to_string(), IndexEdits { index_path, ops: vec![op] }));
                    }
                }
                let options = UploadOptions { item_ids: built.item_ids.into_iter().collect(), bundles, bundled_index_edits: edits, consume_sources: true, ..Default::default() };
                match self.app.add_uploads(&built.uploads, options, Some(batch)).await {
                    Ok(unreadable) if unreadable.is_empty() => {
                        queued = true;
                        self.state.lock().unwrap().imported += 1;
                    }
                    Ok(unreadable) => {
                        self.mark_failed(asset);
                        log::warn!("device photo {}: staged file(s) unreadable: {}", asset.file_name, unreadable.join("; "));
                    }
                    Err(e) => {
                        self.mark_failed(asset);
                        log::warn!("device photo {} failed: {e}", asset.file_name);
                    }
                }
            }
        }
        if !queued {
            let _ = std::fs::remove_dir_all(&scratch);
        }
    }

    fn settle(&self, asset: &DeviceAsset) {
        let mut s = self.state.lock().unwrap();
        s.skipped += 1;
        s.settled.insert(asset.id.clone());
    }

    fn settle_conflict(&self, asset: &DeviceAsset) {
        self.state.lock().unwrap().settled.insert(asset.id.clone());
    }

    fn finish(&self, index: usize, assets: &[DeviceAsset], pass: &Mutex<Pass>) {
        let save = {
            let mut p = pass.lock().unwrap();
            p.done[index] = true;
            let before = p.contiguous;
            while p.contiguous < assets.len() && p.done[p.contiguous] {
                p.contiguous += 1;
            }
            p.since_save += p.contiguous - before;
            if p.contiguous > before {
                let mut s = self.state.lock().unwrap();
                let mut reached = assets[p.contiguous - 1].created_seconds.min(now_ms() as f64 / 1000.0);
                if let Some(floor) = s.failed_floor.filter(|f| *f < reached) {
                    reached = floor;
                }
                if s.cursor.is_none_or(|c| reached > c) {
                    s.cursor = Some(reached);
                }
            }
            let save = p.since_save >= 25;
            if save {
                p.since_save = 0;
            }
            save
        };
        if save {
            self.save();
        }
        self.notify();
    }

    fn add_conflict(&self, asset: &DeviceAsset, message: String) {
        log::warn!("device photo not backed up: {message}");
        let mut s = self.state.lock().unwrap();
        s.conflicts.retain(|c| c.asset_id != asset.id);
        s.conflicts.insert(0, BackupConflict { asset_id: asset.id.clone(), message, at_ms: now_ms() });
        s.conflicts.truncate(MAX_CONFLICTS);
    }

    /// Makes one asset's uploads: its thumbnail, an XMP sidecar, its motion clip for a live photo,
    /// and last its original, the same shape a hand-added photo has. "Already imported" is decided
    /// by the original, so a pass stopped while queueing either has all of an asset or queues it
    /// again next time. When the vault already holds the same bytes nothing is built and `verdict`
    /// says whether it is a duplicate to ignore or a conflict to report.
    fn prepare_one(&self, asset: &DeviceAsset, id: &str, name: &str, scratch: &Path, checker: &DuplicateChecker) -> Result<Prepared> {
        let library = self.library.get().ok_or_else(|| Error::Format("the device's photo library is not available".into()))?;
        let extension = Path::new(&asset.file_name).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_else(|| ".jpg".into());
        let original_path = scratch.join(format!("0{extension}")).to_string_lossy().into_owned();
        if !library.materialize(&asset.id, &original_path, DeviceResource::Original) {
            return Err(Error::Format("could not read the file from the device library".into()));
        }
        let (hash, matches) = checker.same_content(&original_path, &Op::default())?;
        if matches.is_empty() {
            let size = std::fs::metadata(&original_path).map(|m| m.len() as i64).unwrap_or(0);
            checker.remember(&original_path, size, name, hash);
        }

        let thumb_path = format!("{original_path}.thumb");
        let host = self.app.host.thumbnailer.lock().unwrap().clone();
        let rendered = render_thumbnail(host.as_ref(), &original_path, &thumb_path, asset.is_video);
        if rendered.path.is_none() {
            std::fs::write(&thumb_path, PLACEHOLDER_THUMBNAIL)?;
        }
        let created_ms = (asset.created_seconds * 1000.0).round() as i64;
        let resolved = resolve_capture_time(&CaptureInputs {
            embedded: rendered.embedded.wall,
            file_name: Some(&asset.file_name),
            created_at: Some(created_ms),
            modified: Some(rendered.embedded.instant.unwrap_or(created_ms)),
            ..Default::default()
        });
        let latitude = rendered.latitude.or(asset.latitude);
        let longitude = rendered.longitude.or(asset.longitude);
        let located = is_valid_coordinate(latitude, longitude);
        let rating = asset.favorite.then_some(5);

        if !matches.is_empty() {
            let verdict = checker.judge(
                &matches,
                &PhotoMetadata {
                    captured: Some(resolved.wall_ms),
                    captured_from_metadata: resolved.source == DateSource::FileMetadata,
                    latitude: if located { latitude } else { None },
                    longitude: if located { longitude } else { None },
                    rating,
                    ..Default::default()
                },
            );
            return Ok(Prepared { uploads: Vec::new(), item_ids: Vec::new(), record_op: None, duplicate_op: None, semantic_op: None, faces_op: None, verdict: Some(verdict) });
        }

        let meta_path = format!("{original_path}.xmp");
        std::fs::write(
            &meta_path,
            build_xmp(&SidecarData {
                wall_ms: Some(resolved.wall_ms),
                offset_minutes: resolved.offset_minutes,
                source: "device".into(),
                date_source: Some(resolved.source.label().into()),
                imported_at_utc_ms: Some(now_ms()),
                original_file_name: Some(asset.file_name.clone()),
                device_asset_id: Some(asset.id.clone()),
                device_id: Some(self.install_id.clone()),
                duration_seconds: asset.duration_seconds.or(rendered.duration_seconds),
                latitude: if located { latitude } else { None },
                longitude: if located { longitude } else { None },
                // A favorite always reads back as a 5-star rating: the common XMP field every
                // other tool already understands, rather than a `bunkerli:`-only flag.
                rating,
                ..Default::default()
            }),
        )?;

        let power = PowerPolicy::instance();
        let may_enrich = !power.on_battery() && !power.low_power_mode();
        let key = photo_record_key(resolved.wall_ms, id);
        let thumbnail_path = rendered.path.clone().unwrap_or_else(|| thumb_path.clone());
        let faces_payload = if asset.is_video || !may_enrich { None } else { self.faces.as_ref().and_then(|f| f.detect_for_import(&original_path)) };
        let mut semantic_op = None;
        if may_enrich && !asset.is_video {
            if let Some(hook) = self.semantic.as_ref().filter(|h| h.import_enabled()) {
                match self.app.session.engine().batch().hash_file(Path::new(&thumbnail_path), &Op::default()) {
                    Ok(h) => {
                        if let Some(payload) = hook.embed_for_import(&thumbnail_path, &h.hash) {
                            semantic_op = Some(super::semantic::create_semantic_op(&key, &h.hash, &payload));
                        }
                    }
                    Err(e) => log::debug!("could not enrich semantic search during backup: {e}"),
                }
            }
        }
        let mut duplicate_op = None;
        if may_enrich && !asset.is_video && self.local.value().duplicates.enabled {
            match bunkerli_core::phash::hash_file(&thumbnail_path) {
                Ok(h) => {
                    let hash = format!("{:016x}", h.hash);
                    duplicate_op = Some(if h.width < 8 || h.height < 8 { create_dupe_op(id, None, None, None) } else { create_dupe_op(id, Some(&hash), None, None) });
                }
                Err(e) => log::debug!("could not enrich duplicate hash during backup: {e}"),
            }
        }

        let main = LibraryRef::main();
        let mut uploads = vec![
            UploadRequest { parent_path: main.thumbs(), name: thumb_file_name_for(id), local_source_path: thumbnail_path },
            UploadRequest { parent_path: main.meta(), name: meta_name_for(id), local_source_path: meta_path },
        ];
        if asset.is_live_photo && !asset.is_video {
            let clip_path = scratch.join("0.clip.mov").to_string_lossy().into_owned();
            if library.materialize(&asset.id, &clip_path, DeviceResource::LiveClip) {
                uploads.push(UploadRequest { parent_path: main.live(), name: live_name_for(id, ".mov"), local_source_path: clip_path });
            }
        }
        uploads.push(UploadRequest { parent_path: main.root.clone(), name: name.to_string(), local_source_path: original_path });
        let item_ids = vec![([main.root.as_slice(), &[name.to_string()]].concat().join("/"), id.to_string())];
        let record = PhotoRecord {
            key: key.clone(),
            flags: (if asset.favorite { flag::FAVOURITE } else { 0 })
                | (if asset.is_live_photo { flag::LIVE } else { 0 })
                | flag::XMP
                | flag::WALL_CLOCK
                | flag::GEO_CHECKED
                | flag::STACK_CHECKED,
            thumb: None,
            lat_e4: if located { latitude.map(to_e4) } else { None },
            lon_e4: if located { longitude.map(to_e4) } else { None },
            stack: None,
        };
        let thumb_target: Vec<String> = [main.thumbs(), vec![thumb_file_name_for(id)]].concat();
        Ok(Prepared {
            uploads,
            item_ids,
            record_op: Some(create_record_op(&record, Some(&thumb_target))),
            duplicate_op,
            semantic_op,
            faces_op: faces_payload.map(|p| create_faces_op(&key, &p)),
            verdict: None,
        })
    }

    pub fn dispose(&self) {
        self.disposed.store(true, Ordering::SeqCst);
        self.app.jobs.unregister(BACKUP_JOB);
        self._watching.lock().unwrap().clear();
    }
}

struct Pass {
    existing: HashSet<String>,
    done: Vec<bool>,
    contiguous: usize,
    next: usize,
    since_save: usize,
    conflicts_changed: bool,
    queued_any: bool,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Backs up the photos that appeared on this device (`DeviceBackupJob`). One unit, the device's
/// library, with work whenever it changed since the last pass. Held while backup is off, while
/// Photos access is missing, and until this device has the vault's latest (backing up is deciding
/// which photos the vault already holds). Run now opens none of them.
struct DeviceBackupJob {
    controller: Weak<DeviceBackupController>,
    gate: Arc<dyn JobGate>,
}

impl Job for DeviceBackupJob {
    fn name(&self) -> String {
        BACKUP_JOB.into()
    }

    fn priority(&self) -> JobPriority {
        JobPriority::High
    }

    fn gate(&self) -> Arc<dyn JobGate> {
        self.gate.clone()
    }

    fn describe(&self, _unit: &WorkUnit) -> String {
        "Backing up photos from this device".into()
    }

    fn needs_run<'a>(&'a self, _heads: &'a Heads, forced: bool) -> BoxFuture<'a, std::result::Result<Vec<WorkUnit>, String>> {
        Box::pin(async move {
            let Some(c) = self.controller.upgrade() else { return Ok(Vec::new()) };
            Ok(if c.has_work() || (forced && c.enabled()) { vec![WorkUnit::new(UNIT, "This device's photos")] } else { Vec::new() })
        })
    }

    fn run<'a>(&'a self, run: JobRun, units: Vec<WorkUnit>) -> BoxFuture<'a, std::result::Result<(), String>> {
        Box::pin(async move {
            let Some(c) = self.controller.upgrade() else { return Ok(()) };
            let Some(unit) = units.first() else { return Ok(()) };
            let of = Arc::downgrade(&c);
            let progress: ProgressFn = Arc::new(move || {
                let Some(c) = of.upgrade() else { return ActivityProgress::Indeterminate };
                let s = c.state.lock().unwrap();
                if s.found > 0 {
                    ActivityProgress::Count { done: (s.imported + s.skipped + s.failed) as u64, total: s.found as u64, unit: "photo".into() }
                } else {
                    ActivityProgress::Indeterminate
                }
            });
            (run.start_unit)(unit, Some(progress));
            let result = c.run_pass(&run).await;
            (run.finish_unit)(unit);
            result.map_err(|e| e.to_string())
        })
    }
}
