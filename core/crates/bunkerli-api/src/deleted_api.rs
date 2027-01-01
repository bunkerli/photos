//! Photos' Deleted section: the current library's deleted photos, read a page at a time from the
//! deletions index, restored or deleted for good.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use bunkerli_app::deleted_photos::DeletedPhotos;
use bunkerli_app::lost_found::DeletedItem;
use bunkerli_app::media_file::is_video_file;
use bunkerli_app::vault::VaultApp;

use crate::core_api::{failed, message};
use crate::{ApiError, PhotoInfo, PhotosApp};

/// A deleted photo as the grid shows it: `key` is its deletion's key, `captured_ms` when it was
/// deleted, `thumb` the thumbnail deleted with it (when read yet).
fn info_of(item: &DeletedItem, thumbs: &HashMap<String, String>) -> PhotoInfo {
    let deleted_ms = chrono::DateTime::parse_from_rfc3339(&item.deleted_at).ok().map(|t| t.timestamp_millis());
    PhotoInfo {
        key: item.key(),
        record_key: None,
        name: item.name().to_string(),
        original_hash: Some(item.entry.hash.clone()),
        size: item.entry.size.map(|s| s as i64),
        captured_ms: deleted_ms,
        wall_ms: deleted_ms,
        thumb: item.entry.id.as_ref().and_then(|id| thumbs.get(id).cloned()),
        favourite: false,
        is_live: false,
        is_video: is_video_file(item.name()),
        has_meta: false,
        quarter_turns: 0,
        is_pending: false,
        pending_status: None,
        pending_error: None,
        stack: None,
        stack_primary: false,
        stack_size: 1,
        latitude: None,
        longitude: None,
        is_hdr: false,
        hdr_checked: false,
    }
}

/// The Deleted section's list. While it is open the grid's thumbnail requests for its keys are
/// answered from the thumbnails deleted with the photos.
#[derive(uniffi::Object)]
pub struct DeletedPhotosHandle {
    list: Mutex<DeletedPhotos>,
    app: Arc<VaultApp>,
    thumbs: Arc<Mutex<HashMap<String, String>>>,
}

impl DeletedPhotosHandle {
    fn publish(&self, list: &DeletedPhotos) -> Vec<PhotoInfo> {
        let thumbs = list.thumbnails();
        let photos: Vec<PhotoInfo> = list.photos().iter().map(|p| info_of(p, &thumbs)).collect();
        *self.thumbs.lock().unwrap() = photos.iter().filter_map(|p| Some((p.key.clone(), p.thumb.clone()?))).collect();
        photos
    }
}

#[uniffi::export]
impl DeletedPhotosHandle {
    pub fn photos(&self) -> Vec<PhotoInfo> {
        let list = self.list.lock().unwrap();
        self.publish(&list)
    }

    pub fn exhausted(&self) -> bool {
        self.list.lock().unwrap().exhausted()
    }

    pub async fn load_more(self: Arc<Self>) -> Result<(), ApiError> {
        crate::blocking(move || {
            self.list.lock().unwrap().load_more().map_err(failed)
        })
        .await
    }

    /// Puts the photos back into the library, as one change. Returns how many.
    pub async fn restore(self: Arc<Self>, keys: Vec<String>) -> Result<u64, ApiError> {
        crate::blocking(move || {
            Ok(self.list.lock().unwrap().restore(&self.app, &keys).map_err(failed)? as u64)
        })
        .await
    }

    /// Whether the server allows deleting photos for good.
    pub fn can_purge(&self) -> bool {
        self.app.purger.allowed().unwrap_or(false)
    }

    /// Deletes the photos for good, as one operation: they leave the list at once.
    pub async fn purge(self: Arc<Self>, keys: Vec<String>) -> Result<(), ApiError> {
        crate::blocking(move || {
            self.list.lock().unwrap().purge(&self.app, &keys).map_err(failed)
        })
        .await
    }
}

#[uniffi::export]
impl PhotosApp {
    /// The current library's deleted photos: shown from the device's cache when the head has not
    /// moved, else read again from the deletions index.
    pub async fn open_deleted_photos(self: Arc<Self>) -> Result<Arc<DeletedPhotosHandle>, ApiError> {
        crate::blocking(move || {
            let index = self.deleted.clone().ok_or_else(|| message("deleted photos are not kept here"))?;
            let root = self.domain_now().library.lib.root.clone();
            let list = DeletedPhotos::open(index, root, self.vault.purger.purged.clone()).map_err(failed)?;
            Ok(Arc::new(DeletedPhotosHandle { list: Mutex::new(list), app: self.vault.clone(), thumbs: self.deleted_thumbs.clone() }))
        })
        .await
    }

    /// Brings the deletions index up to date with the commit log (slow the first time). True when
    /// it moved.
    pub async fn deleted_photos_catch_up(self: Arc<Self>) -> bool {
        crate::blocking(move || {
            self.deleted.as_ref().is_some_and(|d| d.catch_up(&|| true))
        })
        .await
    }
}
