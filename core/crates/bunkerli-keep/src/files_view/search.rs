//! Every file and folder of the Files folder by name, kept by a projection as the local head
//! moves, so a folder's search also finds what is in its subfolders without walking them.

use std::collections::HashMap;

use bunkerli_core::roots::placeholder::is_placeholder;
use bunkerli_store::projections::kinds::KeyedProjection;
use bunkerli_store::projections::{ProjectionSource, SourceItem, table_name};
use bunkerli_store::{Dep, KeyRange, LocalHead, Result, Store};
use rusqlite::types::Value as Sql;
use rusqlite::{Connection, params};

use super::options::is_shown;
use bunkerli_app::files::FILES_FOLDER;
use bunkerli_app::listing::BrowserItem;
use bunkerli_app::synced_settings::SYNCED_SETTINGS_FOLDER;
use bunkerli_app::system::{THUMBS_FOLDER_NAME, is_system_file, is_system_folder};

/// At most this many results from below a folder are shown.
pub const SEARCH_LIMIT: usize = 1000;

pub struct FileNames;

pub fn names_table() -> String {
    table_name("file_names", "items")
}

/// A changed name anywhere in Files.
pub fn names_dep() -> Dep {
    Dep::Table { table: names_table(), range: KeyRange::all() }
}

fn hidden_folder(name: &str) -> bool {
    name == THUMBS_FOLDER_NAME || name == SYNCED_SETTINGS_FOLDER || is_system_folder(name)
}

impl KeyedProjection for FileNames {
    fn name(&self) -> &str {
        "file_names"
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
        vec![
            ("parent", "TEXT NOT NULL"),
            ("name", "TEXT NOT NULL"),
            ("lower", "TEXT NOT NULL"),
            ("dir", "INTEGER NOT NULL"),
            ("hash", "TEXT"),
            ("size", "INTEGER"),
            ("count", "INTEGER"),
            ("id", "TEXT"),
            ("modified", "INTEGER"),
            ("created", "INTEGER"),
        ]
    }
    fn key(&self, item: &SourceItem) -> Option<String> {
        let SourceItem::Entry { path, entry } = item else { return None };
        let kind = entry["type"].as_str()?;
        let name = path.last()?;
        if path.len() < 2 || (kind != "file" && kind != "dir") {
            return None;
        }
        if path[1..path.len() - 1].iter().any(|p| hidden_folder(p)) {
            return None;
        }
        let shown = if kind == "dir" { !hidden_folder(name) } else { !is_system_file(name) };
        shown.then(|| path.join("/"))
    }
    fn row(&self, item: &SourceItem) -> Option<Vec<Sql>> {
        let SourceItem::Entry { path, entry } = item else { return None };
        let name = path.last()?.clone();
        let text = |k: &str| entry[k].as_str().map(|s| Sql::Text(s.into())).unwrap_or(Sql::Null);
        let int = |k: &str| entry[k].as_i64().map(Sql::Integer).unwrap_or(Sql::Null);
        Some(vec![
            Sql::Text(path[1..path.len() - 1].join("/")),
            Sql::Text(name.clone()),
            Sql::Text(name.to_lowercase()),
            Sql::Integer((entry["type"] == "dir") as i64),
            text("hash"),
            int("size"),
            int("count"),
            text("id"),
            int("modified"),
            int("created"),
        ])
    }
    fn create_more(&self, db: &Connection) -> Result<()> {
        db.execute_batch(&format!("CREATE INDEX IF NOT EXISTS p_file_names_parent ON {}(parent)", names_table()))?;
        Ok(())
    }
}

/// An item found below the folder searched.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Its folder, from the folder searched (never empty: direct children are the listing's).
    pub parent: Vec<String>,
    pub item: BrowserItem,
}

/// What is below `folder` (a path from the vault root, starting with `Files`) whose name
/// contains `needle_lower`, leaving out the folder's own items, with their upload states.
pub fn search_below(store: &Store, folder: &[String], needle_lower: &str, limit: usize) -> Result<Vec<Found>> {
    let within = folder[1..].join("/");
    store.read(|db| {
        let sql = format!(
            "SELECT parent, name, dir, hash, size, count, id, modified, created FROM {} \
             WHERE instr(lower, ?2) > 0 AND (?1 = '' AND parent != '' OR parent LIKE ?3 ESCAPE '\\') LIMIT ?4",
            names_table()
        );
        let like = format!("{}/%", within.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        let mut stmt = db.prepare_cached(&sql)?;
        let rows = stmt.query_map(params![within, needle_lower, like, limit as i64], |r| {
            let parent: String = r.get(0)?;
            let is_dir = r.get::<_, i64>(2)? != 0;
            let hash: Option<String> = r.get(3)?;
            Ok((
                parent,
                BrowserItem {
                    name: r.get(1)?,
                    is_dir,
                    is_index: false,
                    hash: hash.filter(|h| !is_placeholder(h)),
                    id: r.get(6)?,
                    size_bytes: if is_dir { None } else { r.get(4)? },
                    child_count: if is_dir { r.get(5)? } else { None },
                    pending_status: None,
                    pending_error: None,
                    op_id: None,
                    pending_inside: 0,
                    modified: r.get(7)?,
                    created: r.get(8)?,
                },
            ))
        })?;
        let found: Vec<(String, BrowserItem)> = rows.collect::<std::result::Result<_, _>>()?;
        let statuses: HashMap<Vec<String>, _> =
            LocalHead::new("vault").statuses_under(db, folder)?.into_iter().map(|s| (s.path.clone(), s)).collect();
        let depth = folder.len() - 1;
        Ok(found
            .into_iter()
            .filter_map(|(parent, mut item)| {
                let mut full: Vec<String> = std::iter::once(FILES_FOLDER.to_string()).chain(parent.split('/').map(String::from)).collect();
                full.push(item.name.clone());
                if let Some(s) = statuses.get(&full) {
                    item.pending_status = Some(s.state.clone());
                    item.pending_error = s.error.clone();
                    item.op_id = Some(s.op.clone());
                }
                let parent: Vec<String> = parent.split('/').skip(depth).map(String::from).collect();
                (is_shown(&item) && !parent.is_empty()).then_some(Found { parent, item })
            })
            .collect())
    })
}
