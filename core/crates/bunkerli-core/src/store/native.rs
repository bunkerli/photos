//! The node store: a SQLite file holding the decrypted tree nodes this device has (the ones not
//! yet on the server, which are never evicted, and a cache of the ones that are) and the
//! encrypted blobs waiting to be sent. The host keeps everything else about the vault in a
//! database of its own.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

use rusqlite::Connection;

use crate::Result;

pub type Tx<'a> = rusqlite::Transaction<'a>;

const READERS: usize = 4;

pub struct Store {
    inner: Arc<Inner>,
}

struct Inner {
    path: PathBuf,
    writer: Mutex<Option<Connection>>,
    readers: Mutex<Vec<Connection>>,
    parked: AtomicBool,
}

static OPEN: Mutex<Vec<Weak<Inner>>> = Mutex::new(Vec::new());
static PARKED: AtomicBool = AtomicBool::new(false);

/// Closes the connections every store keeps open and opens one for each call until
/// [unpark_all], so the process holds no SQLite lock between calls (an open WAL connection keeps
/// one on the `-shm` file). iOS ends a suspended app that holds a lock on a file in a shared
/// container. Waits for a write in progress. Stores opened meanwhile start parked.
pub fn park_all() {
    PARKED.store(true, Ordering::SeqCst);
    for inner in live_stores() {
        inner.parked.store(true, Ordering::SeqCst);
        inner.readers.lock().unwrap().clear();
        *inner.writer.lock().unwrap() = None;
    }
}

/// Keeps connections open again; they are opened as calls need them.
pub fn unpark_all() {
    PARKED.store(false, Ordering::SeqCst);
    for inner in live_stores() {
        inner.parked.store(false, Ordering::SeqCst);
    }
}

fn live_stores() -> Vec<Arc<Inner>> {
    let mut open = OPEN.lock().unwrap();
    open.retain(|weak| weak.strong_count() > 0);
    open.iter().filter_map(|weak| weak.upgrade()).collect()
}

impl Inner {
    fn with_writer<T>(&self, work: impl FnOnce(&mut Connection) -> Result<T>) -> Result<T> {
        let mut slot = self.writer.lock().unwrap();
        let db = match slot.as_mut() {
            Some(db) => db,
            None => slot.insert(connect(&self.path)?),
        };
        let out = work(db);
        if self.parked.load(Ordering::SeqCst) {
            *slot = None;
        }
        out
    }
}

fn connect(path: &Path) -> Result<Connection> {
    let db = Connection::open(path)?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.pragma_update(None, "synchronous", "NORMAL")?;
    db.pragma_update(None, "journal_size_limit", 64 * 1024 * 1024)?;
    Ok(db)
}

impl Store {
    /// Closes the database's connections and opens one only for each call from now on, so the file
    /// can be deleted.
    pub fn close_connections(&self) {
        self.inner.parked.store(true, Ordering::SeqCst);
        self.inner.readers.lock().unwrap().clear();
        *self.inner.writer.lock().unwrap() = None;
    }

    pub fn open(path: &Path) -> Result<Store> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut writer = connect(path)?;
        migrate(&mut writer)?;
        let parked = PARKED.load(Ordering::SeqCst);
        let inner = Arc::new(Inner {
            path: path.to_path_buf(),
            writer: Mutex::new((!parked).then_some(writer)),
            readers: Mutex::new(Vec::new()),
            parked: AtomicBool::new(parked),
        });
        OPEN.lock().unwrap().push(Arc::downgrade(&inner));
        Ok(Store { inner })
    }

    pub fn path(&self) -> &Path {
        &self.inner.path
    }

    pub fn write<T>(&self, work: impl FnOnce(&Tx) -> Result<T>) -> Result<T> {
        self.inner.with_writer(|db| {
            let tx = db.transaction()?;
            let out = work(&tx)?;
            tx.commit()?;
            Ok(out)
        })
    }

    /// Rewrites the file without its free pages when they come to at least `min_free` bytes and
    /// half the file. Returns the bytes given back.
    pub fn compact(&self, min_free: u64) -> Result<u64> {
        self.inner.with_writer(|db| {
            let pragma = |name: &str| db.query_row(&format!("PRAGMA {name}"), [], |r| r.get::<_, i64>(0)).map(|v| v.max(0) as u64);
            let (page, pages, free) = (pragma("page_size")?, pragma("page_count")?, pragma("freelist_count")?);
            if free * page < min_free || free * 2 < pages {
                return Ok(0);
            }
            db.execute_batch("VACUUM")?;
            let _ = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
            Ok(free * page)
        })
    }

    pub fn read<T>(&self, work: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let pooled = self.inner.readers.lock().unwrap().pop();
        let db = match pooled {
            Some(db) => db,
            None => connect(&self.inner.path)?,
        };
        let out = work(&db);
        let mut pool = self.inner.readers.lock().unwrap();
        if pool.len() < READERS && !self.inner.parked.load(Ordering::SeqCst) {
            pool.push(db);
        }
        out
    }
}

fn migrate(db: &mut Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL)")?;
    let current: usize = db
        .query_row("SELECT value FROM meta WHERE key = 'schema_version'", [], |r| r.get::<_, String>(0))
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    for (i, sql) in super::schema::MIGRATIONS.iter().enumerate().skip(current) {
        let tx = db.transaction()?;
        tx.execute_batch(sql)?;
        tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('schema_version', ?1)", [(i + 1).to_string()])?;
        tx.commit()?;
    }
    Ok(())
}

pub fn probe() -> Result<String> {
    let db = Connection::open_in_memory()?;
    db.execute_batch("CREATE VIRTUAL TABLE probe USING fts5(text); INSERT INTO probe(text) VALUES ('pending upload');")?;
    let hits: i64 = db.query_row("SELECT count(*) FROM probe WHERE probe MATCH 'upload'", [], |r| r.get(0))?;
    if hits != 1 {
        return Err(crate::Error::Format("fts5 probe found no row".into()));
    }
    Ok(db.query_row("SELECT sqlite_version()", [], |r| r.get(0))?)
}
