//! A process-wide switch for saving energy. The host (the app) turns it on while the device
//! is on battery; the parts of the core that fan work out over threads then use one thread
//! instead of several for background work and CPU-bound operations. Foreground file
//! downloads retain bounded concurrency so opening a photo stays responsive.
//! It changes how much runs at once, never what is done, so results are identical either way.

use std::sync::atomic::{AtomicBool, Ordering};

static CONSERVE: AtomicBool = AtomicBool::new(false);

pub fn set_conserve(on: bool) {
    CONSERVE.store(on, Ordering::Relaxed);
}

pub fn conserving() -> bool {
    CONSERVE.load(Ordering::Relaxed)
}

/// How many things to run at once: [normal], or 1 while conserving.
pub fn parallelism(normal: usize) -> usize {
    if conserving() { 1 } else { normal.max(1) }
}
