//! A subscriber's throttle for change signals (ReactiveUI's `Sample`/`Throttle` with a trailing
//! value): the first change is passed on at once, then at most one per interval, and changes inside
//! an interval are passed on together when it ends, so the last one is never lost.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Throttle {
    every: Duration,
    state: Mutex<State>,
    target: Box<dyn Fn() + Send + Sync>,
}

#[derive(Default)]
struct State {
    last: Option<Instant>,
    pending: bool,
}

impl Throttle {
    pub fn new(every: Duration, target: impl Fn() + Send + Sync + 'static) -> Arc<Throttle> {
        Arc::new(Throttle { every, state: Mutex::new(State::default()), target: Box::new(target) })
    }

    /// Something changed.
    pub fn hit(self: &Arc<Self>) {
        let wait = {
            let mut s = self.state.lock().unwrap();
            if s.pending {
                return;
            }
            let now = Instant::now();
            match s.last {
                Some(last) if now < last + self.every => {
                    s.pending = true;
                    last + self.every - now
                }
                _ => {
                    s.last = Some(now);
                    Duration::ZERO
                }
            }
        };
        if wait.is_zero() {
            (self.target)();
            return;
        }
        let me = Arc::downgrade(self);
        bunkerli_core::blobs::runtime().spawn(async move {
            tokio::time::sleep(wait).await;
            let Some(me) = me.upgrade() else { return };
            {
                let mut s = me.state.lock().unwrap();
                s.pending = false;
                s.last = Some(Instant::now());
            }
            (me.target)();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn the_first_change_goes_at_once_and_a_burst_after_it_becomes_one_more() {
        let calls = Arc::new(AtomicUsize::new(0));
        let c = calls.clone();
        let t = Throttle::new(Duration::from_millis(100), move || {
            c.fetch_add(1, Ordering::SeqCst);
        });
        t.hit();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        for _ in 0..50 {
            t.hit();
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1, "a burst inside the interval waits for its end");
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(calls.load(Ordering::SeqCst), 2, "the burst is passed on once, at the end of the interval");
    }
}
