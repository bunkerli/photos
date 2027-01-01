//! Importing an Immich library (`photos/lib/immich/`).

#[cfg(not(target_arch = "wasm32"))]
pub mod client;
#[cfg(not(target_arch = "wasm32"))]
pub mod controller;
#[cfg(not(target_arch = "wasm32"))]
pub mod importer;
#[cfg(not(target_arch = "wasm32"))]
pub mod job;
pub mod ledger;
pub mod sidecar;
