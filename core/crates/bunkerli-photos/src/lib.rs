//! The Photos app's domain: libraries, photo records and the projections the grid reads.

pub mod albums;
pub mod capture_time;
pub mod clip_stream;
pub mod device_backup;
pub mod device_overlay;
pub mod duplicate_check;
pub mod duplicate_merge;
pub mod keeper_verdict;
pub mod duplicates;
pub mod duplicates_service;
pub mod editor;
pub mod file_header;
pub mod faces;
pub mod faces_projection;
pub mod gazetteer;
pub mod geo;
pub mod hub;
pub mod image_compare;
pub mod importer;
pub mod imports;
pub mod library;
pub mod library_job;
pub mod library_view;
pub mod media;
pub mod model;
pub mod original_names;
pub mod people;
pub mod people_service;
pub mod photo_conflicts;
pub mod projections;
pub mod record;
pub mod seed;
pub mod semantic;
pub mod semantic_projection;
#[cfg(feature = "onnx")]
pub mod semantic_onnx;
pub mod semantic_search;
pub mod sidecars;
pub mod trip_cells_projection;
pub mod trip_labels;
pub mod trips;
pub mod xmp;

pub use bunkerli_app::layout::{INDEX_NAME, LIBRARIES_FOLDER, PHOTOS_FOLDER, THUMBS_FOLDER, is_mirror_photo_path};
pub use bunkerli_app::media_file::{is_image_file, is_media_file, is_valid_coordinate, is_video_file};

pub const ALBUMS_FOLDER: &str = "Albums";
pub const DUPES_INDEX_NAME: &str = ".dupes.v1";
pub const KEY_SEPARATOR: char = '\0';

pub mod flag {
    pub const FAVOURITE: i64 = 1;
    pub const LIVE: i64 = 2;
    pub const XMP: i64 = 4;
    pub const WALL_CLOCK: i64 = 8;
    pub const GEO_CHECKED: i64 = 16;
    pub const STACK_CHECKED: i64 = 32;
    pub const STACK_PRIMARY: i64 = 64;
    pub const ROTATE1: i64 = 128;
    pub const ROTATE2: i64 = 256;
    pub const HDR: i64 = 512;
    pub const HDR_CHECKED: i64 = 1024;
}


pub const MAX_TIME: i64 = 9_999_999_999_999;

pub use record::photo_record_key;

pub fn captured_ms_of_key(key: &str) -> i64 {
    key.split_once('/').and_then(|(t, _)| t.parse::<i64>().ok()).map(|n| MAX_TIME - n).unwrap_or(0)
}

pub fn record_id_of_key(key: &str) -> &str {
    key.split_once('/').map(|(_, id)| id).unwrap_or(key)
}

/// The clock and calendar a photo was taken by, as UTC-labelled milliseconds: the instant as
/// this device's clock shows it, unless the record says it already is a wall clock.
pub fn wall_ms_of(captured_ms: i64, wall_clock: bool) -> i64 {
    use chrono::TimeZone;
    let utc = chrono::DateTime::from_timestamp_millis(captured_ms).unwrap_or_default();
    if wall_clock {
        utc.timestamp_millis()
    } else {
        chrono::Local.from_utc_datetime(&utc.naive_utc()).naive_local().and_utc().timestamp_millis()
    }
}
