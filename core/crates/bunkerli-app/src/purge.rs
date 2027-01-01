//! Permanent deletion: which items reference which blobs (`refs.v1`), what has been deleted for
//! good (`purged.v1`), and the deletion itself. Spec: features.md "Permanent deletion".
//!
//! `refs.v1` keys, every value `1` unless said otherwise:
//! - `o/<owner>/<manifest>` and `b/<manifest>/<owner>`: an item (its id, or `#<hash>` for entries
//!   from before identities) has had this file content in some version;
//! - `c/<manifest>` (value: chunk count), `m/<manifest>/<chunk>`, `r/<chunk>/<manifest>`: the
//!   manifest's chunks, written the first time the manifest is seen;
//! - `d/<folder hash>`: everything under this folder node has been indexed.
//!
//! `purged.v1` keys: `i/<owner>` → `{t, n}`, `h/<manifest>` → `{o}`, and `x/<commits>/<epoch>/<blob>`
//! for every blob a delete call removed (what a mirror replays).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use bunkerli_client::{ApiError, IndexPointer};
use bunkerli_core::blobs::runtime;
use bunkerli_core::tree::dir_tree::{DirEdit, IndexRecord};
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_crypto::seals;
use bunkerli_crypto::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::lost_found::{DeletedItem, dart_utc, still_present};
use crate::session::VaultSession;

pub const REFS_INDEX: &str = "refs.v1";
pub const PURGED_INDEX: &str = "purged.v1";
const COMMITS_PER_ROUND: u64 = 200;
const SCAN: usize = 500;
const DELETE_BATCH: usize = 10_000;
const ATTEMPTS: usize = 5;
/// Generated files named by the item they belong to, next to it.
pub(crate) const SIDECAR_FOLDERS: [&str; 3] = [".thumbs", ".live", ".meta"];

fn api<T>(r: bunkerli_client::ApiResult<T>) -> Result<T> {
    r.map_err(Error::from)
}

/// `x/<commits:12>/<epoch:12>/<blob>`: removed by the delete call made when the log had that
/// many commits, which moved the vault to that deletion epoch.
pub fn deletion_key(head_n: u64, epoch: u64, blob: &str) -> String {
    format!("x/{head_n:012}/{epoch:012}/{blob}")
}

/// Who a reference belongs to: the entry's identity, or for entries written before identities,
/// its content.
pub fn owner_of(entry: &TreeEntry) -> String {
    entry.id.clone().unwrap_or_else(|| format!("#{}", entry.hash))
}

fn trusted_pointer(session: &VaultSession, name: &str) -> Result<Option<IndexPointer>> {
    let Some(pointer) = api(runtime().block_on(session.client.get_index_pointer(&session.vault_id, name)))? else { return Ok(None) };
    let key = seals::index_pointer_key(&session.vault_key);
    if seals::index_pointer_seal(&key, name, pointer.covers_n, &pointer.covers_root, &pointer.root_hash)? != pointer.seal {
        return Err(Error::Format(format!("the {name} index pointer failed verification")));
    }
    Ok(Some(pointer))
}

/// Applies `edits` to the index's root and moves its pointer, covering commit `covers_n`.
fn write_index(session: &VaultSession, name: &str, pointer: Option<&IndexPointer>, edits: BTreeMap<String, Option<Value>>, covers_n: u64, covers_root: &str) -> std::result::Result<IndexPointer, ApiError> {
    let edits: Vec<DirEdit<IndexRecord>> = edits.into_iter().map(|(k, v)| DirEdit { name: k.clone(), entry: v.map(|v| IndexRecord { k, v }) }).collect();
    let batch = session.engine().batch();
    let root = batch.index_apply(pointer.map(|p| p.root_hash.as_str()), edits).map_err(|e| ApiError::Format(e.to_string()))?.hash;
    batch.flush().map_err(|e| ApiError::Format(e.to_string()))?;
    let key = seals::index_pointer_key(&session.vault_key);
    let seal = seals::index_pointer_seal(&key, name, covers_n, covers_root, &root)?;
    runtime().block_on(session.client.put_index_pointer(&session.vault_id, name, pointer.map(|p| p.version).unwrap_or(0), covers_n, covers_root, &root, &seal))
}

/// The keys under `prefix` in the index at `root`, less the prefix.
fn scan_prefix(session: &VaultSession, root: &str, prefix: &str) -> Result<Vec<String>> {
    let engine = session.engine();
    let mut out = Vec::new();
    let mut after = prefix.to_string();
    loop {
        let records = engine.index_scan(root, Some(&after), SCAN)?;
        for r in &records {
            match r.k.strip_prefix(prefix) {
                Some(rest) => out.push(rest.to_string()),
                None => return Ok(out),
            }
        }
        match records.last() {
            Some(last) if records.len() == SCAN => after = last.k.clone(),
            _ => return Ok(out),
        }
    }
}

/// Which items have referenced which blobs, over all of history.
pub struct RefsIndex {
    session: Arc<VaultSession>,
    running: Mutex<()>,
}

impl RefsIndex {
    pub fn new(session: Arc<VaultSession>) -> Arc<RefsIndex> {
        Arc::new(RefsIndex { session, running: Mutex::new(()) })
    }

    /// Folds every commit the pointer does not cover yet into the index. The pointer it ends
    /// at, or None when it was stopped.
    pub fn catch_up(&self, should_continue: &dyn Fn() -> bool) -> Result<Option<IndexPointer>> {
        let _running = self.running.lock().unwrap();
        let session = &self.session;
        loop {
            if !should_continue() {
                return Ok(None);
            }
            let pointer = trusted_pointer(session, REFS_INDEX)?;
            let covered = pointer.as_ref().map(|p| p.covers_n).unwrap_or(0);
            let commits = api(runtime().block_on(session.client.commits_after(&session.vault_id, covered, COMMITS_PER_ROUND)))?;
            let Some(last) = commits.commits.last() else { return Ok(pointer) };
            let index_root = pointer.as_ref().map(|p| p.root_hash.clone());
            let mut known = HashSet::new();
            let mut edits = BTreeMap::new();
            for c in &commits.commits {
                if !should_continue() {
                    return Ok(None);
                }
                self.walk(index_root.as_deref(), c.record.parents.first().map(String::as_str), &c.record.root_hash, &mut known, &mut edits)?;
            }
            let count = edits.len();
            match write_index(session, REFS_INDEX, pointer.as_ref(), edits.into_iter().map(|(k, v)| (k, Some(v))).collect(), last.n, &last.record.root_hash) {
                Err(ApiError::IndexPointerConflict { .. }) => continue,
                other => {
                    api(other)?;
                }
            }
            log::info!("refs index: commits {}..{} of {}, {count} record(s)", covered + 1, last.n, commits.total);
        }
    }

    fn seen(&self, index_root: Option<&str>, known: &mut HashSet<String>, key: &str) -> Result<bool> {
        if known.contains(key) {
            return Ok(true);
        }
        let found = match index_root {
            Some(root) => self.session.engine().index_get(root, key)?.is_some(),
            None => false,
        };
        if found {
            known.insert(key.to_string());
        }
        Ok(found)
    }

    /// The references a change from folder node `old` to `new` adds.
    fn walk(&self, index_root: Option<&str>, old: Option<&str>, new: &str, known: &mut HashSet<String>, out: &mut BTreeMap<String, Value>) -> Result<()> {
        if old == Some(new) {
            return Ok(());
        }
        let engine = self.session.engine();
        for d in engine.diff(old, Some(new))? {
            let Some(n) = d.new else { continue };
            match n.kind {
                EntryKind::Dir => {
                    let before = d.old.filter(|o| o.kind == EntryKind::Dir).map(|o| o.hash);
                    let marker = format!("d/{}", n.hash);
                    if before.is_none() && self.seen(index_root, known, &marker)? {
                        continue;
                    }
                    self.walk(index_root, before.as_deref(), &n.hash, known, out)?;
                    known.insert(marker.clone());
                    out.insert(marker, json!(1));
                }
                EntryKind::File => {
                    let owner = owner_of(&n);
                    let unchanged = |hash: &str| d.old.as_ref().is_some_and(|o| owner_of(o) == owner && (o.hash == hash || o.conflicts.iter().any(|v| v.hash == hash)));
                    let contents: Vec<&str> = std::iter::once(n.hash.as_str()).chain(n.conflicts.iter().map(|v| v.hash.as_str())).filter(|h| !unchanged(h)).collect();
                    for hash in contents {
                        out.insert(format!("o/{owner}/{hash}"), json!(1));
                        out.insert(format!("b/{hash}/{owner}"), json!(1));
                        let marker = format!("c/{hash}");
                        if self.seen(index_root, known, &marker)? {
                            continue;
                        }
                        let manifest = engine.read_manifest(hash)?;
                        for chunk in &manifest.chunks {
                            out.insert(format!("m/{hash}/{chunk}"), json!(1));
                            out.insert(format!("r/{chunk}/{hash}"), json!(1));
                        }
                        out.insert(marker.clone(), json!(manifest.chunks.len()));
                        known.insert(marker);
                    }
                }
                EntryKind::Index => {}
            }
        }
        Ok(())
    }
}

/// What this device knows has been permanently deleted, kept at `<vault dir>/purged.json`:
/// `owners` and `hashes` from `purged.v1` (as of `root`), and `pending`, the item keys of
/// deletions this device has started but not finished.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PurgedState {
    #[serde(default)]
    pub root: Option<String>,
    #[serde(default)]
    pub owners: BTreeSet<String>,
    #[serde(default)]
    pub hashes: BTreeSet<String>,
    #[serde(default)]
    pub pending: BTreeSet<String>,
}

pub struct PurgedSet {
    file: PathBuf,
    state: RwLock<PurgedState>,
}

impl PurgedSet {
    pub fn open(dir: &std::path::Path) -> Arc<PurgedSet> {
        let file = dir.join("purged.json");
        let state = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Arc::new(PurgedSet { file, state: RwLock::new(state) })
    }

    /// Whether `entry` is a tombstone: its item, or for an entry without one its content, has
    /// been permanently deleted.
    pub fn is_tombstone(&self, entry: &TreeEntry) -> bool {
        let state = self.state.read().unwrap();
        match &entry.id {
            Some(id) => state.owners.contains(id),
            None => state.hashes.contains(&entry.hash),
        }
    }

    /// [is_tombstone](Self::is_tombstone) for an entry known by its id and content.
    pub fn is_purged(&self, id: Option<&str>, hash: &str) -> bool {
        let state = self.state.read().unwrap();
        match id {
            Some(id) => state.owners.contains(id),
            None => state.hashes.contains(hash),
        }
    }

    /// Whether Lost & found should leave `item` out: deleted for good, or being deleted.
    pub fn hides(&self, item: &DeletedItem) -> bool {
        self.state.read().unwrap().pending.contains(&item.key()) || self.is_tombstone(&item.entry)
    }

    fn update(&self, change: impl FnOnce(&mut PurgedState)) {
        let mut state = self.state.write().unwrap();
        change(&mut state);
        let write = || -> Result<()> {
            let temp = self.file.with_extension("json.tmp");
            std::fs::write(&temp, serde_json::to_vec(&*state)?)?;
            std::fs::rename(&temp, &self.file)?;
            Ok(())
        };
        if let Err(e) = write() {
            log::warn!("could not save the permanently deleted items: {e}");
        }
    }

    pub fn mark_pending(&self, keys: impl IntoIterator<Item = String>) {
        self.update(|s| s.pending.extend(keys));
    }

    pub fn clear_pending(&self, keys: &[String]) {
        self.update(|s| {
            for k in keys {
                s.pending.remove(k);
            }
        });
    }

    /// Reads `purged.v1` again when its root is not the one last read. Whether anything changed.
    pub fn refresh(&self, session: &VaultSession) -> Result<bool> {
        let pointer = trusted_pointer(session, PURGED_INDEX)?;
        let root = pointer.map(|p| p.root_hash);
        if root == self.state.read().unwrap().root {
            return Ok(false);
        }
        let (mut owners, mut hashes) = (BTreeSet::new(), BTreeSet::new());
        if let Some(root) = &root {
            owners.extend(scan_prefix(session, root, "i/")?);
            hashes.extend(scan_prefix(session, root, "h/")?);
        }
        self.update(|s| {
            s.root = root;
            s.owners = owners;
            s.hashes = hashes;
        });
        Ok(true)
    }
}

/// What one deletion removed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PurgeReport {
    pub items: usize,
    pub blobs: u64,
    pub bytes: u64,
    /// Items left alone because they were back in the vault (restored on another device).
    pub kept: usize,
}

/// Permanently deletes Lost & found items.
pub struct Purger {
    session: Arc<VaultSession>,
    pub refs: Arc<RefsIndex>,
    pub purged: Arc<PurgedSet>,
}

impl Purger {
    pub fn new(session: Arc<VaultSession>) -> Arc<Purger> {
        let purged = PurgedSet::open(&session.dir);
        Arc::new(Purger { refs: RefsIndex::new(session.clone()), session, purged })
    }

    /// Learns what other devices deleted for good and, where the server allows deleting, brings
    /// the references index up to date. Whether it got to the end.
    pub fn catch_up(&self, should_continue: &dyn Fn() -> bool) -> bool {
        let result = self.purged.refresh(&self.session).and_then(|_| {
            if !self.allowed()? {
                return Ok(true);
            }
            Ok(self.refs.catch_up(should_continue)?.is_some())
        });
        result.unwrap_or_else(|e| {
            log::warn!("permanent deletion indexes stopped: {e}");
            false
        })
    }

    /// Whether the server lets this vault delete blobs.
    pub fn allowed(&self) -> Result<bool> {
        Ok(api(runtime().block_on(self.session.client.blob_config(&self.session.vault_id)))?.allow_delete)
    }

    /// Deletes `items` for good: the blobs only they ever referenced leave the server and every
    /// version of them becomes a tombstone. Items back in the vault at the head are left alone.
    pub fn purge(&self, items: &[DeletedItem]) -> Result<PurgeReport> {
        let session = &self.session;
        let config = api(runtime().block_on(session.client.blob_config(&session.vault_id)))?;
        if !config.allow_delete {
            return Err(Error::Format("this server does not allow permanent deletion".into()));
        }
        let mut epoch = config.delete_epoch;
        let mut written: BTreeSet<String> = BTreeSet::new();
        let mut report = PurgeReport::default();
        for _ in 0..ATTEMPTS {
            let Some(refs) = self.refs.catch_up(&|| true)? else { return Err(Error::Format("stopped".into())) };
            let (head_n, head_root) = (refs.covers_n, refs.covers_root.clone());

            let mut kept = 0;
            let mut owners: BTreeSet<String> = BTreeSet::new();
            let mut names: BTreeMap<String, String> = BTreeMap::new();
            for item in items {
                if still_present(session, item, &head_root)? {
                    kept += 1;
                    continue;
                }
                for (owner, name) in self.owners_of(item, &head_root)? {
                    names.entry(owner.clone()).or_insert(name);
                    owners.insert(owner);
                }
            }

            let (manifests, chunks) = self.unreferenced(&refs.root_hash, &owners, &head_root)?;
            self.record(&owners, &names, &refs.root_hash, &mut written, head_n, &head_root)?;

            let doomed: Vec<String> = manifests.iter().chain(chunks.iter()).cloned().collect();
            let mut moved = false;
            for batch in doomed.chunks(DELETE_BATCH) {
                match runtime().block_on(session.client.delete_blobs(&session.vault_id, batch, head_n, epoch)) {
                    Ok(done) => {
                        epoch = done.delete_epoch;
                        if done.deleted > 0 {
                            self.record_deleted(batch, head_n, &head_root, epoch)?;
                        }
                        report.blobs += done.deleted;
                        report.bytes += done.bytes;
                    }
                    Err(ApiError::HeadMoved { .. }) => {
                        moved = true;
                        break;
                    }
                    Err(ApiError::DeleteEpochChanged { epoch: now, .. }) => {
                        epoch = now;
                        moved = true;
                        break;
                    }
                    Err(e) => return Err(e.into()),
                }
            }
            if moved {
                log::info!("permanent deletion: the vault moved on, working it out again");
                continue;
            }
            self.purged.refresh(session)?;
            report.items = items.len() - kept;
            report.kept = kept;
            log::info!("permanently deleted {} item(s): {} blob(s), {} bytes; {kept} back in the vault were kept", report.items, report.blobs, report.bytes);
            return Ok(report);
        }
        Err(Error::Network("the vault kept changing while the items were being deleted; try again".into()))
    }

    /// After a commit was refused because blobs were deleted since this device last checked:
    /// makes sure everything the change from `parent` to `root` adds is still on the server. An
    /// entry whose content is gone (another device deleted it for good meanwhile) becomes a
    /// tombstone, as if it had been part of that deletion, so the change can still land.
    pub fn revalidate(&self, parent: Option<&str>, root: &str) -> Result<usize> {
        let session = &self.session;
        self.purged.refresh(session)?;
        let engine = session.engine();
        let mut files = Vec::new();
        let mut folders = Vec::new();
        for change in engine.tree_diff(parent, Some(root))? {
            let Some(entry) = change.new else { continue };
            match entry.kind {
                EntryKind::File => files.push(entry),
                EntryKind::Dir => folders.push(entry.hash),
                EntryKind::Index => {}
            }
        }
        while let Some(folder) = folders.pop() {
            for entry in engine.read_dir(&folder)? {
                match entry.kind {
                    EntryKind::File => files.push(entry),
                    EntryKind::Dir => folders.push(entry.hash),
                    EntryKind::Index => {}
                }
            }
        }
        files.retain(|f| !self.purged.is_tombstone(f));
        let manifests: Vec<String> = files.iter().map(|f| f.hash.clone()).collect::<BTreeSet<_>>().into_iter().collect();
        let present = session.vault.blobs.existing(&manifests)?;
        let mut broken: BTreeSet<String> = manifests.iter().filter(|m| !present.contains(*m)).cloned().collect();
        for m in manifests.iter().filter(|m| present.contains(*m)) {
            let chunks = engine.read_manifest(m)?.chunks;
            let have = session.vault.blobs.existing(&chunks)?;
            if chunks.iter().any(|c| !have.contains(c)) {
                broken.insert(m.clone());
            }
        }
        let gone: Vec<&TreeEntry> = files.iter().filter(|f| broken.contains(&f.hash)).collect();
        if gone.is_empty() {
            return Ok(0);
        }
        let when = dart_utc(&chrono::Utc::now().to_rfc3339());
        let mut edits: BTreeMap<String, Option<Value>> = BTreeMap::new();
        for f in &gone {
            let owner = owner_of(f);
            edits.insert(format!("i/{owner}"), Some(json!({"t": when, "n": f.name})));
            edits.insert(format!("h/{}", f.hash), Some(json!({"o": owner})));
        }
        loop {
            let pointer = trusted_pointer(session, PURGED_INDEX)?;
            let (covers_n, covers_root) = match &pointer {
                Some(p) => (p.covers_n, p.covers_root.clone()),
                None => {
                    let total = api(runtime().block_on(session.client.commits_after(&session.vault_id, 0, 1)))?.total;
                    let last = api(runtime().block_on(session.client.commits_after(&session.vault_id, total.saturating_sub(1), 1)))?;
                    let Some(c) = last.commits.first() else { return Err(Error::Format("the vault has no commits".into())) };
                    (c.n, c.record.root_hash.clone())
                }
            };
            match write_index(session, PURGED_INDEX, pointer.as_ref(), edits.clone(), covers_n, &covers_root) {
                Err(ApiError::IndexPointerConflict { .. }) => continue,
                other => {
                    api(other)?;
                    break;
                }
            }
        }
        self.purged.refresh(session)?;
        log::warn!("{} item(s) of a pending change were deleted for good on another device; they are kept as tombstones", gone.len());
        Ok(gone.len())
    }

    /// The item, everything inside it when it is a folder (as it was deleted), and the files
    /// generated for each of them next to it, with their names.
    fn owners_of(&self, item: &DeletedItem, head_root: &str) -> Result<Vec<(String, String)>> {
        let engine = self.session.engine();
        let mut out = vec![(owner_of(&item.entry), item.entry.name.clone())];
        let mut folders = if item.is_dir() { vec![item.entry.hash.clone()] } else { Vec::new() };
        while let Some(folder) = folders.pop() {
            for entry in engine.read_dir(&folder)? {
                if entry.kind == EntryKind::Dir {
                    folders.push(entry.hash.clone());
                }
                out.push((owner_of(&entry), entry.name.clone()));
            }
        }
        let ids: HashSet<String> = out.iter().filter(|(o, _)| !o.starts_with('#')).map(|(o, _)| o.clone()).collect();
        let mut roots = vec![head_root.to_string()];
        if let Some(n) = item.ordinal.filter(|n| *n > 0) {
            let before = api(runtime().block_on(self.session.client.commits_after(&self.session.vault_id, n - 1, 1)))?;
            roots.extend(before.commits.first().and_then(|c| c.record.parents.first().cloned()));
        }
        for root in roots {
            for folder in SIDECAR_FOLDERS {
                let mut path = item.parent_path.clone();
                path.push(folder.to_string());
                let Some(dir) = engine.lookup_path(&root, &path)? else { continue };
                if dir.kind != EntryKind::Dir {
                    continue;
                }
                for entry in engine.read_dir(&dir.hash)? {
                    let stem = entry.name.split('.').next().unwrap_or_default();
                    if ids.contains(stem) {
                        out.push((owner_of(&entry), entry.name.clone()));
                    }
                }
            }
        }
        Ok(out)
    }

    /// The manifests only `owners` ever had and that the head does not hold, and the chunks only
    /// those manifests hold.
    fn unreferenced(&self, refs_root: &str, owners: &BTreeSet<String>, head_root: &str) -> Result<(BTreeSet<String>, BTreeSet<String>)> {
        let session = &self.session;
        let mut candidates = BTreeSet::new();
        for owner in owners {
            candidates.extend(scan_prefix(session, refs_root, &format!("o/{owner}/"))?);
        }
        if candidates.is_empty() {
            return Ok(Default::default());
        }
        let live = self.files_at(head_root)?;
        let mut manifests = BTreeSet::new();
        for m in candidates {
            if live.contains(&m) {
                continue;
            }
            if scan_prefix(session, refs_root, &format!("b/{m}/"))?.iter().all(|o| owners.contains(o)) {
                manifests.insert(m);
            }
        }
        let mut chunks = BTreeSet::new();
        for m in &manifests {
            for c in scan_prefix(session, refs_root, &format!("m/{m}/"))? {
                if !chunks.contains(&c) && scan_prefix(session, refs_root, &format!("r/{c}/"))?.iter().all(|other| manifests.contains(other)) {
                    chunks.insert(c);
                }
            }
        }
        Ok((manifests, chunks))
    }

    /// Every file's content at the head: what must stay whatever the index says.
    fn files_at(&self, root: &str) -> Result<HashSet<String>> {
        let engine = self.session.engine();
        let mut files = HashSet::new();
        let mut pending = vec![root.to_string()];
        while !pending.is_empty() {
            let mut next = Vec::new();
            for entries in engine.read_dirs(&pending)? {
                for entry in entries {
                    match entry.kind {
                        EntryKind::Dir => next.push(entry.hash),
                        EntryKind::File => {
                            files.extend(entry.conflicts.into_iter().map(|v| v.hash));
                            files.insert(entry.hash);
                        }
                        EntryKind::Index => {}
                    }
                }
            }
            pending = next;
        }
        Ok(files)
    }

    /// Writes `owners` (and every content they had) to `purged.v1`, taking back what an earlier
    /// attempt wrote for owners no longer in the set.
    fn record(&self, owners: &BTreeSet<String>, names: &BTreeMap<String, String>, refs_root: &str, written: &mut BTreeSet<String>, head_n: u64, head_root: &str) -> Result<()> {
        let session = &self.session;
        let when = dart_utc(&chrono::Utc::now().to_rfc3339());
        let mut edits: BTreeMap<String, Option<Value>> = BTreeMap::new();
        for gone in written.difference(owners) {
            edits.insert(format!("i/{gone}"), None);
            for m in scan_prefix(session, refs_root, &format!("o/{gone}/"))? {
                edits.insert(format!("h/{m}"), None);
            }
        }
        if owners.is_empty() && edits.is_empty() {
            return Ok(());
        }
        for owner in owners {
            edits.insert(format!("i/{owner}"), Some(json!({"t": when, "n": names.get(owner)})));
            for m in scan_prefix(session, refs_root, &format!("o/{owner}/"))? {
                edits.insert(format!("h/{m}"), Some(json!({"o": owner})));
            }
        }
        self.write_purged(edits, head_n, head_root)?;
        *written = owners.clone();
        Ok(())
    }

    /// Notes which blobs one delete call removed, keyed by the commit count it was made at and
    /// the epoch it produced, so a mirror replaying the log removes them at the same point.
    fn record_deleted(&self, blobs: &[String], head_n: u64, head_root: &str, epoch: u64) -> Result<()> {
        let edits = blobs.iter().map(|h| (deletion_key(head_n, epoch, h), Some(json!(1)))).collect();
        self.write_purged(edits, head_n, head_root)
    }

    fn write_purged(&self, edits: BTreeMap<String, Option<Value>>, head_n: u64, head_root: &str) -> Result<()> {
        let session = &self.session;
        loop {
            let pointer = trusted_pointer(session, PURGED_INDEX)?;
            let (covers_n, covers_root) = match &pointer {
                Some(p) if p.covers_n > head_n => (p.covers_n, p.covers_root.clone()),
                _ => (head_n, head_root.to_string()),
            };
            match write_index(session, PURGED_INDEX, pointer.as_ref(), edits.clone(), covers_n, &covers_root) {
                Err(ApiError::IndexPointerConflict { .. }) => continue,
                other => return api(other).map(|_| ()),
            }
        }
    }
}
