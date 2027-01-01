//! Tree and crypto work the host drives: it passes roots, edits and substitutions in and gets
//! roots, edits and status changes back. Nothing here reads or writes the host's roots, edits,
//! statuses, operations or projections; the only state is the node store (and the blobs
//! encrypted for upload).
//!
//! Item status changes come back as data. The host applies them in this order: sets, clears
//! and drops as listed; then every move at once (so two items swapping places end in each
//! other's); then the conflict marks (the item now at that path, or a new one named
//! `path:<path>`, is set to `conflicted`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::tree::children::{TreeKind, children_of};
use crate::roots::changes::{OwnedItem, changes_between, prefetch_steps as prefetch_root_steps};
use crate::roots::edits::{DraftCore, Edit, Target, MoveRequest, RestoreRequest, apply_edits_cas, resolve_placeholders, substitutions};
use crate::roots::nodes::NodeTable;
use crate::roots::placeholder::is_placeholder;
use crate::conflict::rebase::rebase_edits;
use crate::roots::StoredEdit;
use crate::store::Store;
use crate::tree::node::TreeEntry;
use crate::tree::photo_index::record_to_json;
use crate::vault::{Engine, Op};

pub struct Ctx<'a> {
    pub engine: &'a Engine,
    pub store: &'a Arc<Store>,
    pub blob_dir: Option<&'a Path>,
}

impl Ctx<'_> {
    fn table(&self) -> Result<&Arc<NodeTable>> {
        self.engine.vault().nodes().ok_or_else(|| Error::Format("this engine was opened without a store_dir".into()))
    }

    fn keep_nodes(&self, nodes: &[(String, Vec<u8>)]) -> Result<()> {
        if nodes.is_empty() {
            return Ok(());
        }
        let table = self.table()?;
        self.store.write(|tx| table.insert_local(tx, nodes))
    }

    fn blob_dir(&self) -> Result<&Path> {
        self.blob_dir.ok_or_else(|| Error::Format("this engine was opened without a store_dir".into()))
    }
}

/// An edit with the operation and step that made it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct OpEdit {
    pub op: String,
    pub step: i64,
    #[serde(flatten)]
    pub edit: Edit,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Substitution {
    pub placeholder: String,
    pub hash: String,
    #[serde(default)]
    pub size: Option<u64>,
}

fn subs_map(list: &[Substitution]) -> HashMap<String, (String, Option<u64>)> {
    list.iter().map(|s| (s.placeholder.clone(), (s.hash.clone(), s.size))).collect()
}

fn subs_list(map: HashMap<String, (String, Option<u64>)>) -> Vec<Substitution> {
    let mut out: Vec<Substitution> = map.into_iter().map(|(placeholder, (hash, size))| Substitution { placeholder, hash, size }).collect();
    out.sort_by(|a, b| a.placeholder.cmp(&b.placeholder));
    out
}

fn parse<T: serde::de::DeserializeOwned>(a: &Value, field: &str) -> Result<T> {
    serde_json::from_value(a.get(field).cloned().unwrap_or(Value::Null)).map_err(|e| Error::Format(format!("{field}: {e}")))
}

fn parse_or_default<T: serde::de::DeserializeOwned + Default>(a: &Value, field: &str) -> Result<T> {
    match a.get(field) {
        None | Some(Value::Null) => Ok(T::default()),
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| Error::Format(format!("{field}: {e}"))),
    }
}

fn text(a: &Value, field: &str) -> Option<String> {
    a.get(field).and_then(Value::as_str).map(str::to_string)
}

fn mismatches_json(list: &[crate::roots::edits::Mismatch]) -> Value {
    Value::Array(list.iter().map(|m| json!({ "position": m.position, "edit": m.edit, "current": m.current })).collect())
}

#[derive(Deserialize)]
struct FileReq {
    path: Vec<String>,
    entry: TreeEntry,
}

#[derive(Deserialize)]
struct FolderReq {
    path: Vec<String>,
    item_id: String,
}

#[derive(Deserialize)]
struct MoveReq {
    source: Vec<String>,
    destination: Vec<String>,
    name: String,
}

#[derive(Deserialize)]
struct RestoreReq {
    parent: Vec<String>,
    name: String,
    entry: TreeEntry,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Request {
    SetFiles { files: Vec<FileReq> },
    CreateFolders { folders: Vec<FolderReq>, #[serde(default)] contents: Vec<Vec<String>> },
    Remove { paths: Vec<Vec<String>> },
    Move { moves: Vec<MoveReq> },
    Restore { items: Vec<RestoreReq> },
    ResolveConflict { path: Vec<String>, #[serde(default)] keep: Option<String>, expected: TreeEntry },
    EditRecords { index_path: Vec<String>, ops: Vec<Value> },
    Substitute { placeholder: String, hash: String, size: u64, #[serde(default)] at: Option<Vec<String>> },
    SetStatus { item: String, path: Vec<String>, state: String, #[serde(default)] error: Option<String> },
    ClearStatus { item: String },
    ApplyUntracked { edits: Vec<Edit> },
}

fn apply_request(d: &mut DraftCore, request: Request, op: &str) -> Result<Value> {
    Ok(match request {
        Request::SetFiles { files } => {
            d.set_files(files.into_iter().map(|f| (f.path, f.entry)).collect())?;
            Value::Null
        }
        Request::CreateFolders { folders, contents } => {
            d.create_folders(folders.into_iter().map(|f| (f.path, f.item_id)).collect(), &contents)?;
            Value::Null
        }
        Request::Remove { paths } => {
            d.remove(paths)?;
            Value::Null
        }
        Request::Move { moves } => {
            let placed = d.move_items(moves.into_iter().map(|m| MoveRequest { source: m.source, destination: m.destination, name: m.name }).collect())?;
            json!({ "placed": placed })
        }
        Request::Restore { items } => {
            let placed = d.restore(items.into_iter().map(|i| RestoreRequest { parent: i.parent, name: i.name, entry: i.entry }).collect())?;
            json!({ "placed": placed })
        }
        Request::ResolveConflict { path, keep, expected } => {
            let placed = d.resolve_conflict(&path, keep.as_deref(), &expected)?;
            json!({ "placed": placed })
        }
        Request::EditRecords { index_path, ops } => {
            let outcome = d.edit_records(&index_path, ops)?;
            let conflicts: Vec<Value> =
                outcome.conflicts.iter().map(|c| json!({
                        "key": c.key,
                        "field": c.field,
                        "theirs": c.theirs.as_ref().map(|v| crate::tree::photo_index::value_to_json(c.field, v)),
                        "ours": c.ours.as_ref().map(|v| crate::tree::photo_index::value_to_json(c.field, v)),
                    })).collect();
            json!({ "skipped": outcome.skipped, "conflicts": conflicts })
        }
        Request::Substitute { placeholder, hash, size, at } => {
            d.substitute(&placeholder, &hash, size, at.as_deref())?;
            Value::Null
        }
        Request::SetStatus { item, path, state, error } => {
            d.set_status(&item, &path, &state, op, error.as_deref());
            Value::Null
        }
        Request::ClearStatus { item } => {
            d.clear_status(&item);
            Value::Null
        }
        Request::ApplyUntracked { edits } => {
            let mismatches = d.apply_untracked(&edits)?;
            json!({ "mismatches": mismatches_json(&mismatches) })
        }
    })
}

/// Applies `requests` in order to `base`, all or nothing. The nodes made are kept in the node
/// table as not yet on the server, so the root is readable at once. Returns the new root, the
/// edits made, the substitutions among them, the changes to make to item statuses, and what
/// each request answered.
pub fn draft_apply(ctx: &Ctx, a: &Value) -> Result<Value> {
    let root_name = text(a, "root").unwrap_or_else(|| "vault".into());
    let base = text(a, "base");
    let op = text(a, "op").unwrap_or_default();
    let requests: Vec<Request> = parse(a, "requests")?;
    let mut draft = DraftCore::new(ctx.engine.vault().clone(), ctx.engine.local_batch(), &root_name, base);
    let batched = a["batch"].as_bool().unwrap_or(false);
    let mut results = vec![Value::Null; requests.len()];
    let mut edit_owners = Vec::new();
    let mut status_owners = Vec::new();
    let mut pending = requests.into_iter().enumerate().peekable();
    while let Some((owner, request)) = pending.next() {
        let start = draft.edits().len();
        let status_start = draft.status_count();
        let mut paths: Vec<(usize, Vec<String>)> = Vec::new();
        let mut keys: HashMap<String, usize> = HashMap::new();
        match request {
            Request::SetFiles { mut files } => {
                let norm = |p: &[String]| p.iter().map(|n| crate::tree::node::normalize_name(n).into_owned()).collect::<Vec<_>>();
                paths.extend(files.iter().map(|f| (owner, norm(&f.path))));
                while let Some((_, Request::SetFiles { files: next })) = pending.peek() {
                    if next.iter().any(|f| {
                        let path = norm(&f.path);
                        paths.iter().any(|(_, p)| path.starts_with(p) || p.starts_with(&path))
                    }) {
                        break;
                    }
                    let (next_owner, Request::SetFiles { files: next }) = pending.next().unwrap() else { unreachable!() };
                    paths.extend(next.iter().map(|f| (next_owner, norm(&f.path))));
                    files.extend(next);
                }
                apply_request(&mut draft, Request::SetFiles { files }, &op)?;
            }
            Request::Substitute { placeholder, hash, size, at } => {
                let mut owners = vec![owner];
                let mut substitutions = vec![(placeholder, hash, size, at)];
                while matches!(pending.peek(), Some((_, Request::Substitute { .. }))) {
                    let (next_owner, Request::Substitute { placeholder, hash, size, at }) = pending.next().unwrap() else { unreachable!() };
                    owners.push(next_owner);
                    substitutions.push((placeholder, hash, size, at));
                }
                draft.substitute_many(substitutions)?;
                edit_owners.extend(owners);
                continue;
            }
            Request::EditRecords { index_path, mut ops } => {
                let key = |v: &Value| v["key"].as_str().or_else(|| v["record"]["key"].as_str()).map(str::to_string);
                for edit in &ops {
                    if let Some(k) = key(edit) { keys.insert(k, owner); }
                }
                let mut owners = vec![owner];
                while let Some((_, Request::EditRecords { index_path: next_path, ops: next })) = pending.peek() {
                    if !batched || next_path != &index_path || next.iter().any(|edit| key(edit).is_none_or(|k| keys.contains_key(&k))) {
                        break;
                    }
                    let (next_owner, Request::EditRecords { ops: next, .. }) = pending.next().unwrap() else { unreachable!() };
                    for edit in &next {
                        if let Some(k) = key(edit) { keys.insert(k, next_owner); }
                    }
                    owners.push(next_owner);
                    ops.extend(next);
                }
                let result = apply_request(&mut draft, Request::EditRecords { index_path, ops }, &op)?;
                for owner in owners { results[owner] = result.clone(); }
            }
            request => { results[owner] = apply_request(&mut draft, request, &op)?; }
        }
        status_owners.extend(std::iter::repeat_n(owner, draft.status_count() - status_start));
        for edit in &draft.edits()[start..] {
            let edit_owner = match &edit.target {
                Target::Path(path) => paths.iter().find(|(_, p)| p == path)
                    .or_else(|| paths.iter().find(|(_, p)| p.starts_with(path)))
                    .map(|(owner, _)| *owner).unwrap_or(owner),
                Target::Record { key, .. } => keys.get(key).copied().unwrap_or(owner),
                _ => owner,
            };
            edit_owners.push(edit_owner);
        }
    }
    let made = draft.finish();
    ctx.keep_nodes(&made.nodes)?;
    let subs = substitutions(&made.edits);
    Ok(json!({
        "root": made.root,
        "edits": made.edits,
        "edit_owners": edit_owners,
        "status_owners": status_owners,
        "substitutions": subs_list(subs),
        "status_changes": made.statuses,
        "untracked": made.untracked,
        "results": results,
    }))
}

/// Applies `edits` (placeholders resolved through `substitutions`) to `base`, each only where
/// the root holds its `before`. The edits that did not match are reported and skipped.
pub fn apply_edits(ctx: &Ctx, a: &Value) -> Result<Value> {
    let base = text(a, "base");
    let edits: Vec<Edit> = parse(a, "edits")?;
    let subs: Vec<Substitution> = parse_or_default(a, "substitutions")?;
    let resolved = resolve_placeholders(&edits, &subs_map(&subs));
    let batch = ctx.engine.local_batch();
    let (root, mismatches) = apply_edits_cas(&batch, base, &resolved)?;
    ctx.keep_nodes(&batch.take_local_nodes())?;
    Ok(json!({ "root": root, "mismatches": mismatches_json(&mismatches) }))
}

/// Moves `edits` (the unpushed ones, oldest first, with their operations and steps) from
/// `old_confirmed` to `new_confirmed` by the rebase rules.
pub fn rebase(ctx: &Ctx, a: &Value) -> Result<Value> {
    let old = text(a, "old_confirmed");
    let new = text(a, "new_confirmed");
    let edits: Vec<OpEdit> = parse(a, "edits")?;
    let subs: Vec<Substitution> = parse_or_default(a, "substitutions")?;
    let device = text(a, "device").unwrap_or_else(|| "device".into());
    let stamp = text(a, "stamp").unwrap_or_else(|| crate::conflict::naming::format_stamp(crate::time::SystemTime::now().duration_since(crate::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)));
    let stored: Vec<StoredEdit> = edits.into_iter().enumerate().map(|(i, e)| StoredEdit { seq: i as i64, op: e.op, step: e.step, edit: e.edit }).collect();
    let done = rebase_edits(ctx.engine, old.as_deref(), new.as_deref(), &stored, &subs_map(&subs), &device, &stamp)?;
    ctx.keep_nodes(&done.batch.take_local_nodes())?;
    let edits: Vec<OpEdit> = done.edits.into_iter().map(|s| OpEdit { op: s.op, step: s.step, edit: s.edit }).collect();
    Ok(json!({
        "root": done.root,
        "edits": edits,
        "conflicts": done.report.conflicts,
        "record_conflicts": done.report.record_conflicts,
        "dropped": done.report.dropped,
        "status_changes": done.statuses,
    }))
}

/// The root a commit on `confirmed` would have once `edits` are made. Refuses an entry that
/// still carries a placeholder, and reports edits that do not fit.
pub fn push_prepare(ctx: &Ctx, a: &Value) -> Result<Value> {
    let confirmed = text(a, "confirmed");
    let edits: Vec<Edit> = parse(a, "edits")?;
    let subs: Vec<Substitution> = parse_or_default(a, "substitutions")?;
    let resolved = resolve_placeholders(&edits, &subs_map(&subs));
    let mut unresolved: Vec<&Vec<String>> = Vec::new();
    for e in &resolved {
        let crate::roots::edits::Target::Path(p) = &e.target else { continue };
        unresolved.retain(|u| if e.after.is_none() { !u.starts_with(p) } else { *u != p });
        if e.after.as_ref().is_some_and(|after| after["hash"].as_str().is_some_and(is_placeholder)) {
            unresolved.push(p);
        }
    }
    if let Some(p) = unresolved.first() {
        return Err(Error::NotUploaded(format!("{} has not been uploaded yet, so it cannot be committed", p.join("/"))));
    }
    let batch = ctx.engine.local_batch();
    let (root, mismatches) = apply_edits_cas(&batch, confirmed, &resolved)?;
    ctx.keep_nodes(&batch.take_local_nodes())?;
    Ok(json!({ "root": root, "mismatches": mismatches_json(&mismatches) }))
}

/// The nodes under `roots` that the server does not have, parents before children, stopping at
/// nodes it has (or that this device has only as a copy of the server's).
fn unpushed_under(ctx: &Ctx, roots: Vec<(String, TreeKind)>) -> Result<Vec<(String, Vec<u8>)>> {
    let table = ctx.table()?;
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    let mut todo = roots;
    while let Some((hash, kind)) = todo.pop() {
        if !seen.insert(hash.clone()) {
            continue;
        }
        if table.is_pushed(&hash)? != Some(false) {
            continue;
        }
        let plain = table.get(&hash)?.ok_or_else(|| Error::NotFound(format!("node {hash}")))?;
        todo.extend(children_of(&hash, &plain, kind)?.nodes);
        out.push((hash, plain));
    }
    Ok(out)
}

/// Sends the nodes under `root` that are not on the server, and marks them as sent.
pub fn push_upload(ctx: &Ctx, a: &Value) -> Result<Value> {
    let root = text(a, "root").ok_or_else(|| Error::Format("missing root".into()))?;
    let nodes = unpushed_under(ctx, vec![(root, TreeKind::Dir)])?;
    let vault = ctx.engine.vault();
    let mut bytes = 0u64;
    let mut items = Vec::with_capacity(nodes.len());
    for (hash, plain) in &nodes {
        let enc = crate::crypto::content_encrypt(plain, &vault.key);
        if &enc.hash != hash {
            return Err(Error::Format("a node of this device does not encrypt to its hash".into()));
        }
        bytes += enc.bytes.len() as u64;
        items.push((enc.hash, enc.bytes));
    }
    if !items.is_empty() {
        ctx.engine.batch().send_blobs(items)?;
        let table = ctx.table()?;
        let hashes: Vec<String> = nodes.iter().map(|(h, _)| h.clone()).collect();
        ctx.store.write(|tx| table.mark_pushed(tx, &hashes))?;
    }
    Ok(json!({ "nodes": nodes.len(), "bytes": bytes }))
}

fn item_json(item: &OwnedItem) -> Value {
    match item {
        OwnedItem::Entry { path, entry } => json!({ "kind": "entry", "path": path, "entry": entry }),
        OwnedItem::Record { index, record } => json!({ "kind": "record", "index": index, "record": record_to_json(record) }),
    }
}

/// Reads ahead the nodes that moving through `roots` one after another reads under the folders
/// `under`, a level at a time across all of them.
pub fn prefetch_steps(ctx: &Ctx, a: &Value) -> Result<Value> {
    let roots: Vec<Option<String>> = parse(a, "roots")?;
    let under: Vec<Vec<String>> = parse_or_default(a, "under")?;
    let rounds = prefetch_root_steps(ctx.engine, &roots, &under)?;
    Ok(json!({ "rounds": rounds }))
}

/// The items (entries and photo records) that differ between two roots under a folder: those
/// that went first, then those that changed, then those that appeared.
pub fn item_changes(ctx: &Ctx, a: &Value) -> Result<Value> {
    let old = text(a, "old");
    let new = text(a, "new");
    let under: Vec<String> = parse_or_default(a, "under")?;
    let changes = changes_between(ctx.engine, old.as_deref(), new.as_deref(), &under)?;
    let list: Vec<Value> = changes
        .iter()
        .map(|c| json!({ "old": c.old.as_ref().map(item_json), "new": c.new.as_ref().map(item_json), "uploaded": c.uploaded }))
        .collect();
    Ok(json!({ "changes": list }))
}

fn blob_file(dir: &Path, hash: &str) -> PathBuf {
    dir.join(&hash[..2]).join(hash)
}

/// Chunks and encrypts the file at `path` into the local blob directory. The blobs written are
/// recorded against `op` until they are sent or deleted.
pub fn encrypt_file_local(ctx: &Ctx, a: &Value) -> Result<Value> {
    let path = text(a, "path").ok_or_else(|| Error::Format("missing path".into()))?;
    let op = text(a, "op").unwrap_or_default();
    let batch = text(a, "batch");
    let dir = ctx.blob_dir()?;
    let (added, blobs) = ctx.engine.local_batch().encrypt_file_local(Path::new(&path), dir, &Op::default())?;
    local::record(ctx, &op, batch.as_deref(), &blobs)?;
    let listed: Vec<Value> = blobs.iter().map(|(h, s)| json!({ "hash": h, "size": s })).collect();
    Ok(json!({ "hash": added.hash, "size": added.size, "blobs": listed }))
}

/// The local blobs of `ops` (or of the upload `batch`) not yet sent, and how many bytes of them
/// are sent and in all. By batch it also says whether any unsent blob has no batch yet
/// (`unassigned`, recorded before blobs had one), for [`local_blobs_adopt`].
pub fn local_blobs_pending(ctx: &Ctx, a: &Value) -> Result<Value> {
    let limit = a.get("limit").and_then(Value::as_u64).unwrap_or(4096) as usize;
    let (items, sent, total, unassigned) = match text(a, "batch") {
        Some(batch) => local::pending_in_batch(ctx.store, &batch, limit)?,
        None => {
            let ops: Vec<String> = parse_or_default(a, "ops")?;
            let (items, sent, total) = local::pending(ctx.store, &ops, limit)?;
            (items, sent, total, false)
        }
    };
    let items: Vec<Value> = items.into_iter().map(|(hash, size, op)| json!({ "hash": hash, "size": size, "op": op })).collect();
    Ok(json!({ "items": items, "sent": sent, "total": total, "unassigned": unassigned }))
}

/// Gives the local blobs of `ops` that have no batch yet to `batch`.
pub fn local_blobs_adopt(ctx: &Ctx, a: &Value) -> Result<Value> {
    let batch = text(a, "batch").ok_or_else(|| Error::Format("missing batch".into()))?;
    let ops: Vec<String> = parse_or_default(a, "ops")?;
    Ok(json!({ "adopted": local::adopt(ctx, &batch, &ops)? }))
}

/// How many bytes of the local blobs of `ops` are on the server, of how many, and whether any
/// is still to send.
pub fn local_blobs_sent(store: &Store, ops: &[String]) -> Result<(i64, i64, bool)> {
    let (items, sent, total) = local::pending(store, ops, 1)?;
    Ok((sent, total, !items.is_empty()))
}

/// The operations that still have local blobs not yet on the server.
pub fn ops_with_unsent_blobs(store: &Store) -> Result<HashSet<String>> {
    local::unsent_ops(store)
}

/// The bytes of local blobs not yet on the server.
pub fn unsent_blob_bytes(store: &Store) -> Result<i64> {
    local::unsent_bytes(store)
}

/// The blobs recorded against `ops` as sent that the server does not have.
pub fn local_blobs_missing(ctx: &Ctx, a: &Value) -> Result<Value> {
    let ops: Vec<String> = parse_or_default(a, "ops")?;
    let sent = local::sent(ctx, &ops)?;
    if sent.is_empty() {
        return Ok(json!({ "missing": [] }));
    }
    let present = ctx.engine.vault().blobs.existing(&sent)?;
    let missing: Vec<&String> = sent.iter().filter(|h| !present.contains(*h)).collect();
    Ok(json!({ "missing": missing }))
}

/// Sends the local blobs named, which the server may already have, and marks them sent.
pub fn send_blobs(ctx: &Ctx, a: &Value) -> Result<Value> {
    let hashes: Vec<String> = parse(a, "hashes")?;
    send_blobs_reporting(ctx, &hashes, &|_| {}, &crate::vault::Op::default())
}

/// [`send_blobs`], marking each blob sent as soon as the server has it and then telling
/// `on_sent` its hash, so what is waiting on those blobs can follow them one by one.
pub fn send_blobs_reporting(ctx: &Ctx, hashes: &[String], on_sent: &(dyn Fn(&[String]) + Sync), op: &crate::vault::Op) -> Result<Value> {
    let dir = ctx.blob_dir()?;
    let mut items = Vec::with_capacity(hashes.len());
    let mut bytes = 0u64;
    for hash in hashes {
        let data = crate::fsx::read(blob_file(dir, hash))?;
        bytes += data.len() as u64;
        items.push((hash.clone(), data));
    }
    if !items.is_empty() {
        let failed = std::sync::Mutex::new(None);
        ctx.engine.batch().send_blobs_reporting(items, &|done: &[String]| match local::mark_sent(ctx, done) {
            Ok(()) => on_sent(done),
            Err(e) => {
                failed.lock().unwrap().get_or_insert(e);
            }
        }, op)?;
        if let Some(e) = failed.into_inner().unwrap() {
            return Err(e);
        }
    }
    local::mark_sent(ctx, hashes)?;
    for hash in hashes {
        let _ = crate::fsx::remove_file(blob_file(dir, hash));
    }
    Ok(json!({ "sent": hashes.len(), "bytes": bytes }))
}

/// Forgets the local blobs recorded against `ops` (or named in `hashes`) and deletes any
/// encrypted copy still on disk.
pub fn local_blobs_delete(ctx: &Ctx, a: &Value) -> Result<Value> {
    let ops: Vec<String> = parse_or_default(a, "ops")?;
    let hashes: Vec<String> = parse_or_default(a, "hashes")?;
    let dir = ctx.blob_dir()?;
    let doomed = local::forget(ctx, &ops, &hashes)?;
    for hash in &doomed {
        let _ = crate::fsx::remove_file(blob_file(dir, hash));
    }
    Ok(json!({ "deleted": doomed.len() }))
}

const COMPACT_MIN_FREE: u64 = 64 * 1024 * 1024;

/// Removes the nodes not yet on the server that no root in `keep_roots` (directories) or
/// `keep_index_roots` (index trees) reaches, and the local
/// blobs (rows and files) that neither are named in `keep_blobs` nor belong to an operation in
/// `keep_ops`.
pub fn local_gc(ctx: &Ctx, a: &Value) -> Result<Value> {
    let roots: Vec<String> = parse_or_default(a, "keep_roots")?;
    let index_roots: Vec<String> = parse_or_default(a, "keep_index_roots")?;
    let keep_blobs: HashSet<String> = parse_or_default::<Vec<String>>(a, "keep_blobs")?.into_iter().collect();
    let keep_ops: HashSet<String> = parse_or_default::<Vec<String>>(a, "keep_ops")?.into_iter().collect();
    let table = ctx.table()?;
    let typed = roots.into_iter().map(|r| (r, TreeKind::Dir)).chain(index_roots.into_iter().map(|r| (r, TreeKind::Index))).collect();
    let keep: HashSet<String> = unpushed_under(ctx, typed)?.into_iter().map(|(h, _)| h).collect();
    let nodes = table.remove_unpushed_except(&keep)?;
    let dir = ctx.blob_dir()?;
    let stale = local::prune(ctx, &keep_blobs, &keep_ops)?;
    for hash in &stale {
        let _ = crate::fsx::remove_file(blob_file(dir, hash));
    }
    let reclaimed = ctx.store.compact(COMPACT_MIN_FREE)?;
    Ok(json!({ "nodes": nodes, "blobs": stale.len(), "reclaimed": reclaimed }))
}

/// Evicts nodes the server has, least recently used first, until they take at most `max_bytes`.
pub fn node_cache_trim(ctx: &Ctx, a: &Value) -> Result<Value> {
    let max = a.get("max_bytes").and_then(Value::as_u64).unwrap_or(crate::roots::nodes::DEFAULT_BUDGET);
    Ok(json!({ "evicted": ctx.table()?.trim(max)? }))
}

#[cfg(not(target_arch = "wasm32"))]
mod local {
    use super::*;

    pub fn record(ctx: &Ctx, op: &str, batch: Option<&str>, blobs: &[(String, u64)]) -> Result<()> {
        ctx.store.write(|tx| {
            for (hash, size) in blobs {
                tx.execute("INSERT OR IGNORE INTO local_blobs (hash, size, op, batch) VALUES (?1, ?2, ?3, ?4)", params![hash, *size as i64, op, batch])?;
            }
            Ok(())
        })
    }

    pub fn pending_in_batch(store: &Store, batch: &str, limit: usize) -> Result<(Vec<(String, i64, String)>, i64, i64, bool)> {
        store.read(|db| {
            let mut q = db.prepare_cached(&format!("SELECT hash, size, op FROM local_blobs WHERE batch = ?1 AND uploaded = 0 LIMIT {limit}"))?;
            let items: Vec<(String, i64, String)> = q.query_map([batch], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<std::result::Result<_, _>>()?;
            let (sent, total): (i64, i64) = db.query_row(
                "SELECT COALESCE(SUM(CASE WHEN uploaded = 1 THEN size ELSE 0 END), 0), COALESCE(SUM(size), 0) FROM local_blobs WHERE batch = ?1",
                [batch],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let unassigned: bool = db.query_row("SELECT EXISTS (SELECT 1 FROM local_blobs WHERE batch IS NULL AND uploaded = 0)", [], |r| r.get(0))?;
            Ok((items, sent, total, unassigned))
        })
    }

    pub fn adopt(ctx: &Ctx, batch: &str, ops: &[String]) -> Result<usize> {
        ctx.store.write(|tx| {
            let mut adopted = 0;
            for chunk in ops.chunks(500) {
                let marks = vec!["?"; chunk.len()].join(",");
                let args = std::iter::once(batch.to_string()).chain(chunk.iter().cloned());
                adopted += tx.execute(&format!("UPDATE local_blobs SET batch = ? WHERE batch IS NULL AND op IN ({marks})"), rusqlite::params_from_iter(args))?;
            }
            Ok(adopted)
        })
    }

    pub fn pending(store: &Store, ops: &[String], limit: usize) -> Result<(Vec<(String, i64, String)>, i64, i64)> {
        let marks = vec!["?"; ops.len()].join(",");
        store.read(|db| {
            let mut q = db.prepare(&format!("SELECT hash, size, op FROM local_blobs WHERE uploaded = 0 AND op IN ({marks}) LIMIT {limit}"))?;
            let items: Vec<(String, i64, String)> = q
                .query_map(rusqlite::params_from_iter(ops), |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))?
                .collect::<std::result::Result<_, _>>()?;
            let (sent, total): (i64, i64) = db.query_row(
                &format!("SELECT COALESCE(SUM(CASE WHEN uploaded = 1 THEN size ELSE 0 END), 0), COALESCE(SUM(size), 0) FROM local_blobs WHERE op IN ({marks})"),
                rusqlite::params_from_iter(ops),
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            Ok((items, sent, total))
        })
    }

    pub fn unsent_bytes(store: &Store) -> Result<i64> {
        store.read(|db| Ok(db.query_row("SELECT COALESCE(SUM(size), 0) FROM local_blobs WHERE uploaded = 0", [], |r| r.get(0))?))
    }

    pub fn unsent_ops(store: &Store) -> Result<HashSet<String>> {
        store.read(|db| {
            let mut q = db.prepare("SELECT DISTINCT op FROM local_blobs WHERE uploaded = 0")?;
            Ok(q.query_map([], |r| r.get::<_, String>(0))?.collect::<std::result::Result<_, _>>()?)
        })
    }

    pub fn sent(ctx: &Ctx, ops: &[String]) -> Result<Vec<String>> {
        let marks = vec!["?"; ops.len()].join(",");
        ctx.store.read(|db| {
            let mut q = db.prepare(&format!("SELECT hash FROM local_blobs WHERE uploaded = 1 AND op IN ({marks})"))?;
            Ok(q.query_map(rusqlite::params_from_iter(ops), |r| r.get::<_, String>(0))?.collect::<std::result::Result<_, _>>()?)
        })
    }

    pub fn mark_sent(ctx: &Ctx, hashes: &[String]) -> Result<()> {
        ctx.store.write(|tx| {
            for hash in hashes {
                tx.execute("UPDATE local_blobs SET uploaded = 1 WHERE hash = ?1", params![hash])?;
            }
            Ok(())
        })
    }

    pub fn forget(ctx: &Ctx, ops: &[String], hashes: &[String]) -> Result<Vec<String>> {
        ctx.store.write(|tx| {
            let mut found: Vec<String> = hashes.to_vec();
            if !ops.is_empty() {
                let marks = vec!["?"; ops.len()].join(",");
                let mut q = tx.prepare(&format!("SELECT hash FROM local_blobs WHERE op IN ({marks})"))?;
                found.extend(q.query_map(rusqlite::params_from_iter(ops), |r| r.get::<_, String>(0))?.collect::<std::result::Result<Vec<_>, _>>()?);
            }
            for hash in &found {
                tx.execute("DELETE FROM local_blobs WHERE hash = ?1", [hash])?;
            }
            Ok(found)
        })
    }

    pub fn prune(ctx: &Ctx, keep_blobs: &HashSet<String>, keep_ops: &HashSet<String>) -> Result<Vec<String>> {
        ctx.store.write(|tx| {
            let all: Vec<(String, String)> = {
                let mut q = tx.prepare("SELECT hash, op FROM local_blobs")?;
                q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?
            };
            let stale: Vec<String> = all.into_iter().filter(|(h, op)| !keep_blobs.contains(h) && !keep_ops.contains(op)).map(|(h, _)| h).collect();
            for hash in &stale {
                tx.execute("DELETE FROM local_blobs WHERE hash = ?1", [hash])?;
            }
            Ok(stale)
        })
    }
}

#[cfg(target_arch = "wasm32")]
mod local {
    use super::*;
    use crate::store::LocalBlob;

    pub fn record(ctx: &Ctx, op: &str, batch: Option<&str>, blobs: &[(String, u64)]) -> Result<()> {
        ctx.store.blobs(|all| {
            for (hash, size) in blobs {
                all.entry(hash.clone()).or_insert_with(|| LocalBlob { size: *size, op: op.to_owned(), uploaded: false, batch: batch.map(String::from) });
            }
        })
    }

    pub fn pending_in_batch(store: &Store, batch: &str, limit: usize) -> Result<(Vec<(String, i64, String)>, i64, i64, bool)> {
        store.blobs(|all| {
            let mine = || all.iter().filter(|(_, blob)| blob.batch.as_deref() == Some(batch));
            let items = mine().filter(|(_, blob)| !blob.uploaded).take(limit).map(|(hash, blob)| (hash.clone(), blob.size as i64, blob.op.clone())).collect();
            let sent = mine().filter(|(_, blob)| blob.uploaded).map(|(_, blob)| blob.size as i64).sum();
            let total = mine().map(|(_, blob)| blob.size as i64).sum();
            let unassigned = all.values().any(|blob| blob.batch.is_none() && !blob.uploaded);
            (items, sent, total, unassigned)
        })
    }

    pub fn adopt(ctx: &Ctx, batch: &str, ops: &[String]) -> Result<usize> {
        ctx.store.blobs(|all| {
            let mut adopted = 0;
            for blob in all.values_mut().filter(|blob| blob.batch.is_none() && ops.contains(&blob.op)) {
                blob.batch = Some(batch.to_string());
                adopted += 1;
            }
            adopted
        })
    }

    pub fn pending(store: &Store, ops: &[String], limit: usize) -> Result<(Vec<(String, i64, String)>, i64, i64)> {
        store.blobs(|all| {
            let mine = || all.iter().filter(|(_, blob)| ops.contains(&blob.op));
            let items = mine().filter(|(_, blob)| !blob.uploaded).take(limit).map(|(hash, blob)| (hash.clone(), blob.size as i64, blob.op.clone())).collect();
            let sent = mine().filter(|(_, blob)| blob.uploaded).map(|(_, blob)| blob.size as i64).sum();
            let total = mine().map(|(_, blob)| blob.size as i64).sum();
            (items, sent, total)
        })
    }

    pub fn unsent_bytes(store: &Store) -> Result<i64> {
        store.blobs(|all| all.values().filter(|blob| !blob.uploaded).map(|blob| blob.size as i64).sum())
    }

    pub fn unsent_ops(store: &Store) -> Result<HashSet<String>> {
        store.blobs(|all| all.values().filter(|blob| !blob.uploaded).map(|blob| blob.op.clone()).collect())
    }

    pub fn sent(ctx: &Ctx, ops: &[String]) -> Result<Vec<String>> {
        ctx.store.blobs(|all| all.iter().filter(|(_, blob)| blob.uploaded && ops.contains(&blob.op)).map(|(hash, _)| hash.clone()).collect())
    }

    pub fn mark_sent(ctx: &Ctx, hashes: &[String]) -> Result<()> {
        ctx.store.blobs(|all| {
            for hash in hashes {
                if let Some(blob) = all.get_mut(hash) {
                    blob.uploaded = true;
                }
            }
        })
    }

    pub fn forget(ctx: &Ctx, ops: &[String], hashes: &[String]) -> Result<Vec<String>> {
        ctx.store.blobs(|all| {
            let mut found: Vec<String> = hashes.to_vec();
            found.extend(all.iter().filter(|(_, blob)| ops.contains(&blob.op)).map(|(hash, _)| hash.clone()));
            for hash in &found {
                all.remove(hash);
            }
            found
        })
    }

    pub fn prune(ctx: &Ctx, keep_blobs: &HashSet<String>, keep_ops: &HashSet<String>) -> Result<Vec<String>> {
        ctx.store.blobs(|all| {
            let stale: Vec<String> =
                all.iter().filter(|(hash, blob)| !keep_blobs.contains(*hash) && !keep_ops.contains(&blob.op)).map(|(hash, _)| hash.clone()).collect();
            for hash in &stale {
                all.remove(hash);
            }
            stale
        })
    }
}
