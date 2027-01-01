//! What is in the Hidden library now, by content hash: every file under `Photos/Libraries/Hidden`
//! in the local head (originals, thumbnails, live clips, album copies). Screens outside Hidden
//! never show these, wherever else the same content turns up (an album copy, an older version).

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use bunkerli_store::Result;

use crate::layout::{HIDDEN_LIBRARY, LIBRARIES_FOLDER, PHOTOS_FOLDER};
use crate::vault::VaultApp;

#[derive(Clone)]
struct Known {
    root: Option<String>,
    folder: Option<String>,
    hashes: Arc<HashSet<String>>,
}

#[derive(Default)]
pub struct HiddenContent {
    known: Mutex<Option<Known>>,
    refreshing: tokio::sync::Mutex<()>,
}

impl HiddenContent {

    /// Whether any of `hashes` is in Hidden now, reading the folder again if the local head moved.
    pub async fn contains_any(&self, app: &VaultApp, hashes: &[&str]) -> Result<bool> {
        let known = self.current(app).await?;
        Ok(hashes.iter().any(|h| known.contains(*h)))
    }

    async fn current(&self, app: &VaultApp) -> Result<Arc<HashSet<String>>> {
        let root = app.local_root()?;
        if let Some(k) = self.known.lock().unwrap().as_ref().filter(|k| k.root == root) {
            return Ok(k.hashes.clone());
        }
        let _one = self.refreshing.lock().await;
        if let Some(k) = self.known.lock().unwrap().as_ref().filter(|k| k.root == root) {
            return Ok(k.hashes.clone());
        }
        let libraries = vec![PHOTOS_FOLDER.to_string(), LIBRARIES_FOLDER.to_string()];
        let folder = app.listing_for(&libraries).await?.into_iter().find(|i| i.is_dir && i.name == HIDDEN_LIBRARY).map(|i| i.hash.unwrap_or_default());
        let previous = self.known.lock().unwrap().clone();
        let hashes = match previous {
            // A folder with changes still to upload has no hash yet: read it again every time.
            Some(k) if k.folder == folder && folder.as_deref().is_some_and(|h| !h.is_empty()) => k.hashes,
            _ => Arc::new(match &folder {
                Some(_) => self.walk(app, [libraries, vec![HIDDEN_LIBRARY.to_string()]].concat()).await?,
                None => HashSet::new(),
            }),
        };
        *self.known.lock().unwrap() = Some(Known { root, folder, hashes: hashes.clone() });
        Ok(hashes)
    }

    async fn walk(&self, app: &VaultApp, top: Vec<String>) -> Result<HashSet<String>> {
        let mut hashes = HashSet::new();
        let mut folders = vec![top];
        while let Some(path) = folders.pop() {
            for item in app.listing_for(&path).await? {
                if item.is_dir {
                    folders.push([path.clone(), vec![item.name]].concat());
                } else if let Some(hash) = item.hash {
                    hashes.insert(hash);
                }
            }
        }
        Ok(hashes)
    }
}
