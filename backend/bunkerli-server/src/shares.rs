//! Share links: per share an opaque bundle sealed under a key only the link carries (a file per
//! version under `<BlobRoot>/<owner>/shares/<id>/<version>`, durable before the row naming it), the
//! owner's sealed notes, the hashes the link may read, and contribution limits. The version before
//! the current one is kept so a read that found the old row can still open its file.
//! A share counts against its owner's storage: the bundle and the sealed notes, charged when a
//! version is published (the difference, when it replaces one) and refunded when it is deleted.

use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use sha2::{Digest, Sha256};

use crate::db::Db;
use crate::sql::{Row, Value, args, placeholders};
use crate::stripes::Stripes;
use crate::time::Clock;
use crate::usage::Usage;

pub const MAX_SHARES_PER_ACCOUNT: i64 = 500;
pub const MAX_BUNDLE_BYTES: i64 = 32 * 1024 * 1024;
pub const MAX_OWNER_SEALED_BYTES: i64 = 64 * 1024;
pub const MAX_HASHES_PER_SHARE: i64 = 200_000;
pub const MAX_META_BYTES: usize = 4 * 1024;
pub const MAX_CONTRIBUTION_BYTES: i64 = 64 * 1024 * 1024;
const ROWS_PER_STATEMENT: usize = 500;

pub enum PutOutcome {
    Saved(i64),
    Conflict(i64),
    TooMany,
    NotYours,
    StorageFull,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ContributeOutcome {
    Accepted,
    Duplicate,
    NotFound,
    Forbidden,
    FileLimit,
    ByteLimit,
}

#[derive(Clone, Debug)]
pub struct ShareRecord {
    pub id: String,
    pub user_id: String,
    pub version: i64,
    pub bundle_length: i64,
    pub owner_sealed: Vec<u8>,
    pub contributions: bool,
    pub max_files: i64,
    pub max_bytes: i64,
    pub files_used: i64,
    pub bytes_used: i64,
    pub expires_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    pub inbox_count: i64,
}

pub struct InboxItem {
    pub hash: String,
    pub size: i64,
    pub meta: Vec<u8>,
    pub created_at: i64,
}

pub struct SharePut {
    pub expected_version: i64,
    pub bundle: bytes::Bytes,
    pub owner_sealed: Vec<u8>,
    pub hashes: Vec<String>,
    pub token_hash: Option<Vec<u8>>,
    pub max_files: i64,
    pub max_bytes: i64,
    pub expires_at: Option<i64>,
}

const COLUMNS: &str = "s.id, s.user_id, s.version, s.bundle_length, s.owner_sealed, s.contribute_token_hash IS NOT NULL, s.max_files,
    s.max_bytes, s.files_used, s.bytes_used, s.expires_at, s.created_at, s.updated_at,
    (SELECT COUNT(*) FROM share_inbox i WHERE i.share_id = s.id)";

fn read_share(r: &Row) -> anyhow::Result<ShareRecord> {
    Ok(ShareRecord {
        id: r.get(0)?,
        user_id: r.get(1)?,
        version: r.get(2)?,
        bundle_length: r.get(3)?,
        owner_sealed: r.get(4)?,
        contributions: r.get(5)?,
        max_files: r.get(6)?,
        max_bytes: r.get(7)?,
        files_used: r.get(8)?,
        bytes_used: r.get(9)?,
        expires_at: r.get(10)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
        inbox_count: r.get(13)?,
    })
}

pub struct Shares {
    db: Arc<Db>,
    blob_root: PathBuf,
    clock: Clock,
    usage: Arc<Usage>,
    writers: Stripes,
}

/// What a share takes in storage, from its row.
const CHARGED: &str = "bundle_length + LENGTH(owner_sealed)";

/// Moves `delta` bytes onto the account's storage, refusing a charge that would pass its limit.
fn charge(c: &dyn crate::sql::Conn, user: &str, delta: i64) -> Result<bool> {
    Ok(if delta > 0 {
        c.execute(
            "UPDATE users SET storage_used_bytes = storage_used_bytes + ?1 WHERE id = ?2 AND storage_used_bytes + ?1 <= storage_limit_bytes",
            args![delta, user],
        )? == 1
    } else {
        c.execute(
            "UPDATE users SET storage_used_bytes = CASE WHEN storage_used_bytes > ?1 THEN storage_used_bytes - ?1 ELSE 0 END WHERE id = ?2",
            args![-delta, user],
        )?;
        true
    })
}

impl Shares {
    pub fn new(db: Arc<Db>, blob_root: PathBuf, clock: Clock, usage: Arc<Usage>) -> Self {
        Self { db, blob_root, clock, usage, writers: Stripes::new(256) }
    }

    fn directory(&self, user: &str, id: &str) -> PathBuf {
        self.blob_root.join(user).join("shares").join(id)
    }

    fn bundle_path(&self, user: &str, id: &str, version: i64) -> PathBuf {
        self.directory(user, id).join(version.to_string())
    }

    pub fn open_bundle(&self, share: &ShareRecord) -> Option<File> {
        File::open(self.bundle_path(&share.user_id, &share.id, share.version)).ok()
    }

    /// Publishes a version. The bundle goes to a temp file first; the write job checks owner, count
    /// and version, names the file for the new version, and stores the row and readable hashes.
    pub fn put(&self, user: &str, id: &str, put: SharePut) -> Result<PutOutcome> {
        let _writer = self.writers.lock(id);
        let directory = self.directory(user, id);
        fs::create_dir_all(&directory)?;
        let temp = directory.join(format!(".tmp-{}", uuid::Uuid::now_v7().simple()));
        {
            let mut file = File::create_new(&temp)?;
            file.write_all(&put.bundle)?;
            file.sync_all()?;
        }
        let now = self.clock.now_ms();
        let (user_id, share_id, dir, temp_path) = (user.to_string(), id.to_string(), directory.clone(), temp.clone());
        let size = (put.bundle.len() + put.owner_sealed.len()) as i64;
        let outcome = self.db.write_blocking(move |c| {
            let existing: Option<(String, i64, i64)> = c
                .query_opt(&format!("SELECT user_id, version, {CHARGED} FROM shares WHERE id = ?1"), args![&share_id])?
                .map(|r| Ok::<_, anyhow::Error>((r.get(0)?, r.get(1)?, r.get(2)?)))
                .transpose()?;
            if let Some((owner, _, _)) = &existing
                && *owner != user_id
            {
                return Ok((PutOutcome::NotYours, 0));
            }
            if existing.is_none() {
                let count: i64 = c.query_one("SELECT COUNT(*) FROM shares WHERE user_id = ?1", args![&user_id])?.get(0)?;
                if count >= MAX_SHARES_PER_ACCOUNT {
                    return Ok((PutOutcome::TooMany, 0));
                }
            }
            let (version, charged) = existing.map_or((0, 0), |(_, v, charged)| (v, charged));
            if version != put.expected_version {
                return Ok((PutOutcome::Conflict(version), 0));
            }
            let delta = size - charged;
            if !charge(c, &user_id, delta)? {
                return Ok((PutOutcome::StorageFull, 0));
            }
            let next = version + 1;
            fs::rename(&temp_path, dir.join(next.to_string()))?;
            crate::blobs::sync_directory(&dir)?;
            c.execute(
                "INSERT INTO shares
                    (id, user_id, version, bundle_length, owner_sealed, contribute_token_hash, max_files, max_bytes, expires_at, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)
                 ON CONFLICT (id) DO UPDATE SET
                    version = ?3, bundle_length = ?4, owner_sealed = ?5, contribute_token_hash = ?6,
                    max_files = ?7, max_bytes = ?8, expires_at = ?9, updated_at = ?10",
                args![
                    &share_id, &user_id, next, put.bundle.len() as i64, put.owner_sealed, put.token_hash,
                    put.max_files, put.max_bytes, put.expires_at, now
                ],
            )?;
            c.execute("DELETE FROM share_blobs WHERE share_id = ?1", args![&share_id])?;
            for chunk in put.hashes.chunks(ROWS_PER_STATEMENT) {
                let rows: Vec<String> = (0..chunk.len()).map(|i| format!("(?1, ?{})", i + 2)).collect();
                let mut values = vec![Value::from(&share_id)];
                values.extend(chunk.iter().map(Value::from));
                c.execute(&format!("INSERT INTO share_blobs (share_id, hash) VALUES {} ON CONFLICT DO NOTHING", rows.join(", ")), &values)?;
            }
            Ok((PutOutcome::Saved(next), delta))
        });
        let _ = fs::remove_file(&temp);
        let (outcome, delta) = outcome?;
        if delta != 0 {
            self.usage.adjust_cached(user, delta);
        }
        if matches!(outcome, PutOutcome::StorageFull) {
            tracing::warn!(user = %user, size, "storage limit reached, share refused");
        }
        if let PutOutcome::Saved(version) = outcome {
            self.remove_bundles_before(&directory, version - 1);
        }
        Ok(outcome)
    }

    fn remove_bundles_before(&self, directory: &std::path::Path, keep_from: i64) {
        let Ok(entries) = fs::read_dir(directory) else { return };
        for entry in entries.flatten() {
            let keep = entry.file_name().to_str().and_then(|n| n.parse::<i64>().ok()).is_some_and(|v| v >= keep_from);
            if !keep {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    pub fn delete(&self, user: &str, id: &str) -> Result<bool> {
        let _writer = self.writers.lock(id);
        let (user_id, share_id) = (user.to_string(), id.to_string());
        let refunded = self.db.write_blocking(move |c| {
            let Some(charged): Option<i64> = c
                .query_opt(&format!("SELECT {CHARGED} FROM shares WHERE id = ?1 AND user_id = ?2"), args![&share_id, &user_id])?
                .map(|r| r.get(0))
                .transpose()?
            else {
                return Ok(None);
            };
            for table in ["share_blobs", "share_inbox"] {
                c.execute(
                    &format!("DELETE FROM {table} WHERE share_id IN (SELECT id FROM shares WHERE id = ?1 AND user_id = ?2)"),
                    args![&share_id, &user_id],
                )?;
            }
            c.execute("DELETE FROM shares WHERE id = ?1 AND user_id = ?2", args![&share_id, &user_id])?;
            charge(c, &user_id, -charged)?;
            Ok(Some(charged))
        })?;
        let deleted = refunded.is_some();
        if let Some(charged) = refunded.filter(|c| *c > 0) {
            self.usage.adjust_cached(user, -charged);
        }
        let directory = self.directory(user, id);
        if deleted && directory.exists() {
            fs::remove_dir_all(directory)?;
        }
        Ok(deleted)
    }

    pub fn list(&self, user: &str) -> Result<Vec<ShareRecord>> {
        let user = user.to_string();
        self.db.read_blocking(|c| {
            c.query(&format!("SELECT {COLUMNS} FROM shares s WHERE s.user_id = ?1 ORDER BY s.created_at"), args![&user])?
                .iter()
                .map(read_share)
                .collect()
        })
    }

    /// The share, unless it is missing or past its expiry.
    pub fn find(&self, id: &str) -> Result<Option<ShareRecord>> {
        let id = id.to_string();
        let now = self.clock.now_ms();
        let found = self.db.read_blocking(|c| {
            c.query_opt(&format!("SELECT {COLUMNS} FROM shares s WHERE s.id = ?1"), args![&id])?.as_ref().map(read_share).transpose()
        })?;
        Ok(found.filter(|s| s.expires_at.is_none_or(|e| e > now)))
    }

    pub fn may_read(&self, id: &str, hash: &str) -> Result<bool> {
        let (id, hash) = (id.to_string(), hash.to_string());
        self.db.read_blocking(|c| {
            c.exists("SELECT 1 FROM share_blobs WHERE share_id = ?1 AND hash = ?2", args![&id, &hash])
        })
    }

    pub fn contribute(&self, id: &str, token: &[u8], hash: &str, size: i64, meta: Vec<u8>) -> Result<ContributeOutcome> {
        let now = self.clock.now_ms();
        let token_hash: [u8; 32] = Sha256::digest(token).into();
        let (id, hash) = (id.to_string(), hash.to_string());
        self.db.write_blocking(move |c| {
            let found: Option<(Option<Vec<u8>>, Option<i64>)> = c
                .query_opt("SELECT contribute_token_hash, expires_at FROM shares WHERE id = ?1", args![&id])?
                .map(|r| Ok::<_, anyhow::Error>((r.get(0)?, r.get(1)?)))
                .transpose()?;
            let Some((stored, expires)) = found else { return Ok(ContributeOutcome::NotFound) };
            if expires.is_some_and(|e| e <= now) {
                return Ok(ContributeOutcome::NotFound);
            }
            if !stored.is_some_and(|s| crate::accounts::constant_time_eq(&token_hash, &s)) {
                return Ok(ContributeOutcome::Forbidden);
            }
            if c.exists("SELECT 1 FROM share_inbox WHERE share_id = ?1 AND hash = ?2", args![&id, &hash])? {
                return Ok(ContributeOutcome::Duplicate);
            }
            let reserved = c.execute(
                "UPDATE shares SET files_used = files_used + 1, bytes_used = bytes_used + ?2
                 WHERE id = ?1 AND files_used + 1 <= max_files AND bytes_used + ?2 <= max_bytes",
                args![&id, size],
            )?;
            if reserved != 1 {
                let full: bool = c.query_one("SELECT files_used >= max_files FROM shares WHERE id = ?1", args![&id])?.get(0)?;
                return Ok(if full { ContributeOutcome::FileLimit } else { ContributeOutcome::ByteLimit });
            }
            c.execute(
                "INSERT INTO share_inbox (share_id, hash, size, meta, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                args![id, hash, size, meta, now],
            )?;
            Ok(ContributeOutcome::Accepted)
        })
    }

    pub fn uncontribute(&self, id: &str, hash: &str, size: i64) -> Result<()> {
        let (id, hash) = (id.to_string(), hash.to_string());
        self.db.write_blocking(move |c| {
            if c.execute("DELETE FROM share_inbox WHERE share_id = ?1 AND hash = ?2", args![&id, hash])? == 1 {
                c.execute(
                    "UPDATE shares SET files_used = CASE WHEN files_used > 1 THEN files_used - 1 ELSE 0 END,
                                       bytes_used = CASE WHEN bytes_used > ?2 THEN bytes_used - ?2 ELSE 0 END WHERE id = ?1",
                    args![id, size],
                )?;
            }
            Ok(())
        })
    }

    pub fn inbox(&self, user: &str, id: &str, limit: i64) -> Result<Vec<InboxItem>> {
        let (user, id) = (user.to_string(), id.to_string());
        self.db.read_blocking(|c| {
            c.query(
                "SELECT i.hash, i.size, i.meta, i.created_at FROM share_inbox i JOIN shares s ON s.id = i.share_id
                 WHERE s.id = ?1 AND s.user_id = ?2 ORDER BY i.created_at, i.hash LIMIT ?3",
                args![&id, &user, limit],
            )?
            .iter()
            .map(|r| Ok(InboxItem { hash: r.get(0)?, size: r.get(1)?, meta: r.get(2)?, created_at: r.get(3)? }))
            .collect()
        })
    }

    pub fn ack_inbox(&self, user: &str, id: &str, hashes: Vec<String>) -> Result<()> {
        let (user, id) = (user.to_string(), id.to_string());
        self.db.write_blocking(move |c| {
            for chunk in hashes.chunks(ROWS_PER_STATEMENT) {
                let mut values = vec![Value::from(&id), Value::from(&user)];
                values.extend(chunk.iter().map(Value::from));
                c.execute(
                    &format!(
                        "DELETE FROM share_inbox WHERE share_id = ?1 AND hash IN ({})
                         AND share_id IN (SELECT id FROM shares WHERE id = ?1 AND user_id = ?2)",
                        placeholders(3, chunk.len())
                    ),
                    &values,
                )?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{Accounts, NewAccount};
    use crate::config::Config;

    fn put(expected_version: i64, bundle: usize) -> SharePut {
        SharePut {
            expected_version,
            bundle: bytes::Bytes::from(vec![7; bundle]),
            owner_sealed: vec![1; 10],
            hashes: Vec::new(),
            token_hash: None,
            max_files: 0,
            max_bytes: 0,
            expires_at: None,
        }
    }

    #[test]
    fn a_share_is_charged_to_its_owner_refused_past_the_limit_and_refunded_on_delete() {
        let root = crate::db::tests::tempdir();
        let db = Arc::new(Db::sqlite(&root).unwrap());
        let clock = Clock::default();
        let accounts = Accounts::new(db.clone(), Config::from_pairs([]).accounts(), Some(&root), clock.clone()).unwrap();
        let user = accounts
            .register(NewAccount {
                username: "owner".into(),
                kdf_salt: vec![1; 16],
                login_key: b"key".to_vec(),
                public_key: vec![2; 32],
                wrapped_private_key: vec![3; 48],
                wrapped_vault_key: vec![4; 48],
            })
            .unwrap()
            .unwrap();
        let usage = Arc::new(Usage::new(db.clone(), clock.clone()));
        usage.set_limits(&user.id, Some(1000), None).unwrap();
        let shares = Shares::new(db.clone(), root.join("blobs"), clock.clone(), usage.clone());
        let used = || usage.get(&user.id).unwrap().unwrap().storage_used;
        let (a, b) = ("a".repeat(32), "b".repeat(32));

        assert!(matches!(shares.put(&user.id, &a, put(0, 590)).unwrap(), PutOutcome::Saved(1)));
        assert_eq!(used(), 600);
        assert!(matches!(shares.put(&user.id, &b, put(0, 491)).unwrap(), PutOutcome::StorageFull));
        assert!(shares.find(&b).unwrap().is_none());
        assert_eq!(used(), 600);
        assert!(matches!(shares.put(&user.id, &a, put(1, 90)).unwrap(), PutOutcome::Saved(2)));
        assert_eq!(used(), 100);
        assert!(matches!(shares.put(&user.id, &b, put(0, 890)).unwrap(), PutOutcome::Saved(1)));
        assert_eq!(used(), 1000);
        assert!(matches!(shares.put(&user.id, &b, put(1, 890)).unwrap(), PutOutcome::Saved(2)), "a same-size replacement fits when full");
        assert!(shares.delete(&user.id, &b).unwrap());
        assert!(!shares.delete(&user.id, &b).unwrap());
        assert_eq!(used(), 100);
        assert_eq!(Usage::new(db, clock).get(&user.id).unwrap().unwrap().storage_used, 100, "the database agrees with the cache");
        std::fs::remove_dir_all(root).unwrap();
    }
}
