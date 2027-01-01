//! The host's half of syncing: the store keeps this device's changes as operations and builds
//! each commit; this makes the commit calls it asks for, in order, and tells the store when
//! another device has moved the vault's head.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use bunkerli_client::{ApiError, Client, CommitRecord};

use crate::jobs::Listeners;
use crate::jobs::gate::{CatchUp, DeviceCaughtUpGate};
use crate::merge::{MergeEngine, ServerLog};
use bunkerli_core::vault::Vault;
use bunkerli_store::ops::Ops;
use bunkerli_store::{Error, Result};
use tokio::sync::{Mutex, Notify};

/// An index entry (for example the photo records) where two devices changed the same thing and a
/// merge kept one side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexConflictNotice {
    pub index_path: Vec<String>,
    /// The entry and field this device's value won on, from a rebase; none for a merge.
    pub key: Option<String>,
    pub field: Option<String>,
    pub kept_ours: bool,
}

pub struct SyncEngine {
    ops: Ops,
    client: Arc<Client>,
    vault_id: String,
    serial: Mutex<()>,
    wake: Notify,
    /// This device's store changed ([`SyncEngine::store_changed`]).
    changed: Notify,
    stopped: AtomicBool,
    merge: OnceLock<MergeEngine>,
    purger: OnceLock<Arc<crate::purge::Purger>>,
    /// "Resolved a sync conflict — …" after a merge that made conflicted copies, until the app
    /// takes it.
    pub last_merge_notice: std::sync::Mutex<Option<String>>,
    /// Index entries where a merge kept one device's value although both had changed it, one per
    /// entry, until the app takes them.
    pub index_conflicts: std::sync::Mutex<Vec<IndexConflictNotice>>,
    /// Whether this device has the vault's latest (`RemoteChangeTracker.catchUp`).
    pub caught_up: Arc<DeviceCaughtUpGate>,
    /// The commit the confirmed head is at, as this process last saw it move (a pass that found the
    /// two agree, a rebase, a commit of this device's): where a catch-up can take the newer commits
    /// in from one at a time.
    confirmed_at: std::sync::Mutex<Option<CommitRecord>>,
    /// Folders a catch-up reads ahead besides those the projections follow, asked for by readers
    /// that diff each head the store moves to ([`SyncEngine::read_ahead_under`]).
    read_ahead: std::sync::Mutex<Vec<Box<dyn Fn() -> Vec<Vec<String>> + Send + Sync>>>,
    /// Told after every pass, whatever came of it.
    pub passed: Arc<Listeners>,
    /// Whether the app is in front ([`SyncEngine::set_active`]).
    active: AtomicBool,
    /// The server head a following process last told the lead about.
    told: std::sync::Mutex<Option<String>>,
}

/// How often the server is asked for another device's changes while the app is in front, and at the
/// longest while it is not: each quiet check then waits twice as long as the one before.
const CHECK_EVERY: Duration = Duration::from_secs(5);
const IDLE_CHECK_EVERY: Duration = Duration::from_secs(30);

/// How many commits a catch-up asks the log for at a time.
const STEP_PAGE: u64 = 100;

fn api(e: ApiError) -> Error {
    Error::from(e)
}

impl SyncEngine {
    pub fn new(ops: Ops, client: Arc<Client>, vault_id: &str) -> Arc<SyncEngine> {
        Arc::new(SyncEngine {
            ops,
            client,
            vault_id: vault_id.into(),
            serial: Mutex::new(()),
            wake: Notify::new(),
            changed: Notify::new(),
            stopped: AtomicBool::new(false),
            merge: OnceLock::new(),
            purger: OnceLock::new(),
            last_merge_notice: std::sync::Mutex::new(None),
            index_conflicts: std::sync::Mutex::new(Vec::new()),
            caught_up: DeviceCaughtUpGate::new(CatchUp::Unknown),
            confirmed_at: std::sync::Mutex::new(None),
            read_ahead: std::sync::Mutex::new(Vec::new()),
            passed: Listeners::new(),
            active: AtomicBool::new(true),
            told: std::sync::Mutex::new(None),
        })
    }

    /// Sync now, without waiting for the next pass.
    pub fn kick(&self) {
        self.wake.notify_one();
    }

    /// Something changed in the store: a commit may be waiting to be made.
    pub fn store_changed(&self) {
        self.changed.notify_one();
    }

    /// Whether the app is in front. Coming to the front checks the server at once; away from it the
    /// checks get rarer, up to [`IDLE_CHECK_EVERY`] apart; this device's own changes still go at once.
    pub fn set_active(&self, active: bool) {
        if !self.active.swap(active, Ordering::SeqCst) && active {
            self.wake.notify_one();
        }
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.wake.notify_one();
    }

    /// Has a catch-up also read ahead the folders `folders` gives at the time (an empty path is
    /// the whole vault), for a reader that diffs every head the store moves to.
    pub fn read_ahead_under(&self, folders: impl Fn() -> Vec<Vec<String>> + Send + Sync + 'static) {
        self.read_ahead.lock().unwrap().push(Box::new(folders));
    }

    /// Lets this engine check a pending change again after blobs were deleted for good.
    pub fn enable_revalidation(&self, purger: Arc<crate::purge::Purger>) {
        let _ = self.purger.set(purger);
    }

    /// Lets this engine merge a fork: `device_id` names this device in conflicted copies.
    pub fn enable_merge(&self, vault: Arc<Vault>, device_id: &str) {
        let log = Arc::new(ServerLog { client: self.client.clone(), vault_id: self.vault_id.clone() });
        let _ = self.merge.set(MergeEngine::new(vault, log, device_id));
    }

    /// The head this device builds on, and the record that was current when it was chosen. More
    /// than one leaf head is a fork (two devices committed without seeing each other): they are
    /// merged pairwise, each merge committed with both heads as parents, until one is left. A
    /// merge commit that loses the race to another device's is retried from fresh heads.
    async fn parent_to_commit_on(&self) -> Result<(Option<String>, Option<CommitRecord>)> {
        let mut merge_retries_left = 3;
        'fresh: loop {
            let heads = self.client.get_heads(&self.vault_id).await.map_err(api)?;
            let head = match heads.head {
                Some(head) => head,
                None => self.client.get_head(&self.vault_id).await.map_err(api)?,
            };
            let mut pending: Vec<String> = heads.heads.iter().map(|h| h.root_hash.clone()).collect();
            if pending.len() <= 1 {
                let root = pending.pop().or_else(|| head.as_ref().map(|h| h.root_hash.clone()));
                return Ok((root, head));
            }
            let Some(merge) = self.merge.get() else {
                return Err(Error::Format(format!("the vault has {} unmerged heads and this engine cannot merge", pending.len())));
            };
            log::info!("vault {} has {} unmerged heads — merging before continuing", self.vault_id, pending.len());
            let mut known = head;
            let mut conflicts = 0;
            let mut index_clashes: Vec<IndexConflictNotice> = Vec::new();
            while pending.len() > 1 {
                let (a, b) = (pending[0].clone(), pending[1].clone());
                let result = merge.merge(&a, &b).await?;
                conflicts += result.conflict_count;
                for (path, count) in &result.index_conflicts {
                    let index_path: Vec<String> = path.split('/').map(String::from).collect();
                    index_clashes.extend((0..*count).map(|_| IndexConflictNotice { index_path: index_path.clone(), key: None, field: None, kept_ours: false }));
                }
                let parents = [a, b];
                match self.client.commit(&self.vault_id, &parents, &result.merged_root, Some(known.clone())).await {
                    Ok(commit) => {
                        pending.splice(0..2, [commit.root_hash.clone()]);
                        known = Some(commit);
                    }
                    Err(ApiError::CommitConflict { .. }) if merge_retries_left > 0 => {
                        merge_retries_left -= 1;
                        continue 'fresh;
                    }
                    Err(e) => return Err(api(e)),
                }
            }
            if conflicts > 0 {
                let items = if conflicts == 1 { "item was" } else { "items were" };
                *self.last_merge_notice.lock().unwrap() = Some(format!("Resolved a sync conflict — {conflicts} {items} saved as a conflicted copy."));
            }
            self.index_conflicts.lock().unwrap().extend(index_clashes);
            return Ok((pending.pop(), known));
        }
    }

    async fn rebase_onto(&self, root: Option<&str>) -> Result<()> {
        let report = self.ops.base_moved(root).await?;
        let mut notices = self.index_conflicts.lock().unwrap();
        for c in &report.record_conflicts {
            notices.push(IndexConflictNotice {
                index_path: c["index"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default(),
                key: c["key"].as_str().map(String::from),
                field: Some(c["field"].to_string()),
                kept_ours: true,
            });
        }
        Ok(())
    }

    /// Makes the commits the store asks for, one at a time and in the order it gives them, until
    /// there are none left. If the server's head is not the one the store built on, the store is
    /// told the new head first (it re-applies this device's unpushed changes on top) and builds
    /// the commit again. Returns how many commits were made.
    pub async fn drive_core(&self) -> Result<usize> {
        let _serial = self.serial.lock().await;
        let _commit = self.ops.commit_lock().await;
        let mut made = 0;
        loop {
            let Some(next) = self.ops.push_next()? else { return Ok(made) };
            let (parent, head) = self.parent_to_commit_on().await?;
            if parent.as_deref() == Some(next.root.as_str()) {
                self.ops.push_done(&next.op, &next.root).await?;
                continue;
            }
            if parent != next.parent {
                self.catch_up(&parent, &head).await?;
                self.ops.push_conflict(&next.op)?;
                continue;
            }
            let parents: Vec<String> = parent.iter().cloned().collect();
            match self.client.commit_with_note(&self.vault_id, &parents, &next.root, Some(head), next.note.as_deref()).await {
                Ok(record) => self.remember(&Some(next.root.clone()), &Some(record)),
                Err(ApiError::CommitConflict { .. }) => {
                    let (parent, head) = self.parent_to_commit_on().await?;
                    self.catch_up(&parent, &head).await?;
                    self.ops.push_conflict(&next.op)?;
                    continue;
                }
                Err(ApiError::DeleteEpochChanged { epoch, .. }) => {
                    let Some(purger) = self.purger.get().cloned() else { return Err(api(ApiError::DeleteEpochChanged { epoch, current_head: None })) };
                    let (parent, root) = (parent.clone(), next.root.clone());
                    let (tx, rx) = tokio::sync::oneshot::channel();
                    std::thread::spawn(move || {
                        let _ = tx.send(purger.revalidate(parent.as_deref(), &root));
                    });
                    rx.await.map_err(|_| Error::Format("the check of a pending change ended without an answer".into()))??;
                    self.client.set_delete_epoch(epoch);
                    continue;
                }
                Err(e) => return Err(api(e)),
            }
            self.ops.push_done(&next.op, &next.root).await?;
            made += 1;
        }
    }

    /// Another device moved the vault's head (or this is the first look): the store re-applies
    /// this device's unpushed changes on top of it. Runs between commits, never during one.
    /// Also says whether this device has the vault's latest: current once the store holds the
    /// server's head, applying while it takes another device's commits in, unknown when the
    /// server could not be asked. When this process knows which commit the store is at, the
    /// newer commits are taken in one at a time, oldest first, each one a head the store moves
    /// to (so the screens show them as they come), counted in the gate's progress; otherwise
    /// the store moves to the server's head in one go.
    pub async fn remote_head_moved(&self) -> Result<()> {
        let _serial = self.serial.lock().await;
        let _commit = self.ops.commit_lock().await;
        let result = async {
            let (parent, head) = self.parent_to_commit_on().await?;
            let confirmed = self.ops.queue_confirmed()?;
            if parent.is_none() || parent == confirmed {
                self.remember(&parent, &head);
                self.caught_up.set(CatchUp::Current);
                return Ok(());
            }
            self.catch_up(&parent, &head).await
        }
        .await;
        if result.is_err() {
            self.caught_up.set(CatchUp::Unknown);
        }
        result
    }

    /// Moves the store to the server's head: one commit at a time where it can (`step_to`), the
    /// rest of the way in one go.
    async fn catch_up(&self, parent: &Option<String>, head: &Option<CommitRecord>) -> Result<()> {
        self.caught_up.set(CatchUp::Applying);
        let result = async {
            if let Some(head) = head {
                let confirmed = self.ops.queue_confirmed()?;
                self.step_to(confirmed.as_deref(), head).await?;
            }
            self.rebase_onto(parent.as_deref()).await?;
            self.remember(parent, head);
            Ok(())
        }
        .await;
        self.caught_up.set(if result.is_ok() { CatchUp::Current } else { CatchUp::Unknown });
        result
    }

    fn remember(&self, parent: &Option<String>, head: &Option<CommitRecord>) {
        let at = head.as_ref().filter(|h| parent.as_deref() == Some(h.root_hash.as_str()) && h.seq > 0 && h.seal.is_some());
        *self.confirmed_at.lock().unwrap() = at.cloned();
    }

    /// Takes in the commits after the confirmed head up to `head`, one at a time, when the store
    /// is still at the commit this process last saw. Stops (the caller moves to the head in one
    /// go) where the log does not number its commits one after another. The nodes a page of
    /// commits changes are read ahead in a few batched requests (`Ops::prefetch_steps`), so each
    /// step reads them from the cache.
    async fn step_to(&self, confirmed: Option<&str>, head: &CommitRecord) -> Result<()> {
        let Some(from) = self.confirmed_at.lock().unwrap().clone() else {
            log::info!("catch-up to commit {}: no commit seen yet, moving in one go", head.seq);
            return Ok(());
        };
        if confirmed != Some(from.root_hash.as_str()) || head.seq <= from.seq {
            log::info!("catch-up to commit {}: the store is not at commit {} seen last, moving in one go", head.seq, from.seq);
            return Ok(());
        }
        log::info!("catch-up from commit {} to {}, one at a time", from.seq, head.seq);
        let total = head.seq - from.seq;
        self.caught_up.set_progress(0, total);
        let mut last = from.clone();
        while last.seq < head.seq {
            let page = self.client.commits_after(&self.vault_id, last.seq, STEP_PAGE).await.map_err(api)?;
            if page.commits.is_empty() {
                return Ok(());
            }
            let listed = page.commits.len();
            let steps: Vec<CommitRecord> = page.commits.into_iter().map(|c| c.record).enumerate().take_while(|(i, r)| r.seq == last.seq + 1 + *i as u64 && r.seq <= head.seq).map(|(_, r)| r).collect();
            let roots: Vec<Option<String>> = std::iter::once(&last).chain(&steps).map(|r| Some(r.root_hash.clone())).collect();
            let also: Vec<Vec<String>> = self.read_ahead.lock().unwrap().iter().flat_map(|f| f()).collect();
            if let Err(e) = self.ops.prefetch_steps(&roots, &also).await {
                log::warn!("reading ahead commits {}..{} failed, each is read on its own: {e}", last.seq + 1, last.seq + steps.len() as u64);
            }
            let gap = steps.len() < listed;
            for next in steps {
                if let Some(chain) = self.client.chain() {
                    chain.follows(&last, &next).map_err(api)?;
                }
                self.rebase_onto(Some(&next.root_hash)).await?;
                *self.confirmed_at.lock().unwrap() = Some(next.clone());
                self.caught_up.set_progress(next.seq - from.seq, total);
                last = next;
            }
            if gap {
                return Ok(());
            }
        }
        Ok(())
    }

    /// One pass: follow the server's head, then make the commits that are waiting. A network
    /// failure tells the store the device is offline; success tells it it is back.
    pub async fn pass(&self) -> Result<usize> {
        let result = async {
            self.remote_head_moved().await?;
            self.drive_core().await
        }
        .await;
        self.tell_store(&result);
        result
    }

    fn tell_store(&self, result: &Result<usize>) {
        match result {
            Ok(_) => {
                if !self.ops.flags().online {
                    let _ = self.ops.set_conditions(Some(true), None, None);
                }
            }
            Err(Error::Network(_)) => {
                let _ = self.ops.set_conditions(Some(false), None, None);
            }
            Err(e) if e.is_storage_limit() => {
                let _ = self.ops.set_storage_full(true);
            }
            Err(_) => {}
        }
    }

    /// Makes the commits this device's own changes are waiting for, as they come, until the next
    /// pass is due or asked for (`true`). Looking for one reads only the store, so an import's many
    /// changes ask the server nothing. After a failure the rest wait for the next pass.
    async fn commit_until(&self, due: tokio::time::Instant, mut failed: bool) -> bool {
        loop {
            tokio::select! {
                _ = self.wake.notified() => return true,
                _ = tokio::time::sleep_until(due) => return false,
                _ = self.changed.notified(), if !failed => {}
            }
            if !self.ops.is_lead() || !matches!(self.ops.push_next(), Ok(Some(_))) {
                continue;
            }
            let result = self.drive_core().await;
            self.tell_store(&result);
            if let Err(e) = &result {
                log::warn!("making a commit failed: {e}");
                failed = true;
            }
            self.passed.notify();
        }
    }

    /// What a process that does not run the vault's operations knows of sync: the lead takes the
    /// server's commits in and makes this device's, and this one only says whether the store has
    /// caught up with the server's head.
    pub async fn follow(&self) -> Result<()> {
        let result = async {
            let head = self.client.get_head(&self.vault_id).await.map_err(api)?;
            let confirmed = self.ops.queue_confirmed()?;
            let current = head.as_ref().map(|h| h.root_hash.clone()) == confirmed || head.is_none();
            self.caught_up.set(if current { CatchUp::Current } else { CatchUp::Applying });
            // The lead may be an app in the background, checking rarely: a write here wakes it, once
            // for each new head.
            if !current {
                let ahead = head.map(|h| h.root_hash);
                let news = std::mem::replace(&mut *self.told.lock().unwrap(), ahead.clone()) != ahead;
                if news {
                    self.ops.wake_lead()?;
                }
            }
            Ok(())
        }
        .await;
        match &result {
            Ok(()) => {
                if !self.ops.flags().online {
                    let _ = self.ops.set_conditions(Some(true), None, None);
                }
            }
            Err(e) => {
                self.caught_up.set(CatchUp::Unknown);
                if matches!(e, Error::Network(_)) {
                    let _ = self.ops.set_conditions(Some(false), None, None);
                }
            }
        }
        result
    }

    /// Runs passes in the background: when kicked, and every few seconds (less often away from the
    /// front) to notice another device's commits; in between, this device's own changes are
    /// committed as they come. Only the process that runs the vault's operations makes passes;
    /// another follows ([`SyncEngine::follow`]) until it takes over.
    pub fn spawn(self: &Arc<Self>, handle: &tokio::runtime::Handle) {
        let me = self.clone();
        handle.spawn(async move {
            let mut quiet = CHECK_EVERY;
            while !me.stopped.load(Ordering::SeqCst) {
                me.ops.awake().await;
                let result = if me.ops.is_lead() { me.pass().await.map(|_| ()) } else { me.follow().await };
                if let Err(e) = &result {
                    log::warn!("sync pass failed: {e}");
                }
                me.passed.notify();
                let woken = me.commit_until(tokio::time::Instant::now() + quiet, result.is_err()).await;
                quiet = if woken || me.active.load(Ordering::SeqCst) { CHECK_EVERY } else { (quiet * 2).min(IDLE_CHECK_EVERY) };
            }
        });
    }
}
