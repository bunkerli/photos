//! History, comparing versions and restoring them, over the vault's commit log.

use std::sync::Arc;

use bunkerli_app::history::{self, HistoryIndex};
use bunkerli_client::CommitRecord;
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_core::vault::{Op, TreeChange};
use bunkerli_app::vault::futures_block;
use std::collections::HashSet;
use bunkerli_app::history_events::{HistoryEvent, clock, day_label, describe, describe_event, kind_name, shown, summarize};
use bunkerli_app::layout::{HIDDEN_LIBRARY, LIBRARIES_FOLDER, PHOTOS_FOLDER, in_hidden_library};

use crate::{ApiError, VaultCore};

#[derive(Clone, Debug, uniffi::Record)]
pub struct CommitInfo {
    pub ts: String,
    pub root_hash: String,
    pub parent_hash: Option<String>,
    pub seq: u64,
    pub changes: u64,
    /// What the version did ("Moved 4 photos to Hidden"); empty when the history doesn't know.
    pub title: String,
    /// What its first event is (`added`, `moved`, `imported`, … as stored); empty without events.
    pub kind: String,
    /// Content hashes of up to 4 of its items' thumbnails (Photos).
    pub thumbnails: Vec<String>,
    /// How many items its events cover, for "+N" beside the thumbnails.
    pub items: u64,
    /// Why it was made, still sealed; given back to `commit_events`.
    pub note: Option<String>,
    /// The day heading it goes under ("Today", "Sep 18") and its time ("3:42 PM"), local.
    pub day: String,
    pub time: String,
}

/// One thing a version did and the changes that make it up (`commit_events`).
#[derive(Clone, Debug, uniffi::Record)]
pub struct EventGroupInfo {
    pub kind: String,
    pub title: String,
    /// The folder (or library) its items came from and went to, when they shared one.
    pub from: Option<String>,
    pub to: Option<String>,
    pub changes: Vec<VersionChangeInfo>,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct HistoryPageInfo {
    pub commits: Vec<CommitInfo>,
    pub next_cursor: Option<String>,
    pub covered: u64,
    pub total: u64,
    pub head_root: Option<String>,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct IndexProgress {
    pub done: u64,
    pub total: u64,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct VersionEntryInfo {
    pub name: String,
    pub is_dir: bool,
    pub size: Option<i64>,
    pub hash: String,
    /// Deleted for good since (a tombstone): it can't be opened or downloaded.
    pub purged: bool,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct VersionChangeInfo {
    pub path: String,
    pub shown_path: String,
    pub kind: String,
    pub old: Option<VersionEntryInfo>,
    pub new: Option<VersionEntryInfo>,
    pub thumbnail: Option<String>,
}

fn entry_info(e: &TreeEntry, purged: &bunkerli_app::purge::PurgedSet) -> VersionEntryInfo {
    VersionEntryInfo { name: e.name.clone(), is_dir: e.kind == EntryKind::Dir, size: e.size.map(|s| s as i64), hash: e.hash.clone(), purged: purged.is_tombstone(e) }
}

fn change_info(c: &TreeChange, thumbs: &std::collections::HashMap<String, String>, root: &[String], purged: &bunkerli_app::purge::PurgedSet) -> VersionChangeInfo {
    let parts: Vec<String> = c.path.split('/').map(String::from).collect();
    VersionChangeInfo {
        path: c.path.clone(),
        shown_path: history::display_path(&parts, root),
        kind: history::change_kind_name(c.kind).into(),
        old: c.old.as_ref().map(|e| entry_info(e, purged)),
        new: c.new.as_ref().map(|e| entry_info(e, purged)),
        thumbnail: thumbs.get(&c.path).cloned(),
    }
}

fn failed(e: bunkerli_crypto::Error) -> ApiError {
    ApiError::from(e)
}

fn commit_info(commit: &CommitRecord, changes: u64, events: &[HistoryEvent], root: &[String]) -> CommitInfo {
    CommitInfo {
        ts: commit.ts.clone(),
        root_hash: commit.root_hash.clone(),
        parent_hash: commit.parents.first().cloned(),
        seq: commit.seq,
        changes,
        title: describe(events, root),
        kind: events.first().map(|e| kind_name(e.k)).unwrap_or_default(),
        thumbnails: events.iter().flat_map(|e| e.t.iter().cloned()).take(4).collect(),
        items: events.iter().map(|e| e.n).sum(),
        note: commit.note.clone(),
        day: day_label(&commit.ts),
        time: clock(&commit.ts),
    }
}

fn folder_label(folder: &Option<Vec<String>>, root: &[String]) -> Option<String> {
    let folder = folder.as_ref()?;
    Some(match folder.as_slice() {
        [] => root.last().cloned().unwrap_or_default(),
        [libraries, name] if root == [PHOTOS_FOLDER] && libraries == LIBRARIES_FOLDER => name.clone(),
        _ => folder.join("/"),
    })
}

fn path_of(c: &TreeChange) -> Vec<String> {
    c.path.split('/').map(String::from).collect()
}

/// Leaves out what is in the Hidden library, and the other side of a move into or out of it.
fn without_hidden(changes: Vec<TreeChange>) -> Vec<TreeChange> {
    let id_of = |c: &TreeChange| c.new.as_ref().or(c.old.as_ref()).and_then(|e| e.id.clone());
    let ids: HashSet<String> = changes.iter().filter(|c| in_hidden_library(&path_of(c))).filter_map(id_of).collect();
    changes.into_iter().filter(|c| !in_hidden_library(&path_of(c)) && !id_of(c).is_some_and(|id| ids.contains(&id))).collect()
}

impl VaultCore {
    fn history_index(&self) -> &Arc<HistoryIndex> {
        self.history.get_or_init(|| HistoryIndex::reporting(self.vault_app().session.clone(), self.app_root(), Some(self.vault_app().activities.clone())))
    }
}

#[uniffi::export]
impl VaultCore {
    /// Brings the history index up to date with the commit log (slow the first time).
    pub async fn history_catch_up(self: Arc<Self>) -> bool {
        crate::blocking(move || {
            self.history_index().catch_up(&|| true)
        })
        .await
    }

    /// Newest first, `limit` at a time after `cursor` (None for the first page), from the index as
    /// this device last saw it, without asking the server (`history_catch_up` brings it up to
    /// date). Without `include_hidden`, what happened in the Hidden library is left out of each
    /// title, and a version that only touched Hidden is left out (so a page can be shorter than
    /// `limit`).
    pub async fn history_page(self: Arc<Self>, cursor: Option<String>, limit: u32, include_hidden: bool) -> Result<HistoryPageInfo, ApiError> {
        crate::blocking(move || {
            let index = self.history_index();
            let page = index.page(cursor.as_deref(), limit as usize).map_err(failed)?;
            let cov = index.coverage().unwrap_or_default();
            let root = self.app_root();
            // The newest version the history lists is the current one: what came after it changed
            // nothing the app shows.
            let newest = match &cursor {
                None => page.entries.first().map(|e| e.commit.root_hash.clone()),
                Some(_) => index.page(None, 1).ok().and_then(|p| p.entries.first().map(|e| e.commit.root_hash.clone())),
            };
            let commits = page
                .entries
                .iter()
                .filter_map(|e| {
                    let shown: Vec<_> = e.events.iter().filter(|ev| include_hidden || !ev.h).cloned().collect();
                    if shown.is_empty() && !e.events.is_empty() {
                        return None;
                    }
                    Some(commit_info(&e.commit, e.changes, &shown, &root))
                })
                .collect();
            Ok(HistoryPageInfo {
                commits,
                next_cursor: page.next_cursor,
                covered: cov.covered,
                total: cov.total,
                head_root: newest,
            })
        })
        .await
    }

    /// What a commit changed inside the app's folder, with each change's thumbnail where the
    /// version has one (`hidden` keeps the files the apps generate, then drops them from the list).
    /// Without `include_hidden`, the Hidden library's changes are left out.
    pub fn commit_changes(&self, root_hash: String, parent_hash: Option<String>, include_hidden: bool) -> Result<Vec<VersionChangeInfo>, ApiError> {
        let session = &self.vault_app().session;
        let mut all = history::compare_versions(session, &self.app_root(), parent_hash.as_deref(), &root_hash, true).map_err(failed)?;
        if !include_hidden {
            all = without_hidden(all);
        }
        let thumbs = history::version_thumbnails(session, &all, parent_hash.as_deref(), &root_hash);
        Ok(all
            .iter()
            .filter(|c| !bunkerli_core::system_items::is_hidden_path(&c.path.split('/').map(String::from).collect::<Vec<_>>()))
            .map(|c| change_info(c, &thumbs, &self.app_root(), &self.vault_app().purger.purged))
            .collect())
    }

    /// What a version did, event by event, each with its changes (and their thumbnails); `note` is
    /// the version's `CommitInfo.note`. Without `include_hidden`, the Hidden library is left out.
    pub async fn commit_events(self: Arc<Self>, root_hash: String, parent_hash: Option<String>, note: Option<String>, include_hidden: bool) -> Result<Vec<EventGroupInfo>, ApiError> {
        crate::blocking(move || {
            let session = &self.vault_app().session;
            let root = self.app_root();
            let all = history::compare_versions(session, &root, parent_hash.as_deref(), &root_hash, true).map_err(failed)?;
            let thumbs = history::version_thumbnails(session, &all, parent_hash.as_deref(), &root_hash);
            let mut visible: Vec<TreeChange> = all.into_iter().filter(|c| !bunkerli_core::system_items::is_hidden_path(&path_of(c))).collect();
            if !include_hidden {
                visible = without_hidden(visible);
            }
            let note = note.and_then(|n| history::open_note(session, &n, 0));
            let purged = &self.vault_app().purger.purged;
            Ok(shown(&summarize(&visible, &root, note.as_ref()))
                .iter()
                .map(|e| {
                    let moved = matches!(kind_name(e.k).as_str(), "moved" | "renamed");
                    let changes = e
                        .members
                        .iter()
                        .map(|&i| {
                            let mut info = change_info(&visible[i], &thumbs, &root, purged);
                            if moved {
                                info.kind = kind_name(e.k);
                            }
                            info
                        })
                        .collect();
                    EventGroupInfo { kind: kind_name(e.k), title: describe_event(e, &root), from: folder_label(&e.from, &root), to: folder_label(&e.to, &root), changes }
                })
                .collect())
        })
        .await
    }

    /// Every difference between two versions, sorted by path.
    pub async fn compare_versions(self: Arc<Self>, older_root: Option<String>, newer_root: String, include_hidden: bool) -> Result<Vec<VersionChangeInfo>, ApiError> {
        crate::blocking(move || {
            let session = &self.vault_app().session;
            let mut all = history::compare_versions(session, &self.app_root(), older_root.as_deref(), &newer_root, false).map_err(failed)?;
            if !include_hidden {
                all = without_hidden(all);
            }
            all.sort_by(|a, b| a.path.cmp(&b.path));
            Ok(all.iter().map(|c| change_info(c, &Default::default(), &self.app_root(), &self.vault_app().purger.purged)).collect())
        })
        .await
    }

    /// The server's current head commit.
    pub async fn head_commit(self: Arc<Self>) -> Result<Option<CommitInfo>, ApiError> {
        crate::blocking(move || {
            let s = &self.vault_app().session;
            let head = bunkerli_core::blobs::runtime().block_on(s.client.get_head(&s.vault_id)).map_err(|e| ApiError::Failed { message: e.to_string() })?;
            Ok(head.map(|h| commit_info(&h, 0, &[], &[])))
        })
        .await
    }

    /// The path on disk of a version thumbnail (fetched the first time).
    /// Without `include_hidden`, a thumbnail whose content is in the Hidden library now is not
    /// given (an older version of a photo since hidden).
    pub async fn version_thumbnail(self: Arc<Self>, hash: String, include_hidden: bool) -> Result<String, ApiError> {
        crate::blocking(move || {
            let app = self.vault_app();
            if !include_hidden && futures_block(app.hidden_content.contains_any(app, &[hash.as_str()])).map_err(failed)? {
                return Err(failed(bunkerli_crypto::Error::Withheld));
            }
            let s = &app.session;
            let store = bunkerli_app::loader::ThumbnailStore::new(s.engine(), s.dir.join("version_thumbs"));
            store.fetch(&hash, &Op::default()).map(|p| p.to_string_lossy().into_owned()).map_err(failed)
        })
        .await
    }

    /// The folder at `path` as it was in the version with `root`; without `include_hidden`, the
    /// Hidden library is not listed.
    pub async fn version_listing(self: Arc<Self>, root: String, path: Vec<String>, include_hidden: bool) -> Result<Option<Vec<VersionEntryInfo>>, ApiError> {
        crate::blocking(move || {
            let listing = history::listing_at(&self.vault_app().session, &root, &path).map_err(failed)?;
            let purged = &self.vault_app().purger.purged;
            let libraries = path == [PHOTOS_FOLDER, LIBRARIES_FOLDER];
            Ok(listing.map(|l| l.iter().filter(|e| include_hidden || !libraries || e.name != HIDDEN_LIBRARY).map(|e| entry_info(e, purged)).collect()))
        })
        .await
    }

    /// Puts the app's folder back to how it was in the version with `root`, made at `ts` (a new commit).
    pub async fn restore_version(self: Arc<Self>, root: String, ts: String) -> Result<(), ApiError> {
        crate::blocking(move || {
            history::restore_app_to(self.vault_app(), &self.app_root(), &root, &ts).map_err(failed)
        })
        .await
    }

    /// Brings one entry of an earlier version of `parent` back; the name it has now, and whether
    /// it replaced a file. None when what is there is identical.
    pub async fn restore_from_version(self: Arc<Self>, root: String, parent: Vec<String>, name: String) -> Result<Option<String>, ApiError> {
        crate::blocking(move || {
            let app = self.vault_app();
            let listing = history::listing_at(&app.session, &root, &parent).map_err(failed)?.unwrap_or_default();
            let entry = listing.into_iter().find(|e| e.name == name).ok_or_else(|| ApiError::Failed { message: "that item is not in this version".into() })?;
            Ok(history::restore_from_version(app, &root, &parent, &entry).map_err(failed)?.map(|(name, _)| name))
        })
        .await
    }

    /// How many changes are not yet on the server.
    pub fn unsynced_change_count(&self) -> u64 {
        self.vault_app().pending().map(|(open, _)| open as u64).unwrap_or(0)
    }

    /// A file of a version, fetched and decrypted to a path on disk (slow for a big file).
    pub async fn prepare_version_file(self: Arc<Self>, hash: String, name: String) -> Result<String, ApiError> {
        crate::blocking(move || {
            let options = bunkerli_app::previews::PrepareOptions { browse: true, ..Default::default() };
            self.vault_app().previews.prepare_preview(&hash, &name, &options).map(|p| p.to_string_lossy().into_owned()).map_err(failed)
        })
        .await
    }

    /// How far a running history catch-up has got; None when none runs.
    pub fn history_progress(&self) -> Option<IndexProgress> {
        self.history_index().progress().map(|p| IndexProgress { done: p.covered, total: p.total })
    }
}
