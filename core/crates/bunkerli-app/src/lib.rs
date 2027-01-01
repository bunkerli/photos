//! The app's logic over the store and the engine: the services every platform and both apps
//! share. Each app's own services are in its own crate (Photos' in `bunkerli_photos`).

mod drafter;
pub mod gate;
pub mod history;
pub mod history_events;
pub mod hidden_content;
pub mod grid;
pub mod deleted_photos;
pub mod files;
pub mod jobs;
pub mod listing;
pub mod lost_found;
pub mod merge;
#[cfg(not(target_arch = "wasm32"))]
pub mod mirror;
pub mod names;
pub mod previews;
pub mod purge;
pub mod loader;
pub mod session;
pub mod shares;
pub mod signed_out;
pub mod host;
pub mod imports;
pub mod kinds;
pub mod layout;
pub mod media_file;
pub mod settings;
pub mod suspension;
pub mod sync;
pub mod synced_settings;
pub mod system;
pub mod thumbnailer;
pub mod throttle;
pub mod undo;
pub mod uploads;
pub mod vault;

pub use drafter::CoreDrafter;
pub use session::VaultSession;
