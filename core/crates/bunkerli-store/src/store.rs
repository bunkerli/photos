use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior};

use crate::change::{ChangeSet, Dep, KeyRange, Paths};
use crate::hub::{Callback, Hub, Subscription};
use crate::schema::{MIGRATIONS, SCHEMA_VERSION};
use crate::{Error, Result};

const READERS: usize = 4;
const KEEP_CHANGES: i64 = 10_000;

#[derive(Clone, Debug)]
pub struct OpenOptions {
    /// The SQLite VFS to open the file with, if not the default (the browser's OPFS one).
    pub vfs: Option<String>,
    pub busy_timeout: Duration,
    /// Rows of the change log kept for other processes to catch up on.
    pub keep_changes: i64,
}

impl Default for OpenOptions {
    fn default() -> Self {
        OpenOptions { vfs: None, busy_timeout: Duration::from_secs(5), keep_changes: KEEP_CHANGES }
    }
}

struct Inner {
    path: PathBuf,
    origin: String,
    options: OpenOptions,
    read_only: bool,
    writer: Mutex<Option<Connection>>,
    readers: Mutex<Vec<Connection>>,
    parked: AtomicBool,
    seen: Mutex<i64>,
    hub: Arc<Hub>,
    signal: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    on_close: Mutex<Vec<Box<dyn FnOnce() + Send>>>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        for close in std::mem::take(&mut *self.on_close.lock().unwrap()) {
            close();
        }
    }
}

/// Every store this process has open, for [park_all] and [unpark_all].
static OPEN: Mutex<Vec<std::sync::Weak<Inner>>> = Mutex::new(Vec::new());
static PARKED: AtomicBool = AtomicBool::new(false);

/// Closes the connections every store keeps open and opens one for each call until
/// [unpark_all], so the process holds no SQLite lock between calls (an open WAL connection keeps
/// one on the `-shm` file). iOS ends a suspended app that holds a lock on a file in a shared
/// container. Waits for a write in progress. Stores opened meanwhile start parked.
pub fn park_all() {
    PARKED.store(true, Ordering::SeqCst);
    for inner in live_stores() {
        inner.park();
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
    fn park(&self) {
        self.parked.store(true, Ordering::SeqCst);
        self.readers.lock().unwrap().clear();
        *self.writer.lock().unwrap() = None;
    }

    fn with_writer<T>(&self, work: impl FnOnce(&mut Connection) -> Result<T>) -> Result<T> {
        let mut slot = self.writer.lock().unwrap();
        let db = match slot.as_mut() {
            Some(db) => db,
            None => slot.insert(connect(&self.path, &self.options)?),
        };
        let out = work(db);
        if self.parked.load(Ordering::SeqCst) {
            *slot = None;
        }
        out
    }
}

/// A store that does not keep it open: [WeakStore::upgrade] answers it while something else does.
#[derive(Clone)]
pub struct WeakStore(std::sync::Weak<Inner>);

impl WeakStore {
    pub fn upgrade(&self) -> Option<Store> {
        self.0.upgrade().map(|inner| Store { inner })
    }
}

/// A handle on the vault's database; cheap to clone, usable from any thread.
#[derive(Clone)]
pub struct Store {
    inner: Arc<Inner>,
}

/// A write transaction. Notes of what changed are saved with the transaction and published when
/// it commits; if it rolls back they are dropped.
pub struct Tx<'a> {
    tx: rusqlite::Transaction<'a>,
    changes: ChangeSet,
}

impl<'a> Deref for Tx<'a> {
    type Target = rusqlite::Transaction<'a>;
    fn deref(&self) -> &Self::Target {
        &self.tx
    }
}

impl DerefMut for Tx<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.tx
    }
}

impl Tx<'_> {
    pub fn head(&mut self, root: &str) {
        self.changes.heads.insert(root.into());
    }

    /// The listing of `path` (the parent of what changed) under `root`; `None` for all of `root`.
    pub fn tree(&mut self, root: &str, path: Option<&[String]>) {
        self.changes.trees.entry(root.into()).or_insert_with(Paths::default).add(path);
    }

    pub fn status(&mut self, root: &str, path: Option<&[String]>) {
        self.changes.statuses.entry(root.into()).or_insert_with(Paths::default).add(path);
    }

    pub fn table(&mut self, table: &str, range: KeyRange) {
        self.changes.tables.push((table.into(), range));
    }

    pub fn summary(&mut self) {
        self.changes.summary = true;
    }

    pub fn progress(&mut self, op: &str) {
        self.changes.progress.insert(op.into());
    }
}

fn connect(path: &Path, options: &OpenOptions) -> Result<Connection> {
    let db = match &options.vfs {
        Some(vfs) => Connection::open_with_flags_and_vfs(path, OpenFlags::default(), vfs.as_str())?,
        None => Connection::open(path)?,
    };
    db.busy_timeout(options.busy_timeout)?;
    #[cfg(not(target_arch = "wasm32"))]
    {
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.pragma_update(None, "journal_size_limit", 64 * 1024 * 1024)?;
    }
    db.pragma_update(None, "foreign_keys", "ON")?;
    Ok(db)
}

fn meta(db: &Connection, key: &str) -> Result<Option<String>> {
    Ok(db.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).optional()?)
}

fn meta_u32(db: &Connection, key: &str) -> Result<u32> {
    Ok(meta(db, key)?.and_then(|v| v.parse().ok()).unwrap_or(0))
}

#[cfg(not(target_arch = "wasm32"))]
fn process_id() -> u32 {
    std::process::id()
}

#[cfg(target_arch = "wasm32")]
fn process_id() -> u32 {
    0
}

fn unique_origin() -> String {
    let mut bytes = [0u8; 8];
    bunkerli_crypto::rng::fill(&mut bytes);
    format!("{}-{}", process_id(), bytes.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

impl Store {
    /// Closes the database's connections and opens one only for each call from now on, so the file
    /// can be deleted.
    pub fn close_connections(&self) {
        self.inner.park();
    }

    /// Opens (creating, and migrating) the database at `path`. A store from a newer app is opened
    /// read-only if this app can still read it, and refused if it cannot.
    pub fn open(path: &Path, options: OpenOptions) -> Result<Store> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let writer = connect(path, &options)?;
        writer.execute_batch("CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL)")?;
        let version = meta_u32(&writer, "schema_version")?;
        let min_reader = meta_u32(&writer, "min_reader")?;
        let min_writer = meta_u32(&writer, "min_writer")?;
        let mut read_only = false;
        if version > SCHEMA_VERSION {
            if min_reader > SCHEMA_VERSION {
                return Err(Error::Format(format!(
                    "the store is from a newer version of the app (schema {version}, this app reads {SCHEMA_VERSION}); update the app"
                )));
            }
            read_only = true;
        } else if min_writer > SCHEMA_VERSION {
            read_only = true;
        }
        let mut writer = writer;
        if !read_only {
            migrate(&mut writer, version)?;
        }
        let seen: i64 = writer.query_row("SELECT COALESCE(MAX(seq), 0) FROM change_log", [], |r| r.get(0)).unwrap_or(0);
        let parked = PARKED.load(Ordering::SeqCst);
        let inner = Arc::new(Inner {
            path: path.to_path_buf(),
            origin: unique_origin(),
            options,
            read_only,
            writer: Mutex::new((!parked).then_some(writer)),
            readers: Mutex::new(Vec::new()),
            parked: AtomicBool::new(parked),
            seen: Mutex::new(seen),
            hub: Arc::new(Hub::default()),
            signal: Mutex::new(None),
            on_close: Mutex::new(Vec::new()),
        });
        OPEN.lock().unwrap().push(Arc::downgrade(&inner));
        Ok(Store { inner })
    }

    pub fn path(&self) -> &Path {
        &self.inner.path
    }

    /// True when the store is from a newer app than this one: it can be read but not written.
    pub fn read_only(&self) -> bool {
        self.inner.read_only
    }

    /// Called after every commit by this process, to wake the other processes (a Darwin
    /// notification, a named event). It is only a hint: they read the change log when it arrives.
    pub fn on_commit_signal(&self, signal: impl Fn() + Send + Sync + 'static) {
        *self.inner.signal.lock().unwrap() = Some(Arc::new(signal));
    }

    pub fn downgrade(&self) -> WeakStore {
        WeakStore(Arc::downgrade(&self.inner))
    }

    /// Called once when the last handle on the store goes.
    pub fn on_close(&self, close: impl FnOnce() + Send + 'static) {
        self.inner.on_close.lock().unwrap().push(Box::new(close));
    }

    pub fn write<T>(&self, work: impl FnOnce(&mut Tx) -> Result<T>) -> Result<T> {
        if self.inner.read_only {
            return Err(Error::Format("the store is from a newer version of the app and is read-only here; update the app".into()));
        }
        let (out, changes) = self.inner.with_writer(|db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let mut tx = Tx { tx, changes: ChangeSet::default() };
            let out = work(&mut tx)?;
            if !tx.changes.is_empty() {
                let json = serde_json::to_string(&tx.changes)?;
                tx.tx.execute("INSERT INTO change_log (origin, changes) VALUES (?1, ?2)", (&self.inner.origin, json))?;
                let seq = tx.tx.last_insert_rowid();
                if seq % 256 == 0 {
                    tx.tx.execute(
                        "DELETE FROM change_log WHERE seq <= ?1",
                        [seq - self.inner.options.keep_changes],
                    )?;
                }
            }
            let Tx { tx, changes } = tx;
            tx.commit()?;
            Ok((out, changes))
        })?;
        if !changes.is_empty() {
            self.inner.hub.dispatch(&changes);
            let signal = self.inner.signal.lock().unwrap().clone();
            if let Some(signal) = signal {
                signal();
            }
        }
        Ok(out)
    }

    #[cfg(target_arch = "wasm32")]
    pub fn read<T>(&self, work: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        self.inner.with_writer(|db| work(db))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn read<T>(&self, work: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let pooled = self.inner.readers.lock().unwrap().pop();
        let db = match pooled {
            Some(db) => db,
            None => connect(&self.inner.path, &self.inner.options)?,
        };
        let out = work(&db);
        let mut pool = self.inner.readers.lock().unwrap();
        if pool.len() < READERS && !self.inner.parked.load(Ordering::SeqCst) {
            pool.push(db);
        }
        out
    }

    /// Calls `callback` at once whenever a change, made here or in another process, meets one of
    /// `deps`. It then fetches its result again; nothing is pushed.
    pub fn subscribe(&self, deps: Vec<Dep>, callback: impl Fn() + Send + Sync + 'static) -> Subscription {
        let callback: Callback = Arc::new(callback);
        self.inner.hub.subscribe(deps, callback)
    }

    /// [`Self::subscribe`], with the change set that met `deps`, for a caller that does less when
    /// only some of them changed.
    pub fn subscribe_changes(&self, deps: Vec<Dep>, callback: impl Fn(&ChangeSet) + Send + Sync + 'static) -> Subscription {
        self.inner.hub.subscribe_changes(deps, callback)
    }

    /// Hears every change set this process publishes or learns of, with its content.
    pub fn tap(&self, callback: impl Fn(&ChangeSet) + Send + Sync + 'static) -> Subscription {
        self.inner.hub.tap(callback)
    }

    /// Tells this process's subscriptions of a change that is not in the database, such as the
    /// bytes a running upload has sent. Other processes are not told.
    pub fn publish_local(&self, changes: &ChangeSet) {
        self.inner.hub.dispatch(changes);
    }

    pub fn subscriptions(&self) -> usize {
        self.inner.hub.count()
    }

    /// Reads the changes other processes have committed since this one last looked and tells the
    /// subscriptions they meet. Call it when the platform signals a change. Returns how many
    /// commits were new. If the log was cut back past what this process saw, everything is
    /// reported as changed.
    pub fn catch_up(&self) -> Result<usize> {
        let (rows, missed) = {
            let mut seen = self.inner.seen.lock().unwrap();
            let (rows, last, missed) = self.read(|db| {
                let oldest: Option<i64> = db.query_row("SELECT MIN(seq) FROM change_log", [], |r| r.get(0))?;
                let mut stmt = db.prepare("SELECT seq, origin, changes FROM change_log WHERE seq > ?1 ORDER BY seq")?;
                let rows: Vec<(i64, String, String)> =
                    stmt.query_map([*seen], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<std::result::Result<_, _>>()?;
                let last = rows.last().map(|r| r.0).unwrap_or(*seen);
                let missed = oldest.is_some_and(|o| *seen > 0 && o > *seen + 1);
                Ok((rows, last, missed))
            })?;
            *seen = last;
            (rows, missed)
        };
        if missed {
            self.inner.hub.dispatch(&ChangeSet::everything());
        }
        let mut count = 0;
        for (_, origin, json) in rows {
            if origin == self.inner.origin {
                continue;
            }
            count += 1;
            self.inner.hub.dispatch(&serde_json::from_str(&json)?);
        }
        Ok(count)
    }

    /// The value of SQLite's `data_version`, which changes when another connection commits.
    /// Where the platform has no signal, polling this tells when to call [`Store::catch_up`].
    pub fn data_version(&self) -> Result<i64> {
        self.inner.with_writer(|db| Ok(db.query_row("PRAGMA data_version", [], |r| r.get(0))?))
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        self.read(|db| meta(db, key))
    }
}

fn migrate(db: &mut Connection, from: u32) -> Result<()> {
    for (i, m) in MIGRATIONS.iter().enumerate().skip(from as usize) {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current: u32 = meta_u32(&tx, "schema_version")?;
        if current > i as u32 {
            continue;
        }
        tx.execute_batch(m.sql)?;
        for (key, value) in [
            ("schema_version", (i + 1) as u32),
            ("min_reader", m.compat.min_reader),
            ("min_writer", m.compat.min_writer),
        ] {
            tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", (key, value.to_string()))?;
        }
        tx.commit()?;
    }
    Ok(())
}
