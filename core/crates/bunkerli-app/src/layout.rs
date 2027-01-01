//! Where the apps keep things in the vault, for the code every app shares (history, shares,
//! mirrors) as much as for Photos.

use crate::media_file::is_media_file;

pub const PHOTOS_FOLDER: &str = "Photos";
pub const LIBRARIES_FOLDER: &str = "Libraries";
pub const THUMBS_FOLDER: &str = ".thumbs";
pub const INDEX_NAME: &str = ".photos.v1";
pub const HIDDEN_LIBRARY: &str = "Hidden";

/// Whether `path` (from the vault's root) is inside the Hidden library.
pub fn in_hidden_library(path: &[String]) -> bool {
    path.len() > 3 && path[0] == PHOTOS_FOLDER && path[1] == LIBRARIES_FOLDER && path[2] == HIDDEN_LIBRARY
}

/// Original media files in the main library or a named library, excluding albums and companion
/// files in `.thumbs`, `.meta`, `.live`, faces, and people folders.
pub fn is_mirror_photo_path(path: &[String]) -> bool {
    path.last().is_some_and(|last| is_media_file(last))
        && ((path.len() == 2 && path[0] == PHOTOS_FOLDER) || (path.len() == 4 && path[0] == PHOTOS_FOLDER && path[1] == LIBRARIES_FOLDER))
}
