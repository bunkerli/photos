//! Plain data the steps and operation kinds are made of, with the JSON shape of the Dart
//! store, so operations stored by either read the same.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UploadFile {
    pub parent_path: Vec<String>,
    pub name: String,
    pub source: String,
    #[serde(default)]
    pub item_id: Option<String>,
    #[serde(default)]
    pub size: i64,
    #[serde(default)]
    pub modified: Option<i64>,
    #[serde(default)]
    pub created: Option<i64>,
    /// Keep the plain bytes in the preview cache once uploaded.
    #[serde(default)]
    pub seed_preview: bool,
    /// Delete the source once it has been copied (it is a temporary copy).
    #[serde(default)]
    pub consume_source: bool,
}

impl UploadFile {
    pub fn path(&self) -> Vec<String> {
        let mut p = self.parent_path.clone();
        p.push(self.name.clone());
        p
    }
}

/// The thumbnail of an operation's first file, made by the host.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThumbSpec {
    pub parent_path: Vec<String>,
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub item_id: Option<String>,
    #[serde(default)]
    pub seed_preview: bool,
}

impl ThumbSpec {
    pub fn path(&self) -> Vec<String> {
        let mut p = self.parent_path.clone();
        p.push(self.name.clone());
        p
    }
}

/// Another place the entry of the file at `from` (one of an operation's files) also goes to, under
/// an item id of its own: the same content, so nothing more is encrypted or sent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CopySpec {
    pub from: Vec<String>,
    pub path: Vec<String>,
    #[serde(default)]
    pub item_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecordEdits {
    pub index_path: Vec<String>,
    pub ops: Vec<Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RenameSpec {
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MoveSpec {
    pub source: Vec<String>,
    pub destination: Vec<String>,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RestoreSpec {
    pub parent: Vec<String>,
    pub name: String,
    /// A tree entry as JSON, with the `type` and `hash` the engine writes.
    pub entry: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SetFile {
    pub path: Vec<String>,
    pub entry: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FolderSpec {
    pub path: Vec<String>,
    pub item_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EntrySpec {
    pub path: Vec<String>,
    pub hash_var: String,
    pub size_var: String,
    #[serde(default)]
    pub modified: Option<i64>,
    #[serde(default)]
    pub created: Option<i64>,
    pub item_id: String,
    /// With no hash to set (the file was never made), the placeholder is removed instead.
    #[serde(default)]
    pub optional: bool,
}

/// An item the index sits beside: where the item is now says where the index is now, if the
/// folder they were in has been renamed or moved since.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Follow {
    pub item: String,
    pub path: Vec<String>,
}

pub fn staged_var(i: usize) -> String {
    format!("staged{i}")
}

pub fn hash_var(i: usize) -> String {
    format!("hash{i}")
}

pub fn size_var(i: usize) -> String {
    format!("size{i}")
}
