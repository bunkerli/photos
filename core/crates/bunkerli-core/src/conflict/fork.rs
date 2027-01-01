//! Two devices committed from the same ancestor while unable to see each other's writes, so the
//! vault has more than one head. These rules three-way merge two of them (`MergeEngine` in
//! `merge_engine.dart`; features.md "Multi-device conflict resolution (merge engine)"):
//! - `base` is the head with the higher commit-log position; it stands at any path only it
//!   changed or where both agree;
//! - both changed a photo's sidecar: merged per property, clashes kept in the photo's record
//!   ([`super::sidecar`]);
//! - both changed a file to different content otherwise: one file, the later edit shown and the
//!   other kept as an unresolved version ([`super::versions`]);
//! - both changed a path to different content otherwise: base stays, the other head's entry goes
//!   to a conflicted copy;
//! - one side removed or replaced a folder the other changed inside: the other side's whole
//!   folder is kept as a conflicted copy;
//! - photo indexes both changed: merged record by record, base's value where both changed a
//!   field (counted, no copy).

use std::collections::{HashMap, HashSet};

use super::naming::{conflicted_name, format_stamp_micros};
use super::versions::{both_files, merge_file};
use crate::error::Result;
use crate::tree::node::{EntryKind, TreeEntry};
use crate::tree::photo_index::INDEX_NAME;
use crate::vault::{ChangeKind, Engine, PathEntry, TreeChange};

/// The merged tree's root, ready to commit with `parents: [head_a, head_b]`.
#[derive(Clone, Debug)]
pub struct MergeResult {
    pub merged_root: String,
    /// How many conflicted copies this merge created.
    pub conflict_count: usize,
    /// How many files gained an unresolved version.
    pub version_conflicts: usize,
    /// Index record fields both heads changed to different values, by index path. The later
    /// head's value was kept; no copy is made.
    pub index_conflicts: HashMap<String, usize>,
}

fn split(path: &str) -> Vec<String> {
    path.split('/').map(String::from).collect()
}

fn is_destructive(c: &TreeChange) -> bool {
    c.kind == ChangeKind::Removed || (c.kind == ChangeKind::Modified && c.new.as_ref().map(|e| e.kind) != Some(EntryKind::Dir))
}

struct IndexMerge {
    path: String,
    base: TreeEntry,
    other: TreeEntry,
}

pub fn merge_trees(engine: &Engine, device_id: &str, ancestor: &str, base_head: &str, other_head: &str) -> Result<MergeResult> {
    #[cfg(not(target_arch = "wasm32"))]
    let (changes_base, changes_other) = std::thread::scope(|s| {
        let other = s.spawn(|| engine.tree_diff(Some(ancestor), Some(other_head)));
        let base = engine.tree_diff(Some(ancestor), Some(base_head));
        (base, other.join().expect("tree_diff panicked"))
    });
    #[cfg(target_arch = "wasm32")]
    let (changes_base, changes_other) = (engine.tree_diff(Some(ancestor), Some(base_head)), engine.tree_diff(Some(ancestor), Some(other_head)));
    let (changes_base, changes_other) = (changes_base?, changes_other?);

    let mut to_set: HashMap<String, TreeEntry> = HashMap::new();
    let mut to_remove: Vec<String> = Vec::new();
    let mut conflict_count = 0;
    let mut reserved: HashSet<String> = HashSet::new();
    let mut index_merges: Vec<IndexMerge> = Vec::new();
    let mut index_conflicts: HashMap<String, usize> = HashMap::new();
    let mut version_conflicts = 0;
    #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
    let mut sidecar_clashes: Vec<(Vec<String>, String, Vec<super::sidecar::PropertyClash>)> = Vec::new();

    let base_by_path: HashMap<&str, &TreeChange> = changes_base.iter().map(|c| (c.path.as_str(), c)).collect();
    let other_by_path: HashMap<&str, &TreeChange> = changes_other.iter().map(|c| (c.path.as_str(), c)).collect();
    let mut handled_other: HashSet<String> = HashSet::new();

    for change in &changes_base {
        if !is_destructive(change) {
            continue;
        }
        let prefix = format!("{}/", change.path);
        if !changes_other.iter().any(|c| c.path.starts_with(&prefix)) {
            continue;
        }
        handled_other.extend(changes_other.iter().filter(|c| c.path == change.path || c.path.starts_with(&prefix)).map(|c| c.path.clone()));
        let Some(whole_subtree) = engine.lookup_path(other_head, &split(&change.path))? else { continue };
        let (path, entry) = conflicted_copy(engine, device_id, base_head, &change.path, &whole_subtree, &mut reserved)?;
        log::debug!("shadow conflict at {}: preserved the other side's subtree at {path}", change.path);
        to_set.insert(path, entry);
        conflict_count += 1;
    }
    for change in &changes_other {
        if !is_destructive(change) {
            continue;
        }
        let prefix = format!("{}/", change.path);
        if changes_base.iter().any(|c| c.path.starts_with(&prefix)) {
            handled_other.insert(change.path.clone());
        }
    }

    let mut paths: Vec<&str> = Vec::new();
    let mut listed = HashSet::new();
    for c in changes_base.iter().chain(changes_other.iter()) {
        if listed.insert(c.path.as_str()) {
            paths.push(c.path.as_str());
        }
    }
    for path in paths {
        if handled_other.contains(path) {
            continue;
        }
        let Some(other_change) = other_by_path.get(path) else { continue };
        let Some(base_change) = base_by_path.get(path) else {
            match &other_change.new {
                None => to_remove.push(path.to_string()),
                Some(e) => { to_set.insert(path.to_string(), e.clone()); }
            }
            continue;
        };
        let (base_entry, other_entry) = (&base_change.new, &other_change.new);
        if base_entry == other_entry {
            continue;
        }
        let (Some(base_entry), Some(other_entry)) = (base_entry, other_entry) else {
            if let Some(other_entry) = other_entry {
                to_set.insert(path.to_string(), other_entry.clone());
            }
            continue;
        };
        if both_files(base_entry, other_entry) {
            #[cfg(not(target_arch = "wasm32"))]
            if let Some((library, id)) = super::sidecar::sidecar_of(&split(path)) {
                if let Some((merged, clashes)) = super::sidecar::merge_sidecar_files(engine, base_change.old.as_ref(), base_entry, other_entry)? {
                    log::debug!("sidecar {path} merged per property, {} clash(es)", clashes.len());
                    version_conflicts += usize::from(!clashes.is_empty());
                    to_set.insert(path.to_string(), merged);
                    if !clashes.is_empty() {
                        sidecar_clashes.push((library, id, clashes));
                    }
                    continue;
                }
            }
            let merged = merge_file(base_change.old.as_ref(), base_entry, other_entry);
            if base_entry.hash != other_entry.hash {
                log::debug!("conflict at {path}: kept both versions, {} shown", merged.hash);
                version_conflicts += 1;
            }
            to_set.insert(path.to_string(), merged);
            continue;
        }
        if base_entry.kind == EntryKind::Index && other_entry.kind == EntryKind::Index {
            index_merges.push(IndexMerge { path: path.to_string(), base: base_entry.clone(), other: other_entry.clone() });
            continue;
        }
        let (copy_path, entry) = conflicted_copy(engine, device_id, base_head, path, other_entry, &mut reserved)?;
        log::debug!("conflict at {path}: base kept, other preserved at {copy_path}");
        to_set.insert(copy_path, entry);
        conflict_count += 1;
    }

    let batch = engine.batch();
    let mut root = base_head.to_string();
    for m in index_merges {
        let ancestor_entry = engine.lookup_path(ancestor, &split(&m.path))?;
        let ancestor_index = ancestor_entry.filter(|e| e.kind == EntryKind::Index).map(|e| e.hash);
        let (merged, conflicts) = batch.photo_index_merge(ancestor_index.as_deref(), Some(&m.base.hash), Some(&m.other.hash))?;
        if conflicts > 0 {
            index_conflicts.insert(m.path.clone(), conflicts);
        }
        let entry = TreeEntry {
            name: m.base.name,
            hash: merged.hash,
            kind: EntryKind::Index,
            size: None,
            count: Some(merged.count),
            id: m.base.id,
            modified: None,
            created: None,
            conflicts: Vec::new(),
            extra: m.base.extra,
        };
        to_set.insert(m.path, entry);
    }
    if !to_remove.is_empty() {
        root = batch.remove_entries(Some(&root), to_remove.iter().map(|p| split(p)).collect())?;
    }
    if !to_set.is_empty() {
        root = batch.set_entries(Some(&root), to_set.into_iter().map(|(p, entry)| PathEntry { path: split(&p), entry }).collect(), true)?;
    }
    batch.flush()?;
    if !sidecar_clashes.is_empty() {
        let batch = engine.batch();
        for (library, id, clashes) in sidecar_clashes {
            let index: Vec<String> = library.iter().cloned().chain([INDEX_NAME.to_string()]).collect();
            let Some(entry) = engine.lookup_path(&root, &index)?.filter(|e| e.kind == EntryKind::Index) else { continue };
            let Some(record) = engine.photo_index_read(&entry.hash)?.into_iter().find(|r| r.id() == id) else { continue };
            let record = super::sidecar::with_clashes(&record, &clashes);
            if let Some(r) = batch.photo_index_put(Some(&root), &index, vec![(record.key.clone(), Some(record))], None)? {
                root = r;
            }
        }
        batch.flush()?;
    }
    Ok(MergeResult { merged_root: root, conflict_count, version_conflicts, index_conflicts })
}

/// A sibling path not taken in `base_root` nor earlier in this merge, and a copy of `entry`
/// renamed to it with no id, so a new one is minted as for any new item.
fn conflicted_copy(engine: &Engine, device_id: &str, base_root: &str, original_path: &str, entry: &TreeEntry, reserved: &mut HashSet<String>) -> Result<(String, TreeEntry)> {
    let mut parts = split(original_path);
    let name = parts.pop().unwrap_or_default();
    let stamp = format_stamp_micros(now_micros());
    let mut attempt = 1;
    loop {
        let candidate_name = conflicted_name(&name, entry.kind == EntryKind::Dir, device_id, &stamp, attempt);
        let mut candidate = parts.clone();
        candidate.push(candidate_name.clone());
        let candidate_path = candidate.join("/");
        if !reserved.contains(&candidate_path) && engine.lookup_path(base_root, &candidate)?.is_none() {
            reserved.insert(candidate_path.clone());
            let renamed = TreeEntry { name: candidate_name, id: None, ..entry.clone() };
            return Ok((candidate_path, renamed));
        }
        attempt += 1;
    }
}

fn now_micros() -> i64 {
    crate::time::SystemTime::now().duration_since(crate::time::UNIX_EPOCH).map_or(0, |d| d.as_micros() as i64)
}
