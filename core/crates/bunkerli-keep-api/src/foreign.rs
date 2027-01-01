//! The traits the host app implements (Swift on Apple) and hands to the core. Uniffi generates
//! the glue that calls into a foreign implementation; it runs only from the host, so this file is
//! outside the coverage gate (features.md, "Rust core test coverage").

/// How far a call under a `WorkTicket` has got: bytes read so far, of how many (0 until known).
#[uniffi::export(with_foreign)]
pub trait TicketListener: Send + Sync {
    fn progress(&self, done: u64, total: u64);
}
