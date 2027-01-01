//! A vault's blob index: where every blob is, packed (`blobs` + `packs`), staged (`staged`, its
//! bytes kept until enough arrive to fill a pack) or loose (`loose`), and whether the vault's loose
//! files have all been recorded. [`SqlitePackIndexes`] keeps one `<Root>/<vault>/packs.db` per
//! vault; Postgres keeps every vault's in shared tables (`crate::pg::packs`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};

use anyhow::Result;
use bytes::Bytes;
use rusqlite::{Connection, OptionalExtension, params};

use crate::pack::{BlobBytes, PackRecord};

const INDEX_SCHEMA_VERSION: i64 = 3;
const MAX_READERS: usize = 8;

pub enum Location {
    Loose,
    Packed { pack: [u8; 32], offset: u64, length: u32 },
    /// The staged bytes, or none when they were not asked for.
    Staged(Vec<u8>),
}

/// A pack rewritten without some of its blobs: the old pack's id and, unless nothing was kept, the
/// new pack's name and where each kept blob sits in it.
pub struct PackRewrite {
    pub old: i64,
    pub new: Option<([u8; 32], Vec<PackRecord>)>,
}

pub trait PackIndexes: Send + Sync {
    fn open(&self, vault: &str) -> Result<Box<dyn PackIndex>>;
    /// Whether the vault has an index yet (opening one creates it).
    fn exists(&self, vault: &str) -> bool;
}

pub trait PackIndex: Send + Sync {
    fn loose_indexed(&self) -> Result<bool>;
    fn mark_loose_indexed(&self) -> Result<()>;
    /// Records loose blobs whose files are already durable.
    fn record_loose(&self, blobs: &[([u8; 32], i64)]) -> Result<()>;
    fn forget_loose(&self, hashes: &[[u8; 32]]) -> Result<()>;
    /// Where each of `hashes` the index knows is; staged bytes only when `fetch_staged`.
    fn locate(&self, hashes: &[[u8; 32]], fetch_staged: bool) -> Result<HashMap<[u8; 32], Location>>;
    /// Bytes staged and when the oldest of them was.
    fn staged_totals(&self) -> Result<(i64, Option<i64>)>;
    /// Stages those of `blobs` the index does not have; returns the bytes it staged.
    fn stage(&self, blobs: &[BlobBytes], now: i64) -> Result<i64>;
    fn staged(&self) -> Result<Vec<BlobBytes>>;
    /// Points `records` at pack `name` (already durable) and clears their staged copies.
    fn record_pack(&self, name: &[u8; 32], records: &[PackRecord]) -> Result<()>;
    /// Length and pack id of those of `hashes` that are packed or staged.
    fn packed(&self, hashes: &[[u8; 32]]) -> Result<HashMap<[u8; 32], (i64, Option<i64>)>>;
    /// A pack's name and its blobs: hash, offset, length.
    fn pack_contents(&self, pack: i64) -> Result<([u8; 32], Vec<([u8; 32], i64, i64)>)>;
    /// In one transaction: moves rewritten packs' rows to their new packs, drops `removed`, drops
    /// the old packs.
    fn replace_packs(&self, rewrites: &[PackRewrite], removed: &[[u8; 32]]) -> Result<()>;
    /// Bytes of blobs packed or staged.
    fn total_bytes(&self) -> Result<i64>;
}

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS packs (
    id   INTEGER PRIMARY KEY,
    hash BLOB NOT NULL UNIQUE
) STRICT;
CREATE TABLE IF NOT EXISTS blobs (
    hash   BLOB PRIMARY KEY,
    length INTEGER NOT NULL,
    pack   INTEGER,
    offset INTEGER
) STRICT, WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS staged (
    hash      BLOB PRIMARY KEY,
    bytes     BLOB NOT NULL,
    staged_at INTEGER NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS loose (
    hash   BLOB PRIMARY KEY,
    length INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;
";

/// Where a blob is, in one statement: packed (pack hash, offset, length), staged (its bytes when
/// `?2`), or loose (the last column).
const LOOKUP_SQL: &str = "SELECT p.hash, b.offset, b.length, CASE WHEN ?2 THEN s.bytes END, 0 FROM blobs b
    LEFT JOIN packs p ON p.id = b.pack LEFT JOIN staged s ON s.hash = b.hash WHERE b.hash = ?1
    UNION ALL SELECT NULL, NULL, length, NULL, 1 FROM loose WHERE hash = ?1 LIMIT 1";

pub struct SqlitePackIndexes {
    root: PathBuf,
}

impl SqlitePackIndexes {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn path(&self, vault: &str) -> PathBuf {
        self.root.join(vault).join("packs.db")
    }
}

impl PackIndexes for SqlitePackIndexes {
    fn open(&self, vault: &str) -> Result<Box<dyn PackIndex>> {
        let path = self.path(vault);
        let conn = open_index(&path)?;
        Ok(Box::new(SqliteIndex {
            path,
            conn: Mutex::new(conn),
            readers: Mutex::new(Readers { idle: Vec::new(), open: 0 }),
            reader_freed: Condvar::new(),
        }))
    }

    fn exists(&self, vault: &str) -> bool {
        self.path(vault).exists()
    }
}

/// One writer connection, and reader connections so concurrent lookups of one vault run side by
/// side (WAL).
struct SqliteIndex {
    path: PathBuf,
    conn: Mutex<Connection>,
    readers: Mutex<Readers>,
    reader_freed: Condvar,
}

struct Readers {
    idle: Vec<Connection>,
    open: usize,
}

impl SqliteIndex {
    /// Runs `work` on one of at most [`MAX_READERS`] reader connections, waiting for one to come back
    /// when all are busy (a lookup takes microseconds; opening a connection takes far longer).
    fn read<T>(&self, work: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let conn = {
            let mut readers = self.readers.lock().unwrap();
            loop {
                if let Some(conn) = readers.idle.pop() {
                    break conn;
                }
                if readers.open < MAX_READERS {
                    readers.open += 1;
                    drop(readers);
                    let opened = Connection::open_with_flags(&self.path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                        .and_then(|c| c.busy_timeout(std::time::Duration::from_secs(30)).map(|_| c));
                    match opened {
                        Ok(conn) => break conn,
                        Err(e) => {
                            self.readers.lock().unwrap().open -= 1;
                            self.reader_freed.notify_one();
                            return Err(e.into());
                        }
                    }
                }
                readers = self.reader_freed.wait(readers).unwrap();
            }
        };
        let result = work(&conn);
        self.readers.lock().unwrap().idle.push(conn);
        self.reader_freed.notify_one();
        result
    }
}

impl PackIndex for SqliteIndex {
    fn loose_indexed(&self) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.query_row("SELECT 1 FROM meta WHERE key = 'loose_indexed'", [], |_| Ok(())).optional()?.is_some())
    }

    fn mark_loose_indexed(&self) -> Result<()> {
        self.conn.lock().unwrap().execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('loose_indexed', '1')", [])?;
        Ok(())
    }

    /// One blob is written without its own fsync: if a power cut loses the row, the next upload of
    /// the blob finds the file and a read that misses checks it.
    fn record_loose(&self, blobs: &[([u8; 32], i64)]) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        if let [(hash, length)] = blobs {
            conn.pragma_update(None, "synchronous", "NORMAL")?;
            let inserted = conn
                .prepare_cached("INSERT OR IGNORE INTO loose (hash, length) VALUES (?1, ?2)")
                .and_then(|mut insert| insert.execute(params![&hash[..], length]));
            conn.pragma_update(None, "synchronous", "FULL")?;
            inserted?;
            return Ok(());
        }
        let tx = conn.unchecked_transaction()?;
        {
            let mut insert = tx.prepare_cached("INSERT OR IGNORE INTO loose (hash, length) VALUES (?1, ?2)")?;
            for (hash, length) in blobs {
                insert.execute(params![&hash[..], length])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    fn forget_loose(&self, hashes: &[[u8; 32]]) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let mut delete = conn.prepare_cached("DELETE FROM loose WHERE hash = ?1")?;
        for hash in hashes {
            delete.execute([&hash[..]])?;
        }
        Ok(())
    }

    fn locate(&self, hashes: &[[u8; 32]], fetch_staged: bool) -> Result<HashMap<[u8; 32], Location>> {
        self.read(|conn| {
            let mut found = HashMap::new();
            // One read transaction for a list: each statement on its own would take and drop the WAL
            // read lock, which the unix VFS guards with a process-wide mutex.
            let many = hashes.len() > 1;
            if many {
                conn.execute_batch("BEGIN")?;
            }
            let looked = hashes.iter().try_for_each(|hash| -> Result<()> {
                if let Some(location) = locate_in(conn, hash, fetch_staged)? {
                    found.insert(*hash, location);
                }
                Ok(())
            });
            if many {
                conn.execute_batch("COMMIT")?;
            }
            looked.map(|()| found)
        })
    }

    fn staged_totals(&self) -> Result<(i64, Option<i64>)> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.query_row("SELECT COALESCE(SUM(length(bytes)), 0), MIN(staged_at) FROM staged", [], |r| Ok((r.get(0)?, r.get(1)?)))?)
    }

    fn stage(&self, blobs: &[BlobBytes], now: i64) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        let tx = conn.unchecked_transaction()?;
        let mut added = 0i64;
        {
            let mut row = tx.prepare_cached("INSERT INTO blobs (hash, length) VALUES (?1, ?2) ON CONFLICT (hash) DO NOTHING")?;
            let mut copy = tx.prepare_cached("INSERT INTO staged (hash, bytes, staged_at) VALUES (?1, ?2, ?3)")?;
            for blob in blobs {
                if row.execute(params![&blob.hash[..], blob.bytes.len() as i64])? == 1 {
                    copy.execute(params![&blob.hash[..], &blob.bytes[..], now])?;
                    added += blob.bytes.len() as i64;
                }
            }
        }
        tx.commit()?;
        Ok(added)
    }

    fn staged(&self) -> Result<Vec<BlobBytes>> {
        let conn = self.conn.lock().unwrap();
        let mut all = conn.prepare("SELECT hash, bytes FROM staged")?;
        all.query_map([], |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?)))?
            .map(|row| {
                let (hash, bytes) = row?;
                Ok(BlobBytes { hash: hash.try_into().map_err(|_| anyhow::anyhow!("bad staged hash"))?, bytes: Bytes::from(bytes) })
            })
            .collect()
    }

    fn record_pack(&self, name: &[u8; 32], records: &[PackRecord]) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let tx = conn.unchecked_transaction()?;
        tx.execute("INSERT INTO packs (hash) VALUES (?1) ON CONFLICT (hash) DO NOTHING", [&name[..]])?;
        let pack_id: i64 = tx.query_row("SELECT id FROM packs WHERE hash = ?1", [&name[..]], |r| r.get(0))?;
        {
            let mut upsert = tx.prepare_cached(
                "INSERT INTO blobs (hash, length, pack, offset) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (hash) DO UPDATE SET pack = excluded.pack, offset = excluded.offset WHERE blobs.pack IS NULL",
            )?;
            let mut unstage = tx.prepare_cached("DELETE FROM staged WHERE hash = ?1")?;
            for record in records {
                upsert.execute(params![&record.hash[..], record.length as i64, pack_id, record.offset as i64])?;
                unstage.execute([&record.hash[..]])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    fn packed(&self, hashes: &[[u8; 32]]) -> Result<HashMap<[u8; 32], (i64, Option<i64>)>> {
        let conn = self.conn.lock().unwrap();
        let mut find = conn.prepare_cached("SELECT length, pack FROM blobs WHERE hash = ?1")?;
        let mut found = HashMap::new();
        for hash in hashes {
            if let Some(row) = find.query_row([&hash[..]], |r| Ok((r.get(0)?, r.get(1)?))).optional()? {
                found.insert(*hash, row);
            }
        }
        Ok(found)
    }

    fn pack_contents(&self, pack: i64) -> Result<([u8; 32], Vec<([u8; 32], i64, i64)>)> {
        let conn = self.conn.lock().unwrap();
        let name: Vec<u8> = conn.query_row("SELECT hash FROM packs WHERE id = ?1", [pack], |r| r.get(0))?;
        let mut rows = conn.prepare("SELECT hash, offset, length FROM blobs WHERE pack = ?1")?;
        let rows = rows
            .query_map([pack], |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))?
            .map(|row| {
                let (h, o, l) = row?;
                Ok((h.try_into().map_err(|_| anyhow::anyhow!("bad hash"))?, o, l))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok((name.try_into().map_err(|_| anyhow::anyhow!("bad pack hash"))?, rows))
    }

    fn replace_packs(&self, rewrites: &[PackRewrite], removed: &[[u8; 32]]) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let tx = conn.unchecked_transaction()?;
        for rewrite in rewrites {
            if let Some((name, records)) = &rewrite.new {
                tx.execute("INSERT INTO packs (hash) VALUES (?1) ON CONFLICT (hash) DO NOTHING", [&name[..]])?;
                let new_id: i64 = tx.query_row("SELECT id FROM packs WHERE hash = ?1", [&name[..]], |r| r.get(0))?;
                for record in records {
                    tx.execute("UPDATE blobs SET pack = ?1, offset = ?2 WHERE hash = ?3", params![new_id, record.offset as i64, &record.hash[..]])?;
                }
            }
        }
        for hash in removed {
            tx.execute("DELETE FROM blobs WHERE hash = ?1", [&hash[..]])?;
            tx.execute("DELETE FROM staged WHERE hash = ?1", [&hash[..]])?;
        }
        for rewrite in rewrites {
            tx.execute("DELETE FROM packs WHERE id = ?1", [rewrite.old])?;
        }
        tx.commit()?;
        Ok(())
    }

    fn total_bytes(&self) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.query_row("SELECT COALESCE(SUM(length), 0) FROM blobs", [], |r| r.get(0))?)
    }
}

fn locate_in(conn: &Connection, hash: &[u8; 32], fetch_staged: bool) -> Result<Option<Location>> {
    let mut lookup = conn.prepare_cached(LOOKUP_SQL)?;
    let row = lookup
        .query_row(params![&hash[..], fetch_staged], |r| {
            Ok((r.get::<_, Option<Vec<u8>>>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, i64>(2)?, r.get::<_, Option<Vec<u8>>>(3)?, r.get::<_, i64>(4)?))
        })
        .optional()?;
    let Some((pack, offset, length, staged, loose)) = row else { return Ok(None) };
    location(pack, offset, length, staged, loose == 1, fetch_staged)
}

/// A lookup row as a [`Location`]: a row with neither a pack nor staged bytes is staged when the
/// bytes were not asked for, and missing when they were.
pub fn location(
    pack: Option<Vec<u8>>,
    offset: Option<i64>,
    length: i64,
    staged: Option<Vec<u8>>,
    loose: bool,
    fetch_staged: bool,
) -> Result<Option<Location>> {
    Ok(Some(match (loose, pack, staged) {
        (true, _, _) => Location::Loose,
        (_, Some(pack), _) => Location::Packed {
            pack: pack.try_into().map_err(|_| anyhow::anyhow!("bad pack hash"))?,
            offset: offset.unwrap_or(0) as u64,
            length: length as u32,
        },
        (_, None, Some(bytes)) => Location::Staged(bytes),
        (_, None, None) if !fetch_staged => Location::Staged(Vec::new()),
        _ => return Ok(None),
    }))
}

fn open_index(path: &Path) -> Result<Connection> {
    std::fs::create_dir_all(path.parent().unwrap())?;
    let conn = Connection::open(path)?;
    conn.busy_timeout(std::time::Duration::from_secs(30))?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "FULL")?;
    if upgrade_from_text_hashes(&conn)? {
        tracing::info!(index = %path.display(), "upgraded the pack index to compact rows");
    }
    conn.execute_batch(SCHEMA)?;
    conn.pragma_update(None, "user_version", INDEX_SCHEMA_VERSION)?;
    Ok(conn)
}

/// An index from before schema 2 kept hex hashes, the pack's name on every row and staged bytes in
/// `blobs`; its rows are copied into the compact tables and the file is compacted.
fn upgrade_from_text_hashes(conn: &Connection) -> Result<bool> {
    const IS_OLD: &str = "SELECT 1 FROM pragma_table_info('blobs') WHERE name = 'staged'";
    if conn.query_row(IS_OLD, [], |_| Ok(())).optional()?.is_none() {
        return Ok(false);
    }
    let tx = conn.unchecked_transaction()?;
    if tx.query_row(IS_OLD, [], |_| Ok(())).optional()?.is_none() {
        return Ok(false);
    }
    tx.execute_batch("DROP INDEX IF EXISTS staged_blobs; ALTER TABLE blobs RENAME TO blobs_v1;")?;
    tx.execute_batch(SCHEMA)?;
    tx.execute_batch(
        "INSERT INTO packs (hash) SELECT DISTINCT unhex(pack) FROM blobs_v1 WHERE pack IS NOT NULL;
         INSERT INTO blobs (hash, length, pack, offset)
         SELECT unhex(v.hash), v.length, p.id, v.offset FROM blobs_v1 v LEFT JOIN packs p ON p.hash = unhex(v.pack);
         INSERT INTO staged (hash, bytes, staged_at)
         SELECT unhex(hash), staged, staged_at FROM blobs_v1 WHERE pack IS NULL;
         DROP TABLE blobs_v1;",
    )?;
    tx.commit()?;
    conn.execute_batch("VACUUM")?;
    Ok(true)
}
