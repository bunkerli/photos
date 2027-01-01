//! Every vault's blob index in shared tables keyed by vault. Lists of hashes go in as arrays, so a
//! batch is one round trip however many blobs it names.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use anyhow::Result;
use bytes::Bytes;

use crate::pack::{BlobBytes, PackRecord};
use crate::pack_index::{Location, PackIndex, PackIndexes, PackRewrite, location};
use crate::sql::{self, Conn, Pool, Value, args};

pub struct PgPackIndexes {
    pool: Arc<Pool>,
}

impl PgPackIndexes {
    pub fn new(pool: Arc<Pool>) -> Self {
        Self { pool }
    }
}

impl PackIndexes for PgPackIndexes {
    fn open(&self, vault: &str) -> Result<Box<dyn PackIndex>> {
        Ok(Box::new(PgPackIndex { pool: self.pool.clone(), vault: vault.to_string() }))
    }

    fn exists(&self, _vault: &str) -> bool {
        true
    }
}

struct PgPackIndex {
    pool: Arc<Pool>,
    vault: String,
}

fn hashes(list: &[[u8; 32]]) -> Value {
    Value::list(list)
}

const LOCATE_SQL: &str = "SELECT b.hash, p.hash, b.pack_offset, b.length, CASE WHEN ?3 THEN s.bytes END, 0 AS loose
    FROM blob_index b LEFT JOIN blob_packs p ON p.id = b.pack
    LEFT JOIN blob_staged s ON s.vault = b.vault AND s.hash = b.hash
    WHERE b.vault = ?1 AND b.hash = ANY(?2)
    UNION ALL SELECT l.hash, NULL, NULL, l.length, NULL, 1 FROM blob_loose l WHERE l.vault = ?1 AND l.hash = ANY(?2)
    ORDER BY loose";

impl PgPackIndex {
    fn pack_id(&self, conn: &dyn Conn, name: &[u8; 32]) -> Result<i64> {
        conn.execute("INSERT INTO blob_packs (vault, hash) VALUES (?1, ?2) ON CONFLICT (vault, hash) DO NOTHING", args![&self.vault, name])?;
        conn.query_one("SELECT id FROM blob_packs WHERE vault = ?1 AND hash = ?2", args![&self.vault, name])?.get(0)
    }
}

impl PackIndex for PgPackIndex {
    fn loose_indexed(&self) -> Result<bool> {
        let row = self.pool.get()?.query_opt("SELECT loose_indexed FROM blob_vaults WHERE vault = ?1", args![&self.vault])?;
        Ok(row.map(|r| r.get::<bool>(0)).transpose()?.unwrap_or(false))
    }

    fn mark_loose_indexed(&self) -> Result<()> {
        self.pool.get()?.execute(
            "INSERT INTO blob_vaults (vault, loose_indexed) VALUES (?1, TRUE) ON CONFLICT (vault) DO UPDATE SET loose_indexed = TRUE",
            args![&self.vault],
        )?;
        Ok(())
    }

    fn record_loose(&self, blobs: &[([u8; 32], i64)]) -> Result<()> {
        self.pool.get()?.execute(
            "INSERT INTO blob_loose (vault, hash, length) SELECT ?1, h, l FROM unnest(?2::bytea[], ?3::bigint[]) AS t(h, l)
             ON CONFLICT DO NOTHING",
            args![&self.vault, Value::list(blobs.iter().map(|(h, _)| h)), Value::list(blobs.iter().map(|(_, l)| *l))],
        )?;
        Ok(())
    }

    fn forget_loose(&self, list: &[[u8; 32]]) -> Result<()> {
        self.pool.get()?.execute("DELETE FROM blob_loose WHERE vault = ?1 AND hash = ANY(?2)", args![&self.vault, hashes(list)])?;
        Ok(())
    }

    fn locate(&self, list: &[[u8; 32]], fetch_staged: bool) -> Result<HashMap<[u8; 32], Location>> {
        let rows = self.pool.get()?.query(LOCATE_SQL, args![&self.vault, hashes(list), fetch_staged])?;
        let mut seen = HashSet::new();
        let mut found = HashMap::new();
        for r in rows {
            let hash: [u8; 32] = r.get(0)?;
            if !seen.insert(hash) {
                continue;
            }
            if let Some(at) = location(r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, fetch_staged)? {
                found.insert(hash, at);
            }
        }
        Ok(found)
    }

    fn staged_totals(&self) -> Result<(i64, Option<i64>)> {
        let row = self.pool.get()?.query_one(
            "SELECT CAST(COALESCE(SUM(octet_length(bytes)), 0) AS BIGINT), MIN(staged_at) FROM blob_staged WHERE vault = ?1",
            args![&self.vault],
        )?;
        Ok((row.get(0)?, row.get(1)?))
    }

    fn stage(&self, blobs: &[BlobBytes], now: i64) -> Result<i64> {
        self.pool
            .get()?
            .query_one(
                "WITH incoming AS (SELECT * FROM unnest(?2::bytea[], ?3::bytea[]) AS t(hash, bytes)),
                 fresh AS (INSERT INTO blob_index (vault, hash, length) SELECT ?1, hash, octet_length(bytes) FROM incoming
                           ON CONFLICT DO NOTHING RETURNING hash),
                 staged AS (INSERT INTO blob_staged (vault, hash, bytes, staged_at)
                            SELECT ?1, i.hash, i.bytes, ?4 FROM incoming i JOIN fresh f ON f.hash = i.hash RETURNING octet_length(bytes) AS n)
                 SELECT CAST(COALESCE(SUM(n), 0) AS BIGINT) FROM staged",
                args![
                    &self.vault,
                    Value::list(blobs.iter().map(|b| &b.hash)),
                    Value::list(blobs.iter().map(|b| &b.bytes[..])),
                    now
                ],
            )?
            .get(0)
    }

    fn staged(&self) -> Result<Vec<BlobBytes>> {
        self.pool
            .get()?
            .query("SELECT hash, bytes FROM blob_staged WHERE vault = ?1", args![&self.vault])?
            .iter()
            .map(|r| Ok(BlobBytes { hash: r.get(0)?, bytes: Bytes::from(r.get::<Vec<u8>>(1)?) }))
            .collect()
    }

    fn record_pack(&self, name: &[u8; 32], records: &[PackRecord]) -> Result<()> {
        let conn = self.pool.get()?;
        sql::transaction(&*conn, || {
            let pack = self.pack_id(&*conn, name)?;
            let list: Vec<[u8; 32]> = records.iter().map(|r| r.hash).collect();
            conn.execute(
                "INSERT INTO blob_index (vault, hash, length, pack, pack_offset)
                 SELECT ?1, h, l, ?2, o FROM unnest(?3::bytea[], ?4::bigint[], ?5::bigint[]) AS t(h, l, o)
                 ON CONFLICT (vault, hash) DO UPDATE SET pack = excluded.pack, pack_offset = excluded.pack_offset
                 WHERE blob_index.pack IS NULL",
                args![
                    &self.vault,
                    pack,
                    hashes(&list),
                    Value::list(records.iter().map(|r| r.length as i64)),
                    Value::list(records.iter().map(|r| r.offset as i64))
                ],
            )?;
            conn.execute("DELETE FROM blob_staged WHERE vault = ?1 AND hash = ANY(?2)", args![&self.vault, hashes(&list)])?;
            Ok(())
        })
    }

    fn packed(&self, list: &[[u8; 32]]) -> Result<HashMap<[u8; 32], (i64, Option<i64>)>> {
        self.pool
            .get()?
            .query("SELECT hash, length, pack FROM blob_index WHERE vault = ?1 AND hash = ANY(?2)", args![&self.vault, hashes(list)])?
            .iter()
            .map(|r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))
            .collect()
    }

    fn pack_contents(&self, pack: i64) -> Result<([u8; 32], Vec<([u8; 32], i64, i64)>)> {
        let conn = self.pool.get()?;
        let name = conn.query_one("SELECT hash FROM blob_packs WHERE id = ?1", args![pack])?.get(0)?;
        let rows = conn
            .query("SELECT hash, pack_offset, length FROM blob_index WHERE vault = ?1 AND pack = ?2", args![&self.vault, pack])?
            .iter()
            .map(|r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .collect::<Result<_>>()?;
        Ok((name, rows))
    }

    fn replace_packs(&self, rewrites: &[PackRewrite], removed: &[[u8; 32]]) -> Result<()> {
        let conn = self.pool.get()?;
        sql::transaction(&*conn, || {
            for rewrite in rewrites {
                if let Some((name, records)) = &rewrite.new {
                    let pack = self.pack_id(&*conn, name)?;
                    conn.execute(
                        "UPDATE blob_index SET pack = ?2, pack_offset = t.o FROM unnest(?3::bytea[], ?4::bigint[]) AS t(h, o)
                         WHERE blob_index.vault = ?1 AND blob_index.hash = t.h",
                        args![
                            &self.vault,
                            pack,
                            Value::list(records.iter().map(|r| &r.hash)),
                            Value::list(records.iter().map(|r| r.offset as i64))
                        ],
                    )?;
                }
            }
            conn.execute("DELETE FROM blob_index WHERE vault = ?1 AND hash = ANY(?2)", args![&self.vault, hashes(removed)])?;
            conn.execute("DELETE FROM blob_staged WHERE vault = ?1 AND hash = ANY(?2)", args![&self.vault, hashes(removed)])?;
            conn.execute(
                "DELETE FROM blob_packs WHERE vault = ?1 AND id = ANY(?2)",
                args![&self.vault, Value::list(rewrites.iter().map(|r| r.old))],
            )?;
            Ok(())
        })
    }

    fn total_bytes(&self) -> Result<i64> {
        self.pool
            .get()?
            .query_one("SELECT CAST(COALESCE(SUM(length), 0) AS BIGINT) FROM blob_index WHERE vault = ?1", args![&self.vault])?
            .get(0)
    }
}
