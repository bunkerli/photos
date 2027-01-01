use std::sync::Arc;

use anyhow::Result;

use crate::pointers::{IndexPointer, Pointers, SwapOutcome, checked_swap};
use crate::sql::{self, Conn, Pool, args};

pub struct PgPointers {
    pool: Arc<Pool>,
}

impl PgPointers {
    pub fn new(pool: Arc<Pool>) -> Self {
        Self { pool }
    }
}

fn get(conn: &dyn Conn, vault: &str, name: &str) -> Result<Option<IndexPointer>> {
    conn.query_opt("SELECT pointer FROM index_pointers WHERE vault = ?1 AND name = ?2", args![vault, name])?
        .map(|r| Ok(serde_json::from_str(&r.get::<String>(0)?)?))
        .transpose()
}

impl Pointers for PgPointers {
    fn get(&self, vault: &str, name: &str) -> Result<Option<IndexPointer>> {
        get(&*self.pool.get()?, vault, name)
    }

    fn swap(&self, vault: &str, name: &str, expected: i64, next: IndexPointer) -> Result<SwapOutcome> {
        let conn = self.pool.get()?;
        let outcome = sql::transaction(&*conn, || {
            conn.execute("SELECT pg_advisory_xact_lock(?1, hashtext(?2))", args![super::LOCK_POINTERS, format!("{vault}/{name}")])?;
            let next = match checked_swap(get(&*conn, vault, name)?, expected, next) {
                Ok(next) => next,
                Err(refused) => return Ok(refused),
            };
            conn.execute(
                "INSERT INTO index_pointers (vault, name, pointer) VALUES (?1, ?2, ?3)
                 ON CONFLICT (vault, name) DO UPDATE SET pointer = excluded.pointer",
                args![vault, name, serde_json::to_string(&next)?],
            )?;
            Ok(SwapOutcome::Success(next))
        })?;
        if let SwapOutcome::Success(next) = &outcome {
            tracing::info!(vault = %vault, name = %name, version = next.version, covers = next.covers_n, "index pointer swapped");
        }
        Ok(outcome)
    }
}
