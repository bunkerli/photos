//! Writes the core's `log` records to stderr, which the app's run script shows. Bunkerli crates log
//! from `level` up; everything else (the HTTP stack) only from warnings up.

use std::io::Write;
use std::sync::Once;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use log::{Level, LevelFilter, Log, Metadata, Record};

static INSTALL: Once = Once::new();
static OWN_LEVEL: AtomicUsize = AtomicUsize::new(Level::Info as usize);

struct StderrLogger;

impl Log for StderrLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        let level = metadata.level() as usize;
        if metadata.target().starts_with("bunkerli") { level <= OWN_LEVEL.load(Ordering::Relaxed) } else { level <= Level::Warn as usize }
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() % 86_400_000).unwrap_or(0);
        let (h, m, s, ms) = (ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000);
        let _ = writeln!(std::io::stderr().lock(), "{h:02}:{m:02}:{s:02}.{ms:03} UTC {:<5} {}: {}", record.level(), record.target(), record.args());
    }

    fn flush(&self) {}
}

static LOGGER: StderrLogger = StderrLogger;

/// Sends log records to stderr from now on; `level` is the most detailed level of Bunkerli's own
/// records (1 error … 5 trace).
#[uniffi::export]
pub fn init_logging(level: u8) {
    OWN_LEVEL.store((level as usize).clamp(1, 5), Ordering::Relaxed);
    INSTALL.call_once(|| {
        let _ = log::set_logger(&LOGGER);
        log::set_max_level(LevelFilter::Trace);
    });
}
