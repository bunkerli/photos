//! What a photo's XMP sidecar says and keeping it in step (`photo_sidecars.dart`): reading it for
//! the viewer and captions, the pass that copies location and stack from sidecars into the records
//! of photos imported before the records kept them, and patching a sidecar when the photo's
//! rotation or favorite changes.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use bunkerli_core::network::Priority;
use bunkerli_core::roots::placeholder::is_placeholder;
use bunkerli_store::Result;

use super::library::{ImportProgress, INDEXING_LABEL, PhotoLibrary, futures_block, photo_needs_sidecar_read};
use super::model::*;
use super::record::*;
use super::xmp::*;
use super::{flag, is_valid_coordinate};
use bunkerli_app::files::IndexEdits;
use bunkerli_app::previews::PrepareOptions;
use bunkerli_app::uploads::{UploadOptions, UploadRequest};
use bunkerli_app::vault::VaultApp;

/// The raw XMP sidecar of the photo with `photo_id` in `lib`, or none if it has none; fails if it
/// can't be read.
pub fn read_sidecar_xml(app: &VaultApp, lib: &LibraryRef, photo_id: &str) -> Result<Option<String>> {
    let name = meta_name_for(photo_id);
    let entry = futures_block(app.lookup_local(&[lib.meta(), vec![name.clone()]].concat()))?;
    let Some(entry) = entry else { return Ok(None) };
    let Some(hash) = entry["hash"].as_str() else { return Ok(None) };
    if is_placeholder(hash) {
        return Ok(None);
    }
    let path = app.previews.prepare_preview(hash, &name, &PrepareOptions { small: true, ..Default::default() })?;
    Ok(Some(std::fs::read_to_string(path)?))
}

pub struct PhotoSidecars {
    pub library: Arc<PhotoLibrary>,
    summaries: Mutex<HashMap<String, Option<XmpSummary>>>,
    stacks_indexed: std::sync::atomic::AtomicBool,
}

impl PhotoSidecars {
    pub fn new(library: Arc<PhotoLibrary>) -> PhotoSidecars {
        PhotoSidecars { library, summaries: Mutex::new(HashMap::new()), stacks_indexed: std::sync::atomic::AtomicBool::new(false) }
    }

    fn app(&self) -> &Arc<VaultApp> {
        &self.library.app
    }

    fn lib(&self) -> &LibraryRef {
        &self.library.lib
    }

    /// Photos with a sidecar whose record does not say whether it has a location yet: what an
    /// `index_details` pass would read for them.
    pub fn unindexed_locations(&self) -> usize {
        self.library
            .view()
            .photos
            .iter()
            .filter(|p| p.has_meta && !p.geo_checked && p.thumb.as_ref().is_some_and(|t| t.pending_status.is_none()) && !p.is_pending())
            .count()
    }

    /// What the photo's sidecar says (description, place, camera, people, tags), or none if it has
    /// none or it is not on the server yet. Read with a direct path lookup, not a listing.
    pub fn summary(&self, photo: &Photo, priority: Priority) -> Option<XmpSummary> {
        let photo_id = photo.record_id()?;
        if !photo.has_meta {
            return None;
        }
        let name = meta_name_for(photo_id);
        let entry = futures_block(self.app().lookup_local(&[self.lib().meta(), vec![name.clone()]].concat())).ok()??;
        let hash = entry["hash"].as_str()?.to_string();
        if is_placeholder(&hash) {
            return None;
        }
        if let Some(cached) = self.summaries.lock().unwrap().get(&hash).cloned() {
            if priority == Priority::High {
                let _ = self.app().previews.prepare_preview(&hash, &name, &PrepareOptions { small: true, priority: Some(priority), ..Default::default() });
            }
            return cached;
        }
        let path = self.app().previews.prepare_preview(&hash, &name, &PrepareOptions { small: true, priority: Some(priority), ..Default::default() }).ok()?;
        let summary = parse_xmp_summary(&std::fs::read_to_string(path).ok()?);
        self.summaries.lock().unwrap().insert(hash, summary.clone());
        summary
    }

    /// The name to show for one photo: the name it came with, from its sidecar, else its file's name.
    pub fn shown_name(&self, photo: &Photo, priority: Priority) -> String {
        self.summary(photo, priority).and_then(|s| s.original_file_name).unwrap_or_else(|| photo.name().to_string())
    }

    /// Reads a photo's sidecar: none if it has none on the server, an error if it could not be read.
    pub fn read(&self, photo: &Photo) -> Result<Option<XmpSummary>> {
        Ok(self.read_raw(photo)?.and_then(|xml| parse_xmp_summary(&xml)))
    }

    /// The sidecar's raw XML, for `read` and for the in-place patches (which need the whole
    /// document, not just what `parse_xmp_summary` reads back out).
    pub fn read_raw(&self, photo: &Photo) -> Result<Option<String>> {
        match photo.record_id() {
            Some(id) => read_sidecar_xml(self.app(), self.lib(), id),
            None => Ok(None),
        }
    }

    /// Starts, once per session, the `index_details` pass that finds the stacks of photos imported
    /// before stacks were kept in the records.
    pub fn index_stacks_once(self: &Arc<Self>, needed: bool) {
        if self.stacks_indexed.load(Ordering::SeqCst) || self.library.import_progress().is_some() || !needed {
            return;
        }
        self.stacks_indexed.store(true, Ordering::SeqCst);
        let me = self.clone();
        std::thread::spawn(move || {
            if let Err(e) = me.index_details(&|| me.library.is_disposed()) {
                log::warn!("could not index the stacks of {}: {e}", me.lib().name);
            }
        });
    }

    /// One-time pass for photos imported before locations and stacks were kept in the records:
    /// reads each photo's sidecar and sets its record's location and stack (or marks that it has
    /// none). The edits are held in one batch, so the whole pass is a single version. Only records
    /// not yet marked are touched, so an interrupted pass carries on where it stopped. Returns how
    /// many were given a location.
    pub fn index_details(&self, is_cancelled: &(dyn Fn() -> bool + Sync)) -> Result<usize> {
        let todo: Vec<Arc<Photo>> = self.library.view().photos.iter().filter(|p| photo_needs_sidecar_read(p, true)).cloned().collect();
        if todo.is_empty() {
            return Ok(0);
        }
        self.library.set_import_progress(Some(ImportProgress { done: 0, total: todo.len() }), Some(INDEXING_LABEL), true);
        let commit = self.app().open_upload_batch(None, None)?;
        let next = AtomicUsize::new(0);
        let done = AtomicUsize::new(0);
        let found = AtomicUsize::new(0);
        let workers = bunkerli_core::power::parallelism(8).max(1);
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::SeqCst);
                        if i >= todo.len() || is_cancelled() {
                            return;
                        }
                        let photo = &todo[i];
                        let mut ops: Vec<serde_json::Value> = Vec::new();
                        let attempt = (|| -> Result<()> {
                            let summary = self.read(photo)?;
                            let record = photo.record.as_ref().unwrap();
                            if !photo.geo_checked {
                                if let Some(s) = summary.as_ref().filter(|s| is_valid_coordinate(s.latitude, s.longitude)) {
                                    found.fetch_add(1, Ordering::SeqCst);
                                    ops.push(set_field_op(
                                        &record.key,
                                        "loc",
                                        record.location().map(|l| serde_json::json!(l)).unwrap_or(serde_json::Value::Null),
                                        serde_json::json!([to_e4(s.latitude.unwrap()), to_e4(s.longitude.unwrap())]),
                                    ));
                                }
                                ops.push(flag_op(&record.key, flag::GEO_CHECKED, true));
                            }
                            if !photo.stack_checked {
                                if let Some(stack) = summary.as_ref().and_then(|s| s.stack_id.clone()) {
                                    ops.push(set_field_op(&record.key, "stack", serde_json::Value::Null, serde_json::json!(stack)));
                                    if summary.as_ref().is_some_and(|s| s.stack_primary) {
                                        ops.push(flag_op(&record.key, flag::STACK_PRIMARY, true));
                                    }
                                }
                                ops.push(flag_op(&record.key, flag::STACK_CHECKED, true));
                            }
                            Ok(())
                        })();
                        if let Err(e) = attempt {
                            ops.clear();
                            log::debug!("could not read the sidecar of {}: {e}", photo.name());
                        }
                        if !ops.is_empty() {
                            let _ = self.app().add_index_edits(&commit, &IndexEdits { index_path: self.lib().index(), ops });
                        }
                        let d = done.fetch_add(1, Ordering::SeqCst) + 1;
                        self.library.set_import_progress(Some(ImportProgress { done: d, total: todo.len() }), None, d % 10 == 0 || d == todo.len());
                    }
                });
            }
        });
        let closed = self.app().close_batch(&commit);
        self.library.set_import_progress(None, Some("Preparing"), true);
        closed?;
        Ok(found.load(Ordering::SeqCst))
    }

    fn write_sidecars(&self, uploads: Vec<UploadRequest>) -> Result<()> {
        if !uploads.is_empty() {
            futures_block(async { self.app().add_uploads(&uploads, UploadOptions::default(), None).await.map(|_| ()) })?;
        }
        Ok(())
    }

    /// Keeps each photo's sidecar in step with its rotation (see `with_rotation`), as
    /// `update_ratings` does for the rating: best-effort, the record already holds it.
    pub fn update_rotations(&self, photos: &[(Arc<Photo>, i64)]) -> Result<()> {
        let scratch = self.library.scratch_directory()?;
        let mut uploads = Vec::new();
        for (photo, turns) in photos {
            let attempt = (|| -> Result<Option<UploadRequest>> {
                let Some(xml) = self.read_raw(photo)? else { return Ok(None) };
                let id = photo.record_id().unwrap();
                let Some(patched) = with_rotation(&xml, *turns) else { return Ok(None) };
                let path = scratch.join(format!("{id}.xmp"));
                std::fs::write(&path, patched)?;
                Ok(Some(UploadRequest { parent_path: self.lib().meta(), name: meta_name_for(id), local_source_path: path.to_string_lossy().into_owned() }))
            })();
            match attempt {
                Ok(Some(u)) => uploads.push(u),
                Ok(None) => {}
                Err(e) => log::debug!("could not update the sidecar rotation of {}: {e}", photo.name()),
            }
        }
        let result = self.write_sidecars(uploads);
        self.library.discard(&scratch);
        result
    }

    /// Keeps each photo's sidecar rating in step with its favorite flag, which otherwise only ever
    /// lives in the photo's record, so a sidecar read (or exported) any other way still shows it.
    /// Turning favorite on always writes a 5-star rating; turning it off only clears the rating when
    /// it's exactly 5, since that's the one value ambiguous with a favorite-derived one. Best-effort.
    pub fn update_ratings(&self, photos: &[Arc<Photo>], favorite: bool) -> Result<()> {
        let scratch = self.library.scratch_directory()?;
        let mut uploads = Vec::new();
        for photo in photos {
            let attempt = (|| -> Result<Option<UploadRequest>> {
                let Some(xml) = self.read_raw(photo)? else { return Ok(None) };
                if !favorite && parse_xmp_summary(&xml).and_then(|s| s.rating) != Some(5) {
                    return Ok(None);
                }
                let id = photo.record_id().unwrap();
                let Some(patched) = with_rating(&xml, if favorite { Some(5) } else { None }) else { return Ok(None) };
                let path = scratch.join(format!("{id}.xmp"));
                std::fs::write(&path, patched)?;
                Ok(Some(UploadRequest { parent_path: self.lib().meta(), name: meta_name_for(id), local_source_path: path.to_string_lossy().into_owned() }))
            })();
            match attempt {
                Ok(Some(u)) => uploads.push(u),
                Ok(None) => {}
                Err(e) => log::debug!("could not update the sidecar rating of {}: {e}", photo.name()),
            }
        }
        let result = self.write_sidecars(uploads);
        self.library.discard(&scratch);
        result
    }
}
