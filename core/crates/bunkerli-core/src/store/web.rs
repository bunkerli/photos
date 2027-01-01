//! The engine's local state in a browser: the encrypted blobs waiting to be sent (their bytes are
//! files of [crate::fsx], their records are kept here and in a file beside them). Nodes are
//! [crate::roots::nodes::NodeTable]'s.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::Result;

pub type Tx = ();

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LocalBlob {
    pub size: u64,
    pub op: String,
    pub uploaded: bool,
    /// The upload batch that sends it, when the one who made it said.
    #[serde(default)]
    pub batch: Option<String>,
}

pub struct Store {
    dir: PathBuf,
    blobs: Mutex<BTreeMap<String, LocalBlob>>,
}

impl Store {
    pub fn open(dir: &Path) -> Result<Store> {
        let blobs = crate::fsx::read(dir.join("local_blobs.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        Ok(Store { dir: dir.to_path_buf(), blobs: Mutex::new(blobs) })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn write<T>(&self, work: impl FnOnce(&Tx) -> Result<T>) -> Result<T> {
        work(&())
    }

    pub fn compact(&self, _min_free: u64) -> Result<u64> {
        Ok(0)
    }

    pub fn read<T>(&self, work: impl FnOnce(&()) -> Result<T>) -> Result<T> {
        work(&())
    }

    /// Runs `work` on the records of local blobs and saves them afterwards.
    pub fn blobs<T>(&self, work: impl FnOnce(&mut BTreeMap<String, LocalBlob>) -> T) -> Result<T> {
        let mut blobs = self.blobs.lock().unwrap();
        let out = work(&mut blobs);
        crate::fsx::write(self.dir.join("local_blobs.json"), serde_json::to_vec(&*blobs)?)?;
        Ok(out)
    }
}

pub fn probe() -> Result<String> {
    Ok("web".into())
}
