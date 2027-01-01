//! Changing what the vault holds: new folders, deleting, moving, renaming and copying items
//! (`vault_files.dart`). Each is an operation handed to the store, which shows it at once and
//! sends it in time.

use std::collections::BTreeSet;

use bunkerli_core::vault::random_id;
use bunkerli_store::Result;
use serde_json::{Value, json};

use crate::kinds::*;
use crate::listing::BrowserItem;
use crate::names::unique_name;
use crate::vault::VaultApp;

/// The vault root folder the Files app (Keep) works inside.
pub const FILES_FOLDER: &str = "Files";

/// Record edits for the index entry at `index_path`.
#[derive(Clone, Debug)]
pub struct IndexEdits {
    pub index_path: Vec<String>,
    pub ops: Vec<Value>,
}

impl VaultApp {
    /// Puts a second entry for each of `items` (files that are already on the server) into
    /// `destination`. Nothing is uploaded: the entry points at the same content. A name taken
    /// there is kept as "name (2)". Returns how many were queued.
    pub async fn copy_items(&self, destination: &[String], items: &[BrowserItem], skip_existing: bool, batch: Option<&str>) -> Result<usize> {
        let mut taken: BTreeSet<String> = self.best_effort_listing(destination).await?.into_iter().map(|i| i.name).collect();
        let mut entries = Vec::new();
        for item in items {
            let Some(hash) = &item.hash else { continue };
            if item.is_dir {
                continue;
            }
            if skip_existing && taken.contains(&item.name) {
                continue;
            }
            let name = unique_name(&item.name, &taken, false);
            taken.insert(name.clone());
            let mut entry = json!({"name": name, "hash": hash, "type": "file", "id": random_id()});
            if let Some(size) = item.size_bytes {
                entry["size"] = json!(size);
            }
            if let Some(m) = item.modified {
                entry["modified"] = json!(m);
            }
            if let Some(c) = item.created {
                entry["created"] = json!(c);
            }
            entries.push(RestoreSpec { parent: destination.to_vec(), name, entry });
        }
        if entries.is_empty() {
            return Ok(0);
        }
        let n = entries.len();
        self.queue.start(&restore(entries), batch)?;
        Ok(n)
    }

    pub fn create_folder(&self, parent_path: &[String], name: &str) -> Result<()> {
        let mut path = parent_path.to_vec();
        path.push(name.to_string());
        self.queue.start(&create_folder(vec![FolderSpec { path, item_id: random_id() }]), None)?;
        Ok(())
    }

    /// Deletes several items of one folder as a single user action: one commit. Deleting is not
    /// permanent: every earlier version stays in the vault's history.
    pub fn delete_items(&self, parent_path: &[String], names: &[String]) -> Result<()> {
        if names.is_empty() {
            return Ok(());
        }
        let paths = names.iter().map(|n| [parent_path, std::slice::from_ref(n)].concat()).collect();
        self.queue.start(&delete(paths), None)?;
        Ok(())
    }

    /// Deletes in several folders, and `index_edits`, as one action: committed as one version.
    /// Returns the operation.
    pub fn delete_across(&self, groups: &[(Vec<String>, Vec<String>)], index_edits: &[IndexEdits]) -> Result<String> {
        let paths: Vec<Vec<String>> = groups.iter().flat_map(|(parent, names)| names.iter().map(move |n| [parent.as_slice(), std::slice::from_ref(n)].concat())).collect();
        let mut steps = Vec::new();
        if !paths.is_empty() {
            steps.push(Step::Remove { paths });
        }
        for e in index_edits.iter().filter(|e| !e.ops.is_empty()) {
            steps.push(Step::EditRecords { index_path: e.index_path.clone(), ops: e.ops.clone(), ordered: true, follow: None });
        }
        steps.push(Step::Push {});
        self.queue.start(&generic("delete", steps), None)
    }

    /// Moves items between folders, and edits `index_edits`, as one action: committed as one
    /// version. Every item keeps its name, so the caller must have checked the names are free.
    /// Returns the operation, or none when there was nothing to do.
    pub fn move_across(&self, moves: Vec<MoveSpec>, removals: Vec<Vec<String>>, index_edits: &[IndexEdits]) -> Result<Option<String>> {
        if moves.is_empty() && removals.is_empty() {
            return Ok(None);
        }
        let mut steps = Vec::new();
        if !moves.is_empty() {
            steps.push(Step::Move { moves });
        }
        if !removals.is_empty() {
            steps.push(Step::Remove { paths: removals });
        }
        for e in index_edits.iter().filter(|e| !e.ops.is_empty()) {
            steps.push(Step::EditRecords { index_path: e.index_path.clone(), ops: e.ops.clone(), ordered: true, follow: None });
        }
        steps.push(Step::Push {});
        self.queue.start(&generic("move", steps), None).map(Some)
    }

    /// Moves `items` (all in `parent_path`) into the folder `destination` as one user action. A
    /// name already taken there is kept alongside as "name (2)". A folder into itself is skipped.
    pub async fn move_items(&self, parent_path: &[String], items: &[BrowserItem], destination: &[String]) -> Result<usize> {
        self.move_items_from(&[(parent_path.to_vec(), items.to_vec())], destination).await
    }

    /// [`move_items`](Self::move_items) from several folders (a search's results), as one action.
    pub async fn move_items_from(&self, groups: &[(Vec<String>, Vec<BrowserItem>)], destination: &[String]) -> Result<usize> {
        Ok(self.move_with_undo(groups, destination).await?.0)
    }

    /// [`move_items_from`](Self::move_items_from), with how to take it back.
    pub async fn move_with_undo(&self, groups: &[(Vec<String>, Vec<BrowserItem>)], destination: &[String]) -> Result<(usize, Option<String>)> {
        let mut taken: BTreeSet<String> = self.best_effort_listing(destination).await?.into_iter().map(|i| i.name).collect();
        let mut moves = Vec::new();
        for (parent_path, items) in groups.iter().filter(|(p, _)| p.as_slice() != destination) {
            for item in items {
                let source = [parent_path.as_slice(), std::slice::from_ref(&item.name)].concat();
                if item.is_dir && destination.len() >= source.len() && destination[..source.len()] == source[..] {
                    continue;
                }
                let new_name = unique_name(&item.name, &taken, item.is_dir);
                taken.insert(new_name.clone());
                moves.push(MoveSpec { source, destination: destination.to_vec(), name: new_name });
            }
        }
        if moves.is_empty() {
            return Ok((0, None));
        }
        let n = moves.len();
        let before = self.local_root()?;
        let op = self.queue.start(&move_items(moves.clone()), None)?;
        Ok((n, self.offer_undo(before, crate::undo::Change { ops: vec![op], moved: moves, ..Default::default() })?))
    }

    pub fn rename(&self, parent_path: &[String], old_name: &str, new_name: &str) -> Result<()> {
        self.queue.start(&rename(parent_path.to_vec(), vec![RenameSpec { from: old_name.into(), to: new_name.into() }]), None)?;
        Ok(())
    }

    /// Renames several items of one folder as a single user action (one commit). Returns how
    /// many were queued.
    pub fn rename_items(&self, parent_path: &[String], renames: &[(String, String)]) -> Result<usize> {
        let changes: Vec<RenameSpec> = renames.iter().filter(|(a, b)| a != b).map(|(a, b)| RenameSpec { from: a.clone(), to: b.clone() }).collect();
        if changes.is_empty() {
            return Ok(0);
        }
        let n = changes.len();
        self.queue.start(&rename(parent_path.to_vec(), changes), None)?;
        Ok(n)
    }
}
