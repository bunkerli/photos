//! What every import from another service into the vault shares (`import_controller.dart`,
//! `import_history.dart`): it outlives the screen and lives as long as the open vault; its
//! settings are kept as a job while it is under way so it restarts when the vault next opens;
//! and its upload batch is resumable, so a run cut short by a quit and carried on afterwards is
//! still one version.
//!
//! A source (Immich, Takeout, Apple Photos, dropped files) implements [ImportWork], keeps its
//! job, and starts a run with [ImportController::run_job].

pub mod history;
pub mod job_file;
pub mod secrets;
pub mod worker_pool;
pub mod host;
pub mod hub;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::jobs::activity::{Activity, ActivityProgress, ActivityKind, ActivityRegistry, ActivityState};
use crate::jobs::{BoxFuture, CancelToken, Callback, Listeners, Listening};
use crate::uploads::{FileUploadProgress, UploadBatch};
pub use history::{ImportEnd, ImportHistoryStore, ImportRecord};

/// How often the import screen's figures and file list are read again from the store at most.
const FILES_EVERY: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportStage {
    Idle,
    Running,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportFilePhase {
    Downloading,
    Preparing,
    Enriching,
    Chunking,
    Uploading,
    Uploaded,
    Skipped,
    Failed,
}

/// One file's step in an import, for the live list. `key` identifies it across events.
#[derive(Clone, Debug)]
pub struct ImportFileEvent {
    pub key: String,
    pub name: String,
    pub phase: ImportFilePhase,
    pub size: Option<u64>,
    pub bytes: Option<u64>,
    pub error: Option<String>,
    pub upload: Option<FileUploadProgress>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportFileState {
    Downloading,
    Preparing,
    Enriching,
    Chunking,
    Uploading,
    Failed,
}

impl ImportFileState {
    fn rank(self) -> u8 {
        match self {
            ImportFileState::Uploading => 0,
            ImportFileState::Chunking => 1,
            ImportFileState::Enriching => 2,
            ImportFileState::Preparing => 3,
            ImportFileState::Downloading => 4,
            ImportFileState::Failed => 5,
        }
    }
}

/// One file the import is working on right now, for the live list.
#[derive(Clone, Debug)]
pub struct ImportFileRow {
    pub key: String,
    pub name: String,
    pub size: Option<u64>,
    pub bytes: Option<u64>,
    pub upload: Option<FileUploadProgress>,
    pub state: ImportFileState,
    pub error: Option<String>,
}

/// What an import has got through, as every import screen shows it. `discovering` while it is
/// still finding what to import; `note` says where from and to, or what it is doing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportFigures {
    pub discovering: bool,
    pub files_done: u64,
    pub files_total: u64,
    pub bytes_done: u64,
    /// Of `bytes_total`, what has gone up to the vault; `bytes_done` is what has come down.
    pub bytes_uploaded: u64,
    pub bytes_total: u64,
    pub imported: u64,
    pub already_there: u64,
    pub failed: u64,
    pub note: Option<String>,
}

impl ImportFigures {
    /// Whether there is anything to measure progress against yet.
    pub fn measurable(&self) -> bool {
        !self.discovering && self.files_total > 0
    }

    /// By size, counting each byte twice (down, then up); by count when the sizes aren't known.
    pub fn fraction(&self) -> f64 {
        if self.bytes_total > 0 {
            ((self.bytes_done + self.bytes_uploaded) as f64 / (2.0 * self.bytes_total as f64)).clamp(0.0, 1.0)
        } else if self.files_total > 0 {
            (self.files_done as f64 / self.files_total as f64).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

/// What an earlier run of a resumed job had got through, which the files left to do no longer
/// show: those files are in the vault now, so the new run lists them as already there.
#[derive(Clone, Copy, Debug, Default)]
struct Carried {
    files_done: u64,
    files_total: u64,
    imported: u64,
    bytes_done: u64,
    bytes_uploaded: u64,
}

impl Carried {
    fn from_json(json: &Value) -> Option<Carried> {
        let n = |k: &str| json[k].as_u64().unwrap_or(0);
        json.is_object().then(|| Carried { files_done: n("filesDone"), files_total: n("filesTotal"), imported: n("imported"), bytes_done: n("bytesDone"), bytes_uploaded: n("bytesUploaded") })
    }

    fn to_json(self) -> Value {
        json!({"filesDone": self.files_done, "filesTotal": self.files_total, "imported": self.imported, "bytesDone": self.bytes_done, "bytesUploaded": self.bytes_uploaded})
    }

    fn apply(self, m: ImportFigures) -> ImportFigures {
        if self.files_total == 0 {
            return m;
        }
        ImportFigures {
            discovering: m.discovering,
            files_done: m.files_done + self.files_done,
            files_total: if m.files_total > 0 { m.files_total + self.files_done } else { self.files_total },
            bytes_done: m.bytes_done + self.bytes_done,
            bytes_uploaded: m.bytes_uploaded + self.bytes_uploaded,
            bytes_total: m.bytes_total,
            imported: m.imported + self.imported,
            already_there: m.already_there.saturating_sub(self.imported),
            failed: m.failed,
            note: m.note,
        }
    }
}

/// What a controller needs of the open vault, so it can be tried without one.
pub trait ImportHost: Send + Sync {
    /// The vault's own folder: history, listings and progress are kept here.
    fn dir(&self) -> PathBuf;
    fn activities(&self) -> Arc<ActivityRegistry>;
    /// The upload batch with `id`, opened again if a quit cut it short, owned by `owner`.
    fn open_batch(&self, id: &str, owner: &str) -> Result<UploadBatch, String>;
    fn close_batch(&self, batch: &UploadBatch) -> Result<(), String>;
    /// Commits what a cut-short run of `owner` left held.
    fn release_held(&self, owner: &str) -> Result<(), String>;
    /// How many of the batch's files are in each state (`committed`, `uploaded`, `failed`, ...).
    fn batch_files(&self, batch_id: &str) -> Option<BTreeMap<String, i64>>;
    /// Calls `on_change` whenever the batch with `batch_id` or one of its files moves on, for as
    /// long as the subscription is kept; `true` with it. Until the batch exists, whenever any
    /// operation moves on (so the caller can watch the batch once it does); `false` with it.
    fn watch_batch(&self, _batch_id: Option<&str>, _on_change: Arc<dyn Fn() + Send + Sync>) -> Option<(bunkerli_store::Subscription, bool)> {
        None
    }
}

/// The part of an import that is its own: what it brings in and how it reads its figures.
pub trait ImportWork: Send + Sync {
    /// Names this import's resumable upload batches and its files.
    fn owner(&self) -> String;

    /// What the imports of this service are called on the Imports screen.
    fn source_name(&self) -> String {
        self.owner()
    }

    /// What this import is, for its row on the Imports screen and its record.
    fn title(&self) -> String {
        self.source_name()
    }

    /// A line about where an import came from and went, kept in its record.
    fn record_detail(&self, figures: &ImportFigures) -> String {
        figures.note.clone().unwrap_or_default()
    }

    fn max_workers(&self) -> usize;

    /// What the current run has got through so far; a run carried on after a restart only
    /// measures what was left to do.
    fn measured(&self) -> ImportFigures;

    /// Whether the last run was stopped before it finished.
    fn stopped(&self) -> bool;

    /// What went wrong with single files in the last run, one line each.
    fn problems(&self) -> Vec<String>;

    /// What the run that just ended was set up to bring in, for its record. Nothing secret.
    fn job_settings(&self) -> Option<Value> {
        None
    }

    /// Whether completed imports retain their discovered file lists with their history records.
    fn keep_listing_in_history(&self) -> bool {
        false
    }

    /// Whether `retry` can continue `record`'s import.
    fn can_retry(&self, _record: &ImportRecord) -> bool {
        false
    }

    /// Whether a resumed run goes over every file of the job again, counting what earlier runs did
    /// itself (as done, not as already there), so their saved figures are not added on.
    fn rescans_on_resume(&self) -> bool {
        false
    }

    /// Forgets the job, so nothing is resumed.
    fn forget_job(&self) {}

    /// Keeps a new worker count in the job, so a resumed run uses it too.
    fn save_job_workers(&self, _workers: usize) {}

    /// Clears what the last run reported, before a new one or when dismissed.
    fn reset_result(&self);

    /// Called when the worker count changes, to apply it to the running work.
    fn workers_changed(&self, _workers: usize) {}

    fn describe_error(&self, error: &str) -> String {
        error.to_string()
    }

    /// Called once a run's record is saved.
    fn recorded(&self, _record: &ImportRecord) {}

    /// Figures of its own for the result, after the common ones (label, value).
    fn extra_stats(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

struct State {
    records: Vec<ImportRecord>,
    last_record: Option<ImportRecord>,
    stage: ImportStage,
    error: Option<String>,
    workers: usize,
    retrying_record_id: Option<String>,
    /// Files whose encrypted bytes are on the server, waiting for the batch's commit.
    sent_count: u64,
    rows: Vec<ImportFileRow>,
    carried: Carried,
    files: Option<BTreeMap<String, i64>>,
    last_progress_save: Instant,
    saving_progress: bool,
    activity_on: bool,
}

pub const LISTED: usize = 60;

pub struct ImportController {
    host: Arc<dyn ImportHost>,
    work: Arc<dyn ImportWork>,
    history: ImportHistoryStore,
    state: Mutex<State>,
    cancel: Mutex<Arc<CancelToken>>,
    listeners: Arc<Listeners>,
    last_notify: Mutex<Instant>,
    /// Held while the batch's files are counted, so that an older count never replaces a newer one.
    counting: Mutex<()>,
    disposed: AtomicBool,
    me: Weak<ImportController>,
}

impl ImportController {
    pub fn new(host: Arc<dyn ImportHost>, work: Arc<dyn ImportWork>, workers: usize) -> Arc<ImportController> {
        let controller = Arc::new_cyclic(|me| ImportController {
            history: ImportHistoryStore::new(&host.dir()),
            host,
            work,
            state: Mutex::new(State {
                records: Vec::new(),
                last_record: None,
                stage: ImportStage::Idle,
                error: None,
                workers,
                retrying_record_id: None,
                sent_count: 0,
                rows: Vec::new(),
                carried: Carried::default(),
                files: None,
                last_progress_save: Instant::now(),
                saving_progress: false,
                activity_on: false,
            }),
            cancel: Mutex::new(CancelToken::new()),
            listeners: Listeners::new(),
            last_notify: Mutex::new(Instant::now() - Duration::from_secs(1)),
            counting: Mutex::new(()),
            disposed: AtomicBool::new(false),
            me: me.clone(),
        });
        controller.load_history();
        controller
    }

    pub fn work(&self) -> &Arc<dyn ImportWork> {
        &self.work
    }

    pub fn owner(&self) -> String {
        self.work.owner()
    }

    pub fn source_name(&self) -> String {
        self.work.source_name()
    }

    pub fn title(&self) -> String {
        self.work.title()
    }

    pub fn listen(&self, f: Callback) -> Listening {
        self.listeners.add(f)
    }

    pub fn disposed(&self) -> bool {
        self.disposed.load(Ordering::SeqCst)
    }

    pub fn stage(&self) -> ImportStage {
        self.state.lock().unwrap().stage
    }

    pub fn is_running(&self) -> bool {
        self.stage() == ImportStage::Running
    }

    pub fn is_stopping(&self) -> bool {
        self.is_running() && self.cancel_token().is_cancelled()
    }

    pub fn cancel_token(&self) -> Arc<CancelToken> {
        self.cancel.lock().unwrap().clone()
    }

    pub fn error(&self) -> Option<String> {
        self.state.lock().unwrap().error.clone()
    }

    pub fn workers(&self) -> usize {
        self.state.lock().unwrap().workers
    }

    pub fn max_workers(&self) -> usize {
        self.work.max_workers()
    }

    /// The store's count once it has been asked about the run's batch, so it covers earlier runs
    /// of a resumed job too.
    pub fn sent_count(&self) -> u64 {
        let s = self.state.lock().unwrap();
        s.files.as_ref().map_or(s.sent_count, |f| ["uploaded", "committed"].iter().filter_map(|k| f.get(*k)).sum::<i64>().max(0) as u64)
    }

    pub fn records(&self) -> Vec<ImportRecord> {
        self.state.lock().unwrap().records.clone()
    }

    pub fn last_record(&self) -> Option<ImportRecord> {
        self.state.lock().unwrap().last_record.clone()
    }

    pub fn retrying_record_id(&self) -> Option<String> {
        self.state.lock().unwrap().retrying_record_id.clone()
    }

    pub fn problems(&self) -> Vec<String> {
        self.work.problems()
    }

    pub fn extra_stats(&self) -> Vec<(String, String)> {
        self.work.extra_stats()
    }

    pub fn stopped(&self) -> bool {
        self.work.stopped()
    }

    fn load_history(self: &Arc<Self>) {
        let (me, name) = (self.clone(), self.source_name());
        let loaded = self.history.load();
        let mut s = me.state.lock().unwrap();
        let known: Vec<String> = s.records.iter().map(|r| r.id.clone()).collect();
        let extra: Vec<ImportRecord> = loaded.into_iter().filter(|r| r.source == name && !known.contains(&r.id)).collect();
        s.records.extend(extra);
        drop(s);
        me.notify();
    }

    pub fn record_by_id(&self, id: &str) -> Option<ImportRecord> {
        self.state.lock().unwrap().records.iter().find(|r| r.id == id).cloned().or_else(|| self.history.load().into_iter().find(|r| r.id == id))
    }

    /// The run's upload batch: the one the job named, carried on if a quit cut it short.
    pub fn open_batch(&self, id: &str) -> Result<UploadBatch, String> {
        self.host.open_batch(id, &self.owner())
    }

    /// Commits `batch`, unless the controller is going away with the run unfinished (the app or
    /// vault is closing): then it stays open for the resumed run to finish as one version.
    pub fn close_batch(&self, batch: &UploadBatch) -> Result<(), String> {
        if self.disposed() { Ok(()) } else { self.host.close_batch(batch) }
    }

    pub fn new_batch_id(&self) -> String {
        bunkerli_core::vault::random_id()
    }

    fn batch_id(&self) -> Option<String> {
        self.work.job_settings().and_then(|j| j["batchId"].as_str().map(String::from))
    }

    // --- figures -------------------------------------------------------------------------------

    /// What the running import has got through so far, including what a run before a restart did.
    /// Once the store has been asked about the run's upload batch, how many files are imported
    /// (uploaded) and how many failed (including any that cannot be committed) are the store's
    /// count of its files, not a tally kept here; `measured` only adds what never became a file,
    /// such as a download that failed.
    pub fn figures(&self) -> ImportFigures {
        let measured = self.work.measured();
        let (carried, files) = {
            let s = self.state.lock().unwrap();
            (s.carried, s.files.clone())
        };
        let base = if self.work.rescans_on_resume() && measured.measurable() { measured.clone() } else { carried.apply(measured.clone()) };
        let Some(files) = files else { return base };
        let count = |k: &str| files.get(k).copied().unwrap_or(0).max(0) as u64;
        ImportFigures { imported: count("committed") + count("uploaded"), failed: measured.failed + count("failed"), ..base }
    }

    /// How the last run ended: failed when it errored or any file failed, unless it was stopped.
    pub fn outcome(&self) -> ImportEnd {
        {
            let s = self.state.lock().unwrap();
            if s.stage == ImportStage::Done {
                if let Some(record) = &s.last_record {
                    return record.shown_outcome();
                }
            }
            if s.error.is_some() {
                return ImportEnd::Failed;
            }
        }
        if self.work.stopped() {
            ImportEnd::Stopped
        } else if self.figures().failed > 0 {
            ImportEnd::Failed
        } else {
            ImportEnd::Finished
        }
    }

    /// The files being worked on right now, furthest along first. Bounded: files that are done
    /// are only counted.
    pub fn files(&self) -> Vec<ImportFileRow> {
        let mut rows = self.state.lock().unwrap().rows.clone();
        rows.sort_by_key(|r| r.state.rank());
        rows.truncate(LISTED);
        rows
    }

    /// How far the run has got: `ImportFigures::fraction`, but by count it also counts the share
    /// of each file still being encrypted or sent, so a big file moves the bar before it finishes.
    pub fn fraction(&self) -> f64 {
        let f = self.figures();
        if f.bytes_total > 0 || f.files_total == 0 {
            return f.fraction();
        }
        let mut partial = 0.0;
        for row in &self.state.lock().unwrap().rows {
            let Some(up) = row.upload else { continue };
            partial += match row.state {
                ImportFileState::Chunking if up.chunk_total > 0 => 0.5 * up.chunked as f64 / up.chunk_total as f64,
                ImportFileState::Uploading if up.to_send > 0 => 0.5 + 0.5 * (up.sent as f64 / up.to_send as f64).clamp(0.0, 1.0),
                _ => 0.0,
            };
        }
        ((f.files_done as f64 + partial) / f.files_total as f64).clamp(0.0, 1.0)
    }

    /// Changes how many files are worked on at once, straight away and for the rest of this job.
    pub fn set_workers(self: &Arc<Self>, value: usize) {
        let clamped = value.clamp(1, self.max_workers().max(1));
        let running = {
            let mut s = self.state.lock().unwrap();
            if clamped == s.workers {
                return;
            }
            s.workers = clamped;
            s.stage == ImportStage::Running
        };
        self.work.workers_changed(clamped);
        if running {
            self.work.save_job_workers(clamped);
        }
        self.notify();
    }

    // --- listings and progress on disk ---------------------------------------------------------

    fn listing_path(&self, batch_id: &str) -> PathBuf {
        self.host.dir().join(format!("{}_listing_{batch_id}.json", self.owner()))
    }

    fn progress_path(&self) -> PathBuf {
        self.host.dir().join(format!("{}_progress.json", self.owner()))
    }

    pub fn has_listing(&self, batch_id: &str) -> bool {
        self.listing_path(batch_id).exists()
    }

    /// What the job with `batch_id` found to import, if it saved that: a run carried on after a
    /// restart starts from it instead of looking through the service again.
    pub fn load_listing(&self, batch_id: &str) -> Option<Value> {
        let text = std::fs::read_to_string(self.listing_path(batch_id)).ok()?;
        let json: Value = serde_json::from_str(&text).map_err(|e| log::warn!("could not read the saved {} listing: {e}", self.owner())).ok()?;
        (json["batchId"].as_str() == Some(batch_id)).then(|| json["listing"].clone())
    }

    /// Saves what the job with `batch_id` found to import, once it has finished looking.
    pub fn save_listing(&self, batch_id: &str, listing: &Value) {
        let path = self.listing_path(batch_id);
        if let Err(e) = write_atomic(&path, &json!({"batchId": batch_id, "listing": listing}).to_string()) {
            log::warn!("could not save the {} listing: {e}", self.owner());
        }
    }

    pub fn discard_listing(&self, batch_id: &str) {
        let path = self.listing_path(batch_id);
        if self.load_listing(batch_id).is_some() {
            let _ = std::fs::remove_file(path);
        }
    }

    fn save_progress(self: &Arc<Self>) {
        let snapshot = {
            let mut s = self.state.lock().unwrap();
            if s.stage != ImportStage::Running || s.saving_progress || s.last_progress_save.elapsed() < Duration::from_secs(2) {
                return;
            }
            drop(s);
            let m = self.work.measured();
            if m.discovering || m.files_total == 0 {
                return;
            }
            let f = self.figures();
            s = self.state.lock().unwrap();
            s.last_progress_save = Instant::now();
            s.saving_progress = true;
            Carried { files_done: f.files_done.saturating_sub(f.failed), files_total: f.files_total, imported: f.imported, bytes_done: f.bytes_done, bytes_uploaded: f.bytes_uploaded }
        };
        let (me, path) = (self.clone(), self.progress_path());
        std::thread::spawn(move || {
            if let Err(e) = write_atomic(&path, &snapshot.to_json().to_string()) {
                log::warn!("could not save the {} progress: {e}", me.owner());
            }
            me.state.lock().unwrap().saving_progress = false;
        });
    }

    fn load_progress(&self) -> Carried {
        std::fs::read_to_string(self.progress_path()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|j| Carried::from_json(&j)).unwrap_or_default()
    }

    fn discard_progress(&self) {
        let _ = std::fs::remove_file(self.progress_path());
    }

    fn forget(&self, keep_listing: bool) {
        let batch_id = self.batch_id();
        self.discard_progress();
        self.work.forget_job();
        if let (false, Some(id)) = (keep_listing, batch_id) {
            self.discard_listing(&id);
        }
    }

    // --- records -------------------------------------------------------------------------------

    fn record(self: &Arc<Self>, started_ms: i64, retry_of: Option<&ImportRecord>) {
        let f = self.figures();
        let job = self.work.job_settings();
        let batch_id = job.as_ref().and_then(|j| j["batchId"].as_str().map(String::from));
        let listing_id = match batch_id {
            Some(id) if self.has_listing(&id) => Some(id),
            _ => retry_of.and_then(|r| r.listing_id.clone()),
        };
        let stopped = self.work.stopped();
        let error = self.error();
        let outcome = if retry_of.is_some() && stopped { ImportEnd::Failed } else { self.outcome_now(&f, stopped, &error) };
        let record = ImportRecord {
            id: retry_of.map(|r| r.id.clone()).unwrap_or_else(bunkerli_core::vault::random_id),
            source: self.source_name(),
            title: Some(self.title()),
            detail: self.work.record_detail(&f),
            started_at_ms: retry_of.map_or(started_ms, |r| r.started_at_ms),
            ended_at_ms: now_ms(),
            outcome,
            imported: retry_of.map_or(0, |r| r.imported) + f.imported,
            already_there: match retry_of {
                None => f.already_there,
                Some(r) => r.already_there.max(f.already_there.saturating_sub(r.imported)),
            },
            failed: match retry_of {
                Some(r) if stopped || error.is_some() => r.failed.max(f.failed),
                _ => f.failed,
            },
            bytes: retry_of.map_or(0, |r| r.bytes) + f.bytes_done,
            error,
            listing_id,
            job,
        };
        let removed: Vec<ImportRecord> = {
            let mut s = self.state.lock().unwrap();
            s.last_record = Some(record.clone());
            let mut updated = vec![record.clone()];
            updated.extend(s.records.iter().filter(|r| r.id != record.id).cloned());
            let removed = updated.split_off(updated.len().min(ImportHistoryStore::KEEP));
            s.records = updated.clone();
            drop(s);
            self.history.save(&updated, Some(&self.source_name()));
            removed
        };
        for old in removed {
            if let (true, Some(id)) = (old.source == self.source_name(), old.listing_id) {
                self.discard_listing(&id);
            }
        }
        self.work.recorded(&record);
    }

    /// The outcome before a record exists for the run.
    fn outcome_now(&self, f: &ImportFigures, stopped: bool, error: &Option<String>) -> ImportEnd {
        if error.is_some() {
            ImportEnd::Failed
        } else if stopped {
            ImportEnd::Stopped
        } else if f.failed > 0 {
            ImportEnd::Failed
        } else {
            ImportEnd::Finished
        }
    }

    // --- running -------------------------------------------------------------------------------

    /// Runs `body` as this import's run: the job is forgotten when it finishes or is stopped, and
    /// kept if it fails or the app closes first, so the next launch carries on. `resumed` says
    /// this carries on a run an earlier launch cut short, so its figures carry on too.
    pub async fn run_job<F>(self: &Arc<Self>, body: F, retry_of: Option<ImportRecord>, resumed: bool)
    where
        F: FnOnce(Arc<ImportController>) -> BoxFuture<'static, Result<(), String>>,
    {
        let carried = if resumed {
            self.load_progress()
        } else {
            self.discard_progress();
            Carried::default()
        };
        if !(resumed && self.is_running()) {
            *self.cancel.lock().unwrap() = CancelToken::new();
        }
        {
            let mut s = self.state.lock().unwrap();
            s.carried = carried;
            s.last_progress_save = Instant::now();
            s.files = None;
            s.retrying_record_id = retry_of.as_ref().map(|r| r.id.clone());
            s.rows.clear();
            s.sent_count = 0;
            s.error = None;
            s.stage = ImportStage::Running;
            s.last_record = None;
        }
        self.work.reset_result();
        let started = now_ms();
        let refresher = self.follow_files();
        self.notify();
        let result = body(self.clone()).await;
        match &result {
            Ok(()) => {
                self.refresh_files();
                if !self.disposed() {
                    let outcome = self.outcome_now(&self.figures(), self.work.stopped(), &None);
                    let keep = self.work.keep_listing_in_history() || outcome == ImportEnd::Failed || (retry_of.is_some() && self.work.stopped());
                    self.forget(keep);
                }
            }
            Err(e) => {
                log::warn!("{} import stopped: {e}", self.owner());
                self.state.lock().unwrap().error = Some(self.work.describe_error(e));
            }
        }
        refresher.abort();
        self.refresh_files();
        {
            let mut s = self.state.lock().unwrap();
            s.rows.retain(|r| r.state == ImportFileState::Failed);
        }
        if !self.disposed() {
            self.record(started, retry_of.as_ref());
        }
        {
            let mut s = self.state.lock().unwrap();
            s.stage = ImportStage::Done;
            s.retrying_record_id = None;
        }
        self.notify();
    }

    /// Reads the status of the run's batch again whenever the store says it moved on, while it
    /// runs: at once for the first change, then at most every 500 ms. Changes that come meanwhile
    /// wake one more read, not one each.
    fn follow_files(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let me = self.clone();
        let spawn = async move {
            let wake = Arc::new(tokio::sync::Notify::new());
            let notify = wake.clone();
            let on_change: Arc<dyn Fn() + Send + Sync> = Arc::new(move || notify.notify_one());
            let mut watch: Option<(bunkerli_store::Subscription, bool)> = None;
            loop {
                if !watch.as_ref().is_some_and(|w| w.1) {
                    watch = me.host.watch_batch(me.batch_id().as_deref(), on_change.clone()).or(watch);
                }
                let reader = me.clone();
                let read_at = tokio::time::Instant::now();
                let _ = tokio::task::spawn_blocking(move || reader.refresh_files()).await;
                wake.notified().await;
                tokio::time::sleep_until(read_at + FILES_EVERY).await;
            }
        };
        match tokio::runtime::Handle::try_current() {
            Ok(handle) => handle.spawn(spawn),
            Err(_) => bunkerli_core::blobs::runtime().spawn(spawn),
        }
    }

    fn refresh_files(self: &Arc<Self>) {
        let Some(id) = self.batch_id() else { return };
        if self.disposed() {
            return;
        }
        let counted = {
            let _counting = self.counting.lock().unwrap();
            let files = self.host.batch_files(&id);
            let counted = files.is_some();
            if counted {
                self.state.lock().unwrap().files = files;
            }
            counted
        };
        if counted {
            self.notify();
        }
    }

    /// Shows a job found at launch as running, with the figures its earlier run had reached, while
    /// the run gets ready to carry it on (signing in to the service again). A stop asked for now
    /// stops the run as soon as it starts.
    pub fn resuming(self: &Arc<Self>) {
        *self.cancel.lock().unwrap() = CancelToken::new();
        let carried = self.load_progress();
        {
            let mut s = self.state.lock().unwrap();
            s.carried = carried;
            s.error = None;
            s.stage = ImportStage::Running;
        }
        self.notify();
    }

    /// A job was there but can't be carried on (signed out of the service, say): commit what the
    /// cut-short run had queued so nothing waits behind it, and say why.
    pub fn cannot_resume(self: &Arc<Self>, message: &str) {
        let _ = self.host.release_held(&self.owner());
        if self.disposed() {
            return;
        }
        self.work.reset_result();
        {
            let mut s = self.state.lock().unwrap();
            s.error = Some(message.to_string());
            s.stage = ImportStage::Done;
        }
        self.notify();
    }

    /// No job to carry on: anything a cut-short run left held is committed.
    pub fn nothing_to_resume(&self) {
        if let Err(e) = self.host.release_held(&self.owner()) {
            log::warn!("{}: could not release held batches: {e}", self.owner());
        }
    }

    /// Asks the run to finish what is in flight and stop for good.
    pub fn stop(self: &Arc<Self>) {
        if !self.is_running() || self.cancel_token().is_cancelled() {
            return;
        }
        self.cancel_token().cancel();
        self.notify();
    }

    /// Clears a finished run so the screen's form comes back, and forgets the job.
    pub fn dismiss(self: &Arc<Self>) {
        let keep_listing = {
            let mut s = self.state.lock().unwrap();
            if s.stage == ImportStage::Running {
                return;
            }
            let keep = self.work.keep_listing_in_history() || s.last_record.as_ref().is_some_and(|r| r.shown_outcome() == ImportEnd::Failed);
            s.stage = ImportStage::Idle;
            s.error = None;
            s.last_record = None;
            s.files = None;
            keep
        };
        self.work.reset_result();
        self.forget(keep_listing);
        let _ = self.host.release_held(&self.owner());
        self.notify();
    }

    /// Updates the live list from one file's step.
    pub fn on_file(self: &Arc<Self>, e: ImportFileEvent) {
        {
            let mut s = self.state.lock().unwrap();
            match e.phase {
                ImportFilePhase::Uploaded => {
                    if let Some(i) = s.rows.iter().position(|r| r.key == e.key) {
                        s.rows.remove(i);
                        s.sent_count += 1;
                    }
                    drop(s);
                    return self.notify_throttled();
                }
                ImportFilePhase::Skipped => {
                    s.rows.retain(|r| r.key != e.key);
                    drop(s);
                    return self.notify_throttled();
                }
                _ => {}
            }
            let index = match s.rows.iter().position(|r| r.key == e.key) {
                Some(i) => i,
                None => {
                    s.rows.push(ImportFileRow { key: e.key.clone(), name: e.name.clone(), size: e.size, bytes: None, upload: None, state: ImportFileState::Downloading, error: None });
                    s.rows.len() - 1
                }
            };
            let row = &mut s.rows[index];
            row.bytes = e.bytes.or(row.bytes);
            row.upload = e.upload.or(row.upload);
            row.state = match e.phase {
                ImportFilePhase::Downloading => ImportFileState::Downloading,
                ImportFilePhase::Preparing => ImportFileState::Preparing,
                ImportFilePhase::Enriching => ImportFileState::Enriching,
                ImportFilePhase::Chunking => ImportFileState::Chunking,
                ImportFilePhase::Uploading | ImportFilePhase::Uploaded | ImportFilePhase::Skipped => ImportFileState::Uploading,
                ImportFilePhase::Failed => ImportFileState::Failed,
            };
            row.error = e.error.clone();
        }
        if e.phase == ImportFilePhase::Failed { self.notify() } else { self.notify_throttled() }
    }

    pub fn notify_throttled(self: &Arc<Self>) {
        {
            let mut last = self.last_notify.lock().unwrap();
            if last.elapsed() < Duration::from_millis(250) {
                return;
            }
            *last = Instant::now();
        }
        self.notify();
    }

    pub fn notify(self: &Arc<Self>) {
        if self.disposed() {
            return;
        }
        self.sync_activity();
        self.save_progress();
        self.listeners.notify();
    }

    // --- the Sync > Activity row ---------------------------------------------------------------

    fn sync_activity(self: &Arc<Self>) {
        let running = self.is_running();
        let activities = self.host.activities();
        let id = format!("import:{}", self.owner());
        let on = std::mem::replace(&mut self.state.lock().unwrap().activity_on, running);
        if running && !on {
            let (describer, progress, stopper) = (self.me.clone(), self.me.clone(), self.me.clone());
            activities.add(Activity {
                id,
                kind: ActivityKind::Import,
                describe: Arc::new(move || describer.upgrade().map_or_else(String::new, |c| c.activity_description())),
                state: ActivityState::Running,
                waiting_for: None,
                error: None,
                progress: Some(Arc::new(move || progress.upgrade().map_or(ActivityProgress::Indeterminate, |c| c.activity_progress()))),
                run_now: None,
                stop: Some(Arc::new(move || {
                    if let Some(c) = stopper.upgrade() {
                        c.stop();
                    }
                })),
            });
        } else if !running && on {
            activities.remove(&id, true);
        }
    }

    fn activity_description(&self) -> String {
        let (name, f) = (self.source_name(), self.figures());
        if !self.is_running() {
            format!("Imported from {name}")
        } else if self.is_stopping() {
            format!("Stopping the import from {name}")
        } else if f.discovering {
            format!("Looking through {name} for files to import")
        } else if f.files_total > 0 {
            format!("Importing {} files from {name}", f.files_total)
        } else {
            format!("Importing from {name}")
        }
    }

    fn activity_progress(&self) -> ActivityProgress {
        let f = self.figures();
        if !f.measurable() {
            return ActivityProgress::Indeterminate;
        }
        ActivityProgress::Count { done: f.files_done, total: f.files_total, unit: "file".into() }
    }

    pub fn dispose(&self) {
        self.disposed.store(true, Ordering::SeqCst);
        self.cancel_token().cancel();
        let id = format!("import:{}", self.owner());
        self.host.activities().remove(&id, false);
    }
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn write_atomic(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, text)?;
    std::fs::rename(&temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    struct Host {
        dir: tempfile::TempDir,
        activities: Arc<ActivityRegistry>,
        released: Mutex<Vec<String>>,
    }

    impl ImportHost for Host {
        fn dir(&self) -> PathBuf {
            self.dir.path().to_path_buf()
        }
        fn activities(&self) -> Arc<ActivityRegistry> {
            self.activities.clone()
        }
        fn open_batch(&self, _id: &str, _owner: &str) -> Result<UploadBatch, String> {
            Err("no vault".into())
        }
        fn close_batch(&self, _batch: &UploadBatch) -> Result<(), String> {
            Ok(())
        }
        fn release_held(&self, owner: &str) -> Result<(), String> {
            self.released.lock().unwrap().push(owner.into());
            Ok(())
        }
        fn batch_files(&self, _batch_id: &str) -> Option<BTreeMap<String, i64>> {
            None
        }
    }

    #[derive(Default)]
    struct Work {
        total: AtomicU64,
        done: AtomicU64,
        failed: AtomicU64,
        stopped: AtomicBool,
    }

    impl ImportWork for Work {
        fn owner(&self) -> String {
            "test".into()
        }
        fn source_name(&self) -> String {
            "Test source".into()
        }
        fn max_workers(&self) -> usize {
            4
        }
        fn measured(&self) -> ImportFigures {
            let load = |a: &AtomicU64| a.load(Ordering::SeqCst);
            ImportFigures { files_total: load(&self.total), files_done: load(&self.done), imported: load(&self.done), failed: load(&self.failed), ..Default::default() }
        }
        fn stopped(&self) -> bool {
            self.stopped.load(Ordering::SeqCst)
        }
        fn problems(&self) -> Vec<String> {
            Vec::new()
        }
        fn reset_result(&self) {
            self.total.store(0, Ordering::SeqCst);
            self.done.store(0, Ordering::SeqCst);
            self.failed.store(0, Ordering::SeqCst);
        }
    }

    fn controller() -> (Arc<ImportController>, Arc<Work>, Arc<Host>) {
        let host = Arc::new(Host { dir: tempfile::tempdir().unwrap(), activities: ActivityRegistry::new(), released: Mutex::new(Vec::new()) });
        let work = Arc::new(Work::default());
        (ImportController::new(host.clone(), work.clone(), 2), work, host)
    }

    #[tokio::test]
    async fn a_run_is_recorded_and_dismissed() {
        let (c, work, host) = controller();
        assert_eq!((c.stage(), c.workers()), (ImportStage::Idle, 2));
        let w = work.clone();
        c.run_job(
            move |c| {
                Box::pin(async move {
                    w.total.store(3, Ordering::SeqCst);
                    assert!(c.is_running());
                    assert_eq!(host_activity_rows(&c), 1, "a running import is an activity");
                    c.on_file(ImportFileEvent { key: "a".into(), name: "a.jpg".into(), phase: ImportFilePhase::Uploading, size: Some(10), bytes: None, error: None, upload: None });
                    assert_eq!(c.files().len(), 1);
                    c.on_file(ImportFileEvent { key: "a".into(), name: "a.jpg".into(), phase: ImportFilePhase::Uploaded, size: None, bytes: None, error: None, upload: None });
                    assert_eq!((c.files().len(), c.sent_count()), (0, 1));
                    w.done.store(3, Ordering::SeqCst);
                    Ok(())
                })
            },
            None,
            false,
        )
        .await;
        assert_eq!(c.stage(), ImportStage::Done);
        let record = c.last_record().expect("the run is recorded");
        assert_eq!((record.source.as_str(), record.imported, record.outcome), ("Test source", 3, ImportEnd::Finished));
        assert_eq!(ImportHistoryStore::new(&c.host.dir()).load().len(), 1);
        c.dismiss();
        assert_eq!((c.stage(), c.last_record().is_none()), (ImportStage::Idle, true));
        assert_eq!(c.records().len(), 1, "the record stays in the list");
        assert_eq!(host.released.lock().unwrap().len(), 1, "dismissing releases held batches");
        assert!(host.activities.all().iter().all(|a| a.id != "import:test" || a.state == ActivityState::Done));
    }

    fn host_activity_rows(c: &ImportController) -> usize {
        c.host.activities().all().iter().filter(|a| a.id == "import:test").count()
    }

    #[tokio::test]
    async fn an_error_fails_the_run_and_a_stop_is_a_stop() {
        let (c, work, _host) = controller();
        c.run_job(|_| Box::pin(async { Err("the server said no".to_string()) }), None, false).await;
        assert_eq!((c.outcome(), c.error().as_deref()), (ImportEnd::Failed, Some("the server said no")));
        assert_eq!(c.last_record().unwrap().error.as_deref(), Some("the server said no"));
        c.dismiss();
        let w = work.clone();
        c.run_job(
            move |c| {
                Box::pin(async move {
                    c.stop();
                    assert!(c.is_stopping());
                    w.stopped.store(true, Ordering::SeqCst);
                    Ok(())
                })
            },
            None,
            false,
        )
        .await;
        assert_eq!(c.last_record().unwrap().outcome, ImportEnd::Stopped);
        assert_eq!(c.records().len(), 2);
    }

    #[test]
    fn workers_stay_within_what_the_import_allows() {
        let (c, _work, _host) = controller();
        c.set_workers(9);
        assert_eq!(c.workers(), 4);
        c.set_workers(0);
        assert_eq!(c.workers(), 1);
    }

    #[tokio::test]
    async fn a_job_shows_as_running_while_it_waits_to_resume_and_a_stop_then_carries_into_the_run() {
        let (c, work, host) = controller();
        let saved = Carried { files_done: 40, files_total: 100, imported: 38, bytes_done: 1000, bytes_uploaded: 900 };
        std::fs::write(c.progress_path(), saved.to_json().to_string()).unwrap();
        c.resuming();
        assert!(c.is_running());
        assert_eq!(host_activity_rows(&c), 1, "a resuming import is an activity");
        assert_eq!((c.figures().files_done, c.figures().imported), (40, 38));
        c.stop();
        assert!(c.is_stopping());
        let w = work.clone();
        c.run_job(
            move |c| {
                Box::pin(async move {
                    assert!(c.cancel_token().is_cancelled(), "the stop asked for while resuming reaches the run");
                    w.stopped.store(true, Ordering::SeqCst);
                    Ok(())
                })
            },
            None,
            true,
        )
        .await;
        assert_eq!(c.last_record().unwrap().outcome, ImportEnd::Stopped);
        let (c, _work, host2) = controller();
        drop(host);
        c.resuming();
        c.cannot_resume("Could not resume the import: offline");
        assert_eq!((c.stage(), c.error().as_deref()), (ImportStage::Done, Some("Could not resume the import: offline")));
        assert_eq!(host2.released.lock().unwrap().len(), 1, "a job that cannot resume releases its held batches");
    }

    #[test]
    fn a_resumed_run_adds_what_the_earlier_one_did() {
        let carried = Carried { files_done: 40, files_total: 100, imported: 38, bytes_done: 1000, bytes_uploaded: 900 };
        let now = carried.apply(ImportFigures { files_total: 60, files_done: 10, imported: 10, already_there: 40, ..Default::default() });
        assert_eq!((now.files_done, now.files_total, now.imported, now.already_there), (50, 100, 48, 2));
        let fraction = ImportFigures { files_total: 10, files_done: 5, ..Default::default() }.fraction();
        assert!((fraction - 0.5).abs() < 1e-9);
    }
}
