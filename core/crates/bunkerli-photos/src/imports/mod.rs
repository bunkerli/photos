//! Photos' import sources (Immich, Google Photos Takeout, Apple Photos, dropped files) on the
//! import framework every app shares (`bunkerli_app::imports`).

pub mod apple;
pub mod dropped;
pub mod hub;
pub mod immich;
pub mod photo_import;
pub mod photo_importer;
pub mod takeout;
pub mod target;
