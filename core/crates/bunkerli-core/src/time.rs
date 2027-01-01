//! Clocks. `std::time::Instant` and `SystemTime` panic on `wasm32-unknown-unknown`, so there
//! they read the host's clock instead.

#[cfg(not(target_arch = "wasm32"))]
pub use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[cfg(target_arch = "wasm32")]
pub use web::{Instant, SystemTime, UNIX_EPOCH};

#[cfg(target_arch = "wasm32")]
mod web {
    use std::ops::{Add, Sub};
    use std::time::Duration;

    #[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
    pub struct Instant(f64);

    impl Instant {
        pub fn now() -> Instant {
            Instant(crate::web::now_ms())
        }

        pub fn elapsed(&self) -> Duration {
            Instant::now().duration_since(*self)
        }

        pub fn duration_since(&self, earlier: Instant) -> Duration {
            Duration::from_secs_f64(((self.0 - earlier.0) / 1000.0).max(0.0))
        }

        pub fn saturating_duration_since(&self, earlier: Instant) -> Duration {
            self.duration_since(earlier)
        }
    }

    impl Add<Duration> for Instant {
        type Output = Instant;
        fn add(self, rhs: Duration) -> Instant {
            Instant(self.0 + rhs.as_secs_f64() * 1000.0)
        }
    }

    impl Sub<Instant> for Instant {
        type Output = Duration;
        fn sub(self, rhs: Instant) -> Duration {
            self.duration_since(rhs)
        }
    }

    #[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
    pub struct SystemTime(f64);

    pub const UNIX_EPOCH: SystemTime = SystemTime(0.0);

    #[derive(Debug)]
    pub struct SystemTimeError;

    impl SystemTime {
        pub fn now() -> SystemTime {
            SystemTime(crate::web::epoch_ms())
        }

        pub fn duration_since(&self, earlier: SystemTime) -> Result<Duration, SystemTimeError> {
            if self.0 < earlier.0 {
                return Err(SystemTimeError);
            }
            Ok(Duration::from_secs_f64((self.0 - earlier.0) / 1000.0))
        }
    }
}
