//! Brings files into one library (`import/library_importer.dart`): adds picked or dropped files,
//! makes the thumbnail and record of a file that has none, and repairs missing thumbnails. The
//! library keeps what screens show (its photos and progress); everything about getting files in
//! lives here.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use bunkerli_core::vault::{Op, random_id};
use bunkerli_store::{Error, Result};
use serde_json::{Value, json};

use super::capture_time::{CaptureInputs, DateSource, resolve_capture_time};
use super::duplicate_check::{DuplicateChecker, DuplicateVerdict, PhotoMetadata, describe_conflict};
use super::library::{ImportProgress, PhotoLibrary, futures_block};
use super::model::*;
use super::record::*;
use super::xmp::{SidecarData, build_xmp};
use super::{flag, is_media_file, is_valid_coordinate, is_video_file};
use bunkerli_app::files::IndexEdits;
use bunkerli_app::thumbnailer::{PLACEHOLDER_THUMBNAIL, render_thumbnail};
use bunkerli_app::uploads::{UploadOptions, UploadRequest, file_times};

/// Looks for faces in a photo as it is imported, while its original is on disk.
pub trait FaceImportHook: Send + Sync {
    fn detect_for_import(&self, source_path: &str) -> Option<Vec<u8>>;
}

/// Makes a photo's search vector as it is imported.
pub trait SemanticImportHook: Send + Sync {
    fn import_enabled(&self) -> bool;
    fn embed_for_import(&self, thumbnail_path: &str, thumbnail_hash: &str) -> Option<Vec<u8>>;
}

#[derive(Clone, Debug, Default)]
pub struct PhotoImportOutcome {
    pub added: usize,
    /// Skipped because the same bytes with no conflicting metadata are already in the vault.
    pub already_there: usize,
    pub not_photos: usize,
    pub failed: Vec<String>,
    /// One line per file refused because the same bytes are already in the vault with different
    /// metadata.
    pub conflicts: Vec<String>,
}

/// What `record_uploads` makes of a photo.
pub struct RecordUploads {
    pub uploads: Vec<UploadRequest>,
    pub metadata: PhotoMetadata,
    pub record_op: Value,
    pub duplicate_op: Option<Value>,
    pub semantic_op: Option<Value>,
    pub faces_op: Option<Value>,
}

#[derive(Clone)]
pub struct ImportSource {
    pub name: String,
    pub path: String,
}

#[derive(Clone, Copy, Default)]
struct RecordOptions {
    favorite: bool,
    live: bool,
    enrich: bool,
}

pub struct LibraryImporter {
    pub library: Arc<PhotoLibrary>,
    pub faces: Option<Arc<dyn FaceImportHook>>,
    pub semantic: Option<Arc<dyn SemanticImportHook>>,
    pub low_power_mode: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Whether finding duplicates is on (`localSettings.duplicates.enabled`).
    pub duplicates_enabled: Arc<dyn Fn() -> bool + Send + Sync>,
}

fn modified_ms(path: &str) -> i64 {
    file_times(path).0.unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0))
}

impl LibraryImporter {
    pub fn new(library: Arc<PhotoLibrary>) -> LibraryImporter {
        LibraryImporter { library, faces: None, semantic: None, low_power_mode: Arc::new(|| false), duplicates_enabled: Arc::new(|| true) }
    }

    fn lib(&self) -> &LibraryRef {
        &self.library.lib
    }

    fn thumbnailer(&self) -> Option<Arc<dyn bunkerli_app::thumbnailer::Thumbnailer>> {
        self.library.app.host.thumbnailer.lock().unwrap().clone()
    }

    /// Makes a photo's companion files and its record: the thumbnail `.thumbs/<id>.thumb` (a JPEG of
    /// the picture, or a placeholder if nothing can draw it), its XMP sidecar in `.meta`, and the
    /// edit that adds its record (capture time, flags, location) to the library's photo index, to be
    /// queued with them. The capture time is worked out from what the file says, then its name, then
    /// `modified`. `id` is the original's item id, which keys the record.
    #[allow(clippy::too_many_arguments)]
    fn record_uploads(&self, photo_name: &str, original_name: &str, id: &str, source_path: &str, scratch_path: &str, modified: Option<i64>, options: RecordOptions) -> Result<RecordUploads> {
        let host = self.thumbnailer();
        let thumb_path = format!("{scratch_path}.thumb");
        let result = render_thumbnail(host.as_ref(), source_path, &thumb_path, is_video_file(photo_name));
        if result.path.is_none() {
            std::fs::write(&thumb_path, PLACEHOLDER_THUMBNAIL)?;
        }
        let resolved = resolve_capture_time(&CaptureInputs {
            embedded: result.embedded.wall,
            file_name: Some(original_name),
            modified: result.embedded.instant.or(modified),
            ..Default::default()
        });
        let sidecar = SidecarData {
            wall_ms: Some(resolved.wall_ms),
            offset_minutes: resolved.offset_minutes,
            source: "import".into(),
            date_source: Some(resolved.source.label().into()),
            imported_at_utc_ms: Some(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)),
            original_file_name: Some(original_name.into()),
            duration_seconds: result.duration_seconds,
            latitude: result.latitude,
            longitude: result.longitude,
            // A favorite always reads back as a 5-star rating: the common XMP field every other
            // tool already understands, rather than a `bunkerli:`-only flag.
            rating: if options.favorite { Some(5) } else { None },
            ..Default::default()
        };
        let meta_path = format!("{scratch_path}.xmp");
        std::fs::write(&meta_path, build_xmp(&sidecar))?;
        let may_enrich = options.enrich && !bunkerli_core::power::conserving() && !(self.low_power_mode)();
        let video = is_video_file(photo_name);
        let faces_payload = if !may_enrich || video { None } else { self.faces.as_ref().and_then(|f| f.detect_for_import(source_path)) };
        let key = photo_record_key(resolved.wall_ms, id);
        let mut semantic_op = None;
        if may_enrich && !video {
            if let Some(hook) = self.semantic.as_ref().filter(|h| h.import_enabled()) {
                let thumbnail_path = result.path.clone().unwrap_or_else(|| thumb_path.clone());
                let hashed = self.library.app.session.engine().batch().hash_file(Path::new(&thumbnail_path), &Op::default());
                match hashed {
                    Ok(h) => {
                        if let Some(payload) = hook.embed_for_import(&thumbnail_path, &h.hash) {
                            semantic_op = Some(super::semantic::create_semantic_op(&key, &h.hash, &payload));
                        }
                    }
                    Err(e) => log::warn!("could not enrich semantic search during import: {e}"),
                }
            }
        }
        let mut duplicate_op = None;
        if may_enrich && !video && (self.duplicates_enabled)() {
            match bunkerli_core::phash::hash_file(result.path.as_deref().unwrap_or(&thumb_path)) {
                Ok(h) => {
                    let (w, hh) = (h.width, h.height);
                    let hash = format!("{:016x}", h.hash);
                    duplicate_op = Some(if w < 8 || hh < 8 { create_dupe_op(id, None, None, None) } else { create_dupe_op(id, Some(&hash), None, None) });
                }
                Err(e) => log::debug!("could not enrich duplicate hash during import: {e}"),
            }
        }
        let metadata = PhotoMetadata {
            captured: Some(resolved.wall_ms),
            captured_from_metadata: resolved.source == DateSource::FileMetadata,
            latitude: result.latitude,
            longitude: result.longitude,
            rating: if options.favorite { Some(5) } else { None },
            ..Default::default()
        };
        let located = is_valid_coordinate(result.latitude, result.longitude);
        let record = PhotoRecord {
            key: key.clone(),
            flags: (if options.favorite { flag::FAVOURITE } else { 0 })
                | (if options.live { flag::LIVE } else { 0 })
                | flag::XMP
                | flag::WALL_CLOCK
                | flag::GEO_CHECKED
                | flag::STACK_CHECKED,
            thumb: None,
            lat_e4: if located { result.latitude.map(to_e4) } else { None },
            lon_e4: if located { result.longitude.map(to_e4) } else { None },
            stack: None,
        };
        let thumb_name = thumb_file_name_for(id);
        let uploads = vec![
            UploadRequest { parent_path: self.lib().thumbs(), name: thumb_name.clone(), local_source_path: result.path.clone().unwrap_or(thumb_path) },
            UploadRequest { parent_path: self.lib().meta(), name: meta_name_for(id), local_source_path: meta_path },
        ];
        let thumb_target: Vec<String> = [self.lib().thumbs(), vec![thumb_name]].concat();
        Ok(RecordUploads {
            uploads,
            metadata,
            record_op: create_record_op(&record, Some(&thumb_target)),
            duplicate_op,
            semantic_op,
            faces_op: faces_payload.map(|p| create_faces_op(&key, &p)),
        })
    }

    /// Adds `sources` to the library: each becomes a file with a thumbnail record beside it, all
    /// queued as one batch and so one version, named by its new item id (`original_name_for`) with its
    /// own name kept in its sidecar. A file whose bytes are already in any library (but Hidden) with no conflicting metadata; one
    /// that disagrees with the copy already there is reported in `conflicts` and not added. Once
    /// `is_cancelled` says so, no more files are taken on; those already read are still added.
    pub fn import_photos(&self, sources: &[ImportSource], is_cancelled: &(dyn Fn() -> bool + Sync)) -> Result<PhotoImportOutcome> {
        let mut out = PhotoImportOutcome::default();
        let mut accepted: Vec<(String, String)> = Vec::new();
        for source in sources {
            if !is_media_file(&source.name) {
                out.not_photos += 1;
                continue;
            }
            if let Err(e) = std::fs::metadata(&source.path) {
                out.failed.push(format!("{}: {e}", source.name));
                continue;
            }
            accepted.push((source.path.clone(), source.name.clone()));
        }
        if accepted.is_empty() {
            return Ok(out);
        }
        let scratch = self.library.scratch_directory()?;
        let result = self.import_accepted(&accepted, &scratch, is_cancelled, &mut out);
        self.library.set_import_progress(None, None, true);
        self.library.discard(&scratch);
        result?;
        Ok(out)
    }

    fn import_accepted(&self, accepted: &[(String, String)], scratch: &Path, is_cancelled: &(dyn Fn() -> bool + Sync), out: &mut PhotoImportOutcome) -> Result<()> {
        let lib = self.lib().clone();
        self.library.set_import_progress(Some(ImportProgress { done: 0, total: accepted.len() }), None, true);
        let app = self.library.app.clone();
        let checker = futures_block_unit(DuplicateChecker::load(app.clone(), &lib));
        struct Shared {
            uploads: Vec<UploadRequest>,
            thumb_uploads: Vec<UploadRequest>,
            record_edits: Vec<(String, IndexEdits)>,
            item_ids: HashMap<String, String>,
            bundles: HashMap<String, String>,
            already_there: usize,
            conflicts: Vec<String>,
            staged: usize,
        }
        let shared = Mutex::new(Shared { uploads: vec![], thumb_uploads: vec![], record_edits: vec![], item_ids: HashMap::new(), bundles: HashMap::new(), already_there: 0, conflicts: vec![], staged: 0 });
        let next = AtomicUsize::new(0);
        let done = AtomicUsize::new(0);
        let workers = bunkerli_core::power::parallelism(3);
        let cancel_op = Op::default();
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        let index = next.fetch_add(1, Ordering::SeqCst);
                        if index >= accepted.len() || is_cancelled() {
                            return;
                        }
                        let (path, original) = &accepted[index];
                        let same = checker.same_content(path, &cancel_op).unwrap_or((None, Vec::new()));
                        if same.1.is_empty() {
                            let size = std::fs::metadata(path).map(|m| m.len() as i64).unwrap_or(0);
                            checker.remember(path, size, original, same.0.clone());
                        }
                        let id = random_id();
                        let name = &original_name_for(&id, original);
                        let records = match self.record_uploads(
                            name,
                            original,
                            &id,
                            path,
                            &scratch.join(index.to_string()).to_string_lossy(),
                            Some(modified_ms(path)),
                            RecordOptions { enrich: true, ..Default::default() },
                        ) {
                            Ok(r) => r,
                            Err(e) => {
                                shared.lock().unwrap().conflicts.push(format!("{original}: {e}"));
                                continue;
                            }
                        };
                        let verdict = if same.1.is_empty() { None } else { Some(checker.judge(&same.1, &records.metadata)) };
                        let mut s = shared.lock().unwrap();
                        match verdict {
                            Some(DuplicateVerdict::Duplicate(_)) => s.already_there += 1,
                            Some(DuplicateVerdict::Conflict(known, fields)) => s.conflicts.push(describe_conflict(&known, &fields, original)),
                            None => {
                                let original_key = [lib.root.as_slice(), std::slice::from_ref(name)].concat().join("/");
                                s.uploads.push(UploadRequest { parent_path: lib.root.clone(), name: name.clone(), local_source_path: path.clone() });
                                s.item_ids.insert(original_key.clone(), id.clone());
                                for u in &records.uploads {
                                    s.bundles.insert([u.parent_path.as_slice(), std::slice::from_ref(&u.name)].concat().join("/"), id.clone());
                                }
                                s.bundles.insert(original_key, id.clone());
                                s.thumb_uploads.extend(records.uploads);
                                s.record_edits.push((id.clone(), IndexEdits { index_path: lib.index(), ops: vec![records.record_op] }));
                                if let Some(op) = records.duplicate_op {
                                    s.record_edits.push((id.clone(), IndexEdits { index_path: lib.dupes(), ops: vec![op] }));
                                }
                                if let Some(op) = records.faces_op {
                                    s.record_edits.push((id.clone(), IndexEdits { index_path: lib.faces_index(), ops: vec![op] }));
                                }
                                if let Some(op) = records.semantic_op {
                                    s.record_edits.push((id.clone(), IndexEdits { index_path: lib.search(), ops: vec![op] }));
                                }
                                s.staged += 1;
                            }
                        }
                        drop(s);
                        let d = done.fetch_add(1, Ordering::SeqCst) + 1;
                        self.library.set_import_progress(Some(ImportProgress { done: d, total: accepted.len() }), None, true);
                    }
                });
            }
        });
        let s = shared.into_inner().unwrap();
        out.already_there += s.already_there;
        out.conflicts.extend(s.conflicts);
        let mut all = s.uploads.clone();
        all.extend(s.thumb_uploads.clone());
        let previews: HashSet<String> = s.uploads.iter().map(|u| u.local_source_path.clone()).collect();
        let unreadable = futures_block(app.add_uploads(
            &all,
            UploadOptions { item_ids: s.item_ids, bundles: s.bundles, bundled_index_edits: s.record_edits, previews, ..Default::default() },
            None,
        ))?;
        out.added = s.staged.saturating_sub(unreadable.len());
        out.failed.extend(unreadable);
        log::debug!("imported {} file(s) into {}, {} thumbnail(s), {} skipped as duplicates", s.staged, lib.name, s.thumb_uploads.len(), accepted.len() - s.staged);
        Ok(())
    }

    /// Makes records (and thumbnails) for files that have none, from their originals. A file with no
    /// item id cannot have a record and is left out.
    pub fn create_records(&self, media: &super::media::PhotoMedia, missing: &[Arc<Photo>], favorite: bool) -> Result<usize> {
        let scratch = self.library.scratch_directory()?;
        let result = (|| -> Result<usize> {
            let mut uploads = Vec::new();
            let mut bundles = HashMap::new();
            let mut edits: Vec<(String, IndexEdits)> = Vec::new();
            for (i, photo) in missing.iter().enumerate() {
                let Some(id) = photo.original.id.clone() else { continue };
                let attempt = (|| -> Result<()> {
                    let source = media.original_file(photo)?;
                    let records = self.record_uploads(
                        photo.name(),
                        photo.name(),
                        &id,
                        &source.to_string_lossy(),
                        &scratch.join(i.to_string()).to_string_lossy(),
                        None,
                        RecordOptions { favorite, live: photo.live, enrich: false },
                    )?;
                    let bundle = format!("record:{id}");
                    for u in &records.uploads {
                        bundles.insert([u.parent_path.as_slice(), std::slice::from_ref(&u.name)].concat().join("/"), bundle.clone());
                    }
                    uploads.extend(records.uploads);
                    edits.push((bundle, IndexEdits { index_path: self.lib().index(), ops: vec![records.record_op] }));
                    Ok(())
                })();
                if let Err(e) = attempt {
                    log::warn!("could not make a thumbnail record for {}: {e}", photo.name());
                }
            }
            if uploads.is_empty() {
                return Ok(0);
            }
            futures_block(self.library.app.add_uploads(&uploads, UploadOptions { bundles, bundled_index_edits: edits.clone(), ..Default::default() }, None))?;
            Ok(edits.len())
        })();
        self.library.discard(&scratch);
        result
    }

    /// Makes a thumbnail for every photo and video that has none from its original, downloaded for
    /// the purpose, and queues them all in one upload batch, so the whole repair is one version. A
    /// photo with a record gets its `thumb` pointed at the new file; one without gets a record made
    /// as an import would, keeping a sidecar it already has. Each photo's files and record form one
    /// bundle: they land together or not at all. Returns how many were queued.
    pub fn regenerate_missing_thumbnails(&self, media: &super::media::PhotoMedia, is_cancelled: &(dyn Fn() -> bool + Sync)) -> Result<usize> {
        let app = self.library.app.clone();
        let todo: Vec<Arc<Photo>> = self
            .library
            .view()
            .photos
            .iter()
            .filter(|p| p.thumb.is_none() && p.original.id.is_some() && p.hash().is_some() && (!p.is_pending() || p.original.pending_status.as_deref() == Some("failed")))
            .cloned()
            .collect();
        if todo.is_empty() {
            return Ok(0);
        }
        self.library.set_import_progress(Some(ImportProgress { done: 0, total: todo.len() }), Some("Regenerating thumbnails"), true);
        let sidecars: HashSet<String> = futures_block(app.listing_for(&self.lib().meta()))?.into_iter().map(|i| i.name).collect();
        let meta_path = self.lib().meta().join("/");
        let thumbs_path = self.lib().thumbs().join("/");
        let scratch = self.library.scratch_directory()?;
        let batch = app.open_upload_batch(None, None)?;
        let done = AtomicUsize::new(0);
        let queued = AtomicUsize::new(0);
        let next = AtomicUsize::new(0);
        let errors: Mutex<Vec<String>> = Mutex::new(Vec::new());
        let workers = bunkerli_core::power::parallelism(3);
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        if is_cancelled() || self.library.is_disposed() {
                            return;
                        }
                        let index = next.fetch_add(1, Ordering::SeqCst);
                        if index >= todo.len() {
                            return;
                        }
                        let photo = &todo[index];
                        let id = photo.original.id.clone().unwrap();
                        let attempt = (|| -> Result<()> {
                            let failed_op = if photo.original.pending_status.as_deref() == Some("failed") { photo.original.op_id.clone() } else { None };
                            let mut staged: Option<String> = None;
                            if let Some(op) = &failed_op {
                                let vars = app.queue.vars(op)?;
                                for (k, v) in &vars {
                                    if k.starts_with("hash") && Some(v.as_str()) == photo.hash() {
                                        if let Some(path) = vars.get(&format!("staged{}", &k[4..])) {
                                            if Path::new(path).exists() {
                                                staged = Some(path.clone());
                                            }
                                        }
                                    }
                                }
                            }
                            let source = match staged {
                                Some(s) => s,
                                None => media.original_file(photo)?.to_string_lossy().into_owned(),
                            };
                            let scratch_path = scratch.join(index.to_string());
                            let (uploads, op): (Vec<UploadRequest>, Value) = match &photo.record {
                                None => {
                                    let made = self.record_uploads(photo.name(), photo.name(), &id, &source, &scratch_path.to_string_lossy(), None, RecordOptions { live: photo.live, ..Default::default() })?;
                                    let has_sidecar = sidecars.contains(&meta_name_for(&id));
                                    let uploads = made.uploads.into_iter().filter(|u| !has_sidecar || u.parent_path.join("/") != meta_path).collect();
                                    (uploads, made.record_op)
                                }
                                Some(record) => {
                                    let path = format!("{}.thumb", scratch_path.to_string_lossy());
                                    let host = self.thumbnailer();
                                    let result = render_thumbnail(host.as_ref(), &source, &path, photo.is_video());
                                    if result.path.is_none() {
                                        std::fs::write(&path, PLACEHOLDER_THUMBNAIL)?;
                                    }
                                    let name = thumb_file_name_for(&id);
                                    let target: Vec<String> = [self.lib().thumbs(), vec![name.clone()]].concat();
                                    (
                                        vec![UploadRequest { parent_path: self.lib().thumbs(), name, local_source_path: path }],
                                        set_field_op(&record.key, "thumb", record.thumb.clone().map(|t| json!(t)).unwrap_or(Value::Null), json!({"path": target})),
                                    )
                                }
                            };
                            if let Some(failed_op) = failed_op {
                                let sources: HashMap<String, String> = uploads.iter().map(|u| ([u.parent_path.as_slice(), std::slice::from_ref(&u.name)].concat().join("/"), u.local_source_path.clone())).collect();
                                app.queue.repair_upload_sources(&failed_op, &sources)?;
                                app.sync.kick();
                                loop {
                                    let info = app.queue.infos(std::slice::from_ref(&failed_op))?.into_iter().next().ok_or_else(|| Error::NotFound(failed_op.clone()))?;
                                    if info.state == "failed" {
                                        return Err(Error::Format(info.error.unwrap_or_default()));
                                    }
                                    if info.state != "open" {
                                        break;
                                    }
                                    std::thread::sleep(std::time::Duration::from_millis(80));
                                }
                                queued.fetch_add(1, Ordering::SeqCst);
                                return Ok(());
                            }
                            // Files first: a record edit queued alone would land without them.
                            let previews: HashSet<String> = uploads.iter().filter(|u| u.parent_path.join("/") == thumbs_path).map(|u| u.local_source_path.clone()).collect();
                            let failed = futures_block(app.add_uploaded(&batch, &uploads, &HashMap::new(), &HashMap::new(), &previews, None, true, false, None, None, &HashMap::new()))?;
                            if failed.is_empty() {
                                app.add_index_edits(&batch, &IndexEdits { index_path: self.lib().index(), ops: vec![op] })?;
                                queued.fetch_add(1, Ordering::SeqCst);
                            } else {
                                errors.lock().unwrap().push(format!("{}: {}", photo.name(), failed.join("; ")));
                            }
                            Ok(())
                        })();
                        if let Err(e) = attempt {
                            errors.lock().unwrap().push(format!("{}: {e}", photo.name()));
                            log::debug!("could not regenerate the thumbnail of {}: {e}", photo.name());
                        }
                        let d = done.fetch_add(1, Ordering::SeqCst) + 1;
                        self.library.set_import_progress(Some(ImportProgress { done: d, total: todo.len() }), None, d % 10 == 0 || d == todo.len());
                    }
                });
            }
        });
        let closed = app.close_batch(&batch);
        self.library.set_import_progress(None, Some("Preparing"), true);
        self.library.discard(&scratch);
        closed?;
        let errors = errors.into_inner().unwrap();
        let queued = queued.load(Ordering::SeqCst);
        if !errors.is_empty() {
            return Err(Error::Format(format!("Regenerated {queued} thumbnails; {} failed. {}", errors.len(), errors[0])));
        }
        log::info!("regenerated {queued} of {} missing thumbnail(s) in {}", todo.len(), self.lib().name);
        Ok(queued)
    }
}

fn futures_block_unit<T>(f: impl std::future::Future<Output = T>) -> T {
    bunkerli_core::blobs::runtime().block_on(f)
}
