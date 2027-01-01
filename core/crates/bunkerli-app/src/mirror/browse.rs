//! A window onto a mirror: the app's folder as the mirror holds it, read only from the mirror and
//! a cache of the window's own, never from the server, with nothing to change and nothing fetched
//! ahead of what is on screen. Its local store and caches are its own
//! (`<vault>/mirror-view/<scoped mirror id>/`), never the vault's.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bunkerli_core::blobs::runtime;
use bunkerli_core::error::{Error, Result};
use bunkerli_core::mirror::packs::PackIndex;
use bunkerli_core::mirror::read::{MeteredTarget, MirrorBlobs, MirrorBudget, MirrorCost, connect_cost};
use bunkerli_core::mirror::target::MirrorTarget;
use bunkerli_core::mirror::{Head, layout_for};

use super::destination::MirrorDestination;
use crate::session::VaultSession;
use crate::vault::VaultApp;

/// Where a window onto `destination`'s copy of `scope` keeps what it has read.
pub fn browse_dir(main: &VaultSession, destination: &MirrorDestination, scope: &str) -> PathBuf {
    main.dir.join("mirror-view").join(destination.s3.scoped_id(Some(scope)))
}

/// What the device already knows of the mirror's pack indexes: its own copy from an earlier
/// window, else the one its mirror runs keep.
fn known_index(main: &VaultSession, destination: &MirrorDestination, scope: &str, dir: &std::path::Path) -> PackIndex {
    [dir.join("packs"), main.dir.join(format!("{}.packs", destination.s3.scoped_id(None))), main.dir.join(format!("{}.packs", destination.s3.scoped_id(Some(scope))))]
        .iter()
        .map(|path| PackIndex::load(path))
        .find(|index| index.packs() > 0)
        .unwrap_or_default()
}

/// What connecting to the mirror costs, before doing it (one listing is made to find out).
pub fn connect_estimate(main: &VaultSession, destination: &MirrorDestination, scope: &str, target: Arc<dyn MirrorTarget>, budget: Arc<MirrorBudget>) -> Result<MirrorCost> {
    let layout = layout_for(&destination.s3, &main.vault_id, Some(scope))?;
    let dir = browse_dir(main, destination, scope);
    let metered = MeteredTarget::new(target, budget);
    connect_cost(&*metered, &layout, &known_index(main, destination, scope, &dir))
}

/// The head a window's store was last moved onto, and when (ms), kept in `shown.json`.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ShownHead {
    pub head: Head,
    pub at: i64,
}

pub struct MirrorBrowse {
    pub destination: MirrorDestination,
    pub scope: String,
    pub blobs: Arc<MirrorBlobs>,
    pub budget: Arc<MirrorBudget>,
    dir: PathBuf,
    shown: Mutex<Option<ShownHead>>,
    /// Whether the store held a tree from an earlier visit when the window opened.
    had_tree: bool,
    newest: Mutex<Option<Option<Head>>>,
}

impl MirrorBrowse {
    /// Connects to the mirror (lists and reads the pack indexes the device does not have) and
    /// opens a read-only vault over it in a folder of its own, still showing what an earlier
    /// visit left (see [shown](Self::shown)) until [show_newest](Self::show_newest).
    pub fn open(main: &VaultSession, destination: MirrorDestination, scope: &str, target: Arc<dyn MirrorTarget>, budget: Arc<MirrorBudget>) -> Result<(Arc<MirrorBrowse>, Arc<VaultApp>)> {
        let layout = layout_for(&destination.s3, &main.vault_id, Some(scope))?;
        let dir = browse_dir(main, &destination, scope);
        std::fs::create_dir_all(&dir)?;
        let known = known_index(main, &destination, scope, &dir);
        let metered = MeteredTarget::new(target, budget.clone());
        // Its cost was asked about before (`connect_estimate`), and nothing hears a pause yet.
        budget.unlimited();
        let blobs = MirrorBlobs::open(metered, layout, known, &dir.join("blobs"));
        budget.restart();
        let blobs = blobs?;
        let _ = blobs.save_index(&dir.join("packs"));
        let session = main.over_mirror(blobs.clone(), &dir.join("vault"))?;
        let app = VaultApp::open_read_only(session)?;
        let had_tree = app.ops.queue_confirmed()?.is_some();
        let shown = std::fs::read(dir.join("shown.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).filter(|_| had_tree);
        let browse = Arc::new(MirrorBrowse { destination, scope: scope.to_string(), blobs, budget, dir, shown: Mutex::new(shown), had_tree, newest: Mutex::new(None) });
        Ok((browse, app))
    }

    /// The head the window's store shows and when it was moved there, none if it shows nothing
    /// yet or a tree from a version that did not record it.
    pub fn shown(&self) -> Option<ShownHead> {
        self.shown.lock().unwrap().clone()
    }

    /// The head shown, none before the first [show_newest](Self::show_newest) or for an empty mirror.
    pub fn head(&self) -> Option<Head> {
        self.shown().map(|s| s.head)
    }

    /// The mirror's newest head once [read_newest](Self::read_newest) has read it (`Some(None)`
    /// for an empty mirror).
    pub fn newest(&self) -> Option<Option<Head>> {
        self.newest.lock().unwrap().clone()
    }

    /// Whether the window shows an older tree than the mirror's newest while that is read.
    pub fn behind(&self) -> bool {
        let shown = self.shown.lock().unwrap().as_ref().map(|s| s.head.n);
        match self.newest() {
            Some(Some(newest)) => (self.had_tree || shown.is_some()) && shown != Some(newest.n),
            _ => false,
        }
    }

    /// Reads the mirror's newest head (two requests), for [show_newest](Self::show_newest) to move
    /// onto and for the window to say what it is reading.
    pub async fn read_newest(&self) -> Result<Option<Head>> {
        let blobs = self.blobs.clone();
        let head = tokio::task::spawn_blocking(move || blobs.head()).await.map_err(|e| Error::Io(e.to_string()))??;
        *self.newest.lock().unwrap() = Some(head.clone());
        Ok(head)
    }

    /// Reads the mirror's newest head and moves the window's local head onto its tree, limited to
    /// the app's folder (a scoped mirror holds only that one; the root is rebuilt on the device
    /// without the others and kept in the window's cache). Slow: the window's store fills from it.
    pub async fn show_newest(&self, app: &Arc<VaultApp>) -> Result<Option<Head>> {
        let newest = match self.newest() {
            Some(newest) => newest,
            None => self.read_newest().await?,
        };
        let (engine, scope) = (app.session.engine(), self.scope.clone());
        let found = tokio::task::spawn_blocking(move || -> Result<Option<(Head, String)>> {
            let Some(head) = newest else { return Ok(None) };
            let others: Vec<Vec<String>> = engine.read_dir(&head.root)?.into_iter().filter(|e| e.name != scope).map(|e| vec![e.name]).collect();
            if others.is_empty() {
                return Ok(Some((head.clone(), head.root)));
            }
            let batch = engine.batch();
            let root = batch.remove_entries(Some(&head.root), others)?;
            batch.flush()?;
            Ok(Some((head, root)))
        })
        .await
        .map_err(|e| Error::Io(e.to_string()))??;
        let Some((head, root)) = found else {
            *self.shown.lock().unwrap() = None;
            return Ok(None);
        };
        app.ops.base_moved(Some(&root)).await?;
        let _ = self.blobs.save_index(&self.dir.join("packs"));
        let shown = ShownHead { head: head.clone(), at: chrono::Utc::now().timestamp_millis() };
        if let Err(e) = serde_json::to_vec(&shown).map_err(Error::from).and_then(|b| std::fs::write(self.dir.join("shown.json"), b).map_err(Error::from)) {
            log::warn!("could not remember which version the mirror window shows: {e}");
        }
        *self.shown.lock().unwrap() = Some(shown);
        Ok(Some(head))
    }

    /// [read_newest](Self::read_newest), from a thread outside the runtime.
    pub fn read_newest_blocking(&self) -> Result<Option<Head>> {
        runtime().block_on(self.read_newest())
    }

    /// [show_newest](Self::show_newest), from a thread outside the runtime.
    pub fn show_newest_blocking(&self, app: &Arc<VaultApp>) -> Result<Option<Head>> {
        runtime().block_on(self.show_newest(app))
    }

    /// Fails what is waiting for the budget and everything after: the window closed.
    pub fn close(&self) {
        self.budget.close();
    }
}

impl Drop for MirrorBrowse {
    fn drop(&mut self) {
        self.budget.close();
    }
}
