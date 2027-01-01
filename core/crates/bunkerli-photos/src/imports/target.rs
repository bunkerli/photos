//! What an importer needs from the vault (`import_target.dart`, `session_import_target.dart`):
//! a scratch area, what is already in a library, an upload batch the whole run adds to and commits
//! once, per-photo bundles of files and records, albums, and a check against duplicates.

use bunkerli_app::history_events::CommitNote;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bunkerli_core::vault::random_id;
use serde_json::Value;

use super::immich::ledger::{ImmichLedger, LedgerEntry};
use bunkerli_app::files::IndexEdits;
use bunkerli_app::jobs::gate::PowerPolicy;
use bunkerli_app::listing::BrowserItem;
use crate::duplicate_check::{DuplicateChecker, KnownPhoto};
use crate::importer::{FaceImportHook, SemanticImportHook};
use crate::flag;
use crate::model::{LibraryRef, live_name_for, meta_name_for};
use crate::record::{PhotoRecord, create_dupe_op, fill_record_ops, flag_op, thumb_file_name_for};
use crate::sidecars::read_sidecar_xml;
use crate::xmp::with_missing;
use crate::is_media_file;
use bunkerli_app::uploads::{FileUploadProgress, UploadBatch, UploadRequest};
use bunkerli_app::vault::VaultApp;

type Result<T> = std::result::Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// A live photo clip an import has for a photo: the file, the extension its `.live` entry gets,
/// and its item id if it has a stable one.
pub struct LiveClip {
    pub path: String,
    pub extension: String,
    pub item_id: Option<String>,
}

/// What is already in a library's folder.
pub struct Existing {
    pub ids: HashSet<String>,
    /// Ids imported before but with no thumbnail in `.thumbs`: not whole.
    pub thumbless: HashSet<String>,
}

/// What is made from a photo while it is imported, besides its files and record.
#[derive(Default)]
pub struct Enrichment {
    pub uploads: Vec<UploadRequest>,
    pub duplicate_records: Vec<Value>,
    /// The photo's semantic vector, made from its thumbnail: the hash of the thumbnail and the payload.
    pub semantic: Option<(String, Vec<u8>)>,
    /// The photo's face file, found in its original.
    pub faces: Option<Vec<u8>>,
}

pub struct ImportTarget {
    pub app: Arc<VaultApp>,
    faces: Option<Arc<dyn FaceImportHook>>,
    semantic: Option<Arc<dyn SemanticImportHook>>,
    /// Names this import's folders and skip ledger in the vault's directory (`<name>_tmp`,
    /// `<name>_downloads`, `<name>_skipped.json`), so imports from different services running at
    /// once don't share or clear each other's.
    name: String,
    ledger: ImmichLedger,
    /// The first import's batch: resumable under `owner`, so a run carried on after a restart adds
    /// to the batch the cut-short one left and it all lands as one version.
    resume_batch_id: Mutex<Option<String>>,
    owner: Option<String>,
    /// True when the app is closing mid-run: the batch is then left open for the resumed run.
    keep_open: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Whether finding duplicates is on (`localSettings.duplicates.enabled`).
    duplicates_enabled: Arc<dyn Fn() -> bool + Send + Sync>,
    batch: Mutex<Option<UploadBatch>>,
    committed_batch: Mutex<Option<String>>,
    bundle_records: Mutex<HashMap<String, IndexEdits>>,
    sent_bundles: Mutex<HashSet<String>>,
}

impl ImportTarget {
    pub fn new(
        app: Arc<VaultApp>,
        faces: Option<Arc<dyn FaceImportHook>>,
        semantic: Option<Arc<dyn SemanticImportHook>>,
        name: &str,
        resume_batch_id: Option<String>,
        owner: Option<String>,
        keep_open: Arc<dyn Fn() -> bool + Send + Sync>,
        duplicates_enabled: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> Arc<ImportTarget> {
        let ledger = ImmichLedger::new(app.session.dir.join(format!("{name}_skipped.json")));
        Arc::new(ImportTarget {
            app,
            faces,
            semantic,
            name: name.into(),
            ledger,
            resume_batch_id: Mutex::new(resume_batch_id),
            owner,
            keep_open,
            duplicates_enabled,
            batch: Mutex::new(None),
            committed_batch: Mutex::new(None),
            bundle_records: Mutex::new(HashMap::new()),
            sent_bundles: Mutex::new(HashSet::new()),
        })
    }

    fn dir(&self) -> PathBuf {
        self.app.session.dir.clone()
    }

    fn downloads_dir(&self) -> PathBuf {
        self.dir().join(format!("{}_downloads", self.name))
    }

    /// A folder on the same disk as the vault's staging area, for downloads in flight.
    pub fn scratch(&self) -> Result<PathBuf> {
        let dir = self.dir().join(format!("{}_tmp", self.name)).join(random_id());
        std::fs::create_dir_all(&dir).map_err(err)?;
        Ok(dir)
    }

    /// Removes whatever an earlier run that was killed left in the scratch area.
    pub fn clear_scratch(&self) {
        let (open, failed) = self.app.pending().unwrap_or((0, 0));
        if open > 0 || failed > 0 {
            return;
        }
        let _ = std::fs::remove_dir_all(self.dir().join(format!("{}_tmp", self.name)));
    }

    /// Where originals are downloaded, by asset id. Unlike the scratch area it is kept while the
    /// import is unfinished, so a run carried on after a restart uses what was already downloaded.
    pub fn downloads(&self) -> Result<PathBuf> {
        let dir = self.downloads_dir();
        std::fs::create_dir_all(&dir).map_err(err)?;
        Ok(dir)
    }

    async fn skipped(&self, library: &LibraryRef) -> HashMap<String, LedgerEntry> {
        let mut hashes: HashMap<String, HashSet<String>> = HashMap::new();
        for id in self.ledger.libraries(&library.id) {
            let lib = library_of(&id);
            let held = match self.app.listing_for(&lib.root).await {
                Ok(items) => items.into_iter().filter_map(|i| Some(format!("{}\u{0}{}", i.name, i.hash?))).collect(),
                Err(e) => {
                    log::warn!("could not check {} for skipped assets: {e}", lib.name);
                    HashSet::new()
                }
            };
            hashes.insert(id, held);
        }
        self.ledger.valid(&library.id, &mut |id| hashes.get(id).cloned().unwrap_or_default())
    }

    /// The ids and names of everything already in `library`'s folder, and which of those ids have
    /// no thumbnail in its `.thumbs`.
    pub async fn existing(&self, library: &LibraryRef) -> Result<Existing> {
        let items = self.app.listing_for(&library.root).await.map_err(err)?;
        let thumbs: HashSet<String> = self.app.listing_for(&library.thumbs()).await.map_err(err)?.into_iter().map(|i| i.name).collect();
        let mut ids: HashSet<String> = items.iter().filter_map(|i| i.id.clone()).collect();
        ids.extend(self.skipped(library).await.into_iter().filter(|(_, e)| e.merged).map(|(id, _)| id));
        Ok(Existing {
            ids,
            thumbless: items
                .iter()
                .filter_map(|i| i.id.clone().filter(|id| is_media_file(&i.name) && !thumbs.contains(&thumb_file_name_for(id))))
                .collect(),
        })
    }

    /// Starts the batch that everything uploaded is added to: its bytes go up as they are queued
    /// and it shows on this device straight away, as local only, but nothing reaches the vault's
    /// history or other devices until `commit_import`, which commits all of it as one version.
    pub fn begin_import(&self) -> Result<()> {
        *self.committed_batch.lock().unwrap() = None;
        let id = self.resume_batch_id.lock().unwrap().take();
        let owner = id.as_ref().and(self.owner.clone());
        let note = self.owner.clone().filter(|o| o != crate::imports::dropped::OWNER).map(|source| CommitNote::Import { source });
        *self.batch.lock().unwrap() = Some(self.app.open_upload_batch_noted(id, owner, note).map_err(err)?);
        Ok(())
    }

    fn batch(&self) -> Result<UploadBatch> {
        self.batch.lock().unwrap().clone().ok_or_else(|| "begin_import() was not called".to_string())
    }

    /// Ends the import: waits until every queued file is on the server and committed.
    pub async fn commit_import(&self, is_cancelled: &(dyn Fn() -> bool + Sync)) -> Result<()> {
        let Some(batch) = self.batch.lock().unwrap().take() else { return Ok(()) };
        self.bundle_records.lock().unwrap().clear();
        self.sent_bundles.lock().unwrap().clear();
        self.ledger.save();
        if (self.keep_open)() {
            return Ok(());
        }
        self.app.close_batch(&batch).map_err(err)?;
        *self.committed_batch.lock().unwrap() = Some(batch.op.clone());
        self.settle(is_cancelled, &|_| {}).await;
        let _ = std::fs::remove_dir_all(self.downloads_dir());
        Ok(())
    }

    /// After `commit_import`: how many of the files this import added are still not committed to
    /// the vault (failed, or held back behind something that failed), and why. An import is only
    /// finished when this is none.
    pub fn unfinished_uploads(&self) -> (usize, Vec<String>) {
        let Some(batch) = self.committed_batch.lock().unwrap().clone() else { return (0, Vec::new()) };
        let status = self.app.queue.batch_file_status(&batch).unwrap_or_default();
        let count = |k: &str| status.get(k).copied().unwrap_or(0).max(0) as usize;
        let files = count("uploaded") + count("failed") + count("pending");
        if files == 0 {
            return (0, Vec::new());
        }
        let mut reasons: Vec<String> = self
            .app
            .queue
            .list()
            .unwrap_or_default()
            .into_iter()
            .filter(|op| op.state == "failed" && (op.kind == "add_file" || op.kind == "upload_batch"))
            .filter_map(|op| op.error)
            .collect();
        reasons.sort();
        reasons.dedup();
        if reasons.is_empty() {
            reasons.push("they are uploaded but the vault has not committed them".into());
        }
        (files, reasons)
    }

    /// Waits until everything queued so far has reached the server, telling `on_remaining` how
    /// many queued changes are still on their way whenever that number changes.
    pub async fn settle(&self, is_cancelled: &(dyn Fn() -> bool + Sync), on_remaining: &(dyn Fn(usize) + Sync)) {
        let mut last = None;
        loop {
            if is_cancelled() {
                return;
            }
            let remaining = self.app.queue.sending_count().map(|n| n.max(0) as usize).unwrap_or(0);
            if remaining == 0 {
                return;
            }
            if last != Some(remaining) {
                last = Some(remaining);
                on_remaining(remaining);
            }
            self.app.sync.kick();
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }

    // --- records and uploads -------------------------------------------------------------------

    /// Adds edits of `library`'s photo index to the import, committed with its files (with the
    /// files of `bundle` only, if given).
    pub fn edit_records(&self, library: &LibraryRef, ops: Vec<Value>, bundle: Option<&str>) -> Result<()> {
        let batch = self.batch()?;
        if let Some(bundle) = bundle {
            if !self.sent_bundles.lock().unwrap().contains(bundle) {
                let mut held = self.bundle_records.lock().unwrap();
                let entry = held.entry(bundle.into()).or_insert_with(|| IndexEdits { index_path: library.index(), ops: Vec::new() });
                entry.ops.extend(ops);
                return Ok(());
            }
        }
        self.app.add_index_edits(&batch, &IndexEdits { index_path: library.index(), ops }).map_err(err)
    }

    /// Drops what `edit_records` queued for `bundle`, for a photo whose files did not upload.
    pub fn discard_records(&self, bundle: &str) {
        self.bundle_records.lock().unwrap().remove(bundle);
    }

    fn edit_other(&self, index_path: Vec<String>, ops: Vec<Value>) -> Result<()> {
        if ops.is_empty() {
            return Ok(());
        }
        let batch = self.batch()?;
        self.app.add_index_edits(&batch, &IndexEdits { index_path, ops }).map_err(err)
    }

    pub fn edit_duplicate_records(&self, library: &LibraryRef, ops: Vec<Value>) -> Result<()> {
        self.edit_other(library.dupes(), ops)
    }

    pub fn edit_semantic_records(&self, library: &LibraryRef, ops: Vec<Value>) -> Result<()> {
        self.edit_other(library.search(), ops)
    }

    pub fn edit_faces_records(&self, library: &LibraryRef, ops: Vec<Value>) -> Result<()> {
        self.edit_other(library.faces_index(), ops)
    }

    /// Chunks, encrypts and uploads `uploads` right now, together, and adds them to the import
    /// already on the server, giving some of them chosen item ids. Returns the files that could
    /// not be read. The local paths in `previews` are thumbnails, kept on this device so they show
    /// without a download. With a `bundle`, the files and the `edit_records` of the same bundle are
    /// committed together or not at all, and if one file cannot be read none is uploaded. A file's
    /// path (joined with `/`) in `copies` lists more places it also goes to (its album folders).
    pub async fn upload(
        &self,
        uploads: &[UploadRequest],
        item_ids: &HashMap<String, String>,
        previews: &HashSet<String>,
        on_progress: Option<&(dyn Fn(FileUploadProgress) + Send + Sync)>,
        bundle: Option<&str>,
        copies: &HashMap<String, Vec<Vec<String>>>,
    ) -> Result<Vec<String>> {
        let batch = self.batch()?;
        let records = bundle.and_then(|b| self.bundle_records.lock().unwrap().remove(b));
        if let Some(bundle) = bundle {
            self.sent_bundles.lock().unwrap().insert(bundle.into());
        }
        self.app.add_uploaded(&batch, uploads, item_ids, &HashMap::new(), previews, on_progress, bundle.is_some(), false, records.as_ref(), None, copies).await.map_err(err)
    }

    /// Adds what the import knows about a photo it skipped to `known`, the copy already in the
    /// vault: the favourite, location and stack its record lacks (`fill_record_ops`), its live
    /// `clip` if it has none, and every property of `sidecar` its own sidecar lacks, or all of
    /// `sidecar` when it has none; a sidecar that gains nothing is not uploaded again. Queued in the
    /// import's batch, files and record edits together, without counting as a file of it. The rest
    /// is queued even if the sidecar can't be read right now; the error then says the photo still
    /// needs it.
    pub async fn add_to_existing(&self, known: &KnownPhoto, incoming: &PhotoRecord, sidecar: &std::path::Path, clip: Option<&LiveClip>) -> Result<()> {
        let (Some(library), Some(record)) = (known.library.clone(), known.record.clone()) else { return Ok(()) };
        let mut edits = IndexEdits { index_path: library.index(), ops: fill_record_ops(&record, incoming) };
        let (mut uploads, mut item_ids) = (Vec::new(), HashMap::new());
        if let Some(clip) = clip.filter(|_| !record.has(flag::LIVE)) {
            let name = live_name_for(record.id(), &clip.extension);
            if let Some(id) = &clip.item_id {
                item_ids.insert([library.live(), vec![name.clone()]].concat().join("/"), id.clone());
            }
            uploads.push(UploadRequest { parent_path: library.live(), name, local_source_path: clip.path.clone() });
            edits.ops.push(flag_op(&record.key, flag::LIVE, true));
        }
        let merged = self.merged_sidecar(&library, &record, sidecar).await;
        if let Ok(Some(xml)) = &merged {
            std::fs::write(sidecar, xml).map_err(err)?;
            uploads.push(UploadRequest { parent_path: library.meta(), name: meta_name_for(record.id()), local_source_path: sidecar.to_string_lossy().into_owned() });
            if !record.has(flag::XMP) {
                edits.ops.push(flag_op(&record.key, flag::XMP, true));
            }
        }
        if uploads.is_empty() {
            if !edits.ops.is_empty() {
                self.edit_records(&library, edits.ops, None)?;
            }
        } else {
            let unreadable = self.app.add_metadata(&self.batch()?, &uploads, &item_ids, &edits).await.map_err(err)?;
            if !unreadable.is_empty() {
                return Err(unreadable.join("; "));
            }
        }
        merged.map(|_| ())
    }

    /// The photo's sidecar with what `sidecar` adds to it; none when it adds nothing.
    async fn merged_sidecar(&self, library: &LibraryRef, record: &PhotoRecord, sidecar: &std::path::Path) -> Result<Option<String>> {
        let theirs = std::fs::read_to_string(sidecar).map_err(err)?;
        if !record.has(flag::XMP) {
            return Ok(Some(theirs));
        }
        let (app, lib, id) = (self.app.clone(), library.clone(), record.id().to_string());
        let ours = tokio::task::spawn_blocking(move || read_sidecar_xml(&app, &lib, &id)).await.map_err(err)?.map_err(err)?.ok_or("its sidecar is not readable yet")?;
        Ok(with_missing(&ours, &theirs))
    }

    // --- what to check against -----------------------------------------------------------------

    /// What to check each downloaded photo against before it is added to `library`.
    pub async fn duplicate_checker(&self, library: &LibraryRef) -> Arc<DuplicateChecker> {
        Arc::new(DuplicateChecker::load(self.app.clone(), library).await)
    }

    /// Notes that the asset with item id `id` was skipped for the photo `of` already in the vault,
    /// so that a later run neither downloads it again nor leaves it out of an album.
    pub fn note_skipped(&self, into: &LibraryRef, id: &str, of: LedgerEntry) {
        self.ledger.add(&into.id, id, of);
    }

    /// Faces, a search vector and the duplicate hash of a photo being imported; none of it on
    /// battery or in Low Power Mode.
    pub fn enrich(&self, library: &LibraryRef, id: &str, original_path: &str, thumbnail_path: &str, video: bool) -> Enrichment {
        let _ = library;
        let power = PowerPolicy::instance();
        if power.on_battery() || power.low_power_mode() {
            log::info!("skipping faces and search vectors: on battery or low power");
            return Enrichment::default();
        }
        let mut out = Enrichment::default();
        if !video {
            out.faces = self.faces.as_ref().and_then(|f| f.detect_for_import(original_path));
            if let Some(hook) = self.semantic.as_ref().filter(|h| h.import_enabled()) {
                match self.app.session.engine().batch().hash_file(std::path::Path::new(thumbnail_path), &bunkerli_core::vault::Op::default()) {
                    Ok(hashed) => {
                        if let Some(payload) = hook.embed_for_import(thumbnail_path, &hashed.hash) {
                            out.semantic = Some((hashed.hash, payload));
                        }
                    }
                    Err(e) => log::warn!("could not enrich semantic search during import: {e}"),
                }
            }
        }
        if !video && (self.duplicates_enabled)() {
            match bunkerli_core::phash::hash_file(thumbnail_path) {
                Ok(h) => {
                    let hash = format!("{:016x}", h.hash);
                    out.duplicate_records.push(if h.width < 8 || h.height < 8 { create_dupe_op(id, None, None, None) } else { create_dupe_op(id, Some(&hash), None, None) });
                }
                Err(e) => log::warn!("could not enrich duplicate hash during import: {e}"),
            }
        }
        out
    }

    // --- albums --------------------------------------------------------------------------------

    /// `library`'s files by item id (with the hash and size an album entry needs).
    pub async fn items_by_id(&self, library: &LibraryRef) -> Result<HashMap<String, BrowserItem>> {
        let items = self.app.listing_for(&library.root).await.map_err(err)?;
        let mut out: HashMap<String, BrowserItem> = items.into_iter().filter(|i| i.hash.is_some()).filter_map(|i| Some((i.id.clone()?, i))).collect();
        for (id, entry) in self.skipped(library).await {
            out.insert(id, BrowserItem { name: entry.name, is_dir: false, is_index: false, hash: Some(entry.hash), id: None, size_bytes: Some(entry.size), child_count: None, pending_status: None, pending_error: None, op_id: None, pending_inside: 0, modified: None, created: None });
        }
        Ok(out)
    }

    /// The names already in `library`'s album `album`.
    pub async fn album_names(&self, library: &LibraryRef, album: &str) -> Result<HashSet<String>> {
        Ok(self.app.listing_for(&library.album_path(album)).await.map_err(err)?.into_iter().map(|i| i.name).collect())
    }

    pub async fn add_to_album(&self, library: &LibraryRef, album: &str, items: &[BrowserItem]) -> Result<()> {
        let batch = self.batch.lock().unwrap().clone();
        self.app.copy_items(&library.album_path(album), items, true, batch.as_ref().map(|b| b.op.as_str())).await.map(|_| ()).map_err(err)
    }

    /// The names of the album detail files already in `library`'s `.meta/.albums`.
    pub async fn album_details_names(&self, library: &LibraryRef) -> Result<HashSet<String>> {
        Ok(self.app.listing_for(&library.album_details()).await.map_err(err)?.into_iter().map(|i| i.name).collect())
    }
}

/// The library an id from the ledger names (`photos` or `lib:<name>`).
fn library_of(id: &str) -> LibraryRef {
    match id.strip_prefix("lib:") {
        Some(name) => LibraryRef::named(name),
        None => LibraryRef::main(),
    }
}
