//! Index pointers, one per (vault, index name), replaced by compare-and-swap on their version; the
//! covered commit ordinal never goes down. [`FilePointers`] keeps each in a small JSON file,
//! `<Root>/<vault>/indexes/<name>.json`; Postgres keeps them in `crate::pg::pointers`.

use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::stripes::Stripes;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexPointer {
    pub version: i64,
    pub covers_n: i32,
    pub covers_root: String,
    pub root_hash: String,
    pub seal: String,
}

pub enum SwapOutcome {
    Success(IndexPointer),
    VersionMismatch(Option<IndexPointer>),
    Regressed(Option<IndexPointer>),
}

pub trait Pointers: Send + Sync {
    fn get(&self, vault: &str, name: &str) -> Result<Option<IndexPointer>>;
    /// Replaces the pointer with `next` (its version becomes the old one + 1) when `expected` is the
    /// current version (0 when there is none) and `next` covers no fewer commits; durable before it
    /// returns.
    fn swap(&self, vault: &str, name: &str, expected: i64, next: IndexPointer) -> Result<SwapOutcome>;
}

/// `next` as it is to be stored over `current`, or why it may not be.
pub fn checked_swap(current: Option<IndexPointer>, expected: i64, mut next: IndexPointer) -> Result<IndexPointer, SwapOutcome> {
    if current.as_ref().map_or(0, |c| c.version) != expected {
        return Err(SwapOutcome::VersionMismatch(current));
    }
    if let Some(c) = &current
        && next.covers_n < c.covers_n
    {
        return Err(SwapOutcome::Regressed(current));
    }
    next.version = expected + 1;
    Ok(next)
}

pub struct FilePointers {
    root: PathBuf,
    gates: Stripes,
}

impl FilePointers {
    pub fn new(root: PathBuf) -> Self {
        Self { root, gates: Stripes::new(1024) }
    }

    fn path(&self, vault: &str, name: &str) -> PathBuf {
        self.root.join(vault).join("indexes").join(format!("{name}.json"))
    }
}

impl Pointers for FilePointers {
    fn get(&self, vault: &str, name: &str) -> Result<Option<IndexPointer>> {
        match fs::read(self.path(vault, name)) {
            Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Temp file, fsync, rename, fsync of the directory.
    fn swap(&self, vault: &str, name: &str, expected: i64, next: IndexPointer) -> Result<SwapOutcome> {
        let _gate = self.gates.lock(&(vault, name));
        let next = match checked_swap(self.get(vault, name)?, expected, next) {
            Ok(next) => next,
            Err(refused) => return Ok(refused),
        };
        let path = self.path(vault, name);
        let directory = path.parent().unwrap();
        fs::create_dir_all(directory)?;
        let temp = directory.join(format!("{name}.json.{}.tmp", uuid::Uuid::now_v7().simple()));
        let result = (|| -> Result<()> {
            let mut file = File::create_new(&temp)?;
            file.write_all(&serde_json::to_vec(&next)?)?;
            file.sync_all()?;
            fs::rename(&temp, &path)?;
            crate::blobs::sync_directory(directory)
        })();
        let _ = fs::remove_file(&temp);
        result?;
        tracing::info!(vault = %vault, name = %name, version = next.version, covers = next.covers_n, "index pointer swapped");
        Ok(SwapOutcome::Success(next))
    }
}
