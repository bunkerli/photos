//! Copies an Immich library into the vault (`immich_importer.dart`, `immich_import_models.dart`).
//!
//! Deduplication: every imported file's stable item id is derived from the asset's checksum, and
//! the importer only imports assets whose id is not already in the library folder, so a second (or
//! hundredth) run downloads and stores nothing twice, from any machine. Each photo is downloaded,
//! chunked and uploaded by one worker, and the whole run is committed once at the end, so other
//! devices and the history never see it half done (this device shows each photo as local only as
//! soon as it is queued); a killed run resumes by simply running again.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::client::{ImmichAlbum, ImmichAsset, ImmichClient, ImmichError, item_id_from_checksum, visibility};
use super::ledger::LedgerEntry;
use super::sidecar::{SidecarInputs, sidecar_from_immich};
use crate::imports::target::{ImportTarget, LiveClip};
use bunkerli_app::imports::worker_pool::WorkerPool;
use bunkerli_app::imports::{ImportFileEvent, ImportFilePhase};
use bunkerli_app::jobs::{BoxFuture, CancelToken};
use bunkerli_app::listing::BrowserItem;
use crate::capture_time::{CaptureInputs, DateSource, resolve_capture_time};
use crate::duplicate_check::{DuplicateChecker, DuplicateVerdict, PhotoMetadata};
use crate::model::{DEFAULT_ARCHIVED_LIBRARY_NAME, DEFAULT_HIDDEN_LIBRARY_NAME, LibraryRef, album_details_name_for, live_name_for, meta_name_for, original_name_for};
use crate::record::{PhotoRecord, create_faces_op, create_record_op, delete_record_op, photo_record_key, thumb_file_name_for, to_e4};
use crate::semantic::create_semantic_op;
use crate::xmp::build_xmp;
use crate::{flag, is_valid_coordinate, is_video_file};
use bunkerli_app::thumbnailer::{PLACEHOLDER_THUMBNAIL, render_thumbnail};
use bunkerli_app::uploads::{FileUploadProgress, UploadRequest, UploadStep};

pub const DEFAULT_WORKERS: usize = 10;
pub const MAX_WORKERS: usize = 32;
pub const MAX_PROBLEMS: usize = 200;

#[derive(Clone, Debug)]
pub struct ImmichImportOptions {
    /// Import the main timeline. Off, only the other selected parts (the archive, the locked
    /// folder, albums) are read.
    pub include_timeline: bool,
    /// Import the archive, into the archived library: kept out of the default library so it
    /// doesn't reappear in the main timeline the way it doesn't in Immich's.
    pub include_archived: bool,
    /// Import the locked folder, into the hidden library. Needs a logged-in, unlocked session.
    pub include_locked: bool,
    pub hidden_library_name: String,
    pub archived_library_name: String,
    pub import_albums: bool,
    /// Which albums to bring in, by Immich's album id; none means all of them.
    pub album_ids: Option<HashSet<String>>,
    /// How many assets are imported at once. Each worker takes one asset from start to finish.
    pub workers: usize,
}

impl Default for ImmichImportOptions {
    fn default() -> Self {
        ImmichImportOptions {
            include_timeline: true,
            include_archived: true,
            include_locked: false,
            hidden_library_name: DEFAULT_HIDDEN_LIBRARY_NAME.into(),
            archived_library_name: DEFAULT_ARCHIVED_LIBRARY_NAME.into(),
            import_albums: true,
            album_ids: None,
            workers: DEFAULT_WORKERS,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ImmichImportProgress {
    pub phase: String,
    pub total: usize,
    /// Assets downloaded and prepared so far (moves as each one finishes).
    pub done: usize,
    /// Assets whose upload has been confirmed.
    pub committed: usize,
    pub imported: usize,
    pub already_there: usize,
    pub failed: usize,
    pub bytes: u64,
    pub current: Option<String>,
}

/// What an import read from Immich, kept so that the same import carried on after a restart
/// starts from it instead of reading everything again.
#[derive(Clone, Debug, Default)]
pub struct ImmichListing {
    pub main: Vec<ImmichAsset>,
    pub archived: Vec<ImmichAsset>,
    pub locked: Vec<ImmichAsset>,
    pub albums: Vec<(ImmichAlbum, Value)>,
    /// What could not be read, reported again by the run that carries on.
    pub problems: Vec<String>,
}

impl ImmichListing {
    pub fn to_json(&self) -> Value {
        let assets = |list: &[ImmichAsset]| Value::Array(list.iter().map(ImmichAsset::to_json).collect());
        json!({
            "main": assets(&self.main),
            "archived": assets(&self.archived),
            "locked": assets(&self.locked),
            "albums": self.albums.iter().map(|(a, detail)| json!({"id": a.id, "name": a.name, "assetCount": a.asset_count, "detail": detail})).collect::<Vec<_>>(),
            "problems": self.problems,
        })
    }

    pub fn from_json(json: &Value) -> Option<ImmichListing> {
        let assets = |key: &str| -> Option<Vec<ImmichAsset>> { Some(json[key].as_array()?.iter().filter_map(ImmichAsset::from_json).collect()) };
        let albums = json["albums"]
            .as_array()?
            .iter()
            .map(|a| Some((ImmichAlbum { id: a["id"].as_str()?.into(), name: a["name"].as_str()?.into(), asset_count: a["assetCount"].as_i64()? }, a["detail"].clone())))
            .collect::<Option<Vec<_>>>()?;
        Some(ImmichListing {
            main: assets("main")?,
            archived: assets("archived")?,
            locked: assets("locked")?,
            albums,
            problems: json["problems"].as_array()?.iter().filter_map(|p| p.as_str().map(String::from)).collect(),
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct ImmichImportResult {
    pub imported: usize,
    pub already_there: usize,
    pub failed: usize,
    pub albums: usize,
    pub album_entries: usize,
    pub cancelled: bool,
    pub problems: Vec<String>,
}

#[derive(Default)]
struct Tally {
    problems: Vec<String>,
    imported: usize,
    already_there: usize,
    failed: usize,
    bytes: u64,
    planned: usize,
    processed: usize,
    committed: usize,
    phase: String,
    copied_albums: HashSet<String>,
    copied_album_entries: usize,
    last_byte_report: Option<Instant>,
}

type OnProgress = Arc<dyn Fn(ImmichImportProgress) + Send + Sync>;
type OnFile = Arc<dyn Fn(ImportFileEvent) + Send + Sync>;

/// A photo downloaded and made ready to upload.
struct Prepared {
    asset: ImmichAsset,
    name: String,
    original_path: PathBuf,
    thumb_path: PathBuf,
    meta_path: PathBuf,
    wall: i64,
    latitude: Option<f64>,
    longitude: Option<f64>,
    clip_path: Option<PathBuf>,
    /// The extension the clip's entry gets in `.live`.
    clip_extension: Option<String>,
    clip_id: Option<String>,
    stack_id: Option<String>,
    stack_primary: bool,
    /// Set when the vault already holds the same bytes: nothing is to be uploaded for it.
    verdict: Option<DuplicateVerdict>,
}

/// The record a downloaded photo gets in the photo index under `key`.
fn record_of(item: &Prepared, key: &str, live: bool) -> PhotoRecord {
    let located = is_valid_coordinate(item.latitude, item.longitude);
    PhotoRecord {
        key: key.into(),
        flags: (if item.asset.favorite { flag::FAVOURITE } else { 0 })
            | (if live { flag::LIVE } else { 0 })
            | flag::XMP
            | flag::WALL_CLOCK
            | flag::GEO_CHECKED
            | flag::STACK_CHECKED
            | (if item.stack_primary { flag::STACK_PRIMARY } else { 0 }),
        thumb: None,
        lat_e4: if located { item.latitude.map(to_e4) } else { None },
        lon_e4: if located { item.longitude.map(to_e4) } else { None },
        stack: item.stack_id.clone(),
    }
}

/// The live clip downloaded for `item`, as `add_to_existing` takes it.
fn clip_of(item: &Prepared) -> Option<LiveClip> {
    Some(LiveClip { path: modified_text(item.clip_path.as_ref()?), extension: item.clip_extension.clone()?, item_id: item.clip_id.clone() })
}

/// What one library's run works through.
struct Plan {
    library: LibraryRef,
    todo: Vec<ImmichAsset>,
    /// Each photo's name in the library folder (`original_name_for`).
    stored: Vec<String>,
}

pub struct ImmichImporter {
    client: Arc<ImmichClient>,
    target: Arc<ImportTarget>,
    options: ImmichImportOptions,
    pool: Arc<WorkerPool>,
    tally: Mutex<Tally>,
    on_progress: OnProgress,
    on_file: OnFile,
    token: Arc<CancelToken>,
    albums_of: Mutex<HashMap<String, BTreeSet<String>>>,
}

fn album_name(raw: &str) -> String {
    let clean = raw.replace('/', "-").trim().to_string();
    if clean.is_empty() || clean.starts_with('.') { format!("Album {clean}").trim().to_string() } else { clean }
}

fn modified_text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

impl ImmichImporter {
    pub fn new(client: Arc<ImmichClient>, target: Arc<ImportTarget>, options: ImmichImportOptions, token: Arc<CancelToken>, on_progress: OnProgress, on_file: OnFile) -> Arc<ImmichImporter> {
        let pool = WorkerPool::new(options.workers);
        Arc::new(ImmichImporter { client, target, options, pool, tally: Mutex::new(Tally::default()), on_progress, on_file, token, albums_of: Mutex::new(HashMap::new()) })
    }

    /// How many assets are imported at once; can be changed while the import runs. More start
    /// straight away; with fewer, the extra workers stop once the asset they are on is done.
    pub fn set_workers(&self, workers: usize) {
        let clamped = workers.clamp(1, MAX_WORKERS);
        if clamped != self.pool.workers() {
            log::info!("import workers: {} -> {clamped}", self.pool.workers());
            self.pool.set_workers(clamped);
        }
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
            ImmichImportProgress {
                phase: label.into(),
                total: total.unwrap_or(t.planned),
                done: done.unwrap_or(t.processed),
                committed: committed.unwrap_or(t.committed),
                imported: t.imported,
                already_there: t.already_there,
                failed: t.failed,
                bytes: t.bytes,
                current,
            }
        };
        (self.on_progress)(progress);
    }

    fn result(&self, albums: usize, album_entries: usize) -> ImmichImportResult {
        let t = self.tally.lock().unwrap();
        ImmichImportResult { imported: t.imported, already_there: t.already_there, failed: t.failed, albums, album_entries, cancelled: self.cancelled(), problems: t.problems.clone() }
    }

    /// Downloads report bytes many times a second; the screen only needs a few updates.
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

    /// Starts from `listing` when given (what an earlier attempt at the same import read), rather
    /// than reading Immich again; otherwise hands what it read to `on_listed`.
    pub async fn run(self: &Arc<Self>, listing: Option<ImmichListing>, on_listed: &(dyn Fn(&ImmichListing) + Send + Sync)) -> Result<ImmichImportResult, String> {
        self.report("Waiting for earlier uploads", None);
        {
            let (cancel, me) = (self.token.clone(), self.clone());
            self.target.settle(&move || cancel.is_cancelled(), &move |n| me.report(&format!("Waiting for earlier uploads ({n} left)"), None)).await;
        }

        // 1. What Immich has.
        let listing = match listing {
            Some(listing) => {
                for line in &listing.problems {
                    self.problem(line.clone());
                }
                log::info!("carrying on with the {} asset(s) read before", listing.main.len() + listing.archived.len() + listing.locked.len());
                listing
            }
            None => {
                let listing = self.read().await;
                if !self.cancelled() {
                    on_listed(&listing);
                }
                listing
            }
        };
        if self.cancelled() {
            return Ok(self.result(0, 0));
        }

        let motion_ids: HashSet<String> = listing.main.iter().chain(&listing.archived).chain(&listing.locked).filter_map(|a| a.live_photo_video_id.clone()).collect();

        // 2. What is left to do, per library.
        let mut plans: Vec<Arc<Plan>> = Vec::new();
        for (library, assets) in [
            (LibraryRef::main(), &listing.main),
            (LibraryRef::named(&self.options.archived_library_name), &listing.archived),
            (LibraryRef::named(&self.options.hidden_library_name), &listing.locked),
        ] {
            if assets.is_empty() {
                continue;
            }
            self.report(&format!("Checking {}", library.name), None);
            let existing = self.target.existing(&library).await?;
            if !existing.thumbless.is_empty() {
                self.problem(format!("{} photo(s) in {} were imported before without a thumbnail; use Regenerate missing thumbnails in Settings.", existing.thumbless.len(), library.name));
            }
            let mut todo = Vec::new();
            let mut seen = HashSet::new();
            for asset in assets {
                if motion_ids.contains(&asset.id) {
                    continue;
                }
                let Some(id) = item_id_from_checksum(&asset.checksum) else {
                    {
                        let mut t = self.tally.lock().unwrap();
                        t.failed += 1;
                    }
                    self.problem(format!("{}: unusable checksum, skipped.", asset.file_name));
                    continue;
                };
                if existing.ids.contains(&id) {
                    self.tally.lock().unwrap().already_there += 1;
                } else if seen.insert(id) {
                    todo.push(asset.clone());
                }
            }
            todo.sort_by(|a, b| b.created.cmp(&a.created));
            self.tally.lock().unwrap().planned += todo.len();
            let stored = todo.iter().map(|a| original_name_for(&item_id_from_checksum(&a.checksum).unwrap_or_default(), &a.file_name)).collect();
            plans.push(Arc::new(Plan { library, todo, stored }));
        }

        // 3. Import. Downloads run a few at a time, and each finished photo is queued straight
        // into one open batch: its bytes go up while the rest download, and a single commit at the
        // end adds everything to the vault at once.
        self.target.clear_scratch();
        log::info!("importing with {} worker(s){}", self.pool.limit(), if bunkerli_core::power::conserving() { " (energy saving is limiting it to one)" } else { "" });
        if self.options.import_albums {
            let mut of = self.albums_of.lock().unwrap();
            for (album, detail) in &listing.albums {
                let name = album_name(&album.name);
                for asset in detail["assets"].as_array().into_iter().flatten() {
                    if let Some(id) = asset["checksum"].as_str().and_then(item_id_from_checksum) {
                        of.entry(id).or_default().insert(name.clone());
                    }
                }
            }
        }
        self.target.begin_import()?;
        let mut stage_error = None;
        for plan in &plans {
            if plan.todo.is_empty() {
                continue;
            }
            self.report(&format!("Importing into {}", plan.library.name), plan.todo.first().map(|a| a.file_name.clone()));
            let scratch = self.target.scratch()?;
            let checker = self.target.duplicate_checker(&plan.library).await;
            let ran = self.download_all(plan.clone(), scratch.clone(), checker).await;
            let _ = std::fs::remove_dir_all(&scratch);
            if let Err(e) = ran {
                stage_error = Some(e);
                break;
            }
            if self.cancelled() {
                break;
            }
        }
        self.report("Adding to the vault", None);
        let committing = Instant::now();
        let cancel = self.token.clone();
        self.target.commit_import(&move || cancel.is_cancelled()).await?;
        log::info!("import commit (waiting for the vault to add everything): {}ms", committing.elapsed().as_millis());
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

        // 4. Albums.
        let (mut albums, mut entries) = (0, 0);
        if self.options.import_albums && !self.cancelled() {
            match self.import_albums(&listing.albums).await {
                Ok((a, e)) => {
                    let t = self.tally.lock().unwrap();
                    albums = a + t.copied_albums.len();
                    entries = e + t.copied_album_entries;
                }
                Err(e) => self.problem(format!("Could not import albums: {e}")),
            }
        }
        let planned = self.tally.lock().unwrap().planned;
        self.report_counts("Finished", Some(planned), Some(planned), Some(planned), None);
        Ok(self.result(albums, entries))
    }

    /// Reads what Immich has for this import.
    async fn read(self: &Arc<Self>) -> ImmichListing {
        let mut listing = ImmichListing::default();
        let o = &self.options;
        let read = |vis: &'static str| {
            let me = self.clone();
            async move {
                let (progress, cancel) = (me.clone(), me.token.clone());
                me.client
                    .assets(vis, &move |n| progress.report(&format!("Reading Immich ({vis})"), Some(format!("{n} found"))), &move || cancel.is_cancelled())
                    .await
            }
        };
        if o.include_timeline {
            match read(visibility::TIMELINE).await {
                Ok(assets) => listing.main = assets,
                Err(e) => self.problem(format!("Could not read the timeline: {e}")),
            }
        }
        if o.include_archived {
            match read(visibility::ARCHIVE).await {
                Ok(assets) => listing.archived = assets,
                Err(e) => self.problem(format!("Could not read the archive: {e}")),
            }
        }
        if o.include_locked && !self.cancelled() {
            match read(visibility::LOCKED).await {
                Ok(assets) => listing.locked = assets,
                Err(e) => self.problem(format!("Could not read the locked folder ({e}). It needs a login with the PIN, not an API key.")),
            }
        }

        // Albums are made of photos, so members that would not be imported anyway (the timeline
        // was left out, say) come along: they are read here and added to the plan, and the albums
        // step further down only has to point at them.
        if o.import_albums && !self.cancelled() {
            let outcome: Result<(), ImmichError> = async {
                self.report("Reading albums", None);
                for album in self.client.albums().await? {
                    if self.cancelled() {
                        break;
                    }
                    if o.album_ids.as_ref().is_some_and(|wanted| !wanted.contains(&album.id)) {
                        continue;
                    }
                    let detail = self.album_with_assets(&album).await?;
                    listing.albums.push((album, detail));
                }
                let mut known: HashSet<String> = listing.main.iter().chain(&listing.archived).chain(&listing.locked).map(|a| a.id.clone()).collect();
                let members: Vec<Value> = listing.albums.iter().flat_map(|(_, d)| d["assets"].as_array().cloned().unwrap_or_default()).collect();
                for raw in members {
                    let Some(id) = raw["id"].as_str().map(String::from) else { continue };
                    if !raw.is_object() || !known.insert(id) {
                        continue;
                    }
                    let Some(asset) = ImmichAsset::from_json(&raw).filter(|a| !a.trashed) else { continue };
                    // Locked photos can't be in an album; the archive keeps its own library.
                    if asset.visibility == visibility::TIMELINE {
                        listing.main.push(asset);
                    } else if asset.visibility == visibility::ARCHIVE {
                        listing.archived.push(asset);
                    }
                }
                Ok(())
            }
            .await;
            if let Err(e) = outcome {
                self.problem(format!("Could not read albums: {e}"));
            }
        }
        listing.problems = self.tally.lock().unwrap().problems.clone();
        listing
    }

    /// An album as Immich describes it, with its assets: older servers put them in the album
    /// itself, newer ones have to be searched for them.
    async fn album_with_assets(&self, album: &ImmichAlbum) -> Result<Value, ImmichError> {
        let mut detail = self.client.album_detail(&album.id).await?;
        let embedded = detail["assets"].as_array().is_some_and(|a| !a.is_empty());
        if !embedded && album.asset_count > 0 {
            let cancel = self.token.clone();
            detail["assets"] = Value::Array(self.client.album_assets(&album.id, &move || cancel.is_cancelled()).await?);
        }
        Ok(detail)
    }

    // --- downloading and uploading -------------------------------------------------------------

    async fn download_all(self: &Arc<Self>, plan: Arc<Plan>, scratch: PathBuf, checker: Arc<DuplicateChecker>) -> Result<(), String> {
        let (me, work_plan) = (self.clone(), plan.clone());
        let work: Arc<dyn Fn(usize) -> BoxFuture<'static, Result<(), String>> + Send + Sync> = Arc::new(move |index| {
            let (me, plan, scratch, checker) = (me.clone(), work_plan.clone(), scratch.clone(), checker.clone());
            Box::pin(async move {
                me.one(&plan, index, &scratch, &checker).await;
                Ok(())
            })
        });
        let token = self.token.clone();
        self.pool.run(plan.todo.len(), work, Arc::new(move || token.is_cancelled())).await
    }

    async fn one(self: &Arc<Self>, plan: &Arc<Plan>, index: usize, scratch: &Path, checker: &Arc<DuplicateChecker>) {
        let asset = &plan.todo[index];
        let stored = &plan.stored[index];
        let name = &asset.file_name;
        let event = |phase: ImportFilePhase, bytes: Option<u64>, error: Option<String>, upload: Option<FileUploadProgress>| ImportFileEvent {
            key: asset.id.clone(),
            name: name.clone(),
            phase,
            size: asset.size_bytes.map(|s| s.max(0) as u64),
            bytes,
            error,
            upload,
        };
        (self.on_file)(event(ImportFilePhase::Downloading, Some(0), None, None));
        let got = Arc::new(AtomicUsize::new(0));
        let outcome: Result<(), String> = async {
            let item = {
                let (progress, got, last, on_file) = (self.clone(), got.clone(), Mutex::new(Instant::now() - Duration::from_secs(1)), self.on_file.clone());
                let (key, shown, size) = (asset.id.clone(), name.clone(), asset.size_bytes.map(|s| s.max(0) as u64));
                let on_bytes = move |n: u64| {
                    progress.on_bytes(n);
                    let total = got.fetch_add(n as usize, Ordering::SeqCst) + n as usize;
                    let mut last = last.lock().unwrap();
                    if last.elapsed() > Duration::from_millis(250) {
                        *last = Instant::now();
                        on_file(ImportFileEvent { key: key.clone(), name: shown.clone(), phase: ImportFilePhase::Downloading, size, bytes: Some(total as u64), error: None, upload: None });
                    }
                };
                let preparing = self.on_file.clone();
                let (key, shown) = (asset.id.clone(), name.clone());
                self.prepare(asset, stored, scratch, index, &on_bytes, &move || preparing(ImportFileEvent { key: key.clone(), name: shown.clone(), phase: ImportFilePhase::Preparing, size: None, bytes: None, error: None, upload: None }), checker).await?
            };
            if let Some(verdict) = item.verdict.clone() {
                self.on_skipped(plan, &item, &verdict).await;
                (self.on_file)(event(ImportFilePhase::Skipped, None, None, None));
                return Ok(());
            }
            (self.on_file)(event(ImportFilePhase::Enriching, None, None, None));
            let upload_error = self.on_prepared(plan, item, &event).await?;
            match upload_error {
                None => (self.on_file)(event(ImportFilePhase::Uploaded, None, None, None)),
                Some(e) => (self.on_file)(event(ImportFilePhase::Failed, None, Some(e), None)),
            }
            Ok(())
        }
        .await;
        if let Err(e) = outcome {
            {
                let mut t = self.tally.lock().unwrap();
                t.failed += 1;
                t.committed += 1;
            }
            self.report_phase();
            (self.on_file)(event(ImportFilePhase::Failed, None, Some(e.clone()), None));
            self.problem(format!("{}: {e}", asset.file_name));
        }
        let phase = {
            let mut t = self.tally.lock().unwrap();
            t.processed += 1;
            t.phase.clone()
        };
        self.report(&phase, Some(name.clone()));
    }

    fn report_phase(&self) {
        let phase = self.tally.lock().unwrap().phase.clone();
        self.report(&phase, None);
    }

    async fn on_skipped(&self, plan: &Plan, item: &Prepared, verdict: &DuplicateVerdict) {
        let of = verdict.of();
        let id = item_id_from_checksum(&item.asset.checksum);
        let merged = match verdict {
            DuplicateVerdict::Duplicate(known) => match self.target.add_to_existing(known, &record_of(item, "", false), &item.meta_path, clip_of(item).as_ref()).await {
                Ok(()) => true,
                Err(e) => {
                    log::warn!("{}: not yet added to {}: {e}", item.asset.file_name, known.location());
                    false
                }
            },
            DuplicateVerdict::Conflict(..) => true,
        };
        if let (Some(id), Some(at), Some(hash)) = (id, &of.library, of.hash()) {
            self.target.note_skipped(&plan.library, &id, LedgerEntry { library_id: at.id.clone(), name: of.name.clone(), hash: hash.into(), size: of.size, merged });
        }
        match verdict {
            DuplicateVerdict::Duplicate(_) => self.tally.lock().unwrap().already_there += 1,
            DuplicateVerdict::Conflict(known, fields) => {
                self.tally.lock().unwrap().failed += 1;
                self.problem(crate::duplicate_check::describe_conflict(known, fields, &item.asset.file_name));
            }
        }
        self.tally.lock().unwrap().committed += 1;
        delete_files(item);
        self.report_phase();
    }

    /// The rest of one photo's journey, on its worker: chunk, encrypt and upload its files
    /// together, then add them to the import already on the server. Returns why it was rejected.
    async fn on_prepared(self: &Arc<Self>, plan: &Plan, item: Prepared, event: &(dyn Fn(ImportFilePhase, Option<u64>, Option<String>, Option<FileUploadProgress>) -> ImportFileEvent + Sync)) -> Result<Option<String>, String> {
        let library = &plan.library;
        let built = self.uploads_for(library, &item).await?;
        // One bundle per photo: its original, thumbnail, sidecar, clip and record commit together
        // or not at all, so no original lands without its thumbnail.
        let bundle = item_id_from_checksum(&item.asset.checksum);
        // The record goes in first: "already imported" is decided by the original, so if the app
        // stops between the two, the original must not be the one that landed alone.
        self.target.edit_records(library, built.record_ops.clone(), bundle.as_deref())?;
        let mut new_albums = HashSet::new();
        for path in built.copies.values().flatten() {
            let name = &path[path.len() - 2];
            if self.target.album_names(&LibraryRef::main(), name).await?.is_empty() {
                new_albums.insert(name.clone());
            }
        }
        let progress = {
            let on_file = self.on_file.clone();
            let (key, name) = (item.asset.id.clone(), item.asset.file_name.clone());
            move |p: FileUploadProgress| {
                let phase = if p.step == UploadStep::Chunking { ImportFilePhase::Chunking } else { ImportFilePhase::Uploading };
                on_file(ImportFileEvent { key: key.clone(), name: name.clone(), phase, size: None, bytes: None, error: None, upload: Some(p) });
            }
        };
        let _ = event;
        let previews: HashSet<String> = HashSet::from([modified_text(&item.thumb_path)]);
        let uploading = Instant::now();
        let unreadable = match self.target.upload(&built.uploads, &built.item_ids, &previews, Some(&progress), bundle.as_deref(), &built.copies).await {
            Ok(unreadable) => unreadable,
            Err(e) => {
                if let Some(bundle) = &bundle {
                    self.target.discard_records(bundle);
                }
                return Err(e);
            }
        };
        if !unreadable.is_empty() {
            let deletes = built.record_ops.iter().filter_map(|op| op["record"]["key"].as_str().map(delete_record_op)).collect();
            self.target.edit_records(library, deletes, bundle.as_deref())?;
        } else {
            self.target.edit_duplicate_records(library, built.duplicate_ops.clone())?;
            self.target.edit_semantic_records(library, built.semantic_ops.clone())?;
            self.target.edit_faces_records(library, built.faces_ops.clone())?;
        }
        log::debug!("{}: uploaded in {}ms", item.asset.file_name, uploading.elapsed().as_millis());
        for line in &unreadable {
            self.problem(line.clone());
        }
        let ok = unreadable.is_empty();
        {
            let mut t = self.tally.lock().unwrap();
            if ok {
                t.imported += 1;
                t.copied_albums.extend(new_albums);
                t.copied_album_entries += built.copies.values().map(Vec::len).sum::<usize>();
            } else {
                t.failed += 1;
            }
            t.committed += 1;
        }
        delete_files(&item);
        self.report_phase();
        Ok((!ok).then(|| unreadable.join("; ")))
    }

    /// The upload list for a downloaded item: companions first, the original last. The original
    /// is what "already imported" is decided by, so if the app dies while this batch is still
    /// being queued, every original that made it into the queue has its thumbnail, sidecar and
    /// clip queued too, and one that didn't is simply imported again by the next run.
    async fn uploads_for(&self, library: &LibraryRef, item: &Prepared) -> Result<Built, String> {
        let live = item.clip_path.is_some();
        let id = item_id_from_checksum(&item.asset.checksum).ok_or("unusable checksum")?;
        let target = self.target.clone();
        let (lib, orig, thumb, video, path) = (library.clone(), id.clone(), modified_text(&item.thumb_path), item.asset.is_video, modified_text(&item.original_path));
        let enrichment = tokio::task::spawn_blocking(move || target.enrich(&lib, &orig, &path, &thumb, video)).await.map_err(|e| e.to_string())?;
        let mut companions = enrichment.uploads;
        let key = photo_record_key(item.wall, &id);
        let faces_ops = enrichment.faces.map(|payload| vec![create_faces_op(&key, &payload)]).unwrap_or_default();
        let semantic_ops = enrichment.semantic.map(|(hash, payload)| vec![create_semantic_op(&key, &hash, &payload)]).unwrap_or_default();
        let original_key = [library.root.as_slice(), std::slice::from_ref(&item.name)].concat().join("/");
        let mut item_ids = HashMap::from([(original_key.clone(), id.clone())]);
        let mut copies = HashMap::new();
        if let Some(albums) = self.albums_of.lock().unwrap().get(&id) {
            copies.insert(original_key, albums.iter().map(|album| [LibraryRef::main().album_path(album), vec![item.name.clone()]].concat()).collect());
        }
        companions.push(UploadRequest { parent_path: library.thumbs(), name: thumb_file_name_for(&id), local_source_path: modified_text(&item.thumb_path) });
        let record = record_of(item, &key, live);
        let thumb_target = [library.thumbs(), vec![thumb_file_name_for(&id)]].concat();
        let record_ops = vec![create_record_op(&record, Some(&thumb_target))];
        companions.push(UploadRequest { parent_path: library.meta(), name: meta_name_for(&id), local_source_path: modified_text(&item.meta_path) });
        if let (Some(clip_path), Some(extension)) = (&item.clip_path, &item.clip_extension) {
            let clip_name = live_name_for(&id, extension);
            companions.push(UploadRequest { parent_path: library.live(), name: clip_name.clone(), local_source_path: modified_text(clip_path) });
            if let Some(clip_id) = &item.clip_id {
                item_ids.insert([library.live().as_slice(), std::slice::from_ref(&clip_name)].concat().join("/"), clip_id.clone());
            }
        }
        companions.push(UploadRequest { parent_path: library.root.clone(), name: item.name.clone(), local_source_path: modified_text(&item.original_path) });
        Ok(Built { uploads: companions, item_ids, record_ops, duplicate_ops: enrichment.duplicate_records, semantic_ops, faces_ops, copies })
    }

    async fn prepare(&self, asset: &ImmichAsset, name: &str, scratch: &Path, index: usize, on_bytes: &(dyn Fn(u64) + Send + Sync), on_downloaded: &(dyn Fn() + Send + Sync), checker: &Arc<DuplicateChecker>) -> Result<Prepared, String> {
        // Real file extensions on the temporary files: the system's video decoder goes by them.
        let extension = Path::new(&asset.file_name).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        let safe_id: String = asset.id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
        let original = self.target.downloads()?.join(format!("{safe_id}{extension}"));
        let whole = {
            let (path, checksum) = (original.clone(), asset.checksum.clone());
            tokio::task::spawn_blocking(move || path.exists() && ImmichClient::matches_checksum(&path, &checksum)).await.map_err(|e| e.to_string())?
        };
        if whole {
            log::debug!("{}: using the copy downloaded before", asset.file_name);
        } else {
            self.client.download_original(&asset.id, &original, Some(&asset.checksum), on_bytes).await.map_err(|e| e.to_string())?;
        }
        on_downloaded();

        let same = {
            let (checker, path, name) = (checker.clone(), modified_text(&original), name.to_string());
            tokio::task::spawn_blocking(move || {
                let same = checker.same_content(&path, &bunkerli_core::vault::Op::default()).unwrap_or((None, Vec::new()));
                if same.1.is_empty() {
                    let size = std::fs::metadata(&path).map(|m| m.len() as i64).unwrap_or(0);
                    checker.remember(&path, size, &name, same.0.clone());
                }
                same
            })
            .await
            .map_err(|e| e.to_string())?
        };

        // Everything Immich knows about the asset, for the sidecar.
        let detail = self.client.asset_detail(&asset.id).await.map_err(|e| e.to_string())?;

        // Our own thumbnail, from the file while it is here, so every photo's looks alike.
        let thumb = scratch.join(format!("{index}.thumb"));
        let host = self.target.app.host.thumbnailer.lock().unwrap().clone();
        let (source, out, video) = (modified_text(&original), modified_text(&thumb), asset.is_video);
        let rendered = tokio::task::spawn_blocking(move || {
            let rendered = render_thumbnail(host.as_ref(), &source, &out, video);
            if rendered.path.is_none() {
                let _ = std::fs::write(&out, PLACEHOLDER_THUMBNAIL);
            }
            rendered
        })
        .await
        .map_err(|e| e.to_string())?;

        let resolved = resolve_capture_time(&CaptureInputs {
            embedded: rendered.embedded.wall,
            immich_local: asset.local_time,
            immich_from_metadata: asset.has_metadata_date,
            file_name: Some(&asset.file_name),
            created_at: Some(asset.created),
            time_zone: asset.time_zone.as_deref(),
            modified: rendered.embedded.instant.or(asset.modified),
            now: None,
        });
        // Where it was taken: what Immich read from the file, else what the file itself says.
        let exif = &detail["exifInfo"];
        let (mut latitude, mut longitude) = (exif["latitude"].as_f64(), exif["longitude"].as_f64());
        if !is_valid_coordinate(latitude, longitude) {
            latitude = rendered.latitude;
            longitude = rendered.longitude;
        }
        let located = is_valid_coordinate(latitude, longitude);
        let sidecar = sidecar_from_immich(
            &detail,
            &SidecarInputs {
                resolved: &resolved,
                imported_at_ms: chrono::Utc::now().timestamp_millis(),
                visibility: &asset.visibility,
                favorite: asset.favorite,
                duration_seconds_from_file: rendered.duration_seconds,
                latitude: located.then_some(latitude).flatten(),
                longitude: located.then_some(longitude).flatten(),
            },
        );
        let meta = scratch.join(format!("{index}.xmp"));
        std::fs::write(&meta, build_xmp(&sidecar)).map_err(|e| e.to_string())?;

        if !same.1.is_empty() {
            let incoming = PhotoMetadata {
                captured: Some(resolved.wall_ms),
                captured_from_metadata: resolved.source == DateSource::FileMetadata || resolved.source == DateSource::ImmichMetadata,
                latitude: sidecar.latitude,
                longitude: sidecar.longitude,
                description: sidecar.description.clone(),
                rating: sidecar.rating,
                tags: sidecar.tags.iter().map(|t| t.rsplit('/').next().unwrap_or(t).to_string()).collect(),
            };
            let (checker, matches) = (checker.clone(), same.1.clone());
            let verdict = tokio::task::spawn_blocking(move || checker.judge(&matches, &incoming)).await.map_err(|e| e.to_string())?;
            let lacks_clip = matches!(&verdict, DuplicateVerdict::Duplicate(known) if known.record.as_ref().is_some_and(|r| !r.has(flag::LIVE)));
            let (clip_path, clip_extension, clip_id) = if lacks_clip { self.download_clip(asset, scratch, index, on_bytes).await } else { (None, None, None) };
            return Ok(Prepared {
                asset: asset.clone(),
                name: name.into(),
                original_path: original,
                thumb_path: thumb,
                meta_path: meta,
                wall: resolved.wall_ms,
                latitude: located.then_some(latitude).flatten(),
                longitude: located.then_some(longitude).flatten(),
                clip_path,
                clip_extension,
                clip_id,
                stack_id: sidecar.stack_id.clone(),
                stack_primary: sidecar.stack_primary.unwrap_or(false),
                verdict: Some(verdict),
            });
        }

        let (clip_path, clip_extension, clip_id) = self.download_clip(asset, scratch, index, on_bytes).await;

        Ok(Prepared {
            asset: asset.clone(),
            name: name.into(),
            original_path: original,
            thumb_path: thumb,
            meta_path: meta,
            wall: resolved.wall_ms,
            latitude: located.then_some(latitude).flatten(),
            longitude: located.then_some(longitude).flatten(),
            clip_path,
            clip_extension,
            clip_id,
            stack_id: sidecar.stack_id.clone(),
            stack_primary: sidecar.stack_primary.unwrap_or(false),
            verdict: None,
        })
    }

    /// The live photo clip of `asset`, if it has one: where it was downloaded, the extension its
    /// entry gets and its item id. A clip that can't be had is left out, with a warning.
    async fn download_clip(&self, asset: &ImmichAsset, scratch: &Path, index: usize, on_bytes: &(dyn Fn(u64) + Send + Sync)) -> (Option<PathBuf>, Option<String>, Option<String>) {
        let (Some(motion_id), false) = (&asset.live_photo_video_id, asset.is_video) else { return (None, None, None) };
        let clip: Result<_, String> = async {
            let Some(clip) = self.client.asset(motion_id).await.map_err(|e| e.to_string())? else { return Ok((None, None, None)) };
            let clip_extension = Path::new(&clip.file_name).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
            let file = scratch.join(format!("{index}.clip{}", if clip_extension.is_empty() { ".mov" } else { &clip_extension }));
            self.client.download_original(motion_id, &file, Some(&clip.checksum), on_bytes).await.map_err(|e| e.to_string())?;
            let extension = if clip_extension.is_empty() || !is_video_file(&clip.file_name) { ".mov".to_string() } else { clip_extension };
            Ok((Some(file), Some(extension), item_id_from_checksum(&clip.checksum)))
        }
        .await;
        clip.unwrap_or_else(|e| {
            log::warn!("live photo clip of {} skipped: {e}", asset.file_name);
            (None, None, None)
        })
    }

    // --- albums --------------------------------------------------------------------------------

    async fn import_albums(&self, albums: &[(ImmichAlbum, Value)]) -> Result<(usize, usize), String> {
        if albums.is_empty() {
            return Ok((0, 0));
        }
        // An album can reference an archived asset (it lives in its own library, not main) as
        // readily as any other, so members are resolved against both.
        let mut items = self.target.items_by_id(&LibraryRef::main()).await?;
        items.extend(self.target.items_by_id(&LibraryRef::named(&self.options.archived_library_name)).await?);
        let have_details = self.target.album_details_names(&LibraryRef::main()).await?;
        let (mut created, mut entries) = (0, 0);
        self.target.begin_import()?;
        let outcome: Result<(), String> = async {
            for (i, (album, detail)) in albums.iter().enumerate() {
                if self.cancelled() {
                    break;
                }
                self.report_counts(&format!("Album {}", album.name), Some(albums.len()), Some(i), Some(i), None);
                let name = album_name(&album.name);
                let assets: Vec<&Value> = detail["assets"].as_array().into_iter().flatten().filter(|a| a.is_object()).collect();
                let mut members: Vec<BrowserItem> = Vec::new();
                let mut cover = None;
                let cover_id = &detail["albumThumbnailAssetId"];
                for asset in &assets {
                    let Some(item) = asset["checksum"].as_str().and_then(item_id_from_checksum).and_then(|id| items.get(&id)) else { continue };
                    members.push(item.clone());
                    if &asset["id"] == cover_id {
                        cover = Some(item.name.clone());
                    }
                }
                let existing = self.target.album_names(&LibraryRef::main(), &name).await?;
                let fresh: Vec<BrowserItem> = members.iter().filter(|m| !existing.contains(&m.name)).cloned().collect();
                if members.is_empty() && !assets.is_empty() {
                    self.problem(format!("Album \"{name}\": none of its {} assets were imported.", assets.len()));
                }
                if !fresh.is_empty() {
                    self.target.add_to_album(&LibraryRef::main(), &name, &fresh).await?;
                    if existing.is_empty() {
                        created += 1;
                    }
                    entries += fresh.len();
                }
                if !have_details.contains(&album_details_name_for(&name)) {
                    self.write_album_details(&name, detail, cover).await?;
                    if fresh.is_empty() && existing.is_empty() {
                        created += 1;
                    }
                }
            }
            Ok(())
        }
        .await;
        let cancel = self.token.clone();
        self.target.commit_import(&move || cancel.is_cancelled()).await?;
        outcome?;
        Ok((created, entries))
    }

    /// An album's own details: everything Immich says about it except the asset list, plus the
    /// cover as one of our photo names.
    async fn write_album_details(&self, name: &str, detail: &Value, cover: Option<String>) -> Result<(), String> {
        let mut immich = detail.clone();
        if let Some(object) = immich.as_object_mut() {
            object.remove("assets");
        }
        let scratch = self.target.scratch()?;
        let file = scratch.join("album.json");
        let text = serde_json::to_string_pretty(&json!({"format": "bunkerli-album/1", "name": name, "source": "immich", "description": detail["description"], "cover": cover, "immich": immich})).map_err(|e| e.to_string())?;
        std::fs::write(&file, text).map_err(|e| e.to_string())?;
        let upload = UploadRequest { parent_path: LibraryRef::main().album_details(), name: album_details_name_for(name), local_source_path: modified_text(&file) };
        let result = self.target.upload(&[upload], &HashMap::new(), &HashSet::new(), None, None, &HashMap::new()).await.map(|_| ());
        let _ = std::fs::remove_dir_all(&scratch);
        result
    }
}

struct Built {
    uploads: Vec<UploadRequest>,
    item_ids: HashMap<String, String>,
    record_ops: Vec<Value>,
    duplicate_ops: Vec<Value>,
    semantic_ops: Vec<Value>,
    faces_ops: Vec<Value>,
    copies: HashMap<String, Vec<Vec<String>>>,
}

fn delete_files(item: &Prepared) {
    for path in [Some(&item.original_path), Some(&item.thumb_path), Some(&item.meta_path), item.clip_path.as_ref()].into_iter().flatten() {
        let _ = std::fs::remove_file(path);
    }
}

