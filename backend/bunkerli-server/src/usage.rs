//! What each account has stored and transferred, against its limits. Storage is claimed as each
//! blob is written, through the accounts database's group commit. Traffic is counted in memory per
//! calendar month (UTC) and written every second. The database part of a snapshot is cached for a
//! few seconds (other instances and the operator tool may change it); this instance's own
//! reservations and flushes update the cached copy at once.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use chrono::{DateTime, Datelike, TimeZone, Utc};

use crate::db::Db;
use crate::sql::args;
use crate::time::Clock;

const CACHE_TTL: Duration = Duration::from_secs(5);

#[derive(Clone, Debug)]
pub struct UsageSnapshot {
    pub storage_used: i64,
    pub storage_limit: i64,
    pub traffic_in: i64,
    pub traffic_out: i64,
    pub traffic_limit: i64,
    pub period_start: DateTime<Utc>,
    pub period_end: DateTime<Utc>,
}

impl UsageSnapshot {
    pub fn storage_full(&self) -> bool {
        self.storage_used >= self.storage_limit
    }

    pub fn traffic_exceeded(&self) -> bool {
        self.traffic_in + self.traffic_out >= self.traffic_limit
    }
}

#[derive(Clone)]
struct Cached {
    storage_used: i64,
    storage_limit: i64,
    traffic_limit: i64,
    db_in: i64,
    db_out: i64,
    period: String,
    fetched: Instant,
}

pub struct Usage {
    db: Arc<Db>,
    clock: Clock,
    pending: Mutex<HashMap<(String, String), (i64, i64)>>,
    cache: Mutex<HashMap<String, Cached>>,
    flushing: tokio::sync::Mutex<()>,
}

impl Usage {
    pub fn new(db: Arc<Db>, clock: Clock) -> Self {
        Self { db, clock, pending: Mutex::new(HashMap::new()), cache: Mutex::new(HashMap::new()), flushing: Default::default() }
    }

    fn period(&self) -> String {
        self.clock.now().format("%Y-%m").to_string()
    }

    pub fn add_traffic(&self, user: &str, bytes_in: i64, bytes_out: i64) {
        if bytes_in <= 0 && bytes_out <= 0 {
            return;
        }
        let mut pending = self.pending.lock().unwrap();
        let entry = pending.entry((user.to_string(), self.period())).or_default();
        entry.0 += bytes_in.max(0);
        entry.1 += bytes_out.max(0);
    }

    /// Writes the traffic counted since the last flush in one group-committed job.
    pub async fn flush(&self) -> Result<()> {
        let _flushing = self.flushing.lock().await;
        let taken: Vec<((String, String), (i64, i64))> = {
            let mut pending = self.pending.lock().unwrap();
            let current = self.period();
            pending.retain(|(_, period), v| *v != (0, 0) || *period == current);
            pending.iter_mut().filter(|(_, v)| **v != (0, 0)).map(|(k, v)| (k.clone(), std::mem::take(v))).collect()
        };
        if taken.is_empty() {
            return Ok(());
        }
        let rows = taken.clone();
        let written = self
            .db
            .write(move |c| {
                for ((user, period), (bytes_in, bytes_out)) in &rows {
                    c.execute(
                        "INSERT INTO traffic (user_id, period, bytes_in, bytes_out) VALUES (?1, ?2, ?3, ?4)
                         ON CONFLICT (user_id, period) DO UPDATE SET bytes_in = traffic.bytes_in + ?3, bytes_out = traffic.bytes_out + ?4",
                        args![user, period, bytes_in, bytes_out],
                    )?;
                }
                Ok(())
            })
            .await;
        match written {
            Ok(()) => {
                let mut cache = self.cache.lock().unwrap();
                for ((user, period), (bytes_in, bytes_out)) in &taken {
                    if let Some(entry) = cache.get_mut(user)
                        && entry.period == *period
                    {
                        entry.db_in += bytes_in;
                        entry.db_out += bytes_out;
                    }
                }
                Ok(())
            }
            Err(e) => {
                let mut pending = self.pending.lock().unwrap();
                for (key, (bytes_in, bytes_out)) in taken {
                    let entry = pending.entry(key).or_default();
                    entry.0 += bytes_in;
                    entry.1 += bytes_out;
                }
                Err(e)
            }
        }
    }

    pub fn get(&self, user: &str) -> Result<Option<UsageSnapshot>> {
        let period = self.period();
        let cached = self
            .cache
            .lock()
            .unwrap()
            .get(user)
            .filter(|c| c.period == period && c.fetched.elapsed() < CACHE_TTL)
            .cloned();
        let cached = match cached {
            Some(c) => c,
            None => {
                let (id, p) = (user.to_string(), period.clone());
                let row = self.db.read_blocking(|c| {
                    c.query_opt(
                        "SELECT u.storage_used_bytes, u.storage_limit_bytes, u.traffic_limit_bytes,
                                COALESCE(t.bytes_in, 0), COALESCE(t.bytes_out, 0)
                         FROM users u LEFT JOIN traffic t ON t.user_id = u.id AND t.period = ?2 WHERE u.id = ?1",
                        args![&id, &p],
                    )?
                    .map(|r| Ok::<_, anyhow::Error>((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
                    .transpose()
                })?;
                let Some((storage_used, storage_limit, traffic_limit, db_in, db_out)) = row else { return Ok(None) };
                let fresh = Cached { storage_used, storage_limit, traffic_limit, db_in, db_out, period: period.clone(), fetched: Instant::now() };
                let mut cache = self.cache.lock().unwrap();
                if cache.len() >= 10_000 {
                    cache.retain(|_, c| c.fetched.elapsed() < CACHE_TTL);
                }
                cache.insert(user.to_string(), fresh.clone());
                fresh
            }
        };
        let (unwritten_in, unwritten_out) = self.pending.lock().unwrap().get(&(user.to_string(), period)).copied().unwrap_or_default();
        let now = self.clock.now();
        let start = Utc.with_ymd_and_hms(now.year(), now.month(), 1, 0, 0, 0).unwrap();
        let end = if now.month() == 12 {
            Utc.with_ymd_and_hms(now.year() + 1, 1, 1, 0, 0, 0).unwrap()
        } else {
            Utc.with_ymd_and_hms(now.year(), now.month() + 1, 1, 0, 0, 0).unwrap()
        };
        Ok(Some(UsageSnapshot {
            storage_used: cached.storage_used,
            storage_limit: cached.storage_limit,
            traffic_in: cached.db_in + unwritten_in,
            traffic_out: cached.db_out + unwritten_out,
            traffic_limit: cached.traffic_limit,
            period_start: start,
            period_end: end,
        }))
    }

    pub(crate) fn adjust_cached(&self, user: &str, delta: i64) {
        if let Some(entry) = self.cache.lock().unwrap().get_mut(user) {
            entry.storage_used = (entry.storage_used + delta).max(0);
        }
    }

    pub fn set_limits(&self, user: &str, storage: Option<i64>, traffic: Option<i64>) -> Result<bool> {
        let id = user.to_string();
        self.cache.lock().unwrap().remove(user);
        self.db.write_blocking(move |c| {
            Ok(c.execute(
                "UPDATE users SET storage_limit_bytes = COALESCE(?1, storage_limit_bytes),
                                  traffic_limit_bytes = COALESCE(?2, traffic_limit_bytes) WHERE id = ?3",
                args![storage, traffic, id],
            )? == 1)
        })
    }

    pub fn set_storage_used(&self, user: &str, bytes: i64) -> Result<bool> {
        let id = user.to_string();
        self.cache.lock().unwrap().remove(user);
        self.db.write_blocking(move |c| Ok(c.execute("UPDATE users SET storage_used_bytes = ?1 WHERE id = ?2", args![bytes, id])? == 1))
    }
}

impl crate::blobs::Quota for Usage {
    fn try_reserve(&self, vault: &str, bytes: i64) -> Result<bool> {
        let id = vault.to_string();
        let reserved = self.db.write_blocking(move |c| {
            Ok(c.execute(
                "UPDATE users SET storage_used_bytes = storage_used_bytes + ?1
                 WHERE id = ?2 AND storage_used_bytes + ?1 <= storage_limit_bytes",
                args![bytes, id],
            )? == 1)
        })?;
        if reserved {
            self.adjust_cached(vault, bytes);
        } else {
            tracing::warn!(vault = %vault, bytes, "storage limit reached, write refused");
        }
        Ok(reserved)
    }

    fn release(&self, vault: &str, bytes: i64) -> Result<()> {
        let id = vault.to_string();
        self.db.write_blocking(move |c| {
            c.execute(
                "UPDATE users SET storage_used_bytes = CASE WHEN storage_used_bytes > ?1 THEN storage_used_bytes - ?1 ELSE 0 END WHERE id = ?2",
                args![bytes, id],
            )?;
            Ok(())
        })?;
        self.adjust_cached(vault, -bytes);
        Ok(())
    }
}
