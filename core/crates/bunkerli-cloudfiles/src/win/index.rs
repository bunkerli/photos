//! What this provider put on disk for one sync root: for each placeholder, by its identity, where
//! it is, the content version it holds and the last-write time it was given, which tells an edit
//! made in Explorer from a file still uploading. Also the anchor the disk was brought up to.

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, params};

#[derive(Clone, Debug)]
pub struct Row {
    pub identity: String,
    pub path: Vec<String>,
    pub version: String,
    pub written: i64,
}

pub struct Index {
    db: Mutex<Connection>,
}

fn join(path: &[String]) -> String {
    path.join("/")
}

fn split(path: &str) -> Vec<String> {
    path.split('/').filter(|p| !p.is_empty()).map(String::from).collect()
}

impl Index {
    pub fn open(file: &Path) -> rusqlite::Result<Index> {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let db = Connection::open(file)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS items (identity TEXT PRIMARY KEY, path TEXT NOT NULL, version TEXT NOT NULL, written INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS items_path ON items(path);
             CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )?;
        Ok(Index { db: Mutex::new(db) })
    }

    fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
        Ok(Row { identity: r.get(0)?, path: split(&r.get::<_, String>(1)?), version: r.get(2)?, written: r.get(3)? })
    }

    pub fn get(&self, identity: &str) -> Option<Row> {
        let db = self.db.lock().unwrap();
        db.query_row("SELECT identity, path, version, written FROM items WHERE identity = ?1", [identity], Self::row).optional().ok().flatten()
    }

    pub fn put(&self, row: &Row) {
        let db = self.db.lock().unwrap();
        let _ = db.execute("DELETE FROM items WHERE path = ?1 AND identity != ?2", params![join(&row.path), row.identity]);
        if let Err(e) = db.execute(
            "INSERT INTO items (identity, path, version, written) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(identity) DO UPDATE SET path = excluded.path, version = excluded.version, written = excluded.written",
            params![row.identity, join(&row.path), row.version, row.written],
        ) {
            log::warn!("index: {e}");
        }
    }

    /// Forgets `path` and everything under it.
    pub fn remove_under(&self, path: &[String]) {
        let db = self.db.lock().unwrap();
        let p = join(path);
        let _ = db.execute("DELETE FROM items WHERE path = ?1 OR substr(path, 1, length(?1) + 1) = ?1 || '/'", [p]);
    }

    /// `from` and everything under it are now at `to`.
    pub fn move_under(&self, from: &[String], to: &[String]) {
        if from == to {
            return;
        }
        let db = self.db.lock().unwrap();
        let (f, t) = (join(from), join(to));
        let _ = db.execute("DELETE FROM items WHERE path = ?1 OR substr(path, 1, length(?1) + 1) = ?1 || '/'", [&t]);
        let _ = db.execute(
            "UPDATE items SET path = ?2 || substr(path, length(?1) + 1) WHERE path = ?1 OR substr(path, 1, length(?1) + 1) = ?1 || '/'",
            params![f, t],
        );
    }

    pub fn anchor(&self) -> Option<String> {
        let db = self.db.lock().unwrap();
        db.query_row("SELECT value FROM meta WHERE key = 'anchor'", [], |r| r.get(0)).optional().ok().flatten()
    }

    pub fn set_anchor(&self, anchor: Option<&str>) {
        let db = self.db.lock().unwrap();
        let _ = match anchor {
            Some(a) => db.execute("INSERT INTO meta (key, value) VALUES ('anchor', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value", [a]),
            None => db.execute("DELETE FROM meta WHERE key = 'anchor'", []),
        };
    }
}
