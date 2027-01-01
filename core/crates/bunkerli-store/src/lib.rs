//! The vault's local database: roots, edits, item statuses, operations, projections. Safe to
//! open from several processes at once (SQLite WAL, one writer at a time). Every committed
//! transaction records what it changed in the `change_log` table and tells this process's live
//! subscriptions at once; other processes learn of it by tailing the log. Nothing here batches
//! or delays a change.

//!
//! `change`, `hub`, the store, the schema and the ordered-table reads are portable. In the browser
//! the store has one connection (an OPFS VFS allows one per file), no change-log tailing and no
//! file locks (one tab owns the vault).

mod change;
mod edits;
mod hub;
pub mod ops;
pub mod projections;
pub mod live;
mod local_head;
mod lock;
mod ordered;
mod schema;
mod store;
#[cfg(not(target_arch = "wasm32"))]
pub mod across;

pub use ops::{COMMIT_NOTE_VAR, Queue as OpsQueue};
pub use change::{ChangeSet, Dep, KeyRange, Paths, path_key};
pub use hub::{Callback, Hub, Subscription};
pub use edits::*;
pub use local_head::LocalHead;
pub use lock::{LockGuard, VaultLock};
pub use bunkerli_crypto::{Error, Result};
pub use ordered::{ordered_count, ordered_position, ordered_window};
pub use schema::{Compat, SCHEMA_VERSION};
pub use store::{OpenOptions, Store, Tx, park_all, unpark_all};
