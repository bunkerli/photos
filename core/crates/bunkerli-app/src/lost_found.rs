//! Lost & found (`deleted_index.dart`, `deleted_items_finder.dart`, `lost_and_found.dart`,
//! `deleted_files_job.dart`, the reading half of `lost_and_found_screen.dart`): what past commits
//! deleted, kept as an index tree (`deleted.v1`) the server stores as encrypted blobs plus one
//! sealed pointer, and putting it back.
//!
//! Keys are `<0xFFFFFFFF - commit ordinal, 8 hex>/<item key>`, so key order is newest deletion
//! first. Values are `{p: parent path, e: entry, t: commit time}`, all taken from the commit, so
//! any device indexing the same commits builds the same tree. Whether an item is still gone is
//! not stored (it changes); reads check it against the current head.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use bunkerli_client::{ApiError, CommitRecord, IndexPointer};
use bunkerli_core::blobs::runtime;
use bunkerli_core::system_items::is_system_item;
use bunkerli_core::tree::dir_tree::{DirEdit, IndexRecord};
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_core::vault::ChangeKind;
use bunkerli_crypto::seals;
use bunkerli_crypto::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::history::Coverage;
use crate::jobs::gate::{AllGates, JobGate, NetworkGate, NetworkPolicy, PowerGate, PowerPolicy};
use crate::jobs::store::JobStore;
use crate::jobs::{ActivityProgress, BoxFuture, Heads, Job, JobRun, WorkUnit};
use crate::kinds::{RestoreSpec, restore};
use crate::names::unique_name;
use crate::purge::PurgedSet;
use crate::session::VaultSession;
use crate::vault::VaultApp;

pub const INDEX_NAME: &str = "deleted.v1";
const COMMITS_PER_ROUND: u64 = 200;
const NEWEST: u64 = 0xFFFF_FFFF;
const PAGE: usize = 40;
const CONCURRENCY: usize = 8;
/// How many new items a screen's read stops at: a page can come back empty when everything on it
/// has since been restored.
pub const ENOUGH_FOUND: usize = 10;
const CACHE_NAME: &str = "lost_and_found";

fn api<T>(r: bunkerli_client::ApiResult<T>) -> Result<T> {
    r.map_err(Error::from)
}

/// A commit's `ts` as Dart's `DateTime.toUtc().toIso8601String()` writes it, so every device
/// writes the same index values: `2026-10-07T00:00:00.000Z` (microseconds only when not zero).
pub fn dart_utc(ts: &str) -> String {
    let Ok(t) = chrono::DateTime::parse_from_rfc3339(ts) else { return ts.to_string() };
    let t = t.with_timezone(&chrono::Utc);
    let micros = t.timestamp_subsec_micros();
    if micros % 1000 == 0 { t.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string() } else { t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string() }
}

/// A file or folder some past commit removed: the entry exactly as it was (its hash is all that
/// is needed to bring it back, trees being immutable), where it was, and when.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeletedItem {
    #[serde(rename = "e")]
    pub entry: TreeEntry,
    #[serde(rename = "p")]
    pub parent_path: Vec<String>,
    /// UTC ISO-8601, as the index stores it.
    #[serde(rename = "t")]
    pub deleted_at: String,
    /// The ordinal of the commit that deleted it, from the record's key. Never part of an
    /// index value (records are written without it).
    #[serde(rename = "n", default, skip_serializing_if = "Option::is_none")]
    pub ordinal: Option<u64>,
}

impl DeletedItem {
    pub fn name(&self) -> &str {
        &self.entry.name
    }

    pub fn path(&self) -> Vec<String> {
        let mut path = self.parent_path.clone();
        path.push(self.entry.name.clone());
        path
    }

    pub fn is_dir(&self) -> bool {
        self.entry.kind == EntryKind::Dir
    }

    /// What makes two sightings the same item: its identity, or for entries written before
    /// identities, where it was and what it held.
    pub fn key(&self) -> String {
        self.entry.id.clone().unwrap_or_else(|| format!("{}#{}", self.path().join("/"), self.entry.hash))
    }

    fn of(record: &IndexRecord) -> Result<DeletedItem> {
        let mut item: DeletedItem = serde_json::from_value(record.v.clone())?;
        item.ordinal = record.k.get(..8).and_then(|h| u64::from_str_radix(h, 16).ok()).map(|h| NEWEST - h);
        Ok(item)
    }
}

/// One page of [DeletedIndex::page]: `next_cursor` is None once the index is exhausted; `top` is
/// the first record key it read (the newest deletion, on a first page).
#[derive(Clone, Debug, Default)]
pub struct DeletedPage {
    pub items: Vec<DeletedItem>,
    pub next_cursor: Option<String>,
    pub top: Option<String>,
}

fn map_concurrently<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> Result<R> + Sync) -> Result<Vec<R>> {
    let mut out = Vec::with_capacity(items.len());
    for chunk in items.chunks(CONCURRENCY) {
        let results: Vec<Result<R>> = std::thread::scope(|scope| {
            let handles: Vec<_> = chunk.iter().map(|item| scope.spawn(|| f(item))).collect();
            handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Err(Error::Format("a worker panicked".into())))).collect()
        });
        for r in results {
            out.push(r?);
        }
    }
    Ok(out)
}

/// What `commit` deleted, whatever has happened to it since: removals whose id is not re-added in
/// the same commit (a move or rename re-adds it). A deleted folder is one item.
pub fn deletions_in(session: &VaultSession, commit: &CommitRecord) -> Result<Vec<DeletedItem>> {
    let Some(parent) = commit.parents.first() else { return Ok(Vec::new()) };
    let changes = session.engine().tree_diff(Some(parent), Some(&commit.root_hash))?;
    let reappeared: HashSet<&str> = changes.iter().filter(|c| c.kind == ChangeKind::Added).filter_map(|c| c.new.as_ref()?.id.as_deref()).collect();
    let deleted_at = dart_utc(&commit.ts);
    Ok(changes
        .iter()
        .filter(|c| c.kind == ChangeKind::Removed)
        .filter_map(|c| {
            let entry = c.old.as_ref()?;
            if entry.id.as_deref().is_some_and(|id| reappeared.contains(id)) {
                return None;
            }
            let mut path: Vec<String> = c.path.split('/').map(String::from).collect();
            path.pop();
            Some(DeletedItem { entry: entry.clone(), parent_path: path, deleted_at: deleted_at.clone(), ordinal: None })
        })
        .collect())
}

/// Whether the tree rooted at `head_root` holds `item` (by identity, or by content for entries
/// written before identities existed).
pub fn still_present(session: &VaultSession, item: &DeletedItem, head_root: &str) -> Result<bool> {
    let current = session.engine().lookup_path(head_root, &item.path())?;
    Ok(current.is_some_and(|c| match &item.entry.id {
        Some(id) => c.id.as_deref() == Some(id.as_str()),
        None => c.hash == item.entry.hash,
    }))
}

/// The deleted-items index of a vault.
pub struct DeletedIndex {
    session: Arc<VaultSession>,
    coverage: Mutex<Option<Coverage>>,
    progress: Mutex<Option<Coverage>>,
    revision: AtomicU64,
    running: Mutex<()>,
}

impl DeletedIndex {
    pub fn new(session: Arc<VaultSession>) -> Arc<DeletedIndex> {
        Arc::new(DeletedIndex { session, coverage: Mutex::new(None), progress: Mutex::new(None), revision: AtomicU64::new(0), running: Mutex::new(()) })
    }

    /// How much of the commit log the index covers and how long the log is, as last seen.
    pub fn coverage(&self) -> Option<Coverage> {
        *self.coverage.lock().unwrap()
    }

    /// Some while a catch-up is working through commits not indexed yet.
    pub fn progress(&self) -> Option<Coverage> {
        *self.progress.lock().unwrap()
    }

    /// Counts up each time the index gains commits, so a screen showing it knows to read again.
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }

    fn key_of(n: u64, item: &DeletedItem) -> String {
        format!("{:08x}/{}", NEWEST - n, item.key())
    }

    /// The pointer as the server has it, or None when there is none yet. A pointer whose seal
    /// does not verify is never used.
    fn trusted_pointer(&self) -> Result<Option<IndexPointer>> {
        let Some(pointer) = api(runtime().block_on(self.session.client.get_index_pointer(&self.session.vault_id, INDEX_NAME)))? else { return Ok(None) };
        let key = seals::index_pointer_key(&self.session.vault_key);
        let expected = seals::index_pointer_seal(&key, INDEX_NAME, pointer.covers_n, &pointer.covers_root, &pointer.root_hash)?;
        if expected != pointer.seal {
            return Err(Error::Format(format!("the {INDEX_NAME} index pointer failed verification")));
        }
        Ok(Some(pointer))
    }

    /// The index's root as the server has it (None when there is no index yet).
    /// The vault's root just before commit `ordinal` (the one that deleted an item): where what
    /// was deleted with it can still be found.
    pub fn root_before(&self, ordinal: u64) -> Result<String> {
        let page = api(runtime().block_on(self.session.client.commits_after(&self.session.vault_id, ordinal.saturating_sub(1), 1)))?;
        let commit = page.commits.into_iter().find(|c| c.n == ordinal).ok_or_else(|| Error::Format(format!("commit {ordinal} is not in the vault's history")))?;
        commit.record.parents.first().cloned().ok_or_else(|| Error::Format(format!("commit {ordinal} has no parent")))
    }

    pub fn current_root(&self) -> Result<Option<String>> {
        Ok(self.trusted_pointer()?.map(|p| p.root_hash))
    }

    /// Folds every commit the pointer does not cover yet into the index; one runs at a time.
    /// Whether it reached the end of the log (false: stopped, offline or failed).
    pub fn catch_up(&self, should_continue: &dyn Fn() -> bool) -> bool {
        self.catch_up_reporting(should_continue, &|_, _| {})
    }

    /// [`Self::catch_up`], telling `report` how many of the commits it found new it has read, of
    /// how many: counted from where this catch-up started, not from the first commit.
    pub fn catch_up_reporting(&self, should_continue: &dyn Fn() -> bool, report: &dyn Fn(u64, u64)) -> bool {
        let Ok(_running) = self.running.lock() else { return false };
        let result = self.catch_up_rounds(should_continue, report);
        *self.progress.lock().unwrap() = None;
        match result {
            Ok(done) => done,
            Err(e) => {
                log::warn!("index catch-up stopped: {e}");
                false
            }
        }
    }

    fn catch_up_rounds(&self, should_continue: &dyn Fn() -> bool, report: &dyn Fn(u64, u64)) -> Result<bool> {
        let client = &self.session.client;
        let vault_id = &self.session.vault_id;
        let mut first: Option<u64> = None;
        loop {
            if !should_continue() {
                return Ok(false);
            }
            let pointer = self.trusted_pointer()?;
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
            *self.progress.lock().unwrap() = Some(Coverage { covered, total: commits.total });
            *self.coverage.lock().unwrap() = Some(Coverage { covered, total: commits.total });

            let per_commit = map_concurrently(&commits.commits, |c| deletions_in(&self.session, &c.record))?;
            let mut edits: HashMap<String, Value> = HashMap::new();
            for (c, items) in commits.commits.iter().zip(&per_commit) {
                for item in items {
                    edits.insert(Self::key_of(c.n, item), serde_json::to_value(item)?);
                }
            }
            let count = edits.len();
            let mut edits: Vec<DirEdit<IndexRecord>> = edits.into_iter().map(|(k, v)| DirEdit { name: k.clone(), entry: Some(IndexRecord { k, v }) }).collect();
            edits.sort_by(|a, b| a.name.cmp(&b.name));

            let batch = self.session.engine().batch();
            let root_hash = batch.index_apply(pointer.as_ref().map(|p| p.root_hash.as_str()), edits)?.hash;
            batch.flush()?;

            let last = commits.commits.last().expect("a round has commits");
            let key = seals::index_pointer_key(&self.session.vault_key);
            let seal = seals::index_pointer_seal(&key, INDEX_NAME, last.n, &last.record.root_hash, &root_hash)?;
            match runtime().block_on(client.put_index_pointer(vault_id, INDEX_NAME, pointer.as_ref().map(|p| p.version).unwrap_or(0), last.n, &last.record.root_hash, &root_hash, &seal)) {
                Err(ApiError::IndexPointerConflict { .. }) => {
                    log::info!("index pointer moved under us; continuing from its new position");
                    continue;
                }
                other => {
                    api(other)?;
                }
            }
            self.revision.fetch_add(1, Ordering::AcqRel);
            *self.coverage.lock().unwrap() = Some(Coverage { covered: last.n, total: commits.total });
            log::info!("indexed commits {}..{} of {}: {count} deletion(s)", covered + 1, last.n, commits.total);
        }
    }

    /// Newest-first deletions, `limit` records at a time after `cursor` (None for the first
    /// page), less those back in the vault. A page can therefore hold fewer than `limit` items,
    /// or none, while `next_cursor` says there is more.
    pub fn page(&self, cursor: Option<&str>, limit: usize) -> Result<DeletedPage> {
        let Some(pointer) = self.trusted_pointer()? else { return Ok(DeletedPage::default()) };
        let records = self.session.engine().index_scan(&pointer.root_hash, cursor, limit)?;
        let head = self.session.head_root()?;
        let items = records.iter().map(DeletedItem::of).collect::<Result<Vec<_>>>()?;
        Ok(DeletedPage {
            items: self.still_gone(items, head.as_deref())?,
            next_cursor: if records.len() < limit { None } else { records.last().map(|r| r.k.clone()) },
            top: records.first().map(|r| r.k.clone()),
        })
    }

    /// `items` less those back in the vault at `head_root` (restored, or moved back).
    pub fn still_gone(&self, items: Vec<DeletedItem>, head_root: Option<&str>) -> Result<Vec<DeletedItem>> {
        let Some(head) = head_root else { return Ok(items) };
        let present = map_concurrently(&items, |item| still_present(&self.session, item, head))?;
        Ok(items.into_iter().zip(present).filter(|(_, p)| !p).map(|(i, _)| i).collect())
    }

    /// The deletions indexed since a read whose newest record was `top`: newer commits' records
    /// have smaller keys, so they are read from the start until `top` comes up. Items back at
    /// `head_root` are left out. Returns the new newest key too.
    pub fn newer_than(&self, top: Option<&str>, index_root: &str, head_root: Option<&str>) -> Result<(Vec<DeletedItem>, Option<String>)> {
        let (found, first) = self.deleted_since(top, index_root)?;
        Ok((self.still_gone(found, head_root)?, first))
    }

    /// [`Self::newer_than`] without the check against the head: every deletion indexed since
    /// `top` (all of them for None), whether or not the item is back.
    pub fn deleted_since(&self, top: Option<&str>, index_root: &str) -> Result<(Vec<DeletedItem>, Option<String>)> {
        const LIMIT: usize = 200;
        let mut found = Vec::new();
        let mut first: Option<String> = None;
        let mut after: Option<String> = None;
        'scan: loop {
            let records = self.session.engine().index_scan(index_root, after.as_deref(), LIMIT)?;
            for r in &records {
                first.get_or_insert_with(|| r.k.clone());
                if top.is_some_and(|t| r.k.as_str() >= t) {
                    break 'scan;
                }
                found.push(DeletedItem::of(r)?);
            }
            if records.len() < LIMIT {
                break;
            }
            after = records.last().map(|r| r.k.clone());
        }
        Ok((found, first.or(top.map(String::from))))
    }

    /// Looks at the server's pointer and head to see how far behind the index is.
    pub fn refresh_coverage(&self) {
        let client = &self.session.client;
        let vault_id = &self.session.vault_id;
        let (pointer, head) = runtime().block_on(async { tokio::join!(client.get_index_pointer(vault_id, INDEX_NAME), client.get_head(vault_id)) });
        let (Ok(pointer), Ok(head)) = (pointer, head) else { return };
        let covered = pointer.map(|p| p.covers_n).unwrap_or(0);
        *self.coverage.lock().unwrap() = Some(Coverage { covered, total: head.map(|h| h.seq).unwrap_or(covered) });
    }
}

pub const DELETED_JOB: &str = "deleted";
const UNIT: &str = "vault";

/// Keeps the deleted-items index up to date (`DeletedFilesJob`). One work unit, the vault: behind
/// when the confirmed head is not the one it last caught up to. Held while the device is on
/// battery or in Low Power Mode, and by the network checks.
pub struct DeletedFilesJob {
    index: Arc<DeletedIndex>,
    store: Arc<JobStore>,
    gate: Arc<dyn JobGate>,
    seen: Mutex<Option<String>>,
    /// Also brings what was deleted for good up to date, and where the server allows deleting,
    /// the references index permanent deletion works from.
    purger: Option<Arc<crate::purge::Purger>>,
}

impl DeletedFilesJob {
    /// The job with its usual gates (on the charger, not paused on a hotspot), registered with
    /// the app's scheduler.
    pub fn register(app: &VaultApp, index: Arc<DeletedIndex>, settings: Arc<crate::settings::SettingsFile<crate::settings::LocalDeviceSettings>>) -> Arc<DeletedFilesJob> {
        let gate = Arc::new(AllGates(vec![PowerGate::new(PowerPolicy::instance(), Arc::new(|| true)) as Arc<dyn JobGate>, NetworkGate::new(NetworkPolicy::instance(), settings, false)]));
        let job = Arc::new(DeletedFilesJob { index, store: app.jobs.store.clone(), gate, seen: Mutex::new(None), purger: Some(app.purger.clone()) });
        app.jobs.register(job.clone());
        job
    }
}

impl Job for DeletedFilesJob {
    fn name(&self) -> String {
        DELETED_JOB.into()
    }

    fn gate(&self) -> Arc<dyn JobGate> {
        self.gate.clone()
    }

    fn quiet_for_small_changes(&self) -> bool {
        true
    }

    fn describe(&self, _unit: &WorkUnit) -> String {
        "Looking through past commits for deleted files".into()
    }

    fn needs_run<'a>(&'a self, heads: &'a Heads, forced: bool) -> BoxFuture<'a, std::result::Result<Vec<WorkUnit>, String>> {
        Box::pin(async move {
            let Some(root) = heads.confirmed.clone() else { return Ok(Vec::new()) };
            if !forced && self.store.of(DELETED_JOB, UNIT).done_at.as_deref() == Some(root.as_str()) {
                return Ok(Vec::new());
            }
            *self.seen.lock().unwrap() = Some(root);
            let index = self.index.clone();
            runtime().spawn_blocking(move || index.refresh_coverage());
            Ok(vec![WorkUnit::new(UNIT, "Deleted files")])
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
            let purger = self.purger.clone();
            let done = tokio::task::spawn_blocking(move || {
                index.catch_up_reporting(&*should_continue, &|done, total| report(done as usize, total as usize)) && purger.is_none_or(|p| p.catch_up(&*should_continue))
            })
            .await
            .unwrap_or(false);
            (run.finish_unit)(&unit);
            if !done {
                if !run.should_continue() {
                    return Ok(());
                }
                return Err("the deleted files index could not be brought up to date".into());
            }
            self.store.finished(DELETED_JOB, UNIT, self.seen.lock().unwrap().clone(), 0);
            Ok(())
        })
    }

    fn coordination_for<'a>(&'a self, _heads: &'a Heads, _units: &'a [WorkUnit]) -> BoxFuture<'a, Option<crate::jobs::coordination::JobCoordination>> {
        Box::pin(async move { self.seen.lock().unwrap().clone().map(|seen| crate::jobs::coordination::JobCoordination::new("deleted-v1", seen)) })
    }

    fn adopt_remote_completion<'a>(&'a self, _heads: &'a Heads, _units: &'a [WorkUnit]) -> BoxFuture<'a, ()> {
        Box::pin(async move { self.store.finished(DELETED_JOB, UNIT, self.seen.lock().unwrap().clone(), 0) })
    }
}

/// What Lost & found has read of the index: the items (newest first), where reading stopped
/// (`cursor`, `exhausted`) and the newest record key (`top`), to carry on from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LostAndFoundState {
    #[serde(default)]
    pub items: Vec<DeletedItem>,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub exhausted: bool,
    #[serde(default)]
    pub top: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Cached {
    key: String,
    data: Value,
}

/// What past commits deleted inside the app's folder, and putting it back.
pub struct LostAndFound {
    pub index: Arc<DeletedIndex>,
    app_root: Vec<String>,
    cache_file: PathBuf,
    purged: Option<Arc<PurgedSet>>,
}

fn within(path: &[String], root: &[String]) -> bool {
    path.len() >= root.len() && path.iter().zip(root).all(|(a, b)| a == b)
}

impl LostAndFound {
    /// Results are cached at `<vault dir>/head_cache/lost_and_found.json`.
    pub fn new(index: Arc<DeletedIndex>, app_root: Vec<String>) -> LostAndFound {
        Self::cached_as(index, app_root, CACHE_NAME)
    }

    /// The same, cached at `<vault dir>/head_cache/<cache>.json`.
    pub fn cached_as(index: Arc<DeletedIndex>, app_root: Vec<String>, cache: &str) -> LostAndFound {
        let cache_file = index.session.dir.join("head_cache").join(format!("{cache}.json"));
        LostAndFound { index, app_root, cache_file, purged: None }
    }

    /// Leaves out what has been, or is being, deleted for good.
    pub fn with_purged(mut self, purged: Arc<PurgedSet>) -> LostAndFound {
        self.purged = Some(purged);
        self
    }

    fn in_app(&self, item: &DeletedItem) -> bool {
        within(&item.parent_path, &self.app_root)
    }

    fn hidden(&self, item: &DeletedItem) -> bool {
        self.purged.as_ref().is_some_and(|p| p.hides(item))
    }

    /// One page of the index, only deletions inside the app's folder; `cursor` is the previous
    /// page's `next_cursor`.
    pub fn page(&self, cursor: Option<&str>) -> Result<DeletedPage> {
        let mut page = self.index.page(cursor, PAGE)?;
        page.items.retain(|i| self.in_app(i));
        Ok(page)
    }

    fn cached(&self) -> Option<(String, LostAndFoundState)> {
        let saved: Cached = serde_json::from_slice(&std::fs::read(&self.cache_file).ok()?).ok()?;
        Some((saved.key, serde_json::from_value(saved.data).ok()?))
    }

    /// Lost & found as last shown, brought up to date: as saved when the head and the index are
    /// what they were; otherwise the records newer than the cached newest are read and the cached
    /// items checked against the new head, so restored ones drop out. Offline, the last one saved
    /// as it was (with no key). None when nothing is saved: read from the start.
    pub fn load(&self) -> Result<(Option<String>, Option<LostAndFoundState>)> {
        let saved = self.cached();
        let (head, index) = match self.index.session.head_root().and_then(|h| Ok((h, self.index.current_root()?))) {
            Ok(both) => both,
            Err(Error::Network(_)) => return Ok((None, saved.map(|(_, s)| s))),
            Err(e) => return Err(e),
        };
        let key = format!("{}|{}", head.as_deref().unwrap_or(""), index.as_deref().unwrap_or(""));
        let Some((saved_key, cached)) = saved else { return Ok((Some(key), None)) };
        if saved_key == key {
            return Ok((Some(key), Some(cached)));
        }
        let Some(index) = index else { return Ok((Some(key), None)) };
        let (newer, top) = self.index.newer_than(cached.top.as_deref(), &index, head.as_deref())?;
        let before = cached.items.len();
        let kept = self.index.still_gone(cached.items, head.as_deref())?;
        log::info!("lost & found brought up to date: {} newer deletion(s), {} restored since", newer.len(), before - kept.len());
        let mut items: Vec<DeletedItem> = newer.into_iter().filter(|i| self.in_app(i)).collect();
        items.extend(kept);
        let state = LostAndFoundState { items, cursor: cached.cursor, exhausted: cached.exhausted, top };
        self.save(&key, &state);
        Ok((Some(key), Some(state)))
    }

    pub fn save(&self, key: &str, state: &LostAndFoundState) {
        let write = || -> Result<()> {
            std::fs::create_dir_all(self.cache_file.parent().unwrap())?;
            let temp = self.cache_file.with_extension("json.tmp");
            std::fs::write(&temp, serde_json::to_vec(&json!({"key": key, "data": state}))?)?;
            std::fs::rename(&temp, &self.cache_file)?;
            Ok(())
        };
        if let Err(e) = write() {
            log::warn!("could not cache {CACHE_NAME}: {e}");
        }
    }

    /// Puts `items` back where they were deleted from, as one operation. A name taken since is
    /// kept alongside as "name (2)" rather than overwriting what is there. Returns their names.
    pub fn restore(&self, app: &VaultApp, items: &[DeletedItem]) -> Result<Vec<String>> {
        let mut taken_by_folder: HashMap<Vec<String>, BTreeSet<String>> = HashMap::new();
        let mut entries = Vec::new();
        let mut names = Vec::new();
        for item in items {
            if !taken_by_folder.contains_key(&item.parent_path) {
                let listing = runtime().block_on(app.best_effort_listing(&item.parent_path)).map_err(|e| Error::Format(e.to_string()))?;
                taken_by_folder.insert(item.parent_path.clone(), listing.into_iter().map(|i| i.name).collect());
            }
            let taken = taken_by_folder.get_mut(&item.parent_path).unwrap();
            let name = unique_name(item.name(), taken, item.is_dir());
            taken.insert(name.clone());
            names.push(name.clone());
            let mut entry = item.entry.clone();
            entry.name = name.clone();
            entries.push(RestoreSpec { parent: item.parent_path.clone(), name, entry: serde_json::to_value(&entry)? });
        }
        log::info!("queued restore: {} deleted item(s)", entries.len());
        app.queue.start(&restore(entries), None).map_err(|e| Error::Format(e.to_string()))?;
        Ok(names)
    }
}

/// The Lost & found screen's list (`_LostAndFoundScreenState`): what was shown last time brought
/// up to date, read further a screenful at a time, with system items left out and each item
/// shown once (its newest deletion).
pub struct LostAndFoundList {
    service: LostAndFound,
    key: Option<String>,
    pub state: LostAndFoundState,
    seen: HashSet<String>,
}

fn shows(item: &DeletedItem) -> bool {
    !is_system_item(&item.entry.name, item.is_dir())
}

impl LostAndFoundList {
    /// Starts from the cache; reads pages when there is nothing saved or too little to show.
    /// The cache keeps the items hidden for now (being deleted for good), so that they come back
    /// if that fails.
    pub fn open(service: LostAndFound) -> Result<LostAndFoundList> {
        let (key, saved) = service.load().unwrap_or_else(|e| {
            log::warn!("could not read the saved lost & found: {e}");
            (None, None)
        });
        let mut list = LostAndFoundList { service, key, state: LostAndFoundState::default(), seen: HashSet::new() };
        let had = saved.is_some();
        if let Some(saved) = saved {
            list.state = LostAndFoundState { items: Vec::new(), ..saved.clone() };
            for item in saved.items {
                if shows(&item) && list.seen.insert(item.key()) {
                    list.state.items.push(item);
                }
            }
        }
        if !had || list.items().len() < ENOUGH_FOUND {
            list.load_more()?;
        }
        Ok(list)
    }

    /// The items to show: those read so far, less any deleted for good or being deleted.
    pub fn items(&self) -> Vec<DeletedItem> {
        self.state.items.iter().filter(|i| !self.service.hidden(i)).cloned().collect()
    }

    pub fn exhausted(&self) -> bool {
        self.state.exhausted
    }

    pub fn index(&self) -> Arc<DeletedIndex> {
        self.service.index.clone()
    }

    /// Reads index pages until it has found a screenful or the index ends, then saves.
    pub fn load_more(&mut self) -> Result<()> {
        let mut found = 0;
        while !self.state.exhausted && found < ENOUGH_FOUND {
            let page = self.service.page(self.state.cursor.as_deref())?;
            if self.state.cursor.is_none() && self.state.top.is_none() {
                self.state.top = page.top.clone();
            }
            self.state.exhausted = page.next_cursor.is_none();
            self.state.cursor = page.next_cursor;
            for item in page.items {
                if shows(&item) && self.seen.insert(item.key()) {
                    if !self.service.hidden(&item) {
                        found += 1;
                    }
                    self.state.items.push(item);
                }
            }
        }
        self.save();
        Ok(())
    }

    /// Restores `items` (one, or all) as one operation and drops them from the list and cache.
    pub fn restore(&mut self, app: &VaultApp, items: &[DeletedItem]) -> Result<Vec<String>> {
        if items.is_empty() {
            return Ok(Vec::new());
        }
        let names = self.service.restore(app, items)?;
        self.state.items.retain(|i| !items.contains(i));
        self.save();
        Ok(names)
    }

    /// Drops `items` from the list and the cache (they were put back some other way).
    pub fn forget(&mut self, items: &[DeletedItem]) {
        self.state.items.retain(|i| !items.contains(i));
        self.save();
    }

    /// Deletes `items` for good as one operation: they leave the list at once and stay hidden
    /// while the operation runs; they come back if it fails.
    pub fn purge(&mut self, app: &VaultApp, items: &[DeletedItem]) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        app.purge(items)
    }

    fn save(&self) {
        if let Some(key) = &self.key {
            self.service.save(key, &self.state);
        }
    }
}
