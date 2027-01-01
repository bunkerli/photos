//! One file's versions and bringing one back (`fileHistory`, `restoreFileVersion` in
//! `version_history.dart`).

use bunkerli_client::CommitRecord;
use bunkerli_core::blobs::runtime;
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_core::vault::TreeChange;
use bunkerli_crypto::{Error, Result};
use serde_json::json;

use bunkerli_app::history::changes_for;
use bunkerli_app::jobs::CancelToken;
use bunkerli_app::kinds::{SetFile, Step, generic};
use bunkerli_app::session::VaultSession;
use bunkerli_app::vault::VaultApp;

const PAGE: u64 = 30;
const MAX_PAGES: usize = 20;

/// One entry in a file's history: the commit that changed it and what the change was. `size` is
/// None for a removal, or when the version's manifest could not be read.
pub struct FileVersion {
    pub commit: CommitRecord,
    pub change: TreeChange,
    pub size: Option<u64>,
}

fn check(cancel: Option<&CancelToken>) -> Result<()> {
    if cancel.is_some_and(CancelToken::is_cancelled) { Err(Error::Cancelled) } else { Ok(()) }
}

/// Every version `path` (a vault path inside `app_root`) has had, newest first: the commit log is
/// walked (at most 20 pages of 30) and each commit diffed against its parent, keeping the changes
/// to this exact path.
pub fn file_history(session: &VaultSession, app_root: &[String], path: &[String], cancel: Option<&CancelToken>) -> Result<Vec<FileVersion>> {
    let target = path.join("/");
    let engine = session.engine();
    let mut versions = Vec::new();
    let mut cursor = Some(0u64);
    let mut pages = 0;
    while let Some(at) = cursor.filter(|_| pages < MAX_PAGES) {
        check(cancel)?;
        let page = runtime().block_on(session.client.history(&session.vault_id, at, PAGE)).map_err(Error::from)?;
        for commit in page.commits {
            check(cancel)?;
            for change in changes_for(session, app_root, &commit, false)? {
                if change.path != target {
                    continue;
                }
                let size = match change.new.as_ref() {
                    Some(entry) => {
                        check(cancel)?;
                        engine.read_manifest(&entry.hash).ok().map(|m| m.size)
                    }
                    None => None,
                };
                versions.push(FileVersion { commit: commit.clone(), change, size });
            }
        }
        cursor = page.next_cursor;
        pages += 1;
    }
    log::info!("{} version(s) found for {target} across {pages} history page(s)", versions.len());
    Ok(versions)
}

/// Restores `path` to the content it had at `hash`, leaving every other file untouched: one
/// targeted patch and one commit.
pub fn restore_file_version(app: &VaultApp, path: &[String], hash: &str, size: Option<u64>, id: Option<String>, modified: Option<u64>, created: Option<u64>) -> Result<()> {
    log::info!("restoring {} to version {hash}", path.join("/"));
    let entry: TreeEntry = serde_json::from_value(json!({
        "name": path.last().cloned().unwrap_or_default(), "hash": hash, "type": EntryKind::File, "size": size, "id": id, "modified": modified, "created": created,
    }))?;
    let file = SetFile { path: path.to_vec(), entry: serde_json::to_value(&entry)? };
    app.queue.start(&generic("restore_version", vec![Step::SetFiles { files: vec![file] }, Step::Push {}]), None)?;
    Ok(())
}

/// [restore_file_version] for a version listed by [file_history], as the file history screen
/// restores it.
pub fn restore(app: &VaultApp, path: &[String], version: &FileVersion) -> Result<()> {
    let entry = version.change.new.as_ref().ok_or_else(|| Error::Format("a removal has no content to restore".into()))?;
    restore_file_version(app, path, &entry.hash, version.size, None, entry.modified, entry.created)
}
