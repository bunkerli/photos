//! Mirrors opened with a recovery phrase instead of an account. Each keeps what it reads in a
//! folder of its own, `<root>/opened-mirrors/<Photos|Files>/<random id>/`, deleted when it is
//! closed; one the app had no time to close goes at the next launch.

use std::path::{Path, PathBuf};

use crate::session::VaultSession;

fn folder(root: &Path) -> PathBuf {
    root.join("opened-mirrors")
}

/// A new folder for a mirror whose `scope` is about to be opened.
pub fn new_dir(root: &Path, scope: &str) -> PathBuf {
    folder(root).join(scope).join(bunkerli_core::vault::random_id())
}

/// The folder of the opened mirror `session` belongs to, none for any other vault.
pub fn dir_of(session: &VaultSession) -> Option<PathBuf> {
    let base = folder(&session.root);
    let mut parts = session.dir.strip_prefix(&base).ok()?.components();
    Some(base.join(parts.next()?).join(parts.next()?))
}

pub fn delete(root: &Path, dir: &Path) {
    if let Err(e) = crate::signed_out::delete_dir(root, dir) {
        log::warn!("could not delete what an opened mirror kept: {e}");
    }
}

/// Deletes what every mirror of `scope` opened before kept (at launch, before one is opened).
pub fn delete_all(root: &Path, scope: &str) {
    for entry in std::fs::read_dir(folder(root).join(scope)).into_iter().flatten().flatten() {
        delete(root, &entry.path());
    }
}
