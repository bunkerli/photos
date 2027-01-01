//! A vault's deletion epoch: how many permanent deletions it has had. Commits carry the epoch they
//! were built against and are refused once it has moved. Appends happen under the vault's commit
//! lock. [`FileDeletions`] keeps one line per deletion in `<Root>/<vault>/deletes.log`, read each
//! time (most vaults have none), so nothing per vault stays in memory.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

use anyhow::Result;
use serde::Serialize;

pub trait Deletions: Send + Sync {
    fn epoch(&self, vault: &str) -> Result<i64>;
    /// Records a deletion and returns the new epoch, durable before it returns.
    fn append(&self, vault: &str, blobs: usize, bytes: i64) -> Result<i64>;
}

pub struct FileDeletions {
    root: PathBuf,
    clock: crate::time::Clock,
}

#[derive(Serialize)]
pub(crate) struct DeletionRecord {
    pub(crate) epoch: i64,
    pub(crate) ts: String,
    pub(crate) blobs: usize,
    pub(crate) bytes: i64,
}

impl FileDeletions {
    pub fn new(root: PathBuf, clock: crate::time::Clock) -> Self {
        Self { root, clock }
    }

    fn path(&self, vault: &str) -> PathBuf {
        self.root.join(vault).join("deletes.log")
    }
}

impl Deletions for FileDeletions {
    fn epoch(&self, vault: &str) -> Result<i64> {
        match fs::read_to_string(self.path(vault)) {
            Ok(text) => Ok(text.split('\n').filter(|l| !l.is_empty()).count() as i64),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(0),
            Err(e) => Err(e.into()),
        }
    }

    fn append(&self, vault: &str, blobs: usize, bytes: i64) -> Result<i64> {
        let epoch = self.epoch(vault)? + 1;
        let path = self.path(vault);
        fs::create_dir_all(path.parent().unwrap())?;
        let record = DeletionRecord { epoch, ts: crate::time::format_utc(self.clock.now()), blobs, bytes };
        let mut line = serde_json::to_vec(&record)?;
        line.push(b'\n');
        let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
        file.write_all(&line)?;
        file.sync_all()?;
        Ok(epoch)
    }
}
