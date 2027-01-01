use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use rusqlite::params;

use crate::error::Result;
use crate::store::{Store, Tx};

pub const DEFAULT_BUDGET: u64 = 256 * 1024 * 1024;
const CACHE_FLUSH_COUNT: usize = 64;
const CACHE_FLUSH_BYTES: usize = 2 * 1024 * 1024;
const TOUCH_FLUSH_COUNT: usize = 512;

#[derive(Default)]
struct Buffer {
    nodes: HashMap<String, Vec<u8>>,
    bytes: usize,
}

pub struct NodeTable {
    store: Arc<Store>,
    budget: u64,
    clock: AtomicI64,
    buffer: Mutex<Buffer>,
    touched: Mutex<HashSet<String>>,
}

impl NodeTable {
    pub fn new(store: Arc<Store>, budget: u64) -> Result<NodeTable> {
        let last = store.read(|db| Ok(db.query_row("SELECT COALESCE(MAX(last_used), 0) FROM nodes", [], |r| r.get::<_, i64>(0))?))?;
        Ok(NodeTable { store, budget, clock: AtomicI64::new(last), buffer: Mutex::new(Buffer::default()), touched: Mutex::new(HashSet::new()) })
    }

    fn tick(&self) -> i64 {
        self.clock.fetch_add(1, Ordering::Relaxed) + 1
    }

    pub fn get(&self, hash: &str) -> Result<Option<Vec<u8>>> {
        if let Some(plain) = self.buffer.lock().unwrap().nodes.get(hash) {
            return Ok(Some(plain.clone()));
        }
        let plain: Option<Vec<u8>> = self.store.read(|db| {
            let mut q = db.prepare_cached("SELECT plain FROM nodes WHERE hash = ?1")?;
            match q.query_row([hash], |r| r.get(0)) {
                Ok(p) => Ok(Some(p)),
                Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
                Err(e) => Err(e.into()),
            }
        })?;
        if plain.is_some() {
            let due = {
                let mut touched = self.touched.lock().unwrap();
                touched.insert(hash.to_string());
                touched.len() >= TOUCH_FLUSH_COUNT
            };
            if due {
                self.flush()?;
            }
        }
        Ok(plain)
    }

    /// A node read from the server, kept (as pushed) for the next time it is wanted.
    pub fn cache(&self, hash: &str, plain: &[u8]) -> Result<()> {
        let due = {
            let mut buffer = self.buffer.lock().unwrap();
            if buffer.nodes.insert(hash.to_string(), plain.to_vec()).is_none() {
                buffer.bytes += plain.len();
            }
            buffer.nodes.len() >= CACHE_FLUSH_COUNT || buffer.bytes >= CACHE_FLUSH_BYTES
        };
        if due { self.flush() } else { Ok(()) }
    }

    /// Writes what has been buffered and evicts down to the budget.
    pub fn flush(&self) -> Result<()> {
        let nodes = std::mem::take(&mut *self.buffer.lock().unwrap());
        let touched: Vec<String> = std::mem::take(&mut *self.touched.lock().unwrap()).into_iter().collect();
        self.store.write(|tx| {
            for (hash, plain) in &nodes.nodes {
                insert(tx, hash, plain, true, self.tick())?;
            }
            for hash in &touched {
                tx.execute("UPDATE nodes SET last_used = ?1 WHERE hash = ?2", params![self.tick(), hash])?;
            }
            Ok(())
        })?;
        self.evict()?;
        Ok(())
    }

    /// Adds nodes made by local edits, inside the transaction that records the edits.
    pub fn insert_local(&self, tx: &Tx, nodes: &[(String, Vec<u8>)]) -> Result<()> {
        for (hash, plain) in nodes {
            insert(tx, hash, plain, false, self.tick())?;
        }
        Ok(())
    }

    pub fn mark_pushed(&self, tx: &Tx, hashes: &[String]) -> Result<()> {
        for hash in hashes {
            tx.execute("UPDATE nodes SET pushed = 1 WHERE hash = ?1", [hash])?;
        }
        Ok(())
    }

    /// Whether the node is held, and if so whether the server has it.
    pub fn is_pushed(&self, hash: &str) -> Result<Option<bool>> {
        if self.buffer.lock().unwrap().nodes.contains_key(hash) {
            return Ok(Some(true));
        }
        self.store.read(|db| {
            let mut q = db.prepare_cached("SELECT pushed FROM nodes WHERE hash = ?1")?;
            match q.query_row([hash], |r| r.get::<_, i64>(0)) {
                Ok(p) => Ok(Some(p != 0)),
                Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
                Err(e) => Err(e.into()),
            }
        })
    }

    /// Evicts pushed nodes, least recently used first, until they take at most `max_bytes`.
    pub fn trim(&self, max_bytes: u64) -> Result<usize> {
        self.flush()?;
        self.store.write(|tx| {
            let held: i64 = tx.query_row("SELECT COALESCE(SUM(bytes), 0) FROM nodes WHERE pushed = 1", [], |r| r.get(0))?;
            let mut excess = held - max_bytes as i64;
            let mut doomed = Vec::new();
            if excess > 0 {
                let mut q = tx.prepare("SELECT hash, bytes FROM nodes WHERE pushed = 1 ORDER BY last_used")?;
                let mut rows = q.query([])?;
                while excess > 0 {
                    let Some(row) = rows.next()? else { break };
                    let (hash, bytes): (String, i64) = (row.get(0)?, row.get(1)?);
                    excess -= bytes;
                    doomed.push(hash);
                }
            }
            for hash in &doomed {
                tx.execute("DELETE FROM nodes WHERE hash = ?1 AND pushed = 1", [hash])?;
            }
            Ok(doomed.len())
        })
    }

    /// Removes the nodes not yet on the server that are not in `keep`. Returns how many went.
    pub fn remove_unpushed_except(&self, keep: &HashSet<String>) -> Result<usize> {
        self.store.write(|tx| {
            let all: Vec<String> = {
                let mut q = tx.prepare("SELECT hash FROM nodes WHERE pushed = 0")?;
                q.query_map([], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?
            };
            let mut removed = 0;
            for hash in all.iter().filter(|h| !keep.contains(*h)) {
                tx.execute("DELETE FROM nodes WHERE hash = ?1 AND pushed = 0", [hash])?;
                removed += 1;
            }
            Ok(removed)
        })
    }

    /// Removes the least recently used pushed nodes until they fit the budget. Nodes not pushed
    /// are never removed. Returns how many went.
    pub fn evict(&self) -> Result<usize> {
        self.store.write(|tx| {
            let held: i64 = tx.query_row("SELECT COALESCE(SUM(bytes), 0) FROM nodes WHERE pushed = 1", [], |r| r.get(0))?;
            let mut excess = held - self.budget as i64;
            if excess <= 0 {
                return Ok(0);
            }
            let mut doomed = Vec::new();
            {
                let mut q = tx.prepare("SELECT hash, bytes FROM nodes WHERE pushed = 1 ORDER BY last_used")?;
                let mut rows = q.query([])?;
                while excess > 0 {
                    let Some(row) = rows.next()? else { break };
                    let (hash, bytes): (String, i64) = (row.get(0)?, row.get(1)?);
                    excess -= bytes;
                    doomed.push(hash);
                }
            }
            for hash in &doomed {
                tx.execute("DELETE FROM nodes WHERE hash = ?1 AND pushed = 1", [hash])?;
            }
            Ok(doomed.len())
        })
    }
}

fn insert(tx: &Tx, hash: &str, plain: &[u8], pushed: bool, used: i64) -> Result<()> {
    tx.execute(
        "INSERT INTO nodes (hash, plain, pushed, last_used, bytes) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT(hash) DO NOTHING",
        params![hash, plain, pushed as i64, used, plain.len() as i64],
    )?;
    Ok(())
}
