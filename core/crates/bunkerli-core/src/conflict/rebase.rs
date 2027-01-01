//! Bringing this device's unpushed edits onto a newer confirmed head that another device made,
//! by these rules (three-way, with the old confirmed head as the base):
//! - both changed the same file to different content: one file, the later edit shown and the
//!   other kept as an unresolved version ([`super::versions`]);
//! - both changed the same path to different content otherwise: the server's stays, ours goes to
//!   a conflicted copy beside it;
//! - we deleted, the server changed: the server's change stands (our delete is dropped); for a
//!   folder the server edited inside, our delete stands and the server's folder is kept as a copy;
//! - the server deleted, we changed: ours stands (a folder around it comes back with it);
//! - both made the same thing: nothing to do;
//! - both made a folder: they are one folder, and both contents stay;
//! - photo records: field by field, ours wins where both changed a field, and the clash is reported.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use serde::Serialize;
use serde_json::Value;

use super::naming::conflicted_name;
use super::record::merge_fields;
use super::versions::{both_files, merge_file};
use crate::error::Result;
use crate::roots::edits::{Edit, Target, apply_edits_cas, entry_of, entry_value, resolve_placeholders};
use crate::roots::{StatusChange, StoredEdit};
use crate::tree::node::{EntryKind, TreeEntry, normalize_name};
use crate::tree::photo_index::{INDEX_NAME, PhotoRecord, record_from_edit_value, record_to_edit_value};
use crate::vault::Engine;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Conflict {
    pub path: Vec<String>,
    pub what: String,
    /// Where our version went, when it went to a conflicted copy.
    pub copy: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecordConflict {
    pub index: Vec<String>,
    pub key: String,
    pub field: u64,
}

#[derive(Debug, Default, Serialize)]
pub struct RebaseReport {
    pub conflicts: Vec<Conflict>,
    pub record_conflicts: Vec<RecordConflict>,
    pub dropped: usize,
}

struct Look<'a> {
    engine: &'a Engine,
    root: Option<String>,
    paths: RefCell<HashMap<Vec<String>, Option<TreeEntry>>>,
}

impl<'a> Look<'a> {
    fn new(engine: &'a Engine, root: Option<&str>) -> Look<'a> {
        Look { engine, root: root.map(str::to_string), paths: RefCell::new(HashMap::new()) }
    }

    fn entry(&self, path: &[String]) -> Result<Option<TreeEntry>> {
        if let Some(hit) = self.paths.borrow().get(path) {
            return Ok(hit.clone());
        }
        let found = match &self.root {
            Some(root) => self.engine.lookup_path(root, path)?,
            None => None,
        };
        self.paths.borrow_mut().insert(path.to_vec(), found.clone());
        Ok(found)
    }

    fn record(&self, index: &[String], key: &str) -> Result<Option<PhotoRecord>> {
        match self.entry(index)? {
            Some(e) if e.kind == EntryKind::Index => self.engine.photo_index_get(&e.hash, key),
            _ => Ok(None),
        }
    }
}

enum Decision {
    Apply,
    Drop { flag: Option<&'static str> },
    Retarget(Vec<String>),
    Recreate,
    SplitDir(Vec<String>),
    /// The file as both versions make it, replacing theirs.
    Versions(TreeEntry),
}

struct Out {
    op: String,
    step: i64,
    edit: Edit,
}

/// The same thing made twice: same kind and content, whatever the item ids and dates.
fn same_content(a: &Option<TreeEntry>, b: &Option<TreeEntry>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.kind == b.kind && a.hash == b.hash && a.size == b.size,
        _ => false,
    }
}

fn remap_path(remap: &[(Vec<String>, Vec<String>)], path: &[String]) -> Vec<String> {
    for (from, to) in remap.iter().rev() {
        if path.starts_with(from) {
            let mut mapped = to.clone();
            mapped.extend_from_slice(&path[from.len()..]);
            return mapped;
        }
    }
    path.to_vec()
}

fn renamed(value: &Option<Value>, name: &str) -> Option<Value> {
    value.as_ref().map(|v| {
        let mut v = v.clone();
        v["name"] = Value::String(name.to_string());
        v
    })
}

fn merge_records(base: Option<&PhotoRecord>, ours: &PhotoRecord, theirs: &PhotoRecord, index: &[String], report: &mut RebaseReport) -> PhotoRecord {
    let (fields, clashes) = merge_fields(base, ours, theirs);
    report.record_conflicts.extend(clashes.into_iter().map(|field| RecordConflict { index: index.to_vec(), key: theirs.key.clone(), field }));
    PhotoRecord { key: theirs.key.clone(), fields }
}

/// What a rebase worked out: the new local root, the unpushed edits rewritten to fit the new
/// confirmed head (in order), and the changes to make to the item statuses.
pub struct Rebased {
    pub report: RebaseReport,
    pub root: Option<String>,
    pub edits: Vec<StoredEdit>,
    pub statuses: Vec<StatusChange>,
    pub batch: crate::vault::Batch,
}

/// Re-applies `stored` (the unpushed edits, oldest first) on `new_confirmed` by the rules above.
/// `old` is the confirmed head they were made on. Nothing is stored except the nodes the batch
/// in the result holds.
pub fn rebase_edits(
    engine: &Engine,
    old: Option<&str>,
    new_confirmed: Option<&str>,
    stored: &[StoredEdit],
    subs: &HashMap<String, (String, Option<u64>)>,
    device: &str,
    stamp: &str,
) -> Result<Rebased> {
    let mut report = RebaseReport::default();
        let batch = engine.local_batch();
        let (at_old, at_new) = (Look::new(engine, old), Look::new(engine, new_confirmed));

        let resolve = |e: &Edit| -> Edit {
            if matches!(e.target, Target::Substitute(_)) {
                return e.clone();
            }
            resolve_placeholders(std::slice::from_ref(e), subs).pop().expect("one edit in, one out")
        };
        let mut last_path: HashMap<Vec<String>, Option<TreeEntry>> = HashMap::new();
        let mut last_record: HashMap<(Vec<String>, String), Option<PhotoRecord>> = HashMap::new();
        for s in stored {
            let e = resolve(&s.edit);
            match &e.target {
                Target::Path(p) => {
                    last_path.insert(p.clone(), e.after.as_ref().map(entry_of).transpose()?);
                }
                Target::Record { index, key } => {
                    last_record.insert((index.clone(), key.clone()), e.after.as_ref().map(record_from_edit_value).transpose()?);
                }
                Target::Substitute(_) => {}
            }
        }

        let mut out: Vec<Out> = Vec::new();
        let mut pending: Vec<usize> = Vec::new();
        let mut root: Option<String> = new_confirmed.map(str::to_string);
        let mut decided: HashMap<Vec<String>, Decision> = HashMap::new();
        let mut seen: HashSet<Vec<String>> = HashSet::new();
        let mut decided_records: HashMap<(Vec<String>, String), bool> = HashMap::new();
        let mut remap: Vec<(Vec<String>, Vec<String>)> = Vec::new();
        let mut created: HashSet<Vec<String>> = HashSet::new();
        let mut reserved: HashSet<Vec<String>> = HashSet::new();
        let mut status_moves: Vec<(Vec<String>, Vec<String>)> = Vec::new();
        let mut flagged: Vec<(Vec<String>, String, String)> = Vec::new();
        let mut empty_dir: Option<String> = None;
        let mut sidecar_clashes: Vec<(Vec<String>, String, Vec<super::sidecar::PropertyClash>, String, i64, String)> = Vec::new();

        macro_rules! flush {
            () => {
                if !pending.is_empty() {
                    let edits: Vec<Edit> = pending.iter().map(|i| out[*i].edit.clone()).collect();
                    let (r, mismatches) = apply_edits_cas(&batch, root.clone(), &edits)?;
                    root = r;
                    let mut bad: Vec<usize> = mismatches.iter().map(|m| pending[m.position]).collect();
                    bad.sort_unstable();
                    for i in bad.into_iter().rev() {
                        if let Target::Path(p) = &out[i].edit.target {
                            flagged.push((p.clone(), out[i].op.clone(), "could not be applied to the newer version of the vault".into()));
                        }
                        out[i].edit.target = Target::Substitute(String::new());
                        out[i].edit.before = None;
                        out[i].edit.after = None;
                        report.dropped += 1;
                    }
                    pending.clear();
                }
            };
        }

        for s in stored {
            let StoredEdit { op, step, .. } = s;
            let e = resolve(&s.edit);
            match e.target.clone() {
                Target::Substitute(_) => {
                    out.push(Out { op: op.clone(), step: *step, edit: s.edit.clone() });
                }
                Target::Path(p0) => {
                    if !decided.contains_key(&p0) {
                        let base_val = at_old.entry(&p0)?;
                        let theirs = at_new.entry(&p0)?;
                        let ours = last_path.get(&p0).cloned().flatten();
                        let decision = if base_val == theirs {
                            Decision::Apply
                        } else if same_content(&theirs, &ours) {
                            Decision::Drop { flag: None }
                        } else if ours == base_val {
                            Decision::Drop { flag: None }
                        } else if ours.is_none() {
                            match (&base_val, &theirs) {
                                (Some(b), Some(t)) if b.kind == EntryKind::Dir && t.kind == EntryKind::Dir => {
                                    let (parent, name) = (&p0[..p0.len() - 1], &p0[p0.len() - 1]);
                                    Decision::SplitDir(free_copy(&at_new, &reserved, parent, name, true, device, stamp)?)
                                }
                                _ => Decision::Drop { flag: Some("was changed on another device, so your delete was not kept") },
                            }
                        } else if ours.as_ref().is_some_and(|o| o.kind == EntryKind::Dir) && theirs.as_ref().is_some_and(|t| t.kind == EntryKind::Dir) {
                            Decision::Drop { flag: None }
                        } else if theirs.is_none() {
                            Decision::Recreate
                        } else if let (Some(t), Some(o)) = (&theirs, &ours) && both_files(t, o) {
                            match sidecar_merge(engine, &p0, base_val.as_ref(), t, o)? {
                                Some((merged, library, id, clashes)) => {
                                    if !clashes.is_empty() {
                                        sidecar_clashes.push((library, id, clashes, op.clone(), *step, e.root.clone()));
                                    }
                                    Decision::Versions(merged)
                                }
                                None => Decision::Versions(merge_file(base_val.as_ref(), o, t).with_id(t.id.clone())),
                            }
                        } else {
                            let (parent, name) = (&p0[..p0.len() - 1], &p0[p0.len() - 1]);
                            let is_dir = ours.as_ref().is_some_and(|o| o.kind == EntryKind::Dir);
                            Decision::Retarget(free_copy(&at_new, &reserved, parent, name, is_dir, device, stamp)?)
                        };
                        match &decision {
                            Decision::Retarget(copy) => {
                                reserved.insert(copy.clone());
                                remap.push((p0.clone(), copy.clone()));
                                status_moves.push((p0.clone(), copy.clone()));
                                flagged.push((copy.clone(), op.clone(), "was changed on another device too; the other version stays and yours is kept as this copy".into()));
                                report.conflicts.push(Conflict { path: p0.clone(), what: "both changed".into(), copy: Some(copy.clone()) });
                            }
                            Decision::SplitDir(copy) => {
                                reserved.insert(copy.clone());
                                flagged.push((copy.clone(), op.clone(), "was changed on another device after you deleted it; that version is kept as this copy".into()));
                                report.conflicts.push(Conflict { path: p0.clone(), what: "deleted here, changed there".into(), copy: Some(copy.clone()) });
                            }
                            Decision::Drop { flag: Some(what) } => {
                                flagged.push((p0.clone(), op.clone(), (*what).into()));
                                report.conflicts.push(Conflict { path: p0.clone(), what: (*what).into(), copy: None });
                            }
                            Decision::Recreate => {
                                report.conflicts.push(Conflict { path: p0.clone(), what: "deleted there, changed here".into(), copy: None });
                            }
                            Decision::Versions(_) => {
                                report.conflicts.push(Conflict { path: p0.clone(), what: "both changed".into(), copy: None });
                            }
                            _ => {}
                        }
                        decided.insert(p0.clone(), decision);
                    }
                    let first = seen.insert(p0.clone());
                    match decided.get(&p0).expect("decided above") {
                        Decision::Drop { .. } => {
                            report.dropped += 1;
                        }
                        Decision::Versions(merged) => {
                            if !first {
                                report.dropped += 1;
                                continue;
                            }
                            let theirs = at_new.entry(&p0)?;
                            let edit = Edit { root: e.root.clone(), target: Target::Path(p0.clone()), before: theirs.as_ref().map(entry_value), after: Some(entry_value(merged)) };
                            out.push(Out { op: op.clone(), step: *step, edit });
                            pending.push(out.len() - 1);
                        }
                        Decision::SplitDir(copy) => {
                            let theirs = at_new.entry(&p0)?.expect("a folder on both sides");
                            let copy = copy.clone();
                            let mut cp = theirs.clone();
                            cp.name = copy[copy.len() - 1].clone();
                            cp.id = Some(engine.vault().new_id());
                            let mut removal = e.clone();
                            removal.before = Some(entry_value(&theirs));
                            out.push(Out { op: op.clone(), step: *step, edit: Edit { root: e.root.clone(), target: Target::Path(copy.clone()), before: None, after: Some(entry_value(&cp)) } });
                            pending.push(out.len() - 1);
                            created.insert(copy);
                            out.push(Out { op: op.clone(), step: *step, edit: removal });
                            pending.push(out.len() - 1);
                            decided.insert(p0.clone(), Decision::Drop { flag: None });
                        }
                        decision => {
                            let mut edit = e.clone();
                            let mut target = remap_path(&remap, &p0);
                            if let Decision::Retarget(copy) = decision {
                                let name = copy[copy.len() - 1].clone();
                                target = copy.clone();
                                edit.before = renamed(&edit.before, &name);
                                edit.after = renamed(&edit.after, &name);
                            }
                            if first && matches!(decision, Decision::Recreate | Decision::Retarget(_)) {
                                edit.before = None;
                            }
                            edit.target = Target::Path(target.clone());
                            if edit.after.is_some() {
                                for n in 1..target.len() {
                                    let prefix = &target[..n];
                                    if created.contains(prefix) || at_new.entry(prefix)?.is_some() {
                                        continue;
                                    }
                                    let id = at_old.entry(prefix)?.and_then(|d| d.id).unwrap_or_else(|| engine.vault().new_id());
                                    let hash = match &empty_dir {
                                        Some(h) => h.clone(),
                                        None => {
                                            let h = batch.add_directory(Vec::new())?.hash;
                                            empty_dir = Some(h.clone());
                                            h
                                        }
                                    };
                                    let dir = TreeEntry {
                                        name: prefix[n - 1].clone(),
                                        hash,
                                        kind: EntryKind::Dir,
                                        size: None,
                                        count: Some(0),
                                        id: Some(id),
                                        modified: None,
                                        created: None,
                                        conflicts: Vec::new(),
                                        extra: Default::default(),
                                    };
                                    out.push(Out { op: op.clone(), step: *step, edit: Edit { root: e.root.clone(), target: Target::Path(prefix.to_vec()), before: None, after: Some(entry_value(&dir)) } });
                                    pending.push(out.len() - 1);
                                    created.insert(prefix.to_vec());
                                }
                                if edit.before.is_none() && edit.after.as_ref().is_some_and(|a| a["type"] == "dir") {
                                    created.insert(target.clone());
                                }
                            }
                            out.push(Out { op: op.clone(), step: *step, edit });
                            pending.push(out.len() - 1);
                        }
                    }
                }
                Target::Record { index, key } => {
                    let id = (index.clone(), key.clone());
                    if let Some(keep) = decided_records.get(&id) {
                        if *keep {
                            out.push(Out { op: op.clone(), step: *step, edit: e.clone() });
                            pending.push(out.len() - 1);
                        } else {
                            report.dropped += 1;
                        }
                        continue;
                    }
                    let base = at_old.record(&index, &key)?;
                    let theirs = at_new.record(&index, &key)?;
                    let ours = last_record.get(&id).cloned().flatten();
                    if base == theirs {
                        decided_records.insert(id, true);
                        out.push(Out { op: op.clone(), step: *step, edit: e.clone() });
                        pending.push(out.len() - 1);
                        continue;
                    }
                    decided_records.insert(id, false);
                    let replacement: Option<(Option<PhotoRecord>, Option<PhotoRecord>)> = match (&theirs, &ours) {
                        (None, _) => None,
                        (Some(t), None) => Some((Some(t.clone()), None)),
                        (Some(t), Some(o)) => Some((Some(t.clone()), Some(merge_records(base.as_ref(), o, t, &index, &mut report)))),
                    };
                    match replacement {
                        Some((before, after)) if before != after => {
                            let edit = Edit {
                                root: e.root.clone(),
                                target: e.target.clone(),
                                before: before.as_ref().map(record_to_edit_value),
                                after: after.as_ref().map(record_to_edit_value),
                            };
                            out.push(Out { op: op.clone(), step: *step, edit });
                            pending.push(out.len() - 1);
                        }
                        _ => report.dropped += 1,
                    }
                }
            }
        }
        flush!();
        for (library, id, clashes, op, step, edit_root) in sidecar_clashes {
            let index: Vec<String> = library.into_iter().chain([INDEX_NAME.to_string()]).collect();
            let Some(theirs) = at_new.entry(&index)?.filter(|e| e.kind == EntryKind::Index) else { continue };
            let Some(key) = engine.photo_index_read(&theirs.hash)?.into_iter().find(|r| r.id() == id).map(|r| r.key) else { continue };
            let Some(current) = batch.photo_record(root.as_deref(), &index, &key)? else { continue };
            let updated = super::sidecar::with_clashes(&current, &clashes);
            let edit = Edit {
                root: edit_root,
                target: Target::Record { index: index.clone(), key },
                before: Some(record_to_edit_value(&current)),
                after: Some(record_to_edit_value(&updated)),
            };
            out.push(Out { op, step, edit });
            pending.push(out.len() - 1);
        }
        flush!();
        let out: Vec<Out> = out.into_iter().filter(|o| !(matches!(&o.edit.target, Target::Substitute(h) if h.is_empty()))).collect();

    let out: Vec<StoredEdit> = out.into_iter().map(|o| StoredEdit { seq: 0, op: o.op, step: o.step, edit: o.edit }).collect();
    let mut statuses: Vec<StatusChange> = status_moves.into_iter().map(|(from, to)| StatusChange::Move { from, to }).collect();
    statuses.extend(flagged.into_iter().map(|(path, op, message)| StatusChange::Conflicted { path, op, message }));
    Ok(Rebased { report, root, edits: out, statuses, batch })
}

/// A photo's sidecar both changed, merged per property ([`super::sidecar`]): theirs is the
/// starting point and gives the name and identity.
#[allow(clippy::type_complexity)]
#[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
fn sidecar_merge(engine: &Engine, path: &[String], base: Option<&TreeEntry>, theirs: &TreeEntry, ours: &TreeEntry) -> Result<Option<(TreeEntry, Vec<String>, String, Vec<super::sidecar::PropertyClash>)>> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some((library, id)) = super::sidecar::sidecar_of(path) {
        if let Some((merged, clashes)) = super::sidecar::merge_sidecar_files(engine, base, theirs, ours)? {
            return Ok(Some((merged, library, id, clashes)));
        }
    }
    Ok(None)
}

/// A sibling name for a conflicted copy of `name` under `parent` that nothing in the new head
/// or among the copies made so far uses.
fn free_copy(look: &Look, reserved: &HashSet<Vec<String>>, parent: &[String], name: &str, is_dir: bool, device: &str, stamp: &str) -> Result<Vec<String>> {
    for attempt in 1.. {
        let mut path = parent.to_vec();
        path.push(normalize_name(&conflicted_name(name, is_dir, device, stamp, attempt)).into_owned());
        if !reserved.contains(&path) && look.entry(&path)?.is_none() {
            return Ok(path);
        }
    }
    unreachable!("an unbounded range")
}
