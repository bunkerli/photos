use rusqlite::types::Value as Sql;
use rusqlite::{Connection, params, params_from_iter};

use super::{Changed, Projection, ProjectionSource, SourceChange, SourceItem, table_name};
use crate::Result;

/// A row per source item: how an item becomes a key and a row.
pub trait KeyedProjection: Send + Sync + 'static {
    fn name(&self) -> &str;
    fn version(&self) -> i64;
    fn source(&self) -> ProjectionSource;
    fn table(&self) -> &str;
    /// Column names and SQL types after the `key` column.
    fn columns(&self) -> Vec<(&str, &str)>;
    fn key(&self, item: &SourceItem) -> Option<String>;
    fn row(&self, item: &SourceItem) -> Option<Vec<Sql>>;
    /// False if no column depends on a file's hash, so an upload finishing changes nothing.
    fn reads_hash(&self) -> bool {
        true
    }
    /// Extra indexes, created with the table.
    fn create_more(&self, _db: &Connection) -> Result<()> {
        Ok(())
    }
}

pub struct Keyed<T: KeyedProjection>(pub T);

impl<T: KeyedProjection> Projection for Keyed<T> {
    fn name(&self) -> &str {
        self.0.name()
    }
    fn version(&self) -> i64 {
        self.0.version()
    }
    fn source(&self) -> ProjectionSource {
        self.0.source()
    }

    fn create(&self, db: &Connection) -> Result<()> {
        let table = table_name(self.0.name(), self.0.table());
        let cols: String = self.0.columns().iter().map(|(n, t)| format!(", {n} {t}")).collect();
        db.execute_batch(&format!("CREATE TABLE IF NOT EXISTS {table} (key TEXT PRIMARY KEY{cols})"))?;
        self.0.create_more(db)
    }

    fn apply(&self, db: &Connection, change: &SourceChange, out: &mut Changed) -> Result<()> {
        if change.uploaded && !self.0.reads_hash() {
            return Ok(());
        }
        let table = table_name(self.0.name(), self.0.table());
        let old = change.old.as_ref().and_then(|i| self.0.key(i));
        let now = change.now.as_ref().and_then(|i| self.0.key(i));
        if let Some(old) = &old {
            if Some(old) != now.as_ref() {
                db.execute(&format!("DELETE FROM {table} WHERE key = ?1"), [old])?;
                out.key(&table, old);
            }
        }
        if let (Some(now), Some(item)) = (&now, &change.now) {
            match self.0.row(item) {
                None => {
                    db.execute(&format!("DELETE FROM {table} WHERE key = ?1"), [now])?;
                }
                Some(values) => {
                    let names: String = self.0.columns().iter().map(|(n, _)| format!(", {n}")).collect();
                    let marks = vec!["?"; values.len() + 1].join(",");
                    let args = std::iter::once(Sql::Text(now.clone())).chain(values);
                    db.execute(&format!("INSERT OR REPLACE INTO {table} (key{names}) VALUES ({marks})"), params_from_iter(args))?;
                }
            }
            out.key(&table, now);
        }
        Ok(())
    }

    fn clear(&self, db: &Connection) -> Result<()> {
        db.execute(&format!("DELETE FROM {}", table_name(self.0.name(), self.0.table())), [])?;
        Ok(())
    }

    fn drop_tables(&self, db: &Connection) -> Result<()> {
        db.execute(&format!("DROP TABLE IF EXISTS {}", table_name(self.0.name(), self.0.table())), [])?;
        Ok(())
    }
}

/// Counts (and sums of a weight) per group of source items.
pub trait GroupedProjection: Send + Sync + 'static {
    fn name(&self) -> &str;
    fn version(&self) -> i64;
    fn source(&self) -> ProjectionSource;
    fn table(&self) -> &str;
    fn group(&self, item: &SourceItem) -> Option<String>;
    fn weight(&self, _item: &SourceItem) -> i64 {
        0
    }
    fn reads_hash(&self) -> bool {
        true
    }
}

pub struct Grouped<T: GroupedProjection>(pub T);

impl<T: GroupedProjection> Grouped<T> {
    fn add(&self, db: &Connection, table: &str, group: &str, n: i64, weight: i64) -> Result<()> {
        db.execute(
            &format!("INSERT INTO {table} (grp, n, sum) VALUES (?1, ?2, ?3) ON CONFLICT(grp) DO UPDATE SET n = n + ?2, sum = sum + ?3"),
            params![group, n, weight],
        )?;
        db.execute(&format!("DELETE FROM {table} WHERE grp = ?1 AND n <= 0"), [group])?;
        Ok(())
    }
}

impl<T: GroupedProjection> Projection for Grouped<T> {
    fn name(&self) -> &str {
        self.0.name()
    }
    fn version(&self) -> i64 {
        self.0.version()
    }
    fn source(&self) -> ProjectionSource {
        self.0.source()
    }

    fn create(&self, db: &Connection) -> Result<()> {
        db.execute_batch(&format!(
            "CREATE TABLE IF NOT EXISTS {} (grp TEXT PRIMARY KEY, n INTEGER NOT NULL, sum INTEGER NOT NULL)",
            table_name(self.0.name(), self.0.table())
        ))?;
        Ok(())
    }

    fn apply(&self, db: &Connection, change: &SourceChange, out: &mut Changed) -> Result<()> {
        if change.uploaded && !self.0.reads_hash() {
            return Ok(());
        }
        let table = table_name(self.0.name(), self.0.table());
        let of = |item: &Option<SourceItem>| item.as_ref().and_then(|i| self.0.group(i).map(|g| (g, self.0.weight(i))));
        let (old, now) = (of(&change.old), of(&change.now));
        if old == now {
            return Ok(());
        }
        if let Some((group, weight)) = old {
            self.add(db, &table, &group, -1, -weight)?;
            out.key(&table, &group);
        }
        if let Some((group, weight)) = now {
            self.add(db, &table, &group, 1, weight)?;
            out.key(&table, &group);
        }
        Ok(())
    }

    fn clear(&self, db: &Connection) -> Result<()> {
        db.execute(&format!("DELETE FROM {}", table_name(self.0.name(), self.0.table())), [])?;
        Ok(())
    }

    fn drop_tables(&self, db: &Connection) -> Result<()> {
        db.execute(&format!("DROP TABLE IF EXISTS {}", table_name(self.0.name(), self.0.table())), [])?;
        Ok(())
    }
}

/// Rows in an order, read by position.
pub trait OrderedProjection: Send + Sync + 'static {
    fn name(&self) -> &str;
    fn version(&self) -> i64;
    fn source(&self) -> ProjectionSource;
    fn table(&self) -> &str;
    /// `(sort key, item key, payload)`; rows sort by sort key, then item key.
    fn sort_key(&self, item: &SourceItem) -> Option<(String, String, String)>;
    fn reads_hash(&self) -> bool {
        true
    }
}

pub struct Ordered<T: OrderedProjection>(pub T);

impl<T: OrderedProjection> Projection for Ordered<T> {
    fn name(&self) -> &str {
        self.0.name()
    }
    fn version(&self) -> i64 {
        self.0.version()
    }
    fn source(&self) -> ProjectionSource {
        self.0.source()
    }

    fn create(&self, db: &Connection) -> Result<()> {
        let table = table_name(self.0.name(), self.0.table());
        db.execute_batch(&format!(
            "CREATE TABLE IF NOT EXISTS {table} (sort_key TEXT NOT NULL, item_key TEXT NOT NULL, payload TEXT NOT NULL, PRIMARY KEY (sort_key, item_key));
             CREATE INDEX IF NOT EXISTS {table}_by_item ON {table} (item_key);"
        ))?;
        Ok(())
    }

    fn apply(&self, db: &Connection, change: &SourceChange, out: &mut Changed) -> Result<()> {
        if change.uploaded && !self.0.reads_hash() {
            return Ok(());
        }
        let table = table_name(self.0.name(), self.0.table());
        let old = change.old.as_ref().and_then(|i| self.0.sort_key(i));
        let now = change.now.as_ref().and_then(|i| self.0.sort_key(i));
        if old == now {
            return Ok(());
        }
        if let Some((sort, item, _)) = &old {
            db.execute(&format!("DELETE FROM {table} WHERE sort_key = ?1 AND item_key = ?2"), [sort, item])?;
        }
        if let Some((sort, item, payload)) = &now {
            db.execute(&format!("INSERT OR REPLACE INTO {table} (sort_key, item_key, payload) VALUES (?1, ?2, ?3)"), [sort, item, payload])?;
        }
        out.all(&table);
        Ok(())
    }

    fn clear(&self, db: &Connection) -> Result<()> {
        db.execute(&format!("DELETE FROM {}", table_name(self.0.name(), self.0.table())), [])?;
        Ok(())
    }

    fn drop_tables(&self, db: &Connection) -> Result<()> {
        db.execute(&format!("DROP TABLE IF EXISTS {}", table_name(self.0.name(), self.0.table())), [])?;
        Ok(())
    }
}

pub use crate::ordered::{ordered_count, ordered_position, ordered_window};

/// Text to find items by: what key and text an item has.
pub trait SearchProjection: Send + Sync + 'static {
    fn name(&self) -> &str;
    fn version(&self) -> i64;
    fn source(&self) -> ProjectionSource;
    fn table(&self) -> &str;
    fn text(&self, item: &SourceItem) -> Option<(String, String)>;
}

pub struct Search<T: SearchProjection>(pub T);

impl<T: SearchProjection> Search<T> {
    fn remove(&self, db: &Connection, table: &str, key: &str) -> Result<()> {
        use rusqlite::OptionalExtension;
        let rid: Option<i64> = db.query_row(&format!("SELECT rid FROM {table}_keys WHERE key = ?1"), [key], |r| r.get(0)).optional()?;
        if let Some(rid) = rid {
            db.execute(&format!("DELETE FROM {table} WHERE rowid = ?1"), [rid])?;
            db.execute(&format!("DELETE FROM {table}_keys WHERE key = ?1"), [key])?;
        }
        Ok(())
    }
}

impl<T: SearchProjection> Projection for Search<T> {
    fn name(&self) -> &str {
        self.0.name()
    }
    fn version(&self) -> i64 {
        self.0.version()
    }
    fn source(&self) -> ProjectionSource {
        self.0.source()
    }

    fn create(&self, db: &Connection) -> Result<()> {
        let table = table_name(self.0.name(), self.0.table());
        db.execute_batch(&format!(
            "CREATE VIRTUAL TABLE IF NOT EXISTS {table} USING fts5(text);
             CREATE TABLE IF NOT EXISTS {table}_keys (key TEXT PRIMARY KEY, rid INTEGER NOT NULL);"
        ))?;
        Ok(())
    }

    fn apply(&self, db: &Connection, change: &SourceChange, out: &mut Changed) -> Result<()> {
        let table = table_name(self.0.name(), self.0.table());
        let old = change.old.as_ref().and_then(|i| self.0.text(i));
        let now = change.now.as_ref().and_then(|i| self.0.text(i));
        if old == now {
            return Ok(());
        }
        if let Some((old_key, _)) = &old {
            if Some(old_key) != now.as_ref().map(|n| &n.0) {
                self.remove(db, &table, old_key)?;
                out.key(&table, old_key);
            }
        }
        if let Some((key, text)) = &now {
            self.remove(db, &table, key)?;
            db.execute(&format!("INSERT INTO {table} (text) VALUES (?1)"), [text])?;
            db.execute(&format!("INSERT OR REPLACE INTO {table}_keys (key, rid) VALUES (?1, ?2)"), params![key, db.last_insert_rowid()])?;
            out.key(&table, key);
        }
        Ok(())
    }

    fn clear(&self, db: &Connection) -> Result<()> {
        let table = table_name(self.0.name(), self.0.table());
        db.execute(&format!("DELETE FROM {table}"), [])?;
        db.execute(&format!("DELETE FROM {table}_keys"), [])?;
        Ok(())
    }

    fn drop_tables(&self, db: &Connection) -> Result<()> {
        let table = table_name(self.0.name(), self.0.table());
        db.execute(&format!("DROP TABLE IF EXISTS {table}"), [])?;
        db.execute(&format!("DROP TABLE IF EXISTS {table}_keys"), [])?;
        Ok(())
    }
}

/// The keys whose text matches `query` (FTS5 syntax), best first.
pub fn search_find(db: &Connection, table: &str, query: &str, limit: i64) -> Result<Vec<String>> {
    let mut stmt = db.prepare(&format!(
        "SELECT k.key FROM {table} f JOIN {table}_keys k ON k.rid = f.rowid WHERE {table} MATCH ?1 ORDER BY rank LIMIT ?2"
    ))?;
    Ok(stmt.query_map(params![query, limit], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?)
}
