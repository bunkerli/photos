//! Copies what a [PhotoSource] offers into the vault (`photo_importer.dart`): each item is
//! fetched, identified, checked against what the vault already holds, given a thumbnail and
//! sidecar, and uploaded together with its record, all by one worker; the run is one commit at the
//! end, and albums are filled afterwards. A second run recognises what is already imported and does
//! nothing for it.

use std::any::Any;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sha1::{Digest, Sha1};

use super::immich::ledger::LedgerEntry;
use super::target::{ImportTarget, LiveClip};
use bunkerli_app::imports::worker_pool::WorkerPool;
use bunkerli_app::imports::{ImportFileEvent, ImportFilePhase};
use bunkerli_app::jobs::{BoxFuture, CancelToken};
use bunkerli_app::listing::BrowserItem;
use crate::capture_time::{CaptureInputs, DateSource, ResolvedCaptureTime, resolve_capture_time};
use crate::duplicate_check::{DuplicateChecker, DuplicateVerdict, KnownPhoto, PhotoMetadata, describe_conflict};
use crate::model::{DEFAULT_ARCHIVED_LIBRARY_NAME, LibraryRef, album_details_name_for, live_name_for, meta_name_for, original_name_for};
use crate::record::{PhotoRecord, create_faces_op, create_record_op, delete_record_op, photo_record_key, thumb_file_name_for, to_e4};
use crate::semantic::create_semantic_op;
use crate::xmp::{SidecarData, build_xmp};
use crate::{flag, is_valid_coordinate};
use bunkerli_app::thumbnailer::{PLACEHOLDER_THUMBNAIL, render_thumbnail};
use bunkerli_app::uploads::{FileUploadProgress, UploadRequest, UploadStep};

pub const MAX_PROBLEMS: usize = 200;
pub const MAX_WORKERS: usize = 32;
pub const DEFAULT_WORKERS: usize = 6;

/// What a source worked out about an item once it was fetched.
pub struct PreparedFacts {
    pub resolved: ResolvedCaptureTime,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub duration_seconds: Option<f64>,
    pub id: String,
}

/// One photo or video a source offers. `item_id` is its stable item id when the source knows it
/// before fetching; otherwise it is the first 128 bits of the SHA-1 of the file (the same id an
/// Immich import gives the same bytes), and `content_key` lets a ledger remember it so that a
/// second run need not fetch the file to find that out.
#[derive(Clone)]
pub struct SourceItem {
    pub key: String,
    pub file_name: String,
    pub size: Option<u64>,
    pub library: LibraryRef,
    pub item_id: Option<String>,
    pub content_key: Option<String>,
    pub is_video: bool,
    pub favorite: bool,
    pub has_clip: bool,
    pub clip_extension: String,
    /// When it was taken as a UTC instant, if the source says.
    pub created_at: Option<i64>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub reference: Arc<dyn Any + Send + Sync>,
    pub sidecar: Arc<dyn Fn(&PreparedFacts) -> SidecarData + Send + Sync>,
}

#[derive(Clone, Default)]
pub struct AlbumPlan {
    pub name: String,
    pub description: Option<String>,
    pub cover_key: Option<String>,
    pub item_keys: Vec<String>,
    pub details: Value,
}

#[derive(Clone, Default)]
pub struct PhotoImportPlan {
    pub items: Vec<SourceItem>,
    pub albums: Vec<AlbumPlan>,
    pub problems: Vec<String>,
}

pub trait PhotoSource: Send + Sync {
    /// Written into album details (`source`) and the details' key for the source's own fields.
    fn source_name(&self) -> String;

    /// Writes `item`'s original to `dest`; `on_bytes` hears how much arrived, if the source can say.
    fn fetch(&self, item: &SourceItem, dest: &Path, on_bytes: &(dyn Fn(u64) + Sync)) -> Result<(), String>;

    /// Writes `item`'s live-photo clip to `dest`; false if it has none.
    fn fetch_clip(&self, item: &SourceItem, dest: &Path) -> Result<bool, String>;
}

/// What a source has already worked out about content: content key to item id.
pub struct ContentIds {
    file: PathBuf,
    ids: Mutex<Option<HashMap<String, String>>>,
    dirty: Mutex<bool>,
}

impl ContentIds {
    pub fn new(file: PathBuf) -> ContentIds {
        ContentIds { file, ids: Mutex::new(None), dirty: Mutex::new(false) }
    }

    fn with<T>(&self, f: impl FnOnce(&mut HashMap<String, String>) -> T) -> T {
        let mut guard = self.ids.lock().unwrap();
        let ids = guard.get_or_insert_with(|| {
            std::fs::read_to_string(&self.file)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .and_then(|v| v.as_object().cloned())
                .map(|m| m.into_iter().filter_map(|(k, v)| Some((k, v.as_str()?.to_string()))).collect())
                .unwrap_or_default()
        });
        f(ids)
    }

    pub fn id_for(&self, content_key: &str) -> Option<String> {
        self.with(|ids| ids.get(content_key).cloned())
    }

    pub fn remember(&self, content_key: &str, id: &str) {
        let changed = self.with(|ids| ids.insert(content_key.into(), id.into()).as_deref() != Some(id));
        if changed {
            *self.dirty.lock().unwrap() = true;
        }
    }

    pub fn save(&self) {
        if !std::mem::replace(&mut *self.dirty.lock().unwrap(), false) {
            return;
        }
        let text = self.with(|ids| serde_json::to_string(ids)).unwrap_or_default();
        if let Some(parent) = self.file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let temp = self.file.with_extension("json.tmp");
        if std::fs::write(&temp, text).and_then(|()| std::fs::rename(&temp, &self.file)).is_err() {
            log::warn!("could not save {}", self.file.display());
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct PhotoImportProgress {
    pub phase: String,
    pub total: usize,
    pub done: usize,
    pub committed: usize,
    pub imported: usize,
    pub already_there: usize,
    pub failed: usize,
    pub bytes: u64,
    pub bytes_total: u64,
    pub current: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct PhotoImportResult {
    pub imported: usize,
    pub already_there: usize,
    pub failed: usize,
    pub albums: usize,
    pub album_entries: usize,
    pub cancelled: bool,
    pub problems: Vec<String>,
}

impl PhotoImportResult {
    /// A run that was stopped before it began to import.
    pub fn stopped() -> PhotoImportResult {
        PhotoImportResult { cancelled: true, ..Default::default() }
    }
}

/// The first 128 bits of the SHA-1 of a file, as the item id every importer gives the same bytes.
pub fn sha1_item_id(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha1::new();
    std::io::copy(&mut file, &mut hasher)?;
    Ok(hex::encode(hasher.finalize())[..32].to_string())
}

/// An album's folder name: no slashes, not empty, not hidden.
pub fn album_folder_name(raw: &str) -> String {
    let clean = raw.replace('/', "-").trim().to_string();
    if clean.is_empty() || clean.starts_with('.') { format!("Album {clean}").trim().to_string() } else { clean }
}

#[derive(Default)]
struct Tally {
    problems: Vec<String>,
    resolved_ids: HashMap<String, String>,
    claimed: HashSet<String>,
    imported: usize,
    already_there: usize,
    failed: usize,
    bytes: u64,
    planned: usize,
    processed: usize,
    committed: usize,
    phase: String,
    last_byte_report: Option<Instant>,
    /// Albums first made, and entries put in, by the copies that go up with a photo.
    copied_albums: HashSet<String>,
    copied_album_entries: usize,
}

type OnProgress = Arc<dyn Fn(PhotoImportProgress) + Send + Sync>;
type OnFile = Arc<dyn Fn(ImportFileEvent) + Send + Sync>;

struct LibraryPlan {
    library: LibraryRef,
    todo: Vec<SourceItem>,
    known: HashSet<String>,
    existing_ids: HashSet<String>,
}

pub struct PhotoImporter {
    source: Arc<dyn PhotoSource>,
    target: Arc<ImportTarget>,
    plan: PhotoImportPlan,
    content_ids: Option<Arc<ContentIds>>,
    import_albums: bool,
    archived_library_name: String,
    pool: Arc<WorkerPool>,
    tally: Mutex<Tally>,
    albums_of_key: HashMap<String, BTreeSet<String>>,
    bytes_total: u64,
    on_progress: OnProgress,
    on_file: OnFile,
    token: Arc<CancelToken>,
}

impl PhotoImporter {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        source: Arc<dyn PhotoSource>,
        target: Arc<ImportTarget>,
        plan: PhotoImportPlan,
        content_ids: Option<Arc<ContentIds>>,
        workers: usize,
        import_albums: bool,
        token: Arc<CancelToken>,
        on_progress: OnProgress,
        on_file: OnFile,
    ) -> Arc<PhotoImporter> {
        let mut albums_of_key: HashMap<String, BTreeSet<String>> = HashMap::new();
        if import_albums {
            for album in &plan.albums {
                for key in &album.item_keys {
                    albums_of_key.entry(key.clone()).or_default().insert(album_folder_name(&album.name));
                }
            }
        }
        let bytes_total = plan.items.iter().map(|i| i.size.unwrap_or(0)).sum();
        Arc::new(PhotoImporter {
            source,
            target,
            plan,
            content_ids,
            import_albums,
            archived_library_name: DEFAULT_ARCHIVED_LIBRARY_NAME.into(),
            pool: WorkerPool::new(workers),
            tally: Mutex::new(Tally::default()),
            albums_of_key,
            bytes_total,
            on_progress,
            on_file,
            token,
        })
    }

    /// How many items are imported at once; can be changed while the import runs.
    pub fn set_workers(&self, workers: usize) {
        self.pool.set_workers(workers.clamp(1, MAX_WORKERS));
    }

    fn cancelled(&self) -> bool {
        self.token.is_cancelled()
    }

    fn problem(&self, text: String) {
        log::warn!("{text}");
        let mut t = self.tally.lock().unwrap();
        if t.problems.len() < MAX_PROBLEMS {
            t.problems.push(text);
        }
    }

    fn report(&self, label: &str, current: Option<String>) {
        self.report_counts(label, None, None, None, current);
    }

    fn report_counts(&self, label: &str, total: Option<usize>, done: Option<usize>, committed: Option<usize>, current: Option<String>) {
        let progress = {
            let mut t = self.tally.lock().unwrap();
            t.phase = label.into();
            PhotoImportProgress {
                phase: label.into(),
                total: total.unwrap_or(t.planned),
                done: done.unwrap_or(t.processed),
                committed: committed.unwrap_or(t.committed),
                imported: t.imported,
                already_there: t.already_there,
                failed: t.failed,
                bytes: t.bytes,
                bytes_total: self.bytes_total,
                current,
            }
        };
        (self.on_progress)(progress);
    }

    fn on_bytes(&self, n: u64) {
        let phase = {
            let mut t = self.tally.lock().unwrap();
            t.bytes += n;
            if t.last_byte_report.is_some_and(|at| at.elapsed() < Duration::from_millis(250)) {
                return;
            }
            t.last_byte_report = Some(Instant::now());
            t.phase.clone()
        };
        self.report(&phase, None);
    }

    fn result(&self, albums: usize, album_entries: usize) -> PhotoImportResult {
        let t = self.tally.lock().unwrap();
        PhotoImportResult { imported: t.imported, already_there: t.already_there, failed: t.failed, albums, album_entries, cancelled: self.cancelled(), problems: t.problems.clone() }
    }

    pub async fn run(self: &Arc<Self>) -> Result<PhotoImportResult, String> {
        self.tally.lock().unwrap().problems = self.plan.problems.clone();
        self.report("Waiting for earlier uploads", None);
        {
            let (cancel, me) = (self.token.clone(), self.clone());
            self.target.settle(&move || cancel.is_cancelled(), &move |n| me.report(&format!("Waiting for earlier uploads ({n} left)"), None)).await;
        }
        let mut libraries: Vec<LibraryRef> = Vec::new();
        for item in &self.plan.items {
            if !libraries.contains(&item.library) {
                libraries.push(item.library.clone());
            }
        }
        let mut plans: Vec<Arc<LibraryPlan>> = Vec::new();
        for library in libraries {
            if self.cancelled() {
                return Ok(self.result(0, 0));
            }
            self.report(&format!("Checking {}", library.name), None);
            let existing = self.target.existing(&library).await?;
            if !existing.thumbless.is_empty() {
                self.problem(format!("{} photo(s) in {} were imported before without a thumbnail; use Regenerate missing thumbnails in Settings.", existing.thumbless.len(), library.name));
            }
            let mut todo = Vec::new();
            let mut known = HashSet::new();
            for item in self.plan.items.iter().filter(|i| i.library == library) {
                let id = item.item_id.clone().or_else(|| item.content_key.as_ref().and_then(|k| self.content_ids.as_ref()?.id_for(k)));
                if let Some(id) = id {
                    let mut t = self.tally.lock().unwrap();
                    t.resolved_ids.insert(item.key.clone(), id.clone());
                    if existing.ids.contains(&id) || !t.claimed.insert(id) {
                        t.already_there += 1;
                        continue;
                    }
                    known.insert(item.key.clone());
                }
                todo.push(item.clone());
            }
            self.tally.lock().unwrap().planned += todo.len();
            plans.push(Arc::new(LibraryPlan { library, todo, known, existing_ids: existing.ids }));
        }

        self.target.clear_scratch();
        log::info!("importing {} item(s) with {} worker(s){}", self.plan.items.len(), self.pool.limit(), if bunkerli_core::power::conserving() { " (energy saving is limiting it to one)" } else { "" });
        self.target.begin_import()?;
        let mut stage_error = None;
        for plan in &plans {
            if plan.todo.is_empty() {
                continue;
            }
            if self.cancelled() {
                break;
            }
            self.report(&format!("Importing into {}", plan.library.name), plan.todo.first().map(|i| i.file_name.clone()));
            let scratch = self.target.scratch()?;
            let checker = self.target.duplicate_checker(&plan.library).await;
            let (me, work_plan, work_scratch, work_checker) = (self.clone(), plan.clone(), scratch.clone(), checker.clone());
            let work: Arc<dyn Fn(usize) -> BoxFuture<'static, Result<(), String>> + Send + Sync> = Arc::new(move |index| {
                let (me, plan, scratch, checker) = (me.clone(), work_plan.clone(), work_scratch.clone(), work_checker.clone());
                Box::pin(async move {
                    me.one(&plan, index, &scratch, &checker).await;
                    Ok(())
                })
            });
            let token = self.token.clone();
            let ran = self.pool.run(plan.todo.len(), work, Arc::new(move || token.is_cancelled())).await;
            let _ = std::fs::remove_dir_all(&scratch);
            if let Err(e) = ran {
                stage_error = Some(e);
                break;
            }
        }
        self.report("Adding to the vault", None);
        self.target.commit_import(&|| false).await?;
        if let Some(ids) = &self.content_ids {
            ids.save();
        }
        if let Some(e) = stage_error {
            return Err(e);
        }
        let (left, reasons) = self.target.unfinished_uploads();
        if left > 0 {
            self.problem(format!("{left} file(s) are not in the vault yet: {}", reasons.join("; ")));
        }
        if self.cancelled() {
            return Ok(self.result(0, 0));
        }
        let (mut albums, mut entries) = (0, 0);
        if self.import_albums && !self.plan.albums.is_empty() {
            match self.import_albums().await {
                Ok((made, n)) => {
                    let t = self.tally.lock().unwrap();
                    albums = made + t.copied_albums.len();
                    entries = n + t.copied_album_entries;
                }
                Err(e) => self.problem(format!("Could not import albums: {e}")),
            }
        }
        let planned = self.tally.lock().unwrap().planned;
        self.report_counts("Finished", Some(planned), Some(planned), Some(planned), None);
        Ok(self.result(albums, entries))
    }

    async fn one(self: &Arc<Self>, plan: &Arc<LibraryPlan>, index: usize, scratch: &Path, checker: &Arc<DuplicateChecker>) {
        let item = &plan.todo[index];
        let name = &item.file_name;
        let event = |phase: ImportFilePhase, got: Option<u64>, error: Option<String>, upload: Option<FileUploadProgress>| ImportFileEvent {
            key: item.key.clone(),
            name: name.clone(),
            phase,
            size: item.size,
            bytes: got,
            error,
            upload,
        };
        let extension = Path::new(&item.file_name).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        let original = scratch.join(format!("{index}{}", if extension.is_empty() { ".jpg" } else { &extension }));
        let created: Mutex<Vec<PathBuf>> = Mutex::new(vec![original.clone()]);
        let clean_up = |created: &Mutex<Vec<PathBuf>>| {
            for file in created.lock().unwrap().iter() {
                let _ = std::fs::remove_file(file);
            }
        };
        (self.on_file)(event(ImportFilePhase::Downloading, Some(0), None, None));
        let outcome = self.prepare_and_upload(plan, item, name, &original, checker, &created, &event).await;
        match outcome {
            Ok(()) => {}
            Err(e) => {
                {
                    let mut t = self.tally.lock().unwrap();
                    t.failed += 1;
                    t.committed += 1;
                }
                (self.on_file)(event(ImportFilePhase::Failed, None, Some(e.clone()), None));
                self.problem(format!("{}: {e}", item.file_name));
            }
        }
        clean_up(&created);
        let phase = {
            let mut t = self.tally.lock().unwrap();
            t.processed += 1;
            t.phase.clone()
        };
        self.report(&phase, Some(name.clone()));
    }

    /// Fetches `item`, decides what it is, and uploads it. Ok when it was handled (imported or
    /// skipped); an error is counted by the caller.
    #[allow(clippy::too_many_arguments)]
    /// The live clip of `item` fetched to `dest`: whether there is one. One that can't be had is
    /// left out, with a warning.
    async fn fetch_clip(&self, item: &SourceItem, dest: &Path, created: &Mutex<Vec<PathBuf>>) -> Result<bool, String> {
        if !item.has_clip {
            return Ok(false);
        }
        created.lock().unwrap().push(dest.to_path_buf());
        let (source, fetching, to) = (self.source.clone(), item.clone(), dest.to_path_buf());
        match tokio::task::spawn_blocking(move || source.fetch_clip(&fetching, &to)).await.map_err(|e| e.to_string())? {
            Ok(fetched) => Ok(fetched),
            Err(e) => {
                log::warn!("live clip of {} skipped: {e}", item.file_name);
                Ok(false)
            }
        }
    }

    /// `add_to_existing` for a skipped item, with its live clip when the copy there has none.
    async fn add_to_existing(&self, known: &KnownPhoto, item: &SourceItem, record: &PhotoRecord, meta: &Path, original: &Path, created: &Mutex<Vec<PathBuf>>) -> Result<(), String> {
        let lacks_clip = known.record.as_ref().is_some_and(|r| !r.has(flag::LIVE));
        let dest = PathBuf::from(format!("{}.clip", original.display()));
        let clip = (lacks_clip && self.fetch_clip(item, &dest, created).await?).then(|| LiveClip { path: dest.to_string_lossy().into_owned(), extension: item.clip_extension.clone(), item_id: None });
        self.target.add_to_existing(known, record, meta, clip.as_ref()).await
    }

    async fn prepare_and_upload(
        self: &Arc<Self>,
        plan: &Arc<LibraryPlan>,
        item: &SourceItem,
        name: &str,
        original: &Path,
        checker: &Arc<DuplicateChecker>,
        created: &Mutex<Vec<PathBuf>>,
        event: &(dyn Fn(ImportFilePhase, Option<u64>, Option<String>, Option<FileUploadProgress>) -> ImportFileEvent + Sync),
    ) -> Result<(), String> {
        let library = &plan.library;
        let got = Arc::new(std::sync::atomic::AtomicU64::new(0));
        {
            let (source, fetching, dest) = (self.source.clone(), item.clone(), original.to_path_buf());
            let (me, got, last, on_file) = (self.clone(), got.clone(), Mutex::new(Instant::now() - Duration::from_secs(1)), self.on_file.clone());
            let (key, shown, size) = (item.key.clone(), name.to_string(), item.size);
            tokio::task::spawn_blocking(move || {
                source.fetch(&fetching, &dest, &|n| {
                    me.on_bytes(n);
                    let total = got.fetch_add(n, std::sync::atomic::Ordering::SeqCst) + n;
                    let mut last = last.lock().unwrap();
                    if last.elapsed() > Duration::from_millis(250) {
                        *last = Instant::now();
                        on_file(ImportFileEvent { key: key.clone(), name: shown.clone(), phase: ImportFilePhase::Downloading, size, bytes: Some(total), error: None, upload: None });
                    }
                })
            })
            .await
            .map_err(|e| e.to_string())??;
        }
        if self.cancelled() {
            (self.on_file)(event(ImportFilePhase::Skipped, None, None, None));
            return Ok(());
        }
        if got.load(std::sync::atomic::Ordering::SeqCst) == 0 {
            self.on_bytes(std::fs::metadata(original).map(|m| m.len()).unwrap_or(0));
        }
        (self.on_file)(event(ImportFilePhase::Preparing, None, None, None));
        let id = if plan.known.contains(&item.key) {
            self.tally.lock().unwrap().resolved_ids.get(&item.key).cloned().ok_or("no id")?
        } else {
            let path = original.to_path_buf();
            let id = tokio::task::spawn_blocking(move || sha1_item_id(&path)).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
            if let (Some(key), Some(ids)) = (&item.content_key, &self.content_ids) {
                ids.remember(key, &id);
            }
            let skipped = {
                let mut t = self.tally.lock().unwrap();
                t.resolved_ids.insert(item.key.clone(), id.clone());
                if plan.existing_ids.contains(&id) || !t.claimed.insert(id.clone()) {
                    t.already_there += 1;
                    t.committed += 1;
                    true
                } else {
                    false
                }
            };
            if skipped {
                (self.on_file)(event(ImportFilePhase::Skipped, None, None, None));
                return Ok(());
            }
            id
        };

        let (same_checker, path, shown) = (checker.clone(), original.to_string_lossy().into_owned(), name.to_string());
        let same = tokio::task::spawn_blocking(move || {
            let same = same_checker.same_content(&path, &bunkerli_core::vault::Op::default()).unwrap_or((None, Vec::new()));
            if same.1.is_empty() {
                let size = std::fs::metadata(&path).map(|m| m.len() as i64).unwrap_or(0);
                same_checker.remember(&path, size, &shown, same.0.clone());
            }
            same
        })
        .await
        .map_err(|e| e.to_string())?;

        let thumb = PathBuf::from(format!("{}.thumb", original.display()));
        created.lock().unwrap().push(thumb.clone());
        let host = self.target.app.host.thumbnailer.lock().unwrap().clone();
        let (source_path, out, video) = (original.to_string_lossy().into_owned(), thumb.to_string_lossy().into_owned(), item.is_video);
        let rendered = tokio::task::spawn_blocking(move || {
            let rendered = render_thumbnail(host.as_ref(), &source_path, &out, video);
            if rendered.path.is_none() {
                let _ = std::fs::write(&out, PLACEHOLDER_THUMBNAIL);
            }
            rendered
        })
        .await
        .map_err(|e| e.to_string())?;
        let resolved = resolve_capture_time(&CaptureInputs {
            embedded: rendered.embedded.wall,
            file_name: Some(&item.file_name),
            created_at: item.created_at,
            modified: rendered.embedded.instant.or(item.created_at),
            ..Default::default()
        });
        let (mut latitude, mut longitude) = (item.latitude, item.longitude);
        if !is_valid_coordinate(latitude, longitude) {
            latitude = rendered.latitude;
            longitude = rendered.longitude;
        }
        let located = is_valid_coordinate(latitude, longitude);
        let sidecar = (item.sidecar)(&PreparedFacts {
            resolved: resolved.clone(),
            latitude: located.then_some(latitude).flatten(),
            longitude: located.then_some(longitude).flatten(),
            duration_seconds: rendered.duration_seconds,
            id: id.clone(),
        });
        let meta = PathBuf::from(format!("{}.xmp", original.display()));
        created.lock().unwrap().push(meta.clone());
        std::fs::write(&meta, build_xmp(&sidecar)).map_err(|e| e.to_string())?;

        let key = photo_record_key(resolved.wall_ms, &id);
        let mut record = PhotoRecord {
            key: key.clone(),
            flags: (if item.favorite { flag::FAVOURITE } else { 0 }) | flag::XMP | flag::WALL_CLOCK | flag::GEO_CHECKED | flag::STACK_CHECKED,
            thumb: None,
            lat_e4: if located { latitude.map(to_e4) } else { None },
            lon_e4: if located { longitude.map(to_e4) } else { None },
            stack: None,
        };

        if !same.1.is_empty() {
            let incoming = PhotoMetadata {
                captured: Some(resolved.wall_ms),
                captured_from_metadata: resolved.source == DateSource::FileMetadata,
                latitude: sidecar.latitude,
                longitude: sidecar.longitude,
                description: sidecar.description.clone(),
                rating: sidecar.rating,
                tags: sidecar.tags.iter().map(|t| t.rsplit('/').next().unwrap_or(t).to_string()).collect(),
            };
            let (checker, matches) = (checker.clone(), same.1.clone());
            let verdict = tokio::task::spawn_blocking(move || checker.judge(&matches, &incoming)).await.map_err(|e| e.to_string())?;
            let of = verdict.of();
            let merged = match &verdict {
                DuplicateVerdict::Duplicate(known) => match self.add_to_existing(known, item, &record, &meta, original, created).await {
                    Ok(()) => true,
                    Err(e) => {
                        log::warn!("{}: not yet added to {}: {e}", item.file_name, known.location());
                        false
                    }
                },
                DuplicateVerdict::Conflict(..) => true,
            };
            if let (Some(at), Some(hash)) = (&of.library, of.hash()) {
                self.target.note_skipped(library, &id, LedgerEntry { library_id: at.id.clone(), name: of.name.clone(), hash: hash.into(), size: of.size, merged });
            }
            match &verdict {
                DuplicateVerdict::Duplicate(_) => self.tally.lock().unwrap().already_there += 1,
                DuplicateVerdict::Conflict(known, fields) => {
                    self.tally.lock().unwrap().failed += 1;
                    self.problem(describe_conflict(known, fields, &item.file_name));
                }
            }
            self.tally.lock().unwrap().committed += 1;
            (self.on_file)(event(ImportFilePhase::Skipped, None, None, None));
            return Ok(());
        }

        let clip = PathBuf::from(format!("{}.clip", original.display()));
        let clip_name = self.fetch_clip(item, &clip, created).await?.then(|| live_name_for(&id, &item.clip_extension));
        let live = clip_name.is_some();
        (self.on_file)(event(ImportFilePhase::Enriching, None, None, None));
        let (target, lib, enrich_id, o, t) = (self.target.clone(), library.clone(), id.clone(), original.to_string_lossy().into_owned(), thumb.to_string_lossy().into_owned());
        let video = item.is_video;
        let enrichment = tokio::task::spawn_blocking(move || target.enrich(&lib, &enrich_id, &o, &t, video)).await.map_err(|e| e.to_string())?;
        for derived in &enrichment.uploads {
            created.lock().unwrap().push(PathBuf::from(&derived.local_source_path));
        }
        let mut uploads = vec![
            UploadRequest { parent_path: library.thumbs(), name: thumb_file_name_for(&id), local_source_path: thumb.to_string_lossy().into_owned() },
            UploadRequest { parent_path: library.meta(), name: meta_name_for(&id), local_source_path: meta.to_string_lossy().into_owned() },
        ];
        if let Some(clip_name) = &clip_name {
            uploads.push(UploadRequest { parent_path: library.live(), name: clip_name.clone(), local_source_path: clip.to_string_lossy().into_owned() });
        }
        uploads.extend(enrichment.uploads.iter().cloned());
        let stored = original_name_for(&id, &item.file_name);
        uploads.push(UploadRequest { parent_path: library.root.clone(), name: stored.clone(), local_source_path: original.to_string_lossy().into_owned() });
        if live {
            record.flags |= flag::LIVE;
        }
        let thumb_target = [library.thumbs(), vec![thumb_file_name_for(&id)]].concat();
        let record_op = create_record_op(&record, Some(&thumb_target));
        self.target.edit_records(library, vec![record_op], Some(&id))?;
        let original_key = [library.root.as_slice(), std::slice::from_ref(&stored)].concat().join("/");
        let item_ids = HashMap::from([(original_key.clone(), id.clone())]);
        let album_copies: Vec<Vec<String>> = self.albums_of_key.get(&item.key).map(|albums| albums.iter().map(|a| [LibraryRef::main().album_path(a), vec![stored.clone()]].concat()).collect()).unwrap_or_default();
        let copies: HashMap<String, Vec<Vec<String>>> = HashMap::from([(original_key, album_copies)]);
        let mut new_albums = HashSet::new();
        for path in copies.values().flatten() {
            let album = &path[path.len() - 2];
            if self.target.album_names(&LibraryRef::main(), album).await?.is_empty() {
                new_albums.insert(album.clone());
            }
        }
        let copy_count: usize = copies.values().map(Vec::len).sum();
        let progress = {
            let on_file = self.on_file.clone();
            let (key, shown) = (item.key.clone(), name.to_string());
            move |p: FileUploadProgress| {
                let phase = if p.step == UploadStep::Chunking { ImportFilePhase::Chunking } else { ImportFilePhase::Uploading };
                on_file(ImportFileEvent { key: key.clone(), name: shown.clone(), phase, size: None, bytes: None, error: None, upload: Some(p) });
            }
        };
        let previews = HashSet::from([thumb.to_string_lossy().into_owned()]);
        let unreadable = match self.target.upload(&uploads, &item_ids, &previews, Some(&progress), Some(&id), &copies).await {
            Ok(unreadable) => unreadable,
            Err(e) => {
                self.target.discard_records(&id);
                return Err(e);
            }
        };
        if !unreadable.is_empty() {
            self.target.edit_records(library, vec![delete_record_op(&key)], Some(&id))?;
            for line in &unreadable {
                self.problem(line.clone());
            }
            self.tally.lock().unwrap().failed += 1;
            (self.on_file)(event(ImportFilePhase::Failed, None, Some(unreadable.join("; ")), None));
        } else {
            self.target.edit_duplicate_records(library, enrichment.duplicate_records.clone())?;
            if let Some(faces) = &enrichment.faces {
                self.target.edit_faces_records(library, vec![create_faces_op(&key, faces)])?;
            }
            if let Some((hash, payload)) = &enrichment.semantic {
                self.target.edit_semantic_records(library, vec![create_semantic_op(&key, hash, payload)])?;
            }
            {
                let mut t = self.tally.lock().unwrap();
                t.imported += 1;
                t.copied_albums.extend(new_albums);
                t.copied_album_entries += copy_count;
            }
            (self.on_file)(event(ImportFilePhase::Uploaded, None, None, None));
        }
        self.tally.lock().unwrap().committed += 1;
        Ok(())
    }

    async fn import_albums(&self) -> Result<(usize, usize), String> {
        let resolved = self.tally.lock().unwrap().resolved_ids.clone();
        let mut items = self.target.items_by_id(&LibraryRef::main()).await?;
        items.extend(self.target.items_by_id(&LibraryRef::named(&self.archived_library_name)).await?);
        let have_details = self.target.album_details_names(&LibraryRef::main()).await?;
        let (mut created, mut entries) = (0, 0);
        let albums = &self.plan.albums;
        self.target.begin_import()?;
        let outcome: Result<(), String> = async {
            for (i, album) in albums.iter().enumerate() {
                if self.cancelled() {
                    break;
                }
                self.report_counts(&format!("Album {}", album.name), Some(albums.len()), Some(i), Some(i), None);
                let name = album_folder_name(&album.name);
                let mut members: Vec<BrowserItem> = Vec::new();
                let mut cover = None;
                for key in &album.item_keys {
                    let Some(item) = resolved.get(key).and_then(|id| items.get(id)) else { continue };
                    members.push(item.clone());
                    if album.cover_key.as_ref() == Some(key) {
                        cover = Some(item.name.clone());
                    }
                }
                if members.is_empty() && !album.item_keys.is_empty() {
                    self.problem(format!("Album \"{name}\": none of its {} items were imported.", album.item_keys.len()));
                }
                let existing = self.target.album_names(&LibraryRef::main(), &name).await?;
                let fresh: Vec<BrowserItem> = members.iter().filter(|m| !existing.contains(&m.name)).cloned().collect();
                if !fresh.is_empty() {
                    self.target.add_to_album(&LibraryRef::main(), &name, &fresh).await?;
                    if existing.is_empty() {
                        created += 1;
                    }
                    entries += fresh.len();
                }
                if !have_details.contains(&album_details_name_for(&name)) {
                    self.write_album_details(&name, album, cover).await?;
                    if fresh.is_empty() && existing.is_empty() {
                        created += 1;
                    }
                }
            }
            Ok(())
        }
        .await;
        self.target.commit_import(&|| false).await?;
        outcome?;
        Ok((created, entries))
    }

    async fn write_album_details(&self, name: &str, album: &AlbumPlan, cover: Option<String>) -> Result<(), String> {
        let scratch = self.target.scratch()?;
        let file = scratch.join("album.json");
        let source = self.source.source_name();
        let mut body = json!({"format": "bunkerli-album/1", "name": name, "source": source, "description": album.description, "cover": cover});
        body[source.as_str()] = album.details.clone();
        std::fs::write(&file, serde_json::to_string_pretty(&body).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let upload = UploadRequest { parent_path: LibraryRef::main().album_details(), name: album_details_name_for(name), local_source_path: file.to_string_lossy().into_owned() };
        let result = self.target.upload(&[upload], &HashMap::new(), &HashSet::new(), None, None, &HashMap::new()).await.map(|_| ());
        let _ = std::fs::remove_dir_all(&scratch);
        result
    }
}
