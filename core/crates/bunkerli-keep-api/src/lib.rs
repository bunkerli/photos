#![cfg(not(target_arch = "wasm32"))]
//! Keep's surface (files, Finder and the Files app, Nextcloud imports) over `bunkerli-api`, which
//! holds what every app shares. The Keep app links this library; it carries `bunkerli-api` too.

uniffi::setup_scaffolding!();

mod foreign;
pub use foreign::*;
mod finder_api;
mod keep;
mod nextcloud_api;
mod notes_api;
mod shares;
pub use finder_api::*;
pub use keep::*;
pub use nextcloud_api::*;
pub use notes_api::*;
