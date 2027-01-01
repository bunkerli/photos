//! Taking back the last deletes and moves, for as long as the app runs: the Undo of the message
//! shown after one. Each keeps the vault's root from before the change and what it touched; what
//! comes back is read from that root, and lands as one operation (one version).

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::Mutex;

use bunkerli_core::tree::node::EntryKind;
use bunkerli_core::vault::random_id;
use bunkerli_crypto::Result;

use crate::files::IndexEdits;
use crate::history::companions_of;
use crate::kinds::*;
use crate::names::unique_name;
use crate::vault::{VaultApp, futures_block};

/// How many changes can still be taken back; a message offers only the last one.
const KEPT: usize = 8;

/// The files whose records (and the files kept beside them) come back with a change.
#[derive(Clone, Debug)]
pub struct Companions {
    /// The folder the files were in: a photo library's.
    pub parent: Vec<String>,
    pub ids: HashSet<String>,
    /// Their thumbnails, sidecars and live clips were deleted too, not moved along.
    pub files: bool,
}

/// What a change did.
#[derive(Clone, Debug, Default)]
pub struct Change {
    pub ops: Vec<String>,
    pub removed: Vec<Vec<String>>,
    pub moved: Vec<MoveSpec>,
    pub companions: Option<Companions>,
    /// Edits that take back records the change made where it moved things to.
    pub edits: Vec<IndexEdits>,
}

#[derive(Default)]
pub struct Undos(Mutex<VecDeque<(String, String, Change)>>);

impl VaultApp {
    /// Keeps `change`, made to the vault as it was at `before`, so it can be taken back. None
    /// when there is nothing to take back.
    pub fn offer_undo(&self, before: Option<String>, change: Change) -> Result<Option<String>> {
        let Some(before) = before else { return Ok(None) };
        if change.ops.is_empty() || (change.removed.is_empty() && change.moved.is_empty()) {
            return Ok(None);
        }
        let token = random_id();
        let mut kept = self.undos.0.lock().unwrap();
        kept.push_back((token.clone(), before, change));
        while kept.len() > KEPT {
            kept.pop_front();
        }
        Ok(Some(token))
    }

    /// Takes back the change `token` names, as one operation: what it moved goes back, and what it
    /// deleted returns with the records and files kept for it. A name taken since is kept
    /// alongside as "name (2)". False when the token is not known, or nothing is left to put back.
    pub fn undo(&self, token: &str) -> Result<bool> {
        let found = {
            let mut kept = self.undos.0.lock().unwrap();
            kept.iter().position(|(t, _, _)| t == token).and_then(|i| kept.remove(i))
        };
        let Some((_, before, change)) = found else { return Ok(false) };
        futures_block(self.await_applied(&change.ops))?;
        let engine = self.session.engine();
        let now = self.local_root()?;
        let at = |path: &[String]| match &now {
            Some(root) => engine.lookup_path(root, path),
            None => Ok(None),
        };
        let mut taken: HashMap<Vec<String>, BTreeSet<String>> = HashMap::new();
        let mut free = |parent: &[String], name: &str, is_dir: bool| -> Result<String> {
            if !taken.contains_key(parent) {
                let there = match at(parent)?.filter(|e| e.kind == EntryKind::Dir) {
                    Some(dir) => engine.read_dir(&dir.hash)?.into_iter().map(|e| e.name).collect(),
                    None => BTreeSet::new(),
                };
                taken.insert(parent.to_vec(), there);
            }
            let names = taken.get_mut(parent).unwrap();
            let name = unique_name(name, names, is_dir);
            names.insert(name.clone());
            Ok(name)
        };

        let mut moves = Vec::new();
        for m in &change.moved {
            let there = [m.destination.as_slice(), std::slice::from_ref(&m.name)].concat();
            let Some(entry) = at(&there)? else { continue };
            let (name, parent) = m.source.split_last().expect("a moved item has a name");
            moves.push(MoveSpec { source: there, destination: parent.to_vec(), name: free(parent, name, entry.kind == EntryKind::Dir)? });
        }
        let mut restores = Vec::new();
        for path in &change.removed {
            let Some(entry) = engine.lookup_path(&before, path)? else { continue };
            if at(path)?.is_some_and(|e| e.id == entry.id && e.hash == entry.hash) {
                continue;
            }
            let (_, parent) = path.split_last().expect("a deleted item has a name");
            let mut entry = entry;
            entry.name = free(parent, &entry.name, entry.kind == EntryKind::Dir)?;
            restores.push(RestoreSpec { parent: parent.to_vec(), name: entry.name.clone(), entry: serde_json::to_value(&entry)? });
        }
        let mut edits = change.edits;
        if let Some(c) = &change.companions {
            let (files, records) = companions_of(self, &before, &c.parent, &c.ids)?;
            if c.files {
                restores.extend(files);
            }
            edits.extend(records.into_iter().map(|(index_path, ops)| IndexEdits { index_path, ops }));
        }
        if moves.is_empty() && restores.is_empty() {
            return Ok(false);
        }
        let mut steps = Vec::new();
        if !moves.is_empty() {
            steps.push(Step::Move { moves });
        }
        if !restores.is_empty() {
            steps.push(Step::Restore { entries: restores });
        }
        for e in edits.into_iter().filter(|e| !e.ops.is_empty()) {
            steps.push(Step::EditRecords { index_path: e.index_path, ops: e.ops, ordered: true, follow: None });
        }
        steps.push(Step::Push {});
        self.queue.start(&generic("undo", steps), None)?;
        Ok(true)
    }

    /// [`delete_across`](Self::delete_across) for the user's own delete, with its undo: none when
    /// one of the items was still uploading, since the vault does not have it to put back.
    pub fn delete_with_undo(&self, groups: &[(Vec<String>, Vec<String>)]) -> Result<Option<String>> {
        let before = self.local_root()?;
        let removed: Vec<Vec<String>> = groups.iter().flat_map(|(parent, names)| names.iter().map(move |n| [parent.as_slice(), std::slice::from_ref(n)].concat())).collect();
        if removed.is_empty() {
            return Ok(None);
        }
        let mut whole = true;
        if let Some(root) = &before {
            let engine = self.session.engine();
            for path in &removed {
                whole = whole && engine.lookup_path(root, path)?.is_some();
            }
        }
        let op = self.delete_across(groups, &[])?;
        if !whole {
            return Ok(None);
        }
        self.offer_undo(before, Change { ops: vec![op], removed, ..Default::default() })
    }
}
