//! Each vault's commit history, and the rules a commit or rollback must pass ([`CommitLog`]), over
//! a [`CommitStorage`]: files here ([`FileCommits`]) or Postgres (`crate::pg::commits`).
//!
//! [`FileCommits`] keeps one append-only JSONL log per vault, `<Root>/<vault>/commits.log`. Appends
//! and rollbacks of a vault are serialized under its lock and fsynced before they return. Once the
//! log reaches `Storage:LogSegmentBytes` it is copied whole into
//! `<BlobRoot>/<vault>/log/<first ordinal>.log` and emptied; a crash between the two leaves the log
//! equal to the newest segment, which the next load empties. Heads and loaded histories are cached
//! up to `Storage:CommitCacheLimit` commits; a vault's entry is only filled, changed or dropped under
//! its lock, and dropping takes other vaults' locks without waiting.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::deletions::Deletions;
use crate::formats;
use crate::stripes::Stripes;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CommitRecord {
    pub ts: String,
    pub root_hash: String,
    #[serde(default)]
    pub parents: Option<Vec<String>>,
    #[serde(default)]
    pub seq: i64,
    #[serde(default)]
    pub prev: Option<String>,
    #[serde(default)]
    pub seal: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl CommitRecord {
    pub fn effective_parents(&self) -> &[String] {
        self.parents.as_deref().unwrap_or(&[])
    }
}

/// The most parents a commit may name; a merge joins the heads of a few devices.
pub const MAX_PARENTS: usize = 64;

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Success,
    ParentMismatch,
    UnknownParent,
    InvalidHash,
    InvalidParents,
    InvalidNote,
    DeleteEpochChanged,
    VaultNotFound,
    UnknownRootHash,
}

pub struct AppendResult {
    pub outcome: Outcome,
    pub head: Option<Arc<CommitRecord>>,
}

/// Where commits are kept. Commits only ever append, so a count read once still bounds a range read
/// later; anything that must not race another append goes through [`CommitStorage::lock`].
pub trait CommitStorage: Send + Sync {
    fn head(&self, vault: &str) -> Result<Option<Arc<CommitRecord>>>;
    fn count(&self, vault: &str) -> Result<i64>;
    /// Commits `start..end` (0-based ordinals), oldest first.
    fn range(&self, vault: &str, start: i64, end: i64) -> Result<Vec<Arc<CommitRecord>>>;
    /// The leaf commits: those whose root no later commit names as a parent.
    fn heads(&self, vault: &str) -> Result<Vec<Arc<CommitRecord>>>;
    /// The vault, with every other append (and lock) of it kept out until the guard is dropped.
    fn lock<'a>(&'a self, vault: &'a str) -> Result<Box<dyn LockedLog + 'a>>;
}

pub trait LockedLog {
    fn head(&self) -> Result<Option<Arc<CommitRecord>>>;
    fn count(&self) -> Result<i64>;
    /// Whether every one of `roots` is the root of some commit of the vault.
    fn knows(&self, roots: &[String]) -> Result<bool>;
    /// Appends `record`, durably, as the newest commit.
    fn append(&mut self, record: CommitRecord) -> Result<Arc<CommitRecord>>;
}

pub struct CommitLog {
    storage: Arc<dyn CommitStorage>,
    clock: crate::time::Clock,
}

impl CommitLog {
    pub fn new(storage: Arc<dyn CommitStorage>, clock: crate::time::Clock) -> Self {
        Self { storage, clock }
    }

    pub fn head(&self, vault: &str) -> Result<Option<Arc<CommitRecord>>> {
        self.storage.head(vault)
    }

    /// Appends a commit. `parents` must be empty (the first commit) or each must be some earlier
    /// commit's root in this vault; `seq` must follow the log's physical tail; with deletions, a vault
    /// that has had one only takes a commit built against its current epoch.
    #[allow(clippy::too_many_arguments)]
    pub fn append(
        &self,
        vault: &str,
        parents: Vec<String>,
        root_hash: String,
        seq: i64,
        seal: String,
        deletions: Option<&dyn Deletions>,
        delete_epoch: Option<i64>,
        note: Option<String>,
    ) -> Result<AppendResult> {
        if !formats::is_hash(&root_hash) || !formats::is_hash(&seal) || parents.iter().any(|p| !formats::is_hash(p)) {
            return Ok(AppendResult { outcome: Outcome::InvalidHash, head: None });
        }
        if !formats::is_note(note.as_deref()) {
            return Ok(AppendResult { outcome: Outcome::InvalidNote, head: None });
        }
        if parents.len() > MAX_PARENTS || parents.iter().collect::<std::collections::HashSet<_>>().len() != parents.len() {
            return Ok(AppendResult { outcome: Outcome::InvalidParents, head: None });
        }
        let mut log = self.storage.lock(vault)?;
        let head = log.head()?;
        let head_seq = head.as_ref().map_or(0, |h| h.seq);
        if seq != head_seq + 1 {
            tracing::warn!(vault = %vault, seq, head_seq, "commit rejected: sequence does not follow the head");
            return Ok(AppendResult { outcome: Outcome::ParentMismatch, head });
        }
        if let Some(deletions) = deletions {
            let epoch = deletions.epoch(vault)?;
            if epoch > 0 && delete_epoch != Some(epoch) {
                return Ok(AppendResult { outcome: Outcome::DeleteEpochChanged, head });
            }
        }
        let known = if parents.is_empty() { log.count()? == 0 } else { log.knows(&parents)? };
        if !known {
            return Ok(AppendResult { outcome: Outcome::UnknownParent, head });
        }
        let record = CommitRecord {
            ts: crate::time::format_utc(self.clock.now()),
            root_hash,
            parents: Some(parents),
            seq,
            prev: head.as_ref().and_then(|h| h.seal.clone()),
            seal: Some(seal),
            note,
        };
        let record = log.append(record)?;
        tracing::info!(vault = %vault, root = %record.root_hash, seq = record.seq, "committed");
        Ok(AppendResult { outcome: Outcome::Success, head: Some(record) })
    }

    /// A pointer swap: appends a commit whose root is a prior root of this vault.
    pub fn rollback(&self, vault: &str, target: String, seq: i64, seal: String) -> Result<AppendResult> {
        if !formats::is_hash(&target) || !formats::is_hash(&seal) {
            return Ok(AppendResult { outcome: Outcome::InvalidHash, head: None });
        }
        let mut log = self.storage.lock(vault)?;
        let Some(head) = log.head()? else {
            return Ok(AppendResult { outcome: Outcome::VaultNotFound, head: None });
        };
        if !log.knows(std::slice::from_ref(&target))? {
            return Ok(AppendResult { outcome: Outcome::UnknownRootHash, head: Some(head) });
        }
        if seq != head.seq + 1 {
            return Ok(AppendResult { outcome: Outcome::ParentMismatch, head: Some(head) });
        }
        let record = CommitRecord {
            ts: crate::time::format_utc(self.clock.now()),
            root_hash: target,
            parents: Some(vec![head.root_hash.clone()]),
            seq,
            prev: head.seal.clone(),
            seal: Some(seal),
            note: None,
        };
        let record = log.append(record)?;
        tracing::info!(vault = %vault, root = %record.root_hash, seq = record.seq, "committed");
        Ok(AppendResult { outcome: Outcome::Success, head: Some(record) })
    }

    pub fn heads(&self, vault: &str) -> Result<Vec<Arc<CommitRecord>>> {
        self.storage.heads(vault)
    }

    /// Runs `action` with the vault's lock held, given how many commits the log has.
    pub fn with_head_locked<T>(&self, vault: &str, action: impl FnOnce(i64) -> Result<T>) -> Result<T> {
        let log = self.storage.lock(vault)?;
        let count = log.count()?;
        let result = action(count);
        drop(log);
        result
    }

    /// One page of history, newest first; `cursor` counts commits from the newest.
    pub fn history_page(&self, vault: &str, cursor: i64, limit: i64) -> Result<(Vec<Arc<CommitRecord>>, Option<i64>)> {
        let total = self.storage.count(vault)?;
        let end = total - cursor.max(0);
        if end <= 0 || limit <= 0 {
            return Ok((Vec::new(), (end > 0).then_some(cursor)));
        }
        let start = (end - limit).max(0);
        let mut page = self.storage.range(vault, start, end)?;
        page.reverse();
        let next = (start > 0).then_some(cursor + page.len() as i64);
        Ok((page, next))
    }

    /// Commits oldest first after ordinal `after`, and the total count.
    pub fn after(&self, vault: &str, after: i64, limit: i64) -> Result<(Vec<Arc<CommitRecord>>, i64)> {
        let total = self.storage.count(vault)?;
        let start = after.clamp(0, total);
        let end = (start + limit.max(0)).min(total);
        let page = if end > start { self.storage.range(vault, start, end)? } else { Vec::new() };
        Ok((page, total))
    }

    pub fn by_ordinal(&self, vault: &str, ordinal: i64) -> Result<Option<Arc<CommitRecord>>> {
        if ordinal < 1 {
            return Ok(None);
        }
        Ok(self.after(vault, ordinal - 1, 1)?.0.into_iter().next())
    }
}

#[derive(Default)]
struct LoadedLog {
    all: Vec<Arc<CommitRecord>>,
    roots: HashSet<String>,
    heads: Vec<Arc<CommitRecord>>,
}

impl LoadedLog {
    fn add(&mut self, record: Arc<CommitRecord>) {
        self.roots.insert(record.root_hash.clone());
        let parents = record.effective_parents();
        if !parents.is_empty() {
            self.heads.retain(|h| !parents.contains(&h.root_hash));
        }
        self.heads.push(record.clone());
        self.all.push(record);
    }
}

#[derive(Default)]
struct CachedVault {
    head: Option<Arc<CommitRecord>>,
    log: Option<LoadedLog>,
    counted: i64,
    last_used: u64,
}

pub struct FileCommits {
    root: PathBuf,
    blob_root: PathBuf,
    segment_bytes: i64,
    cache_limit: i64,
    gates: Stripes,
    vaults: Mutex<HashMap<String, CachedVault>>,
    cached: AtomicI64,
    tick: AtomicU64,
}

impl FileCommits {
    pub fn new(options: &crate::config::StorageOptions) -> Self {
        Self {
            root: options.root.clone(),
            blob_root: options.blob_root.clone(),
            segment_bytes: options.log_segment_bytes,
            cache_limit: options.commit_cache_limit.max(1),
            gates: Stripes::new(1024),
            vaults: Mutex::new(HashMap::new()),
            cached: AtomicI64::new(0),
            tick: AtomicU64::new(0),
        }
    }

    fn log_path(&self, vault: &str) -> PathBuf {
        self.root.join(vault).join("commits.log")
    }

    fn segments_dir(&self, vault: &str) -> PathBuf {
        self.blob_root.join(vault).join("log")
    }

    fn segments(&self, vault: &str) -> Vec<(i64, PathBuf)> {
        let Ok(entries) = fs::read_dir(self.segments_dir(vault)) else { return Vec::new() };
        let mut list: Vec<(i64, PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                if path.extension()? != "log" {
                    return None;
                }
                let first = path.file_stem()?.to_str()?.parse().ok()?;
                Some((first, path))
            })
            .collect();
        list.sort_by_key(|(first, _)| *first);
        list
    }

    fn touch(&self) -> u64 {
        self.tick.fetch_add(1, Ordering::Relaxed)
    }

    fn cached_head(&self, vault: &str) -> Option<Arc<CommitRecord>> {
        let tick = self.touch();
        let mut vaults = self.vaults.lock().unwrap();
        let entry = vaults.get_mut(vault)?;
        entry.last_used = tick;
        entry.head.clone()
    }

    fn head_locked(&self, vault: &str) -> Result<Option<Arc<CommitRecord>>> {
        if let Some(head) = self.cached_head(vault) {
            return Ok(Some(head));
        }
        let mut line = read_last_line(&self.log_path(vault))?;
        if line.is_none()
            && let Some((_, newest)) = self.segments(vault).last()
        {
            line = read_last_line(newest)?;
        }
        let Some(line) = line else { return Ok(None) };
        let record = Arc::new(parse(&line)?);
        self.update(vault, |entry| entry.head = Some(record.clone()));
        Ok(Some(record))
    }

    /// Changes the vault's entry (under its lock) and drops other vaults if over the limit.
    fn update(&self, vault: &str, change: impl FnOnce(&mut CachedVault)) {
        let tick = self.touch();
        let over = {
            let mut vaults = self.vaults.lock().unwrap();
            let entry = vaults.entry(vault.to_string()).or_default();
            change(entry);
            entry.last_used = tick;
            let size = entry.log.as_ref().map_or(1, |l| l.all.len() as i64).max(1);
            let total = self.cached.fetch_add(size - entry.counted, Ordering::Relaxed) + size - entry.counted;
            entry.counted = size;
            total > self.cache_limit
        };
        if over {
            self.trim(vault);
        }
    }

    fn trim(&self, current: &str) {
        let target = self.cache_limit - self.cache_limit / 10;
        let mut by_age: Vec<(u64, String)> = {
            let vaults = self.vaults.lock().unwrap();
            vaults.iter().map(|(k, v)| (v.last_used, k.clone())).collect()
        };
        by_age.sort();
        for (_, vault) in by_age {
            if self.cached.load(Ordering::Relaxed) <= target {
                return;
            }
            if vault == current {
                continue;
            }
            let Some(_gate) = self.gates.try_lock(&vault) else { continue };
            if let Some(dropped) = self.vaults.lock().unwrap().remove(&vault) {
                self.cached.fetch_sub(dropped.counted, Ordering::Relaxed);
            }
        }
    }

    /// Runs `read` over the vault's loaded history; call with the vault's lock held.
    fn with_loaded<T>(&self, vault: &str, read: impl FnOnce(&LoadedLog) -> T) -> Result<T> {
        {
            let tick = self.touch();
            let mut vaults = self.vaults.lock().unwrap();
            if let Some(entry) = vaults.get_mut(vault)
                && let Some(log) = &entry.log
            {
                entry.last_used = tick;
                return Ok(read(log));
            }
        }
        let loaded = self.load(vault)?;
        let result = read(&loaded);
        self.update(vault, |entry| {
            if entry.head.is_none() {
                entry.head = loaded.all.last().cloned();
            }
            entry.log = Some(loaded);
        });
        Ok(result)
    }

    fn load(&self, vault: &str) -> Result<LoadedLog> {
        let mut list = LoadedLog::default();
        let segments = self.segments(vault);
        for (first, path) in &segments {
            if *first != list.all.len() as i64 + 1 {
                bail!("commit log segment {} starts at {first}, expected {}", path.display(), list.all.len() + 1);
            }
            add_lines(&mut list, &fs::read(path)?)?;
        }
        let log_path = self.log_path(vault);
        if log_path.exists() {
            let log = fs::read(&log_path)?;
            let leftover = !log.is_empty() && segments.last().map(|(_, p)| fs::read(p)).transpose()?.is_some_and(|n| n == log);
            if leftover {
                truncate(&log_path)?;
            } else {
                add_lines(&mut list, &log)?;
            }
        }
        Ok(list)
    }

    fn commit(&self, vault: &str, record: CommitRecord) -> Result<Arc<CommitRecord>> {
        fs::create_dir_all(self.root.join(vault))?;
        let mut line = serde_json::to_vec(&record)?;
        line.push(b'\n');
        let mut file = OpenOptions::new().create(true).append(true).open(self.log_path(vault))?;
        file.write_all(&line)?;
        file.sync_all()?;
        let record = Arc::new(record);
        self.update(vault, |entry| {
            entry.head = Some(record.clone());
            if let Some(log) = &mut entry.log {
                log.add(record.clone());
            }
        });
        self.segment_if_full(vault)?;
        Ok(record)
    }

    fn segment_if_full(&self, vault: &str) -> Result<()> {
        let log_path = self.log_path(vault);
        if self.segment_bytes <= 0 || fs::metadata(&log_path).map(|m| m.len() as i64).unwrap_or(0) < self.segment_bytes {
            return Ok(());
        }
        let bytes = fs::read(&log_path)?;
        let lines = bytes.iter().filter(|&&b| b == b'\n').count() as i64;
        let total = self.with_loaded(vault, |log| log.all.len() as i64)?;
        let first = total - lines + 1;
        let directory = self.segments_dir(vault);
        fs::create_dir_all(&directory)?;
        let path = directory.join(format!("{first:012}.log"));
        let temp = directory.join(format!(".tmp-{}", uuid::Uuid::now_v7().simple()));
        let result = (|| -> Result<()> {
            let mut file = File::create_new(&temp)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            fs::rename(&temp, &path)?;
            crate::blobs::sync_directory(&directory)
        })();
        let _ = fs::remove_file(&temp);
        result?;
        truncate(&log_path)?;
        tracing::info!(vault = %vault, first, count = lines, "moved commits to a log segment");
        Ok(())
    }

}

impl CommitStorage for FileCommits {
    /// One tail read when not cached.
    fn head(&self, vault: &str) -> Result<Option<Arc<CommitRecord>>> {
        if let Some(head) = self.cached_head(vault) {
            return Ok(Some(head));
        }
        let _gate = self.gates.lock(vault);
        self.head_locked(vault)
    }

    fn count(&self, vault: &str) -> Result<i64> {
        let _gate = self.gates.lock(vault);
        self.with_loaded(vault, |log| log.all.len() as i64)
    }

    fn range(&self, vault: &str, start: i64, end: i64) -> Result<Vec<Arc<CommitRecord>>> {
        let _gate = self.gates.lock(vault);
        self.with_loaded(vault, |log| {
            let total = log.all.len() as i64;
            let (start, end) = (start.clamp(0, total), end.clamp(0, total));
            log.all[start as usize..end.max(start) as usize].to_vec()
        })
    }

    fn heads(&self, vault: &str) -> Result<Vec<Arc<CommitRecord>>> {
        let _gate = self.gates.lock(vault);
        self.with_loaded(vault, |log| log.heads.clone())
    }

    fn lock<'a>(&'a self, vault: &'a str) -> Result<Box<dyn LockedLog + 'a>> {
        Ok(Box::new(LockedFile { commits: self, vault, _gate: self.gates.lock(vault) }))
    }
}

struct LockedFile<'a> {
    commits: &'a FileCommits,
    vault: &'a str,
    _gate: MutexGuard<'a, ()>,
}

impl LockedLog for LockedFile<'_> {
    fn head(&self) -> Result<Option<Arc<CommitRecord>>> {
        self.commits.head_locked(self.vault)
    }

    fn count(&self) -> Result<i64> {
        self.commits.with_loaded(self.vault, |log| log.all.len() as i64)
    }

    fn knows(&self, roots: &[String]) -> Result<bool> {
        self.commits.with_loaded(self.vault, |log| roots.iter().all(|r| log.roots.contains(r)))
    }

    fn append(&mut self, record: CommitRecord) -> Result<Arc<CommitRecord>> {
        self.commits.commit(self.vault, record)
    }
}

pub(crate) fn parse(line: &str) -> Result<CommitRecord> {
    let mut record: CommitRecord = serde_json::from_str(line).context("commit log line")?;
    record.ts = crate::time::normalize(&record.ts);
    Ok(record)
}

fn add_lines(list: &mut LoadedLog, bytes: &[u8]) -> Result<()> {
    for line in std::str::from_utf8(bytes)?.split('\n') {
        if !line.is_empty() {
            list.add(Arc::new(parse(line)?));
        }
    }
    Ok(())
}

fn truncate(path: &std::path::Path) -> Result<()> {
    let file = OpenOptions::new().write(true).truncate(true).open(path)?;
    file.sync_all()?;
    Ok(())
}

/// The last line of an append-only file, read backward from the end in 4 KiB chunks.
fn read_last_line(path: &std::path::Path) -> Result<Option<String>> {
    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let length = file.metadata()?.len();
    let mut position = length;
    let mut reversed = Vec::new();
    let mut saw_content = false;
    let mut buffer = [0u8; 4096];
    while position > 0 {
        let take = position.min(4096);
        position -= take;
        file.seek(SeekFrom::Start(position))?;
        file.read_exact(&mut buffer[..take as usize])?;
        for &b in buffer[..take as usize].iter().rev() {
            if b == b'\n' {
                if !saw_content {
                    continue;
                }
                reversed.reverse();
                return Ok(Some(String::from_utf8(reversed)?));
            }
            saw_content = true;
            reversed.push(b);
        }
    }
    if reversed.is_empty() {
        return Ok(None);
    }
    reversed.reverse();
    Ok(Some(String::from_utf8(reversed)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(n: i64) -> String {
        format!("{n:064x}")
    }

    fn log(dir: &std::path::Path, segment_bytes: i64, cache_limit: i64) -> CommitLog {
        let options = crate::config::StorageOptions {
            log_segment_bytes: segment_bytes,
            commit_cache_limit: cache_limit,
            ..crate::config::StorageOptions::local(dir)
        };
        CommitLog::new(Arc::new(FileCommits::new(&options)), crate::time::Clock::default())
    }

    fn next(log: &CommitLog, vault: &str, n: i64) -> Outcome {
        let head = log.head(vault).unwrap();
        let parents = head.map(|h| vec![h.root_hash.clone()]).unwrap_or_default();
        log.append(vault, parents, root(n), n, root(1000 + n), None, None, None).unwrap().outcome
    }

    #[test]
    fn parents_are_distinct_and_bounded() {
        let dir = crate::db::tests::tempdir();
        let store = log(&dir, 1 << 20, 4);
        assert_eq!(next(&store, "a", 1), Outcome::Success);
        let first = store.head("a").unwrap().unwrap().root_hash.clone();
        let append = |parents: Vec<String>| store.append("a", parents, root(2), 2, root(1002), None, None, None).unwrap().outcome;
        assert_eq!(append(vec![first.clone(); 2]), Outcome::InvalidParents);
        assert_eq!(append(vec![first.clone(); MAX_PARENTS + 1]), Outcome::InvalidParents);
        assert_eq!(append(vec![first]), Outcome::Success);
    }

    #[test]
    fn segments_and_a_small_cache_keep_every_check() {
        let dir = crate::db::tests::tempdir();
        let store = log(&dir, 600, 4);
        for n in 1..=10 {
            for vault in ["a", "b", "c"] {
                assert_eq!(next(&store, vault, n), Outcome::Success);
            }
        }
        assert!(fs::read_dir(dir.join("a").join("log")).unwrap().count() >= 3);
        for vault in ["a", "b", "c"] {
            assert_eq!(store.head(vault).unwrap().unwrap().seq, 10);
            assert_eq!(store.after(vault, 0, 100).unwrap().1, 10);
            let stale = store.append(vault, vec![root(10)], root(99), 10, root(99), None, None, None).unwrap();
            assert_eq!(stale.outcome, Outcome::ParentMismatch);
            let unknown = store.append(vault, vec![root(77)], root(99), 11, root(99), None, None, None).unwrap();
            assert_eq!(unknown.outcome, Outcome::UnknownParent);
        }
        let fresh = log(&dir, 600, 100);
        assert_eq!(fresh.history_page("a", 0, 3).unwrap().0.iter().map(|r| r.seq).collect::<Vec<_>>(), vec![10, 9, 8]);
        assert_eq!(fresh.rollback("a", root(1), 11, root(2000)).unwrap().outcome, Outcome::Success);
        assert_eq!(fresh.heads("a").unwrap().len(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reads_records_written_by_the_dotnet_server() {
        let dir = crate::db::tests::tempdir();
        fs::create_dir_all(dir.join("old")).unwrap();
        fs::write(
            dir.join("old").join("commits.log"),
            format!(
                "{{\"ts\":\"2026-01-01T00:00:00.1230000+00:00\",\"root_hash\":\"{}\",\"parents\":null,\"seq\":0,\"prev\":null,\"seal\":null}}\n",
                root(1)
            ),
        )
        .unwrap();
        let store = log(&dir, 1 << 20, 100);
        let head = store.head("old").unwrap().unwrap();
        assert_eq!(head.seq, 0);
        assert_eq!(head.ts, "2026-01-01T00:00:00.123+00:00");
        assert_eq!(
            serde_json::to_string(&*head).unwrap(),
            format!("{{\"ts\":\"2026-01-01T00:00:00.123+00:00\",\"root_hash\":\"{}\",\"parents\":null,\"seq\":0,\"prev\":null,\"seal\":null}}", root(1))
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
