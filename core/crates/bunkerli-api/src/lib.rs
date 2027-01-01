#![cfg(not(target_arch = "wasm32"))]
//! The surface every native UI uses. Defined once here; UniFFI generates the Swift and C#
//! bindings from it.

use std::sync::Arc;

use std::collections::HashMap;
use std::sync::Mutex;

use bunkerli_store::{Dep, KeyRange, LockGuard, OpenOptions, Store, Subscription, VaultLock};

uniffi::setup_scaffolding!();

/// Runs an `async` export's work on the core runtime's blocking pool. UniFFI polls an export's
/// future on the thread that called it, which may be the UI thread, so the work must not run in
/// the future itself. `sync-exports.txt` lists the exports that stay synchronous.
pub async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    match bunkerli_core::blobs::runtime().spawn_blocking(work).await {
        Ok(value) => value,
        Err(e) => std::panic::resume_unwind(e.into_panic()),
    }
}

/// Waits for an `async` export on this thread, for Rust callers already off the UI thread (the
/// tests, the bench, the Windows cloud files host).
pub trait Wait: std::future::Future + Sized {
    fn wait(self) -> Self::Output {
        struct Unpark(std::thread::Thread);
        impl std::task::Wake for Unpark {
            fn wake(self: Arc<Self>) {
                self.0.unpark()
            }
        }
        let waker = std::task::Waker::from(Arc::new(Unpark(std::thread::current())));
        let mut cx = std::task::Context::from_waker(&waker);
        let mut future = std::pin::pin!(self);
        loop {
            if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut cx) {
                return value;
            }
            std::thread::park();
        }
    }
}

impl<F: std::future::Future> Wait for F {}

mod foreign;
pub use foreign::*;
mod core_api;
#[cfg(test)]
#[path = "../../bunkerli-client/tests/backend/mod.rs"]
#[allow(dead_code)]
mod test_backend;
mod mirror_browse_api;
pub use core_api::*;
pub use mirror_browse_api::*;
mod photos;
pub use photos::*;
mod geo_api;
mod trips_api;
mod people_api;
mod deleted_api;
mod device_backup_api;
mod search_api;
mod sync_api;
mod shares_api;
mod duplicates_api;
mod compare_api;
mod imports_api;
mod logging;
pub use logging::*;
mod history_api;
mod catch_up_api;
pub use geo_api::*;
pub use trips_api::*;
pub use history_api::*;
pub use catch_up_api::*;
pub use deleted_api::*;
pub use sync_api::*;
pub use people_api::*;
pub use device_backup_api::*;
pub use search_api::*;
pub use duplicates_api::*;
pub use compare_api::*;
pub use imports_api::*;
pub use shares_api::{described, MadeLinkInfo, NewShareInfo, ShareTargetInfo, SharedFileInfo, SharedLinkInfo};

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum ApiError {
    #[error("{message}")]
    Failed { message: String },
    #[error("cancelled")]
    Cancelled,
}

impl From<bunkerli_store::Error> for ApiError {
    fn from(e: bunkerli_store::Error) -> Self {
        match e {
            bunkerli_store::Error::Cancelled => ApiError::Cancelled,
            other => ApiError::Failed { message: other.to_string() },
        }
    }
}

#[uniffi::remote(Record)]
pub struct KeyRange {
    pub from: Option<String>,
    pub to: Option<String>,
}

/// What a live query depends on (defined once, in `bunkerli-store`).
#[uniffi::remote(Enum)]
pub enum Dep {
    Head { root: String },
    Tree { root: String, path: Vec<String> },
    Status { root: String, path: Vec<String> },
    Table { table: String, range: KeyRange },
    Summary,
    Progress { op: String },
}

/// A live query's subscription; cancel it (or let it go) when the view is no longer visible.
#[derive(uniffi::Object)]
pub struct LiveSubscription {
    inner: std::sync::Mutex<Option<Subscription>>,
}

#[uniffi::export]
impl LiveSubscription {
    pub fn cancel(&self) {
        self.inner.lock().unwrap().take();
    }
}

#[derive(uniffi::Object)]
pub struct BunkerliStore {
    store: Store,
    locks: VaultLock,
    leading: Mutex<HashMap<String, LockGuard>>,
}

#[uniffi::export]
impl BunkerliStore {
    #[uniffi::constructor]
    pub fn open(vault_dir: String) -> Result<Arc<BunkerliStore>, ApiError> {
        let dir = std::path::PathBuf::from(&vault_dir);
        let store = Store::open(&dir.join("store.sqlite3"), OpenOptions::default())?;
        let locks = VaultLock::new(&dir)?;
        Ok(Arc::new(BunkerliStore { store, locks, leading: Mutex::new(HashMap::new()) }))
    }

    pub fn subscribe(&self, deps: Vec<Dep>, listener: Arc<dyn ChangeListener>) -> Arc<LiveSubscription> {
        let sub = self.store.subscribe(deps, move || listener.changed());
        Arc::new(LiveSubscription { inner: std::sync::Mutex::new(Some(sub)) })
    }

    /// Reads what other processes committed since the last call. The platform calls this when
    /// its change signal arrives.
    pub fn catch_up(&self) -> Result<u64, ApiError> {
        Ok(self.store.catch_up()? as u64)
    }

    pub fn data_version(&self) -> Result<i64, ApiError> {
        Ok(self.store.data_version()?)
    }

    pub fn is_read_only(&self) -> bool {
        self.store.read_only()
    }

    /// Whether this process now holds the lock for `kind` of background work.
    pub fn try_lead(&self, kind: String) -> Result<bool, ApiError> {
        let mut leading = self.leading.lock().unwrap();
        if leading.contains_key(&kind) {
            return Ok(true);
        }
        match self.locks.try_acquire(&kind)? {
            Some(guard) => {
                leading.insert(kind, guard);
                Ok(true)
            }
            None => Ok(false),
        }
    }

    pub fn stop_leading(&self, kind: String) {
        self.leading.lock().unwrap().remove(&kind);
    }

    /// Records a change to `table`'s `key` so subscribers hear of it (used by tests and tools).
    pub fn touch_table(&self, table: String, key: String) -> Result<(), ApiError> {
        self.store.write(|tx| {
            tx.table(&table, KeyRange::key(&key));
            Ok(())
        })?;
        Ok(())
    }
}
