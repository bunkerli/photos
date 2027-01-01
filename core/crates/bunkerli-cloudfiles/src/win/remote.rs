//! Bringing the folder up to the vault: other devices' commits, the apps' own changes and their
//! upload states, and pins made or removed in the apps, from the anchor the disk last reached
//! (`FinderVault::changes`). Folders Explorer has not opened yet are left until it does.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, Weak};

use bunkerli_keep_api::{FinderDeleted, FinderItemInfo, FinderVault};
use windows::Win32::Storage::CloudFilters::{CF_PIN_STATE_PINNED, CF_PIN_STATE_UNPINNED};

use super::context::Failure;
use super::disk;
use super::ids::identity;
use super::root::{SyncRoot, pinned};

/// One pass at a time, and one more after it if the vault changed meanwhile.
pub struct Signal {
    state: Mutex<(bool, bool)>,
    cond: Condvar,
}

impl Signal {
    pub fn new() -> Signal {
        Signal { state: Mutex::new((false, false)), cond: Condvar::new() }
    }

    pub fn signal(&self) {
        self.state.lock().unwrap().0 = true;
        self.cond.notify_one();
    }

    pub fn stop(&self) {
        self.state.lock().unwrap().1 = true;
        self.cond.notify_one();
    }
}

pub fn start(root: &Arc<SyncRoot>) {
    let weak = Arc::downgrade(root);
    std::thread::spawn(move || run(weak));
    root.remote.signal();
}

fn run(weak: Weak<SyncRoot>) {
    loop {
        let Some(root) = weak.upgrade() else { return };
        {
            let mut state = root.remote.state.lock().unwrap();
            while !state.0 && !state.1 {
                state = root.remote.cond.wait(state).unwrap();
            }
            if state.1 {
                return;
            }
            state.0 = false;
        }
        if let Err(e) = pass(&root) {
            log::error!("bringing the folder up to the vault failed: {e}");
        }
    }
}

fn pass(root: &SyncRoot) -> Result<(), Failure> {
    let vault = root.context.get()?;
    let changes = match root.index.anchor() {
        Some(anchor) => vault.changes(anchor)?,
        None => None,
    };
    let pins = vault.pins();
    match changes {
        Some(changes) => {
            for gone in &changes.deleted {
                remove(root, gone);
            }
            for item in &changes.updated {
                apply(root, item, &pins.paths);
            }
            root.index.set_anchor(Some(&changes.anchor));
        }
        None => {
            log::info!("listing everything again");
            let anchor = vault.anchor()?;
            reconcile(root, &vault, &pins.paths)?;
            root.index.set_anchor(Some(&anchor));
        }
    }
    for path in &pins.paths {
        let at = root.full(path);
        if at.exists() && disk::info(&at).is_some_and(|i| i.pin != CF_PIN_STATE_PINNED) {
            root.local.keep_offline(at);
        }
    }
    for path in &pins.removed {
        let at = root.full(path);
        if at.exists() && disk::info(&at).is_some_and(|i| i.pin == CF_PIN_STATE_PINNED) && !pinned(&pins.paths, path) {
            if let Err(e) = disk::set_pin(&at, CF_PIN_STATE_UNPINNED) {
                log::warn!("unpinning: {e}");
            }
        }
    }
    Ok(())
}

/// Whether Explorer has had the folder's entries: only then are they kept up to date here.
fn listed(dir: &Path) -> bool {
    disk::state(dir).is_some_and(|s| !disk::is_partial(s))
}

fn remove(root: &SyncRoot, gone: &FinderDeleted) {
    let key = identity(gone.id.as_deref(), &gone.path);
    let path = root.index.get(&key).map(|r| r.path).unwrap_or_else(|| gone.path.clone());
    let at = root.full(&path);
    if disk::info(&at).is_some_and(|i| i.identity == key) {
        let removed = if at.is_dir() { std::fs::remove_dir_all(&at) } else { std::fs::remove_file(&at) };
        if let Err(e) = removed {
            log::warn!("removing what was deleted elsewhere: {e}");
            return;
        }
    }
    root.index.remove_under(&path);
}

fn apply(root: &SyncRoot, item: &FinderItemInfo, pins: &[Vec<String>]) {
    if let Err(e) = apply_one(root, item, pins) {
        log::warn!("bringing an item up to date: {e}");
    }
}

fn apply_one(root: &SyncRoot, item: &FinderItemInfo, pins: &[Vec<String>]) -> Result<(), Failure> {
    let Some((_, parent)) = item.path.split_last() else { return Ok(()) };
    let target = root.full(&item.path);
    let dir = root.full(parent);
    if !listed(&dir) {
        return Ok(());
    }
    let key = disk::item_identity(item);
    let row = root.index.get(&key);
    let local = row.as_ref().map(|r| root.full(&r.path)).filter(|p| disk::info(p).is_some_and(|i| i.identity == key));
    let Some(local) = local else {
        if target.exists() {
            return Ok(());
        }
        disk::create(&dir, std::slice::from_ref(item))?;
        root.remember(item);
        if pinned(pins, &item.path) {
            root.local.keep_offline(target);
        }
        return Ok(());
    };
    let row = row.unwrap();
    if local != target {
        if target.exists() {
            return Ok(());
        }
        std::fs::rename(&local, &target)?;
        root.index.move_under(&row.path, &item.path);
    }
    if item.is_dir {
        disk::set_in_sync(&target, item.status.is_none())?;
        return Ok(());
    }
    if row.version == item.content_version {
        disk::set_in_sync(&target, item.status.is_none())?;
        return Ok(());
    }
    let state = disk::state(&target);
    if state.is_some_and(|s| !disk::is_partial(s)) && disk::last_write(&target) != row.written {
        root.local.push(target);
        return Ok(());
    }
    disk::update(&target, item, true)?;
    root.remember(item);
    if pinned(pins, &item.path) {
        root.local.keep_offline(target);
    }
    Ok(())
}

/// The anchor was too old to answer from: every folder Explorer has open is listed again.
fn reconcile(root: &SyncRoot, vault: &FinderVault, pins: &[Vec<String>]) -> Result<(), Failure> {
    let mut todo = vec![Vec::<String>::new()];
    while let Some(rel) = todo.pop() {
        let dir = root.full(&rel);
        if !listed(&dir) {
            continue;
        }
        let items = vault.list(rel.clone())?;
        let wanted: HashMap<String, &FinderItemInfo> = items.iter().map(|i| (disk::item_identity(i), i)).collect();
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                let Some(info) = disk::info(&p) else { continue };
                if !wanted.contains_key(&info.identity) {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let removed = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
                    match removed {
                        Ok(()) => root.index.remove_under(&[rel.clone(), vec![name]].concat()),
                        Err(e) => log::warn!("removing what is gone from the vault: {e}"),
                    }
                }
            }
        }
        for item in &items {
            apply(root, item, pins);
            if item.is_dir {
                todo.push(item.path.clone());
            }
        }
    }
    Ok(())
}
