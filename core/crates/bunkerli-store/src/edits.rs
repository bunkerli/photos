//! The values the local head's edits and item statuses are made of. Their JSON is what the
//! Dart store wrote and what the engine's primitives answer, so it must not change.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// What an edit changes: a path in the tree, a record of a photo index, or (not a change to the
/// tree) the real hash a placeholder stands for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", content = "v", rename_all = "snake_case")]
pub enum Target {
    Path(Vec<String>),
    Record { index: Vec<String>, key: String },
    Substitute(String),
}

pub type Json = Map<String, Value>;

/// One change to a root: what was at `target` (`before`) and what is there now (`after`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Edit {
    pub root: String,
    pub target: Target,
    #[serde(default)]
    pub before: Option<Json>,
    #[serde(default)]
    pub after: Option<Json>,
}

impl Edit {
    /// The edit that undoes this one.
    pub fn reversed(&self) -> Edit {
        Edit { root: self.root.clone(), target: self.target.clone(), before: self.after.clone(), after: self.before.clone() }
    }
}

/// An [`Edit`] with the operation and step that made it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OpEdit {
    pub op: String,
    pub step: i64,
    #[serde(flatten)]
    pub edit: Edit,
}

/// An edit as kept in the store.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredEdit {
    pub seq: i64,
    pub edit: OpEdit,
}

impl StoredEdit {
    pub fn op(&self) -> &str {
        &self.edit.op
    }
}

/// The real hash (and size) a placeholder hash stands for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Substitution {
    pub placeholder: String,
    pub hash: String,
    #[serde(default)]
    pub size: Option<i64>,
}

/// The state of one item that is not simply on the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemStatus {
    pub item: String,
    pub path: Vec<String>,
    pub state: String,
    pub op: String,
    pub error: Option<String>,
}

/// A change to the item statuses, applied in the order `LocalHead::apply_status_changes`
/// documents.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StatusChange {
    Set {
        item: String,
        path: Vec<String>,
        state: String,
        op: String,
        #[serde(default)]
        error: Option<String>,
    },
    Clear {
        item: String,
    },
    /// Everything at or under `from` is now at or under `to`.
    Move {
        from: Vec<String>,
        to: Vec<String>,
    },
    /// Whatever was at or under `prefix` is gone.
    Drop {
        prefix: Vec<String>,
    },
    /// The item now at `path` (or a new one named `path:<path>`) is in conflict.
    Conflicted {
        path: Vec<String>,
        op: String,
        message: String,
    },
}

/// What `draft_apply` answered.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DraftResult {
    #[serde(default)]
    pub edit_owners: Vec<i64>,
    #[serde(default)]
    pub status_owners: Vec<i64>,
    pub root: Option<String>,
    pub edits: Vec<Edit>,
    #[serde(default)]
    pub substitutions: Vec<Substitution>,
    #[serde(default)]
    pub status_changes: Vec<StatusChange>,
    /// One answer per request: the placed paths of a move or restore, the outcome of a record
    /// edit, null for the others.
    #[serde(default)]
    pub results: Vec<Value>,
}

/// What a step's draft made, waiting to be recorded in the transaction that also saves the
/// step's answer.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingDraft {
    pub base: Option<String>,
    pub op: String,
    pub step: i64,
    pub result: DraftResult,
}
