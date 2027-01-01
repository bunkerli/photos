//! Derived tables kept up to date from a root's changes, in the same transaction as the move of
//! the head. The kinds (keyed, grouped, ordered, search) cover the usual shapes; a feature says
//! only how to read its items.

pub mod kinds;
pub mod runner;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::change::KeyRange;
use crate::{Result};

pub use crate::ops::registry::HeadKind;
pub use runner::ProjectionRunner;

/// Which part of which root a projection follows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectionSource {
    pub root: String,
    pub head: HeadKind,
    /// The folder the projection follows; the whole root if empty.
    pub under: Vec<String>,
}

impl ProjectionSource {
    pub fn local(under: &[&str]) -> ProjectionSource {
        ProjectionSource { root: "vault".into(), head: HeadKind::Local, under: under.iter().map(|s| s.to_string()).collect() }
    }
}

/// An entry of the tree or a record of a photo index that appeared, went or changed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SourceItem {
    Entry { path: Vec<String>, entry: Value },
    /// `record` is the record as the photo index writes it in JSON (`key`, `flags`, `thumb`, …).
    Record { index: Vec<String>, record: Value },
}

impl SourceItem {
    pub fn record_key(&self) -> Option<&str> {
        match self {
            SourceItem::Record { record, .. } => record["key"].as_str(),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SourceChange {
    #[serde(default)]
    pub old: Option<SourceItem>,
    #[serde(default, rename = "new")]
    pub now: Option<SourceItem>,
    /// The only difference is that a placeholder hash turned into the real one.
    #[serde(default)]
    pub uploaded: bool,
}

/// The rows a change touched, by table, for live queries.
#[derive(Default)]
pub struct Changed {
    pub ranges: Vec<(String, KeyRange)>,
}

impl Changed {
    pub fn key(&mut self, table: &str, key: &str) {
        self.ranges.push((table.into(), KeyRange::key(key)));
    }

    pub fn all(&mut self, table: &str) {
        self.ranges.push((table.into(), KeyRange::all()));
    }

    pub fn range(&mut self, table: &str, from: &str, to: &str) {
        self.ranges.push((table.into(), KeyRange { from: Some(from.into()), to: Some(to.into()) }));
    }
}

pub fn table_name(projection: &str, table: &str) -> String {
    format!("p_{projection}_{table}")
}

pub trait Projection: Send + Sync + 'static {
    fn name(&self) -> &str;

    /// A change here drops the tables and builds them again.
    fn version(&self) -> i64;

    fn source(&self) -> ProjectionSource;

    /// Creates its tables, named `p_<name>_<table>`, and their indexes.
    fn create(&self, db: &Connection) -> Result<()>;

    fn apply(&self, db: &Connection, change: &SourceChange, out: &mut Changed) -> Result<()>;

    /// Empties its tables.
    fn clear(&self, db: &Connection) -> Result<()>;

    /// Drops its tables.
    fn drop_tables(&self, db: &Connection) -> Result<()>;
}
