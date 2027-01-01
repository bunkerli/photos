//! A library's deleted photos (Photos' Deleted section): Lost & found read for the library's
//! folder, keeping only its originals, each with the thumbnail deleted in the same commit.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use bunkerli_crypto::Result;

use crate::layout::THUMBS_FOLDER;
use crate::lost_found::{DeletedIndex, DeletedItem, LostAndFound, LostAndFoundList};
use crate::media_file::is_media_file;
use crate::purge::PurgedSet;
use crate::vault::VaultApp;

const THUMB_SUFFIX: &str = ".thumb";

pub struct DeletedPhotos {
    list: LostAndFoundList,
    root: Vec<String>,
}

impl DeletedPhotos {
    /// The deleted photos of the library at `root`, cached per library.
    pub fn open(index: Arc<DeletedIndex>, root: Vec<String>, purged: Arc<PurgedSet>) -> Result<DeletedPhotos> {
        let mut hasher = DefaultHasher::new();
        root.hash(&mut hasher);
        let cache = format!("deleted_photos_{:016x}", hasher.finish());
        let service = LostAndFound::cached_as(index, root.clone(), &cache).with_purged(purged);
        Ok(DeletedPhotos { list: LostAndFoundList::open(service)?, root })
    }

    fn is_photo(&self, item: &DeletedItem) -> bool {
        !item.is_dir() && item.parent_path == self.root && is_media_file(item.name())
    }

    fn is_thumb(&self, item: &DeletedItem) -> bool {
        !item.is_dir() && item.parent_path.len() == self.root.len() + 1 && item.parent_path.starts_with(&self.root) && item.parent_path.last().is_some_and(|f| f == THUMBS_FOLDER)
    }

    /// The deleted photos read so far, newest first.
    pub fn photos(&self) -> Vec<DeletedItem> {
        self.list.items().into_iter().filter(|i| self.is_photo(i)).collect()
    }

    /// The thumbnails deleted with them, by the photo's item id: the content hash of each.
    pub fn thumbnails(&self) -> HashMap<String, String> {
        self.list
            .items()
            .into_iter()
            .filter(|i| self.is_thumb(i))
            .filter_map(|i| Some((i.name().strip_suffix(THUMB_SUFFIX)?.to_string(), i.entry.hash.clone())))
            .collect()
    }

    pub fn exhausted(&self) -> bool {
        self.list.exhausted()
    }

    pub fn load_more(&mut self) -> Result<()> {
        self.list.load_more()
    }

    fn chosen(&self, keys: &[String]) -> Vec<DeletedItem> {
        let keys: HashSet<&String> = keys.iter().collect();
        self.photos().into_iter().filter(|i| keys.contains(&i.key())).collect()
    }

    /// The thumbnails that went with `photos`, as the list holds them.
    fn thumbs_of(&self, photos: &[DeletedItem]) -> Vec<DeletedItem> {
        let ids: HashSet<String> = photos.iter().filter_map(|p| p.entry.id.clone()).collect();
        self.list.items().into_iter().filter(|i| self.is_thumb(i) && i.name().strip_suffix(THUMB_SUFFIX).is_some_and(|id| ids.contains(id))).collect()
    }

    /// Puts the photos `keys` back into the library as one operation, each with what was deleted
    /// with it (thumbnail, sidecar, live clip, index records). Returns how many.
    pub fn restore(&mut self, app: &VaultApp, keys: &[String]) -> Result<usize> {
        let chosen = self.chosen(keys);
        let mut roots: HashMap<u64, String> = HashMap::new();
        let mut items = Vec::with_capacity(chosen.len());
        for item in &chosen {
            let Some(ordinal) = item.ordinal else { continue };
            let root = match roots.get(&ordinal) {
                Some(root) => root.clone(),
                None => {
                    let root = self.list_index().root_before(ordinal)?;
                    roots.insert(ordinal, root.clone());
                    root
                }
            };
            items.push((item.parent_path.clone(), item.entry.clone(), root));
        }
        crate::history::restore_with_companions(app, &items)?;
        let mut gone = self.thumbs_of(&chosen);
        gone.extend(chosen.iter().cloned());
        self.list.forget(&gone);
        Ok(items.len())
    }

    /// Deletes the photos `keys`, and the thumbnails deleted with them, for good as one operation.
    pub fn purge(&mut self, app: &VaultApp, keys: &[String]) -> Result<()> {
        let mut chosen = self.chosen(keys);
        chosen.extend(self.thumbs_of(&chosen));
        self.list.purge(app, &chosen)
    }

    fn list_index(&self) -> Arc<DeletedIndex> {
        self.list.index()
    }
}
