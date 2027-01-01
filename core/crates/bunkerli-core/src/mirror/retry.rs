//! Retries a request of a run that failed for a reason that may pass (a dropped connection, a
//! busy store), so one blip on a long transfer does not end the run and send the next one back
//! over everything to find where this one got to.
//!
//! A retry is a new request, so it asks the lease first ([Gate::ensure]) exactly as the first
//! did: the rule that no write starts unless the lease outlasts it holds for every attempt.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::lease::Gate;
use super::target::MirrorTarget;
use crate::error::{Error, Result};
use crate::vault::Op;

#[derive(Clone, Copy, Debug)]
pub struct Retry {
    /// Tries in all, the first included.
    pub attempts: u32,
    /// The wait before the second try; it doubles up to [Retry::max].
    pub base: Duration,
    pub max: Duration,
}

impl Retry {
    /// About a minute and a half of trying (1, 2, 4, 8, 16, 30 and 30 s apart).
    pub const fn standard() -> Retry {
        Retry { attempts: 8, base: Duration::from_secs(1), max: Duration::from_secs(30) }
    }

    pub const fn none() -> Retry {
        Retry { attempts: 1, base: Duration::ZERO, max: Duration::ZERO }
    }
}

/// Whether trying the same request again may work: the network dropped it, the store said it was
/// busy, or what arrived was not what was sent. Refused keys, a missing bucket and the like do not.
pub fn is_transient(error: &Error) -> bool {
    match error {
        Error::Network(_) => true,
        Error::Http { status, .. } => matches!(status, 408 | 425 | 429 | 500 | 502 | 503 | 504),
        _ => false,
    }
}

pub struct RetryTarget {
    inner: Arc<dyn MirrorTarget>,
    gate: Arc<dyn Gate>,
    op: Arc<Op>,
    retry: Retry,
}

impl RetryTarget {
    pub fn new(inner: Arc<dyn MirrorTarget>, gate: Arc<dyn Gate>, op: Arc<Op>, retry: Retry) -> RetryTarget {
        RetryTarget { inner, gate, op, retry }
    }

    fn attempt<T>(&self, what: &str, key: &str, timeout: Duration, call: impl Fn() -> Result<T>) -> Result<T> {
        let mut delay = self.retry.base;
        let mut tried = 1;
        loop {
            self.op.check()?;
            match self.gate.ensure(timeout).and_then(|()| call()) {
                Err(e) if tried < self.retry.attempts && is_transient(&e) => {
                    log::info!("mirror: {what} {key} failed ({e}); trying again in {}s ({tried} of {})", delay.as_secs(), self.retry.attempts);
                    self.pause(delay)?;
                    delay = (delay * 2).min(self.retry.max);
                    tried += 1;
                }
                other => return other,
            }
        }
    }

    fn pause(&self, wait: Duration) -> Result<()> {
        let end = Instant::now() + wait;
        loop {
            self.op.check()?;
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            std::thread::sleep(left.min(Duration::from_millis(250)));
        }
    }
}

impl MirrorTarget for RetryTarget {
    fn exists(&self, key: &str, timeout: Duration) -> Result<bool> {
        self.attempt("checking", key, timeout, || self.inner.exists(key, timeout))
    }

    fn get(&self, key: &str, timeout: Duration) -> Result<Option<Vec<u8>>> {
        self.attempt("reading", key, timeout, || self.inner.get(key, timeout))
    }

    fn put(&self, key: &str, bytes: &[u8], timeout: Duration) -> Result<()> {
        self.attempt("writing", key, timeout, || self.inner.put(key, bytes, timeout))
    }

    fn get_range(&self, key: &str, offset: u64, len: u64, timeout: Duration) -> Result<Option<Vec<u8>>> {
        self.attempt("reading", key, timeout, || self.inner.get_range(key, offset, len, timeout))
    }

    fn list(&self, prefix: &str, timeout: Duration) -> Result<Vec<String>> {
        self.attempt("listing", prefix, timeout, || self.inner.list(prefix, timeout))
    }

    fn delete(&self, key: &str, timeout: Duration) -> Result<()> {
        self.attempt("deleting", key, timeout, || self.inner.delete(key, timeout))
    }

    fn write_checks(&self) -> (u64, u64) {
        self.inner.write_checks()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mirror::lease::NoGate;
    use crate::mirror::target::MemoryTarget;
    use std::sync::atomic::{AtomicU32, Ordering};

    const QUICK: Retry = Retry { attempts: 4, base: Duration::from_millis(1), max: Duration::from_millis(2) };

    /// Answers each call with the next of `errors` (then succeeds) and counts calls.
    struct Scripted {
        errors: std::sync::Mutex<Vec<Error>>,
        calls: AtomicU32,
        inner: Arc<MemoryTarget>,
    }

    impl Scripted {
        fn new(errors: Vec<Error>) -> Arc<Scripted> {
            Arc::new(Scripted { errors: std::sync::Mutex::new(errors), calls: AtomicU32::new(0), inner: MemoryTarget::new() })
        }

        fn next(&self) -> Result<()> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            let mut errors = self.errors.lock().unwrap();
            if errors.is_empty() { Ok(()) } else { Err(errors.remove(0)) }
        }
    }

    impl MirrorTarget for Scripted {
        fn exists(&self, key: &str, timeout: Duration) -> Result<bool> {
            self.next()?;
            self.inner.exists(key, timeout)
        }

        fn get(&self, key: &str, timeout: Duration) -> Result<Option<Vec<u8>>> {
            self.next()?;
            self.inner.get(key, timeout)
        }

        fn put(&self, key: &str, bytes: &[u8], timeout: Duration) -> Result<()> {
            self.next()?;
            self.inner.put(key, bytes, timeout)
        }

        fn list(&self, prefix: &str, timeout: Duration) -> Result<Vec<String>> {
            self.next()?;
            self.inner.list(prefix, timeout)
        }
    }

    fn through(target: &Arc<Scripted>, retry: Retry) -> RetryTarget {
        RetryTarget::new(target.clone(), Arc::new(NoGate), Arc::new(Op::default()), retry)
    }

    fn dropped() -> Error {
        Error::Network("connection closed before message completed".into())
    }

    #[test]
    fn a_dropped_connection_is_tried_again_and_the_write_lands() {
        let target = Scripted::new(vec![dropped(), Error::Http { status: 503, message: "busy".into() }]);

        through(&target, QUICK).put("k", b"bytes", Duration::from_secs(1)).unwrap();

        assert_eq!(target.calls.load(Ordering::Relaxed), 3);
        assert_eq!(target.inner.read("k").unwrap(), b"bytes");
    }

    #[test]
    fn it_gives_up_after_the_attempts_and_says_what_the_store_said() {
        let target = Scripted::new((0..10).map(|_| dropped()).collect());

        let result = through(&target, QUICK).put("k", b"bytes", Duration::from_secs(1));

        assert!(matches!(result, Err(Error::Network(_))));
        assert_eq!(target.calls.load(Ordering::Relaxed), 4);
        assert!(target.inner.read("k").is_none());
    }

    #[test]
    fn refused_keys_and_missing_buckets_are_not_retried() {
        for status in [400, 401, 403, 404] {
            let target = Scripted::new(vec![Error::Http { status, message: String::new() }]);

            let result = through(&target, QUICK).exists("k", Duration::from_secs(1));

            assert!(matches!(result, Err(Error::Http { .. })), "{status}");
            assert_eq!(target.calls.load(Ordering::Relaxed), 1, "{status}");
        }
    }

    #[test]
    fn a_retry_asks_the_lease_again_and_stops_when_it_will_not_cover_the_request() {
        struct Runs(AtomicU32);
        impl Gate for Runs {
            fn ensure(&self, _need: Duration) -> Result<()> {
                if self.0.fetch_add(1, Ordering::Relaxed) < 2 { Ok(()) } else { Err(Error::Lease("too little left".into())) }
            }

            fn epoch(&self) -> u64 {
                0
            }
        }
        let target = Scripted::new((0..10).map(|_| dropped()).collect());
        let gate = Arc::new(Runs(AtomicU32::new(0)));
        let through = RetryTarget::new(target.clone(), gate.clone(), Arc::new(Op::default()), QUICK);

        let result = through.put("k", b"bytes", Duration::from_secs(1));

        assert!(matches!(result, Err(Error::Lease(_))));
        assert_eq!(target.calls.load(Ordering::Relaxed), 2, "the third attempt never started");
        assert_eq!(gate.0.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn stopping_ends_the_wait_between_tries() {
        let target = Scripted::new((0..10).map(|_| dropped()).collect());
        let op = Arc::new(Op::default());
        let slow = Retry { attempts: 5, base: Duration::from_secs(60), max: Duration::from_secs(60) };
        let through = RetryTarget::new(target.clone(), Arc::new(NoGate), op.clone(), slow);
        let canceller = op.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            canceller.cancel();
        });
        let started = Instant::now();

        let result = through.put("k", b"bytes", Duration::from_secs(1));

        assert!(matches!(result, Err(Error::Cancelled)));
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
