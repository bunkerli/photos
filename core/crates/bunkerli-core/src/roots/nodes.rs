#[cfg(not(target_arch = "wasm32"))]
pub use super::node_table_sql::{DEFAULT_BUDGET, NodeTable};
#[cfg(target_arch = "wasm32")]
pub use super::node_table_web::{DEFAULT_BUDGET, NodeTable};

use std::collections::HashMap;
use std::sync::Mutex;

/// Nodes written by a local batch, readable at once and handed to the transaction that keeps the
/// edits they came from.
#[derive(Default)]
pub struct LocalNodes {
    pending: Mutex<Vec<(String, Vec<u8>)>>,
    index: Mutex<HashMap<String, usize>>,
}

impl LocalNodes {
    pub fn put(&self, hash: String, plain: Vec<u8>) {
        let mut index = self.index.lock().unwrap();
        if index.contains_key(&hash) {
            return;
        }
        let mut pending = self.pending.lock().unwrap();
        index.insert(hash.clone(), pending.len());
        pending.push((hash, plain));
    }

    pub fn get(&self, hash: &str) -> Option<Vec<u8>> {
        let at = *self.index.lock().unwrap().get(hash)?;
        Some(self.pending.lock().unwrap()[at].1.clone())
    }

    pub fn take(&self) -> Vec<(String, Vec<u8>)> {
        self.index.lock().unwrap().clear();
        std::mem::take(&mut *self.pending.lock().unwrap())
    }
}
