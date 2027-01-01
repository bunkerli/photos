//! Photo search for the open vault (`semantic_search_service.dart`, `semantic_search_controller.dart`,
//! `semantic_index_job.dart`): the index job makes a vector of each photo's thumbnail with the
//! host's image model and keeps them in the library's `.search.v1` index; a query is turned into
//! a vector with the text model and matched against them.
//!
//! A scan holds one upload batch: each photo's vector goes into it as an index edit as soon as it
//! is made, and the scan is one commit when the batch is closed.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use super::duplicate_check::discover_libraries;
use super::importer::SemanticImportHook;
use super::library::PhotoLibrary;
use super::library_job::{LibraryJob, LibraryWork};
use super::model::{LibraryRef, Photo};
use super::semantic::{ClipTokenizer, DIMENSIONS, IMAGE_VALUES, MODEL_ID, SemanticVectorFile, create_semantic_op, delete_semantic_op, normalized, semantic_image_tensor};
use super::semantic_projection::{EmbeddingEntry, clear_embeddings, embedding_vectors, embeddings_index, put_embeddings, search_embeddings, set_embeddings_model};
use bunkerli_app::files::IndexEdits;
use bunkerli_app::jobs::gate::PowerPolicy;
use bunkerli_app::jobs::{ActivityProgress, BoxFuture, Callback, CancelToken, JobRun, Listeners, Listening, WorkUnit};
use bunkerli_app::settings::JobSettings;
use bunkerli_app::synced_settings::{SyncedSettings, SyncedVaultSettings};
use bunkerli_app::vault::VaultApp;

pub const SEARCH_JOB: &str = "semantic_search";
const SEARCH_LIMIT: usize = 200;
const MINIMUM_SCORE: f64 = 0.18;

/// The host's two halves of the model (ONNX Runtime on Apple). Called from background threads.
pub trait SemanticEncoder: Send + Sync {
    /// The image tower's raw output for one `IMAGE_VALUES` tensor.
    fn encode_image(&self, pixels: Vec<f32>) -> Option<Vec<f32>>;
    /// The text tower's raw output for one tokenized query.
    fn encode_text(&self, input_ids: Vec<i32>, attention_mask: Vec<i32>) -> Option<Vec<f32>>;
    /// The tokenizer's `tokenizer.json`, as text.
    fn tokenizer(&self) -> Option<String>;
}

/// The encoder the host hands over once it has started.
#[derive(Default)]
pub struct EncoderSlot(Mutex<Option<Arc<dyn SemanticEncoder>>>);

impl EncoderSlot {
    pub fn set(&self, encoder: Arc<dyn SemanticEncoder>) {
        *self.0.lock().unwrap() = Some(encoder);
    }

    fn get(&self) -> Option<Arc<dyn SemanticEncoder>> {
        self.0.lock().unwrap().clone()
    }
}

/// An image's vector from an encoded thumbnail, unit length.
fn embed_image(encoder: &dyn SemanticEncoder, thumbnail: &[u8]) -> Result<Vec<f32>, String> {
    let pixels = semantic_image_tensor(thumbnail)?;
    debug_assert_eq!(pixels.len(), IMAGE_VALUES);
    let raw = encoder.encode_image(pixels).ok_or("The image model could not run")?;
    if raw.len() != DIMENSIONS {
        return Err("Unexpected semantic image output length".into());
    }
    normalized(&raw).ok_or_else(|| "Empty semantic image output".into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanProgress {
    pub done: usize,
    pub total: usize,
}

/// One library's search (`SemanticSearchController`): which photos have vectors, how a scan is
/// getting on, and the search itself.
pub struct SemanticSearchController {
    app: Arc<VaultApp>,
    pub lib: LibraryRef,
    enabled: Arc<dyn Fn() -> bool + Send + Sync>,
    files: Mutex<HashMap<String, EmbeddingEntry>>,
    loaded: AtomicBool,
    generation: AtomicU64,
    scan_progress: Mutex<Option<ScanProgress>>,
    listeners: Arc<Listeners>,
    disposed: AtomicBool,
}

impl SemanticSearchController {
    fn new(app: Arc<VaultApp>, lib: LibraryRef, enabled: Arc<dyn Fn() -> bool + Send + Sync>) -> Arc<SemanticSearchController> {
        Arc::new(SemanticSearchController {
            app,
            lib,
            enabled,
            files: Mutex::new(HashMap::new()),
            loaded: AtomicBool::new(false),
            generation: AtomicU64::new(0),
            scan_progress: Mutex::new(None),
            listeners: Listeners::new(),
            disposed: AtomicBool::new(false),
        })
    }

    fn lib_path(&self) -> String {
        self.lib.root.join("/")
    }

    pub fn listen(&self, f: Callback) -> Listening {
        self.listeners.add(f)
    }

    fn notify(&self) {
        if !self.disposed.load(Ordering::SeqCst) {
            self.listeners.notify();
        }
    }

    pub fn active(&self) -> bool {
        !self.disposed.load(Ordering::SeqCst) && (self.enabled)()
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    pub fn loaded(&self) -> bool {
        self.loaded.load(Ordering::SeqCst)
    }

    pub fn scan_progress(&self) -> Option<ScanProgress> {
        *self.scan_progress.lock().unwrap()
    }

    fn entry_of(&self, photo: &str) -> Option<EmbeddingEntry> {
        self.files.lock().unwrap().get(photo).cloned()
    }

    fn eligible(photo: &Photo) -> bool {
        !photo.is_video() && !photo.is_pending() && photo.record_id().is_some() && photo.thumb.as_ref().and_then(|t| t.hash.as_ref()).is_some()
    }

    pub fn needs_embedding(&self, photo: &Photo) -> bool {
        if !Self::eligible(photo) || photo.hash().is_none() {
            return false;
        }
        let files = self.files.lock().unwrap();
        let entry = files.get(photo.record_id().unwrap());
        entry.map(|e| e.model.as_str()) != Some(MODEL_ID) || entry.map(|e| Some(&e.content_hash)) != Some(photo.thumb.as_ref().and_then(|t| t.hash.as_ref()))
    }

    pub fn needs_rekey(&self, photo: &Photo) -> bool {
        let Some(id) = photo.record_id() else { return false };
        let Some(entry) = self.entry_of(id) else { return false };
        photo.record.as_ref().is_some_and(|r| r.key != entry.rkey) && !self.needs_embedding(photo)
    }

    /// Whether most of the library's vectors are still to be made (the search screen says so).
    pub fn is_rebuilding(&self, photos: &[Arc<Photo>]) -> bool {
        if self.scan_progress().is_some() {
            return true;
        }
        let eligible: Vec<&Arc<Photo>> = photos.iter().filter(|p| Self::eligible(p)).collect();
        if eligible.is_empty() {
            return false;
        }
        if !self.loaded() && self.files.lock().unwrap().is_empty() {
            return true;
        }
        let behind = eligible.iter().filter(|p| self.needs_embedding(p)).count();
        behind > 50 && behind * 10 > eligible.len()
    }

    fn install_index(&self, rows: Vec<EmbeddingEntry>, generation: u64) {
        if !self.active() || generation != self.generation() {
            return;
        }
        *self.files.lock().unwrap() = rows.into_iter().map(|e| (e.photo.clone(), e)).collect();
        self.loaded.store(true, Ordering::SeqCst);
        self.notify();
    }

    fn begin_scan(&self, total: usize, generation: u64) {
        if !self.active() || generation != self.generation() {
            return;
        }
        *self.scan_progress.lock().unwrap() = Some(ScanProgress { done: 0, total });
        self.notify();
    }

    fn record_embedding(&self, photo: &str, key: &str, file: &SemanticVectorFile, done: usize, total: usize, generation: u64) {
        if !self.active() || generation != self.generation() {
            return;
        }
        self.files.lock().unwrap().insert(photo.into(), EmbeddingEntry { photo: photo.into(), rkey: key.into(), model: file.model.clone(), content_hash: file.content_hash.clone() });
        *self.scan_progress.lock().unwrap() = Some(ScanProgress { done, total });
        self.notify();
    }

    fn finish_scan(&self, generation: u64) {
        if generation != self.generation() {
            return;
        }
        *self.scan_progress.lock().unwrap() = None;
        self.notify();
    }

    /// The record ids of the photos that best match `query` (the vector of the query text, unit
    /// length), best first. Slow: call off the main thread.
    pub fn search(&self, query: &[f32], cancel: &CancelToken) -> Result<Vec<String>, String> {
        if !self.active() {
            return Ok(Vec::new());
        }
        let generation = self.generation();
        let lib = self.lib_path();
        let found = self.app.store.read(|db| search_embeddings(db, &lib, MODEL_ID, query, SEARCH_LIMIT, MINIMUM_SCORE)).map_err(|e| e.to_string())?;
        if cancel.is_cancelled() || !self.active() || generation != self.generation() {
            return Ok(Vec::new());
        }
        Ok(found.into_iter().map(|(photo, _)| photo).collect())
    }

    pub fn clear_local(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.files.lock().unwrap().clear();
        self.loaded.store(false, Ordering::SeqCst);
        *self.scan_progress.lock().unwrap() = None;
        self.notify();
    }

    pub fn dispose(&self) {
        self.disposed.store(true, Ordering::SeqCst);
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    /// Reads which photos have vectors from the projection, and says which model it holds.
    async fn update_index(&self) -> Result<(), String> {
        if !self.active() {
            return Ok(());
        }
        let generation = self.generation();
        let lib = self.lib_path();
        let rows = self
            .app
            .store
            .write(|tx| {
                let rows = embeddings_index(tx, &lib)?;
                set_embeddings_model(tx, &lib, MODEL_ID, DIMENSIONS)?;
                Ok(rows)
            })
            .map_err(|e| e.to_string())?;
        self.install_index(rows, generation);
        Ok(())
    }
}

struct Work {
    pending: Vec<Arc<Photo>>,
    moves: Vec<Arc<Photo>>,
    orphans: Vec<String>,
}

impl Work {
    fn is_empty(&self) -> bool {
        self.pending.is_empty() && self.moves.is_empty() && self.orphans.is_empty()
    }

    fn count(&self) -> usize {
        self.pending.len() + self.moves.len() + self.orphans.len()
    }
}

fn work_of(controller: &SemanticSearchController, photos: &[Arc<Photo>]) -> Work {
    let mut known = std::collections::HashSet::new();
    let (mut pending, mut moves) = (Vec::new(), Vec::new());
    for photo in photos {
        if let Some(id) = photo.record_id() {
            known.insert(id.to_string());
        }
        if controller.needs_embedding(photo) {
            pending.push(photo.clone());
        } else if controller.needs_rekey(photo) {
            moves.push(photo.clone());
        }
    }
    let orphans = if known.is_empty() { Vec::new() } else { controller.files.lock().unwrap().keys().filter(|id| !known.contains(*id)).cloned().collect() };
    Work { pending, moves, orphans }
}

/// The search feature of the open vault (`SemanticSearchService`).
pub struct SemanticSearchService {
    app: Arc<VaultApp>,
    synced: Arc<SyncedSettings>,
    pub encoder: Arc<EncoderSlot>,
    tokenizer: Mutex<Option<Arc<ClipTokenizer>>>,
    controllers: Mutex<HashMap<String, Arc<SemanticSearchController>>>,
    job: Mutex<Option<Arc<LibraryJob>>>,
    work: Mutex<Option<Arc<SemanticIndexWork>>>,
    was_enabled: AtomicBool,
    clearing: AtomicBool,
    model_error: Mutex<Option<String>>,
    listeners: Arc<Listeners>,
    me: Weak<SemanticSearchService>,
    _watching: Mutex<Vec<Listening>>,
}

impl SemanticSearchService {
    /// Registers the index job with the vault's scheduler (before it is started).
    pub fn new(app: Arc<VaultApp>, synced: Arc<SyncedSettings>, power: Arc<PowerPolicy>) -> Arc<SemanticSearchService> {
        let service = Arc::new_cyclic(|me: &Weak<SemanticSearchService>| SemanticSearchService {
            app: app.clone(),
            synced: synced.clone(),
            encoder: Arc::new(EncoderSlot::default()),
            tokenizer: Mutex::new(None),
            controllers: Mutex::new(HashMap::new()),
            job: Mutex::new(None),
            work: Mutex::new(None),
            was_enabled: AtomicBool::new(false),
            clearing: AtomicBool::new(false),
            model_error: Mutex::new(None),
            listeners: Listeners::new(),
            me: me.clone(),
            _watching: Mutex::new(Vec::new()),
        });
        service.was_enabled.store(service.enabled(), Ordering::SeqCst);
        let work = Arc::new(SemanticIndexWork { service: service.me.clone(), scanned_roots: Mutex::new(HashMap::new()), detected_roots: Mutex::new(HashMap::new()), indexing: tokio::sync::Mutex::new(()) });
        let of = service.me.clone();
        let settings: Arc<dyn Fn() -> JobSettings + Send + Sync> = Arc::new(move || of.upgrade().map(|s| s.settings()).unwrap_or(JobSettings { enabled: false, only_while_charging: true, background: false }));
        let job = LibraryJob::new(app.clone(), work.clone(), settings, power);
        app.jobs.register(job.clone());
        *service.job.lock().unwrap() = Some(job);
        *service.work.lock().unwrap() = Some(work);
        let relay = service.listeners.clone();
        service._watching.lock().unwrap().push(app.jobs.listen(Arc::new(move || relay.notify())));
        let changed = service.me.clone();
        synced.settings.add_listener(move || {
            if let Some(me) = changed.upgrade() {
                me.preferences_changed();
            }
        });
        service
    }

    pub fn listen(&self, f: Callback) -> Listening {
        self.listeners.add(f)
    }

    fn values(&self) -> SyncedVaultSettings {
        self.synced.settings.value()
    }

    pub fn enabled(&self) -> bool {
        self.values().photo_search_enabled.as_ref().map(|s| s.value).unwrap_or(false)
    }

    pub fn only_while_charging(&self) -> bool {
        false
    }

    pub fn settings(&self) -> JobSettings {
        JobSettings { enabled: self.enabled() && !self.clearing.load(Ordering::SeqCst), only_while_charging: self.only_while_charging(), background: false }
    }

    pub fn model_error(&self) -> Option<String> {
        self.model_error.lock().unwrap().clone()
    }

    pub fn controller_for(&self, lib: &LibraryRef) -> Arc<SemanticSearchController> {
        let of = self.me.clone();
        self.controllers
            .lock()
            .unwrap()
            .entry(lib.id.clone())
            .or_insert_with(|| SemanticSearchController::new(self.app.clone(), lib.clone(), Arc::new(move || of.upgrade().is_some_and(|s| s.enabled() && !s.clearing.load(Ordering::SeqCst)))))
            .clone()
    }

    pub fn set_enabled(&self, on: bool) -> Result<(), String> {
        self.synced.update(|s, stamp| SyncedVaultSettings { photo_search_enabled: Some(stamp.of(on)), ..s.clone() }).map_err(|e| e.to_string())?;
        self.app.jobs.poke();
        Ok(())
    }

    pub fn set_only_while_charging(&self, on: bool) -> Result<(), String> {
        self.synced.update(|s, stamp| SyncedVaultSettings { photo_search_only_while_charging: Some(stamp.of(on)), ..s.clone() }).map_err(|e| e.to_string())
    }

    fn tokenizer(&self, encoder: &dyn SemanticEncoder) -> Result<Arc<ClipTokenizer>, String> {
        if let Some(t) = self.tokenizer.lock().unwrap().clone() {
            return Ok(t);
        }
        let json = encoder.tokenizer().ok_or("The search tokenizer is missing")?;
        let tokenizer = Arc::new(ClipTokenizer::from_json(&json)?);
        *self.tokenizer.lock().unwrap() = Some(tokenizer.clone());
        Ok(tokenizer)
    }

    /// The vector of `query`, unit length. Slow: call off the main thread.
    pub fn encode_query(&self, query: &str) -> Result<Vec<f32>, String> {
        let result = (|| {
            let encoder = self.encoder.get().ok_or("Photo search is not available on this device")?;
            let tokenizer = self.tokenizer(encoder.as_ref())?;
            let (ids, mask) = tokenizer.encode(query)?;
            let raw = encoder.encode_text(ids, mask).ok_or("The text model could not run")?;
            if raw.len() != DIMENSIONS {
                return Err("Unexpected semantic text output length".to_string());
            }
            normalized(&raw).ok_or_else(|| "Empty semantic text output".to_string())
        })();
        let error = result.as_ref().err().cloned();
        let changed = *self.model_error.lock().unwrap() != error;
        *self.model_error.lock().unwrap() = error;
        if changed {
            self.listeners.notify();
        }
        result
    }

    /// The record ids of the photos of `lib` that best match `query`, best first. Slow: call off
    /// the main thread.
    pub fn search(&self, lib: &LibraryRef, query: &str, cancel: &CancelToken) -> Result<Vec<String>, String> {
        let clean = query.trim();
        let controller = self.controller_for(lib);
        log::info!("search requested: active={}, characters={}", controller.active(), clean.chars().count());
        if !controller.active() || clean.is_empty() {
            return Ok(Vec::new());
        }
        let generation = controller.generation();
        let embedding = self.encode_query(clean)?;
        if cancel.is_cancelled() || !controller.active() || generation != controller.generation() {
            return Ok(Vec::new());
        }
        controller.search(&embedding, cancel)
    }

    fn preferences_changed(&self) {
        let now = self.enabled();
        let was = self.was_enabled.swap(now, Ordering::SeqCst);
        if was && !now {
            self.app.jobs.stop(SEARCH_JOB);
            if let Some(me) = self.me.upgrade() {
                bunkerli_core::blobs::runtime().spawn(async move { me.clear_local().await });
            }
        }
        if !was && now {
            self.app.jobs.store.forget(SEARCH_JOB, None);
            self.app.jobs.poke();
        }
        if let Some(job) = self.job.lock().unwrap().clone() {
            job.settings_changed();
        }
        self.listeners.notify();
    }

    async fn clear_local(&self) {
        if self.clearing.swap(true, Ordering::SeqCst) {
            return;
        }
        let work = self.work.lock().unwrap().clone();
        let _indexing = match &work {
            Some(work) => Some(work.indexing.lock().await),
            None => None,
        };
        let controllers: Vec<_> = self.controllers.lock().unwrap().values().cloned().collect();
        for controller in controllers {
            controller.clear_local();
        }
        if let Ok(libraries) = discover_libraries(&self.app).await {
            for lib in libraries {
                let path = lib.root.join("/");
                if let Err(e) = self.app.store.write(|tx| clear_embeddings(tx, &path)) {
                    log::warn!("could not clear search vectors of {}: {e}", lib.name);
                }
            }
        }
        *self.tokenizer.lock().unwrap() = None;
        self.clearing.store(false, Ordering::SeqCst);
        self.listeners.notify();
    }

    pub fn dispose(&self) {
        self.app.jobs.unregister(SEARCH_JOB);
        for controller in self.controllers.lock().unwrap().values() {
            controller.dispose();
        }
    }
}

impl SemanticImportHook for SemanticSearchService {
    fn import_enabled(&self) -> bool {
        let power = PowerPolicy::instance();
        self.enabled() && !power.on_battery() && !power.low_power_mode()
    }

    fn embed_for_import(&self, thumbnail_path: &str, thumbnail_hash: &str) -> Option<Vec<u8>> {
        if !self.import_enabled() {
            return None;
        }
        let encoder = self.encoder.get()?;
        let made = std::fs::read(thumbnail_path).map_err(|e| e.to_string()).and_then(|bytes| embed_image(encoder.as_ref(), &bytes));
        match made {
            Ok(embedding) => SemanticVectorFile::quantize(MODEL_ID, thumbnail_hash, &embedding).map(|f| f.encode()),
            Err(e) => {
                log::warn!("could not make semantic vector during import: {e}");
                None
            }
        }
    }
}

/// Lets the importers ask the service, which is made after them.
#[derive(Default)]
pub struct SemanticHookSlot(pub Mutex<Option<Weak<SemanticSearchService>>>);

impl SemanticImportHook for SemanticHookSlot {
    fn import_enabled(&self) -> bool {
        self.0.lock().unwrap().as_ref().and_then(Weak::upgrade).is_some_and(|s| s.import_enabled())
    }

    fn embed_for_import(&self, thumbnail_path: &str, thumbnail_hash: &str) -> Option<Vec<u8>> {
        let service = self.0.lock().unwrap().as_ref().and_then(Weak::upgrade)?;
        service.embed_for_import(thumbnail_path, thumbnail_hash)
    }
}

/// The index job's work on one library (`SemanticIndexJob`). Besides the photo index it follows
/// the library's whole folder, since a new thumbnail changes no record.
pub struct SemanticIndexWork {
    service: Weak<SemanticSearchService>,
    scanned_roots: Mutex<HashMap<String, String>>,
    detected_roots: Mutex<HashMap<String, String>>,
    indexing: tokio::sync::Mutex<()>,
}

impl SemanticIndexWork {
    fn service(&self) -> Result<Arc<SemanticSearchService>, String> {
        self.service.upgrade().ok_or_else(|| "photo search is closed".into())
    }

    async fn update_index(&self, controller: &SemanticSearchController) -> Result<(), String> {
        let _one = self.indexing.lock().await;
        controller.update_index().await
    }

    async fn embed(&self, service: &SemanticSearchService, controller: &Arc<SemanticSearchController>, photos: &[Arc<Photo>], run: &JobRun) -> Result<(), String> {
        if !controller.active() || !run.should_continue() {
            return Ok(());
        }
        let work = work_of(controller, photos);
        if work.is_empty() {
            return Ok(());
        }
        let app = &service.app;
        let generation = controller.generation();
        let index_path = controller.lib.search();
        let lib = controller.lib_path();
        let batch = app.open_upload_batch(None, None).map_err(|e| e.to_string())?;
        let batch_used = AtomicBool::new(false);
        let generated: Mutex<Vec<(String, String, Vec<u8>)>> = Mutex::new(Vec::new());
        let edit = |ops: Vec<serde_json::Value>| -> Result<(), String> {
            batch_used.store(true, Ordering::SeqCst);
            app.add_index_edits(&batch, &IndexEdits { index_path: index_path.clone(), ops }).map_err(|e| e.to_string())
        };
        let result = async {
            if !work.orphans.is_empty() {
                edit(work.orphans.iter().filter_map(|id| controller.entry_of(id)).map(|e| delete_semantic_op(&e.rkey)).collect())?;
            }
            if !work.moves.is_empty() {
                let ids: Vec<String> = work.moves.iter().filter_map(|p| p.record_id().map(String::from)).collect();
                let payloads = app.store.read(|db| embedding_vectors(db, &lib, &ids)).map_err(|e| e.to_string())?;
                for photo in &work.moves {
                    let id = photo.record_id().unwrap();
                    let Some(payload) = payloads.get(id) else { continue };
                    let key = photo.record.as_ref().unwrap().key.clone();
                    let mut ops = Vec::new();
                    if let Some(old) = controller.entry_of(id) {
                        ops.push(delete_semantic_op(&old.rkey));
                    }
                    ops.push(delete_semantic_op(&key));
                    ops.push(create_semantic_op(&key, photo.thumb.as_ref().and_then(|t| t.hash.as_deref()).unwrap_or(""), payload));
                    edit(ops)?;
                    generated.lock().unwrap().push((id.to_string(), key, payload.clone()));
                }
            }
            if !work.pending.is_empty() && run.should_continue() {
                let encoder = service.encoder.get().ok_or("Photo search is not available on this device")?;
                controller.begin_scan(work.pending.len(), generation);
                let total = work.pending.len();
                (run.report)(0, total);
                let mut done = 0;
                for chunk in work.pending.chunks(8) {
                    if !controller.active() || generation != controller.generation() || !run.should_continue() {
                        break;
                    }
                    let hashes: Vec<String> = chunk.iter().map(|p| p.thumb.as_ref().and_then(|t| t.hash.clone()).unwrap_or_default()).collect();
                    let previews = app.previews.clone();
                    let op = bunkerli_core::vault::Op::default();
                    let read = tokio::task::spawn_blocking(move || previews.read_small_files(&hashes, &op)).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
                    let encoding = encoder.clone();
                    let embedded = tokio::task::spawn_blocking(move || read.iter().map(|bytes| embed_image(encoding.as_ref(), bytes)).collect::<Vec<_>>()).await.map_err(|e| e.to_string())?;
                    for (photo, embedding) in chunk.iter().zip(embedded) {
                        if !controller.active() || generation != controller.generation() || !run.should_continue() {
                            break;
                        }
                        let embedding = match embedding {
                            Ok(e) => e,
                            Err(e) => {
                                log::warn!("could not make the search vector of {}: {e}", photo.name());
                                continue;
                            }
                        };
                        let thumb_hash = photo.thumb.as_ref().and_then(|t| t.hash.clone()).unwrap_or_default();
                        let Some(file) = SemanticVectorFile::quantize(MODEL_ID, &thumb_hash, &embedding) else { continue };
                        let payload = file.encode();
                        let key = photo.record.as_ref().unwrap().key.clone();
                        let id = photo.record_id().unwrap().to_string();
                        let mut ops = Vec::new();
                        if let Some(previous) = controller.entry_of(&id).map(|e| e.rkey).filter(|k| *k != key) {
                            ops.push(delete_semantic_op(&previous));
                        }
                        ops.push(delete_semantic_op(&key));
                        ops.push(create_semantic_op(&key, &thumb_hash, &payload));
                        edit(ops)?;
                        generated.lock().unwrap().push((id.clone(), key.clone(), payload));
                        done += 1;
                        controller.record_embedding(&id, &key, &file, done, total, generation);
                        (run.report)(done, total);
                    }
                }
            }
            Ok::<(), String>(())
        }
        .await;
        let closed = if batch_used.load(Ordering::SeqCst) {
            let closed = app.close_batch(&batch).map_err(|e| e.to_string());
            let generated = generated.into_inner().unwrap();
            if closed.is_ok() && controller.active() && generation == controller.generation() && run.should_continue() && !generated.is_empty() {
                if let Err(e) = app.store.write(|tx| put_embeddings(tx, &lib, &generated)) {
                    log::warn!("could not keep the new search vectors: {e}");
                }
            }
            closed
        } else {
            if let Err(e) = app.close_batch(&batch) {
                log::debug!("could not close the empty search batch: {e}");
            }
            Ok(())
        };
        controller.finish_scan(generation);
        result.and(closed)
    }
}

impl LibraryWork for SemanticIndexWork {
    fn name(&self) -> String {
        SEARCH_JOB.into()
    }

    fn describe(&self, unit: &WorkUnit) -> String {
        format!("Indexing photos in {}", unit.label)
    }

    fn coordination_version(&self) -> String {
        format!("semantic-3:{MODEL_ID}")
    }

    fn scan_progress(&self, lib: &LibraryRef) -> ActivityProgress {
        match self.service.upgrade().and_then(|s| s.controller_for(lib).scan_progress()) {
            Some(p) if p.total > 0 => ActivityProgress::Count { done: p.done as u64, total: p.total as u64, unit: "photo".into() },
            _ => ActivityProgress::Indeterminate,
        }
    }

    fn coverage_backlog<'a>(&'a self, lib: &'a LibraryRef, library: &'a Arc<PhotoLibrary>, cancel: &'a Arc<CancelToken>) -> BoxFuture<'a, Result<Option<i64>, String>> {
        Box::pin(async move {
            let controller = self.service()?.controller_for(lib);
            self.update_index(&controller).await?;
            if cancel.is_cancelled() {
                return Err("cancelled".into());
            }
            let work = work_of(&controller, &library.view().photos);
            if work.is_empty() {
                if let Some(root) = self.detected_roots.lock().unwrap().get(&lib.id).cloned() {
                    self.scanned_roots.lock().unwrap().insert(lib.id.clone(), root);
                }
            }
            Ok(Some(work.count() as i64))
        })
    }

    fn more_units<'a>(&'a self, local: &'a str, units: &'a [WorkUnit]) -> BoxFuture<'a, Result<Vec<WorkUnit>, String>> {
        Box::pin(async move {
            let service = self.service()?;
            let mut more = Vec::new();
            for lib in discover_libraries(&service.app).await.map_err(|e| e.to_string())? {
                let root = service.app.cx.engine.lookup(local, &lib.root).await.map_err(|e| e.to_string())?.and_then(|v| v["hash"].as_str().map(String::from));
                let Some(root) = root else { continue };
                self.detected_roots.lock().unwrap().insert(lib.id.clone(), root.clone());
                if self.scanned_roots.lock().unwrap().get(&lib.id) != Some(&root) && !units.iter().chain(&more).any(|u| u.id == lib.id) {
                    more.push(WorkUnit::new(lib.id.clone(), lib.name.clone()));
                }
            }
            Ok(more)
        })
    }

    fn adopted<'a>(&'a self, units: &'a [WorkUnit]) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let Ok(service) = self.service() else { return };
            let Ok(libraries) = discover_libraries(&service.app).await else { return };
            for unit in units {
                let Some(root) = self.detected_roots.lock().unwrap().get(&unit.id).cloned() else { continue };
                if self.scanned_roots.lock().unwrap().get(&unit.id) == Some(&root) {
                    continue;
                }
                let Some(lib) = libraries.iter().find(|l| l.id == unit.id) else { continue };
                match self.update_index(&service.controller_for(lib)).await {
                    Ok(()) => {
                        self.scanned_roots.lock().unwrap().insert(unit.id.clone(), root);
                    }
                    Err(e) => log::warn!("could not load adopted vectors for {}: {e}", unit.label),
                }
            }
        })
    }

    fn scan<'a>(&'a self, lib: &'a LibraryRef, library: &'a Arc<PhotoLibrary>, run: JobRun) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let service = self.service()?;
            let root = self.detected_roots.lock().unwrap().get(&lib.id).cloned();
            let controller = service.controller_for(lib);
            self.update_index(&controller).await?;
            if !run.should_continue() {
                return Ok(());
            }
            let photos = library.view().photos.clone();
            self.embed(&service, &controller, &photos, &run).await?;
            if run.should_continue() {
                self.update_index(&controller).await?;
            }
            if let (true, Some(root)) = (run.should_continue(), root) {
                self.scanned_roots.lock().unwrap().insert(lib.id.clone(), root);
            }
            Ok(())
        })
    }
}
