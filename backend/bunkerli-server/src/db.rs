//! The accounts database: accounts, sessions, usage, shares, mirrors and leases, in
//! `<Root>/.accounts/accounts.db` or in Postgres (`Storage:Database`).
//!
//! Every write goes to one writer connection, which commits in groups: it takes the first job, then
//! every job already waiting (it never waits for more), runs each in its own savepoint inside one
//! transaction (`BEGIN IMMEDIATE` with `synchronous = FULL` on SQLite), commits, and only then
//! answers each job. A job's error rolls back its savepoint alone; a failed commit fails every job
//! in the group. So a write is durable before its caller hears it succeeded, and concurrent writers
//! share one commit instead of queueing behind each other. Reads use a pool of reader connections.

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc;

use anyhow::{Context, Result, anyhow};
use rusqlite::Connection;

use crate::sql::{Conn, Opener, Pool};

pub const DIRECTORY_NAME: &str = ".accounts";
const MAX_GROUP: usize = 512;
const MAX_IDLE_READERS: usize = 8;

trait Job: Send {
    fn run(&mut self, conn: &dyn Conn);
    fn finish(self: Box<Self>, failure: Option<String>);
}

struct Typed<T, F, R> {
    work: Option<F>,
    result: Option<Result<T>>,
    reply: Option<R>,
}

impl<T, F, R> Job for Typed<T, F, R>
where
    T: Send,
    F: FnOnce(&dyn Conn) -> Result<T> + Send,
    R: FnOnce(Result<T>) + Send,
{
    fn run(&mut self, conn: &dyn Conn) {
        let work = self.work.take().expect("run once");
        let result = match conn.batch("SAVEPOINT job") {
            Ok(()) => {
                let result = work(conn);
                let end = if result.is_ok() { "RELEASE job" } else { "ROLLBACK TO job; RELEASE job" };
                match conn.batch(end) {
                    Ok(()) => result,
                    Err(e) => Err(e),
                }
            }
            Err(e) => Err(e),
        };
        self.result = Some(result);
    }

    fn finish(mut self: Box<Self>, failure: Option<String>) {
        let reply = self.reply.take().expect("finish once");
        reply(match failure {
            Some(why) => Err(anyhow!("accounts database write failed: {why}")),
            None => self.result.take().unwrap_or_else(|| Err(anyhow!("job did not run"))),
        });
    }
}

pub struct Db {
    writer: mpsc::Sender<Box<dyn Job>>,
    readers: Arc<Pool>,
}

impl Db {
    /// One writer connection from `open_writer` (opened again if it breaks), reads from `readers`.
    pub fn new(open_writer: Opener, readers: Arc<Pool>) -> Result<Self> {
        let conn = open_writer()?;
        let (writer, jobs) = mpsc::channel::<Box<dyn Job>>();
        std::thread::Builder::new()
            .name("accounts-writer".into())
            .spawn(move || write_loop(conn, open_writer, jobs))?;
        Ok(Self { writer, readers })
    }

    /// `<root>/.accounts/accounts.db`.
    pub fn sqlite(root: &Path) -> Result<Self> {
        let path = ensure_directory(root)?.join("accounts.db");
        let conn = open_connection(&path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.execute_batch(SCHEMA)?;
        move_single_mirror_configs(&conn)?;
        let first = std::sync::Mutex::new(Some(conn));
        let writer_path = path.clone();
        let open_writer: Opener = Arc::new(move || -> Result<Box<dyn Conn>> {
            let conn = match first.lock().unwrap().take() {
                Some(conn) => conn,
                None => open_connection(&writer_path)?,
            };
            conn.pragma_update(None, "synchronous", "FULL")?;
            Ok(Box::new(conn))
        });
        let open_reader: Opener = Arc::new(move || Ok(Box::new(open_connection(&path)?) as Box<dyn Conn>));
        Self::new(open_writer, Arc::new(Pool::new(open_reader, usize::MAX, MAX_IDLE_READERS)))
    }

    /// Runs `work` in the next group commit and returns its result once that group is on disk.
    pub async fn write<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn Conn) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.submit(work, move |r| {
            let _ = tx.send(r);
        })?;
        rx.await.map_err(|_| anyhow!("accounts writer stopped"))?
    }

    /// [`Db::write`] for a caller on a blocking thread.
    pub fn write_blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn Conn) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let (tx, rx) = mpsc::sync_channel(1);
        self.submit(work, move |r| {
            let _ = tx.send(r);
        })?;
        rx.recv().map_err(|_| anyhow!("accounts writer stopped"))?
    }

    fn submit<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn Conn) -> Result<T> + Send + 'static,
        reply: impl FnOnce(Result<T>) + Send + 'static,
    ) -> Result<()> {
        let job = Typed { work: Some(work), result: None, reply: Some(reply) };
        self.writer.send(Box::new(job)).map_err(|_| anyhow!("accounts writer stopped"))
    }

    /// Runs `work` on a pooled reader, on the blocking pool.
    #[cfg(test)]
    pub async fn read<T: Send + 'static>(
        self: &std::sync::Arc<Self>,
        work: impl FnOnce(&dyn Conn) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let db = self.clone();
        tokio::task::spawn_blocking(move || db.read_blocking(work)).await?
    }

    pub fn read_blocking<T>(&self, work: impl FnOnce(&dyn Conn) -> Result<T>) -> Result<T> {
        let conn = self.readers.get()?;
        work(&*conn)
    }
}

fn write_loop(mut conn: Box<dyn Conn>, open_writer: Opener, jobs: mpsc::Receiver<Box<dyn Job>>) {
    while let Ok(first) = jobs.recv() {
        let mut group = vec![first];
        while group.len() < MAX_GROUP {
            match jobs.try_recv() {
                Ok(job) => group.push(job),
                Err(_) => break,
            }
        }

        if conn.is_broken() {
            match open_writer() {
                Ok(fresh) => conn = fresh,
                Err(e) => {
                    let why = e.to_string();
                    for job in group {
                        job.finish(Some(why.clone()));
                    }
                    continue;
                }
            }
        }

        if let Err(e) = conn.begin_write() {
            let why = e.to_string();
            for job in group {
                job.finish(Some(why.clone()));
            }
            continue;
        }

        for job in group.iter_mut() {
            job.run(&*conn);
        }

        let failure = conn.batch("COMMIT").err().map(|e| {
            let _ = conn.batch("ROLLBACK");
            e.to_string()
        });
        for job in group {
            job.finish(failure.clone());
        }
    }
}

fn open_connection(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
    conn.busy_timeout(std::time::Duration::from_secs(30))?;
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.set_prepared_statement_cache_capacity(64);
    Ok(conn)
}

/// `<root>/.accounts`, readable by the server's user alone (it holds the password hashes and, by default, the pepper).
pub fn ensure_directory(root: &Path) -> Result<std::path::PathBuf> {
    let directory = root.join(DIRECTORY_NAME);
    if !directory.exists() {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&directory)?;
    }
    Ok(directory)
}

fn move_single_mirror_configs(conn: &Connection) -> Result<()> {
    let exists: Option<i64> = conn
        .query_row("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'mirror_configs'", [], |r| r.get(0))
        .ok();
    if exists.is_some() {
        conn.execute_batch(
            "INSERT OR IGNORE INTO mirrors (user_id, slot, version, sealed, updated_at) SELECT user_id, 'main', version, sealed, updated_at FROM mirror_configs;
             DROP TABLE mirror_configs;",
        )?;
    }
    Ok(())
}

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS users (
    id                  TEXT PRIMARY KEY,
    username            TEXT NOT NULL UNIQUE COLLATE NOCASE,
    kdf_salt            BLOB NOT NULL,
    auth_salt           BLOB NOT NULL,
    auth_hash           BLOB NOT NULL,
    hash_iterations     INTEGER NOT NULL,
    public_key          BLOB NOT NULL,
    wrapped_private_key BLOB NOT NULL,
    wrapped_vault_key   BLOB NOT NULL,
    storage_limit_bytes INTEGER NOT NULL,
    traffic_limit_bytes INTEGER NOT NULL,
    storage_used_bytes  INTEGER NOT NULL DEFAULT 0,
    created_at          INTEGER NOT NULL
) STRICT;

CREATE TABLE IF NOT EXISTS sessions (
    token_hash BLOB PRIMARY KEY,
    user_id    TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS sessions_by_user ON sessions(user_id);

CREATE TABLE IF NOT EXISTS recovery (
    user_id             TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    auth_salt           BLOB NOT NULL,
    auth_hash           BLOB NOT NULL,
    hash_iterations     INTEGER NOT NULL,
    wrapped_private_key BLOB NOT NULL,
    wrapped_vault_key   BLOB NOT NULL,
    created_at          INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS traffic (
    user_id   TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    period    TEXT NOT NULL,
    bytes_in  INTEGER NOT NULL DEFAULT 0,
    bytes_out INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, period)
) STRICT, WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS mirror_leases (
    user_id    TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    mirror_id  TEXT NOT NULL,
    holder     TEXT NOT NULL,
    epoch      INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, mirror_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS leases (
    user_id            TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    lease_id           TEXT NOT NULL,
    holder             TEXT NOT NULL,
    epoch              INTEGER NOT NULL,
    expires_at         INTEGER NOT NULL,
    active_revision    TEXT NOT NULL,
    completed_revision TEXT,
    completed_at       INTEGER,
    PRIMARY KEY (user_id, lease_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS mirrors (
    user_id    TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    slot       TEXT NOT NULL,
    version    INTEGER NOT NULL,
    sealed     BLOB NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, slot)
) STRICT, WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS shares (
    id                    TEXT PRIMARY KEY,
    user_id               TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    version               INTEGER NOT NULL,
    bundle_length         INTEGER NOT NULL,
    owner_sealed          BLOB NOT NULL,
    contribute_token_hash BLOB,
    max_files             INTEGER NOT NULL DEFAULT 0,
    max_bytes             INTEGER NOT NULL DEFAULT 0,
    files_used            INTEGER NOT NULL DEFAULT 0,
    bytes_used            INTEGER NOT NULL DEFAULT 0,
    expires_at            INTEGER,
    created_at            INTEGER NOT NULL,
    updated_at            INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS shares_by_user ON shares(user_id);

CREATE TABLE IF NOT EXISTS share_blobs (
    share_id TEXT NOT NULL REFERENCES shares(id) ON DELETE CASCADE,
    hash     TEXT NOT NULL,
    PRIMARY KEY (share_id, hash)
) STRICT, WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS share_inbox (
    share_id   TEXT NOT NULL REFERENCES shares(id) ON DELETE CASCADE,
    hash       TEXT NOT NULL,
    size       INTEGER NOT NULL,
    meta       BLOB NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (share_id, hash)
) STRICT, WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS daily_egress (
    id INTEGER PRIMARY KEY CHECK (id = 1), day TEXT NOT NULL, bytes INTEGER NOT NULL
) STRICT;
INSERT INTO daily_egress VALUES (1, '', 0) ON CONFLICT DO NOTHING;
";

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::Arc;

    #[tokio::test(flavor = "multi_thread")]
    async fn a_failed_job_rolls_back_alone_and_the_group_commits() {
        let root = tempdir();
        let db = Arc::new(Db::sqlite(&root).unwrap());
        let mut tasks = Vec::new();
        for i in 0..50 {
            let db = db.clone();
            tasks.push(tokio::spawn(async move {
                db.write(move |c| {
                    c.execute("INSERT INTO daily_egress (id, day, bytes) VALUES (1, 'x', ?1) ON CONFLICT (id) DO UPDATE SET bytes = daily_egress.bytes + 1", crate::sql::args![i])?;
                    if i % 10 == 0 { Err(anyhow!("refused")) } else { Ok(i) }
                })
                .await
            }));
        }
        let mut ok = 0;
        for task in tasks {
            if task.await.unwrap().is_ok() {
                ok += 1;
            }
        }
        assert_eq!(ok, 45);
        let bytes: i64 = db.read(|c| c.query_one("SELECT bytes FROM daily_egress", &[])?.get(0)).await.unwrap();
        assert_eq!(bytes, 45);
        std::fs::remove_dir_all(root).unwrap();
    }

    pub fn tempdir() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("bunkerli-rs-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}
