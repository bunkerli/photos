//! The vault's `Files` folder for an operating system's file provider (the macOS and iOS File
//! Provider extensions): `bunkerli_keep::finder` over the shared store, opened by the extension
//! itself so Finder works whether or not Keep is running. Every call blocks; the system hands each
//! request to a queue of its own.

use std::sync::{Arc, Mutex};

use bunkerli_keep::finder::{Finder, FinderItem, WriteMode};
use bunkerli_app::vault::VaultApp;
use bunkerli_core::blobs::runtime;
use bunkerli_store::Subscription;

use bunkerli_api::ChangeListener;
use bunkerli_api::{Credentials, resume_session};
use crate::keep::WorkTicket;

/// What went wrong, by `kind` (`auth`, `not_found`, `network`, `http`, `format`, `tampered`,
/// `io`, …) so the extension can tell the system the matching condition.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum FinderError {
    #[error("{kind}: {message}")]
    Failed { kind: String, status: u16, message: String },
    #[error("cancelled")]
    Cancelled,
}

impl From<bunkerli_crypto::Error> for FinderError {
    fn from(e: bunkerli_crypto::Error) -> Self {
        match e {
            bunkerli_crypto::Error::Cancelled => FinderError::Cancelled,
            bunkerli_crypto::Error::Http { status, message } => FinderError::Failed { kind: "http".into(), status, message },
            other => FinderError::Failed { kind: other.kind().into(), status: 0, message: other.to_string() },
        }
    }
}

impl From<bunkerli_api::ApiError> for FinderError {
    fn from(e: bunkerli_api::ApiError) -> Self {
        match e {
            bunkerli_api::ApiError::Cancelled => FinderError::Cancelled,
            bunkerli_api::ApiError::Failed { message } => {
                let kind = if message.contains("401") || message.to_lowercase().contains("unauthor") { "auth" } else { "format" };
                FinderError::Failed { kind: kind.into(), status: 0, message }
            }
        }
    }
}

/// A file whose thumbnail is asked for: where it is and its identity.
#[derive(Clone, Debug, uniffi::Record)]
pub struct FinderThumbnailKey {
    pub path: Vec<String>,
    pub id: String,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FinderItemInfo {
    pub path: Vec<String>,
    pub is_dir: bool,
    pub hash: Option<String>,
    pub id: Option<String>,
    pub size: Option<i64>,
    pub count: Option<i64>,
    pub modified: Option<i64>,
    pub created: Option<i64>,
    /// `pending`, `failed` or `conflicted`; none once it is on the server.
    pub status: Option<String>,
    pub error: Option<String>,
    pub parent_id: Option<String>,
    /// Moves when the content does, and only then (the same before and after encrypting).
    pub content_version: String,
}

impl From<FinderItem> for FinderItemInfo {
    fn from(i: FinderItem) -> Self {
        let content_version = i.content_version();
        FinderItemInfo {
            path: i.path,
            is_dir: i.is_dir,
            hash: i.hash,
            id: i.id,
            size: i.size,
            count: i.count,
            modified: i.modified,
            created: i.created,
            status: i.status,
            error: i.error,
            parent_id: i.parent_id,
            content_version,
        }
    }
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FinderDeleted {
    pub id: Option<String>,
    pub path: Vec<String>,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FinderChangesInfo {
    pub updated: Vec<FinderItemInfo>,
    pub deleted: Vec<FinderDeleted>,
    pub anchor: String,
}

/// The item written and, when it lost to a newer version (it went beside it as a conflicted
/// copy), the item kept at the path.
#[derive(Clone, Debug, uniffi::Record)]
pub struct FinderWritten {
    pub item: FinderItemInfo,
    pub kept: Option<FinderItemInfo>,
}

/// The pinned ("available offline") paths, the version of that list, and the paths unpinned lately.
#[derive(Clone, Debug, uniffi::Record)]
pub struct FinderPins {
    pub version: u64,
    pub paths: Vec<Vec<String>>,
    pub removed: Vec<Vec<String>>,
}

/// How a write treats what is already at the path.
#[derive(Clone, Debug, uniffi::Enum)]
pub enum FinderWriteMode {
    /// A new item: a free name beside what is there.
    Create,
    /// New content for the item whose content version was `base`.
    Replace { base: Option<String> },
    /// Offered again after the location was reset.
    Reimport,
}

#[derive(uniffi::Object)]
pub struct FinderVault {
    finder: Arc<Finder>,
    app: Arc<VaultApp>,
    vault_id: String,
    watch: Mutex<Option<Subscription>>,
}

/// Whether the provider keeps `name` out of the vault (system clutter, the apps' own folders).
#[uniffi::export]
pub fn finder_is_excluded(name: String, is_dir: bool) -> bool {
    bunkerli_keep::finder::is_excluded(&name, is_dir)
}

#[uniffi::export]
impl FinderVault {
    /// Opens the signed-in vault in the shared folder `data_dir`. If Keep (or Photos) has it open,
    /// that process runs the operations and this one queues its own; otherwise this one does.
    #[uniffi::constructor]
    pub fn open(credentials: Credentials, data_dir: String) -> Result<Arc<FinderVault>, FinderError> {
        let vault_id = credentials.vault_id.clone();
        let session = resume_session(&credentials, &data_dir)?;
        let app = VaultApp::open_scoped(session, "jobs.finder.json", bunkerli_app::files::FILES_FOLDER)?;
        let finder = Finder::open(app.clone())?;
        finder.start();
        Ok(Arc::new(FinderVault { finder, app, vault_id, watch: Mutex::new(None) }))
    }

    pub fn vault_id(&self) -> String {
        self.vault_id.clone()
    }

    /// Calls `listener` whenever what the provider shows may have changed (signal the working set).
    pub fn watch(&self, listener: Arc<dyn ChangeListener>) {
        *self.watch.lock().unwrap() = Some(self.finder.on_changed(move || listener.changed()));
    }

    pub fn anchor(&self) -> Result<String, FinderError> {
        Ok(self.finder.anchor()?)
    }

    pub fn list(&self, path: Vec<String>) -> Result<Vec<FinderItemInfo>, FinderError> {
        Ok(runtime().block_on(self.finder.list(&path))?.into_iter().map(Into::into).collect())
    }

    pub fn item(&self, path: Vec<String>) -> Result<FinderItemInfo, FinderError> {
        Ok(runtime().block_on(self.finder.item(&path))?.into())
    }

    pub fn locate(&self, id: String) -> Result<FinderItemInfo, FinderError> {
        Ok(runtime().block_on(self.finder.locate(&id))?.into())
    }

    /// What changed since `anchor`; none when it is too old to answer from (list again).
    pub fn changes(&self, anchor: String) -> Result<Option<FinderChangesInfo>, FinderError> {
        Ok(runtime().block_on(self.finder.changes(&anchor))?.map(|c| FinderChangesInfo {
            updated: c.updated.into_iter().map(Into::into).collect(),
            deleted: c.deleted.into_iter().map(|(id, path)| FinderDeleted { id, path }).collect(),
            anchor: c.anchor,
        }))
    }

    pub fn pins(&self) -> FinderPins {
        let p = self.finder.pins();
        FinderPins { version: p.version, paths: p.paths, removed: p.removed }
    }

    /// Keeps the items at `paths` downloaded: Keep's Available offline pins, as one change.
    pub fn pin(&self, paths: Vec<Vec<String>>) -> Result<(), FinderError> {
        Ok(runtime().block_on(self.finder.pin(&paths))?)
    }

    /// Stops keeping the items at `paths`, as one change.
    pub fn unpin(&self, paths: Vec<Vec<String>>) -> Result<(), FinderError> {
        Ok(self.finder.unpin(&paths)?)
    }

    /// Puts the file at `source` at `path` (dates in Unix ms). `source` may go once this returns.
    pub fn write_file(&self, path: Vec<String>, source: String, mode: FinderWriteMode, modified: Option<i64>, created: Option<i64>) -> Result<FinderWritten, FinderError> {
        let mode = match mode {
            FinderWriteMode::Create => WriteMode::Create,
            FinderWriteMode::Replace { base } => WriteMode::Replace { base },
            FinderWriteMode::Reimport => WriteMode::Reimport,
        };
        let w = runtime().block_on(self.finder.write_file(&path, std::path::Path::new(&source), mode, modified, created))?;
        Ok(FinderWritten { item: w.item.into(), kept: w.kept.map(Into::into) })
    }

    pub fn set_dates(&self, path: Vec<String>, modified: Option<i64>, created: Option<i64>) -> Result<FinderItemInfo, FinderError> {
        Ok(runtime().block_on(self.finder.set_dates(&path, modified, created))?.into())
    }

    pub fn create_folder(&self, path: Vec<String>, reimport: bool) -> Result<FinderItemInfo, FinderError> {
        Ok(runtime().block_on(self.finder.create_folder(&path, reimport))?.into())
    }

    pub fn move_item(&self, from: Vec<String>, to: Vec<String>, name: String) -> Result<FinderItemInfo, FinderError> {
        Ok(runtime().block_on(self.finder.move_item(&from, &to, &name))?.into())
    }

    /// False, and nothing done, for a folder with something in it unless `recursive`.
    pub fn remove(&self, path: Vec<String>, recursive: bool) -> Result<bool, FinderError> {
        Ok(runtime().block_on(self.finder.remove(&path, recursive))?)
    }

    /// Whether the system's pending set is empty now. Once it is and no write has come for 3 s,
    /// the writes held so far are committed as one version.
    pub fn set_pending_empty(&self, empty: bool) {
        self.finder.set_pending_empty(empty);
    }

    /// Decrypts the file to `target`; `ticket` cancels it and reports its bytes.
    pub fn fetch(&self, hash: String, name: String, target: String, ticket: Arc<WorkTicket>) -> Result<(), FinderError> {
        Ok(self.finder.fetch(&hash, &name, std::path::Path::new(&target), &ticket.op)?)
    }

    /// The thumbnails of `files`, in order: JPEG bytes, or none for a file without one.
    /// `ticket` cancels it.
    pub fn thumbnails(&self, files: Vec<FinderThumbnailKey>, ticket: Arc<WorkTicket>) -> Result<Vec<Option<Vec<u8>>>, FinderError> {
        let files: Vec<(Vec<String>, String)> = files.into_iter().map(|f| (f.path, f.id)).collect();
        Ok(self.finder.thumbnails(&files, &ticket.op)?)
    }

    /// Done with the vault: the operations go to another process, if one has it open.
    pub fn close(&self) {
        *self.watch.lock().unwrap() = None;
        self.app.close();
    }
}
