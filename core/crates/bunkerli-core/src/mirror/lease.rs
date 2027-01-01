//! The lease that keeps devices from catching the mirror up at the same time.
//!
//! It is advisory (see the module docs of [crate::mirror]), so the rule that matters is a
//! simple one that never needs undoing: **no request that writes starts unless the lease will
//! outlast its timeout** ([Lease::ensure]). A request then either finishes or times out while
//! the lease is still ours, so nothing is in flight when it lapses, and losing it mid-upload
//! cannot happen.
//!
//! Time is measured from when a renewal was *sent* (the server counts from when it arrived, which
//! is later), on a clock that keeps counting while the device sleeps ([SystemClock]), and only as
//! durations: the server never sends an absolute time and device clocks are not trusted.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use crate::error::{Error, Result};

/// How long before the end of the lease a request may still start: never closer than this.
pub const SLACK: Duration = Duration::from_secs(5);
/// How often a held lease is renewed, whatever else is going on.
pub const HEARTBEAT: Duration = Duration::from_secs(60);
/// The time allowed to a small request (a `HEAD`, a listing, a control object).
pub const SMALL_TIMEOUT: Duration = Duration::from_secs(15);

/// The time a write of `bytes` is given: at least 30 s, enough for a slow link (20 kB/s), and at
/// most 4 minutes so it always fits in the lease.
pub fn put_timeout(bytes: usize) -> Duration {
    Duration::from_secs((bytes as u64 / 20_000).clamp(30, 240))
}

/// Time as a duration since some fixed start, never going backwards.
pub trait Clock: Send + Sync {
    fn now(&self) -> Duration;
}

/// Counts real elapsed time including sleep. `std::time::Instant` stops while an Apple device
/// sleeps and the wall clock can be set, so each step takes the larger of the two deltas: a
/// sleep shows in the wall clock, a clock set backwards shows in neither, and a clock set forward
/// only makes the lease look shorter than it is, which is the safe way to be wrong.
pub struct SystemClock {
    last: Mutex<(Instant, SystemTime, Duration)>,
}

impl SystemClock {
    pub fn new() -> SystemClock {
        SystemClock { last: Mutex::new((Instant::now(), SystemTime::now(), Duration::ZERO)) }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        let mut last = self.last.lock().unwrap();
        let (instant, wall) = (Instant::now(), SystemTime::now());
        let by_instant = instant.saturating_duration_since(last.0);
        let by_wall = wall.duration_since(last.1).unwrap_or(Duration::ZERO);
        last.2 += by_instant.max(by_wall);
        last.0 = instant;
        last.1 = wall;
        last.2
    }
}

/// A clock moved by hand, for tests of things that depend on how much of a lease is left.
pub struct ManualClock(std::sync::atomic::AtomicU64);

impl ManualClock {
    pub fn new() -> Arc<ManualClock> {
        Arc::new(ManualClock(std::sync::atomic::AtomicU64::new(1_000)))
    }

    pub fn advance(&self, by: Duration) {
        self.0.fetch_add(by.as_millis() as u64, Ordering::Relaxed);
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Duration {
        Duration::from_millis(self.0.load(Ordering::Relaxed))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grant {
    pub epoch: u64,
    pub ttl: Duration,
}

pub enum Acquired {
    Granted(Grant),
    /// Another device holds it; ask again after this.
    Held { retry_after: Duration },
}

pub enum Renewal {
    Renewed(Grant),
    /// Somebody else holds the lease now (or the epoch is stale).
    Lost,
}

/// The server's side of the lease. An `Err` is a request that did not get an answer.
pub trait Coordinator: Send + Sync {
    fn acquire(&self, holder: &str) -> Result<Acquired>;
    fn renew(&self, holder: &str, epoch: u64) -> Result<Renewal>;
    fn release(&self, holder: &str, epoch: u64) -> Result<()>;
}

/// What the copying asks before it starts a write.
pub trait Gate: Send + Sync {
    /// Ok when a request allowed `need` can start and finish under the lease.
    fn ensure(&self, need: Duration) -> Result<()>;
    fn epoch(&self) -> u64;
}

/// For a run with no coordination (tests, or a mirror only this device writes).
pub struct NoGate;

impl Gate for NoGate {
    fn ensure(&self, _need: Duration) -> Result<()> {
        Ok(())
    }

    fn epoch(&self) -> u64 {
        0
    }
}

struct State {
    epoch: u64,
    /// When the lease ends, by our conservative reckoning, on [Lease::clock].
    expires_at: Duration,
    lost: bool,
    released: bool,
}

pub struct Lease {
    coordinator: Arc<dyn Coordinator>,
    clock: Arc<dyn Clock>,
    holder: String,
    state: Mutex<State>,
    /// One renewal at a time, whoever asks (the heartbeat or a write that found too little left).
    renewing: Mutex<()>,
    stop: Arc<AtomicBool>,
}

impl Lease {
    /// Takes the lease, or says how long to wait.
    pub fn acquire(
        coordinator: Arc<dyn Coordinator>,
        clock: Arc<dyn Clock>,
        holder: &str,
    ) -> Result<std::result::Result<Arc<Lease>, Duration>> {
        let sent = clock.now();
        match coordinator.acquire(holder)? {
            Acquired::Held { retry_after } => Ok(Err(retry_after)),
            Acquired::Granted(grant) => Ok(Ok(Arc::new(Lease {
                coordinator,
                clock,
                holder: holder.to_string(),
                state: Mutex::new(State { epoch: grant.epoch, expires_at: sent + grant.ttl, lost: false, released: false }),
                renewing: Mutex::new(()),
                stop: Arc::new(AtomicBool::new(false)),
            }))),
        }
    }

    /// How much of the lease is left: nothing once it is known to be lost.
    pub fn remaining(&self) -> Duration {
        let state = self.state.lock().unwrap();
        if state.lost || state.released {
            return Duration::ZERO;
        }
        state.expires_at.saturating_sub(self.clock.now())
    }

    pub fn is_lost(&self) -> bool {
        self.state.lock().unwrap().lost
    }

    /// Asks for more time now. Only a definite refusal marks the lease lost; a request that got
    /// no answer leaves it as it was, to run down.
    pub fn renew_now(&self) -> Result<()> {
        let _one_at_a_time = self.renewing.lock().unwrap();
        let (epoch, released) = {
            let state = self.state.lock().unwrap();
            if state.lost {
                return Err(Error::Lease("the lease was taken by another device".into()));
            }
            (state.epoch, state.released)
        };
        if released {
            return Err(Error::Lease("the lease was given up".into()));
        }
        let sent = self.clock.now();
        match self.coordinator.renew(&self.holder, epoch)? {
            Renewal::Renewed(grant) => {
                let mut state = self.state.lock().unwrap();
                state.expires_at = state.expires_at.max(sent + grant.ttl);
                Ok(())
            }
            Renewal::Lost => {
                self.state.lock().unwrap().lost = true;
                Err(Error::Lease("the lease was taken by another device".into()))
            }
        }
    }

    /// Renews every [HEARTBEAT] on a thread of its own until the lease is released, lost, or
    /// dropped, so a long transfer never starves the renewal.
    pub fn start_heartbeat(self: &Arc<Self>) {
        let lease = Arc::downgrade(self);
        let stop = self.stop.clone();
        let clock = self.clock.clone();
        std::thread::spawn(move || {
            let mut last = clock.now();
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(250));
                if clock.now().saturating_sub(last) < HEARTBEAT {
                    continue;
                }
                last = clock.now();
                let Some(lease) = lease.upgrade() else { return };
                if let Err(Error::Lease(_)) = lease.renew_now() {
                    return;
                }
            }
        });
    }

    /// Gives the lease up so another device need not wait for it to run out. Best effort.
    pub fn release(&self) {
        self.stop.store(true, Ordering::Relaxed);
        let (epoch, was_ours) = {
            let mut state = self.state.lock().unwrap();
            let ours = !state.lost && !state.released;
            state.released = true;
            (state.epoch, ours)
        };
        if was_ours {
            if let Err(e) = self.coordinator.release(&self.holder, epoch) {
                log::info!("mirror lease not released ({e}); it runs out by itself");
            }
        }
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Gate for Lease {
    fn ensure(&self, need: Duration) -> Result<()> {
        let needed = need + SLACK;
        if self.remaining() > needed {
            return Ok(());
        }
        self.renew_now()?;
        let left = self.remaining();
        if left > needed {
            Ok(())
        } else {
            Err(Error::Lease(format!("only {}s of the lease is left and a request may take {}s", left.as_secs(), need.as_secs())))
        }
    }

    fn epoch(&self) -> u64 {
        self.state.lock().unwrap().epoch
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    const TTL: Duration = Duration::from_secs(300);

    /// A coordinator that answers as told and takes time (on the manual clock) to do it.
    struct Script {
        clock: Arc<ManualClock>,
        latency: Duration,
        holder_changed: AtomicBool,
        unreachable: AtomicBool,
        renewals: AtomicUsize,
        released: AtomicBool,
    }

    impl Script {
        fn new(clock: &Arc<ManualClock>) -> Arc<Script> {
            Arc::new(Script {
                clock: clock.clone(),
                latency: Duration::ZERO,
                holder_changed: AtomicBool::new(false),
                unreachable: AtomicBool::new(false),
                renewals: AtomicUsize::new(0),
                released: AtomicBool::new(false),
            })
        }
    }

    impl Coordinator for Script {
        fn acquire(&self, _holder: &str) -> Result<Acquired> {
            Ok(Acquired::Granted(Grant { epoch: 1, ttl: TTL }))
        }

        fn renew(&self, _holder: &str, epoch: u64) -> Result<Renewal> {
            self.clock.advance(self.latency);
            if self.unreachable.load(Ordering::Relaxed) {
                return Err(Error::Network("no route".into()));
            }
            self.renewals.fetch_add(1, Ordering::Relaxed);
            Ok(if self.holder_changed.load(Ordering::Relaxed) { Renewal::Lost } else { Renewal::Renewed(Grant { epoch, ttl: TTL }) })
        }

        fn release(&self, _holder: &str, _epoch: u64) -> Result<()> {
            self.released.store(true, Ordering::Relaxed);
            Ok(())
        }
    }

    fn held(clock: &Arc<ManualClock>, script: &Arc<Script>) -> Arc<Lease> {
        Lease::acquire(script.clone(), clock.clone(), "phone").unwrap().ok().unwrap()
    }

    #[test]
    fn a_request_starts_only_if_the_lease_outlasts_its_timeout() {
        let clock = ManualClock::new();
        let script = Script::new(&clock);
        script.unreachable.store(true, Ordering::Relaxed);
        let lease = held(&clock, &script);

        clock.advance(Duration::from_secs(60));
        assert!(lease.ensure(Duration::from_secs(120)).is_ok(), "240 s left, 125 needed");

        clock.advance(Duration::from_secs(120));
        assert!(matches!(lease.ensure(Duration::from_secs(120)), Err(Error::Network(_))), "120 s left, 125 needed, renewal unreachable");
        assert!(lease.ensure(Duration::from_secs(90)).is_ok(), "120 s left, 95 needed");
    }

    #[test]
    fn a_write_that_finds_too_little_left_renews_first_and_then_goes_ahead() {
        let clock = ManualClock::new();
        let script = Script::new(&clock);
        let lease = held(&clock, &script);

        clock.advance(Duration::from_secs(250));
        lease.ensure(Duration::from_secs(120)).unwrap();

        assert_eq!(script.renewals.load(Ordering::Relaxed), 1);
        assert!(lease.remaining() > Duration::from_secs(290));
    }

    #[test]
    fn the_lease_counts_from_when_the_renewal_was_sent_not_when_it_was_answered() {
        let clock = ManualClock::new();
        let mut slow = Script::new(&clock);
        Arc::get_mut(&mut slow).unwrap().latency = Duration::from_secs(10);
        let lease = held(&clock, &slow);

        clock.advance(Duration::from_secs(100));
        lease.renew_now().unwrap();

        assert_eq!(lease.remaining(), TTL - Duration::from_secs(10));
    }

    #[test]
    fn a_refused_renewal_is_a_lost_lease_and_stays_lost() {
        let clock = ManualClock::new();
        let script = Script::new(&clock);
        let lease = held(&clock, &script);
        script.holder_changed.store(true, Ordering::Relaxed);

        assert!(matches!(lease.renew_now(), Err(Error::Lease(_))));
        script.holder_changed.store(false, Ordering::Relaxed);

        assert!(lease.is_lost());
        assert_eq!(lease.remaining(), Duration::ZERO);
        assert!(matches!(lease.ensure(Duration::from_secs(1)), Err(Error::Lease(_))));
    }

    #[test]
    fn a_renewal_with_no_answer_does_not_lose_the_lease_it_lets_it_run_down() {
        let clock = ManualClock::new();
        let script = Script::new(&clock);
        let lease = held(&clock, &script);
        script.unreachable.store(true, Ordering::Relaxed);

        assert!(matches!(lease.renew_now(), Err(Error::Network(_))));

        assert!(!lease.is_lost());
        assert_eq!(lease.remaining(), TTL);
    }

    #[test]
    fn a_device_that_slept_through_the_lease_finds_it_gone() {
        let clock = ManualClock::new();
        let script = Script::new(&clock);
        script.holder_changed.store(true, Ordering::Relaxed);
        let lease = held(&clock, &script);

        clock.advance(Duration::from_secs(3600));

        assert_eq!(lease.remaining(), Duration::ZERO);
        assert!(matches!(lease.ensure(Duration::from_secs(30)), Err(Error::Lease(_))));
    }

    #[test]
    fn release_tells_the_server_once_and_only_if_the_lease_was_ours() {
        let clock = ManualClock::new();
        let script = Script::new(&clock);
        let lease = held(&clock, &script);
        lease.release();
        assert!(script.released.load(Ordering::Relaxed));

        let clock = ManualClock::new();
        let script = Script::new(&clock);
        let lease = held(&clock, &script);
        script.holder_changed.store(true, Ordering::Relaxed);
        let _ = lease.renew_now();
        lease.release();
        assert!(!script.released.load(Ordering::Relaxed));
    }

    #[test]
    fn write_timeouts_scale_with_size_and_always_fit_in_the_lease() {
        assert_eq!(put_timeout(10), Duration::from_secs(30));
        assert_eq!(put_timeout(2_000_000), Duration::from_secs(100));
        assert_eq!(put_timeout(4 << 20), Duration::from_secs(209));
        assert_eq!(put_timeout(100 << 20), Duration::from_secs(240));
        assert!(put_timeout(usize::MAX / 2) + SLACK < TTL);
    }

    #[test]
    fn the_system_clock_only_moves_forward() {
        let clock = SystemClock::new();
        let a = clock.now();
        std::thread::sleep(Duration::from_millis(20));
        let b = clock.now();
        assert!(b >= a + Duration::from_millis(15));
    }
}
