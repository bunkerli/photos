//! Mirror leases and sealed mirror settings, and client-defined job leases. Leases are advisory,
//! taken and renewed with one atomic statement and expiring on the server's clock; clients are told
//! durations, never times.

use std::sync::Arc;

use anyhow::Result;

use crate::db::Db;
use crate::sql::{Conn, args};
use crate::time::Clock;

pub const LEASE_TTL_MS: i64 = 5 * 60 * 1000;
pub const MAX_SEALED_BYTES: usize = 16 * 1024;
pub const MAX_MIRRORS: usize = 8;

pub enum LeaseOutcome {
    Granted(i64),
    Held { retry_after_ms: i64 },
    Lost,
}

pub enum ClaimOutcome {
    Granted(i64),
    Complete,
    Held { retry_after_ms: i64 },
    Lost,
}

#[derive(Clone)]
pub struct MirrorConfig {
    pub slot: String,
    pub version: i64,
    pub sealed: Vec<u8>,
    pub updated_at: i64,
}

pub enum ConfigOutcome {
    Success(MirrorConfig),
    VersionMismatch(Option<MirrorConfig>),
    TooMany,
}

pub struct Leases {
    db: Arc<Db>,
    clock: Clock,
}

fn read_configs(c: &dyn Conn, user: &str) -> Result<Vec<MirrorConfig>> {
    c.query("SELECT slot, version, sealed, updated_at FROM mirrors WHERE user_id = ?1 ORDER BY updated_at, slot", args![user])?
        .iter()
        .map(|r| Ok(MirrorConfig { slot: r.get(0)?, version: r.get(1)?, sealed: r.get(2)?, updated_at: r.get(3)? }))
        .collect()
}

/// The `expires_at` of a lease row, if there is one.
fn expiry(c: &dyn Conn, table: &str, key: &str, user: &str, id: &str) -> Result<Option<i64>> {
    c.query_opt(&format!("SELECT expires_at FROM {table} WHERE user_id = ?1 AND {key} = ?2"), args![user, id])?.map(|r| r.get(0)).transpose()
}

impl Leases {
    pub fn new(db: Arc<Db>, clock: Clock) -> Self {
        Self { db, clock }
    }

    pub fn mirror_acquire(&self, user: &str, mirror: &str, holder: &str) -> Result<LeaseOutcome> {
        let now = self.clock.now_ms();
        let (user, mirror, holder) = (user.to_string(), mirror.to_string(), holder.to_string());
        self.db.write_blocking(move |c| {
            let epoch: Option<i64> = c
                .query_opt(
                    "INSERT INTO mirror_leases (user_id, mirror_id, holder, epoch, expires_at) VALUES (?1, ?2, ?3, 1, ?5)
                     ON CONFLICT (user_id, mirror_id) DO UPDATE SET
                        epoch = CASE WHEN mirror_leases.holder = ?3 AND mirror_leases.expires_at > ?4
                                     THEN mirror_leases.epoch ELSE mirror_leases.epoch + 1 END,
                        holder = ?3, expires_at = ?5
                     WHERE mirror_leases.holder = ?3 OR mirror_leases.expires_at <= ?4
                     RETURNING epoch",
                    args![&user, &mirror, &holder, now, now + LEASE_TTL_MS],
                )?
                .map(|r| r.get(0))
                .transpose()?;
            if let Some(epoch) = epoch {
                return Ok(LeaseOutcome::Granted(epoch));
            }
            let until = expiry(c, "mirror_leases", "mirror_id", &user, &mirror)?;
            Ok(LeaseOutcome::Held { retry_after_ms: until.map_or(0, |u| u - now).max(1000) })
        })
    }

    pub fn mirror_renew(&self, user: &str, mirror: &str, holder: &str, epoch: i64) -> Result<LeaseOutcome> {
        let expires = self.clock.now_ms() + LEASE_TTL_MS;
        let (user, mirror, holder) = (user.to_string(), mirror.to_string(), holder.to_string());
        self.db.write_blocking(move |c| {
            let updated = c.execute(
                "UPDATE mirror_leases SET expires_at = ?1 WHERE user_id = ?2 AND mirror_id = ?3 AND holder = ?4 AND epoch = ?5",
                args![expires, user, mirror, holder, epoch],
            )?;
            Ok(if updated == 1 { LeaseOutcome::Granted(epoch) } else { LeaseOutcome::Lost })
        })
    }

    pub fn mirror_release(&self, user: &str, mirror: &str, holder: &str, epoch: i64) -> Result<()> {
        let now = self.clock.now_ms();
        let (user, mirror, holder) = (user.to_string(), mirror.to_string(), holder.to_string());
        self.db.write_blocking(move |c| {
            c.execute(
                "UPDATE mirror_leases SET expires_at = CASE WHEN expires_at < ?1 THEN expires_at ELSE ?1 END
                 WHERE user_id = ?2 AND mirror_id = ?3 AND holder = ?4 AND epoch = ?5",
                args![now, user, mirror, holder, epoch],
            )?;
            Ok(())
        })
    }

    pub fn list_configs(&self, user: &str) -> Result<Vec<MirrorConfig>> {
        let user = user.to_string();
        self.db.read_blocking(|c| read_configs(c, &user))
    }

    pub fn put_config(&self, user: &str, slot: &str, expected: i64, sealed: Vec<u8>) -> Result<ConfigOutcome> {
        let now = self.clock.now_ms();
        let (user, slot) = (user.to_string(), slot.to_string());
        self.db.write_blocking(move |c| {
            if expected == 0 {
                let all = read_configs(c, &user)?;
                if all.len() >= MAX_MIRRORS && all.iter().all(|m| m.slot != slot) {
                    return Ok(ConfigOutcome::TooMany);
                }
            }
            let stored = if expected == 0 {
                c.execute(
                    "INSERT INTO mirrors (user_id, slot, version, sealed, updated_at) VALUES (?1, ?2, 1, ?3, ?4) ON CONFLICT (user_id, slot) DO NOTHING",
                    args![&user, &slot, sealed, now],
                )?
            } else {
                c.execute(
                    "UPDATE mirrors SET version = version + 1, sealed = ?3, updated_at = ?4 WHERE user_id = ?1 AND slot = ?2 AND version = ?5",
                    args![&user, &slot, sealed, now, expected],
                )?
            } == 1;
            let current = read_configs(c, &user)?.into_iter().find(|m| m.slot == slot);
            Ok(match (stored, current) {
                (true, Some(config)) => ConfigOutcome::Success(config),
                (_, current) => ConfigOutcome::VersionMismatch(current),
            })
        })
    }

    pub fn delete_config(&self, user: &str, slot: &str, expected: i64) -> Result<bool> {
        let (user, slot) = (user.to_string(), slot.to_string());
        self.db.write_blocking(move |c| {
            Ok(c.execute("DELETE FROM mirrors WHERE user_id = ?1 AND slot = ?2 AND version = ?3", args![user, slot, expected])? == 1)
        })
    }

    pub fn claim(&self, user: &str, lease: &str, holder: &str, revision: &str) -> Result<ClaimOutcome> {
        let now = self.clock.now_ms();
        let (user, lease, holder, revision) = (user.to_string(), lease.to_string(), holder.to_string(), revision.to_string());
        self.db.write_blocking(move |c| {
            let done: Option<Option<String>> = c
                .query_opt("SELECT completed_revision FROM leases WHERE user_id = ?1 AND lease_id = ?2", args![&user, &lease])?
                .map(|r| r.get(0))
                .transpose()?;
            if done.flatten().as_deref() == Some(revision.as_str()) {
                return Ok(ClaimOutcome::Complete);
            }
            let epoch: Option<i64> = c
                .query_opt(
                    "INSERT INTO leases (user_id, lease_id, holder, epoch, expires_at, active_revision)
                     VALUES (?1, ?2, ?3, 1, ?5, ?6)
                     ON CONFLICT (user_id, lease_id) DO UPDATE SET
                        epoch = CASE WHEN leases.holder = ?3 AND leases.active_revision = ?6 AND leases.expires_at > ?4
                                     THEN leases.epoch ELSE leases.epoch + 1 END,
                        holder = ?3, expires_at = ?5, active_revision = ?6
                     WHERE (leases.holder = ?3 AND leases.active_revision = ?6) OR leases.expires_at <= ?4
                     RETURNING epoch",
                    args![&user, &lease, &holder, now, now + LEASE_TTL_MS, &revision],
                )?
                .map(|r| r.get(0))
                .transpose()?;
            if let Some(epoch) = epoch {
                return Ok(ClaimOutcome::Granted(epoch));
            }
            let until = expiry(c, "leases", "lease_id", &user, &lease)?;
            Ok(ClaimOutcome::Held { retry_after_ms: until.map_or(0, |u| u - now).max(1000) })
        })
    }

    pub fn renew(&self, user: &str, lease: &str, holder: &str, epoch: i64, revision: &str) -> Result<ClaimOutcome> {
        let now = self.clock.now_ms();
        let (user, lease, holder, revision) = (user.to_string(), lease.to_string(), holder.to_string(), revision.to_string());
        self.db.write_blocking(move |c| {
            let updated = c.execute(
                "UPDATE leases SET expires_at = ?1
                 WHERE user_id = ?3 AND lease_id = ?4 AND holder = ?5 AND epoch = ?6 AND active_revision = ?7 AND expires_at > ?2",
                args![now + LEASE_TTL_MS, now, user, lease, holder, epoch, revision],
            )?;
            Ok(if updated == 1 { ClaimOutcome::Granted(epoch) } else { ClaimOutcome::Lost })
        })
    }

    pub fn complete(&self, user: &str, lease: &str, holder: &str, epoch: i64, revision: &str) -> Result<bool> {
        let now = self.clock.now_ms();
        let (user, lease, holder, revision) = (user.to_string(), lease.to_string(), holder.to_string(), revision.to_string());
        self.db.write_blocking(move |c| {
            Ok(c.execute(
                "UPDATE leases SET completed_revision = ?1, completed_at = ?2, expires_at = CASE WHEN expires_at < ?2 THEN expires_at ELSE ?2 END
                 WHERE user_id = ?3 AND lease_id = ?4 AND holder = ?5 AND epoch = ?6 AND active_revision = ?1 AND expires_at > ?2",
                args![revision, now, user, lease, holder, epoch],
            )? == 1)
        })
    }

    pub fn release(&self, user: &str, lease: &str, holder: &str, epoch: i64) -> Result<()> {
        let now = self.clock.now_ms();
        let (user, lease, holder) = (user.to_string(), lease.to_string(), holder.to_string());
        self.db.write_blocking(move |c| {
            c.execute(
                "UPDATE leases SET expires_at = CASE WHEN expires_at < ?1 THEN expires_at ELSE ?1 END
                 WHERE user_id = ?2 AND lease_id = ?3 AND holder = ?4 AND epoch = ?5",
                args![now, user, lease, holder, epoch],
            )?;
            Ok(())
        })
    }
}
