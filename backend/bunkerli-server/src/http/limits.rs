//! Per-client limits, shaped like the .NET server's: fixed windows for sign-up, sign-in and salt
//! lookups, shared slots for password hashing and batches, per-address slots for blob writes, and a
//! token bucket over everything else. Refusals are 429 `rate_limited` with `Retry-After`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::config::RateLimitOptions;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Limit {
    Register,
    Login,
    Salt,
    BlobWrite,
    Batch,
}

pub struct Concurrency {
    semaphore: Arc<Semaphore>,
    permits: usize,
    waiting: AtomicUsize,
    queue: usize,
}

impl Concurrency {
    fn new(permits: usize, queue: usize) -> Arc<Self> {
        Arc::new(Self { semaphore: Arc::new(Semaphore::new(permits.max(1))), permits: permits.max(1), waiting: AtomicUsize::new(0), queue })
    }

    async fn acquire(&self) -> Option<OwnedSemaphorePermit> {
        if let Ok(permit) = self.semaphore.clone().try_acquire_owned() {
            return Some(permit);
        }
        if self.waiting.fetch_add(1, Ordering::AcqRel) >= self.queue {
            self.waiting.fetch_sub(1, Ordering::AcqRel);
            return None;
        }
        let permit = self.semaphore.clone().acquire_owned().await.ok();
        self.waiting.fetch_sub(1, Ordering::AcqRel);
        permit
    }

    fn idle(self: &Arc<Self>) -> bool {
        Arc::strong_count(self) == 1 && self.semaphore.available_permits() == self.permits
    }
}

struct Window {
    started: Instant,
    count: u32,
}

/// What a refused request is told: wait this long.
pub struct Refusal(pub Duration);

/// Holds whatever slots a request took until it is dropped.
#[derive(Default)]
pub struct Permits(#[allow(dead_code)] Vec<OwnedSemaphorePermit>);

pub struct RateLimits {
    options: RateLimitOptions,
    windows: Mutex<HashMap<(Limit, String), Window>>,
    buckets: Mutex<HashMap<String, (f64, Instant)>>,
    writers: Mutex<HashMap<String, Arc<Concurrency>>>,
    hashes: Arc<Concurrency>,
    batches: Arc<Concurrency>,
}

impl RateLimits {
    pub fn new(options: RateLimitOptions) -> Self {
        Self {
            hashes: Concurrency::new(options.concurrent_hashes, options.hash_queue),
            batches: Concurrency::new(options.concurrent_batches, 64),
            options,
            windows: Mutex::new(HashMap::new()),
            buckets: Mutex::new(HashMap::new()),
            writers: Mutex::new(HashMap::new()),
        }
    }

    /// The token bucket every non-health request passes: bursts of six seconds' worth, refilled continuously.
    pub fn take_token(&self, client: &str) -> Result<(), Refusal> {
        if !self.options.enabled {
            return Ok(());
        }
        let rate = f64::from(self.options.requests_per_second.max(1));
        let capacity = rate * 6.0;
        let now = Instant::now();
        let mut buckets = self.buckets.lock().unwrap();
        if buckets.len() > 100_000 {
            buckets.retain(|_, (tokens, at)| *tokens + now.duration_since(*at).as_secs_f64() * rate < capacity);
        }
        let (tokens, at) = buckets.entry(client.to_string()).or_insert((capacity, now));
        *tokens = (*tokens + now.duration_since(*at).as_secs_f64() * rate).min(capacity);
        *at = now;
        if *tokens >= 1.0 {
            *tokens -= 1.0;
            Ok(())
        } else {
            Err(Refusal(Duration::from_secs_f64((1.0 - *tokens) / rate)))
        }
    }

    fn window(&self, limit: Limit, client: &str, permits: u32, length: Duration) -> Result<(), Refusal> {
        let now = Instant::now();
        let mut windows = self.windows.lock().unwrap();
        if windows.len() > 100_000 {
            windows.retain(|_, w| now.duration_since(w.started) < Duration::from_secs(3600));
        }
        let window = windows.entry((limit, client.to_string())).or_insert(Window { started: now, count: 0 });
        if now.duration_since(window.started) >= length {
            *window = Window { started: now, count: 0 };
        }
        if window.count >= permits {
            return Err(Refusal(length - now.duration_since(window.started)));
        }
        window.count += 1;
        Ok(())
    }

    /// Takes what a route under `limit` needs from `client`.
    pub async fn acquire(&self, limit: Limit, client: &str) -> Result<Permits, Refusal> {
        if !self.options.enabled {
            return Ok(Permits::default());
        }
        let busy = Refusal(Duration::from_secs(5));
        let o = &self.options;
        match limit {
            Limit::Register | Limit::Login => {
                let (permits, length) = if limit == Limit::Register {
                    (o.register_per_hour, Duration::from_secs(3600))
                } else {
                    (o.login_per_minute, Duration::from_secs(60))
                };
                self.window(limit, client, permits, length)?;
                Ok(Permits(vec![self.hashes.acquire().await.ok_or(busy)?]))
            }
            Limit::Salt => {
                self.window(limit, client, o.salt_per_minute, Duration::from_secs(60))?;
                Ok(Permits::default())
            }
            Limit::BlobWrite => {
                let slots = {
                    let mut writers = self.writers.lock().unwrap();
                    if writers.len() > 10_000 {
                        writers.retain(|_, c| !c.idle());
                    }
                    writers.entry(client.to_string()).or_insert_with(|| Concurrency::new(o.blob_writes_per_address, 256)).clone()
                };
                Ok(Permits(vec![slots.acquire().await.ok_or(busy)?]))
            }
            Limit::Batch => Ok(Permits(vec![self.batches.acquire().await.ok_or(busy)?])),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> RateLimitOptions {
        RateLimitOptions {
            enabled: true,
            login_per_minute: 3,
            register_per_hour: 2,
            salt_per_minute: 30,
            concurrent_hashes: 1,
            hash_queue: 0,
            blob_writes_per_address: 1,
            concurrent_batches: 1,
            requests_per_second: 1,
        }
    }

    #[tokio::test]
    async fn windows_buckets_and_slots() {
        let limits = RateLimits::new(options());
        for _ in 0..3 {
            drop(limits.acquire(Limit::Login, "a").await.ok().unwrap());
        }
        assert!(limits.acquire(Limit::Login, "a").await.is_err());
        assert!(limits.acquire(Limit::Login, "b").await.is_ok());

        let held = limits.acquire(Limit::BlobWrite, "a").await.ok().unwrap();
        let waiting = limits.acquire(Limit::BlobWrite, "a");
        assert!(tokio::time::timeout(Duration::from_millis(50), waiting).await.is_err());
        drop(held);
        assert!(limits.acquire(Limit::BlobWrite, "a").await.is_ok());

        let hashing = limits.acquire(Limit::Register, "c").await.ok().unwrap();
        assert!(limits.acquire(Limit::Register, "d").await.is_err());
        drop(hashing);

        for _ in 0..6 {
            assert!(limits.take_token("e").is_ok());
        }
        assert!(limits.take_token("e").is_err());
        assert!(RateLimits::new(RateLimitOptions { enabled: false, ..options() }).take_token("e").is_ok());
    }
}
