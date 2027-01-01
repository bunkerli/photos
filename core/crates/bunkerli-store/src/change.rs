use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

const KEY_SEPARATOR: &str = "\u{1f}";

pub fn path_key(path: &[String]) -> String {
    path.join(KEY_SEPARATOR)
}

/// A range of keys of a table, both ends included; `None` is unbounded.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(into_wasm_abi, from_wasm_abi))]
pub struct KeyRange {
    pub from: Option<String>,
    pub to: Option<String>,
}

impl KeyRange {
    pub fn all() -> KeyRange {
        KeyRange::default()
    }

    pub fn key(key: &str) -> KeyRange {
        KeyRange { from: Some(key.into()), to: Some(key.into()) }
    }

    pub fn meets(&self, other: &KeyRange) -> bool {
        fn before(end: &Option<String>, start: &Option<String>) -> bool {
            matches!((end, start), (Some(e), Some(s)) if e < s)
        }
        !before(&self.to, &other.from) && !before(&other.to, &self.from)
    }
}

/// Some paths of a tree, or all of it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(into_wasm_abi, from_wasm_abi))]
pub struct Paths {
    pub all: bool,
    paths: BTreeSet<Vec<String>>,
}

impl Paths {
    pub fn add(&mut self, path: Option<&[String]>) {
        match path {
            None => self.all = true,
            Some(p) => {
                self.paths.insert(p.to_vec());
            }
        }
    }

    pub fn contains(&self, path: &[String]) -> bool {
        self.all || self.paths.contains(path)
    }

    /// Whether anything at or under `prefix` changed.
    pub fn touches(&self, prefix: &[String]) -> bool {
        self.all || self.paths.iter().any(|p| p.len() >= prefix.len() && p[..prefix.len()] == *prefix)
    }

    pub fn merge(&mut self, other: &Paths) {
        self.all |= other.all;
        self.paths.extend(other.paths.iter().cloned());
    }
}

/// What a transaction changed that a live query may depend on.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(into_wasm_abi, from_wasm_abi))]
pub struct ChangeSet {
    /// Everything may have changed (this process fell behind the change log).
    pub everything: bool,
    pub heads: BTreeSet<String>,
    pub trees: BTreeMap<String, Paths>,
    pub statuses: BTreeMap<String, Paths>,
    pub tables: Vec<(String, KeyRange)>,
    pub summary: bool,
    pub progress: BTreeSet<String>,
}

impl ChangeSet {
    pub fn everything() -> ChangeSet {
        ChangeSet { everything: true, ..Default::default() }
    }

    pub fn is_empty(&self) -> bool {
        !self.everything
            && self.heads.is_empty()
            && self.trees.is_empty()
            && self.statuses.is_empty()
            && self.tables.is_empty()
            && !self.summary
            && self.progress.is_empty()
    }

    pub fn merge(&mut self, other: &ChangeSet) {
        self.everything |= other.everything;
        self.heads.extend(other.heads.iter().cloned());
        for (root, paths) in &other.trees {
            self.trees.entry(root.clone()).or_default().merge(paths);
        }
        for (root, paths) in &other.statuses {
            self.statuses.entry(root.clone()).or_default().merge(paths);
        }
        self.tables.extend(other.tables.iter().cloned());
        self.summary |= other.summary;
        self.progress.extend(other.progress.iter().cloned());
    }
}

/// What a live query's answer depends on: it is fetched again when a change meets one of these.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(into_wasm_abi, from_wasm_abi))]
pub enum Dep {
    Head { root: String },
    /// The listing of the folder at `path` under `root`.
    Tree { root: String, path: Vec<String> },
    /// The item statuses at or under `path`.
    Status { root: String, path: Vec<String> },
    Table { table: String, range: KeyRange },
    Summary,
    Progress { op: String },
}

impl Dep {
    pub fn hit(&self, changes: &ChangeSet) -> bool {
        if changes.everything {
            return true;
        }
        match self {
            Dep::Head { root } => changes.heads.contains(root),
            Dep::Tree { root, path } => changes.trees.get(root).is_some_and(|p| p.contains(path)),
            Dep::Status { root, path } => changes.statuses.get(root).is_some_and(|p| p.touches(path)),
            Dep::Table { table, range } => changes.tables.iter().any(|(t, r)| t == table && r.meets(range)),
            Dep::Summary => changes.summary,
            Dep::Progress { op } => changes.progress.contains(op),
        }
    }
}
