//! Backing up this device's photo library (`DeviceBackupScreen`, the Settings rows, the timeline's
//! clean-up notice): the switches, where backup stands, and the library the host reads.

use crate::foreign::*;
use std::sync::Arc;

use bunkerli_photos::device_backup::{BackupConflict, DeviceAsset, DeviceAuthStatus, DeviceBackupStatus, DevicePhotoLibrary, DeviceResource};

use crate::{ApiError, LibraryListener, PhotosApp};

/// One photo or video of the device's library (`DeviceAsset`).
#[derive(Clone, Debug, uniffi::Record)]
pub struct DeviceAssetInfo {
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
    pub edited_file_name: Option<String>,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct DeviceAlbumInfo {
    pub id: String,
    pub title: String,
}

struct HostLibrary(Arc<dyn DevicePhotosHost>);

fn asset(info: DeviceAssetInfo) -> DeviceAsset {
    DeviceAsset {
        id: info.id,
        file_name: info.file_name,
        created_seconds: info.created_seconds,
        is_video: info.is_video,
        is_live_photo: info.is_live_photo,
        favorite: info.favorite,
        latitude: info.latitude,
        longitude: info.longitude,
        duration_seconds: info.duration_seconds,
        hidden: info.hidden,
        edited_file_name: info.edited_file_name,
    }
}

impl DevicePhotoLibrary for HostLibrary {
    fn authorization(&self, ask: bool) -> DeviceAuthStatus {
        auth_of(&self.0.authorization(ask))
    }

    fn albums(&self) -> Vec<bunkerli_photos::device_backup::DeviceAlbum> {
        self.0.albums().into_iter().map(|a| bunkerli_photos::device_backup::DeviceAlbum { id: a.id, title: a.title }).collect()
    }

    fn album_asset_ids(&self, id: &str) -> Vec<String> {
        self.0.album_asset_ids(id.into())
    }

    fn device_name(&self) -> Option<String> {
        Some(self.0.device_name()).filter(|n| !n.is_empty())
    }

    fn changes_since(&self, cursor_seconds: Option<f64>) -> Vec<DeviceAsset> {
        self.0.changes_since(cursor_seconds).into_iter().map(asset).collect()
    }

    fn all_assets(&self, include_hidden: bool) -> Vec<DeviceAsset> {
        self.0.all_assets(include_hidden).into_iter().map(asset).collect()
    }

    fn materialize(&self, id: &str, destination: &str, resource: DeviceResource) -> bool {
        let resource = match resource {
            DeviceResource::Original => "original",
            DeviceResource::LiveClip => "liveClip",
            DeviceResource::Edited => "edited",
        };
        self.0.materialize(id.into(), destination.into(), resource.into())
    }

    fn thumbnail(&self, id: &str, destination: &str) -> bool {
        self.0.thumbnail(id.into(), destination.into())
    }
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct BackupConflictInfo {
    pub asset_id: String,
    pub message: String,
    pub at_ms: i64,
}

/// Where backup stands, for its screen, the Settings rows and the clean-up notice.
#[derive(Clone, Debug, uniffi::Record)]
pub struct DeviceBackupInfo {
    pub enabled: bool,
    pub ask_to_clean_up: bool,
    /// "authorized", "limited", "denied", "notDetermined" or "unavailable".
    pub auth: String,
    /// "off", "needsPermission", "waiting", "watching" or "syncing".
    pub status: String,
    pub waiting_reason: Option<String>,
    pub found: u64,
    pub imported: u64,
    pub skipped: u64,
    pub failed: u64,
    pub error: Option<String>,
    pub conflicts: Vec<BackupConflictInfo>,
    /// The timeline may offer to delete backed-up photos from this device now.
    pub clean_up_due: bool,
    /// The device assets the last pass found backed up.
    pub clean_up_assets: Vec<String>,
}

/// A photo of the library and the device asset it was backed up from.
#[derive(Clone, Debug, uniffi::Record)]
pub struct DeviceAssetMatch {
    pub key: String,
    pub asset_id: String,
}

fn auth_of(text: &str) -> DeviceAuthStatus {
    match text {
        "authorized" => DeviceAuthStatus::Authorized,
        "limited" => DeviceAuthStatus::Limited,
        "notDetermined" => DeviceAuthStatus::NotDetermined,
        "unavailable" => DeviceAuthStatus::Unavailable,
        _ => DeviceAuthStatus::Denied,
    }
}

fn auth_text(auth: DeviceAuthStatus) -> &'static str {
    match auth {
        DeviceAuthStatus::Authorized => "authorized",
        DeviceAuthStatus::Limited => "limited",
        DeviceAuthStatus::Denied => "denied",
        DeviceAuthStatus::NotDetermined => "notDetermined",
        DeviceAuthStatus::Unavailable => "unavailable",
    }
}

fn status_text(status: DeviceBackupStatus) -> &'static str {
    match status {
        DeviceBackupStatus::Off => "off",
        DeviceBackupStatus::NeedsPermission => "needsPermission",
        DeviceBackupStatus::Waiting => "waiting",
        DeviceBackupStatus::Watching => "watching",
        DeviceBackupStatus::Syncing => "syncing",
    }
}

fn conflict(c: BackupConflict) -> BackupConflictInfo {
    BackupConflictInfo { asset_id: c.asset_id, message: c.message, at_ms: c.at_ms }
}

fn failed(e: impl std::fmt::Display) -> ApiError {
    ApiError::Failed { message: e.to_string() }
}

#[uniffi::export]
impl PhotosApp {
    /// Hands over the device's photo library with the access the host has now, and starts
    /// watching it if backup was left on.
    pub async fn start_device_backup(self: Arc<Self>, host: Arc<dyn DevicePhotosHost>, auth: String) {
        crate::blocking(move || {
            self.backup.library.set(Arc::new(HostLibrary(host)));
            self.backup.init(auth_of(&auth));
        })
        .await
    }

    /// Hands over the device's photo library for reading only (the Mac, where it is imported
    /// from but not backed up).
    pub fn set_device_photos(&self, host: Arc<dyn DevicePhotosHost>) {
        self.backup.library.set(Arc::new(HostLibrary(host)));
    }

    /// Turns backup on or off; `auth` is the access the host got when it asked.
    pub async fn set_device_backup(self: Arc<Self>, enabled: bool, auth: String) -> Result<(), ApiError> {
        crate::blocking(move || {
            bunkerli_core::blobs::runtime().block_on(self.backup.set_enabled(enabled, auth_of(&auth))).map_err(failed)
        })
        .await
    }

    /// The access the host has now (asked again when the app comes to the front).
    pub async fn set_device_access(self: Arc<Self>, auth: String) {
        crate::blocking(move || {
            self.backup.set_auth(auth_of(&auth));
        })
        .await
    }

    /// The device's library changed.
    pub fn device_library_changed(&self) {
        self.backup.library_changed();
    }

    /// The app came to the front: look for anything missed while it was away.
    pub async fn check_device_backup(self: Arc<Self>) {
        crate::blocking(move || {
            self.backup.check_now();
        })
        .await
    }

    pub async fn device_backup(self: Arc<Self>) -> DeviceBackupInfo {
        crate::blocking(move || {
            let snapshot = self.backup.snapshot();
            DeviceBackupInfo {
                enabled: snapshot.enabled,
                ask_to_clean_up: snapshot.ask_to_clean_up,
                auth: auth_text(snapshot.auth).into(),
                status: status_text(snapshot.status).into(),
                waiting_reason: snapshot.waiting_reason,
                found: snapshot.found as u64,
                imported: snapshot.imported as u64,
                skipped: snapshot.skipped as u64,
                failed: snapshot.failed as u64,
                error: snapshot.error,
                conflicts: snapshot.conflicts.into_iter().map(conflict).collect(),
                clean_up_due: self.backup.clean_up_due(),
                clean_up_assets: self.backup.clean_up_assets(),
            }
        })
        .await
    }

    /// Calls `listener` whenever backup's state changes, or what holds its job back.
    pub fn watch_device_backup(&self, listener: Arc<dyn LibraryListener>) {
        let (a, b) = (listener.clone(), listener);
        let caught_up = bunkerli_app::jobs::gate::JobGate::listen(self.vault_app().sync.caught_up.as_ref(), Arc::new(move || b.changed()));
        let mut watching = vec![self.backup.listen(Arc::new(move || a.changed()))];
        watching.extend(caught_up);
        *self.backup_watch.lock().unwrap() = watching;
    }

    pub fn unwatch_device_backup(&self) {
        self.backup_watch.lock().unwrap().clear();
    }

    pub fn set_ask_to_clean_up(&self, value: bool) -> Result<(), ApiError> {
        self.backup.set_ask_to_clean_up(value).map_err(failed)
    }

    /// Which device assets are in the vault for good, read again now (slow: call off the main
    /// thread).
    pub async fn find_clean_up_assets(self: Arc<Self>) -> Vec<String> {
        crate::blocking(move || {
            bunkerli_core::blobs::runtime().block_on(self.backup.find_clean_up_assets())
        })
        .await
    }

    pub async fn mark_clean_up_dismissed(self: Arc<Self>) -> Result<(), ApiError> {
        crate::blocking(move || {
            self.backup.mark_clean_up_dismissed().map_err(failed)
        })
        .await
    }

    pub async fn dismiss_backup_conflicts(self: Arc<Self>) {
        crate::blocking(move || {
            self.backup.dismiss_conflicts();
        })
        .await
    }

    /// The device assets the photos `keys` were backed up from, for deleting them from the device
    /// too (slow: call off the main thread). Empty unless backup is on.
    pub async fn device_assets_for(self: Arc<Self>, keys: Vec<String>) -> Vec<DeviceAssetMatch> {
        crate::blocking(move || {
            let photos = self.photos_of(&keys);
            let domain = self.domain_now();
            let ids: Vec<(String, Option<String>)> = photos.iter().map(|p| (p.key(), p.original.id.clone().or_else(|| p.record_id().map(str::to_string)))).collect();
            let by_key: std::collections::HashMap<String, Arc<bunkerli_photos::model::Photo>> = photos.iter().map(|p| (p.key(), p.clone())).collect();
            let sidecar = |key: &str| -> Option<String> {
                let photo = by_key.get(key).filter(|p| p.has_meta)?;
                let xml = domain.sidecars.read_raw(photo).ok()??;
                bunkerli_photos::xmp::parse_xmp_summary(&xml)?.device_asset_id
            };
            self.backup
                .device_assets_for(&ids, sidecar)
                .into_iter()
                .map(|(key, asset_id)| DeviceAssetMatch { key, asset_id })
                .collect()
        })
        .await
    }
}
