//! Where the server keeps everything but blob bytes, chosen once at startup: under `Storage:Root`
//! (SQLite and files) or, with `Storage:Database` set, in Postgres. Blob files and packs, commit
//! log segments and share bundles stay under `Storage:BlobRoot` either way.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;

use crate::commits::{CommitStorage, FileCommits};
use crate::config::StorageOptions;
use crate::db::Db;
use crate::deletions::{Deletions, FileDeletions};
use crate::pack_index::{PackIndexes, SqlitePackIndexes};
use crate::pointers::{FilePointers, Pointers};
use crate::time::Clock;

pub struct Stores {
    pub db: Arc<Db>,
    pub commits: Arc<dyn CommitStorage>,
    pub pointers: Arc<dyn Pointers>,
    pub deletions: Arc<dyn Deletions>,
    pub pack_indexes: Arc<dyn PackIndexes>,
    /// The storage directory when state is kept there, where a pepper may be generated.
    pub local_root: Option<PathBuf>,
}

impl Stores {
    pub fn open(options: &StorageOptions, clock: Clock) -> Result<Self> {
        match &options.database {
            Some(url) => crate::pg::open(url, options, clock),
            None => Self::local(options, clock),
        }
    }

    fn local(options: &StorageOptions, clock: Clock) -> Result<Self> {
        std::fs::create_dir_all(&options.root)?;
        Ok(Self {
            db: Arc::new(Db::sqlite(&options.root)?),
            commits: Arc::new(FileCommits::new(options)),
            pointers: Arc::new(FilePointers::new(options.root.clone())),
            deletions: Arc::new(FileDeletions::new(options.root.clone(), clock)),
            pack_indexes: Arc::new(SqlitePackIndexes::new(options.root.clone())),
            local_root: Some(options.root.clone()),
        })
    }
}
