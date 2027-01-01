//! Forwards the core's `log` records to the host, posted as `[level, message]` to the Dart port
//! it registers ([crate::ffi::bunkerli_set_log_port]; see [crate::dart_port]). Registering again
//! replaces the port, so an isolate started afresh (a hot restart) takes over. Records from this
//! crate go through from `level` up; everything else (the HTTP stack) only from warnings up.

use std::sync::Once;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};

use log::{Level, LevelFilter, Log, Metadata, Record};

static PORT: AtomicI64 = AtomicI64::new(0);
static INSTALL: Once = Once::new();
static OWN_LEVEL: AtomicUsize = AtomicUsize::new(Level::Info as usize);

struct HostLogger;

impl HostLogger {
    fn own_level() -> usize {
        OWN_LEVEL.load(Ordering::Relaxed)
    }
}

impl Log for HostLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        let level = metadata.level() as usize;
        if metadata.target().starts_with("bunkerli_core") { level <= Self::own_level() } else { level <= Level::Warn as usize }
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let port = PORT.load(Ordering::Acquire);
        if port == 0 {
            return;
        }
        crate::dart_port::post(port, record.level() as i64, &format_record(record));
    }

    fn flush(&self) {}
}

static LOGGER: HostLogger = HostLogger;

/// Sends records to `port` from now on, in place of any port before; `level` is the most
/// detailed level of this crate's own records to send (1 error … 5 trace).
pub fn install(port: i64, level: usize) {
    OWN_LEVEL.store(level.clamp(1, 5), Ordering::Relaxed);
    PORT.store(port, Ordering::Release);
    INSTALL.call_once(|| {
        let _ = log::set_logger(&LOGGER);
        log::set_max_level(LevelFilter::Trace);
    });
}

fn format_record(record: &Record) -> String {
    let context = crate::network::current();
    let tag = context.log_tag().map(|tag| format!("{tag} ")).unwrap_or_default();
    format!("{tag}{}: {}", record.target(), record.args())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::{self, Context, Priority};

    fn message() -> String {
        format_record(&Record::builder().target("bunkerli_core::blobs")
            .args(format_args!("downloading")).level(Level::Info).build())
    }

    #[test]
    fn tags_follow_workers_and_restore_after_nested_scopes_and_failure() {
        let tag = "catchup:old....new";
        let context = Context::new(Priority::Low).with_log_tag(Some(tag));
        let plain = "bunkerli_core::blobs: downloading";
        assert_eq!(message(), plain);
        {
            let _scope = network::enter(context.clone());
            assert_eq!(message(), format!("{tag} {plain}"));
            std::thread::scope(|s| {
                s.spawn(|| {
                    let _scope = network::enter(context.clone());
                    assert_eq!(message(), format!("{tag} {plain}"));
                }).join().unwrap();
                s.spawn(|| assert_eq!(message(), plain)).join().unwrap();
            });
            let failure = std::panic::catch_unwind(|| {
                let _scope = network::enter(Context::new(Priority::High));
                assert_eq!(message(), plain);
                panic!("failed download");
            });
            assert!(failure.is_err());
            assert_eq!(message(), format!("{tag} {plain}"));
        }
        assert_eq!(message(), plain);
        // Priority keys may be shared, but a tag belongs only to this scope.
        let tagged = network::context(Some("logging-test"), Priority::Low).with_log_tag(Some(tag));
        let other = network::context(Some("logging-test"), Priority::High);
        assert_eq!(tagged.log_tag(), Some(tag));
        assert_eq!(other.log_tag(), None);
    }

    #[test]
    fn async_tags_are_isolated_and_dropped_with_cancelled_work() {
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        runtime.block_on(async {
            let context = Context::new(Priority::Low).with_log_tag(Some("catchup:a....b"));
            let tagged = network::scope(context.clone(), async {
                tokio::task::yield_now().await;
                assert!(message().starts_with("catchup:a....b "));
                network::scope(Context::new(Priority::Low), async {
                    assert_eq!(message(), "bunkerli_core::blobs: downloading");
                }).await;
                assert!(message().starts_with("catchup:a....b "));
            });
            let unrelated = async {
                tokio::task::yield_now().await;
                assert_eq!(message(), "bunkerli_core::blobs: downloading");
            };
            futures_util::future::join(tagged, unrelated).await;
            let task = tokio::spawn(network::scope(context, async {
                assert!(message().starts_with("catchup:a....b "));
                std::future::pending::<()>().await;
            }));
            tokio::task::yield_now().await;
            task.abort();
            assert!(task.await.unwrap_err().is_cancelled());
            assert_eq!(message(), "bunkerli_core::blobs: downloading");
        });
    }
}
