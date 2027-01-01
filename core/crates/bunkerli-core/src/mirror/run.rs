//! One catch-up run: bring the mirror up to the vault's newest commit, or say why not.

use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

use super::lease::{Clock, Coordinator, Gate, Lease, SMALL_TIMEOUT, put_timeout};
use super::packs::{PackIndex, Packs};
use super::target::MirrorTarget;
use super::walk::{Copier, TreeKind};
use super::{Head, Layout, is_hash};
use crate::crypto;
use crate::error::{Error, Result};
use crate::vault::{Op, Vault};

/// How long a listing of the mirror's head objects may take.
pub const LIST_TIMEOUT: Duration = Duration::from_secs(60);
/// How many of the newest head objects are tried when the newest cannot be read.
const HEADS_TRIED: usize = 5;

pub struct CommitPage {
    /// The server's commit records, oldest first, as it sent them (`n`, `root_hash`, ...).
    pub commits: Vec<Value>,
    pub total: u64,
}

/// What a run learns from the Bunkerli server.
pub trait Source: Send + Sync {
    /// Commits numbered after `n` (1-based positions in the log), at most `limit`.
    fn commits_after(&self, n: u64, limit: usize) -> Result<CommitPage>;
    /// The root of the named index tree, none when the vault has no such index yet.
    fn index_root(&self, name: &str) -> Result<Option<String>>;
}

pub struct Params {
    /// This device, as an opaque id.
    pub holder: String,
    /// The server-stored indexes to mirror besides the trees of the commits.
    pub index_names: Vec<String>,
    /// The index whose `x/<commits>/<epoch>/<blob>` records list what permanent deletions removed
    /// (`purged.v1`): replayed on the mirror after the commit they followed.
    pub deletions_index: Option<String>,
    /// The account's salt and wrapped keys, kept beside the mirror for a restore that has no
    /// server. The server holds them in the clear, ciphertext only, so this reveals nothing.
    pub account_doc: Option<Vec<u8>>,
    /// A head object (and log segment) is written after this many commits, once everything they
    /// need is written (with packing on, that waits for the open pack).
    pub checkpoint_commits: usize,
    /// Commits walked but not yet recorded in a head, at most: past this the open pack is written
    /// early so that what a crash makes the next run walk again stays bounded.
    pub max_unrecorded: usize,
    /// How big a pack of small blobs is allowed to get before it is written; 0 for no packing.
    pub pack_size: usize,
    /// Where this device remembers what the mirror's packs hold between runs (a file it may
    /// create, replace or lose, shared by every scope mirroring to the same store).
    pub pack_cache: Option<std::path::PathBuf>,
    /// Where this device keeps its copy of this scope's open pack.
    pub open_cache: Option<std::path::PathBuf>,
    /// Told how many of the pack indexes a run has to read first are read (done, total).
    pub index_progress: Option<Arc<dyn Fn(u64, u64) + Send + Sync>>,
    /// Commits asked of the server at once.
    pub page: usize,
    pub clock: Arc<dyn Clock>,
    /// How a request that fails for a reason that may pass (a dropped connection) is tried again.
    pub retry: super::retry::Retry,
}

impl Params {
    pub fn new(holder: &str) -> Params {
        Params {
            holder: holder.to_string(),
            index_names: Vec::new(),
            deletions_index: None,
            account_doc: None,
            checkpoint_commits: 50,
            max_unrecorded: 500,
            pack_size: 64 << 10,
            pack_cache: None,
            open_cache: None,
            index_progress: None,
            page: 200,
            clock: Arc::new(super::lease::SystemClock::new()),
            retry: super::retry::Retry::standard(),
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy, Default)]
pub struct Summary {
    /// Commits now mirrored that were not before.
    pub commits: u64,
    pub blobs: u64,
    pub bytes: u64,
    /// Blobs met on the way that were already there.
    pub found: u64,
    /// The commit number the mirror is complete up to.
    pub head: u64,
    /// Objects written this run that the store confirmed by checksum, and ones it took without
    /// saying whether they arrived intact (a store that cannot check).
    pub verified: u64,
    pub unverified: u64,
    /// Blobs a replayed permanent deletion removed from the mirror.
    pub deleted: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    UpToDate,
    /// Another device is doing it; try again after this.
    Busy { retry_after: Duration },
    Copied(Summary),
}

pub fn commit_n(commit: &Value) -> Result<u64> {
    commit["n"].as_u64().ok_or_else(|| Error::Format("a commit has no number".into()))
}

fn commit_root(commit: &Value) -> Result<String> {
    commit["root_hash"]
        .as_str()
        .filter(|h| is_hash(h))
        .map(str::to_string)
        .ok_or_else(|| Error::Format("a commit has no root hash".into()))
}

/// What the newest readable head object says the mirror holds, none for an empty mirror.
pub fn read_frontier(target: &dyn MirrorTarget, layout: &Layout) -> Result<Option<Head>> {
    let mut keys = target.list(&layout.heads_dir(), LIST_TIMEOUT)?;
    keys.sort_unstable_by(|a, b| b.cmp(a));
    let mut last_error = None;
    for key in keys.iter().take(HEADS_TRIED) {
        match target.get(key, SMALL_TIMEOUT).and_then(|body| body.ok_or_else(|| Error::Format(format!("{key} vanished")))) {
            Ok(body) => match serde_json::from_slice::<Head>(&body) {
                Ok(head) => return Ok(Some(head)),
                Err(e) => last_error = Some(Error::from(e)),
            },
            Err(e) => last_error = Some(e),
        }
    }
    last_error.map_or(Ok(None), Err)
}

/// One permanent deletion: made when the log had `after_n` commits; `epoch` is the vault's
/// deletion epoch it produced (the first is 1).
#[derive(Debug, Clone, PartialEq)]
pub struct Deletion {
    pub after_n: u64,
    pub epoch: u64,
    pub blobs: Vec<String>,
}

/// Every permanent deletion the index records, in the order they were made.
pub fn read_deletions(vault: &Arc<Vault>, root: &str) -> Result<Vec<Deletion>> {
    let engine = crate::vault::Engine::new(vault.clone());
    let mut out: Vec<Deletion> = Vec::new();
    let mut after = "x/".to_string();
    loop {
        let records = engine.index_scan(root, Some(&after), 500)?;
        for r in &records {
            let Some(rest) = r.k.strip_prefix("x/") else { return Ok(out) };
            let mut parts = rest.splitn(3, '/');
            let (Some(n), Some(epoch), Some(blob)) = (parts.next(), parts.next(), parts.next()) else { continue };
            let (Ok(after_n), Ok(epoch)) = (n.parse::<u64>(), epoch.parse::<u64>()) else { continue };
            if !is_hash(blob) {
                continue;
            }
            match out.last_mut() {
                Some(d) if d.after_n == after_n && d.epoch == epoch => d.blobs.push(blob.to_string()),
                _ => out.push(Deletion { after_n, epoch, blobs: vec![blob.to_string()] }),
            }
        }
        match records.last() {
            Some(last) if records.len() == 500 => after = last.k.clone(),
            _ => return Ok(out),
        }
    }
}

fn current_indexes(source: &dyn Source, names: &[String]) -> Result<std::collections::BTreeMap<String, String>> {
    let mut out = std::collections::BTreeMap::new();
    for name in names {
        if let Some(root) = source.index_root(name)? {
            out.insert(name.clone(), root);
        }
    }
    Ok(out)
}

/// Keeps the account document on the mirror. Needs no lease: it is named by its content, so two
/// devices at once write the same bytes.
fn keep_account_doc(target: &dyn MirrorTarget, layout: &Layout, doc: &[u8]) -> Result<()> {
    let key = layout.account(&crypto::hash_hex(doc));
    if !target.exists(&key, SMALL_TIMEOUT)? {
        target.put(&key, doc, put_timeout(doc.len()))?;
    }
    Ok(())
}

/// Every account document the mirror holds, in no particular order: one for each time the
/// password or the recovery phrase changed. Damaged ones are left out.
pub fn read_account_docs(target: &dyn MirrorTarget, layout: &Layout) -> Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();
    for key in target.list(&layout.account_dir(), LIST_TIMEOUT)? {
        let Some(doc) = target.get(&key, SMALL_TIMEOUT)? else { continue };
        if key == layout.account(&crypto::hash_hex(&doc)) {
            out.push(doc);
        }
    }
    Ok(out)
}

/// Catches the mirror up. Asks for no lease when it is already complete, and then writes at most
/// the account document (a new password or recovery phrase makes no commit).
pub fn run(
    source: &dyn Source,
    coordinator: Arc<dyn Coordinator>,
    target: Arc<dyn MirrorTarget>,
    layout: &Layout,
    vault: Arc<Vault>,
    op: Arc<Op>,
    params: &Params,
) -> Result<Outcome> {
    if let Some(doc) = &params.account_doc {
        keep_account_doc(&*target, layout, doc)?;
    }
    let frontier = read_frontier(&*target, layout)?;
    let done = frontier.as_ref().map_or(0, |h| h.n);
    let indexes = current_indexes(source, &params.index_names)?;
    let behind = source.commits_after(done, 1)?.total > done;
    let index_moved = frontier.as_ref().map_or(!indexes.is_empty(), |h| h.indexes != indexes);
    if !behind && !index_moved {
        return Ok(Outcome::UpToDate);
    }

    let lease = match Lease::acquire(coordinator, params.clock.clone(), &params.holder)? {
        Ok(lease) => lease,
        Err(retry_after) => return Ok(Outcome::Busy { retry_after }),
    };
    lease.start_heartbeat();
    let target: Arc<dyn MirrorTarget> = Arc::new(super::retry::RetryTarget::new(target, lease.clone(), op.clone(), params.retry));
    let result = copy(source, target, layout, vault, op, params, &lease);
    lease.release();
    result.map(Outcome::Copied)
}

struct Walked {
    commit: Value,
    /// The open pack's position when the commit's walk ended.
    end: u64,
}

fn copy(
    source: &dyn Source,
    target: Arc<dyn MirrorTarget>,
    layout: &Layout,
    vault: Arc<Vault>,
    op: Arc<Op>,
    params: &Params,
    lease: &Arc<Lease>,
) -> Result<Summary> {
    let gate: Arc<dyn Gate> = lease.clone();
    let mut index = params.pack_cache.as_deref().map(PackIndex::load).unwrap_or_default();
    let remember = |index: &PackIndex| {
        if let Some(path) = &params.pack_cache {
            if let Err(e) = index.save(path) {
                log::warn!("could not remember the mirror's packs: {e}");
            }
        }
    };
    let progress = |done, total| {
        if let Some(f) = &params.index_progress {
            f(done, total);
        }
    };
    let synced = index.sync_with(&*target, layout, &progress, &mut |i| remember(i));
    remember(&index);
    synced?;
    let packs = Arc::new(Packs::new(target.clone(), layout.clone(), gate.clone(), params.pack_size, index, params.open_cache.clone()));
    let write_sets = || {
        if let Err(e) = packs.write_sets() {
            log::info!("mirror: could not write a pack set ({e})");
        }
    };
    write_sets();
    let result = copy_with(source, &target, layout, vault, op, params, &gate, &packs);
    if result.is_ok() {
        write_sets();
    }
    if let Some(path) = &params.pack_cache {
        if let Err(e) = packs.save(path) {
            log::warn!("could not remember the mirror's packs: {e}");
        }
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn copy_with(
    source: &dyn Source,
    target: &Arc<dyn MirrorTarget>,
    layout: &Layout,
    vault: Arc<Vault>,
    op: Arc<Op>,
    params: &Params,
    gate: &Arc<dyn Gate>,
    packs: &Arc<Packs>,
) -> Result<Summary> {
    let deletions = match &params.deletions_index {
        Some(name) => match source.index_root(name)? {
            Some(root) => read_deletions(&vault, &root)?,
            None => Vec::new(),
        },
        None => Vec::new(),
    };
    let gone = deletions.iter().flat_map(|d| d.blobs.iter().cloned()).collect();
    let copier = Copier::new(vault, target.clone(), layout.clone(), gate.clone(), packs.clone(), op.clone()).with_gone(gone);
    let checks_before = target.write_checks();
    let put_control = |key: &str, bytes: &[u8]| -> Result<()> {
        let timeout = put_timeout(bytes.len());
        gate.ensure(timeout)?;
        target.put(key, bytes, timeout)
    };

    // Another device may have moved the mirror on while this one waited for the lease.
    let mut head = read_frontier(&**target, layout)?.unwrap_or_default();
    let started_at = head.n;
    let mut counter = 0u64;

    // Writes the log segment and head for the walked commits that are on the mirror now: all
    // of them when `all` (the open pack has been written), else those a written pack covers,
    // once there are enough of them.
    let mut record = |waiting: &mut Vec<Walked>, head: &mut Head, all: bool| -> Result<()> {
        let durable = copier.durable();
        let ready = if all { waiting.len() } else { waiting.iter().take_while(|w| w.end <= durable).count() };
        if ready == 0 || (!all && ready < params.checkpoint_commits) {
            return Ok(());
        }
        let done: Vec<Value> = waiting.drain(..ready).map(|w| w.commit).collect();
        let (from, to, root) = (commit_n(&done[0])?, commit_n(&done[ready - 1])?, commit_root(&done[ready - 1])?);
        put_control(&layout.log(from, to), &serde_json::to_vec(&done)?)?;
        *head = Head { n: to, root, indexes: head.indexes.clone(), deletes: head.deletes };
        put_control(&layout.head(to, gate.epoch(), counter), &serde_json::to_vec(&*head)?)?;
        counter += 1;
        Ok(())
    };

    // Replays the deletions made once the log had at most `upto` commits. Loose objects are
    // deleted; blobs inside packs stay (a pack is only ever written whole). A store that refuses
    // (keys that may not delete, or no delete at all) keeps its copies and the run goes on.
    let deletes_before = head.deletes;
    let mut due = deletions.into_iter().filter(|d| d.epoch > deletes_before).peekable();
    let mut refused = false;
    let deleted = std::sync::atomic::AtomicU64::new(0);
    let mut replay = |upto: u64, head: &mut Head| -> Result<()> {
        while let Some(d) = due.next_if(|d| d.after_n <= upto) {
            for blob in &d.blobs {
                if refused || packs.contains(blob) {
                    continue;
                }
                gate.ensure(SMALL_TIMEOUT)?;
                match target.delete(&layout.blob(blob), SMALL_TIMEOUT) {
                    Ok(()) => {
                        copier.forget(blob);
                        deleted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                    Err(e) if super::retry::is_transient(&e) => return Err(e),
                    Err(e) => {
                        log::info!("the mirror does not take deletions ({e}); it keeps its copies of permanently deleted files");
                        refused = true;
                    }
                }
            }
            head.deletes = head.deletes.max(d.epoch);
        }
        Ok(())
    };

    let mut waiting: Vec<Walked> = Vec::new();
    let mut cursor = head.n;
    replay(cursor, &mut head)?;
    loop {
        let page = source.commits_after(cursor, params.page)?;
        if page.commits.is_empty() {
            break;
        }
        for commit in page.commits {
            op.check()?;
            let (n, root) = (commit_n(&commit)?, commit_root(&commit)?);
            if n <= cursor {
                continue;
            }
            replay(n - 1, &mut head)?;
            match layout.scope() {
                Some(scope) => copier.mirror_scope(&root, scope)?,
                None => copier.mirror_tree(&root, TreeKind::Dir)?,
            }
            cursor = n;
            waiting.push(Walked { commit, end: copier.position() });
            if waiting.len() >= params.max_unrecorded {
                copier.finish()?;
            }
            record(&mut waiting, &mut head, false)?;
        }
    }
    copier.finish()?;
    replay(cursor, &mut head)?;
    record(&mut waiting, &mut head, true)?;

    let indexes = current_indexes(source, &params.index_names)?;
    for root in indexes.values() {
        copier.mirror_tree(root, TreeKind::Index)?;
    }
    copier.finish()?;
    if indexes != head.indexes || head.deletes != deletes_before {
        head.indexes = indexes;
        put_control(&layout.head(head.n, gate.epoch(), counter), &serde_json::to_vec(&head)?)?;
    }

    use std::sync::atomic::Ordering::Relaxed;
    Ok(Summary {
        commits: head.n.saturating_sub(started_at),
        blobs: copier.stats.written.load(Relaxed),
        bytes: copier.stats.bytes.load(Relaxed),
        found: copier.stats.found.load(Relaxed),
        head: head.n,
        verified: target.write_checks().0.saturating_sub(checks_before.0),
        unverified: target.write_checks().1.saturating_sub(checks_before.1),
        deleted: deleted.into_inner(),
    })
}
