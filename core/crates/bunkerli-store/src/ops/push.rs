//! Committing this device's changes: the order they must reach the server in, recording that
//! they have, and re-applying them when another device moves the head. The commit itself is
//! the host's (see `bunkerli_app::sync`): the `push` step builds the root and waits on `Driver`;
//! the driver asks for the next commit with [`Ops::push_next`], makes it, and says what happened.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

use crate::edits::{OpEdit, StatusChange, StoredEdit, Target};
use crate::local_head::LocalHead;
use crate::ops::model::Condition;
use crate::ops::registry::HeadKind;
use crate::ops::runner::Ops;
use crate::ops::{db, note_changed};
use crate::store::Tx;
use crate::{Error, Result};

const SEP: &str = "\u{0}";

/// The operation variable holding the note its commit carries (already sealed; see
/// `bunkerli_crypto::seals::seal_commit_note`).
pub const COMMIT_NOTE_VAR: &str = "commit_note";

fn is_placeholder(hash: Option<&str>) -> bool {
    hash.is_some_and(|h| h.len() == 64 && h.starts_with(&"0".repeat(32)))
}

/// The entry's hash and those of its unresolved versions.
fn hashes_of(value: &Option<crate::edits::Json>) -> Vec<&str> {
    let Some(v) = value else { return Vec::new() };
    let versions = v.get("conflicts").and_then(|c| c.as_array()).into_iter().flatten().filter_map(|c| c.get("hash").and_then(|h| h.as_str()));
    v.get("hash").and_then(|h| h.as_str()).into_iter().chain(versions).collect()
}

fn path_key(path: &[String]) -> String {
    path.join(SEP)
}

fn starts_with(path: &[String], prefix: &[String]) -> bool {
    path.len() >= prefix.len() && path[..prefix.len()] == *prefix
}

/// The other unpushed operations whose edits must reach the server before `mine`: the ones that
/// made an earlier change to the same place, to a folder it sits in, or to anything a removal of a
/// folder would take with it, and the one that made any item still to be uploaded that `mine`
/// refers to. Going in the order the changes were made keeps the server's history the same as this
/// device's.
pub fn dependencies(mine: &[StoredEdit], all: &[StoredEdit], tree: &BTreeSet<String>) -> Vec<String> {
    let mut owner: HashMap<String, String> = HashMap::new();
    for s in all {
        let e = &s.edit.edit;
        if let Target::Path(_) = &e.target {
            for h in hashes_of(&e.after).into_iter().filter(|h| is_placeholder(Some(h))) {
                owner.entry(h.to_string()).or_insert_with(|| s.edit.op.clone());
            }
        }
    }
    let mut by_path: BTreeMap<String, Vec<&StoredEdit>> = BTreeMap::new();
    let mut path_keys: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut by_record: BTreeMap<String, Vec<&StoredEdit>> = BTreeMap::new();
    for s in all.iter().filter(|s| !tree.contains(&s.edit.op)) {
        match &s.edit.edit.target {
            Target::Path(p) => {
                by_path.entry(path_key(p)).or_default().push(s);
                path_keys.insert(path_key(p), p.clone());
            }
            Target::Record { index, key } => by_record.entry(format!("{}\u{1}{key}", path_key(index))).or_default().push(s),
            Target::Substitute(_) => {}
        }
    }
    let latest_before = |path: &[String], seq: i64| -> Option<String> {
        by_path.get(&path_key(path)).and_then(|list| list.iter().rev().find(|s| s.seq < seq)).map(|s| s.edit.op.clone())
    };
    let mut deps = BTreeSet::new();
    for s in mine {
        let e = &s.edit.edit;
        match &e.target {
            Target::Path(path) => {
                for h in [&e.before, &e.after].into_iter().flat_map(hashes_of).filter(|h| is_placeholder(Some(h))) {
                    if let Some(o) = owner.get(h) {
                        if !tree.contains(o) {
                            deps.insert(o.clone());
                        }
                    }
                }
                if let Some(same) = latest_before(path, s.seq) {
                    deps.insert(same);
                }
                for n in 1..path.len() {
                    if let Some(above) = latest_before(&path[..n], s.seq) {
                        deps.insert(above);
                    }
                }
                let takes_folder = e.after.is_none() && e.before.as_ref().is_some_and(|b| b.get("type").and_then(|t| t.as_str()) == Some("dir"));
                if takes_folder {
                    for (key, other) in &path_keys {
                        if other.len() > path.len() && starts_with(other, path) {
                            for x in &by_path[key] {
                                if x.seq < s.seq {
                                    deps.insert(x.edit.op.clone());
                                }
                            }
                        }
                    }
                }
            }
            Target::Record { index, key } => {
                if let Some(list) = by_record.get(&format!("{}\u{1}{key}", path_key(index))) {
                    if let Some(x) = list.iter().rev().find(|x| x.seq < s.seq) {
                        deps.insert(x.edit.op.clone());
                    }
                }
                for n in 1..=index.len() {
                    if let Some(above) = latest_before(&index[..n], s.seq) {
                        deps.insert(above);
                    }
                }
            }
            Target::Substitute(_) => {}
        }
    }
    deps.into_iter().collect()
}

/// Records that the edits of `ids` are on the server (or need not go): marks them pushed, sets the
/// confirmed head to `new_head` when there is one, and clears the item statuses of theirs that are
/// not conflicts. Runs inside a transaction. Returns how many statuses it cleared and swept.
pub fn finalize_push(tx: &mut Tx, head: &LocalHead, ids: &[String], new_head: Option<&str>) -> Result<(usize, usize)> {
    head.mark_pushed(tx, ids)?;
    if let Some(new_head) = new_head {
        head.set_confirmed(tx, Some(new_head))?;
    }
    let cleared = head.clear_statuses_of(tx, ids)?;
    let swept = head.sweep_statuses(tx)?;
    Ok((cleared, swept))
}

/// A commit the store has built and wants made: on `parent` (`None` for the first commit) with
/// `root`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PushRequest {
    pub op: String,
    pub parent: Option<String>,
    pub root: String,
    pub note: Option<String>,
}

/// What a rebase onto a moved head reported.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RebaseReport {
    pub conflicts: Vec<Value>,
    pub record_conflicts: Vec<Value>,
    pub dropped: i64,
}

impl Ops {
    /// The operation next in line to be committed, if one is ready.
    pub fn push_next(&self) -> Result<Option<PushRequest>> {
        let driver = Condition::Driver.key();
        let row: Option<(String, Option<String>, Option<String>, Option<String>)> = self.inner.queue.store.read(|db| {
            Ok(db
                .query_row(
                    "SELECT s.op,
                            (SELECT value FROM vars WHERE op = s.op AND name = 'push_parent'),
                            (SELECT value FROM vars WHERE op = s.op AND name = 'push_root'),
                            (SELECT value FROM vars WHERE op = s.op AND name = ?3)
                     FROM steps s JOIN operations o ON o.id = s.op
                     WHERE s.state = 'waiting' AND s.wait = ?1 AND o.state = 'open' AND (?2 IS NULL OR o.scope = ?2)
                     ORDER BY CAST((SELECT value FROM vars WHERE op = s.op AND name = 'push_seq') AS INTEGER) LIMIT 1",
                    rusqlite::params![driver, self.inner.queue.scope(), COMMIT_NOTE_VAR],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()?)
        })?;
        Ok(row.and_then(|(op, parent, root, note)| {
            root.map(|root| PushRequest { op, parent: parent.filter(|p| !p.is_empty()), root, note })
        }))
    }

    /// The commit for `op` is on the server as `new_head`.
    pub async fn push_done(&self, op: &str, new_head: &str) -> Result<()> {
        let inner = &self.inner;
        let head = &inner.queue.head;
        let store = &inner.queue.store;
        let prepared = match &inner.projections {
            Some(p) => {
                let confirmed = store.read(|db| head.confirmed(db))?;
                p.prepare(&head.root, HeadKind::Confirmed, confirmed.as_deref(), Some(new_head)).await?
            }
            None => None,
        };
        let ids = store.write(|tx| {
            let stored: Option<String> =
                tx.query_row("SELECT value FROM vars WHERE op = ?1 AND name = 'push_ops'", [op], |r| r.get(0)).optional()?;
            let ids: Vec<String> = match stored {
                Some(text) => serde_json::from_str(&text)?,
                None => inner.pushable_tree(op)?,
            };
            finalize_push(tx, head, &ids, Some(new_head))?;
            if let Some(p) = &inner.projections {
                p.apply(tx, &prepared)?;
            }
            tx.execute("DELETE FROM vars WHERE op = ?1 AND name IN ('push_root', 'push_parent', 'push_seq', 'push_ops')", [op])?;
            tx.execute(
                "UPDATE steps SET state = 'done', wait = NULL WHERE op = ?1 AND state = 'waiting' AND wait = ?2",
                params![op, Condition::Driver.key()],
            )?;
            db::try_finish(tx, op)?;
            note_changed(tx, op)?;
            Ok(ids)
        })?;
        inner.drafter.local_blobs_delete(&ids).await?;
        inner.wake_all();
        Ok(())
    }

    /// The server's head had moved: the commit is to be built again on the new head.
    pub fn push_conflict(&self, op: &str) -> Result<()> {
        self.inner.queue.store.write(|tx| {
            tx.execute(
                "UPDATE steps SET state = 'pending', wait = NULL WHERE op = ?1 AND state = 'waiting' AND wait = ?2",
                params![op, Condition::Driver.key()],
            )?;
            note_changed(tx, op)
        })?;
        self.inner.wake_all();
        Ok(())
    }

    /// Reads ahead, in a few batched requests, the tree nodes that moving the confirmed head
    /// through `roots` in turn ([`Self::base_moved`] for each) reads under the followed folders
    /// and under `also`.
    pub async fn prefetch_steps(&self, roots: &[Option<String>], also: &[Vec<String>]) -> Result<()> {
        let inner = &self.inner;
        let mut under = inner.projections.as_ref().map(|p| p.followed(&inner.queue.head.root)).unwrap_or_default();
        under.extend(also.iter().cloned());
        under.sort();
        under.dedup();
        if under.is_empty() || roots.len() < 2 {
            return Ok(());
        }
        inner.drafter.call("prefetch_steps", json!({ "roots": roots, "under": under })).await?;
        Ok(())
    }

    /// Another device moved the vault's head to `root`: this device's unpushed edits are
    /// re-applied on top of it, and any commit built on the old head is built again.
    pub async fn base_moved(&self, root: Option<&str>) -> Result<RebaseReport> {
        let inner = &self.inner;
        let head = &inner.queue.head;
        let store = &inner.queue.store;
        let _held = inner.head_lock.clone().lock_owned().await;
        let (old, old_local, stored, subs) = store.read(|db| {
            Ok((head.confirmed(db)?, head.local(db)?, head.unpushed_edits(db, None)?, head.substitutions(db)?))
        })?;
        if old.as_deref() == root {
            return Ok(RebaseReport::default());
        }
        let edits: Vec<&OpEdit> = stored.iter().map(|s| &s.edit).collect();
        let result = inner
            .drafter
            .call(
                "rebase",
                json!({
                    "old_confirmed": old, "new_confirmed": root, "edits": edits, "substitutions": subs,
                    "device": inner.config.device_id,
                }),
            )
            .await?;
        let new_root: Option<String> = result["root"].as_str().map(String::from);
        let new_edits: Vec<OpEdit> = serde_json::from_value(result["edits"].clone())?;
        let statuses: Vec<StatusChange> = serde_json::from_value(result["status_changes"].clone())?;
        let (local_prepared, confirmed_prepared) = match &inner.projections {
            Some(p) => (
                p.prepare(&head.root, HeadKind::Local, old_local.as_deref(), new_root.as_deref()).await?,
                p.prepare(&head.root, HeadKind::Confirmed, old.as_deref(), root).await?,
            ),
            None => (None, None),
        };
        store.write(|tx| {
            if head.local(tx)? != old_local || head.confirmed(tx)? != old {
                return Err(Error::Busy("the head moved during a rebase".into()));
            }
            head.set_confirmed(tx, root)?;
            head.set_local(tx, new_root.as_deref())?;
            if let Some(p) = &inner.projections {
                p.apply(tx, &local_prepared)?;
                p.apply(tx, &confirmed_prepared)?;
            }
            head.note_everything(tx);
            head.replace_unpushed_edits(tx, &new_edits)?;
            head.apply_status_changes(tx, &statuses)?;
            tx.execute(
                "UPDATE steps SET state = 'pending', wait = NULL WHERE state = 'waiting' AND wait = ?1",
                [Condition::Driver.key()],
            )?;
            tx.summary();
            Ok(())
        })?;
        inner.wake_all();
        Ok(RebaseReport {
            conflicts: result["conflicts"].as_array().cloned().unwrap_or_default(),
            record_conflicts: result["record_conflicts"].as_array().cloned().unwrap_or_default(),
            dropped: result["dropped"].as_i64().unwrap_or(0),
        })
    }
}

/// The top-level operations whose unpushed edits are made in an interleaved order with `op`'s
/// (each has an edit that must come after an edit of another), which therefore cannot be committed
/// one after the other and go in one commit. Sorted by start; the first leads. Just `op` when
/// nothing is entangled with it.
pub fn cycle_group(ctx: &crate::ops::StepContext, all: &[StoredEdit], op: &str) -> Result<Vec<String>> {
    let store = ctx.store();
    let root_of = |id: &str| -> Result<String> {
        let mut at = id.to_string();
        loop {
            let parent: Option<Option<String>> =
                store.read(|db| Ok(db.query_row("SELECT parent FROM operations WHERE id = ?1", [&at], |r| r.get(0)).optional()?))?;
            match parent.flatten() {
                Some(p) => at = p,
                None => return Ok(at),
            }
        }
    };
    let mut graph: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut todo = vec![op.to_string()];
    while let Some(at) = todo.pop() {
        if graph.contains_key(&at) {
            continue;
        }
        let tree: BTreeSet<String> = ctx.pushable_tree_of(&at)?.into_iter().collect();
        let mine: Vec<StoredEdit> = all.iter().filter(|s| tree.contains(&s.edit.op)).cloned().collect();
        let mut next: Vec<String> = Vec::new();
        for dep in dependencies(&mine, all, &tree) {
            let root = root_of(&dep)?;
            let state: Option<String> =
                store.read(|db| Ok(db.query_row("SELECT state FROM operations WHERE id = ?1", [&root], |r| r.get(0)).optional()?))?;
            let state = state.unwrap_or_else(|| "pushed".into());
            if root != at && state != "pushed" && state != "discarded" && !next.contains(&root) {
                next.push(root);
            }
        }
        todo.extend(next.iter().cloned());
        graph.insert(at, next);
    }
    let mut members: BTreeSet<String> = [op.to_string()].into();
    loop {
        let mut grew = false;
        for (node, deps) in &graph {
            if !members.contains(node) && deps.iter().any(|d| members.contains(d)) {
                members.insert(node.clone());
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    let mut reach: BTreeSet<String> = [op.to_string()].into();
    let mut stack = vec![op.to_string()];
    while let Some(at) = stack.pop() {
        for d in graph.get(&at).into_iter().flatten() {
            if reach.insert(d.clone()) {
                stack.push(d.clone());
            }
        }
    }
    let mut group: Vec<(i64, String)> = Vec::new();
    for id in members.intersection(&reach) {
        let rowid: i64 = store.read(|db| Ok(db.query_row("SELECT rowid FROM operations WHERE id = ?1", [id], |r| r.get(0))?))?;
        group.push((rowid, id.clone()));
    }
    group.sort();
    Ok(group.into_iter().map(|(_, id)| id).collect())
}
