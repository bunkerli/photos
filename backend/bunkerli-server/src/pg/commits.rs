//! Commits as rows `(vault, ordinal)`, each marked while it is a head. Appends to a vault hold an
//! advisory lock for the length of their transaction.

use std::sync::Arc;

use anyhow::Result;

use crate::commits::{CommitRecord, CommitStorage, LockedLog, parse};
use crate::sql::{Conn, Lease, Pool, Value, args};

pub struct PgCommits {
    pool: Arc<Pool>,
}

impl PgCommits {
    pub fn new(pool: Arc<Pool>) -> Self {
        Self { pool }
    }
}

fn records(conn: &dyn Conn, sql: &str, args: &[Value]) -> Result<Vec<Arc<CommitRecord>>> {
    conn.query(sql, args)?.iter().map(|r| Ok(Arc::new(parse(&r.get::<String>(0)?)?))).collect()
}

fn head(conn: &dyn Conn, vault: &str) -> Result<Option<Arc<CommitRecord>>> {
    Ok(records(conn, "SELECT record FROM commits WHERE vault = ?1 ORDER BY ordinal DESC LIMIT 1", args![vault])?.pop())
}

fn count(conn: &dyn Conn, vault: &str) -> Result<i64> {
    conn.query_one("SELECT COALESCE(MAX(ordinal), 0) FROM commits WHERE vault = ?1", args![vault])?.get(0)
}

impl CommitStorage for PgCommits {
    fn head(&self, vault: &str) -> Result<Option<Arc<CommitRecord>>> {
        head(&*self.pool.get()?, vault)
    }

    fn count(&self, vault: &str) -> Result<i64> {
        count(&*self.pool.get()?, vault)
    }

    fn range(&self, vault: &str, start: i64, end: i64) -> Result<Vec<Arc<CommitRecord>>> {
        records(
            &*self.pool.get()?,
            "SELECT record FROM commits WHERE vault = ?1 AND ordinal > ?2 AND ordinal <= ?3 ORDER BY ordinal",
            args![vault, start, end],
        )
    }

    fn heads(&self, vault: &str) -> Result<Vec<Arc<CommitRecord>>> {
        records(&*self.pool.get()?, "SELECT record FROM commits WHERE vault = ?1 AND head ORDER BY ordinal", args![vault])
    }

    fn lock<'a>(&'a self, vault: &'a str) -> Result<Box<dyn LockedLog + 'a>> {
        let conn = self.pool.get()?;
        conn.batch("BEGIN")?;
        let locked = Locked { conn, vault, open: true };
        locked.conn.execute("SELECT pg_advisory_xact_lock(?1, hashtext(?2))", args![super::LOCK_COMMITS, vault])?;
        Ok(Box::new(locked))
    }
}

struct Locked<'a> {
    conn: Lease<'a>,
    vault: &'a str,
    open: bool,
}

impl LockedLog for Locked<'_> {
    fn head(&self) -> Result<Option<Arc<CommitRecord>>> {
        head(&*self.conn, self.vault)
    }

    fn count(&self) -> Result<i64> {
        count(&*self.conn, self.vault)
    }

    fn knows(&self, roots: &[String]) -> Result<bool> {
        let mut unique = roots.to_vec();
        unique.sort();
        unique.dedup();
        let known: i64 = self
            .conn
            .query_one(
                "SELECT COUNT(DISTINCT root_hash) FROM commits WHERE vault = ?1 AND root_hash = ANY(?2)",
                args![self.vault, Value::list(&unique)],
            )?
            .get(0)?;
        Ok(known == unique.len() as i64)
    }

    fn append(&mut self, record: CommitRecord) -> Result<Arc<CommitRecord>> {
        let parents = record.effective_parents();
        if !parents.is_empty() {
            self.conn.execute(
                "UPDATE commits SET head = FALSE WHERE vault = ?1 AND head AND root_hash = ANY(?2)",
                args![self.vault, Value::list(parents)],
            )?;
        }
        self.conn.execute(
            "INSERT INTO commits (vault, ordinal, root_hash, head, record)
             SELECT ?1, COALESCE(MAX(ordinal), 0) + 1, ?2, TRUE, ?3 FROM commits WHERE vault = ?1",
            args![self.vault, &record.root_hash, serde_json::to_string(&record)?],
        )?;
        self.conn.batch("COMMIT")?;
        self.open = false;
        Ok(Arc::new(record))
    }
}

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        if self.open {
            let _ = self.conn.batch("ROLLBACK");
        }
    }
}
