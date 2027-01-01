//! Imports from Immich into Photos (`immich_import_controller.dart`); see `ImportController` for
//! how it outlives the import screen and carries on after a restart. The run's settings are kept
//! as an [ImmichJob].

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use serde_json::Value;

use super::client::{ImmichAlbum, ImmichAuth, ImmichClient, ImmichError};
use super::importer::{ImmichImportProgress, ImmichImportResult, ImmichImporter, ImmichListing, MAX_WORKERS};
use super::job::{ImmichCredentials, ImmichJob, ImmichJobStore, ImmichRetryStore, SavedImmich};
use bunkerli_app::imports::host::AppHost;
use bunkerli_app::imports::secrets::Secrets;
use crate::imports::target::ImportTarget;
use bunkerli_app::imports::{ImportController, ImportEnd, ImportFigures, ImportRecord, ImportWork};
use crate::importer::{FaceImportHook, SemanticImportHook};
use bunkerli_app::vault::VaultApp;

pub const OWNER: &str = "immich";
const RESUMING: &str = "Resuming import…";

#[derive(Default)]
struct WorkState {
    progress: Option<ImmichImportProgress>,
    result: Option<ImmichImportResult>,
    listing_available: bool,
    last_job: Option<ImmichJob>,
    importer: Option<Arc<ImmichImporter>>,
    retryable: HashSet<String>,
    retry_previous_batch_id: Option<String>,
}

pub struct ImmichWork {
    state: Mutex<WorkState>,
    jobs: ImmichJobStore,
    retries: ImmichRetryStore,
    controller: OnceLock<Weak<ImportController>>,
}

impl ImportWork for ImmichWork {
    fn owner(&self) -> String {
        OWNER.into()
    }

    fn source_name(&self) -> String {
        "Immich".into()
    }

    fn title(&self) -> String {
        self.state.lock().unwrap().last_job.as_ref().map_or_else(|| "Immich".into(), ImmichJob::title)
    }

    fn keep_listing_in_history(&self) -> bool {
        true
    }

    fn max_workers(&self) -> usize {
        MAX_WORKERS
    }

    /// By count: Immich's listing doesn't reliably give sizes.
    fn measured(&self) -> ImportFigures {
        let s = self.state.lock().unwrap();
        let (p, r) = (s.progress.as_ref(), s.result.as_ref());
        ImportFigures {
            discovering: !s.listing_available,
            files_done: p.map_or(0, |p| p.committed as u64),
            files_total: p.map_or(0, |p| p.total as u64),
            bytes_done: p.map_or(0, |p| p.bytes),
            imported: r.map(|r| r.imported).or(p.map(|p| p.imported)).unwrap_or(0) as u64,
            already_there: r.map(|r| r.already_there).or(p.map(|p| p.already_there)).unwrap_or(0) as u64,
            failed: r.map(|r| r.failed).or(p.map(|p| p.failed)).unwrap_or(0) as u64,
            note: p.map(|p| p.phase.clone()),
            ..Default::default()
        }
    }

    fn stopped(&self) -> bool {
        self.state.lock().unwrap().result.as_ref().is_some_and(|r| r.cancelled)
    }

    fn problems(&self) -> Vec<String> {
        self.state.lock().unwrap().result.as_ref().map_or_else(Vec::new, |r| r.problems.clone())
    }

    fn job_settings(&self) -> Option<Value> {
        self.state.lock().unwrap().last_job.as_ref().map(ImmichJob::to_json)
    }

    fn can_retry(&self, record: &ImportRecord) -> bool {
        record.listing_id.is_some() && self.state.lock().unwrap().retryable.contains(&record.id)
    }

    fn forget_job(&self) {
        self.jobs.clear();
    }

    fn save_job_workers(&self, workers: usize) {
        self.jobs.save_workers(workers);
    }

    fn workers_changed(&self, workers: usize) {
        if let Some(importer) = self.state.lock().unwrap().importer.clone() {
            importer.set_workers(workers);
        }
    }

    fn describe_error(&self, error: &str) -> String {
        format!("The import stopped: {error}")
    }

    fn extra_stats(&self) -> Vec<(String, String)> {
        self.state.lock().unwrap().result.as_ref().map(|r| vec![("Albums".to_string(), format!("{} ({} entries)", r.albums, r.album_entries))]).unwrap_or_default()
    }

    fn reset_result(&self) {
        let mut s = self.state.lock().unwrap();
        s.progress = None;
        s.result = None;
    }

    /// A run that ended with failures keeps its login for a week so it can be retried.
    fn recorded(&self, record: &ImportRecord) {
        let (job, previous) = {
            let mut s = self.state.lock().unwrap();
            (s.last_job.clone(), s.retry_previous_batch_id.take())
        };
        let outcome = record.shown_outcome();
        if outcome == ImportEnd::Failed && record.job.is_some() && record.listing_id.is_some() {
            if let Some(job) = &job {
                self.retries.save(&record.id, job);
                self.state.lock().unwrap().retryable.insert(record.id.clone());
            }
        }
        if outcome == ImportEnd::Finished && job.as_ref().and_then(|j| j.record_id.as_deref()) == Some(&record.id) {
            self.retries.remove(&record.id);
            self.state.lock().unwrap().retryable.remove(&record.id);
        }
        if let (Some(previous), Some(controller)) = (previous, self.controller.get().and_then(Weak::upgrade)) {
            controller.discard_listing(&previous);
        }
    }
}

/// How the person signs in on the connect step.
pub enum ConnectAuth {
    ApiKey(String),
    Login { email: String, password: String, pin: Option<String> },
}

struct Connected {
    client: Arc<ImmichClient>,
    who: String,
}

pub struct ImmichImport {
    pub controller: Arc<ImportController>,
    work: Arc<ImmichWork>,
    app: Arc<VaultApp>,
    credentials: ImmichCredentials,
    faces: Option<Arc<dyn FaceImportHook>>,
    semantic: Option<Arc<dyn SemanticImportHook>>,
    duplicates_enabled: Arc<dyn Fn() -> bool + Send + Sync>,
    /// The signed-in client carried from the connect step to the start of the import.
    connected: Mutex<Option<Connected>>,
    starting_retry: AtomicBool,
}

impl ImmichImport {
    pub fn new(app: Arc<VaultApp>, secrets: Secrets, faces: Option<Arc<dyn FaceImportHook>>, semantic: Option<Arc<dyn SemanticImportHook>>, duplicates_enabled: Arc<dyn Fn() -> bool + Send + Sync>) -> Arc<ImmichImport> {
        let dir = app.session.root.clone();
        let retries = ImmichRetryStore::new(&dir, secrets.clone());
        let work = Arc::new(ImmichWork { state: Mutex::new(WorkState::default()), jobs: ImmichJobStore::new(&dir, secrets.clone()), retries, controller: OnceLock::new() });
        let controller = ImportController::new(Arc::new(AppHost(app.clone())), work.clone(), super::importer::DEFAULT_WORKERS);
        let _ = work.controller.set(Arc::downgrade(&controller));
        work.state.lock().unwrap().retryable = work.retries.record_ids();
        Arc::new(ImmichImport { controller, work, app, credentials: ImmichCredentials::new(&dir, secrets), faces, semantic, duplicates_enabled, connected: Mutex::new(None), starting_retry: AtomicBool::new(false) })
    }

    pub fn saved(&self) -> SavedImmich {
        self.credentials.load()
    }

    pub fn server_host(&self) -> Option<String> {
        self.work.state.lock().unwrap().last_job.as_ref().map(ImmichJob::host)
    }

    pub fn result(&self) -> Option<ImmichImportResult> {
        self.work.state.lock().unwrap().result.clone()
    }

    // --- the connect step ----------------------------------------------------------------------

    /// Step 1: signs in and confirms the server is reachable. Nothing is imported yet. Returns the
    /// account's name; the signed-in client is kept for `begin_connected`.
    pub async fn connect(&self, server_url: &str, auth: ConnectAuth) -> Result<String, ImmichError> {
        let (client, wants_key) = match &auth {
            ConnectAuth::ApiKey(key) => (ImmichClient::new(server_url, ImmichAuth::ApiKey(key.trim().into())), Some(key.trim().to_string())),
            ConnectAuth::Login { .. } => (ImmichClient::new(server_url, ImmichAuth::ApiKey(String::new())), None),
        };
        if let ConnectAuth::Login { email, password, pin } = &auth {
            client.login(email.trim(), password).await?;
            if let Some(pin) = pin.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
                client.unlock_locked_folder(pin).await?;
            }
        }
        let who = client.who_am_i().await?;
        self.credentials.save(&SavedImmich {
            server_url: server_url.trim().into(),
            api_key: wants_key.unwrap_or_default(),
            email: match &auth {
                ConnectAuth::Login { email, .. } => email.trim().into(),
                _ => String::new(),
            },
        });
        *self.connected.lock().unwrap() = Some(Connected { client, who: who.clone() });
        Ok(who)
    }

    /// The albums on the connected server.
    pub async fn albums(&self) -> Result<Vec<ImmichAlbum>, ImmichError> {
        let client = self.connected.lock().unwrap().as_ref().map(|c| c.client.clone()).ok_or_else(|| ImmichError::new("Connect to the server first."))?;
        client.albums().await
    }

    pub fn disconnect(&self) {
        *self.connected.lock().unwrap() = None;
    }

    /// Step 2: starts the import with the client `connect` signed in. `job` carries what to bring
    /// in; the sign-in is taken from the client.
    pub fn begin_connected(self: &Arc<Self>, mut job: ImmichJob) -> Result<(), String> {
        let connected = self.connected.lock().unwrap().take().ok_or("Connect to the server first.")?;
        match connected.client.auth() {
            ImmichAuth::ApiKey(key) => job.api_key = Some(key),
            ImmichAuth::Bearer(token) => job.token = Some(token),
        }
        self.begin(connected.client, &connected.who, job);
        Ok(())
    }

    /// Starts a run with an already signed-in `client`, remembering `job` so the run can be
    /// restarted if the app dies.
    pub fn begin(self: &Arc<Self>, client: Arc<ImmichClient>, who: &str, job: ImmichJob) {
        if self.controller.is_running() {
            return;
        }
        {
            let mut s = self.work.state.lock().unwrap();
            s.last_job = Some(job.clone());
            s.listing_available = false;
        }
        self.work.jobs.save(&job);
        self.spawn_run(client, job, format!("Connected as {who}"), None, None, false);
    }

    fn spawn_run(self: &Arc<Self>, client: Arc<ImmichClient>, job: ImmichJob, phase: String, listing: Option<ImmichListing>, retry_of: Option<ImportRecord>, resumed: bool) {
        let me = self.clone();
        bunkerli_core::blobs::runtime().spawn(async move {
            let controller = me.controller.clone();
            let runner = me.clone();
            controller.run_job(move |_| Box::pin(async move { runner.run(client, job, phase, listing).await }), retry_of, resumed).await;
        });
    }

    async fn run(self: Arc<Self>, client: Arc<ImmichClient>, job: ImmichJob, phase: String, listing: Option<ImmichListing>) -> Result<(), String> {
        let c = self.controller.clone();
        let saved = listing.or_else(|| c.load_listing(&job.batch_id).as_ref().and_then(ImmichListing::from_json));
        {
            let mut s = self.work.state.lock().unwrap();
            s.listing_available = saved.is_some();
            s.progress = Some(ImmichImportProgress { phase, ..Default::default() });
        }
        c.notify();
        c.set_workers(job.workers);
        let target = ImportTarget::new(self.app.clone(), self.faces.clone(), self.semantic.clone(), "immich", Some(job.batch_id.clone()), Some(OWNER.into()), {
            let c = c.clone();
            Arc::new(move || c.disposed())
        }, self.duplicates_enabled.clone());
        let (progress_to, file_to) = (self.clone(), c.clone());
        let importer = ImmichImporter::new(
            client,
            target,
            job.options(),
            c.cancel_token(),
            Arc::new(move |p| {
                progress_to.work.state.lock().unwrap().progress = Some(p);
                progress_to.controller.notify();
            }),
            Arc::new(move |e| file_to.on_file(e)),
        );
        self.work.state.lock().unwrap().importer = Some(importer.clone());
        let listed = self.clone();
        let result = importer
            .run(saved, &move |listing| {
                listed.controller.save_listing(&job.batch_id, &listing.to_json());
                listed.work.state.lock().unwrap().listing_available = true;
                listed.controller.notify();
            })
            .await;
        {
            let mut s = self.work.state.lock().unwrap();
            if s.importer.as_ref().is_some_and(|i| Arc::ptr_eq(i, &importer)) {
                s.importer = None;
            }
        }
        self.work.state.lock().unwrap().result = Some(result?);
        Ok(())
    }

    // --- retry and resume ----------------------------------------------------------------------

    pub fn can_retry(&self, record: &ImportRecord) -> bool {
        self.work.can_retry(record)
    }

    /// Continues `record`'s import with its original settings and history identity. Files already
    /// in the vault are skipped. False when its settings or sign-in are unavailable.
    pub async fn retry(self: &Arc<Self>, record: &ImportRecord) -> bool {
        if self.controller.is_running() || self.starting_retry.load(Ordering::SeqCst) {
            return true;
        }
        self.starting_retry.store(true, Ordering::SeqCst);
        let started = self.start_retry(record).await.is_some();
        self.starting_retry.store(false, Ordering::SeqCst);
        started
    }

    async fn start_retry(self: &Arc<Self>, record: &ImportRecord) -> Option<()> {
        let listing_id = record.listing_id.clone()?;
        let saved = ImmichJob::from_json(record.job.as_ref()?, None, None, None).filter(|j| j.vault_id == self.app.session.vault_id)?;
        let (api_key, token, pin) = self.work.retries.load(&record.id)?;
        if self.controller.disposed() {
            return None;
        }
        let saved_listing = ImmichListing::from_json(&self.controller.load_listing(&listing_id)?)?;
        let job = saved.rerun(api_key, token, pin, &record.id);
        self.controller.save_listing(&job.batch_id, &saved_listing.to_json());
        if self.controller.disposed() || self.controller.is_running() {
            return None;
        }
        self.work.jobs.save(&job);
        {
            let mut s = self.work.state.lock().unwrap();
            s.last_job = Some(job.clone());
            s.retry_previous_batch_id = Some(listing_id);
            s.listing_available = true;
        }
        let client = self.sign_in(&job).await.ok()?;
        self.spawn_run(client, job, "Retrying what failed…".into(), Some(saved_listing), Some(record.clone()), false);
        Some(())
    }

    async fn sign_in(&self, job: &ImmichJob) -> Result<Arc<ImmichClient>, ImmichError> {
        let auth = match &job.token {
            Some(token) => ImmichAuth::Bearer(token.clone()),
            None => ImmichAuth::ApiKey(job.api_key.clone().unwrap_or_default()),
        };
        let client = ImmichClient::new(&job.server_url, auth);
        if job.include_locked {
            if let Some(pin) = &job.pin {
                // The run reports it if the locked folder then can't be read.
                let _ = client.unlock_locked_folder(pin).await;
            }
        }
        client.who_am_i().await?;
        Ok(client)
    }

    /// Carries on an import that was under way when the app last stopped, if there was one for this
    /// vault. Called once at launch.
    pub async fn resume(self: &Arc<Self>) {
        if self.controller.is_running() {
            return;
        }
        let jobs = &self.work.jobs;
        let Some(job) = jobs.load().filter(|j| j.vault_id == self.app.session.vault_id) else { return self.controller.nothing_to_resume() };
        self.work.state.lock().unwrap().progress = Some(ImmichImportProgress { phase: RESUMING.into(), ..Default::default() });
        self.controller.resuming();
        let client = match self.sign_in(&job).await {
            Ok(client) => client,
            Err(e) => return self.controller.cannot_resume(&format!("Could not resume the import: {e}")),
        };
        if self.controller.disposed() {
            return;
        }
        let retry_of = job.record_id.as_ref().and_then(|id| self.controller.record_by_id(id));
        if job.record_id.is_some() && retry_of.is_none() {
            return self.controller.cannot_resume("Could not find the import being retried.");
        }
        let listing = self.controller.load_listing(&job.batch_id).as_ref().and_then(ImmichListing::from_json);
        if job.record_id.is_some() && listing.is_none() {
            return self.controller.cannot_resume("Could not find the saved files for this import.");
        }
        {
            let mut s = self.work.state.lock().unwrap();
            s.last_job = Some(job.clone());
            s.retry_previous_batch_id = retry_of.as_ref().and_then(|r| r.listing_id.clone());
            s.listing_available = listing.is_some();
        }
        self.spawn_run(client, job, RESUMING.into(), listing, retry_of, true);
    }
}
