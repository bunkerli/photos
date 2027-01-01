//! The steps, ported one for one from `store/ops/steps/builtin.dart` and `push.dart`: the same
//! JSON, the same lane, touches, ordering and batching, the same behaviour.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::path::{Path, PathBuf};

use bunkerli_core::roots::placeholder::placeholder_hash;
use bunkerli_core::tree::node::normalize_name;
use bunkerli_store::ops::*;
use bunkerli_store::{Edit, Error, LocalHead, Result, StoredEdit, Target};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::specs::*;

const PASS_BYTES: i64 = 24 * 1024 * 1024;
const PASS_COUNT: i64 = 4096;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Step {
    /// Copies a file (from `source`, or the path in variable `source_var`) into the staging area
    /// and sets `var` to the copy's path; with `consume` the original is moved (or deleted after).
    StageFile {
        #[serde(default)]
        source: Option<String>,
        #[serde(default)]
        source_var: Option<String>,
        #[serde(rename = "var")]
        out_var: String,
        #[serde(default)]
        consume: bool,
    },
    /// Puts a file entry with a placeholder hash in the local head; the item shows as waiting.
    CreateEntry {
        path: Vec<String>,
        size: i64,
        #[serde(default)]
        modified: Option<i64>,
        #[serde(default)]
        created: Option<i64>,
        item_id: String,
    },
    /// Chunks and encrypts a staged file into the local blob directory.
    Encrypt {
        staged_var: String,
        hash_var: String,
        size_var: String,
        #[serde(default)]
        keep_staged: bool,
    },
    /// Replaces entries' placeholder hashes with the real ones held in variables.
    SetEntries { entries: Vec<EntrySpec> },
    EditRecords {
        index_path: Vec<String>,
        ops: Vec<Value>,
        #[serde(default)]
        ordered: bool,
        #[serde(default)]
        follow: Option<Follow>,
    },
    /// Puts files with known hashes at paths, replacing what is there.
    SetFiles { files: Vec<SetFile> },
    Remove { paths: Vec<Vec<String>> },
    Move { moves: Vec<MoveSpec> },
    Restore { entries: Vec<RestoreSpec> },
    /// Settles a file's unresolved versions: `keep` one by hash, or none to keep them all as
    /// files beside it. `expected` is the entry as the user saw it.
    ResolveConflict {
        path: Vec<String>,
        #[serde(default)]
        keep: Option<String>,
        expected: Value,
    },
    CreateFolder {
        folders: Vec<FolderSpec>,
        #[serde(default)]
        contents: Vec<Vec<String>>,
    },
    /// Puts an uploaded file's plain bytes in the preview cache under its hash and name.
    SeedPreview { hash_var: String, name: String, staged_var: String },
    /// Runs `then` only if variable `var` is set (or, with `negate`, is not).
    If {
        #[serde(rename = "var")]
        variable: String,
        then: Box<Step>,
        #[serde(default)]
        negate: bool,
    },
    /// The thumbnail of a file, drawn by the host from the staged copy. A file it cannot draw
    /// goes without one.
    MakeThumbnail { staged_var: String, kind: String },
    /// Sends this operation's (and its children's) encrypted blobs to the server, as they
    /// appear, until the operation is closed and its children are settled.
    UploadBlobs {},
    /// Builds the commit for this operation and its children and waits for the sync engine to
    /// make it.
    Push {},
    /// Deletes Lost & found items for good (`purge::Purger`); run by [super::AppSteps].
    Purge { items: Vec<Value> },
}

fn same(a: &[String], b: &[String]) -> bool {
    a == b
}

fn starts_with(path: &[String], prefix: &[String]) -> bool {
    path.len() >= prefix.len() && path[..prefix.len()] == *prefix
}

fn normalized(path: &[String]) -> Vec<String> {
    path.iter().map(|p| normalize_name(p).into_owned()).collect()
}

impl Step {
    pub fn type_name(&self) -> &'static str {
        match self {
            Step::StageFile { .. } => "stage_file",
            Step::CreateEntry { .. } => "create_entry",
            Step::Encrypt { .. } => "encrypt",
            Step::SetEntries { .. } => "set_entries",
            Step::EditRecords { .. } => "edit_records",
            Step::SetFiles { .. } => "set_files",
            Step::Remove { .. } => "remove",
            Step::Move { .. } => "move",
            Step::Restore { .. } => "restore",
            Step::ResolveConflict { .. } => "resolve_conflict",
            Step::CreateFolder { .. } => "create_folder",
            Step::SeedPreview { .. } => "seed_preview",
            Step::If { .. } => "if",
            Step::MakeThumbnail { .. } => "make_thumbnail",
            Step::UploadBlobs {} => "upload_blobs",
            Step::Push {} => "push",
            Step::Purge { .. } => "purge",
        }
    }

    /// The step as it is stored, with its dependencies if it has any.
    pub fn to_json(&self, deps: Option<&[i64]>) -> Value {
        let mut v = serde_json::to_value(self).expect("a step is plain data");
        if let (Some(deps), Value::Object(map)) = (deps, &mut v) {
            map.insert("deps".into(), json!(deps));
        }
        v
    }

    pub fn resource(&self) -> Resource {
        match self {
            Step::StageFile { .. } | Step::SeedPreview { .. } => Resource::Disk,
            Step::Encrypt { .. } => Resource::Cpu,
            Step::UploadBlobs {} | Step::Push {} | Step::Purge { .. } => Resource::Network,
            Step::MakeThumbnail { .. } => Resource::Host,
            Step::If { then, .. } => then.resource(),
            _ => Resource::None,
        }
    }

    /// Whether it goes in the core lane, which is the one writer of the local head.
    pub fn core(&self) -> bool {
        match self {
            Step::If { then, .. } => then.core(),
            Step::CreateEntry { .. }
            | Step::SetEntries { .. }
            | Step::EditRecords { .. }
            | Step::SetFiles { .. }
            | Step::Remove { .. }
            | Step::Move { .. }
            | Step::Restore { .. }
            | Step::ResolveConflict { .. }
            | Step::CreateFolder { .. } => true,
            _ => false,
        }
    }

    pub fn ordered(&self) -> bool {
        match self {
            Step::CreateEntry { .. } => true,
            Step::EditRecords { ordered, .. } => *ordered,
            Step::SetFiles { .. } | Step::Remove { .. } | Step::Move { .. } | Step::Restore { .. } | Step::ResolveConflict { .. } | Step::CreateFolder { .. } => true,
            Step::If { then, .. } => then.ordered(),
            _ => false,
        }
    }

    pub fn after_children(&self) -> bool {
        match self {
            Step::Push {} => true,
            Step::If { then, .. } => then.after_children(),
            _ => false,
        }
    }

    pub fn max_batch(&self) -> usize {
        match self {
            Step::CreateEntry { .. } | Step::SetEntries { .. } | Step::EditRecords { .. } | Step::Move { .. } => 100,
            Step::If { then, .. } => then.max_batch(),
            _ => 1,
        }
    }

    /// The paths it touches, as the step declares them (a step that is `ordered` and says nothing
    /// touches the whole head).
    pub fn touches(&self) -> Vec<Vec<String>> {
        let declared: Option<Vec<Vec<String>>> = match self {
            Step::CreateEntry { path, .. } => Some(vec![path.clone()]),
            Step::SetEntries { entries } => Some(entries.iter().map(|e| e.path.clone()).collect()),
            Step::EditRecords { index_path, ops, follow, .. } => {
                let mut out: Vec<Vec<String>> = ops
                    .iter()
                    .map(|op| {
                        let key = op.get("key").or_else(|| op.get("record").and_then(|r| r.get("key"))).and_then(|k| k.as_str());
                        match key {
                            Some(key) => {
                                let mut p = index_path.clone();
                                p.push("@record".into());
                                p.push(key.into());
                                p
                            }
                            None => index_path.clone(),
                        }
                    })
                    .collect();
                if let Some(f) = follow {
                    out.push(f.path.clone());
                }
                Some(out)
            }
            Step::SetFiles { files } => Some(files.iter().map(|f| f.path.clone()).collect()),
            Step::Remove { paths } => Some(paths.clone()),
            Step::Move { moves } => Some(moves.iter().flat_map(|m| [m.source.clone(), [m.destination.as_slice(), std::slice::from_ref(&m.name)].concat()]).collect()),
            Step::Restore { entries } => Some(entries.iter().map(|e| e.parent.clone()).collect()),
            Step::ResolveConflict { path, .. } => Some(vec![path[..path.len().saturating_sub(1)].to_vec()]),
            Step::CreateFolder { folders, .. } => Some(folders.iter().map(|f| f.path.clone()).collect()),
            Step::If { then, .. } => Some(then.touches()),
            _ => None,
        };
        declared.unwrap_or_else(|| if self.ordered() { vec![vec![]] } else { vec![] })
    }

    /// `touches`, plus where the items it refers to are now (a rename may have moved them).
    fn scheduled_touches(&self, db: &Connection, head: &LocalHead) -> Result<Vec<Vec<String>>> {
        Ok(match self {
            Step::If { then, .. } => then.scheduled_touches(db, head)?,
            Step::SetEntries { entries } => {
                let mut out = self.touches();
                for e in entries {
                    if let Some(status) = head.status_of(db, &e.item_id)? {
                        out.push(status.path);
                    }
                }
                out
            }
            Step::EditRecords { follow: Some(f), .. } => {
                let mut out = self.touches();
                if let Some(status) = head.status_of(db, &f.item)? {
                    out.push(status.path);
                }
                out
            }
            _ => self.touches(),
        })
    }

    pub fn info(&self, dependencies: Option<Vec<i64>>, db: &Connection, head: &LocalHead) -> Result<StepInfo> {
        let host_input = match self {
            Step::MakeThumbnail { staged_var, kind } => Some(json!({"source": {"$var": staged_var}, "kind": kind})),
            _ => None,
        };
        Ok(StepInfo {
            kind: self.type_name().into(),
            resource: self.resource(),
            core: self.core(),
            ordered: self.ordered(),
            after_children: self.after_children(),
            max_batch: self.max_batch(),
            touches: self.scheduled_touches(db, head)?.iter().map(|p| normalized(p)).collect(),
            dependencies,
            host_input,
            optional: matches!(self, Step::MakeThumbnail { .. }),
        })
    }
}

// ---- running

async fn copy_whole(from: &Path, to: &Path) -> Result<()> {
    if let (Ok(target), Ok(source)) = (std::fs::metadata(to), std::fs::metadata(from)) {
        if target.len() == source.len() {
            return Ok(());
        }
    }
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = PathBuf::from(format!("{}.part", to.display()));
    let result = std::fs::copy(from, &part).and_then(|_| std::fs::rename(&part, to));
    if let Err(e) = result {
        let _ = std::fs::remove_file(&part);
        return Err(e.into());
    }
    Ok(())
}

/// Moves `from` to `to` instead of copying it, so a temporary file is written once. False when it
/// cannot be moved (another volume) and has to be copied. A move that finished before a crash left
/// the original gone and the target in place, which counts as moved.
fn move_whole(from: &Path, to: &Path) -> bool {
    if !from.exists() {
        return to.exists();
    }
    if let Some(dir) = to.parent() {
        if std::fs::create_dir_all(dir).is_err() {
            return false;
        }
    }
    std::fs::rename(from, to).is_ok()
}

fn mismatch_message(prepared: &Value, edits: usize) -> Option<String> {
    let all = prepared["mismatches"].as_array()?;
    let m = all.first()?;
    Some(format!(
        "the vault changed under {} in a way this device could not reconcile (expected {}, found {}, wanted {}); {} of {edits} edit(s) clash, and it and everything that depends on it stays unsent",
        m["edit"]["target"], m["edit"]["before"], m["current"], m["edit"]["after"], all.len()
    ))
}

pub async fn run(step: &Step, ctx: &mut StepContext) -> Result<Outcome> {
    match step {
        Step::StageFile { source, source_var, out_var, consume } => {
            let from = match (source, source_var) {
                (Some(s), _) => s.clone(),
                (None, Some(v)) => ctx.require_var(v)?.to_string(),
                _ => return Err(Error::Format("a stage step needs a source".into())),
            };
            let to = ctx.staging_dir()?.join(&ctx.op).join(ctx.index.to_string());
            if *consume && move_whole(Path::new(&from), &to) {
                ctx.set_var(out_var, &to.to_string_lossy());
                return Ok(Outcome::Done);
            }
            copy_whole(Path::new(&from), &to).await?;
            ctx.set_var(out_var, &to.to_string_lossy());
            if *consume {
                ctx.remove_after_commit(from);
            }
            Ok(Outcome::Done)
        }
        Step::CreateEntry { path, size, modified, created, item_id } => {
            if path.is_empty() {
                return Err(Error::Format("an entry needs a path".into()));
            }
            let hash = placeholder_hash(&ctx.op, path);
            let mut entry = json!({"name": path.last().unwrap(), "hash": hash, "type": "file", "size": size, "id": item_id});
            if let Some(m) = modified {
                entry["modified"] = json!(m);
            }
            if let Some(c) = created {
                entry["created"] = json!(c);
            }
            ctx.draft(vec![json!({"kind": "set_files", "files": [{"path": path, "entry": entry}]})]).await?;
            ctx.set_status(item_id, path, "waiting", None);
            Ok(Outcome::Done)
        }
        Step::Encrypt { staged_var, hash_var, size_var, keep_staged } => {
            let staged = ctx.require_var(staged_var)?.to_string();
            let batch = ctx.store().read(|db| bunkerli_store::ops::db::upload_batch_of(db, &ctx.op))?;
            let added = ctx.engine_call("encrypt_file_local", json!({"path": staged, "op": ctx.op, "batch": batch})).await?;
            ctx.set_var(hash_var, added["hash"].as_str().unwrap_or_default());
            ctx.set_var(size_var, &added["size"].as_i64().unwrap_or(0).to_string());
            if !*keep_staged {
                ctx.remove_after_commit(staged);
            }
            Ok(Outcome::Done)
        }
        Step::SetEntries { entries } => {
            ctx.lock_head().await?;
            let mut dropped: Vec<Vec<String>> = Vec::new();
            let mut resolved: Vec<(String, String, i64, Option<Vec<String>>)> = Vec::new();
            let mut considered = 0;
            let head = ctx.head().clone();
            for e in entries {
                let status = ctx.store().read(|db| head.status_of(db, &e.item_id))?;
                let placeholder = placeholder_hash(&ctx.op, &e.path);
                if e.optional && ctx.variable(&e.hash_var).is_none() {
                    if let Some(status) = status {
                        let current = ctx.lookup(&status.path).await?;
                        if current.is_some_and(|c| c["hash"] == placeholder.as_str()) {
                            dropped.push(status.path);
                        }
                    }
                    continue;
                }
                let hash = ctx.require_var(&e.hash_var)?.to_string();
                let size: i64 = ctx.require_var(&e.size_var)?.parse().map_err(|_| Error::Format("a size is not a number".into()))?;
                if status.is_some() {
                    considered += 1;
                }
                resolved.push((placeholder, hash, size, status.map(|s| s.path)));
            }
            if !dropped.is_empty() {
                ctx.draft(vec![json!({"kind": "remove", "paths": dropped})]).await?;
            }
            if resolved.is_empty() {
                return Ok(Outcome::Done);
            }
            let requests: Vec<Value> = resolved
                .iter()
                .map(|(placeholder, hash, size, at)| json!({"kind": "substitute", "placeholder": placeholder, "hash": hash, "size": size, "at": at}))
                .collect();
            ctx.draft(requests).await?;
            if considered == 0 && entries.iter().any(|e| !e.optional) {
                ctx.set_var("orphaned", "1");
            }
            Ok(Outcome::Done)
        }
        Step::EditRecords { index_path, ops, follow, .. } => {
            ctx.lock_head().await?;
            let mut path = index_path.clone();
            if let Some(f) = follow {
                let head = ctx.head().clone();
                if let Some(status) = ctx.store().read(|db| head.status_of(db, &f.item))? {
                    let (was, now) = (&f.path, &status.path);
                    if !same(was, now) && was.len() > 1 && now.len() > 1 && starts_with(index_path, &was[..was.len() - 1]) {
                        path = now[..now.len() - 1].iter().cloned().chain(index_path[was.len() - 1..].iter().cloned()).collect();
                    }
                }
            }
            ctx.draft(vec![json!({"kind": "edit_records", "index_path": path, "ops": ops})]).await?;
            Ok(Outcome::Done)
        }
        Step::SetFiles { files } => {
            ctx.draft(vec![json!({"kind": "set_files", "files": files})]).await?;
            Ok(Outcome::Done)
        }
        Step::Remove { paths } => {
            ctx.draft(vec![json!({"kind": "remove", "paths": paths})]).await?;
            Ok(Outcome::Done)
        }
        Step::Move { moves } => {
            ctx.draft(vec![json!({"kind": "move", "moves": moves})]).await?;
            Ok(Outcome::Done)
        }
        Step::ResolveConflict { path, keep, expected } => {
            ctx.draft(vec![json!({"kind": "resolve_conflict", "path": path, "keep": keep, "expected": expected})]).await?;
            Ok(Outcome::Done)
        }
        Step::Restore { entries } => {
            ctx.draft(vec![json!({"kind": "restore", "items": entries})]).await?;
            Ok(Outcome::Done)
        }
        Step::CreateFolder { folders, contents } => {
            ctx.draft(vec![json!({"kind": "create_folders", "folders": folders, "contents": contents})]).await?;
            for f in folders {
                ctx.set_status(&f.item_id, &f.path, "waiting", None);
            }
            Ok(Outcome::Done)
        }
        Step::SeedPreview { hash_var, name, staged_var } => {
            let (hash, staged) = (ctx.variable(hash_var).map(String::from), ctx.variable(staged_var).map(String::from));
            let (Some(hash), Some(staged)) = (hash, staged) else { return Ok(Outcome::Done) };
            if let Ok(dir) = ctx.preview_dir() {
                let target = dir.join(&hash).join(name);
                copy_whole(Path::new(&staged), &target).await?;
                ctx.preview_cache_written = true;
            }
            ctx.remove_after_commit(staged);
            Ok(Outcome::Done)
        }
        Step::If { variable, then, negate } => {
            if ctx.variable(variable).is_some() == *negate {
                Ok(Outcome::Done)
            } else {
                Box::pin(run(then, ctx)).await
            }
        }
        Step::MakeThumbnail { .. } => Err(Error::Format("a host step is run by the host".into())),
        Step::UploadBlobs {} => upload_blobs(ctx).await,
        Step::Push {} => push(ctx).await,
        Step::Purge { .. } => Err(Error::Format("a permanent deletion is run by the app's steps".into())),
    }
}

async fn upload_blobs(ctx: &mut StepContext) -> Result<Outcome> {
    if !ctx.condition(&Condition::UploadsAllowed) {
        return Ok(Outcome::WaitFor(Condition::UploadsAllowed));
    }
    // Blobs are found by the batch recorded on them, not by listing every operation in it; blobs
    // recorded before they had one are given to this batch once per run of the step.
    let mut adopted = false;
    loop {
        if ctx.cancelled() {
            return Err(Error::Cancelled);
        }
        let seen = ctx.children_seen()?;
        let pending = ctx.engine_call("local_blobs_pending", json!({"batch": ctx.op, "limit": PASS_COUNT})).await?;
        if pending["unassigned"].as_bool() == Some(true) && !adopted {
            adopted = true;
            let ids = ctx.tree()?;
            ctx.engine_call("local_blobs_adopt", json!({"batch": ctx.op, "ops": ids})).await?;
            continue;
        }
        let items = pending["items"].as_array().cloned().unwrap_or_default();
        if items.is_empty() {
            if !ctx.children_settled()? {
                return Ok(Outcome::WaitFor(Condition::ChildrenChanged { op: ctx.op.clone(), seen }));
            }
            let ids = ctx.tree()?;
            let head = ctx.head().clone();
            ctx.store().write(|tx| head.mark_uploading(tx, &ids))?;
            log::info!("operation {}: every blob is on the server", ctx.op);
            return Ok(Outcome::Done);
        }
        let mut slice: Vec<String> = Vec::new();
        let mut owners: BTreeSet<String> = BTreeSet::new();
        let mut owner_of: HashMap<String, String> = HashMap::new();
        let mut bytes = 0i64;
        for blob in &items {
            let size = blob["size"].as_i64().unwrap_or(0);
            if bytes > 0 && bytes + size > PASS_BYTES {
                break;
            }
            bytes += size;
            let hash = blob["hash"].as_str().unwrap_or_default().to_string();
            if let Some(op) = blob["op"].as_str() {
                owners.insert(op.to_string());
                owner_of.insert(hash.clone(), op.to_string());
            }
            slice.push(hash);
        }
        let sending: Vec<String> = owners.iter().cloned().collect();
        let head = ctx.head().clone();
        ctx.store().write(|tx| head.mark_uploading(tx, &sending))?;
        // Each file's waiters hear of its blobs as they land, not once the whole pass has gone.
        let store = ctx.store().clone();
        let on_sent = Arc::new(move |done: &[String]| {
            let mut changes = bunkerli_store::ChangeSet::default();
            changes.progress.extend(done.iter().filter_map(|h| owner_of.get(h).cloned()));
            if !changes.progress.is_empty() {
                store.publish_local(&changes);
            }
        });
        ctx.send_blobs(slice, on_sent).await?;
        owners.insert(ctx.op.clone());
        ctx.store().write(|tx| {
            for op in &owners {
                tx.progress(op);
            }
            Ok(())
        })?;
        ctx.progress(pending["sent"].as_i64().unwrap_or(0) + bytes, pending["total"].as_i64().unwrap_or(0));
    }
}

/// Builds the commit for this operation and its children and waits for the sync engine to make it:
/// the root is prepared on the confirmed head, its new nodes are sent, and the step waits on
/// `Driver` until `Ops::push_done` says the commit is on the server.
async fn push(ctx: &mut StepContext) -> Result<Outcome> {
    let store = ctx.store().clone();
    let op = ctx.op.clone();
    if ctx.other_commit_in_flight()? || !ctx.takes_turn()? {
        return Ok(Outcome::WaitFor(Condition::DriverTurn));
    }
    ctx.lock_head().await?;
    let head = ctx.head().clone();
    let all: Vec<StoredEdit> = store.read(|db| head.unpushed_edits(db, None))?;
    let group = cycle_group(ctx, &all, &op)?;
    if group.len() > 1 {
        let leader = &group[0];
        if *leader != op {
            return Ok(Outcome::WaitFor(Condition::OperationPushed { op: leader.clone() }));
        }
        let others: Vec<String> = group[1..].to_vec();
        if !store.read(|db| bunkerli_store::ops::db::group_at_push(db, &others))? {
            return Ok(Outcome::WaitFor(Condition::GroupAtPush { ops: others }));
        }
    }
    let mut ids: Vec<String> = Vec::new();
    for member in &group {
        ids.extend(ctx.pushable_tree_of(member)?);
    }
    let tree: BTreeSet<String> = ids.iter().cloned().collect();
    let mine: Vec<StoredEdit> = all.iter().filter(|s| tree.contains(&s.edit.op)).cloned().collect();

    for dep in dependencies(&mine, &all, &tree) {
        let state: Option<String> =
            store.read(|db| Ok(db.query_row("SELECT state FROM operations WHERE id = ?1", [&dep], |r| r.get(0)).optional()?))?;
        if let Some(state) = state {
            if state != "pushed" && state != "discarded" {
                return Ok(Outcome::WaitFor(Condition::OperationPushed { op: dep }));
            }
        }
    }

    // Read only now: an operation found to be pushed above is in this head, since it is marked
    // pushed in the same transaction that moves the head.
    let (confirmed, subs) = store.read(|db| Ok((head.confirmed(db)?, head.substitutions(db)?)))?;
    let edits: Vec<Edit> = mine.iter().map(|s| s.edit.edit.clone()).collect();
    let prepared = match ctx.engine_call("push_prepare", json!({"confirmed": confirmed, "edits": edits, "substitutions": subs})).await {
        Err(Error::NotUploaded(message)) => return Ok(Outcome::Fail(message)),
        other => other?,
    };
    if let Some(message) = mismatch_message(&prepared, edits.len()) {
        log::error!("operation {op} cannot be committed: {message}");
        return Ok(Outcome::Fail(message));
    }
    let changes_tree = edits.iter().any(|e| !matches!(e.target, Target::Substitute(_)));
    let root = prepared["root"].as_str().map(String::from);
    if root == confirmed || !changes_tree {
        store.write(|tx| finalize_push(tx, &head, &ids, None).map(|_| ()))?;
        return Ok(Outcome::Done);
    }
    let root = root.ok_or_else(|| Error::Format("a commit with no root".into()))?;
    let missing = ctx.engine_call("local_blobs_missing", json!({"ops": ids})).await?;
    if let Some(h) = missing["missing"].as_array().and_then(|m| m.first()).and_then(|h| h.as_str()) {
        return Ok(Outcome::Fail(format!("the server does not have {}, which this device uploaded", &h[..h.len().min(12)])));
    }
    ctx.engine_call("push_upload", json!({"root": root})).await?;
    let seq: i64 = store.read(|db| {
        Ok(db.query_row("SELECT COALESCE(MAX(CAST(value AS INTEGER)), 0) + 1 FROM vars WHERE name = 'push_seq'", [], |r| r.get(0))?)
    })?;
    ctx.save_vars(
        &[
            ("push_root".to_string(), root),
            ("push_parent".to_string(), confirmed.unwrap_or_default()),
            ("push_seq".to_string(), seq.to_string()),
            ("push_ops".to_string(), serde_json::to_string(&ids)?),
        ]
        .into_iter()
        .collect(),
    )?;
    Ok(Outcome::WaitFor(Condition::Driver))
}
