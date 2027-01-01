//! The commits that changed something the app shows, with how many changes each made and what
//! they did ([`crate::history_events`]), kept as an index tree (`history.<app>.v3`) the server
//! stores as ordinary encrypted blobs plus one root pointer (`history_index.dart`,
//! `version_history.dart`).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bunkerli_client::{ApiError, CommitRecord};
use bunkerli_core::blobs::runtime;
use bunkerli_core::system_items::is_hidden_path;
use bunkerli_core::tree::dir_tree::{DirEdit, IndexRecord};
use bunkerli_core::vault::{ChangeKind, TreeChange};
use bunkerli_crypto::seals;
use bunkerli_crypto::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::history_events::{CommitNote, HistoryEvent, summarize};
use crate::jobs::activity::{Activity, ActivityKind, ActivityProgress, ActivityRegistry, ActivityState};
use crate::jobs::gate::{JobGate, NetworkGate, NetworkPolicy};
use crate::jobs::store::JobStore;
use crate::jobs::{BoxFuture, Heads, Job, JobRun, WorkUnit};
use crate::session::VaultSession;

const COMMITS_PER_ROUND: u64 = 200;
const NEWEST: u64 = 0xFFFF_FFFF;

pub struct HistoryEntry {
    pub commit: CommitRecord,
    pub changes: u64,
    pub events: Vec<HistoryEvent>,
}

pub struct HistoryPage {
    pub entries: Vec<HistoryEntry>,
    pub next_cursor: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Coverage {
    pub covered: u64,
    pub total: u64,
}

pub struct HistoryIndex {
    session: Arc<VaultSession>,
    app_root: Vec<String>,
    coverage: Mutex<Option<Coverage>>,
    progress: Arc<Mutex<Option<Coverage>>>,
    running: Mutex<()>,
    /// The index's tree as of the last time this device read or moved its pointer, so a page can
    /// be listed without asking the server (a catch-up looks again). Kept in `remembered`.
    known_root: Mutex<Option<String>>,
    remembered: PathBuf,
    /// Where a catch-up that has commits to index shows as "Indexing history" (Sync).
    activities: Option<Arc<ActivityRegistry>>,
}

pub const ACTIVITY: &str = "history-index";

/// The index root this device last saw (a torn or missing file only means asking again).
#[derive(Serialize, Deserialize)]
struct KnownRoot {
    root: String,
    covered: u64,
}

pub fn name_for(app_root: &[String]) -> String {
    format!("history.{}.v3", if app_root.is_empty() { "vault".to_string() } else { app_root.join("-").to_lowercase() })
}

fn key_of(n: u64) -> String {
    format!("{:08x}", NEWEST - n)
}

pub(crate) fn within<'a>(path: &'a [String], root: &[String]) -> Option<&'a [String]> {
    if path.len() < root.len() || path.iter().zip(root).any(|(a, b)| a != b) {
        return None;
    }
    Some(&path[root.len()..])
}

/// Every difference inside `app_root` between two versions of the vault, by their roots
/// (`older` None for the empty vault). Files the apps generate are left out unless `hidden`. The
/// app's folder added or removed whole is listed as its entries; in Photos every folder is listed
/// as the files below it, an empty album folder as itself, and other empty folders not at all.
pub fn compare_versions(session: &VaultSession, app_root: &[String], older: Option<&str>, newer: &str, hidden: bool) -> Result<Vec<TreeChange>> {
    let engine = session.engine();
    if !app_root.is_empty() {
        let before = match older {
            Some(root) => engine.lookup_path(root, app_root)?,
            None => None,
        };
        let after = engine.lookup_path(newer, app_root)?;
        if before.as_ref().map(|e| &e.hash) == after.as_ref().map(|e| &e.hash) {
            return Ok(Vec::new());
        }
    }
    let photos = app_root == [crate::layout::PHOTOS_FOLDER];
    let mut changes = Vec::new();
    for c in engine.tree_diff(older, Some(newer))? {
        let path: Vec<String> = c.path.split('/').map(String::from).collect();
        let whole_dir = c.kind != ChangeKind::Modified && c.old.as_ref().or(c.new.as_ref()).is_some_and(|e| e.kind == bunkerli_core::tree::node::EntryKind::Dir);
        let in_app = within(&path, app_root);
        let is_root = !app_root.is_empty() && in_app.is_some_and(<[String]>::is_empty);
        if whole_dir && (is_root || (photos && in_app.is_some() && !is_hidden_path(&path))) {
            let before = changes.len();
            expand_dir(session, &c, photos, &mut changes)?;
            let album_folder = in_app.is_some_and(|rel| match rel {
                [albums, _] => albums == "Albums",
                [libraries, _, albums, _] => libraries == crate::layout::LIBRARIES_FOLDER && albums == "Albums",
                _ => false,
            });
            if changes.len() == before && album_folder {
                changes.push(c);
            }
        } else {
            changes.push(c);
        }
    }
    if photos {
        as_photo_edits(&engine, older, newer, &mut changes)?;
    }
    Ok(changes
        .into_iter()
        .filter(|c| {
            let path: Vec<String> = c.path.split('/').map(String::from).collect();
            (app_root.is_empty() || within(&path, app_root).is_some_and(|rest| !rest.is_empty())) && (hidden || !is_hidden_path(&path))
        })
        .collect())
}

/// A photo is one unit with its sidecar (features.md "Conflicting edits of a photo's details"):
/// each sidecar change becomes a change of the photo's original (the same entry on both sides
/// when only the sidecar changed), unless the original is among the changes already or is not
/// in both versions (a photo added or removed brings its sidecar with it).
pub fn as_photo_edits(engine: &bunkerli_core::vault::Engine, older: Option<&str>, newer: &str, changes: &mut Vec<TreeChange>) -> Result<()> {
    use bunkerli_core::conflict::sidecar::sidecar_of;
    let sidecars: Vec<(Vec<String>, String)> = changes.iter().filter_map(|c| sidecar_of(&c.path.split('/').map(String::from).collect::<Vec<_>>())).collect();
    if sidecars.is_empty() {
        return Ok(());
    }
    let listed: std::collections::HashSet<String> = changes.iter().filter_map(|c| c.new.as_ref().or(c.old.as_ref()).and_then(|e| e.id.clone())).collect();
    let mut libraries: HashMap<(Vec<String>, bool), HashMap<String, TreeEntry>> = HashMap::new();
    let mut originals = Vec::new();
    for (library, id) in sidecars {
        if listed.contains(&id) {
            continue;
        }
        let mut find = |root: Option<&str>, newer_side: bool| -> Result<Option<TreeEntry>> {
            let Some(root) = root else { return Ok(None) };
            if !libraries.contains_key(&(library.clone(), newer_side)) {
                let entries = match engine.lookup_path(root, &library)? {
                    Some(dir) => engine.read_dir(&dir.hash)?.into_iter().filter(|e| e.kind == bunkerli_core::tree::node::EntryKind::File).filter_map(|e| Some((e.id.clone()?, e))).collect(),
                    None => HashMap::new(),
                };
                libraries.insert((library.clone(), newer_side), entries);
            }
            Ok(libraries[&(library.clone(), newer_side)].get(&id).cloned())
        };
        let (Some(old), Some(new)) = (find(older, false)?, find(Some(newer), true)?) else { continue };
        let path = library.iter().cloned().chain([new.name.clone()]).collect::<Vec<_>>().join("/");
        originals.push(TreeChange { path, kind: ChangeKind::Modified, old: Some(old), new: Some(new) });
    }
    changes.retain(|c| sidecar_of(&c.path.split('/').map(String::from).collect::<Vec<_>>()).is_none());
    changes.extend(originals);
    Ok(())
}

/// A folder added or removed whole, as its entries (every file below it when `deep`), each added
/// or removed the same way.
fn expand_dir(session: &VaultSession, c: &TreeChange, deep: bool, out: &mut Vec<TreeChange>) -> Result<()> {
    let engine = session.engine();
    let mut stack = vec![(c.path.clone(), c.old.as_ref().or(c.new.as_ref()).expect("a change has a side").hash.clone())];
    while let Some((prefix, hash)) = stack.pop() {
        for e in engine.read_dir(&hash)? {
            let path = format!("{prefix}/{}", e.name);
            if deep && e.kind == bunkerli_core::tree::node::EntryKind::Dir {
                if !is_hidden_path(&path.split('/').map(String::from).collect::<Vec<_>>()) {
                    stack.push((path, e.hash));
                }
                continue;
            }
            let (old, new) = if c.kind == ChangeKind::Added { (None, Some(e)) } else { (Some(e), None) };
            out.push(TreeChange { path, kind: c.kind, old, new });
        }
    }
    Ok(())
}

pub fn changes_for(session: &VaultSession, app_root: &[String], commit: &CommitRecord, hidden: bool) -> Result<Vec<TreeChange>> {
    compare_versions(session, app_root, commit.parents.first().map(String::as_str), &commit.root_hash, hidden)
}

pub fn change_kind_name(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Added => "added",
        ChangeKind::Removed => "removed",
        ChangeKind::Modified => "modified",
    }
}

fn api<T>(r: bunkerli_client::ApiResult<T>) -> Result<T> {
    r.map_err(Error::from)
}

impl HistoryIndex {
    pub fn new(session: Arc<VaultSession>, app_root: Vec<String>) -> Arc<HistoryIndex> {
        Self::reporting(session, app_root, None)
    }

    /// [`Self::new`], showing its catch-ups in `activities`.
    pub fn reporting(session: Arc<VaultSession>, app_root: Vec<String>, activities: Option<Arc<ActivityRegistry>>) -> Arc<HistoryIndex> {
        let remembered = session.dir.join(format!("{}.json", name_for(&app_root)));
        let known: Option<KnownRoot> = std::fs::read(&remembered).ok().and_then(|b| serde_json::from_slice(&b).ok());
        let coverage = known.as_ref().map(|k| Coverage { covered: k.covered, total: k.covered });
        let known_root = known.map(|k| k.root);
        Arc::new(HistoryIndex { session, app_root, coverage: Mutex::new(coverage), progress: Arc::default(), running: Mutex::new(()), known_root: Mutex::new(known_root), remembered, activities })
    }

    fn remember(&self, root: &str, covered: u64) {
        *self.known_root.lock().unwrap() = Some(root.to_string());
        let known = KnownRoot { root: root.to_string(), covered };
        if let Err(e) = serde_json::to_vec(&known).map_err(Error::from).and_then(|b| std::fs::write(&self.remembered, b).map_err(Error::from)) {
            log::warn!("couldn't keep the history index root: {e}");
        }
    }

    fn show_progress(&self, now: Coverage) {
        *self.progress.lock().unwrap() = Some(now);
        let Some(activities) = &self.activities else { return };
        if activities.by_id(ACTIVITY).is_some() {
            activities.progressed();
            return;
        }
        let progress = self.progress.clone();
        activities.add(Activity {
            id: ACTIVITY.into(),
            kind: ActivityKind::Job,
            describe: Arc::new(|| "Indexing history".into()),
            state: ActivityState::Running,
            waiting_for: None,
            error: None,
            progress: Some(Arc::new(move || match *progress.lock().unwrap() {
                Some(c) => ActivityProgress::Count { done: c.covered, total: c.total, unit: "commits".into() },
                None => ActivityProgress::Indeterminate,
            })),
            run_now: None,
            stop: None,
        });
    }

    pub fn name(&self) -> String {
        name_for(&self.app_root)
    }

    pub fn coverage(&self) -> Option<Coverage> {
        *self.coverage.lock().unwrap()
    }

    pub fn progress(&self) -> Option<Coverage> {
        *self.progress.lock().unwrap()
    }

    fn trusted_pointer(&self, name: &str) -> Result<Option<bunkerli_client::IndexPointer>> {
        let Some(pointer) = api(runtime().block_on(self.session.client.get_index_pointer(&self.session.vault_id, name)))? else { return Ok(None) };
        let key = seals::index_pointer_key(&self.session.vault_key);
        let expected = seals::index_pointer_seal(&key, name, pointer.covers_n, &pointer.covers_root, &pointer.root_hash)?;
        if expected != pointer.seal {
            return Err(Error::Format(format!("the {name} index pointer failed verification")));
        }
        self.remember(&pointer.root_hash, pointer.covers_n);
        Ok(Some(pointer))
    }

    /// Indexes the commits the index does not cover yet; false when stopped early or failed.
    pub fn catch_up(&self, should_continue: &dyn Fn() -> bool) -> bool {
        self.catch_up_reporting(should_continue, &|_, _| {})
    }

    /// [`Self::catch_up`], telling `report` how many of the commits it found new it has read, of
    /// how many: counted from where this catch-up started, not from the first commit.
    pub fn catch_up_reporting(&self, should_continue: &dyn Fn() -> bool, report: &dyn Fn(u64, u64)) -> bool {
        let Ok(_running) = self.running.lock() else { return false };
        let result = self.catch_up_rounds(should_continue, report);
        *self.progress.lock().unwrap() = None;
        if let Some(activities) = &self.activities {
            if activities.by_id(ACTIVITY).is_some() {
                activities.remove(ACTIVITY, result.as_ref().is_ok_and(|done| *done));
            }
        }
        match result {
            Ok(done) => done,
            Err(e) => {
                log::warn!("history index catch-up stopped: {e}");
                false
            }
        }
    }

    fn catch_up_rounds(&self, should_continue: &dyn Fn() -> bool, report: &dyn Fn(u64, u64)) -> Result<bool> {
        let name = self.name();
        let client = &self.session.client;
        let vault_id = &self.session.vault_id;
        let mut first: Option<u64> = None;
        loop {
            if !should_continue() {
                return Ok(false);
            }
            let pointer = self.trusted_pointer(&name)?;
            let covered = pointer.as_ref().map(|p| p.covers_n).unwrap_or(0);
            let commits = api(runtime().block_on(client.commits_after(vault_id, covered, COMMITS_PER_ROUND)))?;
            if commits.commits.is_empty() {
                *self.coverage.lock().unwrap() = Some(Coverage { covered, total: covered });
                if let Some(first) = first {
                    report(covered.saturating_sub(first), covered.saturating_sub(first));
                }
                return Ok(true);
            }
            let start = *first.get_or_insert(covered);
            report(covered.saturating_sub(start), commits.total.saturating_sub(start));
            self.show_progress(Coverage { covered, total: commits.total });
            *self.coverage.lock().unwrap() = Some(Coverage { covered, total: commits.total });

            let mut edits: Vec<DirEdit<IndexRecord>> = Vec::new();
            let mut listed = 0usize;
            for c in &commits.commits {
                report(c.n.saturating_sub(start + 1), commits.total.saturating_sub(start));
                let changes = changes_for(&self.session, &self.app_root, &c.record, false)?;
                if changes.is_empty() {
                    continue;
                }
                let mut events = summarize(&changes, &self.app_root, self.note_of(&c.record).as_ref());
                if self.app_root == [crate::layout::PHOTOS_FOLDER] {
                    let thumbs = version_thumbnails(&self.session, &changes, c.record.parents.first().map(String::as_str), &c.record.root_hash);
                    for e in &mut events {
                        e.t = e.samples.iter().filter_map(|p| thumbs.get(p).cloned()).collect();
                    }
                }
                let key = key_of(c.n);
                edits.push(DirEdit { name: key.clone(), entry: Some(IndexRecord { k: key, v: json!({"c": c.record, "k": changes.len(), "e": events}) }) });
                listed += 1;
            }
            edits.sort_by(|a, b| a.name.cmp(&b.name));

            let batch = self.session.engine().batch();
            let root_hash = batch.index_apply(pointer.as_ref().map(|p| p.root_hash.as_str()), edits)?.hash;
            batch.flush()?;

            let last = commits.commits.last().expect("a round has commits");
            let key = seals::index_pointer_key(&self.session.vault_key);
            let seal = seals::index_pointer_seal(&key, &name, last.n, &last.record.root_hash, &root_hash)?;
            match runtime().block_on(client.put_index_pointer(
                vault_id,
                &name,
                pointer.as_ref().map(|p| p.version).unwrap_or(0),
                last.n,
                &last.record.root_hash,
                &root_hash,
                &seal,
            )) {
                Err(ApiError::IndexPointerConflict { .. }) => continue,
                other => {
                    api(other)?;
                }
            }
            self.remember(&root_hash, last.n);
            *self.coverage.lock().unwrap() = Some(Coverage { covered: last.n, total: commits.total });
            log::info!("{name}: indexed commits {}..{} of {}: {listed} listed", covered + 1, last.n, commits.total);
        }
    }

    fn note_of(&self, commit: &CommitRecord) -> Option<CommitNote> {
        note_of(&self.session, commit)
    }

    /// Newest-first entries, `limit` at a time after `cursor` (None for the first page), from the
    /// index as this device last saw it: no request, so empty until a first catch-up.
    pub fn page(&self, cursor: Option<&str>, limit: usize) -> Result<HistoryPage> {
        let Some(root) = self.known_root.lock().unwrap().clone() else {
            return Ok(HistoryPage { entries: Vec::new(), next_cursor: None });
        };
        let records = self.session.engine().index_scan(&root, cursor, limit)?;
        let next_cursor = if records.len() < limit { None } else { records.last().map(|r| r.k.clone()) };
        let mut entries = Vec::new();
        for r in records {
            let commit: CommitRecord = serde_json::from_value(r.v.get("c").cloned().unwrap_or(Value::Null))?;
            let events = r.v.get("e").cloned().map(serde_json::from_value).transpose()?.unwrap_or_default();
            entries.push(HistoryEntry { commit, changes: r.v.get("k").and_then(Value::as_u64).unwrap_or(0), events });
        }
        Ok(HistoryPage { entries, next_cursor })
    }

}

/// Why `commit` was made, when it says and this device can read it.
pub const HISTORY_JOB: &str = "history";
/// How many entries History asks for at a time.
pub const FIRST_PAGE: usize = 30;
const UNIT: &str = "vault";

/// Keeps the history index up to date in the background (`HistoryJob`), so History opens on an
/// index that already lists the newest commits. One work unit, the vault: behind when the
/// confirmed head is not the one it last caught up to. Held only by the network checks.
pub struct HistoryJob {
    index: Arc<HistoryIndex>,
    store: Arc<JobStore>,
    gate: Arc<dyn JobGate>,
    seen: Mutex<Option<String>>,
}

impl HistoryJob {
    pub fn register(app: &crate::vault::VaultApp, index: Arc<HistoryIndex>, settings: Arc<crate::settings::SettingsFile<crate::settings::LocalDeviceSettings>>) -> Arc<HistoryJob> {
        let gate = NetworkGate::new(NetworkPolicy::instance(), settings, false);
        let job = Arc::new(HistoryJob { index, store: app.jobs.store.clone(), gate, seen: Mutex::new(None) });
        app.jobs.register(job.clone());
        job
    }
}

impl Job for HistoryJob {
    fn name(&self) -> String {
        HISTORY_JOB.into()
    }

    fn gate(&self) -> Arc<dyn JobGate> {
        self.gate.clone()
    }

    fn quiet_for_small_changes(&self) -> bool {
        true
    }

    fn describe(&self, _unit: &WorkUnit) -> String {
        "Indexing history".into()
    }

    fn needs_run<'a>(&'a self, heads: &'a Heads, forced: bool) -> BoxFuture<'a, std::result::Result<Vec<WorkUnit>, String>> {
        Box::pin(async move {
            let Some(root) = heads.confirmed.clone() else { return Ok(Vec::new()) };
            if !forced && self.store.of(HISTORY_JOB, UNIT).done_at.as_deref() == Some(root.as_str()) {
                return Ok(Vec::new());
            }
            *self.seen.lock().unwrap() = Some(root);
            Ok(vec![WorkUnit::new(UNIT, "History")])
        })
    }

    fn run<'a>(&'a self, run: JobRun, units: Vec<WorkUnit>) -> BoxFuture<'a, std::result::Result<(), String>> {
        Box::pin(async move {
            let Some(unit) = units.first().cloned() else { return Ok(()) };
            let index = self.index.clone();
            let progress = index.clone();
            (run.start_unit)(
                &unit,
                Some(Arc::new(move || match progress.progress() {
                    Some(p) => ActivityProgress::Count { done: p.covered, total: p.total, unit: "commit".into() },
                    None => ActivityProgress::Indeterminate,
                })),
            );
            let (should_continue, report) = (run.should_continue.clone(), run.report.clone());
            let done = tokio::task::spawn_blocking(move || index.catch_up_reporting(&*should_continue, &|done, total| report(done as usize, total as usize))).await.unwrap_or(false);
            (run.finish_unit)(&unit);
            if !done {
                if !run.should_continue() {
                    return Ok(());
                }
                return Err("the history index could not be brought up to date".into());
            }
            // An index another device built is read from the server node by node: read the page
            // History opens on now, so its nodes are on this device before the screen asks.
            let warm = self.index.clone();
            let _ = tokio::task::spawn_blocking(move || warm.page(None, FIRST_PAGE)).await;
            self.store.finished(HISTORY_JOB, UNIT, self.seen.lock().unwrap().clone(), 0);
            Ok(())
        })
    }
}

pub fn note_of(session: &VaultSession, commit: &CommitRecord) -> Option<CommitNote> {
    open_note(session, commit.note.as_deref()?, commit.seq)
}

/// A commit's sealed note (`seq` names it in the log when it can't be read).
pub fn open_note(session: &VaultSession, sealed: &str, seq: u64) -> Option<CommitNote> {
    match seals::open_commit_note(&session.vault_key, sealed).and_then(|v| Ok(serde_json::from_value(v)?)) {
        Ok(note) => Some(note),
        Err(e) => {
            log::warn!("commit {seq} has a note this device can't read: {e}");
            None
        }
    }
}

// ---- versions of the vault (`version_history.dart`, `version_thumbnails.dart`)

use std::collections::{BTreeSet, HashMap, HashSet};

use bunkerli_client::ApiResult;
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_core::vault::PathEntry;

use crate::kinds::{Step, generic, restore};
use crate::kinds::{RestoreSpec, SetFile};
use crate::names::unique_name;
use crate::layout::{PHOTOS_FOLDER, THUMBS_FOLDER};
use crate::system::thumbnail_kind_for;
use crate::vault::VaultApp;

/// The folder at `path` as it was in the version whose root is `root`, folders first; None when
/// there was no folder there then.
pub fn listing_at(session: &VaultSession, root: &str, path: &[String]) -> Result<Option<Vec<TreeEntry>>> {
    let engine = session.engine();
    let mut dir = root.to_string();
    if !path.is_empty() {
        match engine.lookup_path(root, path)? {
            Some(e) if e.kind == EntryKind::Dir => dir = e.hash,
            _ => return Ok(None),
        }
    }
    let mut entries: Vec<TreeEntry> = engine.read_dir(&dir)?.into_iter().filter(|e| e.kind != EntryKind::Index).collect();
    entries.sort_by(|a, b| {
        let (da, db) = (a.kind == EntryKind::Dir, b.kind == EntryKind::Dir);
        db.cmp(&da).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(Some(entries))
}

fn album_library(parts: &[String]) -> Option<Vec<String>> {
    if parts.first().map(String::as_str) != Some(PHOTOS_FOLDER) {
        return None;
    }
    let album = parts.iter().position(|p| p == "Albums")?;
    if album < 1 || parts.len() < album + 3 {
        return None;
    }
    Some(parts[..album].to_vec())
}

fn matching_hash(candidates: Option<&Vec<(String, String)>>, id: Option<&str>, name: &str) -> Option<String> {
    for (n, hash) in candidates? {
        let by_id = id.is_some_and(|id| *n == format!("{id}.jpg") || *n == format!("{id}.thumb") || n.contains(&format!("#{id}_")) || n.contains(&format!("#{id}@")));
        let by_name = id.is_none() && !n.contains('#') && n.ends_with(&format!("_{name}.thumb"));
        if by_id || by_name {
            return Some(hash.clone());
        }
    }
    None
}

/// The thumbnail beside each changed image, video or PDF in the version that contains it,
/// keyed by the change's path.
pub fn version_thumbnails(session: &VaultSession, all: &[TreeChange], older: Option<&str>, newer: &str) -> HashMap<String, String> {
    type Folder = (String, String, bool);
    let mut by_folder: HashMap<(bool, String), Vec<(String, String)>> = HashMap::new();
    let mut folders: BTreeSet<Folder> = BTreeSet::new();
    let mut album_changes: HashMap<Folder, Vec<&TreeChange>> = HashMap::new();
    for change in all {
        let parts: Vec<String> = change.path.split('/').map(String::from).collect();
        let entry = change.new.as_ref().or(change.old.as_ref());
        if is_hidden_path(&parts) || thumbnail_kind_for(parts.last().unwrap()).is_none() || entry.map(|e| e.kind) != Some(EntryKind::File) {
            continue;
        }
        let newer_side = change.new.is_some();
        let Some(root) = (if newer_side { Some(newer) } else { older }) else { continue };
        let library = album_library(&parts);
        let path = library.clone().unwrap_or_else(|| parts[..parts.len() - 1].to_vec()).join("/");
        let folder = (root.to_string(), path, newer_side);
        folders.insert(folder.clone());
        if library.is_some() {
            album_changes.entry(folder).or_default().push(change);
        }
    }
    for (root, path, newer_side) in &folders {
        let parts: Vec<String> = if path.is_empty() { Vec::new() } else { path.split('/').map(String::from).collect() };
        let mut at = parts.clone();
        at.push(THUMBS_FOLDER.into());
        if let Ok(Some(entries)) = listing_at(session, root, &at) {
            for e in entries {
                by_folder.entry((*newer_side, path.clone())).or_default().push((e.name, e.hash));
            }
        }
    }
    let mut album_hashes: HashMap<(bool, String), String> = HashMap::new();
    for ((root, path, newer_side), group) in &album_changes {
        let library: Vec<String> = path.split('/').map(String::from).collect();
        let Ok(Some(originals)) = listing_at(session, root, &library) else { continue };
        let by_content: HashMap<(String, String), &TreeEntry> =
            originals.iter().filter(|e| e.kind == EntryKind::File).map(|e| ((e.hash.clone(), e.name.clone()), e)).collect();
        let candidates = by_folder.get(&(*newer_side, path.clone()));
        for change in group {
            let name = change.path.rsplit('/').next().unwrap_or("");
            let Some(hash) = change.new.as_ref().or(change.old.as_ref()).map(|e| e.hash.clone()) else { continue };
            let Some(original) = by_content.get(&(hash, name.to_string())) else { continue };
            if let Some(thumb) = matching_hash(candidates, original.id.as_deref(), name) {
                album_hashes.insert((*newer_side, change.path.clone()), thumb);
            }
        }
    }
    let mut out = HashMap::new();
    for change in all {
        let parts: Vec<&str> = change.path.split('/').collect();
        let newer_side = change.new.is_some();
        if let Some(hash) = album_hashes.get(&(newer_side, change.path.clone())) {
            out.insert(change.path.clone(), hash.clone());
            continue;
        }
        let folder = parts[..parts.len() - 1].join("/");
        let id = change.new.as_ref().or(change.old.as_ref()).and_then(|e| e.id.as_deref());
        if let Some(hash) = matching_hash(by_folder.get(&(newer_side, folder)), id, parts.last().unwrap()) {
            out.insert(change.path.clone(), hash);
        }
    }
    out
}

fn adopt(app: &VaultApp) {
    app.sync.kick();
}

/// Rolls the whole vault back to a prior root (a pointer swap on the server).
pub fn rollback_to(app: &VaultApp, target: &str) -> Result<CommitRecord> {
    let record = api(runtime().block_on(app.session.client.rollback(&app.session.vault_id, target)))?;
    adopt(app);
    Ok(record)
}

/// Restores the app's folder to how it was in the version with root `target`, as a new commit on
/// top of the current head; the other apps' folders stay as they are now.
pub fn restore_app_to(app: &VaultApp, app_root: &[String], target: &str, target_ts: &str) -> Result<()> {
    if app_root.is_empty() {
        rollback_to(app, target)?;
        return Ok(());
    }
    let session = &app.session;
    let client = &session.client;
    let note = seals::seal_commit_note(&session.vault_key, &serde_json::to_value(crate::history_events::CommitNote::Restore { ts: target_ts.into() })?)?;
    let mut attempt = 1;
    loop {
        let head = api(runtime().block_on(client.get_head(&session.vault_id)))?;
        let head_root = head.as_ref().map(|h| h.root_hash.clone());
        let engine = session.engine();
        let batch = engine.batch();
        let then = engine.lookup_path(target, app_root)?;
        let new_root = match then {
            None => batch.remove_entries(head_root.as_deref(), vec![app_root.to_vec()])?,
            Some(entry) => batch.set_entries(head_root.as_deref(), vec![PathEntry { path: app_root.to_vec(), entry }], false)?,
        };
        batch.flush()?;
        if Some(&new_root) == head_root.as_ref() {
            return Ok(());
        }
        let parents: Vec<String> = head_root.iter().cloned().collect();
        let result: ApiResult<CommitRecord> = runtime().block_on(client.commit_with_note(&session.vault_id, &parents, &new_root, Some(head), Some(&note)));
        match result {
            Ok(_) => {
                adopt(app);
                return Ok(());
            }
            Err(ApiError::CommitConflict { .. }) if attempt < 5 => attempt += 1,
            // Blobs were deleted for good since: the attempt is built again from scratch, so
            // what it uploads is checked again; what it restores of deleted items is a tombstone.
            Err(ApiError::DeleteEpochChanged { epoch, .. }) if attempt < 5 => {
                client.set_delete_epoch(epoch);
                attempt += 1;
            }
            Err(e) => return Err(e.into()),
        }
    }
}

/// Brings `entry`, taken from the version with root `target` of the folder `parent`, back into the
/// vault as it is now. Where the name is free it goes back as it was, with what was kept for it
/// beside it (see [`companions_of`]). A file whose name is taken is replaced; a folder whose name
/// is taken is put alongside as "name (2)". None when what is there is identical.
pub fn restore_from_version(app: &VaultApp, target: &str, parent: &[String], entry: &TreeEntry) -> Result<Option<(String, bool)>> {
    let current = crate::vault::futures_block(app.listing_for(parent)).unwrap_or_default();
    let existing = current.iter().find(|i| i.name == entry.name);
    if existing.is_some_and(|e| e.hash.as_deref() == Some(entry.hash.as_str())) {
        return Ok(None);
    }
    let is_file = entry.kind == EntryKind::File;
    if let Some(existing) = existing.filter(|e| !e.is_dir && is_file) {
        let mut path = parent.to_vec();
        path.push(entry.name.clone());
        let mut restored = entry.clone();
        restored.id = existing.id.clone();
        let file = SetFile { path, entry: serde_json::to_value(&restored)? };
        app.queue.start(&generic("restore_version", vec![Step::SetFiles { files: vec![file] }, Step::Push {}]), None)?;
        return Ok(Some((entry.name.clone(), true)));
    }
    let taken: BTreeSet<String> = current.iter().map(|i| i.name.clone()).collect();
    let name = if existing.is_none() { entry.name.clone() } else { unique_name(&entry.name, &taken, entry.kind == EntryKind::Dir) };
    let mut restored = entry.clone();
    restored.name = name.clone();
    if existing.is_some() {
        restored.id = Some(bunkerli_core::vault::random_id());
    }
    let spec = RestoreSpec { parent: parent.to_vec(), name: name.clone(), entry: serde_json::to_value(&restored)? };
    let (files, edits) = match (is_file, existing, entry.id.as_deref()) {
        (true, None, Some(id)) => companions_of(app, target, parent, &HashSet::from([id.to_string()]))?,
        _ => Default::default(),
    };
    if files.is_empty() && edits.is_empty() {
        app.queue.start(&restore(vec![spec]), None)?;
    } else {
        let mut steps = vec![Step::Restore { entries: [vec![spec], files].concat() }];
        steps.extend(edits.into_iter().map(|(index_path, ops)| Step::EditRecords { index_path, ops, ordered: true, follow: None }));
        steps.push(Step::Push {});
        app.queue.start(&generic("restore_version", steps), None)?;
    }
    Ok(Some((name, false)))
}

/// Puts deleted files back as one operation, each `(parent, entry, root)` where it was with what
/// the version with `root` kept for it beside it (see [`companions_of`]): a deleted photo comes
/// back with its thumbnail, sidecar, live clip and index records. Their names are kept.
pub fn restore_with_companions(app: &VaultApp, items: &[(Vec<String>, TreeEntry, String)]) -> Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    let mut entries = Vec::new();
    let mut edits: std::collections::BTreeMap<Vec<String>, Vec<Value>> = Default::default();
    let mut ids: std::collections::BTreeMap<(&String, &Vec<String>), HashSet<String>> = Default::default();
    for (parent, entry, root) in items {
        entries.push(RestoreSpec { parent: parent.clone(), name: entry.name.clone(), entry: serde_json::to_value(entry)? });
        if let Some(id) = entry.id.clone().filter(|_| entry.kind == EntryKind::File) {
            ids.entry((root, parent)).or_default().insert(id);
        }
    }
    for ((root, parent), ids) in ids {
        let (files, ops) = companions_of(app, root, parent, &ids)?;
        entries.extend(files);
        for (path, ops) in ops {
            edits.entry(path).or_default().extend(ops);
        }
    }
    let mut steps = vec![Step::Restore { entries }];
    steps.extend(edits.into_iter().map(|(index_path, ops)| Step::EditRecords { index_path, ops, ordered: true, follow: None }));
    steps.push(Step::Push {});
    app.queue.start(&generic("restore_version", steps), None)?;
    Ok(())
}

/// What the version with root `target` kept for the files with item ids `ids` in `parent` and the
/// vault no longer has: their files in the folders beside them named after the ids (a photo's
/// thumbnail, live clip and sidecar), and their records in the indexes in `parent` (a photo's
/// record, duplicate, search and face entries), as edits that put them back.
pub(crate) fn companions_of(app: &VaultApp, target: &str, parent: &[String], ids: &HashSet<String>) -> Result<(Vec<RestoreSpec>, Vec<(Vec<String>, Vec<Value>)>)> {
    let engine = app.session.engine();
    let now = app.local_root()?;
    let at = |root: Option<&str>, path: &[String]| -> Result<Option<TreeEntry>> {
        match root {
            Some(root) => engine.lookup_path(root, path),
            None => Ok(None),
        }
    };
    let Some(then_dir) = engine.lookup_path(target, parent)?.filter(|d| d.kind == EntryKind::Dir) else { return Ok(Default::default()) };
    let mut files = Vec::new();
    let mut edits = Vec::new();
    for e in engine.read_dir(&then_dir.hash)? {
        let path = [parent, std::slice::from_ref(&e.name)].concat();
        if e.kind == EntryKind::Index {
            let current = at(now.as_deref(), &path)?.filter(|c| c.kind == EntryKind::Index).map(|c| c.hash);
            let diff = engine.photo_index_diff(Some(&e.hash), current.as_deref())?;
            let there: HashSet<String> = diff.iter().filter_map(|d| d.new.as_ref()).map(|r| r.id().to_string()).collect();
            let ops: Vec<Value> = diff.into_iter().filter_map(|d| d.old).filter(|r| ids.contains(r.id()) && !there.contains(r.id())).map(|r| json!({"op": "create", "record": bunkerli_core::tree::photo_index::record_to_json(&r)})).collect();
            if !ops.is_empty() {
                edits.push((path, ops));
            }
        } else if e.kind == EntryKind::Dir && crate::purge::SIDECAR_FOLDERS.contains(&e.name.as_str()) {
            let there: HashMap<String, TreeEntry> = match at(now.as_deref(), &path)?.filter(|c| c.kind == EntryKind::Dir) {
                Some(dir) => engine.read_dir(&dir.hash)?.into_iter().map(|c| (c.name.clone(), c)).collect(),
                None => HashMap::new(),
            };
            for kept in engine.read_dir(&e.hash)? {
                if kept.kind != EntryKind::File || !kept.name.split('.').next().is_some_and(|id| ids.contains(id)) || there.contains_key(&kept.name) {
                    continue;
                }
                files.push(RestoreSpec { parent: path.clone(), name: kept.name.clone(), entry: serde_json::to_value(&kept)? });
            }
        }
    }
    Ok((files, edits))
}

pub fn display_path(path: &[String], app_root: &[String]) -> String {
    within(path, app_root).unwrap_or(path).join("/")
}
