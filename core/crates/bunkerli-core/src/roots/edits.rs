use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::placeholder::is_placeholder;
use super::StatusChange;
use crate::error::{Error, Result};
use crate::tree::node::{EntryKind, TreeEntry, normalize_name};
use crate::tree::photo_index::{self, EditOutcome, PhotoRecord, record_from_edit_value, record_to_edit_value};
use crate::vault::{Batch, PathEntry, Vault};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "t", content = "v", rename_all = "lowercase")]
pub enum Target {
    Path(Vec<String>),
    Record { index: Vec<String>, key: String },
    /// Not a change to the tree: says the placeholder hash is now this real hash and size
    /// wherever an entry carries it. `before` is `{"hash": placeholder}`, `after`
    /// `{"hash": real, "size": n}`.
    Substitute(String),
}

/// One change to a root: what was at `target` (`before`) and what is there now (`after`). A
/// path target's values are tree entries as the engine writes them in JSON; a record target's
/// are [record_to_edit_value].
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Edit {
    pub root: String,
    pub target: Target,
    pub before: Option<Value>,
    pub after: Option<Value>,
}

impl Edit {
    pub fn reversed(&self) -> Edit {
        Edit { root: self.root.clone(), target: self.target.clone(), before: self.after.clone(), after: self.before.clone() }
    }
}

#[derive(Clone, Debug)]
pub struct Mismatch {
    pub position: usize,
    pub edit: Edit,
    pub current: Option<Value>,
}

pub fn entry_value(entry: &TreeEntry) -> Value {
    serde_json::to_value(entry).expect("entries serialise")
}

pub fn entry_of(value: &Value) -> Result<TreeEntry> {
    Ok(serde_json::from_value(value.clone())?)
}

/// The real hash and size for each placeholder that a [Target::Substitute] among `edits` resolves.
pub fn substitutions(edits: &[Edit]) -> HashMap<String, (String, Option<u64>)> {
    let mut out = HashMap::new();
    for e in edits {
        if let (Target::Substitute(placeholder), Some(after)) = (&e.target, &e.after) {
            if let Some(hash) = after["hash"].as_str() {
                out.insert(placeholder.clone(), (hash.to_string(), after["size"].as_u64()));
            }
        }
    }
    out
}

fn resolve_hash(v: &mut Value, subs: &HashMap<String, (String, Option<u64>)>) {
    let Some(hash) = v["hash"].as_str() else { return };
    if let Some((real, size)) = subs.get(hash) {
        v["hash"] = Value::String(real.clone());
        if let Some(size) = size {
            v["size"] = Value::from(*size);
        }
    }
}

fn resolve_value(value: &mut Option<Value>, subs: &HashMap<String, (String, Option<u64>)>) {
    let Some(v) = value else { return };
    resolve_hash(v, subs);
    if let Some(versions) = v.get_mut("conflicts").and_then(Value::as_array_mut) {
        versions.iter_mut().for_each(|version| resolve_hash(version, subs));
    }
}

/// `edits` with every placeholder a substitution among `subs` resolves replaced by the real hash
/// (and size), and the substitutions themselves left out.
pub fn resolve_placeholders(edits: &[Edit], subs: &HashMap<String, (String, Option<u64>)>) -> Vec<Edit> {
    edits
        .iter()
        .filter(|e| !matches!(e.target, Target::Substitute(_)))
        .map(|e| {
            let mut e = e.clone();
            if matches!(e.target, Target::Path(_)) {
                resolve_value(&mut e.before, subs);
                resolve_value(&mut e.after, subs);
            }
            e
        })
        .collect()
}

/// Folders match by identity, whatever is inside them now. Files whose bytes and identity still
/// match are also the same expected value when only their source timestamps differ.
pub(crate) fn same_entry(current: Option<&TreeEntry>, expected: Option<&TreeEntry>) -> bool {
    match (current, expected) {
        (None, None) => true,
        (Some(a), Some(b)) if a.kind == EntryKind::Dir && b.kind == EntryKind::Dir => a.id == b.id && a.name == b.name,
        (Some(a), Some(b)) if a.kind == EntryKind::File && b.kind == EntryKind::File => {
            a.name == b.name && a.hash == b.hash && a.size == b.size && a.id == b.id && a.conflicts == b.conflicts && a.extra == b.extra
        }
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

pub fn index_entry_id(index_path: &[String]) -> String {
    // Fixed deployed protocol namespace; product renames must preserve these bytes.
    let hash = blake3::hash(format!("\x74\x72\x75\x68\x65-index/{}", index_path.join("/")).as_bytes());
    hex::encode(&hash.as_bytes()[..16])
}

#[derive(Default)]
struct Run {
    removing: bool,
    sets: Vec<PathEntry>,
    removes: Vec<Vec<String>>,
    exact: HashSet<Vec<String>>,
    ancestors: HashSet<Vec<String>>,
}

impl Run {
    fn is_empty(&self) -> bool {
        self.sets.is_empty() && self.removes.is_empty()
    }

    fn conflicts_with(&self, path: &[String]) -> bool {
        self.ancestors.contains(path) || (0..=path.len()).any(|n| self.exact.contains(&path[..n]))
    }

    fn note(&mut self, path: &[String]) {
        for n in 1..path.len() {
            self.ancestors.insert(path[..n].to_vec());
        }
        self.exact.insert(path.to_vec());
    }

    fn flush(&mut self, batch: &Batch, root: &mut Option<String>) -> Result<()> {
        if !self.sets.is_empty() {
            *root = Some(batch.set_entries(root.as_deref(), std::mem::take(&mut self.sets), false)?);
        }
        if !self.removes.is_empty() {
            let removes = std::mem::take(&mut self.removes);
            if root.is_some() {
                *root = Some(batch.remove_entries(root.as_deref(), removes)?);
            }
        }
        self.exact.clear();
        self.ancestors.clear();
        Ok(())
    }
}

/// Applies `edits` to `root` in order, each only where the root holds its `before` (folders
/// match by identity). Those that do not match are skipped and reported. Consecutive edits of
/// one kind on unrelated paths are applied in one pass.
pub fn apply_edits_cas(batch: &Batch, root: Option<String>, edits: &[Edit]) -> Result<(Option<String>, Vec<Mismatch>)> {
    let resolved;
    let edits = if edits.iter().any(|e| matches!(e.target, Target::Substitute(_))) {
        resolved = resolve_placeholders(edits, &substitutions(edits));
        &resolved[..]
    } else {
        edits
    };
    let mut root = root;
    let mut mismatches = Vec::new();
    let mut run = Run::default();
    let mut removed_dirs: HashMap<String, TreeEntry> = HashMap::new();
    for (position, edit) in edits.iter().enumerate() {
        match &edit.target {
            Target::Path(path) => {
                if run.conflicts_with(path) {
                    run.flush(batch, &mut root)?;
                }
                let current = batch.lookup_entry(root.as_deref(), path)?;
                let before = edit.before.as_ref().map(entry_of).transpose()?;
                let wanted = edit.after.as_ref().map(entry_of).transpose()?;
                let already = match &wanted {
                    None => current.is_none(),
                    Some(entry) => entry.kind == EntryKind::File && current.as_ref().is_some_and(|c| c.kind == EntryKind::File) && same_entry(current.as_ref(), Some(entry)),
                };
                if already {
                    continue;
                }
                let removing_empty_dir = edit.after.is_none()
                    && before.as_ref().is_some_and(|entry| entry.kind == EntryKind::Dir && entry.count == Some(0));
                let changed_children = removing_empty_dir
                    && current.as_ref().zip(before.as_ref()).is_some_and(|(current, before)| current.hash != before.hash);
                if !same_entry(current.as_ref(), before.as_ref()) || changed_children {
                    mismatches.push(Mismatch { position, edit: edit.clone(), current: current.as_ref().map(entry_value) });
                    continue;
                }
                let mut after = edit.after.as_ref().map(entry_of).transpose()?;
                if after.is_none() {
                    if let Some(dir) = current.as_ref().filter(|c| c.kind == EntryKind::Dir) {
                        if let Some(id) = &dir.id {
                            removed_dirs.insert(id.clone(), dir.clone());
                        }
                    }
                }
                if let Some(moved) = after.as_mut().filter(|a| a.kind == EntryKind::Dir) {
                    if let Some(taken) = moved.id.as_ref().and_then(|id| removed_dirs.get(id)) {
                        moved.hash = taken.hash.clone();
                        moved.count = taken.count;
                    }
                }
                match after {
                    Some(entry) => {
                        if current.as_ref() == Some(&entry) {
                            continue;
                        }
                        if run.removing {
                            run.flush(batch, &mut root)?;
                        }
                        run.removing = false;
                        run.note(path);
                        run.sets.push(PathEntry { path: path.clone(), entry });
                    }
                    None => {
                        if current.is_none() {
                            continue;
                        }
                        if !run.removing {
                            run.flush(batch, &mut root)?;
                        }
                        run.removing = true;
                        run.note(path);
                        run.removes.push(path.clone());
                    }
                }
            }
            Target::Substitute(_) => {}
            Target::Record { index, key } => {
                if !run.is_empty() {
                    run.flush(batch, &mut root)?;
                }
                let current = batch.photo_record(root.as_deref(), index, key)?;
                let before = edit.before.as_ref().map(record_from_edit_value).transpose()?;
                let after = edit.after.as_ref().map(record_from_edit_value).transpose()?;
                if current == after {
                    continue;
                }
                if current != before {
                    mismatches.push(Mismatch { position, edit: edit.clone(), current: current.as_ref().map(record_to_edit_value) });
                    continue;
                }
                root = batch.photo_index_put(root.as_deref(), index, vec![(key.clone(), after)], Some(index_entry_id(index)))?;
            }
        }
    }
    run.flush(batch, &mut root)?;
    Ok((root, mismatches))
}

/// [desired], or the first of "name (2)", "name (3)", … not in `taken`; a file's extension stays
/// at the end.
pub fn unique_name(name: &str, taken: &HashSet<String>, is_dir: bool) -> String {
    let name = normalize_name(name).into_owned();
    if !taken.contains(&name) {
        return name;
    }
    let (stem, extension) = match name.rfind('.') {
        Some(dot) if !is_dir && dot > 0 && dot < name.len() - 1 => (&name[..dot], &name[dot..]),
        _ => (name.as_str(), ""),
    };
    (2..).map(|n| format!("{stem} ({n}){extension}")).find(|c| !taken.contains(c)).expect("an unbounded range")
}

pub struct MoveRequest {
    pub source: Vec<String>,
    pub destination: Vec<String>,
    pub name: String,
}

pub struct RestoreRequest {
    pub parent: Vec<String>,
    pub name: String,
    pub entry: TreeEntry,
}

fn norm(path: &[String]) -> Vec<String> {
    path.iter().map(|p| normalize_name(p).into_owned()).collect()
}

fn without_nested(mut paths: Vec<Vec<String>>) -> Vec<Vec<String>> {
    paths.sort();
    paths.dedup();
    let all: HashSet<Vec<String>> = paths.iter().cloned().collect();
    paths.into_iter().filter(|p| !(1..p.len()).any(|n| all.contains(&p[..n]))).collect()
}

fn is_under(path: &[String], ancestor: &[String]) -> bool {
    path.len() > ancestor.len() && path.starts_with(ancestor)
}

/// A batch of changes being made to a root, not yet stored. Each method works out its edits
/// from the root as it stands, applies them, and remembers them. [Draft] adds keeping the result
/// in the store; the primitives in [crate::primitives] hand the result to the host instead.
pub struct DraftCore {
    pub(super) vault: Arc<Vault>,
    pub(super) batch: Batch,
    pub(super) root_name: String,
    pub(super) root: Option<String>,
    edits: Vec<Edit>,
    statuses: Vec<StatusChange>,
    empty: Option<String>,
    untracked: bool,
}

/// What a finished [DraftCore] made.
pub struct DraftResult {
    pub root: Option<String>,
    pub edits: Vec<Edit>,
    pub statuses: Vec<StatusChange>,
    pub nodes: Vec<(String, Vec<u8>)>,
    pub untracked: bool,
}

impl DraftCore {
    pub fn new(vault: Arc<Vault>, batch: Batch, root_name: &str, base: Option<String>) -> DraftCore {
        DraftCore {
            vault,
            batch,
            root_name: root_name.to_string(),
            root: base,
            edits: Vec::new(),
            statuses: Vec::new(),
            empty: None,
            untracked: false,
        }
    }

    /// The root, edits, item status changes and new nodes this draft made.
    pub fn finish(self) -> DraftResult {
        DraftResult { root: self.root, edits: self.edits, statuses: self.statuses, nodes: self.batch.take_local_nodes(), untracked: self.untracked }
    }

    pub fn root(&self) -> Option<&str> {
        self.root.as_deref()
    }

    pub fn edits(&self) -> &[Edit] {
        &self.edits
    }

    pub fn status_count(&self) -> usize {
        self.statuses.len()
    }

    pub fn lookup(&self, path: &[String]) -> Result<Option<TreeEntry>> {
        self.batch.lookup_entry(self.root.as_deref(), &norm(path))
    }

    fn empty_dir(&mut self) -> Result<String> {
        if let Some(h) = &self.empty {
            return Ok(h.clone());
        }
        let hash = self.batch.add_directory(Vec::new())?.hash;
        self.empty = Some(hash.clone());
        Ok(hash)
    }

    fn new_dir(&mut self, name: &str, id: String) -> Result<TreeEntry> {
        Ok(TreeEntry {
            name: name.to_string(),
            hash: self.empty_dir()?,
            kind: EntryKind::Dir,
            size: None,
            count: Some(0),
            id: Some(id),
            modified: None,
            created: None,
            conflicts: Vec::new(),
            extra: Default::default(),
        })
    }

    fn edit(&self, path: &[String], before: Option<&TreeEntry>, after: Option<&TreeEntry>) -> Edit {
        Edit { root: self.root_name.clone(), target: Target::Path(path.to_vec()), before: before.map(entry_value), after: after.map(entry_value) }
    }

    fn apply(&mut self, edits: Vec<Edit>) -> Result<()> {
        if edits.is_empty() {
            return Ok(());
        }
        let (root, mismatches) = apply_edits_cas(&self.batch, self.root.clone(), &edits)?;
        if let Some(m) = mismatches.first() {
            return Err(Error::Format(format!("the local head changed under an edit at {:?}", m.edit.target)));
        }
        self.root = root;
        self.edits.extend(edits);
        Ok(())
    }

    /// Edits creating every folder above `paths` that the head does not have yet, shallowest first.
    fn missing_dirs(&mut self, paths: &[Vec<String>]) -> Result<Vec<Edit>> {
        let prefixes: BTreeSet<(usize, Vec<String>)> =
            paths.iter().flat_map(|p| (1..p.len()).map(|n| (n, p[..n].to_vec()))).collect();
        let mut planned: HashSet<Vec<String>> = HashSet::new();
        let mut edits = Vec::new();
        for (_, prefix) in prefixes {
            let parent_is_new = prefix.len() > 1 && planned.contains(&prefix[..prefix.len() - 1]);
            if !parent_is_new {
                match self.batch.lookup_entry(self.root.as_deref(), &prefix)? {
                    Some(e) if e.kind == EntryKind::Dir => continue,
                    Some(_) => {
                        return Err(Error::Format(format!("\"{}\" already exists as a file, not a directory", prefix[prefix.len() - 1])));
                    }
                    None => {}
                }
            }
            let dir = self.new_dir(&prefix[prefix.len() - 1], self.vault.new_id())?;
            edits.push(self.edit(&prefix, None, Some(&dir)));
            planned.insert(prefix);
        }
        Ok(edits)
    }

    /// Puts each entry at its path, creating the folders above it. An entry replacing one of the
    /// same kind keeps its identity, and a file keeps the unresolved versions of the one it
    /// replaces. (`SyncEngine._applyAddFiles`, `_commitEntries`.)
    pub fn set_files(&mut self, entries: Vec<(Vec<String>, TreeEntry)>) -> Result<()> {
        let mut last: HashMap<Vec<String>, TreeEntry> = HashMap::new();
        let mut order = Vec::new();
        for (path, entry) in entries {
            let path = norm(&path);
            if path.is_empty() {
                return Err(Error::Format("a path must contain at least the entry's own name".into()));
            }
            if last.insert(path.clone(), entry).is_none() {
                order.push(path);
            }
        }
        let dirs = self.missing_dirs(&order)?;
        self.apply(dirs)?;
        let mut edits = Vec::with_capacity(order.len());
        for path in order {
            let mut entry = last.remove(&path).expect("collected above");
            let before = self.batch.lookup_entry(self.root.as_deref(), &path)?;
            entry.name = path[path.len() - 1].clone();
            entry.id = match &before {
                Some(b) if b.kind == entry.kind && b.id.is_some() => b.id.clone(),
                _ => Some(entry.id.take().unwrap_or_else(|| self.vault.new_id())),
            };
            if let Some(b) = before.as_ref().filter(|b| b.kind == EntryKind::File && entry.kind == EntryKind::File && entry.conflicts.is_empty()) {
                entry.conflicts = b.conflicts.iter().filter(|v| v.hash != entry.hash).cloned().collect();
            }
            edits.push(self.edit(&path, before.as_ref(), Some(&entry)));
        }
        self.apply(edits)
    }

    /// Creates the empty folders asked for, except where something is created inside them by
    /// this call (`contents`, or another folder), which brings them into being with it. A
    /// folder that is there already is left alone. (`SyncEngine._commitEntries`, `_applyCreateFolder`.)
    pub fn create_folders(&mut self, folders: Vec<(Vec<String>, String)>, contents: &[Vec<String>]) -> Result<()> {
        let folders: Vec<(Vec<String>, String)> = folders.into_iter().map(|(p, id)| (norm(&p), id)).collect();
        let contents: Vec<Vec<String>> = contents.iter().map(|p| norm(p)).collect();
        let mut chosen = Vec::new();
        for (path, id) in &folders {
            let has_contents = contents.iter().any(|c| is_under(c, path)) || folders.iter().any(|(f, _)| is_under(f, path));
            if has_contents {
                continue;
            }
            match self.batch.lookup_entry(self.root.as_deref(), path)? {
                Some(e) if e.kind == EntryKind::Dir => continue,
                Some(_) => return Err(Error::Format(format!("\"{}\" already exists as a file", path[path.len() - 1]))),
                None => chosen.push((path.clone(), id.clone())),
            }
        }
        let paths: Vec<Vec<String>> = chosen.iter().map(|(p, _)| p.clone()).collect();
        let dirs = self.missing_dirs(&paths)?;
        self.apply(dirs)?;
        let mut edits = Vec::new();
        for (path, id) in chosen {
            let dir = self.new_dir(&path[path.len() - 1], id)?;
            edits.push(self.edit(&path, None, Some(&dir)));
        }
        self.apply(edits)
    }

    /// Removes what is at each path; a path with nothing there is ignored. (`_applyDeletes`.)
    pub fn remove(&mut self, paths: Vec<Vec<String>>) -> Result<()> {
        let paths = without_nested(paths.iter().map(|p| norm(p)).collect());
        let mut edits = Vec::new();
        for path in paths {
            if let Some(existing) = self.batch.lookup_entry(self.root.as_deref(), &path)? {
                edits.push(self.edit(&path, Some(&existing), None));
                self.statuses.push(StatusChange::Drop { prefix: path });
            }
        }
        self.apply(edits)
    }

    fn free_name(&self, parent: &[String], desired: &str, is_dir: bool, claimed: &mut HashSet<Vec<String>>) -> Result<String> {
        let mut tried = HashSet::new();
        let mut name = normalize_name(desired).into_owned();
        loop {
            let mut full = parent.to_vec();
            full.push(name.clone());
            if !claimed.contains(&full) && self.batch.lookup_entry(self.root.as_deref(), &full)?.is_none() {
                claimed.insert(full);
                return Ok(name);
            }
            tried.insert(name);
            name = unique_name(desired, &tried, is_dir);
        }
    }

    /// Moves and renames. Every source is read before anything is removed; an entry keeps its
    /// hash, size, count, identity, dates and extra fields, and lands under a free name.
    /// Returns where each one ended up. (`_applyMoves`.)
    pub fn move_items(&mut self, moves: Vec<MoveRequest>) -> Result<Vec<Vec<String>>> {
        let mut found = Vec::new();
        for m in moves {
            let source = norm(&m.source);
            let Some(existing) = self.batch.lookup_entry(self.root.as_deref(), &source)? else {
                return Err(Error::NotFound(format!("cannot move \"{}\": it is no longer present", source.last().map_or("", String::as_str))));
            };
            found.push((source, norm(&m.destination), m.name, existing));
        }
        let sources: Vec<Vec<String>> = found.iter().map(|f| f.0.clone()).collect();
        let mut edits = Vec::new();
        for path in without_nested(found.iter().map(|f| f.0.clone()).collect()) {
            let existing = found.iter().find(|f| f.0 == path).map(|f| &f.3).expect("a source");
            edits.push(self.edit(&path, Some(existing), None));
        }
        self.apply(edits)?;

        let mut claimed = HashSet::new();
        let mut placed = Vec::new();
        for (_, destination, name, existing) in found {
            let name = self.free_name(&destination, &name, existing.kind == EntryKind::Dir, &mut claimed)?;
            let mut path = destination;
            path.push(name.clone());
            let entry = TreeEntry { name, id: Some(existing.id.clone().unwrap_or_else(|| self.vault.new_id())), ..existing };
            placed.push((path, entry));
        }
        let paths: Vec<Vec<String>> = placed.iter().map(|(p, _)| p.clone()).collect();
        let dirs = self.missing_dirs(&paths)?;
        self.apply(dirs)?;
        let edits = placed.iter().map(|(p, e)| self.edit(p, None, Some(e))).collect();
        self.apply(edits)?;
        for ((target, _), source) in placed.iter().zip(&sources) {
            self.statuses.push(StatusChange::Move { from: source.clone(), to: target.clone() });
        }
        Ok(paths)
    }

    /// Settles a file's unresolved versions (features.md "Conflicting edits of one file"): `keep`
    /// a hash puts that version at the path; `keep` none leaves the shown one and puts every other
    /// beside it under a free name as a new item. Fails if the file is no longer `expected`.
    /// Returns where the extra files went.
    pub fn resolve_conflict(&mut self, path: &[String], keep: Option<&str>, expected: &TreeEntry) -> Result<Vec<Vec<String>>> {
        let path = norm(path);
        let current = self.lookup(&path)?.filter(|c| c.kind == EntryKind::File && same_entry(Some(c), Some(expected)));
        let Some(current) = current else { return Err(Error::NotFound(format!("\"{}\" changed since its versions were shown", path.last().map_or("", String::as_str)))) };
        let mut shown = TreeEntry { conflicts: Vec::new(), ..current.clone() };
        let mut others = Vec::new();
        match keep {
            Some(hash) if hash == current.hash => {}
            Some(hash) => {
                let Some(v) = current.conflicts.iter().find(|v| v.hash == hash) else { return Err(Error::NotFound(format!("no version {hash} of \"{}\"", shown.name))) };
                (shown.hash, shown.size, shown.modified, shown.created) = (v.hash.clone(), v.size, v.modified, v.created);
            }
            None => others = current.conflicts.clone(),
        }
        let edit = self.edit(&path, Some(&current), Some(&shown));
        self.apply(vec![edit])?;
        let parent = &path[..path.len() - 1];
        let mut claimed = HashSet::new();
        let mut placed = Vec::new();
        for v in others {
            let name = self.free_name(parent, &shown.name, false, &mut claimed)?;
            let mut at = parent.to_vec();
            at.push(name.clone());
            let file = TreeEntry {
                name,
                hash: v.hash,
                kind: EntryKind::File,
                size: v.size,
                count: None,
                id: Some(self.vault.new_id()),
                modified: v.modified,
                created: v.created,
                conflicts: Vec::new(),
                extra: Default::default(),
            };
            placed.push((at, file));
        }
        let edits = placed.iter().map(|(p, e)| self.edit(p, None, Some(e))).collect();
        self.apply(edits)?;
        Ok(placed.into_iter().map(|(p, _)| p).collect())
    }

    /// Puts deleted entries back exactly as they were, at the path they were deleted from, or
    /// under a free name if it is taken. Returns where each one went. (`_applyRestores`.)
    pub fn restore(&mut self, items: Vec<RestoreRequest>) -> Result<Vec<Vec<String>>> {
        let mut claimed = HashSet::new();
        let mut placed = Vec::new();
        for item in items {
            let parent = norm(&item.parent);
            let name = self.free_name(&parent, &item.name, item.entry.kind == EntryKind::Dir, &mut claimed)?;
            let mut path = parent;
            path.push(name.clone());
            let entry = TreeEntry { name, id: Some(item.entry.id.clone().unwrap_or_else(|| self.vault.new_id())), ..item.entry };
            placed.push((path, entry));
        }
        let paths: Vec<Vec<String>> = placed.iter().map(|(p, _)| p.clone()).collect();
        let dirs = self.missing_dirs(&paths)?;
        self.apply(dirs)?;
        let edits = placed.iter().map(|(p, e)| self.edit(p, None, Some(e))).collect();
        self.apply(edits)?;
        Ok(paths)
    }

    fn resolve(&self, value: &Value) -> Result<(bool, Value)> {
        let Some(path) = value.get("path").and_then(Value::as_array) else { return Ok((true, value.clone())) };
        let path: Vec<String> = path.iter().filter_map(|p| p.as_str().map(str::to_string)).collect();
        match self.batch.lookup_entry(self.root.as_deref(), &norm(&path))? {
            Some(e) if is_placeholder(&e.hash) => Err(Error::NotUploaded(e.hash)),
            Some(e) => Ok((true, Value::String(e.hash))),
            None => {
                log::warn!(target: "bunkerli_core::roots", "no file at {} for an index record", path.join("/"));
                Ok((false, Value::Null))
            }
        }
    }

    /// Applies record edits to the photo index at `index_path`. A value `{"path": [...]}` becomes
    /// the hash of the file at that path in the head; a field whose file is missing is left out.
    pub fn edit_records(&mut self, index_path: &[String], ops: Vec<Value>) -> Result<EditOutcome> {
        let index_path = norm(index_path);
        let mut resolved = Vec::new();
        for mut op in ops {
            if let Some(record) = op.get("record").and_then(Value::as_object).cloned() {
                let mut fields = serde_json::Map::new();
                for (name, value) in record {
                    let (found, v) = self.resolve(&value)?;
                    if found {
                        fields.insert(name, v);
                    }
                }
                op["record"] = Value::Object(fields);
            } else if let Some(to) = op.get("to").cloned() {
                let (found, v) = self.resolve(&to)?;
                if !found {
                    continue;
                }
                op["to"] = v;
            }
            resolved.push(photo_index::op_from_json(&op)?);
        }
        let originals: RefCell<HashMap<String, Option<PhotoRecord>>> = RefCell::new(HashMap::new());
        let (changed, outcome) = photo_index::apply_ops(resolved, |key| {
            let record = self.batch.photo_record(self.root.as_deref(), &index_path, key)?;
            originals.borrow_mut().insert(key.to_string(), record.clone());
            Ok(record)
        })?;
        if changed.is_empty() {
            return Ok(outcome);
        }
        let dirs = self.missing_dirs(&[index_path.clone()])?;
        self.apply(dirs)?;
        let originals = originals.into_inner();
        let edits: Vec<Edit> = changed
            .iter()
            .map(|(key, after)| Edit {
                root: self.root_name.clone(),
                target: Target::Record { index: index_path.clone(), key: key.clone() },
                before: originals.get(key).and_then(|r| r.as_ref()).map(record_to_edit_value),
                after: after.as_ref().map(record_to_edit_value),
            })
            .collect();
        self.root = self.batch.photo_index_put(self.root.as_deref(), &index_path, changed, Some(index_entry_id(&index_path)))?;
        self.edits.extend(edits);
        Ok(outcome)
    }

    /// Records that `placeholder` is now `hash` of `size` bytes. If the entry at `path` still
    /// carries the placeholder it takes the real hash in the head (without a further edit: the
    /// substitution is the edit).
    pub fn substitute(&mut self, placeholder: &str, hash: &str, size: u64, at: Option<&[String]>) -> Result<()> {
        self.substitute_many(vec![(placeholder.to_string(), hash.to_string(), size, at.map(|p| p.to_vec()))])
    }

    pub fn substitute_many(&mut self, substitutions: Vec<(String, String, u64, Option<Vec<String>>)>) -> Result<()> {
        let mut run = Run::default();
        for (placeholder, hash, size, at) in substitutions {
            self.edits.push(Edit {
                root: self.root_name.clone(),
                target: Target::Substitute(placeholder.clone()),
                before: Some(serde_json::json!({ "hash": placeholder })),
                after: Some(serde_json::json!({ "hash": hash, "size": size })),
            });
            let Some(path) = at else { continue };
            let path = norm(&path);
            if run.conflicts_with(&path) {
                run.flush(&self.batch, &mut self.root)?;
            }
            let Some(mut current) = self.batch.lookup_entry(self.root.as_deref(), &path)? else { continue };
            let in_versions = current.conflicts.iter().any(|v| v.hash == placeholder);
            if current.hash != placeholder && !in_versions {
                continue;
            }
            run.note(&path);
            self.untracked = true;
            if current.hash == placeholder {
                current.hash = hash.clone();
                current.size = Some(size);
            }
            for v in current.conflicts.iter_mut().filter(|v| v.hash == placeholder) {
                v.hash = hash.clone();
                v.size = Some(size);
            }
            current.conflicts.sort_by(|a, b| a.hash.cmp(&b.hash));
            run.sets.push(PathEntry { path, entry: current });
        }
        run.flush(&self.batch, &mut self.root)?;
        Ok(())
    }

    pub fn set_status(&mut self, item: &str, path: &[String], state: &str, op: &str, error: Option<&str>) {
        self.statuses.push(StatusChange::Set {
            item: item.to_string(),
            path: norm(path),
            state: state.to_string(),
            op: op.to_string(),
            error: error.map(str::to_string),
        });
    }

    pub fn clear_status(&mut self, item: &str) {
        self.statuses.push(StatusChange::Clear { item: item.to_string() });
    }

    /// Applies edits to the head without recording them (undoing an operation's own edits, which
    /// are then not to be pushed). Those whose `before` no longer holds are skipped and returned.
    pub fn apply_untracked(&mut self, edits: &[Edit]) -> Result<Vec<Mismatch>> {
        let (root, mismatches) = apply_edits_cas(&self.batch, self.root.clone(), edits)?;
        self.root = root;
        self.untracked = true;
        Ok(mismatches)
    }
}
