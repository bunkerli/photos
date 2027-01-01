//! What every app over a vault shares (`VaultSession` and the screens both apps have): who is
//! signed in, sync status, this device's settings, account usage, the preview cache, activity,
//! mirrors, history and shared links. The Photos and Files apps each hold one `VaultCore` and add
//! their own domain beside it.

use crate::foreign::*;
use std::sync::{Arc, Mutex, OnceLock};

use bunkerli_app::history::{HistoryIndex, HistoryJob};
use bunkerli_app::jobs::gate::CatchUp;
use bunkerli_app::jobs::{CancelToken, JobState, Listening};
use bunkerli_app::mirror::{MirrorHub, MirrorScope};
use bunkerli_app::session::VaultSession;
use bunkerli_app::settings::{LocalDeviceSettings, LocalVaultSettings, SettingsFile};
use bunkerli_app::synced_settings::SyncedSettings;
use bunkerli_app::vault::VaultApp;

use crate::{ApiError, HostThumbnailer};

/// Which app's folder of the vault a `VaultCore` serves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum AppKind {
    Photos,
    Files,
}

/// A background job that keeps an index a screen shows, which the screen can ask to run now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum BackgroundJob {
    Faces,
    Duplicates,
    Search,
    History,
    DeletedFiles,
}

impl BackgroundJob {
    fn name(self) -> &'static str {
        match self {
            BackgroundJob::Faces => bunkerli_photos::people::FACES_JOB,
            BackgroundJob::Duplicates => bunkerli_photos::duplicates::DUPLICATES_JOB,
            BackgroundJob::Search => bunkerli_photos::semantic_search::SEARCH_JOB,
            BackgroundJob::History => bunkerli_app::history::HISTORY_JOB,
            BackgroundJob::DeletedFiles => bunkerli_app::lost_found::DELETED_JOB,
        }
    }
}

/// Stops waiting for work started for a screen when the screen has gone.
#[derive(uniffi::Object)]
pub struct CancelTicket {
    pub cancel: Arc<CancelToken>,
}

#[uniffi::export]
impl CancelTicket {
    #[uniffi::constructor]
    pub fn new() -> Arc<CancelTicket> {
        Arc::new(CancelTicket { cancel: CancelToken::new() })
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }
}

/// Follows a background job's passes, until closed.
#[derive(uniffi::Object)]
pub struct JobWatch {
    listening: Mutex<Option<Listening>>,
}

#[uniffi::export]
impl JobWatch {
    pub fn close(&self) {
        self.listening.lock().unwrap().take();
    }
}

impl AppKind {
    pub fn folder(self) -> &'static str {
        match self {
            AppKind::Photos => bunkerli_photos::PHOTOS_FOLDER,
            AppKind::Files => bunkerli_app::files::FILES_FOLDER,
        }
    }
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct SyncStatus {
    /// Operations not yet on the server.
    pub pending: u32,
    pub failed: u32,
    /// The server answered the last time it was asked.
    pub online: bool,
    /// Uploads may go now (not held for Wi-Fi).
    pub uploads_allowed: bool,
    /// The server refused a blob because the account's storage is full; uploads wait.
    pub storage_full: bool,
    /// The first fetch of the vault on this device is still under way (`VaultApp::first_catch_up`).
    pub first_catch_up: bool,
}

/// One list of `StoreDiagnostics`: the rows of one fixed query over the operations queue.
#[derive(Clone, Debug, uniffi::Record)]
pub struct StoreDiagnosticsSection {
    pub name: String,
    pub rows: Vec<Vec<StoreDiagnosticsField>>,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct StoreDiagnosticsField {
    pub key: String,
    /// Absent for SQL NULL; integers are given as they are (the times are Unix milliseconds).
    pub value: Option<String>,
}

/// Storage and traffic used against the account's limits, as the server counts them, and when the
/// account's recovery phrase was made.
#[derive(Clone, Debug, uniffi::Record)]
pub struct AccountUsageInfo {
    pub storage_used: i64,
    pub storage_limit: i64,
    pub traffic_used: i64,
    pub traffic_limit: i64,
    /// Unix seconds; none when the account has no recovery phrase.
    pub recovery_created_at: Option<i64>,
}

/// An upload that does not fit in what the account has left: `needed` is the size of the files
/// (an upper bound, as compression and dedupe only make it smaller) and `left` the limit less what
/// the server counts and what this device has yet to send.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct UploadShortfall {
    /// How many files the upload holds.
    pub files: u64,
    pub needed: i64,
    pub left: i64,
    pub used: i64,
    pub limit: i64,
}

/// Below this much room the vault counts as full: device backup is not offered.
const FULL_MARGIN: i64 = 100 * 1024 * 1024;

/// How many files are at `paths` and their size, folders searched all the way down, dot-files
/// skipped; with `media_only`, only the photos and videos among them.
fn files_size(paths: &[String], media_only: bool) -> (u64, i64) {
    fn walk(path: &std::path::Path, media_only: bool, total: &mut (u64, i64)) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if name.starts_with('.') {
            return;
        }
        let Ok(meta) = std::fs::metadata(path) else { return };
        if meta.is_dir() {
            if let Ok(entries) = std::fs::read_dir(path) {
                for e in entries.flatten() {
                    walk(&e.path(), media_only, total);
                }
            }
        } else if !media_only || bunkerli_app::media_file::is_media_file(&name) {
            total.0 += 1;
            total.1 += meta.len() as i64;
        }
    }
    let mut total = (0, 0);
    for p in paths {
        walk(std::path::Path::new(p), media_only, &mut total);
    }
    total
}

/// What is wrong with a typed recovery phrase, if anything.
#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum RecoveryPhraseCheck {
    Valid,
    WordCount { count: u32 },
    /// `position` counts from 1.
    UnknownWord { position: u32, word: String },
    Checksum,
}

/// Checks a typed recovery phrase without the network: 12 words of the list (or 24, as phrases had at first), with their checksum.
#[uniffi::export]
pub async fn check_recovery_phrase(phrase: String) -> RecoveryPhraseCheck {
    crate::blocking(move || {
        use bunkerli_crypto::recovery::{PhraseError, RecoveryPhrase};
        match RecoveryPhrase::parse(&phrase) {
            Ok(_) => RecoveryPhraseCheck::Valid,
            Err(PhraseError::WordCount(n)) => RecoveryPhraseCheck::WordCount { count: n as u32 },
            Err(PhraseError::UnknownWord(at, word)) => RecoveryPhraseCheck::UnknownWord { position: at as u32, word },
            Err(PhraseError::Checksum) => RecoveryPhraseCheck::Checksum,
        }
    })
    .await
}

/// One part of the end-user licence agreement; the first has no heading.
#[derive(Clone, Debug, uniffi::Record)]
pub struct EulaSection {
    pub heading: String,
    pub paragraphs: Vec<String>,
}

/// The end-user licence agreement every app asks people to accept before signing in. A new
/// `version` asks again.
#[derive(Clone, Debug, uniffi::Record)]
pub struct EulaInfo {
    pub version: u32,
    pub title: String,
    pub sections: Vec<EulaSection>,
}

#[uniffi::export]
pub fn eula() -> EulaInfo {
    let eula = bunkerli_core::eula::eula();
    EulaInfo {
        version: eula.version,
        title: eula.title,
        sections: eula.sections.into_iter().map(|s| EulaSection { heading: s.heading, paragraphs: s.paragraphs }).collect(),
    }
}

/// How much room the thumbnail and preview cache takes on this device.
#[derive(Clone, Debug, uniffi::Record)]
pub struct CacheUsage {
    pub bytes: u64,
    pub files: u64,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct DeviceSettingsInfo {
    pub pause_sync_on_hotspot: bool,
    pub show_hidden_library: bool,
    pub disable_hdr: bool,
    pub show_stack_suggestions: bool,
    pub preview_cache_limit: i64,
    pub upload_only_on_wifi: bool,
    pub conserve_on_battery: bool,
    /// This device keeps the account's mirrors up to date.
    pub mirror_from_device: bool,
    /// ... also in the background while charging (iOS).
    pub mirror_background: bool,
    /// The welcome after a first sign-in has been shown on this device, per app.
    pub welcomed_photos: bool,
    pub welcomed_files: bool,
    /// Ask before uploading big archives (Keep).
    pub warn_about_archives: bool,
    /// Keep: every remembered account is a location in Finder / the Files app.
    pub files_location: bool,
}

impl From<&LocalDeviceSettings> for DeviceSettingsInfo {
    fn from(s: &LocalDeviceSettings) -> Self {
        DeviceSettingsInfo {
            pause_sync_on_hotspot: s.pause_sync_on_hotspot,
            show_hidden_library: s.show_hidden_library,
            disable_hdr: s.disable_hdr,
            show_stack_suggestions: s.show_stack_suggestions,
            preview_cache_limit: s.preview_cache_limit,
            upload_only_on_wifi: s.upload_only_on_wifi,
            conserve_on_battery: s.conserve_on_battery,
            mirror_from_device: s.mirror_from_device,
            mirror_background: s.mirror_background,
            welcomed_photos: s.welcomed_photos,
            welcomed_files: s.welcomed_files,
            warn_about_archives: s.warn_about_archives,
            files_location: s.files_location,
        }
    }
}

/// This device's settings as stored under `data_dir`, read without opening a vault (Keep's
/// Finder / Files location at launch).
#[uniffi::export]
pub async fn device_settings_at(data_dir: String) -> DeviceSettingsInfo {
    crate::blocking(move || {
        (&SettingsFile::load(&std::path::Path::new(&data_dir).join("settings.json"), LocalDeviceSettings::default()).value()).into()
    })
    .await
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct Credentials {
    pub server_url: String,
    pub username: String,
    pub vault_id: String,
    pub vault_key_hex: String,
    pub token: String,
}

#[derive(uniffi::Object)]
pub struct VaultCore {
    pub kind: AppKind,
    pub vault: Arc<VaultApp>,
    pub device: Arc<SettingsFile<LocalDeviceSettings>>,
    pub local: Arc<SettingsFile<LocalVaultSettings>>,
    pub synced: Arc<SyncedSettings>,
    pub mirrors: Arc<MirrorHub>,
    pub history: OnceLock<Arc<HistoryIndex>>,
    pub mirror_watch: Mutex<Option<bunkerli_app::jobs::Listening>>,
    pub activity_watch: Mutex<Option<bunkerli_app::jobs::Listening>>,
    pub status_watch: Mutex<Option<(bunkerli_store::Subscription, Vec<bunkerli_app::jobs::Listening>)>>,
    pub imports: Arc<bunkerli_app::imports::hub::ImportsHub>,
    pub imports_watch: Mutex<Vec<bunkerli_app::jobs::Listening>>,
    /// Set for a window onto a mirror (`open_mirror`): read-only, no server.
    pub browse: Option<Arc<bunkerli_app::mirror::MirrorBrowse>>,
    /// The account's storage used and limit as last read from the server.
    pub storage: Mutex<Option<(i64, i64)>>,
}

/// Stops the work on every vault this process has open, lets go of their file locks and closes
/// their databases' connections, so iOS can suspend the app (it ends a suspended app that holds a
/// lock on a file in a shared container). Call it when the app goes to the background, inside a
/// background task, and cancel `ticket` when that task's time runs out. False when it ran out
/// first. Slow: off the main thread.
#[uniffi::export]
pub async fn suspend_vaults(ticket: Arc<CancelTicket>) -> bool {
    crate::blocking(move || {
        bunkerli_core::blobs::runtime().block_on(bunkerli_app::suspension::suspend_all(&ticket.cancel))
    })
    .await
}

/// Finishes deleting the data of accounts signed out earlier, at launch. Off the main thread.
#[uniffi::export]
pub async fn delete_signed_out_leftovers(data_dir: String) {
    crate::blocking(move || bunkerli_app::signed_out::delete_leftovers(std::path::Path::new(&data_dir))).await
}

/// Undoes [suspend_vaults]: the app is back in the foreground, or a processing window begins.
/// Off the main thread.
#[uniffi::export]
pub async fn resume_vaults() {
    crate::blocking(move || {
        bunkerli_core::blobs::runtime().block_on(bunkerli_app::suspension::resume_all())
    })
    .await
}

pub fn failed(e: bunkerli_crypto::Error) -> ApiError {
    ApiError::from(e)
}

pub fn message(m: &str) -> ApiError {
    ApiError::Failed { message: m.into() }
}

pub fn sign_in_session(server_url: &str, username: &str, password: &str, data_dir: &str) -> Result<VaultSession, ApiError> {
    VaultSession::sign_in(server_url, username, password, std::path::Path::new(data_dir)).map_err(failed)
}

pub fn register_session(server_url: &str, username: &str, password: &str, invite_code: Option<&str>, data_dir: &str) -> Result<VaultSession, ApiError> {
    VaultSession::register(server_url, username, password, invite_code, std::path::Path::new(data_dir)).map_err(failed)
}

pub fn recover_session(server_url: &str, username: &str, phrase: &str, new_password: &str, data_dir: &str) -> Result<VaultSession, ApiError> {
    VaultSession::recover(server_url, username, phrase, new_password, std::path::Path::new(data_dir)).map_err(failed)
}

pub fn resume_session(credentials: &Credentials, data_dir: &str) -> Result<VaultSession, ApiError> {
    let key: [u8; 32] = hex::decode(&credentials.vault_key_hex)
        .ok()
        .and_then(|k| k.try_into().ok())
        .ok_or_else(|| message("the stored vault key is not valid"))?;
    VaultSession::resume(&credentials.server_url, &credentials.vault_id, &credentials.username, key, &credentials.token, std::path::Path::new(data_dir)).map_err(failed)
}

impl VaultCore {
    /// Keeps the server's count of the account's storage; room under the limit lets uploads that
    /// waited for storage try again.
    fn storage_read(&self, used: i64, limit: i64) {
        *self.storage.lock().unwrap() = Some((used, limit));
        if used < limit && self.vault.ops.flags().storage_full {
            let _ = self.vault.ops.set_storage_full(false);
        }
    }

    /// The account's storage used and limit: asked of the server, or the last count when it
    /// cannot be reached.
    pub(crate) fn storage_now(&self) -> Option<(i64, i64)> {
        match bunkerli_core::blobs::runtime().block_on(self.vault.session.client.account()) {
            Ok(info) => {
                let (used, limit) = (info.usage.storage_used_bytes as i64, info.usage.storage_limit_bytes as i64);
                self.storage_read(used, limit);
                Some((used, limit))
            }
            Err(e) => {
                log::info!("account usage unavailable, using the last count: {e}");
                *self.storage.lock().unwrap()
            }
        }
    }

    pub fn open(session: VaultSession, kind: AppKind) -> Result<Arc<VaultCore>, ApiError> {
        let jobs_file = match kind {
            AppKind::Photos => "jobs.json",
            AppKind::Files => "jobs.files.json",
        };
        let vault = VaultApp::open_scoped(session, jobs_file, kind.folder()).map_err(failed)?;
        let t = std::time::Instant::now(); // LAUNCHDBG
        let core = Self::around(vault, kind, None);
        log::debug!("LAUNCHDBG core parts (settings, mirrors, history) {}ms", t.elapsed().as_millis()); // LAUNCHDBG
        core
    }

    /// The parts every app has, around an open vault (`browse` for a window onto a mirror).
    pub fn around(vault: Arc<VaultApp>, kind: AppKind, browse: Option<Arc<bunkerli_app::mirror::MirrorBrowse>>) -> Result<Arc<VaultCore>, ApiError> {
        let device = SettingsFile::load(&vault.session.root.join("settings.json"), LocalDeviceSettings::default());
        let local = SettingsFile::load(&vault.session.dir.join("settings.json"), LocalVaultSettings::default());
        let vault_dir = vault.session.dir.clone();
        let synced = SyncedSettings::open(vault.clone(), &vault_dir.join("synced_settings.json"), &bunkerli_app::vault::device_id(&vault_dir));
        bunkerli_app::jobs::gate::PowerPolicy::instance().set_conserve_setting(device.value().conserve_on_battery);
        let scope = match kind {
            AppKind::Photos => MirrorScope::photos(),
            AppKind::Files => MirrorScope::files(),
        };
        let mirrors = MirrorHub::open(&vault, device.clone(), scope);
        let imports = bunkerli_app::imports::hub::ImportsHub::new();
        vault.previews.set_limit(device.value().preview_cache_limit.max(0) as u64);
        let history = OnceLock::new();
        if browse.is_none() {
            let index = HistoryIndex::new(vault.session.clone(), vec![kind.folder().to_string()]);
            HistoryJob::register(&vault, index.clone(), device.clone());
            let _ = history.set(index);
        }
        Ok(Arc::new(VaultCore {
            kind,
            vault,
            device,
            local,
            synced,
            mirrors,
            history,
            mirror_watch: Mutex::new(None),
            activity_watch: Mutex::new(None),
            status_watch: Mutex::new(None),
            imports,
            imports_watch: Mutex::new(Vec::new()),
            browse,
            storage: Mutex::new(None),
        }))
    }

    pub fn vault_app(&self) -> &Arc<VaultApp> {
        &self.vault
    }

    /// The app's folder at the vault root, as a path.
    pub fn app_root(&self) -> Vec<String> {
        vec![self.kind.folder().to_string()]
    }
}

impl Drop for VaultCore {
    fn drop(&mut self) {
        if let Some(browse) = &self.browse {
            browse.close();
        }
        self.vault.close();
    }
}

#[uniffi::export]
impl VaultCore {
    pub fn kind(&self) -> AppKind {
        self.kind
    }

    /// What staying signed in keeps: the vault key and the session token.
    pub fn credentials(&self) -> Credentials {
        let s = &self.vault.session;
        Credentials { server_url: s.server_url.clone(), username: s.username.clone(), vault_id: s.vault_id.clone(), vault_key_hex: hex::encode(s.vault_key), token: s.token().unwrap_or_default() }
    }

    pub fn username(&self) -> String {
        self.vault.session.username.clone()
    }

    /// Hands over the host's thumbnailer (ImageIO and AVFoundation on Apple).
    pub fn set_thumbnailer(&self, thumbnailer: Arc<dyn HostThumbnailer>) {
        self.vault.host.set_thumbnailer(Some(Arc::new(crate::photos::ThumbBridge(thumbnailer))));
    }

    /// Takes back a delete or move by the token it returned, as one change. False when it is too
    /// long ago or there is nothing left to put back.
    pub async fn undo_change(self: Arc<Self>, token: String) -> Result<bool, ApiError> {
        crate::blocking(move || self.vault.undo(&token).map_err(failed)).await
    }

    pub fn sync_status(&self) -> SyncStatus {
        let (open, failed) = self.vault.pending().unwrap_or((0, 0));
        let flags = self.vault.ops.flags();
        SyncStatus { pending: open as u32, failed: failed as u32, online: flags.online, uploads_allowed: flags.uploads_allowed, storage_full: flags.storage_full, first_catch_up: self.vault.first_catch_up() }
    }

    /// Calls `listener` whenever what `sync_status`, `take_merge_notice` or `signed_out` say may
    /// have changed, in this process or another one on the vault.
    pub fn watch_status(&self, listener: Arc<dyn LibraryListener>) {
        let sync = &self.vault.sync;
        let (stored, caught_up, passed) = (listener.clone(), listener.clone(), listener);
        let summary = self.vault.store.subscribe(vec![bunkerli_store::Dep::Summary], move || stored.changed());
        let mut listening = bunkerli_app::jobs::gate::JobGate::listen(&*sync.caught_up, Arc::new(move || caught_up.changed()));
        let vault = Arc::downgrade(&self.vault);
        listening.push(sync.passed.add(Arc::new(move || {
            let Some(vault) = vault.upgrade() else { return };
            let notice = vault.sync.last_merge_notice.lock().unwrap().is_some();
            if notice || bunkerli_app::signed_out::is_marked(&vault.session.root, &vault.session.vault_id) {
                passed.changed();
            }
        })));
        *self.status_watch.lock().unwrap() = Some((summary, listening));
    }

    pub fn unwatch_status(&self) {
        self.status_watch.lock().unwrap().take();
    }

    /// Whether the app is in front: away from it the server is asked for other devices' changes
    /// less and less often, and coming back asks at once.
    pub fn set_active(&self, active: bool) {
        self.vault.sync.set_active(active);
    }

    /// What the operations queue is doing, for the debug panel on Sync: open and failed operations,
    /// unfinished steps, what waiting steps wait for, the failed operations and the upload batches.
    /// Every app's operations, not just this one's.
    pub async fn store_diagnostics(self: Arc<Self>) -> Result<Vec<StoreDiagnosticsSection>, ApiError> {
        crate::blocking(move || {
            let field = |(key, value): (&String, &serde_json::Value)| StoreDiagnosticsField {
                key: key.clone(),
                value: match value {
                    serde_json::Value::Null => None,
                    serde_json::Value::String(s) => Some(s.clone()),
                    v => Some(v.to_string()),
                },
            };
            Ok(self
                .vault
                .queue
                .diagnostics()?
                .into_iter()
                .map(|(name, rows)| StoreDiagnosticsSection { name, rows: rows.iter().filter_map(|r| r.as_object()).map(|r| r.iter().map(field).collect()).collect() })
                .collect())
        })
        .await
    }

    /// "Resolved a sync conflict — …" once after a merge that made conflicted copies.
    pub async fn take_merge_notice(self: Arc<Self>) -> Option<String> {
        crate::blocking(move || {
            self.vault.sync.last_merge_notice.lock().unwrap().take()
        })
        .await
    }

    /// Index entries a merge resolved by keeping one side, each as its index path, cleared as they are read.
    pub fn take_index_conflicts(&self) -> Vec<Vec<String>> {
        std::mem::take(&mut *self.vault.sync.index_conflicts.lock().unwrap()).into_iter().map(|n| n.index_path).collect()
    }

    /// The host tells the core whether uploads may go (Wi-Fi only) and whether the device is online.
    pub fn set_connection(&self, online: Option<bool>, uploads_allowed: Option<bool>) {
        let _ = self.vault.ops.set_conditions(online, uploads_allowed, None);
    }

    pub fn device_settings(&self) -> DeviceSettingsInfo {
        (&self.device.value()).into()
    }

    /// Reads this device's settings again, as another app may have changed them; true when they did.
    pub async fn reload_device_settings(self: Arc<Self>) -> bool {
        crate::blocking(move || {
            let changed = self.device.reload();
            if changed {
                bunkerli_app::jobs::gate::PowerPolicy::instance().set_conserve_setting(self.device.value().conserve_on_battery);
                self.vault.previews.set_limit(self.device.value().preview_cache_limit.max(0) as u64);
            }
            changed
        })
        .await
    }

    pub fn set_device_settings(&self, info: DeviceSettingsInfo) {
        bunkerli_app::jobs::gate::PowerPolicy::instance().set_conserve_setting(info.conserve_on_battery);
        if info.preview_cache_limit != self.device.value().preview_cache_limit {
            self.vault.previews.set_limit(info.preview_cache_limit.max(0) as u64);
        }
        let _ = self.device.update(|s| LocalDeviceSettings {
            pause_sync_on_hotspot: info.pause_sync_on_hotspot,
            show_hidden_library: info.show_hidden_library,
            disable_hdr: info.disable_hdr,
            show_stack_suggestions: info.show_stack_suggestions,
            preview_cache_limit: info.preview_cache_limit,
            upload_only_on_wifi: info.upload_only_on_wifi,
            conserve_on_battery: info.conserve_on_battery,
            mirror_from_device: info.mirror_from_device,
            mirror_background: info.mirror_background,
            welcomed_photos: info.welcomed_photos,
            welcomed_files: info.welcomed_files,
            warn_about_archives: info.warn_about_archives,
            files_location: info.files_location,
            ..s.clone()
        });
    }

    /// The account's storage and this month's traffic against their limits (a network round trip).
    pub async fn account_usage(self: Arc<Self>) -> Result<AccountUsageInfo, ApiError> {
        crate::blocking(move || {
            let info = bunkerli_core::blobs::runtime().block_on(self.vault.session.client.account()).map_err(|e| ApiError::Failed { message: e.to_string() })?;
            let u = info.usage;
            self.storage_read(u.storage_used_bytes as i64, u.storage_limit_bytes as i64);
            Ok(AccountUsageInfo { storage_used: u.storage_used_bytes as i64, storage_limit: u.storage_limit_bytes as i64, traffic_used: u.traffic_in_bytes as i64 + u.traffic_out_bytes as i64, traffic_limit: u.traffic_limit_bytes as i64, recovery_created_at: info.recovery_created_at })
        })
        .await
    }

    /// Whether the files at `paths` would pass the account's storage limit, from the server's
    /// count (the last one read when it cannot be reached; none read: assumed to fit).
    pub async fn upload_shortfall(self: Arc<Self>, paths: Vec<String>) -> Option<UploadShortfall> {
        crate::blocking(move || {
            let (files, needed) = files_size(&paths, self.kind == AppKind::Photos);
            let (used, limit) = self.storage_now()?;
            let unsent = bunkerli_core::primitives::unsent_blob_bytes(&self.vault.session.core_store).unwrap_or(0);
            let left = (limit - used - unsent).max(0);
            (needed > left).then_some(UploadShortfall { files, needed, left, used, limit })
        })
        .await
    }

    /// Whether the account has (next to) no room left, so device backup is not offered.
    pub async fn vault_full(self: Arc<Self>) -> bool {
        crate::blocking(move || {
            self.storage_now().is_some_and(|(used, limit)| limit - used < FULL_MARGIN)
        })
        .await
    }

    /// Uploads that waited for storage try again (the person freed space or raised the limit).
    pub async fn retry_full_storage(self: Arc<Self>) {
        crate::blocking(move || {
            let _ = self.vault.ops.set_storage_full(false);
        })
        .await
    }

    /// Whether `job` could not finish because the account's storage is full, and the person has
    /// not dismissed that at the current local head.
    pub async fn storage_notice(self: Arc<Self>, job: BackgroundJob) -> bool {
        crate::blocking(move || {
            let head = self.vault.local_root().ok().flatten();
            self.vault.jobs.store.storage_notice(job.name(), head.as_deref())
        })
        .await
    }

    /// Hides `job`'s storage notice until the local head moves on.
    pub async fn dismiss_storage_notice(self: Arc<Self>, job: BackgroundJob) {
        crate::blocking(move || {
            let head = self.vault.local_root().ok().flatten();
            self.vault.jobs.store.dismiss_storage_notice(job.name(), head.as_deref());
            self.vault.jobs.notify();
        })
        .await
    }

    pub async fn cache_usage(self: Arc<Self>) -> CacheUsage {
        crate::blocking(move || {
            fn walk(dir: &std::path::Path, bytes: &mut u64, files: &mut u64) {
                let Ok(entries) = std::fs::read_dir(dir) else { return };
                for e in entries.flatten() {
                    match e.metadata() {
                        Ok(m) if m.is_dir() => walk(&e.path(), bytes, files),
                        Ok(m) => {
                            *bytes += m.len();
                            *files += 1;
                        }
                        _ => {}
                    }
                }
            }
            let (mut bytes, mut files) = (0, 0);
            for dir in [self.vault.session.dir.join("previews"), self.vault.session.dir.join("browse")] {
                walk(&dir, &mut bytes, &mut files);
            }
            CacheUsage { bytes, files }
        })
        .await
    }

    pub async fn clear_cache(self: Arc<Self>) -> Result<(), ApiError> {
        crate::blocking(move || {
            self.vault.previews.clear().map_err(failed)
        })
        .await
    }

    /// Starts the background jobs and the mirrors.
    pub fn start_jobs(&self) {
        if self.vault.read_only {
            return;
        }
        self.vault.jobs.start();
        let mirrors = self.mirrors.clone();
        bunkerli_core::blobs::runtime().spawn(async move { mirrors.start().await });
    }

    /// Runs `job` now, past its power checks, for one pass (pull to refresh). Returns once the job
    /// has taken it up (begun, or found nothing to do, or something holds it), or when `ticket`
    /// is cancelled; the screen follows the rest through the job's status. Slow: off the main
    /// thread.
    pub async fn run_job_now(self: Arc<Self>, job: BackgroundJob, ticket: Arc<CancelTicket>) {
        crate::blocking(move || {
            let (jobs, cancel) = (self.vault.jobs.clone(), ticket.cancel.clone());
            bunkerli_core::blobs::runtime().block_on(async move { jobs.run_now_and_wait(job.name(), &cancel).await });
        })
        .await
    }

    /// Whether any job wants processing windows from the system while the app is not open (iOS).
    pub fn wants_background_window(&self) -> bool {
        !self.vault.read_only && self.vault.jobs.wants_background()
    }

    /// A processing window the system gave the app: every job runs once past its power checks,
    /// then waits up to five minutes for this device's changes to reach the server. Returns then,
    /// or when `ticket` is cancelled (the window is ending), after stopping the jobs between
    /// items. Slow: off the main thread.
    pub async fn run_background_window(self: Arc<Self>, ticket: Arc<CancelTicket>) {
        crate::blocking(move || {
            if self.vault.read_only {
                return;
            }
            let (vault, cancel) = (self.vault.clone(), ticket.cancel.clone());
            bunkerli_core::blobs::runtime().block_on(async move { vault.run_background_window(&cancel).await });
        })
        .await
    }

    /// Tells `listener` how far each pass of `job` has got and when it ends (it ran, and is no
    /// longer running).
    pub fn watch_job(&self, job: BackgroundJob, listener: Arc<dyn JobListener>) -> Arc<JobWatch> {
        let jobs = Arc::downgrade(&self.vault.jobs);
        let name = job.name();
        let was = Mutex::new(self.vault.jobs.status_of(name));
        let listening = self.vault.jobs.listen(Arc::new(move || {
            let Some(jobs) = jobs.upgrade() else { return };
            let now = jobs.status_of(name);
            let before = std::mem::replace(&mut *was.lock().unwrap(), now.clone());
            if let (JobState::Running, Some((done, total))) = (now.state, now.progress) {
                if before.progress != now.progress {
                    listener.progressed(done as u64, total as u64);
                }
            }
            if before.state == JobState::Running && now.state != JobState::Running {
                listener.ended();
            }
        }));
        Arc::new(JobWatch { listening: Mutex::new(Some(listening)) })
    }

    /// Tells `listener` how many of the server's new commits the running catch-up has taken in,
    /// of how many (counted within that catch-up; only when it takes them in one at a time), and
    /// when it ends.
    pub fn watch_catch_up(&self, listener: Arc<dyn JobListener>) -> Arc<JobWatch> {
        let gate = Arc::downgrade(&self.vault.sync.caught_up);
        let was = Mutex::new((self.vault.sync.caught_up.state(), self.vault.sync.caught_up.progress()));
        let listening = self.vault.sync.caught_up.watch(Arc::new(move || {
            let Some(gate) = gate.upgrade() else { return };
            let now = (gate.state(), gate.progress());
            let before = std::mem::replace(&mut *was.lock().unwrap(), now);
            if let Some((done, total)) = now.1 {
                if before.1 != now.1 {
                    listener.progressed(done, total);
                }
            }
            if before.0 == CatchUp::Applying && now.0 != CatchUp::Applying {
                listener.ended();
            }
        }));
        Arc::new(JobWatch { listening: Mutex::new(Some(listening)) })
    }

    /// The power state the system reports: on the battery, and in Low Power Mode.
    pub fn set_power_state(&self, on_battery: bool, low_power: bool) {
        bunkerli_app::jobs::gate::PowerPolicy::instance().set(on_battery, low_power);
    }

    /// Changes the account's password; the account's other devices are signed out.
    pub async fn change_password(self: Arc<Self>, current: String, new: String) -> Result<(), ApiError> {
        crate::blocking(move || {
            self.vault.session.change_password(&current, &new).map_err(failed)?;
            self.mirrors.account_keys_changed(&self.vault.jobs.store);
            Ok(())
        })
        .await
    }

    /// Whether `password` is the account's (slow: it is stretched with Argon2). A wrong one is an
    /// error saying "The password is wrong.".
    pub async fn check_password(self: Arc<Self>, password: String) -> Result<(), ApiError> {
        crate::blocking(move || self.vault.session.check_password(&password).map_err(failed)).await
    }

    /// Makes a new recovery phrase, replacing any before, and returns its 12 words to be shown once
    /// (slow: the password is stretched with Argon2). A wrong password is an error saying "The
    /// password is wrong.".
    pub async fn create_recovery_phrase(self: Arc<Self>, password: String) -> Result<Vec<String>, ApiError> {
        crate::blocking(move || {
            let words = self.vault.session.create_recovery_phrase(&password).map_err(failed)?;
            self.mirrors.account_keys_changed(&self.vault.jobs.store);
            Ok(words)
        })
        .await
    }

    /// Deletes this vault's data on this device, its offline files too, once its work has ended.
    /// The caller has forgotten the account's session; the vault cannot be used after.
    pub async fn delete_signed_out(self: Arc<Self>) -> Result<(), ApiError> {
        for source in self.imports.sources() {
            source.controller.stop();
        }
        self.close_mirror();
        bunkerli_core::blobs::runtime()
            .spawn(async move { self.vault.delete_signed_out().await })
            .await
            .map_err(|e| message(&e.to_string()))?
            .map_err(|e| message(&e.to_string()))
    }

    /// Whether this account was signed out on this device by another process (the other app).
    pub async fn signed_out(self: Arc<Self>) -> bool {
        crate::blocking(move || !self.vault.read_only && bunkerli_app::signed_out::is_marked(&self.vault.session.root, &self.vault.session.vault_id)).await
    }

    /// The folder of this vault's data on this device.
    pub fn local_data_dir(&self) -> String {
        self.vault.session.dir.to_string_lossy().into_owned()
    }
}
