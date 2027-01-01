//! Every rule for two versions of the vault that changed apart, in one place:
//! - [`rebase`]: this device's unpushed edits brought onto a newer confirmed head another device
//!   made. A file both changed keeps both versions ([`versions`]); otherwise the server's
//!   content stays and ours goes to a conflicted copy; our photo-record fields win.
//! - [`fork`]: two heads committed from one ancestor merged. A file both changed keeps both
//!   versions ([`versions`]); otherwise the later head stays and the other's content goes to a
//!   conflicted copy; the later head's photo-record fields win.
//! - [`naming`]: how either names a conflicted copy.
//! - [`record`]: the field-by-field photo-record merge both use.
//! - [`versions`]: one file with versions, the later edit shown, both use.

pub mod fork;
pub mod naming;
pub mod rebase;
pub mod record;
pub mod sidecar;
pub mod versions;
