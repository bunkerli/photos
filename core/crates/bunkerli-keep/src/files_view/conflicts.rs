//! Files of the Files folder that two devices changed apart and that still carry unresolved
//! versions (features.md "Conflicting edits of one file"): a projection row per file, read by the
//! Sync screen, and resolving one.

use bunkerli_app::files::FILES_FOLDER;
use bunkerli_app::kinds::resolve_conflict;
use bunkerli_app::vault::VaultApp;
use bunkerli_core::tree::node::TreeEntry;
use bunkerli_store::projections::kinds::KeyedProjection;
use bunkerli_store::projections::{ProjectionSource, SourceItem};
use bunkerli_store::{Dep, Error, KeyRange, Result, Store, Subscription};
use rusqlite::types::Value as Sql;

pub const FILE_CONFLICTS_TABLE: &str = "p_file_conflicts_items";

/// A row per file with unresolved versions, keyed by its vault path.
pub struct FileConflicts;

impl KeyedProjection for FileConflicts {
    fn name(&self) -> &str {
        "file_conflicts"
    }
    fn version(&self) -> i64 {
        1
    }
    fn source(&self) -> ProjectionSource {
        ProjectionSource::local(&[FILES_FOLDER])
    }
    fn table(&self) -> &str {
        "items"
    }
    fn columns(&self) -> Vec<(&str, &str)> {
        vec![("path", "TEXT NOT NULL"), ("entry", "TEXT NOT NULL")]
    }
    fn key(&self, item: &SourceItem) -> Option<String> {
        match item {
            SourceItem::Entry { path, entry } if entry["type"] == "file" && entry["conflicts"].as_array().is_some_and(|c| !c.is_empty()) => Some(path.join("/")),
            _ => None,
        }
    }
    fn row(&self, item: &SourceItem) -> Option<Vec<Sql>> {
        let SourceItem::Entry { path, entry } = item else { return None };
        Some(vec![Sql::Text(serde_json::to_string(path).ok()?), Sql::Text(entry.to_string())])
    }
}

/// One file with unresolved versions: its vault path and its entry as the local head has it.
#[derive(Clone, Debug, PartialEq)]
pub struct FileConflict {
    pub path: Vec<String>,
    pub entry: TreeEntry,
}

/// Every file with unresolved versions, by path.
pub fn file_conflicts(store: &Store) -> Result<Vec<FileConflict>> {
    store.read(|db| {
        let mut q = db.prepare(&format!("SELECT path, entry FROM {FILE_CONFLICTS_TABLE} ORDER BY key"))?;
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (path, entry) = row?;
            let (Ok(path), Ok(entry)) = (serde_json::from_str(&path), serde_json::from_str(&entry)) else { continue };
            out.push(FileConflict { path, entry });
        }
        Ok(out)
    })
}

/// Calls `changed` whenever the list may have changed.
pub fn watch_file_conflicts(store: &Store, changed: impl Fn() + Send + Sync + 'static) -> Subscription {
    store.subscribe(vec![Dep::Table { table: FILE_CONFLICTS_TABLE.into(), range: KeyRange::all() }], changed)
}

/// Keeps the version `keep` (a hash) of `conflict`, or every version when `keep` is none, as one
/// operation. Fails in the operation if the file changed since `conflict` was read.
pub fn resolve(app: &VaultApp, conflict: &FileConflict, keep: Option<String>) -> Result<()> {
    let expected = serde_json::to_value(&conflict.entry).map_err(|e| Error::Format(e.to_string()))?;
    log::info!("resolving the versions of {} ({})", conflict.path.join("/"), keep.as_deref().unwrap_or("keep all"));
    app.queue.start(&resolve_conflict(conflict.path.clone(), keep, expected), None)?;
    Ok(())
}
