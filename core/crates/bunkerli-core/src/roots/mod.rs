//! What the host needs to work with roots: edits (brought onto a newer head by
//! [`crate::conflict::rebase`]), the node store and the changes between two roots. The roots themselves (which hash is
//! confirmed, which is local), the edits made, the state of items and the operations that make
//! them are the host's.

pub mod changes;
pub mod edits;
pub mod nodes;
#[cfg(not(target_arch = "wasm32"))]
mod node_table_sql;
#[cfg(target_arch = "wasm32")]
mod node_table_web;
pub mod placeholder;

use edits::Edit;

/// A change to the item statuses, as data for the host to apply.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StatusChange {
    Set { item: String, path: Vec<String>, state: String, op: String, error: Option<String> },
    Clear { item: String },
    /// Everything at or under `from` is now at or under `to`.
    Move { from: Vec<String>, to: Vec<String> },
    /// Whatever was at or under `prefix` is gone.
    Drop { prefix: Vec<String> },
    /// The item at `path` (or a new one named for the path) is now in conflict.
    Conflicted { path: Vec<String>, op: String, message: String },
}

/// An edit as the host keeps it: with the operation and step that made it, in order.
#[derive(Clone, Debug)]
pub struct StoredEdit {
    pub seq: i64,
    pub op: String,
    pub step: i64,
    pub edit: Edit,
}
