//! Everything but blob bytes in one Postgres database (`Storage:Database`): the accounts tables,
//! and each vault's commits, index pointers, deletions and blob index, keyed by vault. Locks that
//! the file stores take in memory are advisory locks here, so several servers can share it.

pub mod commits;
pub mod deletions;
pub mod packs;
pub mod pointers;

use std::sync::Arc;

use anyhow::{Context, Result};

use crate::config::StorageOptions;
use crate::db::Db;
use crate::sql::postgres::Connector;
use crate::sql::{self, Pool, args};
use crate::storage::Stores;
use crate::time::Clock;

/// Advisory lock namespaces (the first key of `pg_advisory_xact_lock(int, int)`).
const LOCK_SCHEMA: i32 = 0;
pub(crate) const LOCK_COMMITS: i32 = 1;
pub(crate) const LOCK_POINTERS: i32 = 2;

pub fn open(url: &str, options: &StorageOptions, clock: Clock) -> Result<Stores> {
    let connector = Connector::new(url)?;
    let size = options.database_connections;
    let pool = Arc::new(Pool::new(connector.opener(), size, size));
    {
        let conn = pool.get().context("connecting to Postgres (Storage:Database)")?;
        sql::transaction(&*conn, || {
            conn.execute("SELECT pg_advisory_xact_lock(?1, 0)", args![LOCK_SCHEMA])?;
            conn.batch(SCHEMA)
        })
        .context("creating the Postgres tables")?;
    }
    tracing::info!("storing accounts and vault state in Postgres");
    Ok(Stores {
        db: Arc::new(Db::new(connector.opener(), pool.clone())?),
        commits: Arc::new(commits::PgCommits::new(pool.clone())),
        pointers: Arc::new(pointers::PgPointers::new(pool.clone())),
        deletions: Arc::new(deletions::PgDeletions::new(pool.clone(), clock)),
        pack_indexes: Arc::new(packs::PgPackIndexes::new(pool)),
        local_root: None,
    })
}

/// Usernames compare without case, as SQLite's `COLLATE NOCASE` does (ICU, case-insensitive).
pub(crate) const SCHEMA: &str = "
CREATE COLLATION IF NOT EXISTS nocase (provider = icu, locale = 'und-u-ks-level2', deterministic = false);

CREATE TABLE IF NOT EXISTS users (
    id                  TEXT PRIMARY KEY,
    username            TEXT COLLATE nocase NOT NULL UNIQUE,
    kdf_salt            BYTEA NOT NULL,
    auth_salt           BYTEA NOT NULL,
    auth_hash           BYTEA NOT NULL,
    hash_iterations     BIGINT NOT NULL,
    public_key          BYTEA NOT NULL,
    wrapped_private_key BYTEA NOT NULL,
    wrapped_vault_key   BYTEA NOT NULL,
    storage_limit_bytes BIGINT NOT NULL,
    traffic_limit_bytes BIGINT NOT NULL,
    storage_used_bytes  BIGINT NOT NULL DEFAULT 0,
    created_at          BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS sessions (
    token_hash BYTEA PRIMARY KEY,
    user_id    TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at BIGINT NOT NULL,
    expires_at BIGINT NOT NULL
);
CREATE INDEX IF NOT EXISTS sessions_by_user ON sessions(user_id);

CREATE TABLE IF NOT EXISTS recovery (
    user_id             TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    auth_salt           BYTEA NOT NULL,
    auth_hash           BYTEA NOT NULL,
    hash_iterations     BIGINT NOT NULL,
    wrapped_private_key BYTEA NOT NULL,
    wrapped_vault_key   BYTEA NOT NULL,
    created_at          BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS traffic (
    user_id   TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    period    TEXT NOT NULL,
    bytes_in  BIGINT NOT NULL DEFAULT 0,
    bytes_out BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, period)
);

CREATE TABLE IF NOT EXISTS mirror_leases (
    user_id    TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    mirror_id  TEXT NOT NULL,
    holder     TEXT NOT NULL,
    epoch      BIGINT NOT NULL,
    expires_at BIGINT NOT NULL,
    PRIMARY KEY (user_id, mirror_id)
);

CREATE TABLE IF NOT EXISTS leases (
    user_id            TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    lease_id           TEXT NOT NULL,
    holder             TEXT NOT NULL,
    epoch              BIGINT NOT NULL,
    expires_at         BIGINT NOT NULL,
    active_revision    TEXT NOT NULL,
    completed_revision TEXT,
    completed_at       BIGINT,
    PRIMARY KEY (user_id, lease_id)
);

CREATE TABLE IF NOT EXISTS mirrors (
    user_id    TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    slot       TEXT NOT NULL,
    version    BIGINT NOT NULL,
    sealed     BYTEA NOT NULL,
    updated_at BIGINT NOT NULL,
    PRIMARY KEY (user_id, slot)
);

CREATE TABLE IF NOT EXISTS shares (
    id                    TEXT PRIMARY KEY,
    user_id               TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    version               BIGINT NOT NULL,
    bundle_length         BIGINT NOT NULL,
    owner_sealed          BYTEA NOT NULL,
    contribute_token_hash BYTEA,
    max_files             BIGINT NOT NULL DEFAULT 0,
    max_bytes             BIGINT NOT NULL DEFAULT 0,
    files_used            BIGINT NOT NULL DEFAULT 0,
    bytes_used            BIGINT NOT NULL DEFAULT 0,
    expires_at            BIGINT,
    created_at            BIGINT NOT NULL,
    updated_at            BIGINT NOT NULL
);
CREATE INDEX IF NOT EXISTS shares_by_user ON shares(user_id);

CREATE TABLE IF NOT EXISTS share_blobs (
    share_id TEXT NOT NULL REFERENCES shares(id) ON DELETE CASCADE,
    hash     TEXT NOT NULL,
    PRIMARY KEY (share_id, hash)
);

CREATE TABLE IF NOT EXISTS share_inbox (
    share_id   TEXT NOT NULL REFERENCES shares(id) ON DELETE CASCADE,
    hash       TEXT NOT NULL,
    size       BIGINT NOT NULL,
    meta       BYTEA NOT NULL,
    created_at BIGINT NOT NULL,
    PRIMARY KEY (share_id, hash)
);

CREATE TABLE IF NOT EXISTS daily_egress (
    id BIGINT PRIMARY KEY CHECK (id = 1), day TEXT NOT NULL, bytes BIGINT NOT NULL
);
INSERT INTO daily_egress VALUES (1, '', 0) ON CONFLICT DO NOTHING;

CREATE TABLE IF NOT EXISTS commits (
    vault     TEXT NOT NULL,
    ordinal   BIGINT NOT NULL,
    root_hash TEXT NOT NULL,
    head      BOOLEAN NOT NULL,
    record    TEXT NOT NULL,
    PRIMARY KEY (vault, ordinal)
);
CREATE INDEX IF NOT EXISTS commits_by_root ON commits (vault, root_hash);
CREATE INDEX IF NOT EXISTS commit_heads ON commits (vault, ordinal) WHERE head;

CREATE TABLE IF NOT EXISTS index_pointers (
    vault   TEXT NOT NULL,
    name    TEXT NOT NULL,
    pointer TEXT NOT NULL,
    PRIMARY KEY (vault, name)
);

CREATE TABLE IF NOT EXISTS deletions (
    vault TEXT NOT NULL,
    epoch BIGINT NOT NULL,
    ts    TEXT NOT NULL,
    blobs BIGINT NOT NULL,
    bytes BIGINT NOT NULL,
    PRIMARY KEY (vault, epoch)
);

CREATE TABLE IF NOT EXISTS blob_vaults (
    vault         TEXT PRIMARY KEY,
    loose_indexed BOOLEAN NOT NULL
);

CREATE TABLE IF NOT EXISTS blob_packs (
    id    BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    vault TEXT NOT NULL,
    hash  BYTEA NOT NULL,
    UNIQUE (vault, hash)
);

CREATE TABLE IF NOT EXISTS blob_index (
    vault       TEXT NOT NULL,
    hash        BYTEA NOT NULL,
    length      BIGINT NOT NULL,
    pack        BIGINT,
    pack_offset BIGINT,
    PRIMARY KEY (vault, hash)
);
CREATE INDEX IF NOT EXISTS blob_index_by_pack ON blob_index (vault, pack) WHERE pack IS NOT NULL;

CREATE TABLE IF NOT EXISTS blob_staged (
    vault     TEXT NOT NULL,
    hash      BYTEA NOT NULL,
    bytes     BYTEA NOT NULL,
    staged_at BIGINT NOT NULL,
    PRIMARY KEY (vault, hash)
);

CREATE TABLE IF NOT EXISTS blob_loose (
    vault  TEXT NOT NULL,
    hash   BYTEA NOT NULL,
    length BIGINT NOT NULL,
    PRIMARY KEY (vault, hash)
);
";

#[cfg(test)]
mod tests;
