//! Changes to a library's albums (`album_editor.dart`): making, renaming, deleting and moving them,
//! what is in them and in what order. What an album shows (its photos, its preview) is read by the
//! library.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use bunkerli_core::roots::placeholder::is_placeholder;
use bunkerli_store::{Error, Result};
use serde_json::{Value, json};

use super::editor::PhotoEditor;
use super::library::{PhotoLibrary, futures_block};
use super::model::*;
use bunkerli_app::kinds::MoveSpec;
use bunkerli_app::previews::PrepareOptions;
use bunkerli_app::uploads::{UploadOptions, UploadRequest};

pub struct AlbumEditor {
    pub library: Arc<PhotoLibrary>,
    pub editor: Arc<PhotoEditor>,
    orders: Mutex<HashMap<String, AlbumPhotoOrder>>,
}

impl AlbumEditor {
    pub fn new(library: Arc<PhotoLibrary>, editor: Arc<PhotoEditor>) -> AlbumEditor {
        AlbumEditor { library, editor, orders: Mutex::new(HashMap::new()) }
    }

    fn lib(&self) -> &LibraryRef {
        &self.library.lib
    }

    pub fn album_exists(&self, name: &str) -> bool {
        self.library.view().albums.iter().any(|a| a.name.to_lowercase() == name.to_lowercase())
    }

    pub fn create_album(&self, name: &str) -> Result<()> {
        self.library.app.create_folder(&self.lib().albums(), name)
    }

    pub fn rename_album(&self, name: &str, new_name: &str) -> Result<()> {
        let new_name = new_name.trim();
        if new_name == name {
            return Ok(());
        }
        if new_name.is_empty() || new_name.contains('/') || new_name == "." || new_name == ".." {
            return Err(Error::Format("Choose a valid album name without \"/\".".into()));
        }
        let lib = self.lib();
        let app = &self.library.app;
        let existing = futures_block(app.listing_for(&lib.albums()))?;
        if existing.iter().any(|i| i.name != name && i.name.to_lowercase() == new_name.to_lowercase()) {
            return Err(Error::Format(format!("An album named \"{new_name}\" already exists.")));
        }
        let details_name = album_details_name_for(name);
        let details = futures_block(app.lookup_local(&[lib.album_details(), vec![details_name.clone()]].concat()))?;
        if futures_block(app.lookup_local(&[lib.album_details(), vec![album_details_name_for(new_name)]].concat()))?.is_some() {
            return Err(Error::Format(format!("Album details for \"{new_name}\" already exist.")));
        }
        let mut moves = vec![MoveSpec { source: lib.album_path(name), destination: lib.albums(), name: new_name.to_string() }];
        if details.is_some() {
            moves.push(MoveSpec { source: [lib.album_details(), vec![details_name]].concat(), destination: lib.album_details(), name: album_details_name_for(new_name) });
        }
        app.move_across(moves, vec![], &[])?;
        let mut orders = self.orders.lock().unwrap();
        if let Some(o) = orders.remove(name) {
            orders.insert(new_name.to_string(), o);
        }
        Ok(())
    }

    pub fn move_albums_to_library(&self, names: &[String], target: &LibraryRef) -> Result<()> {
        let lib = self.lib().clone();
        if *target == lib || names.is_empty() {
            return Ok(());
        }
        let app = &self.library.app;
        let target_albums = futures_block(app.listing_for(&target.albums()))?;
        let taken_albums: BTreeSet<String> = target_albums.iter().map(|i| i.name.to_lowercase()).collect();
        let taken_photos: BTreeSet<String> = futures_block(app.listing_for(&target.root))?.into_iter().map(|i| i.name).collect();
        let mut selected: Vec<Arc<Photo>> = Vec::new();
        let mut seen = BTreeSet::new();
        let mut moves: Vec<MoveSpec> = Vec::new();
        let unique: BTreeSet<String> = names.iter().cloned().collect();
        for name in &unique {
            if taken_albums.contains(&name.to_lowercase()) {
                return Err(Error::Format(format!("An album named \"{name}\" already exists in {}.", target.name)));
            }
            for photo in self.library.photos_in_album(name)? {
                if photo.record.is_none() || photo.is_pending() || taken_photos.contains(photo.name()) {
                    return Err(Error::Format(format!("\"{name}\" contains photos still uploading or names already in {}.", target.name)));
                }
                if seen.insert(photo.key()) {
                    selected.push(Arc::new(photo));
                }
            }
            moves.push(MoveSpec { source: lib.album_path(name), destination: target.albums(), name: name.clone() });
            let details_name = album_details_name_for(name);
            if futures_block(app.lookup_local(&[lib.album_details(), vec![details_name.clone()]].concat()))?.is_some() {
                if futures_block(app.lookup_local(&[target.album_details(), vec![details_name.clone()]].concat()))?.is_some() {
                    return Err(Error::Format(format!("Album details for \"{name}\" already exist in {}.", target.name)));
                }
                moves.push(MoveSpec { source: [lib.album_details(), vec![details_name.clone()]].concat(), destination: target.album_details(), name: details_name });
            }
        }
        self.editor.move_to_library(&selected, target, moves, &unique)?;
        let mut orders = self.orders.lock().unwrap();
        for name in names {
            orders.remove(name);
        }
        Ok(())
    }

    pub fn delete_album(&self, name: &str) -> Result<()> {
        self.orders.lock().unwrap().remove(name);
        let lib = self.lib();
        let app = &self.library.app;
        app.delete_items(&lib.albums(), &[name.to_string()])?;
        let details_name = album_details_name_for(name);
        let removed = (|| -> Result<()> {
            if futures_block(app.lookup_local(&[lib.album_details(), vec![details_name.clone()]].concat()))?.is_some() {
                app.delete_items(&lib.album_details(), &[details_name.clone()])?;
            }
            Ok(())
        })();
        if let Err(e) = removed {
            log::debug!("could not remove the details of album {name}: {e}");
        }
        Ok(())
    }

    /// How `album`'s photos are sorted, from its details file (`.meta/.albums/<album>.json`, shared
    /// by every device). An order chosen here is used until the file says the same.
    pub fn album_photo_order(&self, album: &str) -> AlbumPhotoOrder {
        let details = self.album_details(album).ok().flatten();
        let saved = details.as_ref().and_then(|d| album_photo_order_from_json(&d["sort"])).unwrap_or(DEFAULT_ALBUM_PHOTO_ORDER);
        let mut orders = self.orders.lock().unwrap();
        match orders.get(album).copied() {
            None => saved,
            Some(chosen) => {
                if chosen == saved {
                    orders.remove(album);
                }
                chosen
            }
        }
    }

    /// Keeps `order` in `album`'s details file, creating the file if the album has none and leaving
    /// whatever else it holds as it is.
    pub fn set_album_photo_order(&self, album: &str, order: AlbumPhotoOrder) -> Result<()> {
        self.orders.lock().unwrap().insert(album.to_string(), order);
        let mut details = self.album_details(album).ok().flatten().unwrap_or_else(|| json!({"format": "bunkerli-album/1", "name": album}));
        details["sort"] = album_photo_order_to_json(order);
        let scratch = self.library.scratch_directory()?;
        let result = (|| -> Result<()> {
            let file = scratch.join("album.json");
            std::fs::write(&file, serde_json::to_string_pretty(&details)?)?;
            futures_block(self.library.app.add_uploads(
                &[UploadRequest { parent_path: self.lib().album_details(), name: album_details_name_for(album), local_source_path: file.to_string_lossy().into_owned() }],
                UploadOptions::default(),
                None,
            ))?;
            Ok(())
        })();
        self.library.discard(&scratch);
        result
    }

    fn album_details(&self, album: &str) -> Result<Option<Value>> {
        let name = album_details_name_for(album);
        let app = &self.library.app;
        let Some(entry) = futures_block(app.lookup_local(&[self.lib().album_details(), vec![name.clone()]].concat()))? else { return Ok(None) };
        let Some(hash) = entry["hash"].as_str() else { return Ok(None) };
        if is_placeholder(hash) {
            return Ok(None);
        }
        let path = app.previews.prepare_preview(hash, &name, &PrepareOptions { small: true, ..Default::default() })?;
        Ok(match serde_json::from_str::<Value>(&std::fs::read_to_string(path)?) {
            Ok(v @ Value::Object(_)) => Some(v),
            _ => None,
        })
    }

    /// Adds `selected` to `album` without uploading anything: each gets a second entry that points
    /// at the same content. Photos still uploading are left out; returns how many were added.
    /// Album entries are named by the photo's id, the name the original has or is being renamed
    /// to ([`super::original_names`]), so an entry made while that rename is on its way still
    /// finds its record.
    pub fn add_to_album(&self, album: &str, selected: &[Arc<Photo>]) -> Result<usize> {
        let items: Vec<_> = selected
            .iter()
            .map(|p| {
                let mut item = p.original.clone();
                if let (Some(id), Some(_)) = (&item.id, &p.record) {
                    item.name = original_name_for(id, &item.name);
                }
                item
            })
            .collect();
        futures_block(self.library.app.copy_items(&self.lib().album_path(album), &items, false, None))
    }

    /// Removes the album entries of `selected`: the entry named as the photo is, or named by its
    /// id ([`Self::add_to_album`]) while the original's rename is on its way. Returns how to take
    /// it back.
    pub fn remove_from_album(&self, album: &str, selected: &[Arc<Photo>]) -> Result<Option<String>> {
        let path = self.lib().album_path(album);
        let entries = futures_block(self.library.app.listing_for(&path))?;
        let chosen = |name: &str| selected.iter().any(|p| name == p.name() || p.original.id.as_deref().is_some_and(|id| photo_id_of_original(name) == Some(id)));
        let names: Vec<String> = entries.iter().filter(|e| chosen(&e.name)).map(|e| e.name.clone()).collect();
        self.library.app.delete_with_undo(&[(path, names)])
    }
}
