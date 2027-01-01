use std::sync::Arc;

use anyhow::Result;

use crate::deletions::Deletions;
use crate::sql::{Pool, args};
use crate::time::Clock;

pub struct PgDeletions {
    pool: Arc<Pool>,
    clock: Clock,
}

impl PgDeletions {
    pub fn new(pool: Arc<Pool>, clock: Clock) -> Self {
        Self { pool, clock }
    }
}

impl Deletions for PgDeletions {
    fn epoch(&self, vault: &str) -> Result<i64> {
        self.pool.get()?.query_one("SELECT COALESCE(MAX(epoch), 0) FROM deletions WHERE vault = ?1", args![vault])?.get(0)
    }

    fn append(&self, vault: &str, blobs: usize, bytes: i64) -> Result<i64> {
        let ts = crate::time::format_utc(self.clock.now());
        self.pool
            .get()?
            .query_one(
                "INSERT INTO deletions (vault, epoch, ts, blobs, bytes)
                 SELECT ?1, COALESCE(MAX(epoch), 0) + 1, ?2, ?3, ?4 FROM deletions WHERE vault = ?1 RETURNING epoch",
                args![vault, ts, blobs, bytes],
            )?
            .get(0)
    }
}
