//! Deleting a vault's data from this device once its account is signed out. A marker under
//! `<root>/signed-out/` is written first and stays until the account signs in again, so a deletion
//! cut short, or a file written late by another process, is finished at the next launch.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use bunkerli_core::blobs::is_valid_vault_id;

use crate::session::offline_blob_dir;

/// Held while data is deleted, so a deletion still running never hits an account that has signed in
/// again meanwhile.
static DELETING: Mutex<()> = Mutex::new(());

fn markers(root: &Path) -> PathBuf {
    root.join("signed-out")
}

/// Marks the vault as signed out; its data may be deleted from now on.
pub fn mark(root: &Path, vault_id: &str) -> io::Result<()> {
    if !is_valid_vault_id(vault_id) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a vault id"));
    }
    std::fs::create_dir_all(markers(root))?;
    std::fs::write(markers(root).join(vault_id), b"")
}

/// Whether the vault was signed out on this device, by this process or another.
pub fn is_marked(root: &Path, vault_id: &str) -> bool {
    is_valid_vault_id(vault_id) && markers(root).join(vault_id).exists()
}

/// Moves `dir` out of the way before deleting it, so a file being written into it meanwhile does not
/// stop the deletion; where an open file prevents the move (Windows), deletes it in place.
pub(crate) fn delete_dir(root: &Path, dir: &Path) -> io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(markers(root))?;
    let trash = markers(root).join(format!("{}.trash", bunkerli_core::vault::random_id()));
    let dir = if std::fs::rename(dir, &trash).is_ok() { &trash } else { dir };
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Deletes everything this device holds of a vault, if it is still marked as signed out.
pub fn delete_data(root: &Path, vault_id: &str) -> io::Result<()> {
    let _deleting = DELETING.lock().unwrap();
    if is_marked(root, vault_id) { delete_marked(root, vault_id) } else { Ok(()) }
}

fn delete_marked(root: &Path, vault_id: &str) -> io::Result<()> {
    let offline = delete_dir(root, &offline_blob_dir(root, vault_id));
    delete_dir(root, &root.join("vaults").join(vault_id)).and(offline)
}

/// Deletes what is left of every vault signed out earlier (at launch).
pub fn delete_leftovers(root: &Path) {
    for entry in std::fs::read_dir(markers(root)).into_iter().flatten().flatten() {
        let deleted = if entry.path().is_dir() {
            std::fs::remove_dir_all(entry.path())
        } else {
            delete_data(root, &entry.file_name().to_string_lossy())
        };
        if let Err(e) = deleted {
            log::warn!("could not delete what is left of a signed-out vault: {e}");
        }
    }
}

/// The account signs in again: whatever is left of it goes first, so it starts clean.
pub fn clear(root: &Path, vault_id: &str) -> io::Result<()> {
    let _deleting = DELETING.lock().unwrap();
    if !is_marked(root, vault_id) {
        return Ok(());
    }
    delete_marked(root, vault_id)?;
    std::fs::remove_file(markers(root).join(vault_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Root(PathBuf);

    impl Root {
        fn new() -> Root {
            let root = Root(std::env::temp_dir().join(format!("bunkerli_signed_out_{}", bunkerli_core::vault::random_id())));
            for id in ["a", "b"] {
                root.fill(id);
            }
            root
        }

        fn fill(&self, id: &str) {
            for dir in [self.0.join("vaults").join(id).join("previews"), offline_blob_dir(&self.0, id)] {
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join("photo"), b"plain").unwrap();
            }
        }

        fn has(&self, id: &str) -> bool {
            self.0.join("vaults").join(id).exists() || offline_blob_dir(&self.0, id).exists()
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_a_signed_out_vault_is_deleted() {
        let root = Root::new();
        delete_data(&root.0, "a").unwrap();
        delete_leftovers(&root.0);
        assert!(root.has("a") && root.has("b"));
        mark(&root.0, "a").unwrap();
        delete_data(&root.0, "a").unwrap();
        assert!(!root.has("a") && root.has("b"));
    }

    #[test]
    fn files_written_late_go_at_the_next_launch_or_sign_in() {
        let root = Root::new();
        mark(&root.0, "a").unwrap();
        delete_leftovers(&root.0);
        assert!(!root.has("a"));
        root.fill("a");
        delete_leftovers(&root.0);
        assert!(!root.has("a") && root.has("b"));
        root.fill("a");
        clear(&root.0, "a").unwrap();
        assert!(!root.has("a") && !is_marked(&root.0, "a"));
        root.fill("a");
        delete_leftovers(&root.0);
        assert!(root.has("a"), "signed in again, so it is kept");
    }

    #[test]
    fn an_id_that_is_a_path_is_refused() {
        let root = Root::new();
        for id in ["", "..", "../vaults", "a/b"] {
            assert!(mark(&root.0, id).is_err(), "{id}");
            assert!(!is_marked(&root.0, id), "{id}");
        }
        assert!(root.has("a") && root.has("b"));
    }
}
