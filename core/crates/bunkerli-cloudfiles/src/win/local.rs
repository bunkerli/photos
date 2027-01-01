//! What happens in the root folder outside the system's callbacks: files and folders made or
//! copied in, edits to files, renames made while this provider was not running, and Explorer's
//! "Always keep on this device" and "Free up space". Paths are queued as the folder reports them
//! and handled one at a time; while any wait the core is told its pending set is not empty, so
//! what Explorer hands over is committed as one version once it is and 3 s pass (as in Finder).

use std::collections::{BTreeSet, VecDeque};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, Weak};

use bunkerli_keep_api::{FinderVault, FinderWriteMode, finder_is_excluded};
use windows::Win32::Storage::CloudFilters::{CF_PIN_STATE_PINNED, CF_PIN_STATE_UNPINNED, CF_PIN_STATE_UNSPECIFIED};
use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;

use super::context::Failure;
use super::disk;
use super::ids::unix_ms;
use super::root::{SyncRoot, pinned};
use super::watch::Watcher;

#[derive(Default)]
struct State {
    paths: BTreeSet<PathBuf>,
    everything: bool,
    offline: VecDeque<PathBuf>,
    stopped: bool,
}

pub struct Queue {
    state: Mutex<State>,
    work: Condvar,
    downloads: Condvar,
}

impl Queue {
    pub fn new() -> Queue {
        Queue { state: Mutex::new(State::default()), work: Condvar::new(), downloads: Condvar::new() }
    }

    pub fn push(&self, path: PathBuf) {
        self.state.lock().unwrap().paths.insert(path);
        self.work.notify_one();
    }

    /// Looks at everything again (at start, and when the folder reported more than it could tell).
    pub fn push_all(&self) {
        self.state.lock().unwrap().everything = true;
        self.work.notify_one();
    }

    /// Downloads the files at or under `path`, which are kept offline.
    pub fn keep_offline(&self, path: PathBuf) {
        self.state.lock().unwrap().offline.push_back(path);
        self.downloads.notify_one();
    }

    pub fn stop(&self) {
        self.state.lock().unwrap().stopped = true;
        self.work.notify_all();
        self.downloads.notify_all();
    }
}

pub fn start(root: &Arc<SyncRoot>) {
    let weak = Arc::downgrade(root);
    let dir = root.dir.clone();
    std::thread::spawn(move || watch(weak, &dir));
    let weak = Arc::downgrade(root);
    std::thread::spawn(move || work(weak));
    let weak = Arc::downgrade(root);
    std::thread::spawn(move || download(weak));
    root.local.push_all();
}

fn watch(root: Weak<SyncRoot>, dir: &Path) {
    let Some(mut watcher) = Watcher::new(dir, true) else {
        log::error!("cannot watch {}", dir.display());
        return;
    };
    while let Some(names) = watcher.next() {
        let Some(root) = root.upgrade() else { return };
        if root.local.state.lock().unwrap().stopped {
            return;
        }
        if names.is_empty() {
            root.local.push_all();
        }
        for name in names {
            root.local.push(dir.join(name));
        }
    }
}

fn work(weak: Weak<SyncRoot>) {
    loop {
        let Some(root) = weak.upgrade() else { return };
        let (paths, everything) = {
            let mut state = root.local.state.lock().unwrap();
            let mut told_empty = false;
            while state.paths.is_empty() && !state.everything && !state.stopped {
                if !told_empty {
                    drop(state);
                    if let Ok(vault) = root.context.get() {
                        vault.set_pending_empty(true);
                    }
                    told_empty = true;
                    state = root.local.state.lock().unwrap();
                    continue;
                }
                state = root.local.work.wait(state).unwrap();
            }
            if state.stopped {
                return;
            }
            (std::mem::take(&mut state.paths), std::mem::take(&mut state.everything))
        };
        let Ok(vault) = root.context.get() else {
            continue;
        };
        vault.set_pending_empty(false);
        let paths: Vec<PathBuf> = if everything { everything_under(&root.dir) } else { paths.into_iter().collect() };
        for path in paths {
            if let Err(e) = scan(&root, &vault, &path) {
                log::error!("handing over a change failed: {e}");
            }
        }
    }
}

/// Every item in the root, without listing folders not yet listed.
fn everything_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && disk::state(&p).is_none_or(|s| !(disk::is_placeholder(s) && disk::is_partial(s))) {
                todo.push(p.clone());
            }
            out.push(p);
        }
    }
    out.sort_by_key(|p| p.components().count());
    out
}

/// Whether nothing is writing the file any more (it can be opened with others only reading).
fn settled(path: &Path) -> bool {
    std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0).open(path).is_ok()
}

fn scan(root: &SyncRoot, vault: &FinderVault, path: &Path) -> Result<(), Failure> {
    let Some(rel) = root.relative(path) else { return Ok(()) };
    let Some(name) = rel.last().cloned() else { return Ok(()) };
    let Ok(meta) = std::fs::symlink_metadata(path) else { return Ok(()) };
    if meta.file_type().is_symlink() || finder_is_excluded(name.clone(), meta.is_dir()) || rel.iter().any(|n| n.starts_with('.')) {
        return Ok(());
    }
    let Some(state) = disk::state(path) else { return Ok(()) };
    if !disk::is_placeholder(state) {
        return add(root, vault, path, &rel, meta.is_dir());
    }
    let Some(info) = disk::info(path) else { return Ok(()) };
    let Some(row) = root.index.get(&info.identity) else { return Ok(()) };
    if row.path != rel {
        let item = root.resolve(vault, &info.identity)?;
        if item.path != rel {
            log::info!("moving an item moved while Explorer was not connected");
            let (n, parent) = rel.split_last().map(|(n, p)| (n.clone(), p.to_vec())).unwrap_or_default();
            vault.move_item(item.path.clone(), parent, n)?;
        }
        root.index.move_under(&row.path, &rel);
    }
    if !meta.is_dir() && !disk::is_partial(state) && disk::last_write(path) != row.written {
        edit(root, vault, path, &rel, &row.version)?;
    }
    pins(root, vault, path, &rel, info.pin)
}

/// A file or folder made or copied into the root.
fn add(root: &SyncRoot, vault: &FinderVault, path: &Path, rel: &[String], is_dir: bool) -> Result<(), Failure> {
    let parent = path.parent().unwrap_or(path);
    if rel.len() > 1 && disk::state(parent).is_none_or(|s| !disk::is_placeholder(s)) {
        return Ok(());
    }
    let basic = disk::basic(path);
    if is_dir {
        log::info!("adding a folder");
        let item = vault.create_folder(rel.to_vec(), false)?;
        let at = root.full(&item.path);
        if at != path {
            std::fs::rename(path, &at)?;
        }
        disk::convert(&at, &item)?;
        root.remember(&item);
        if let Ok(entries) = std::fs::read_dir(&at) {
            for entry in entries.flatten() {
                root.local.push(entry.path());
            }
        }
        return Ok(());
    }
    if !settled(path) {
        return Ok(());
    }
    log::info!("adding a file");
    let modified = basic.as_ref().and_then(|b| unix_ms(b.LastWriteTime));
    let created = basic.as_ref().and_then(|b| unix_ms(b.CreationTime));
    let written = vault.write_file(rel.to_vec(), path.to_string_lossy().into_owned(), FinderWriteMode::Create, modified, created)?;
    let at = root.full(&written.item.path);
    if at != path {
        std::fs::rename(path, &at)?;
    }
    disk::convert(&at, &written.item)?;
    root.remember(&written.item);
    Ok(())
}

/// A file changed in Explorer. If the vault's copy changed meanwhile, this edit is kept beside it
/// as a conflicted copy: the file on disk becomes that copy and the vault's version comes back.
fn edit(root: &SyncRoot, vault: &FinderVault, path: &Path, rel: &[String], base: &str) -> Result<(), Failure> {
    if !settled(path) {
        return Ok(());
    }
    log::info!("handing over an edit");
    let basic = disk::basic(path);
    let modified = basic.as_ref().and_then(|b| unix_ms(b.LastWriteTime));
    let created = basic.as_ref().and_then(|b| unix_ms(b.CreationTime));
    let written = vault.write_file(rel.to_vec(), path.to_string_lossy().into_owned(), FinderWriteMode::Replace { base: Some(base.to_string()) }, modified, created)?;
    match written.kept {
        Some(kept) => {
            log::info!("the file changed elsewhere; this edit became a conflicted copy");
            disk::set_identity(path, &written.item)?;
            let copy = root.full(&written.item.path);
            std::fs::rename(path, &copy)?;
            disk::set_in_sync(&copy, written.item.status.is_none())?;
            root.remember(&written.item);
            disk::create(path.parent().unwrap_or(path), std::slice::from_ref(&kept))?;
            root.remember(&kept);
        }
        None => {
            disk::set_in_sync(path, written.item.status.is_none())?;
            root.remember(&written.item);
        }
    }
    Ok(())
}

/// "Always keep on this device" pins the item in the vault and downloads it; "Free up space"
/// unpins it and drops the local copies, as Finder's "Keep Downloaded" and "Remove Local Copy".
fn pins(root: &SyncRoot, vault: &FinderVault, path: &Path, rel: &[String], pin: windows::Win32::Storage::CloudFilters::CF_PIN_STATE) -> Result<(), Failure> {
    let list = vault.pins();
    if pin == CF_PIN_STATE_PINNED && !pinned(&list.paths, rel) {
        log::info!("keeping an item on this device");
        vault.pin(vec![rel.to_vec()])?;
        root.local.keep_offline(path.to_path_buf());
    } else if pin == CF_PIN_STATE_UNPINNED {
        if list.paths.iter().any(|p| p == rel) {
            log::info!("freeing an item's space");
            vault.unpin(vec![rel.to_vec()])?;
        }
        for file in disk::files_under(path) {
            if disk::state(&file).is_some_and(|s| disk::is_placeholder(s) && !disk::is_partial(s)) {
                if let Err(e) = disk::dehydrate(&file) {
                    log::warn!("freeing space: {e}");
                }
            }
        }
        disk::set_pin(path, CF_PIN_STATE_UNSPECIFIED)?;
    }
    Ok(())
}

fn download(weak: Weak<SyncRoot>) {
    loop {
        let Some(root) = weak.upgrade() else { return };
        let next = {
            let mut state = root.local.state.lock().unwrap();
            loop {
                if state.stopped {
                    return;
                }
                if let Some(p) = state.offline.pop_front() {
                    break p;
                }
                state = root.local.downloads.wait(state).unwrap();
            }
        };
        if let Err(e) = disk::set_pin(&next, CF_PIN_STATE_PINNED) {
            log::warn!("pinning: {e}");
        }
        for file in disk::files_under(&next) {
            if disk::state(&file).is_some_and(|s| disk::is_partial(s)) {
                if let Err(e) = disk::hydrate(&file) {
                    log::warn!("downloading for offline use: {e}");
                }
            }
        }
    }
}
