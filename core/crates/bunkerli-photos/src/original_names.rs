//! Names a library's originals by their item id (`original_name_for`), so photos that came with the
//! same name never become "IMG_1234 (2).jpg". The name a photo came with stays in its sidecar
//! (`bunkerli:OriginalFileName`); a photo whose sidecar lacks it gets its current name written there
//! first, so no name is lost.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use bunkerli_store::Result;

use super::flag;
use super::library::{ImportProgress, PhotoLibrary, futures_block};
use super::model::*;
use super::record::flag_op;
use super::sidecars::PhotoSidecars;
use super::xmp::{SidecarData, build_xmp, with_original_file_name};
use bunkerli_app::files::IndexEdits;
use bunkerli_app::kinds::MoveSpec;
use bunkerli_app::uploads::{UploadOptions, UploadRequest};

pub const NAMING_LABEL: &str = "Naming photos by id";

/// The originals that are not named by their id yet: a photo with an id, a record, nothing still
/// uploading and no move still queued (an earlier pass's rename the head does not show yet). A
/// file with no record has nowhere to keep its name and is left as it is.
pub fn photos_to_name(library: &PhotoLibrary) -> Result<Vec<Arc<Photo>>> {
    let queued = bunkerli_app::kinds::queued_move_sources(&library.app.store)?;
    let root = &library.lib.root;
    Ok(library
        .view()
        .photos
        .iter()
        .filter(|p| !p.is_pending() && p.record.is_some())
        .filter(|p| p.original.id.as_deref().is_some_and(|id| p.name() != original_name_for(id, p.name())))
        .filter(|p| !queued.contains(&[root.as_slice(), &[p.name().to_string()]].concat()))
        .cloned()
        .collect())
}

pub struct OriginalNames {
    sidecars: Arc<PhotoSidecars>,
    started: AtomicBool,
}

impl OriginalNames {
    pub fn new(sidecars: Arc<PhotoSidecars>) -> Arc<OriginalNames> {
        Arc::new(OriginalNames { sidecars, started: AtomicBool::new(false) })
    }

    fn library(&self) -> &Arc<PhotoLibrary> {
        &self.sidecars.library
    }

    /// Starts, once per session, the pass that names this library's originals by id.
    pub fn name_once(self: &Arc<Self>) {
        if self.started.load(Ordering::SeqCst) || self.library().import_progress().is_some() || photos_to_name(self.library()).map_or(true, |p| p.is_empty()) {
            return;
        }
        self.started.store(true, Ordering::SeqCst);
        let me = self.clone();
        std::thread::spawn(move || match me.name_by_id(&|| me.library().is_disposed()) {
            Ok(n) => log::info!("named {n} original(s) in {} by id", me.library().lib.name),
            Err(e) => log::warn!("could not name the originals of {} by id: {e}", me.library().lib.name),
        });
    }

    /// Renames every original in `photos_to_name` to `<id><ext>`, and its entries in this library's
    /// albums with it, in one batch: each rename is queued as it is worked out (so the library shows
    /// it at once) and the batch is committed once at the end. Moves keep ids and content, so the
    /// only uploads are sidecars that lacked the name. A photo whose sidecar can't be read is left
    /// for the next run. Returns how many were renamed.
    pub fn name_by_id(&self, is_cancelled: &(dyn Fn() -> bool + Sync)) -> Result<usize> {
        let todo = photos_to_name(self.library())?;
        if todo.is_empty() {
            return Ok(0);
        }
        let library = self.library();
        let (app, lib) = (library.app.clone(), library.lib.clone());
        let mut in_albums: HashMap<String, Vec<Vec<String>>> = HashMap::new();
        for album in library.view().albums.clone() {
            let path = lib.album_path(&album.name);
            for item in futures_block(app.listing_for(&path))? {
                in_albums.entry(item.name).or_default().push(path.clone());
            }
        }
        let scratch = library.scratch_directory()?;
        library.set_import_progress(Some(ImportProgress { done: 0, total: todo.len() }), Some(NAMING_LABEL), true);
        let batch = app.open_upload_batch(None, None)?;
        let (next, done, renamed) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
        let failed: Mutex<Option<bunkerli_store::Error>> = Mutex::new(None);
        let workers = bunkerli_core::power::parallelism(8).max(1);
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::SeqCst);
                        if i >= todo.len() || is_cancelled() || failed.lock().unwrap().is_some() {
                            return;
                        }
                        let photo = &todo[i];
                        let attempt = (|| -> Result<()> {
                            let id = photo.original.id.as_deref().unwrap();
                            let record = photo.record.as_ref().unwrap();
                            let new_name = original_name_for(id, photo.name());
                            let xml = if photo.has_meta { self.sidecars.read_raw(photo)? } else { None };
                            let patched = match &xml {
                                Some(xml) if super::xmp::parse_xmp_summary(xml).is_some_and(|s| s.original_file_name.is_some()) => None,
                                Some(xml) => Some(with_original_file_name(xml, photo.name()).ok_or_else(|| bunkerli_store::Error::Format(format!("the sidecar of {} could not be read", photo.name())))?),
                                None if photo.has_meta => return Err(bunkerli_store::Error::Format(format!("the sidecar of {} is not on the server yet", photo.name()))),
                                None => Some(build_xmp(&SidecarData { original_file_name: Some(photo.name().into()), ..Default::default() })),
                            };
                            if let Some(text) = patched {
                                let path = scratch.join(meta_name_for(record.id()));
                                std::fs::write(&path, text)?;
                                let upload = UploadRequest { parent_path: lib.meta(), name: meta_name_for(record.id()), local_source_path: path.to_string_lossy().into_owned() };
                                futures_block(app.add_uploads(&[upload], UploadOptions::default(), Some(&batch)))?;
                                if !photo.has_meta {
                                    app.add_index_edits(&batch, &IndexEdits { index_path: lib.index(), ops: vec![flag_op(&record.key, flag::XMP, true)] })?;
                                }
                            }
                            let mut moves = vec![MoveSpec { source: [lib.root.clone(), vec![photo.name().into()]].concat(), destination: lib.root.clone(), name: new_name.clone() }];
                            for album in in_albums.get(photo.name()).into_iter().flatten() {
                                moves.push(MoveSpec { source: [album.clone(), vec![photo.name().into()]].concat(), destination: album.clone(), name: new_name.clone() });
                            }
                            app.add_batch_moves(&batch, moves)
                        })();
                        match attempt {
                            Ok(()) => {
                                renamed.fetch_add(1, Ordering::SeqCst);
                            }
                            Err(e @ bunkerli_store::Error::Format(_)) => log::debug!("{}: not named by id: {e}", photo.name()),
                            Err(e) => {
                                failed.lock().unwrap().get_or_insert(e);
                            }
                        }
                        let d = done.fetch_add(1, Ordering::SeqCst) + 1;
                        library.set_import_progress(Some(ImportProgress { done: d, total: todo.len() }), None, d % 10 == 0 || d == todo.len());
                    }
                });
            }
        });
        let closed = app.close_batch(&batch);
        library.set_import_progress(None, Some("Preparing"), true);
        library.discard(&scratch);
        if let Some(e) = failed.into_inner().unwrap() {
            return Err(e);
        }
        closed?;
        Ok(renamed.load(Ordering::SeqCst))
    }
}
