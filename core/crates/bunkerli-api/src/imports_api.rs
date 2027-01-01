//! The Imports screen and the screens of each import (`ImportSourcesScreen`, `ImportScreenFrame`):
//! what is under way, what has ended, and the figures, files and problems of a run.

use crate::foreign::*;
use std::sync::Arc;

use bunkerli_app::imports::{ImportController, ImportEnd, ImportFileState, ImportRecord, ImportStage};
use bunkerli_photos::imports::hub::PhotoImports;

use crate::{ApiError, LibraryListener, PhotosApp, VaultCore};

#[derive(Clone, Debug, uniffi::Record)]
pub struct ImportSourceInfo {
    pub owner: String,
    pub label: String,
    pub startable: bool,
}

/// One import that has ended.
#[derive(Clone, Debug, uniffi::Record)]
pub struct ImportRecordInfo {
    pub id: String,
    pub owner: String,
    pub source: String,
    pub title: String,
    pub detail: String,
    pub ended_ms: i64,
    /// "finished", "stopped" or "failed".
    pub outcome: String,
    pub imported: u64,
    pub already_there: u64,
    pub failed: u64,
    pub bytes: u64,
    pub error: Option<String>,
    pub can_retry: bool,
}

/// A file an import is working on right now.
#[derive(Clone, Debug, uniffi::Record)]
pub struct ImportFileInfo {
    pub name: String,
    /// "downloading", "preparing", "enriching", "chunking", "uploading" or "failed".
    pub state: String,
    /// How far through its current step, when that is known.
    pub fraction: Option<f64>,
    pub error: Option<String>,
}

/// An import as its screens show it.
#[derive(Clone, Debug, uniffi::Record)]
pub struct ImportStateInfo {
    pub owner: String,
    pub source: String,
    pub title: String,
    /// "idle", "running" or "done".
    pub stage: String,
    pub stopping: bool,
    pub discovering: bool,
    pub measurable: bool,
    pub files_done: u64,
    pub files_total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub imported: u64,
    pub already_there: u64,
    pub failed: u64,
    pub sent: u64,
    pub note: Option<String>,
    pub fraction: f64,
    pub workers: u32,
    pub max_workers: u32,
    pub error: Option<String>,
    pub stopped: bool,
    /// "finished", "stopped" or "failed".
    pub outcome: String,
    pub problems: Vec<String>,
    pub files: Vec<ImportFileInfo>,
    pub last_record: Option<ImportRecordInfo>,
    /// Figures of its own for the result: label and value.
    pub extra: Vec<ImportStatInfo>,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct ImportStatInfo {
    pub label: String,
    pub value: String,
}

fn outcome_name(end: ImportEnd) -> String {
    end.name().into()
}

fn record_info(record: &ImportRecord, controller: &ImportController) -> ImportRecordInfo {
    ImportRecordInfo {
        id: record.id.clone(),
        owner: controller.owner(),
        source: record.source.clone(),
        title: record.title.clone().unwrap_or_else(|| record.source.clone()),
        detail: record.detail.clone(),
        ended_ms: record.ended_at_ms,
        outcome: outcome_name(record.shown_outcome()),
        imported: record.imported,
        already_there: record.already_there,
        failed: record.failed,
        bytes: record.bytes,
        error: record.error.clone(),
        can_retry: controller.work().can_retry(record),
    }
}

fn state_info(c: &ImportController) -> ImportStateInfo {
    let f = c.figures();
    let files = c
        .files()
        .iter()
        .map(|row| {
            let share = |part: u64, whole: u64| (whole > 0).then(|| (part as f64 / whole as f64).clamp(0.0, 1.0));
            let fraction = match row.state {
                ImportFileState::Downloading => row.size.and_then(|size| share(row.bytes.unwrap_or(0), size)),
                ImportFileState::Chunking => row.upload.and_then(|u| share(u.chunked.max(0) as u64, u.chunk_total.max(0) as u64)),
                ImportFileState::Uploading => row.upload.and_then(|u| share(u.sent.max(0) as u64, u.to_send.max(0) as u64)),
                _ => None,
            };
            let state = match row.state {
                ImportFileState::Downloading => "downloading",
                ImportFileState::Preparing => "preparing",
                ImportFileState::Enriching => "enriching",
                ImportFileState::Chunking => "chunking",
                ImportFileState::Uploading => "uploading",
                ImportFileState::Failed => "failed",
            };
            ImportFileInfo { name: row.name.clone(), state: state.into(), fraction, error: row.error.clone() }
        })
        .collect();
    ImportStateInfo {
        owner: c.owner(),
        source: c.source_name(),
        title: c.title(),
        stage: match c.stage() {
            ImportStage::Idle => "idle",
            ImportStage::Running => "running",
            ImportStage::Done => "done",
        }
        .into(),
        stopping: c.is_stopping(),
        discovering: f.discovering,
        measurable: f.measurable(),
        files_done: f.files_done,
        files_total: f.files_total,
        bytes_done: f.bytes_done,
        bytes_total: f.bytes_total,
        imported: f.imported,
        already_there: f.already_there,
        failed: f.failed,
        sent: c.sent_count(),
        note: f.note.clone(),
        fraction: c.fraction(),
        workers: c.workers() as u32,
        max_workers: c.max_workers() as u32,
        error: c.error(),
        stopped: c.stopped(),
        outcome: outcome_name(c.outcome()),
        problems: c.problems(),
        files,
        last_record: c.last_record().map(|r| record_info(&r, c)),
        extra: c.extra_stats().into_iter().map(|(label, value)| ImportStatInfo { label, value }).collect(),
    }
}

impl VaultCore {
    pub(crate) fn import_controller(&self, owner: &str) -> Result<Arc<ImportController>, ApiError> {
        self.imports.controller(owner).ok_or(ApiError::Failed { message: format!("no import from {owner}") })
    }
}

#[uniffi::export]
impl VaultCore {
    /// Calls `listener` whenever an import's progress or the list of past imports changes.
    /// Tells `listener` when an import changed: at once for the first change, then at most every
    /// 500 ms, with the last change of a burst always passed on. Stops with `unwatch_imports`.
    pub fn watch_imports(&self, listener: Arc<dyn LibraryListener>) {
        let throttle = bunkerli_app::throttle::Throttle::new(std::time::Duration::from_millis(500), move || listener.changed());
        let mut watching = self.imports_watch.lock().unwrap();
        *watching = self
            .imports
            .sources()
            .iter()
            .map(|source| {
                let t = throttle.clone();
                source.controller.listen(Arc::new(move || t.hit()))
            })
            .collect();
    }

    pub fn unwatch_imports(&self) {
        self.imports_watch.lock().unwrap().clear();
    }

    pub async fn import_sources(self: Arc<Self>) -> Vec<ImportSourceInfo> {
        crate::blocking(move || {
            self.imports.sources().iter().map(|s| ImportSourceInfo { owner: s.controller.owner(), label: s.label.clone(), startable: s.startable }).collect()
        })
        .await
    }

    /// The imports under way or just finished (not yet dismissed).
    pub async fn imports_current(self: Arc<Self>) -> Vec<ImportStateInfo> {
        crate::blocking(move || {
            self.imports
                .sources()
                .iter()
                .filter(|s| s.controller.is_running() || (s.controller.stage() == ImportStage::Done && s.controller.last_record().is_none()))
                .map(|s| state_info(&s.controller))
                .collect()
        })
        .await
    }

    /// Every import that has ended, newest first.
    pub async fn imports_past(self: Arc<Self>) -> Vec<ImportRecordInfo> {
        crate::blocking(move || {
            self.imports.past().iter().map(|(record, controller)| record_info(record, controller)).collect()
        })
        .await
    }

    pub async fn import_state(self: Arc<Self>, owner: String) -> Result<ImportStateInfo, ApiError> {
        crate::blocking(move || {
            Ok(state_info(self.import_controller(&owner)?.as_ref()))
        })
        .await
    }

    pub async fn import_stop(self: Arc<Self>, owner: String) -> Result<(), ApiError> {
        crate::blocking(move || {
            self.import_controller(&owner)?.stop();
            Ok(())
        })
        .await
    }

    /// Clears a finished run so the form comes back.
    pub async fn import_dismiss(self: Arc<Self>, owner: String) -> Result<(), ApiError> {
        crate::blocking(move || {
            self.import_controller(&owner)?.dismiss();
            Ok(())
        })
        .await
    }

    pub async fn import_set_workers(self: Arc<Self>, owner: String, workers: u32) -> Result<(), ApiError> {
        crate::blocking(move || {
            self.import_controller(&owner)?.set_workers(workers as usize);
            Ok(())
        })
        .await
    }
}

pub struct ForeignSecrets(pub Arc<dyn SecretVault>);

impl bunkerli_app::imports::secrets::SecretStore for ForeignSecrets {
    fn read(&self) -> Option<String> {
        self.0.read()
    }

    fn write(&self, value: Option<String>) {
        self.0.write(value)
    }
}

/// What the Immich form remembers between runs.
#[derive(Clone, Debug, uniffi::Record)]
pub struct ImmichSavedInfo {
    pub server_url: String,
    pub api_key: String,
    pub email: String,
}

/// How to sign in to Immich: with an API key, or with an email and password (and the locked
/// folder's PIN, to import it).
#[derive(Clone, Debug, uniffi::Record)]
pub struct ImmichConnectInfo {
    pub server_url: String,
    /// "key" or "login".
    pub mode: String,
    pub api_key: String,
    pub email: String,
    pub password: String,
    pub pin: Option<String>,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct ImmichAlbumInfo {
    pub id: String,
    pub name: String,
    pub asset_count: u64,
}

/// What to bring in from the connected Immich.
#[derive(Clone, Debug, uniffi::Record)]
pub struct ImmichBeginInfo {
    pub server_url: String,
    pub timeline: bool,
    pub archived: bool,
    pub locked: bool,
    pub albums: bool,
    /// The albums chosen; none means all.
    pub album_ids: Option<Vec<String>>,
    pub album_names: Option<Vec<String>>,
    pub pin: Option<String>,
    pub workers: u32,
}

impl PhotosApp {
    fn immich(&self) -> Result<Arc<bunkerli_photos::imports::immich::controller::ImmichImport>, ApiError> {
        self.imports.immich().ok_or(ApiError::Failed { message: "Immich imports are not set up".into() })
    }
}

fn immich_failed(e: impl std::fmt::Display) -> ApiError {
    ApiError::Failed { message: e.to_string() }
}

#[uniffi::export]
impl PhotosApp {
    /// Hands over the keychain item the importers keep their secrets in, which turns Immich on, and
    /// carries on an import that was under way when the app last stopped.
    pub fn set_secret_vault(&self, vault: Arc<dyn SecretVault>) {
        use bunkerli_app::imports::secrets::Secrets;
        let local = self.local.clone();
        let faces: Arc<dyn bunkerli_photos::importer::FaceImportHook> = self.face_hook.clone();
        let semantic: Arc<dyn bunkerli_photos::importer::SemanticImportHook> = self.semantic_hook.clone();
        let immich = bunkerli_photos::imports::immich::controller::ImmichImport::new(self.vault_app().clone(), Secrets(Arc::new(ForeignSecrets(vault))), Some(faces), Some(semantic), Arc::new(move || local.value().duplicates.enabled));
        self.imports.enable_immich(immich.clone());
        bunkerli_core::blobs::runtime().spawn(async move { immich.resume().await });
    }

    pub async fn immich_saved(self: Arc<Self>) -> Result<ImmichSavedInfo, ApiError> {
        crate::blocking(move || {
            let saved = self.immich()?.saved();
            Ok(ImmichSavedInfo { server_url: saved.server_url, api_key: saved.api_key, email: saved.email })
        })
        .await
    }

    /// Signs in and confirms the server is reachable; returns the account's name. Nothing is
    /// imported yet.
    pub async fn immich_connect(self: Arc<Self>, request: ImmichConnectInfo) -> Result<String, ApiError> {
        crate::blocking(move || {
            use bunkerli_photos::imports::immich::controller::ConnectAuth;
            let immich = self.immich()?;
            let auth = if request.mode == "login" {
                ConnectAuth::Login { email: request.email, password: request.password, pin: request.pin }
            } else {
                ConnectAuth::ApiKey(request.api_key)
            };
            bunkerli_core::blobs::runtime().block_on(async move { immich.connect(&request.server_url, auth).await }).map_err(immich_failed)
        })
        .await
    }

    /// The albums on the connected server.
    pub async fn immich_albums(self: Arc<Self>) -> Result<Vec<ImmichAlbumInfo>, ApiError> {
        crate::blocking(move || {
            let immich = self.immich()?;
            let albums = bunkerli_core::blobs::runtime().block_on(async move { immich.albums().await }).map_err(immich_failed)?;
            Ok(albums.into_iter().map(|a| ImmichAlbumInfo { id: a.id, name: a.name, asset_count: a.asset_count.max(0) as u64 }).collect())
        })
        .await
    }

    /// Lets go of the connection when the form is left without starting.
    pub fn immich_disconnect(&self) {
        if let Ok(immich) = self.immich() {
            immich.disconnect();
        }
    }

    /// Starts the import with the connection `immich_connect` made.
    pub async fn immich_begin(self: Arc<Self>, request: ImmichBeginInfo) -> Result<(), ApiError> {
        crate::blocking(move || {
            let immich = self.immich()?;
            let mut job = bunkerli_photos::imports::immich::job::ImmichJob::new(&self.vault_app().session.vault_id, &request.server_url);
            job.include_timeline = request.timeline;
            job.include_archived = request.archived;
            job.include_locked = request.locked;
            job.import_albums = request.albums;
            job.album_ids = request.album_ids;
            job.album_names = request.album_names;
            job.pin = request.pin.filter(|_| request.locked);
            job.workers = request.workers.clamp(1, 32) as usize;
            immich.begin_connected(job).map_err(immich_failed)
        })
        .await
    }

    /// The host of the server of the import that is under way or just ended.
    pub fn immich_host(&self) -> Option<String> {
        self.imports.immich().and_then(|i| i.server_host())
    }

    /// Continues a past import's failed files. False when its saved files or sign-in are gone.
    pub async fn import_retry(self: Arc<Self>, owner: String, record_id: String) -> Result<bool, ApiError> {
        crate::blocking(move || {
            let controller = self.core.import_controller(&owner)?;
            let Some(record) = controller.record_by_id(&record_id) else { return Ok(false) };
            match (owner.as_str(), self.imports.immich()) {
                ("immich", Some(immich)) => Ok(bunkerli_core::blobs::runtime().block_on(async move { immich.retry(&record).await })),
                _ => Ok(false),
            }
        })
        .await
    }
}

/// What a Takeout needs against what there is.
#[derive(Clone, Debug, uniffi::Record)]
pub struct TakeoutSize {
    pub bytes: i64,
    /// None when the server has not told this device yet.
    pub storage_left: Option<i64>,
}

#[uniffi::export]
impl PhotosApp {
    /// Turns on the imports that read this Mac's own files and Photos library (Google Photos,
    /// Apple Photos), and carries on any that was under way when the app last stopped.
    pub fn enable_mac_imports(&self) {
        use bunkerli_photos::imports::apple::ApplePhotosImport;
        use bunkerli_photos::imports::takeout::controller::TakeoutImport;
        let faces: Arc<dyn bunkerli_photos::importer::FaceImportHook> = self.face_hook.clone();
        let semantic: Arc<dyn bunkerli_photos::importer::SemanticImportHook> = self.semantic_hook.clone();
        let local = self.local.clone();
        let duplicates: Arc<dyn Fn() -> bool + Send + Sync> = Arc::new(move || local.value().duplicates.enabled);
        let takeout = TakeoutImport::new(self.vault_app().clone(), Some(faces.clone()), Some(semantic.clone()), duplicates.clone());
        let apple = ApplePhotosImport::new(self.vault_app().clone(), self.backup.library.clone(), Some(faces), Some(semantic), duplicates);
        self.imports.enable_mac_imports(takeout.clone(), apple.clone());
        takeout.resume();
        apple.resume();
    }

    /// How much a Takeout holds unpacked, and the storage the account has left for it.
    pub async fn takeout_size(self: Arc<Self>, zips: Vec<String>, folders: Vec<String>) -> Result<TakeoutSize, ApiError> {
        crate::blocking(move || {
            let bytes = bunkerli_photos::imports::takeout::source::takeout_size(&zips, &folders).map_err(|message| ApiError::Failed { message })?;
            let storage_left = self.core.storage_now().map(|(used, limit)| (limit - used).max(0));
            Ok(TakeoutSize { bytes: bytes.min(i64::MAX as u64) as i64, storage_left })
        })
        .await
    }

    /// Imports a Google Photos Takeout: zip files and/or folders it was unpacked into.
    pub async fn takeout_begin(self: Arc<Self>, zips: Vec<String>, folders: Vec<String>, include_archived: bool, import_albums: bool, workers: u32) -> Result<(), ApiError> {
        crate::blocking(move || {
            let takeout = self.imports.takeout().ok_or(ApiError::Failed { message: "Takeout imports are not set up".into() })?;
            takeout.begin(zips, folders, include_archived, import_albums, workers.clamp(1, 32) as usize);
            Ok(())
        })
        .await
    }

    /// Imports this Mac's Photos library.
    pub async fn apple_photos_begin(self: Arc<Self>, include_hidden: bool, include_edited: bool, import_albums: bool, workers: u32) -> Result<(), ApiError> {
        crate::blocking(move || {
            let apple = self.imports.apple().ok_or(ApiError::Failed { message: "Apple Photos imports are not set up".into() })?;
            apple.begin(include_hidden, include_edited, import_albums, workers.clamp(1, 32) as usize);
            Ok(())
        })
        .await
    }
}
