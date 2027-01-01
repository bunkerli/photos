use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use crate::error::Result;
use crate::store::{Store, Tx};

pub const DEFAULT_BUDGET: u64 = 256 * 1024 * 1024;
const MAGIC: &[u8] = b"PSN1";

struct Held {
    plain: Vec<u8>,
    pushed: bool,
    last_used: u64,
}

impl Held {
    fn decode(bytes: Vec<u8>) -> Self {
        if bytes.len() >= 13 && bytes.starts_with(MAGIC) {
            Self {
                pushed: bytes[4] != 0,
                last_used: u64::from_le_bytes(bytes[5..13].try_into().unwrap()),
                plain: bytes[13..].to_vec(),
            }
        } else {
            Self { plain: bytes, pushed: false, last_used: 0 }
        }
    }

    fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(13 + self.plain.len());
        bytes.extend_from_slice(MAGIC);
        bytes.push(self.pushed as u8);
        bytes.extend_from_slice(&self.last_used.to_le_bytes());
        bytes.extend_from_slice(&self.plain);
        bytes
    }
}

/// The VFS is authoritative so nodes loaded from another worker are visible to open engines.
pub struct NodeTable {
    dir: PathBuf,
    budget: u64,
}

impl NodeTable {
    pub fn new(store: Arc<Store>, budget: u64) -> Result<NodeTable> {
        let dir = store.dir().join("nodes");
        crate::fsx::write(store.dir().join("node_budget"), budget.to_string())?;
        Ok(NodeTable { dir, budget })
    }

    fn file(&self, hash: &str) -> PathBuf {
        self.dir.join(hash)
    }

    fn read(&self, hash: &str) -> Option<Held> {
        crate::fsx::read(self.file(hash)).ok().map(Held::decode)
    }

    fn save(&self, hash: &str, node: &Held) -> Result<()> {
        crate::fsx::write(self.file(hash), node.encode())?;
        Ok(())
    }

    fn tick() -> u64 {
        crate::web::epoch_ms() as u64
    }

    pub fn get(&self, hash: &str) -> Result<Option<Vec<u8>>> {
        let Some(mut node) = self.read(hash) else { return Ok(None) };
        node.last_used = Self::tick();
        self.save(hash, &node)?;
        Ok(Some(node.plain))
    }

    pub fn cache(&self, hash: &str, plain: &[u8]) -> Result<()> {
        if self.read(hash).is_none() {
            self.save(hash, &Held { plain: plain.to_vec(), pushed: true, last_used: Self::tick() })?;
        }
        Ok(())
    }

    pub fn flush(&self) -> Result<()> {
        self.evict()?;
        Ok(())
    }

    pub fn insert_local(&self, _tx: &Tx, nodes: &[(String, Vec<u8>)]) -> Result<()> {
        for (hash, plain) in nodes {
            if self.read(hash).is_none() {
                self.save(hash, &Held { plain: plain.clone(), pushed: false, last_used: Self::tick() })?;
            }
        }
        Ok(())
    }

    pub fn mark_pushed(&self, _tx: &Tx, hashes: &[String]) -> Result<()> {
        for hash in hashes {
            if let Some(mut node) = self.read(hash) {
                node.pushed = true;
                self.save(hash, &node)?;
            }
        }
        Ok(())
    }

    pub fn is_pushed(&self, hash: &str) -> Result<Option<bool>> {
        Ok(self.read(hash).map(|node| node.pushed))
    }

    pub fn trim(&self, max_bytes: u64) -> Result<usize> {
        self.evict_to(max_bytes)
    }

    pub fn remove_unpushed_except(&self, keep: &HashSet<String>) -> Result<usize> {
        let prefix = format!("{}/", self.dir.display());
        let mut removed = 0;
        for (path, _) in crate::fsx::list(&prefix) {
            if let Some(hash) = path.strip_prefix(&prefix) {
                if !keep.contains(hash) && self.read(hash).is_some_and(|node| !node.pushed) {
                    crate::fsx::remove_file(path)?;
                    removed += 1;
                }
            }
        }
        Ok(removed)
    }

    pub fn evict(&self) -> Result<usize> {
        self.evict_to(self.budget)
    }

    fn evict_to(&self, max_bytes: u64) -> Result<usize> {
        let prefix = format!("{}/", self.dir.display());
        let mut bytes = 0;
        let mut by_use = Vec::new();
        for (path, size) in crate::fsx::list(&prefix) {
            if let Some(hash) = path.strip_prefix(&prefix) {
                if let Some(node) = self.read(hash).filter(|node| node.pushed) {
                    let size = size.saturating_sub(13);
                    bytes += size;
                    by_use.push((node.last_used, path, size));
                }
            }
        }
        by_use.sort();
        let mut evicted = 0;
        for (_, path, size) in by_use {
            if bytes <= max_bytes { break; }
            crate::fsx::remove_file(path)?;
            bytes -= size;
            evicted += 1;
        }
        Ok(evicted)
    }
}
