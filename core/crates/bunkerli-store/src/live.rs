//! Live queries: what a view reads. A query says what its answer depends on; the store tells the
//! view when a change meets that, and the view asks again. The answer is never pushed.

use std::sync::Arc;

use rusqlite::{Connection, params};
use serde_json::{Value, json};

use crate::change::{Dep, KeyRange};
use crate::local_head::LocalHead;
use crate::ops::registry::{BoxFuture, Drafter};
use crate::ops::Queue;
use crate::store::Store;
use crate::Result;

/// What a query can read.
#[derive(Clone)]
pub struct QueryCx {
    pub store: Store,
    pub head: LocalHead,
    pub engine: Arc<dyn Drafter>,
    pub queue: Queue,
    /// The bytes sent and to send for an operation, known only to the process running the steps.
    pub bytes: Arc<dyn Fn(&str) -> (i64, i64) + Send + Sync>,
}

pub trait LiveQuery: Send + Sync {
    fn deps(&self) -> Vec<Dep>;
    fn run<'a>(&'a self, cx: &'a QueryCx) -> BoxFuture<'a, Result<Value>>;
}

fn now(done: Result<Value>) -> BoxFuture<'static, Result<Value>> {
    Box::pin(async move { done })
}

fn table_dep(table: &str, range: KeyRange) -> Vec<Dep> {
    vec![Dep::Table { table: table.into(), range }]
}

pub struct FileDuplicates {
    pub limit: i64,
}

impl LiveQuery for FileDuplicates {
    fn deps(&self) -> Vec<Dep> {
        table_dep("p_file_contents_items", KeyRange::all())
    }

    fn run<'a>(&'a self, cx: &'a QueryCx) -> BoxFuture<'a, Result<Value>> {
        now(cx.store.read(|db| {
            const GROUPS: &str = "SELECT hash FROM p_file_contents_items GROUP BY hash HAVING count(*) > 1";
            let hashes: Vec<String> = db
                .prepare(&format!("{GROUPS} ORDER BY hash LIMIT ?1"))?
                .query_map([self.limit], |r| r.get(0))?
                .collect::<std::result::Result<_, _>>()?;
            let total: i64 = db.query_row(&format!("SELECT count(*) FROM ({GROUPS})"), [], |r| r.get(0))?;
            let mut groups = Vec::new();
            for hash in hashes {
                let size: i64 = db.query_row("SELECT size FROM p_file_contents_items WHERE hash = ?1 LIMIT 1", [&hash], |r| r.get(0))?;
                let paths: Vec<Vec<String>> = db
                    .prepare("SELECT path FROM p_file_contents_items WHERE hash = ?1 ORDER BY path")?
                    .query_map([&hash], |r| r.get::<_, String>(0))?
                    .map(|p| p.map(|p| p.split('/').map(String::from).collect()))
                    .collect::<std::result::Result<_, _>>()?;
                groups.push(json!({"hash": hash, "size": size, "paths": paths}));
            }
            Ok(json!({"total": total, "groups": groups}))
        }))
    }
}

/// The columns of a listing row, in order.
pub const LISTING_COLUMNS: [&str; 13] =
    ["name", "hash", "type", "size", "count", "id", "modified", "created", "x", "state", "op", "error", "pending_inside"];

/// The entries of a folder of the local head, each with the state of its upload or conflict if it
/// has one, and the items with a state whose file is not in the head. Rows are lists in the order
/// of [`LISTING_COLUMNS`], which cross a boundary more cheaply than maps.
pub struct DirListing {
    pub root: String,
    pub path: Vec<String>,
}

impl LiveQuery for DirListing {
    fn deps(&self) -> Vec<Dep> {
        vec![
            Dep::Tree { root: self.root.clone(), path: self.path.clone() },
            Dep::Status { root: self.root.clone(), path: self.path.clone() },
        ]
    }

    fn run<'a>(&'a self, cx: &'a QueryCx) -> BoxFuture<'a, Result<Value>> {
        Box::pin(async move {
            let head = LocalHead::new(&self.root);
            let local = cx.store.read(|db| head.local(db))?;
            let mut dir = None;
            if let Some(local) = &local {
                if self.path.is_empty() {
                    dir = Some(local.clone());
                } else if let Some(entry) = cx.engine.lookup(local, &self.path).await? {
                    if entry["type"] == "dir" {
                        dir = entry["hash"].as_str().map(String::from);
                    }
                }
            }
            let entries = match &dir {
                Some(dir) => cx.engine.read_dir(dir).await?,
                None => Vec::new(),
            };
            let statuses = cx.store.read(|db| head.statuses_under(db, &self.path))?;
            Ok(listing_of(local, &self.path, &entries, &statuses))
        })
    }
}

/// A folder's rows as [DirListing] gives them: its `entries` with the upload state of each, and
/// the items being written into it that are not in its entries yet.
pub fn listing_of(local: Option<String>, path: &[String], entries: &[Value], statuses: &[crate::edits::ItemStatus]) -> Value {
    let depth = path.len();
    let mut direct = std::collections::HashMap::new();
    let mut below: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    for s in statuses {
        if s.path.len() == depth + 1 {
            direct.insert(s.path[depth].clone(), s);
        } else if s.path.len() > depth + 1 {
            *below.entry(s.path[depth].clone()).or_default() += 1;
        }
    }
    let mut names = std::collections::HashSet::new();
    let mut rows = Vec::new();
    for e in entries {
        let name = e["name"].as_str().unwrap_or("").to_string();
        let s = direct.get(&name);
        rows.push(json!([
            name, e["hash"], e["type"], e["size"], e["count"], e["id"], e["modified"], e["created"], e["x"],
            s.map(|s| &s.state), s.map(|s| &s.op), s.and_then(|s| s.error.as_ref()), below.get(&name).copied().unwrap_or(0),
        ]));
        names.insert(name);
    }
    let mut missing = Vec::new();
    let mut keys: Vec<&String> = direct.keys().collect();
    keys.sort();
    for name in keys {
        if !names.contains(name) {
            let s = direct[name];
            missing.push(json!([name, s.state, s.op, s.error, s.item]));
        }
    }
    json!({"root": local, "rows": rows, "missing": missing})
}

fn cell(v: rusqlite::types::Value) -> Value {
    match v {
        rusqlite::types::Value::Null => Value::Null,
        rusqlite::types::Value::Integer(n) => json!(n),
        rusqlite::types::Value::Real(f) => json!(f),
        rusqlite::types::Value::Text(t) => json!(t),
        rusqlite::types::Value::Blob(b) => json!(b.iter().map(|x| format!("{x:02x}")).collect::<String>()),
    }
}

fn rows_as_objects(db: &Connection, sql: &str, args: impl rusqlite::Params) -> Result<Vec<Value>> {
    let mut stmt = db.prepare(sql)?;
    let names: Vec<String> = stmt.column_names().map(|s| s.to_string()).collect();
    let rows = stmt.query_map(args, |r| {
        let mut map = serde_json::Map::new();
        for (i, name) in names.iter().enumerate() {
            map.insert(name.clone(), cell(r.get(i)?));
        }
        Ok(Value::Object(map))
    })?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

/// Rows of a projection table with `key` in a range, in key order, as objects.
pub struct TableRange {
    pub table: String,
    pub from: Option<String>,
    pub to: Option<String>,
    pub limit: i64,
}

impl LiveQuery for TableRange {
    fn deps(&self) -> Vec<Dep> {
        table_dep(&self.table, KeyRange { from: self.from.clone(), to: self.to.clone() })
    }
    fn run<'a>(&'a self, cx: &'a QueryCx) -> BoxFuture<'a, Result<Value>> {
        now(cx.store.read(|db| {
            let rows = rows_as_objects(
                db,
                &format!("SELECT * FROM {} WHERE (?1 IS NULL OR key >= ?1) AND (?2 IS NULL OR key <= ?2) ORDER BY key LIMIT ?3", self.table),
                params![self.from, self.to, self.limit],
            )?;
            Ok(json!({"rows": rows}))
        }))
    }
}

/// The range of item keys that start with `prefix`.
fn prefix_bounds(prefix: &str) -> (String, String) {
    (prefix.to_string(), format!("{prefix}\u{ffff}"))
}

pub struct OrderedKeys {
    pub table: String,
    pub prefix: Option<String>,
}

impl LiveQuery for OrderedKeys {
    fn deps(&self) -> Vec<Dep> {
        table_dep(&self.table, KeyRange::all())
    }
    fn run<'a>(&'a self, cx: &'a QueryCx) -> BoxFuture<'a, Result<Value>> {
        now(cx.store.read(|db| {
            let keys: Vec<String> = match &self.prefix {
                None => db
                    .prepare(&format!("SELECT item_key FROM {} ORDER BY sort_key, item_key", self.table))?
                    .query_map([], |r| r.get(0))?
                    .collect::<std::result::Result<_, _>>()?,
                Some(prefix) => {
                    let (lo, hi) = prefix_bounds(prefix);
                    db.prepare(&format!("SELECT item_key FROM {} WHERE item_key >= ?1 AND item_key < ?2 ORDER BY sort_key, item_key", self.table))?
                        .query_map([lo, hi], |r| r.get(0))?
                        .collect::<std::result::Result<_, _>>()?
                }
            };
            Ok(json!({"keys": keys}))
        }))
    }
}
