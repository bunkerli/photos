//! Second copies of the vault in stores the user owns (`mirror_service.dart`, `mirror_hub.dart`,
//! `mirror_models.dart`, `mirror_sync_job.dart`). The copying itself is `bunkerli_core::mirror`;
//! this is what an app adds: the sealed settings every device shares, when a device runs, how far
//! behind the copy is, and the job that runs it.

#[cfg(not(target_arch = "wasm32"))]
mod browse;
mod destination;
mod hub;
mod job;
#[cfg(not(target_arch = "wasm32"))]
pub mod opened;
mod service;

#[cfg(not(target_arch = "wasm32"))]
pub use browse::{browse_dir, connect_estimate, MirrorBrowse};
pub use destination::{MirrorBehind, MirrorDestination, MirrorLast, MirrorState, PACK_SIZES};
pub use hub::MirrorHub;
pub use job::{MirrorSyncJob, MIRROR_JOB};
pub use service::{MirrorEnv, MirrorError, MirrorService, MirrorView, OpenTarget};

use crate::layout::{is_mirror_photo_path, LIBRARIES_FOLDER, PHOTOS_FOLDER};

/// Server-stored indexes copied besides the trees of the commits.
pub const INDEX_NAMES: [&str; 4] = ["deleted.v1", "history.files.v3", "history.photos.v3", crate::purge::PURGED_INDEX];

/// What an app counts in the files a mirror lacks (the Photos app counts photos, not sidecars).
#[derive(Clone, Copy)]
pub struct ItemCount {
    pub matches_file: fn(&[String]) -> bool,
    pub may_contain_files: fn(&[String]) -> bool,
}

/// The folder of the vault root an app mirrors (`Files` or `Photos`), with its own lease and
/// control objects, and what it counts as an item.
#[derive(Clone)]
pub struct MirrorScope {
    pub name: String,
    pub items: Option<ItemCount>,
}

impl MirrorScope {
    pub fn files() -> MirrorScope {
        MirrorScope { name: crate::files::FILES_FOLDER.into(), items: None }
    }

    pub fn photos() -> MirrorScope {
        MirrorScope {
            name: PHOTOS_FOLDER.into(),
            items: Some(ItemCount {
                matches_file: is_mirror_photo_path,
                may_contain_files: |path| path.first().is_some_and(|f| f == PHOTOS_FOLDER) && (path.len() == 1 || (path[1] == LIBRARIES_FOLDER && path.len() <= 3)),
            }),
        }
    }
}
