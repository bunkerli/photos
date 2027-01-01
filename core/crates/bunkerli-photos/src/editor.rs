//! Changes to photos (`photo_editor.dart`): turning them, marking favorites, stacking, deleting and
//! moving them to another library. The library keeps what is shown; every edit of the photos
//! themselves is made here, going through the records, the files and the sidecars in one commit.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use bunkerli_store::{Error, Result};
use serde_json::{Value, json};

use super::faces_projection::face_payloads;
use super::importer::LibraryImporter;
use super::library::{PhotoLibrary, futures_block};
use super::media::PhotoMedia;
use super::model::*;
use super::record::*;
use super::sidecars::PhotoSidecars;
use super::xmp::{SidecarData, build_xmp, with_stack};
use super::flag;
use bunkerli_app::files::IndexEdits;
use bunkerli_app::kinds::MoveSpec;
use bunkerli_app::listing::BrowserItem;
use bunkerli_app::undo::{Change, Companions};
use bunkerli_app::uploads::{UploadOptions, UploadRequest};

pub struct PhotoEditor {
    pub library: Arc<PhotoLibrary>,
    pub sidecars: Arc<PhotoSidecars>,
    pub importer: Arc<LibraryImporter>,
    pub media: Arc<PhotoMedia>,
}

impl PhotoEditor {
    pub fn new(library: Arc<PhotoLibrary>, sidecars: Arc<PhotoSidecars>, importer: Arc<LibraryImporter>, media: Arc<PhotoMedia>) -> PhotoEditor {
        PhotoEditor { library, sidecars, importer, media }
    }

    fn lib(&self) -> &LibraryRef {
        &self.library.lib
    }

    /// Turns each of `selected` by `turns` quarter turns clockwise (negative for anticlockwise), kept
    /// in its record so every device shows it the same way; the files are not touched. Returns how
    /// many photos changed.
    pub fn rotate(&self, selected: &[Arc<Photo>], turns: i64) -> Result<usize> {
        let mut ops = Vec::new();
        for photo in selected {
            let Some(record) = &photo.record else { continue };
            if photo.is_pending() || photo.is_video() {
                continue;
            }
            ops.extend(rotate_ops(&record.key, (photo.quarter_turns + turns) & 3));
        }
        if ops.is_empty() {
            return Ok(0);
        }
        self.library.app.edit_index_ops(&self.lib().index(), &ops)?;
        let with_sidecar: Vec<(Arc<Photo>, i64)> = selected
            .iter()
            .filter(|p| p.has_meta && p.record.is_some() && !p.is_pending() && !p.is_video())
            .map(|p| (p.clone(), (p.quarter_turns + turns) & 3))
            .collect();
        if !with_sidecar.is_empty() {
            self.sidecars.update_rotations(&with_sidecar)?;
        }
        Ok(ops.len() / 2)
    }

    /// Records whether the original is HDR on its record, once (a photo already checked is left alone).
    pub fn set_hdr(&self, photo: &Photo, hdr: bool) -> Result<()> {
        let Some(record) = &photo.record else { return Ok(()) };
        if photo.hdr_checked || photo.is_pending() {
            return Ok(());
        }
        let ops = vec![flag_op(&record.key, flag::HDR, hdr), flag_op(&record.key, flag::HDR_CHECKED, true)];
        self.library.app.edit_index_ops(&self.lib().index(), &ops)?;
        Ok(())
    }

    /// Marks or unmarks `selected` as favorites: one flag edit per record, all in one commit. A file
    /// with no record yet gets one made from its original first. Files still uploading are skipped.
    /// Returns how many were changed.
    pub fn set_favorite(&self, selected: &[Arc<Photo>], favorite: bool) -> Result<usize> {
        let mut ops = Vec::new();
        let mut without_record: Vec<Arc<Photo>> = Vec::new();
        let mut meta_updates: Vec<Arc<Photo>> = Vec::new();
        for photo in selected {
            if photo.favorite == favorite || photo.is_pending() {
                continue;
            }
            match &photo.record {
                None => without_record.push(photo.clone()),
                Some(record) => {
                    ops.push(flag_op(&record.key, flag::FAVOURITE, favorite));
                    if photo.has_meta {
                        meta_updates.push(photo.clone());
                    }
                }
            }
        }
        self.library.app.edit_index_ops(&self.lib().index(), &ops)?;
        let mut changed = ops.len();
        if !meta_updates.is_empty() {
            self.sidecars.update_ratings(&meta_updates, favorite)?;
        }
        if !without_record.is_empty() {
            changed += self.importer.create_records(&self.media, &without_record, favorite)?;
        }
        Ok(changed)
    }

    /// Makes `selected`, with every other photo of any stack one of them is already in, one stack
    /// shown by `cover`: each record gets the stack id (the cover's current one if it has one, else a
    /// new one) and the primary flag on the cover only, and each sidecar the same as Google Camera's
    /// burst properties, all in one commit. A photo with no sidecar gets a new one holding just that;
    /// one whose sidecar can't be read keeps it as it is. Photos still uploading or with no record
    /// are left out. Returns how many photos are in the stack, or 0 if fewer than two could be.
    pub fn stack_photos(&self, selected: &[Arc<Photo>], cover: &Photo) -> Result<usize> {
        let mut members: Vec<Arc<Photo>> = Vec::new();
        let mut seen = HashSet::new();
        for photo in selected {
            let group = self.library.stack_of(photo).unwrap_or_else(|| vec![photo.clone()]);
            for p in group {
                if p.record.is_some() && !p.is_pending() && seen.insert(p.key()) {
                    members.push(p);
                }
            }
        }
        if members.len() < 2 || !seen.contains(&cover.key()) {
            return Ok(0);
        }
        let id = cover.stack.clone().unwrap_or_else(bunkerli_core::vault::random_id);
        self.write_stack(&members, Some(&id), Some(&cover.key()))?;
        Ok(members.len())
    }

    /// Makes `cover` the photo its stack shows. Returns how many photos are in the stack, or 0 when
    /// it is not in one.
    pub fn set_stack_cover(&self, cover: &Arc<Photo>) -> Result<usize> {
        self.stack_photos(&[cover.clone()], cover)
    }

    /// Breaks up `photo`'s stack: every member's record loses the stack id and primary flag, and its
    /// sidecar the Google Camera burst properties, all in one commit. Photos with no sidecar don't
    /// get one. Returns how many photos were in the stack, or 0 when it is not in one.
    pub fn unstack_photos(&self, photo: &Photo) -> Result<usize> {
        let members: Vec<Arc<Photo>> = self.library.stack_of(photo).unwrap_or_default().into_iter().filter(|p| p.record.is_some() && !p.is_pending()).collect();
        if members.is_empty() {
            return Ok(0);
        }
        self.write_stack(&members, None, None)?;
        Ok(members.len())
    }

    /// Puts `members` in stack `stack_id` (none: in none) shown by `cover_key`, in the records and
    /// sidecars. Photos already that way are left as they are.
    fn write_stack(&self, members: &[Arc<Photo>], stack_id: Option<&str>, cover_key: Option<&str>) -> Result<()> {
        let mut ops: Vec<Value> = Vec::new();
        let scratch = self.library.scratch_directory()?;
        let result = (|| -> Result<()> {
            let mut uploads: Vec<UploadRequest> = Vec::new();
            for photo in members {
                let record = photo.record.as_ref().unwrap();
                let primary = Some(photo.key().as_str()) == cover_key;
                let same_stack = record.stack.as_deref() == stack_id;
                let same_primary = record.has(flag::STACK_PRIMARY) == primary;
                if !same_stack {
                    ops.push(set_field_op(&record.key, "stack", record.stack.clone().map(Value::String).unwrap_or(Value::Null), stack_id.map(|s| json!(s)).unwrap_or(Value::Null)));
                }
                if !same_primary {
                    ops.push(flag_op(&record.key, flag::STACK_PRIMARY, primary));
                }
                if !record.has(flag::STACK_CHECKED) {
                    ops.push(flag_op(&record.key, flag::STACK_CHECKED, true));
                }
                if same_stack && same_primary && photo.has_meta {
                    continue;
                }
                if !photo.has_meta && stack_id.is_none() {
                    continue;
                }
                let xml = if photo.has_meta {
                    match self.sidecars.read_raw(photo) {
                        Ok(x) => x,
                        Err(e) => {
                            log::debug!("could not read the sidecar of {}: {e}", photo.name());
                            None
                        }
                    }
                } else {
                    Some(build_xmp(&SidecarData::default()))
                };
                let Some(xml) = xml else { continue };
                let Some(patched) = with_stack(&xml, stack_id, primary) else { continue };
                let path = scratch.join(format!("{}.xmp", uploads.len()));
                std::fs::write(&path, patched)?;
                uploads.push(UploadRequest { parent_path: self.lib().meta(), name: meta_name_for(&record.id().to_string()), local_source_path: path.to_string_lossy().into_owned() });
                if !photo.has_meta {
                    ops.push(flag_op(&record.key, flag::XMP, true));
                }
            }
            if uploads.is_empty() {
                if !ops.is_empty() {
                    self.library.app.edit_index_ops(&self.lib().index(), &ops)?;
                }
            } else {
                futures_block(self.library.app.add_uploads(&uploads, UploadOptions { index_edits: vec![IndexEdits { index_path: self.lib().index(), ops: ops.clone() }], ..Default::default() }, None))?;
            }
            Ok(())
        })();
        self.library.discard(&scratch);
        result
    }

    /// Deletes `selected` from the library: the originals, their records, thumbnails, sidecars and
    /// face files in one commit, straight away; then their live clips and album entries, which need
    /// those folders read first, in a second. Earlier versions stay in the vault's history.
    /// Returns how to take it back ([`VaultApp::undo`]), none when a photo was still uploading.
    pub fn delete_photos(&self, selected: &[Arc<Photo>]) -> Result<Option<String>> {
        if selected.is_empty() {
            return Ok(None);
        }
        let app = &self.library.app;
        let before = app.local_root()?;
        let lib = self.lib();
        let names: Vec<String> = selected.iter().map(|p| p.name().to_string()).collect();
        let records: Vec<&PhotoRecord> = selected.iter().filter_map(|p| p.record.as_ref()).collect();
        let op = app.delete_across(
            &[
                (lib.root.clone(), names.clone()),
                (lib.thumbs(), records.iter().map(|r| r.thumb_name()).collect()),
                (lib.meta(), selected.iter().filter(|p| p.has_meta && p.record_id().is_some()).map(|p| meta_name_for(p.record_id().unwrap())).collect()),
            ],
            &[
                IndexEdits { index_path: lib.index(), ops: records.iter().map(|r| delete_record_op(&r.key)).collect() },
                IndexEdits { index_path: lib.dupes(), ops: records.iter().map(|r| delete_dupe_op(r.id())).collect() },
                IndexEdits { index_path: lib.search(), ops: records.iter().map(|r| delete_semantic_op(&r.key)).collect() },
                // A photo that was never analysed has no face record; deleting a key that is not there
                // changes nothing.
                IndexEdits { index_path: lib.faces_index(), ops: records.iter().map(|r| delete_faces_op(&r.key)).collect() },
            ],
        )?;
        let live_ids: HashSet<String> = selected.iter().filter(|p| p.live && p.record_id().is_some()).map(|p| p.record_id().unwrap().to_string()).collect();
        let mut companions: Vec<(Vec<String>, Vec<String>)> = Vec::new();
        if !live_ids.is_empty() {
            let items = self.best_effort(&lib.live())?;
            companions.push((lib.live(), items.into_iter().filter(|i| photo_id_of_live_clip(&i.name).is_some_and(|id| live_ids.contains(&id))).map(|i| i.name).collect()));
        }
        companions.extend(self.album_entries_named(&names)?);
        let non_empty: Vec<(Vec<String>, Vec<String>)> = companions.into_iter().filter(|(_, n)| !n.is_empty()).collect();
        let mut change = Change { ops: vec![op], removed: paths_in(&[(lib.root.clone(), names)]), ..Default::default() };
        if !non_empty.is_empty() {
            change.ops.push(app.delete_across(&non_empty, &[])?);
            change.removed.extend(paths_in(&non_empty).into_iter().filter(|p| !p.starts_with(&lib.live())));
        }
        if selected.iter().any(|p| p.is_pending()) {
            return Ok(None);
        }
        let ids = records.iter().map(|r| r.id().to_string()).collect();
        change.companions = Some(Companions { parent: lib.root.clone(), ids, files: true });
        app.offer_undo(before, change)
    }

    /// The entries in every album of this library for photos called `names`.
    fn album_entries_named(&self, names: &[String]) -> Result<Vec<(Vec<String>, Vec<String>)>> {
        let mut out = Vec::new();
        for album in self.library.view().albums.clone() {
            let path = self.lib().album_path(&album.name);
            let items = self.best_effort(&path)?;
            out.push((path, items.into_iter().filter(|i| names.contains(&i.name)).map(|i| i.name).collect()));
        }
        Ok(out)
    }

    fn best_effort(&self, path: &[String]) -> Result<Vec<BrowserItem>> {
        match futures_block(self.library.app.listing_for(path)) {
            Err(Error::Network(_)) => Ok(Vec::new()),
            other => other,
        }
    }

    /// Moves `selected` into the library `target` (the Archive, Hidden, or the main one) in one
    /// commit: each original with its record, thumbnail, sidecar, face file and live clip, keeping its
    /// item id. Their copies in this library's albums are removed afterwards, so nothing moved into
    /// Hidden stays visible in an album. Photos still uploading, with no record yet, or whose name is
    /// already taken in `target` by a different file are left where they are. A photo whose very file
    /// (same name, item id and hash) is already in `target` is not moved: its copy here is removed
    /// instead. Returns the keys of the photos that ended up in `target`, and how to take it back.
    ///
    /// `album_moves` and `moving_albums` are for moving whole albums with their photos.
    pub fn move_to_library(&self, selected: &[Arc<Photo>], target: &LibraryRef, album_moves: Vec<MoveSpec>, moving_albums: &BTreeSet<String>) -> Result<(Vec<String>, Option<String>)> {
        let lib = self.lib().clone();
        if *target == lib {
            return Ok((Vec::new(), None));
        }
        let app = self.library.app.clone();
        let before = app.local_root()?;
        let taken: HashMap<String, BrowserItem> = self.best_effort(&target.root)?.into_iter().map(|i| (i.name.clone(), i)).collect();
        let candidates: Vec<&Arc<Photo>> = selected.iter().filter(|p| p.record.is_some() && !p.is_pending()).collect();
        let moving: Vec<&Arc<Photo>> = candidates.iter().filter(|p| !taken.contains_key(p.name())).copied().collect();
        let already_there: Vec<&Arc<Photo>> = candidates.iter().filter(|p| same_file(p, taken.get(p.name()))).copied().collect();
        if !album_moves.is_empty() && moving.len() + already_there.len() != selected.len() {
            return Err(Error::Format("Some photos could not be moved. No albums were moved.".into()));
        }
        if moving.is_empty() && already_there.is_empty() && album_moves.is_empty() {
            return Ok((Vec::new(), None));
        }
        let leaving: Vec<&Arc<Photo>> = moving.iter().chain(already_there.iter()).copied().collect();
        let names: Vec<String> = leaving.iter().map(|p| p.name().to_string()).collect();
        let live_ids: HashSet<String> = leaving.iter().filter(|p| p.live && p.record_id().is_some()).map(|p| p.record_id().unwrap().to_string()).collect();
        let live_clips: Vec<String> = if live_ids.is_empty() {
            Vec::new()
        } else {
            self.best_effort(&lib.live())?.into_iter().filter(|i| photo_id_of_live_clip(&i.name).is_some_and(|id| live_ids.contains(&id))).map(|i| i.name).collect()
        };
        let face_ids: Vec<String> = leaving.iter().filter_map(|p| p.record_id().map(String::from)).collect();
        let face_payloads = app.store.read(|db| face_payloads(db, &lib.root.join("/"), &face_ids))?;
        let live_of_already_there = |name: &str| already_there.iter().any(|p| p.live && photo_id_of_live_clip(name).as_deref() == p.record_id());
        let mut moves: Vec<MoveSpec> = album_moves;
        for photo in &moving {
            let record = photo.record.as_ref().unwrap();
            moves.push(MoveSpec { source: [lib.root.clone(), vec![photo.name().to_string()]].concat(), destination: target.root.clone(), name: photo.name().to_string() });
            moves.push(MoveSpec { source: [lib.thumbs(), vec![record.thumb_name()]].concat(), destination: target.thumbs(), name: record.thumb_name() });
            if photo.has_meta {
                let meta = meta_name_for(record.id());
                moves.push(MoveSpec { source: [lib.meta(), vec![meta.clone()]].concat(), destination: target.meta(), name: meta });
            }
        }
        for name in &live_clips {
            if !live_of_already_there(name) {
                moves.push(MoveSpec { source: [lib.live(), vec![name.clone()]].concat(), destination: target.live(), name: name.clone() });
            }
        }
        let mut removals: Vec<Vec<String>> = Vec::new();
        for photo in &already_there {
            let record = photo.record.as_ref().unwrap();
            removals.push([lib.root.clone(), vec![photo.name().to_string()]].concat());
            removals.push([lib.thumbs(), vec![record.thumb_name()]].concat());
            if photo.has_meta {
                removals.push([lib.meta(), vec![meta_name_for(record.id())]].concat());
            }
        }
        for name in &live_clips {
            if live_of_already_there(name) {
                removals.push([lib.live(), vec![name.clone()]].concat());
            }
        }
        let records: Vec<&PhotoRecord> = moving.iter().map(|p| p.record.as_ref().unwrap()).collect();
        let removed_records: Vec<&PhotoRecord> = already_there.iter().map(|p| p.record.as_ref().unwrap()).collect();
        let leaving_records: Vec<&PhotoRecord> = records.iter().chain(removed_records.iter()).copied().collect();
        let mut change = Change {
            moved: moves.clone(),
            removed: removals.clone(),
            companions: Some(Companions { parent: lib.root.clone(), ids: leaving_records.iter().map(|r| r.id().to_string()).collect(), files: false }),
            // The background jobs may have written the last two there since.
            edits: vec![
                IndexEdits { index_path: target.index(), ops: records.iter().map(|r| delete_record_op(&r.key)).collect() },
                IndexEdits { index_path: target.faces_index(), ops: records.iter().map(|r| delete_faces_op(&r.key)).collect() },
                IndexEdits { index_path: target.dupes(), ops: records.iter().map(|r| delete_dupe_op(r.id())).collect() },
                IndexEdits { index_path: target.search(), ops: records.iter().map(|r| delete_semantic_op(&r.key)).collect() },
            ],
            ..Default::default()
        };
        change.ops.extend(app.move_across(
            moves,
            removals,
            &[
                IndexEdits { index_path: lib.index(), ops: leaving_records.iter().map(|r| delete_record_op(&r.key)).collect() },
                IndexEdits { index_path: target.index(), ops: records.iter().map(|r| create_record_op(r, None)).collect() },
                IndexEdits { index_path: lib.dupes(), ops: leaving_records.iter().map(|r| delete_dupe_op(r.id())).collect() },
                IndexEdits { index_path: lib.search(), ops: leaving_records.iter().map(|r| delete_semantic_op(&r.key)).collect() },
                IndexEdits { index_path: lib.faces_index(), ops: leaving_records.iter().map(|r| delete_faces_op(&r.key)).collect() },
                IndexEdits {
                    index_path: target.faces_index(),
                    ops: records.iter().filter_map(|r| face_payloads.get(r.id()).map(|p| create_faces_op(&r.key, p))).collect(),
                },
            ],
        )?);
        let mut album_entries: Vec<(Vec<String>, Vec<String>)> = Vec::new();
        for album in self.library.view().albums.clone() {
            if moving_albums.contains(&album.name) {
                continue;
            }
            let path = lib.album_path(&album.name);
            let items = self.best_effort(&path)?;
            album_entries.push((path, items.into_iter().filter(|i| names.contains(&i.name)).map(|i| i.name).collect()));
        }
        let non_empty: Vec<_> = album_entries.into_iter().filter(|(_, n)| !n.is_empty()).collect();
        if !non_empty.is_empty() {
            change.ops.push(app.delete_across(&non_empty, &[])?);
            change.removed.extend(paths_in(&non_empty));
        }
        let undo = app.offer_undo(before, change)?;
        Ok((leaving.iter().map(|p| p.key()).collect(), undo))
    }
}

fn paths_in(groups: &[(Vec<String>, Vec<String>)]) -> Vec<Vec<String>> {
    groups.iter().flat_map(|(parent, names)| names.iter().map(move |n| [parent.as_slice(), std::slice::from_ref(n)].concat())).collect()
}

fn same_file(photo: &Photo, there: Option<&BrowserItem>) -> bool {
    there.is_some_and(|t| t.pending_status.is_none() && t.id.is_some() && t.id == photo.original.id && t.hash.is_some() && t.hash.as_deref() == photo.hash())
}
