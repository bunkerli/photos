//! Imports a Nextcloud folder (or the whole account, an empty `source`) into `Files/Nextcloud` of
//! the vault, keeping its structure, less any left-out folders (`nextcloud_import.dart`); see
//! [ImportController] for how it outlives the screen and carries on after a restart. Files shared
//! with the user by someone else are left out; files imported before and unchanged since (same
//! etag, still in place) are not fetched again. The whole import is one held upload batch: each
//! file shows as soon as it is queued, and the batch is committed when the run ends or is stopped.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::client::{NextcloudClient, NextcloudEntry, NextcloudError, NextcloudLoginFlow, matches_checksum};
use super::store::{DEFAULT_WORKERS, FolderChoice, MAX_WORKERS, NextcloudConnection, NextcloudJob, NextcloudJobStore, NextcloudLedger, NextcloudLedgerEntry};
use bunkerli_app::files::FILES_FOLDER;
use bunkerli_app::imports::host::AppHost;
use bunkerli_app::imports::secrets::Secrets;
use bunkerli_app::imports::worker_pool::WorkerPool;
use bunkerli_app::imports::{ImportController, ImportFigures, ImportFileEvent, ImportFilePhase, ImportHost, ImportWork};
use bunkerli_app::jobs::gate::NetworkPolicy;
use bunkerli_app::jobs::{BoxFuture, CancelToken};
use bunkerli_app::system::{is_system_file, is_system_folder};
use bunkerli_app::uploads::{Cancel, FileUploadProgress, UploadBatch, UploadRequest, UploadStep};
use bunkerli_app::vault::VaultApp;

pub const OWNER: &str = "nextcloud";
/// How many times a file is tried while Nextcloud answers with a server error.
const SERVER_ATTEMPTS: u32 = 5;
const LOGIN_POLL_EVERY: Duration = Duration::from_secs(2);
const RETRY_BASE: Duration = if cfg!(test) { Duration::from_millis(20) } else { Duration::from_secs(2) };
const RETRY_MAX: Duration = Duration::from_secs(5 * 60);

/// What the import needs of the open vault, so it can be tried without one.
pub trait NextcloudVault: Send + Sync {
    fn vault_id(&self) -> String;
    /// The vault's own folder: the ledger and the downloads are kept here.
    fn vault_dir(&self) -> PathBuf;
    /// The names in the folder at `path`, including what is queued and not yet committed.
    fn names_in(&self, path: Vec<String>) -> BoxFuture<'static, HashSet<String>>;
    /// Adds `file` (with its thumbnail) to `batch` and waits until its bytes are on the server.
    /// Returns what could not be read.
    fn add_uploaded(&self, batch: UploadBatch, file: UploadRequest, times: (Option<i64>, Option<i64>), cancel: Cancel, on_progress: Arc<dyn Fn(FileUploadProgress) + Send + Sync>) -> BoxFuture<'static, bunkerli_store::Result<Vec<String>>>;
}

struct AppVault(Arc<VaultApp>);

impl NextcloudVault for AppVault {
    fn vault_id(&self) -> String {
        self.0.session.vault_id.clone()
    }

    fn vault_dir(&self) -> PathBuf {
        self.0.session.dir.clone()
    }

    fn names_in(&self, path: Vec<String>) -> BoxFuture<'static, HashSet<String>> {
        let app = self.0.clone();
        Box::pin(async move { app.best_effort_listing(&path).await.map(|items| items.into_iter().map(|i| i.name).collect()).unwrap_or_default() })
    }

    fn add_uploaded(&self, batch: UploadBatch, file: UploadRequest, times: (Option<i64>, Option<i64>), cancel: Cancel, on_progress: Arc<dyn Fn(FileUploadProgress) + Send + Sync>) -> BoxFuture<'static, bunkerli_store::Result<Vec<String>>> {
        let app = self.0.clone();
        Box::pin(async move {
            let times = HashMap::from([(file.local_source_path.clone(), times)]);
            let progress = move |p: FileUploadProgress| on_progress(p);
            app.add_uploaded(&batch, std::slice::from_ref(&file), &HashMap::new(), &times, &HashSet::new(), Some(&progress), false, true, None, Some(&cancel), &HashMap::new()).await
        })
    }
}

/// Exponential backoff with jitter for one retried transfer (`RetryBackoff`): 2 s doubling to
/// 5 min, plus up to 20%. A network wake resets it and ends a wait in progress.
struct Backoff {
    failures: Arc<AtomicU64>,
}

impl Backoff {
    fn new() -> Backoff {
        Backoff { failures: Arc::new(AtomicU64::new(0)) }
    }

    fn failures(&self) -> u64 {
        self.failures.load(Ordering::SeqCst)
    }

    fn reset(&self) {
        self.failures.store(0, Ordering::SeqCst);
    }

    /// Counts a failure and waits out its delay; false when `cancel` fired meanwhile.
    async fn wait(&self, cancel: &CancelToken) -> bool {
        if cancel.is_cancelled() {
            return false;
        }
        let failures = self.failures.fetch_add(1, Ordering::SeqCst) + 1;
        let raw = RETRY_BASE.saturating_mul(1u32 << (failures - 1).min(16));
        let capped = raw.min(RETRY_MAX);
        let mut random = [0u8; 2];
        bunkerli_crypto::rng::fill(&mut random);
        let delay = capped + capped.mul_f64(0.2 * u16::from_le_bytes(random) as f64 / u16::MAX as f64);
        let woke = Arc::new(tokio::sync::Notify::new());
        let _listening = NetworkPolicy::instance().listen({
            let (woke, failures) = (woke.clone(), self.failures.clone());
            Arc::new(move || {
                failures.store(0, Ordering::SeqCst);
                woke.notify_one();
            })
        });
        tokio::select! {
            _ = tokio::time::sleep(delay) => {}
            _ = woke.notified() => {}
            _ = cancel.cancelled() => {}
        }
        !cancel.is_cancelled()
    }
}

#[derive(Default)]
struct WorkState {
    job: Option<NextcloudJob>,
    scanning: bool,
    folders_scanned: u64,
    files_found: u64,
    bytes_found: u64,
    imported: u64,
    /// Imported by an earlier run of the same job, before the app stopped.
    carried_on: u64,
    unchanged: u64,
    bytes_done: i64,
    bytes_uploaded: i64,
    shared_skipped: Vec<String>,
    failed: Vec<String>,
    stopped: bool,
    fatal: Option<NextcloudError>,
}

pub struct NextcloudWork {
    state: Mutex<WorkState>,
    jobs: NextcloudJobStore,
    pool: Arc<WorkerPool>,
}

impl NextcloudWork {
    fn source(&self) -> Vec<String> {
        self.state.lock().unwrap().job.as_ref().map(|j| j.source.clone()).unwrap_or_default()
    }

    /// Where the import lands: `Files/Nextcloud`, plus the chosen folder's name.
    pub fn destination(&self) -> Vec<String> {
        destination(&self.source())
    }
}

fn destination(source: &[String]) -> Vec<String> {
    let mut path = vec![FILES_FOLDER.to_string(), "Nextcloud".to_string()];
    path.extend(source.last().map(|n| bunkerli_core::tree::node::normalize_name(n).into_owned()));
    path
}

impl ImportWork for NextcloudWork {
    fn owner(&self) -> String {
        OWNER.into()
    }

    fn source_name(&self) -> String {
        "Nextcloud".into()
    }

    fn max_workers(&self) -> usize {
        MAX_WORKERS
    }

    /// By size: each byte counts twice, once downloaded and once uploaded.
    fn measured(&self) -> ImportFigures {
        let s = self.state.lock().unwrap();
        let source = s.job.as_ref().map(|j| j.source.clone()).unwrap_or_default();
        let left_out = s.job.as_ref().map_or(0, |j| j.excluded.len());
        let into = destination(&source)[1..].join("/");
        let from = if source.is_empty() { "all of Nextcloud".to_string() } else { source.join(" / ") };
        let leaving = if left_out == 0 { String::new() } else { format!(", {left_out} folder{} left out", if left_out == 1 { "" } else { "s" }) };
        ImportFigures {
            discovering: s.scanning,
            files_done: s.imported + s.carried_on + s.unchanged + s.failed.len() as u64,
            files_total: s.files_found,
            bytes_done: s.bytes_done.max(0) as u64,
            bytes_uploaded: s.bytes_uploaded.max(0) as u64,
            bytes_total: s.bytes_found,
            imported: s.imported,
            already_there: s.unchanged,
            failed: s.failed.len() as u64,
            note: Some(format!("From {from} into Files/{into}{leaving}")),
        }
    }

    fn stopped(&self) -> bool {
        self.state.lock().unwrap().stopped
    }

    fn problems(&self) -> Vec<String> {
        self.state.lock().unwrap().failed.clone()
    }

    fn job_settings(&self) -> Option<Value> {
        self.state.lock().unwrap().job.as_ref().map(NextcloudJob::to_json)
    }

    fn forget_job(&self) {
        self.jobs.clear(None);
    }

    fn save_job_workers(&self, workers: usize) {
        self.jobs.save_workers(workers);
    }

    fn workers_changed(&self, workers: usize) {
        self.pool.set_workers(workers);
    }

    fn rescans_on_resume(&self) -> bool {
        true
    }

    fn reset_result(&self) {
        let mut s = self.state.lock().unwrap();
        let job = s.job.take();
        *s = WorkState { job, ..Default::default() };
    }

    fn extra_stats(&self) -> Vec<(String, String)> {
        vec![("Into".into(), format!("Files/{}", self.destination()[1..].join("/")))]
    }
}

pub struct NextcloudImport {
    pub controller: Arc<ImportController>,
    work: Arc<NextcloudWork>,
    vault: Arc<dyn NextcloudVault>,
    connection: NextcloudConnection,
    connected: Mutex<Option<Arc<NextcloudClient>>>,
}

impl NextcloudImport {
    pub fn new(app: Arc<VaultApp>, secrets: Secrets) -> Arc<NextcloudImport> {
        let root = app.session.root.clone();
        Self::with(Arc::new(AppHost(app.clone())), Arc::new(AppVault(app)), &root, secrets)
    }

    /// `root` is the app's own folder, where the connection and the job are kept.
    pub fn with(host: Arc<dyn ImportHost>, vault: Arc<dyn NextcloudVault>, root: &Path, secrets: Secrets) -> Arc<NextcloudImport> {
        let work = Arc::new(NextcloudWork { state: Mutex::new(WorkState::default()), jobs: NextcloudJobStore::new(root), pool: WorkerPool::new(DEFAULT_WORKERS) });
        let controller = ImportController::new(host, work.clone(), DEFAULT_WORKERS);
        Arc::new(NextcloudImport { controller, work, vault, connection: NextcloudConnection::new(root, secrets), connected: Mutex::new(None) })
    }

    pub fn destination(&self) -> Vec<String> {
        self.work.destination()
    }

    /// The folders shared with the user that the last scan left out.
    pub fn shared_skipped(&self) -> Vec<String> {
        self.work.state.lock().unwrap().shared_skipped.clone()
    }

    pub fn excluded_count(&self) -> usize {
        self.work.state.lock().unwrap().job.as_ref().map_or(0, |j| j.excluded.len())
    }

    pub fn source(&self) -> Vec<String> {
        self.work.source()
    }

    // --- the connection ------------------------------------------------------------------------

    /// Whether a connection is remembered. Reads no keychain.
    pub fn has_connection(&self) -> bool {
        self.connected.lock().unwrap().is_some() || self.connection.exists()
    }

    /// The remembered connection, read from the keychain the first time.
    pub fn client(&self) -> Option<Arc<NextcloudClient>> {
        let mut connected = self.connected.lock().unwrap();
        if connected.is_none() {
            *connected = self.connection.load();
        }
        connected.clone()
    }

    /// Step 1 of signing in: the host opens the flow's `login_url` in the browser.
    pub async fn start_login(&self, server: &str) -> Result<NextcloudLoginFlow, NextcloudError> {
        NextcloudLoginFlow::start(server).await
    }

    /// Step 2: polls every 2 s until access is granted, then remembers the connection. Returns the
    /// name signed in with.
    pub async fn finish_login(&self, flow: &NextcloudLoginFlow, cancel: &CancelToken) -> Result<String, NextcloudError> {
        let login = flow.wait(cancel, LOGIN_POLL_EVERY).await?;
        let user_id = NextcloudClient::fetch_user_id(&login).await?;
        self.connection.save(&login, &user_id);
        *self.connected.lock().unwrap() = Some(NextcloudClient::new(&login.server, &login.login_name, &login.app_password, &user_id));
        Ok(login.login_name)
    }

    /// Revokes the app password in Nextcloud (best effort) and forgets the connection.
    pub async fn disconnect(&self) {
        if let Some(client) = self.client() {
            if let Err(e) = client.revoke().await {
                log::info!("could not revoke the Nextcloud app password: {e}");
            }
        }
        self.connection.clear();
        *self.connected.lock().unwrap() = None;
    }

    /// What is directly inside `folder` for the folder browser, folders first.
    pub async fn list(&self, folder: &[String]) -> Result<Vec<NextcloudEntry>, NextcloudError> {
        let client = self.client().ok_or_else(|| NextcloudError::new("Connect to Nextcloud first."))?;
        client.list(folder).await
    }

    // --- running -------------------------------------------------------------------------------

    /// Starts importing `source` without the folders `choice` leaves out inside it, remembering the
    /// job so it can be carried on.
    pub fn begin(self: &Arc<Self>, source: Vec<String>, choice: &FolderChoice) -> Result<(), String> {
        if self.controller.is_running() {
            return Ok(());
        }
        let client = self.client().ok_or("Connect to Nextcloud first.")?;
        let job = NextcloudJob { vault_id: self.vault.vault_id(), excluded: choice.left_out(&source), source, workers: self.controller.workers(), batch_id: self.controller.new_batch_id() };
        self.work.jobs.save(&job);
        self.spawn_run(client, job, false);
        Ok(())
    }

    /// Carries on an import that was under way when the app last stopped, if there was one for this
    /// vault. Called once when the vault opens.
    pub fn resume(self: &Arc<Self>) {
        if self.controller.is_running() {
            return;
        }
        let Some(job) = self.work.jobs.load().filter(|j| j.vault_id == self.vault.vault_id()) else { return self.controller.nothing_to_resume() };
        self.work.state.lock().unwrap().job = Some(job.clone());
        let Some(client) = self.client() else { return self.controller.cannot_resume("Connect to Nextcloud again to carry on the import.") };
        log::info!("resuming the Nextcloud import of {}", label(&job.source));
        self.spawn_run(client, job, true);
    }

    fn spawn_run(self: &Arc<Self>, client: Arc<NextcloudClient>, job: NextcloudJob, resumed: bool) {
        self.work.state.lock().unwrap().job = Some(job.clone());
        let me = self.clone();
        bunkerli_core::blobs::runtime().spawn(async move {
            let controller = me.controller.clone();
            let runner = me.clone();
            controller.run_job(move |_| Box::pin(async move { runner.run(client, job).await }), None, resumed).await;
        });
    }

    fn downloads(&self) -> PathBuf {
        self.vault.vault_dir().join("nextcloud_downloads")
    }

    async fn run(self: Arc<Self>, client: Arc<NextcloudClient>, job: NextcloudJob) -> Result<(), String> {
        let c = self.controller.clone();
        self.work.state.lock().unwrap().scanning = true;
        c.notify();
        c.set_workers(job.workers);
        self.work.pool.set_workers(job.workers);
        let cancel = c.cancel_token();
        let files = match self.restore(&job.batch_id) {
            Some(files) => files,
            None => match self.scan(&client, &job).await {
                Ok(files) => files,
                Err(e) if e.cancelled => {
                    self.end(true, &job);
                    return Ok(());
                }
                Err(e) => {
                    self.work.state.lock().unwrap().scanning = false;
                    return Err(e.message);
                }
            },
        };
        self.work.state.lock().unwrap().scanning = false;
        c.notify();

        let ledger = Arc::new(NextcloudLedger::open(&self.vault.vault_dir()));
        let leftovers = Arc::new(Mutex::new(self.leftovers()));
        let batch = c.open_batch(&job.batch_id)?;
        let names: Arc<Mutex<HashMap<String, Arc<tokio::sync::OnceCell<HashSet<String>>>>>> = Arc::default();
        let files = Arc::new(files);
        let work = {
            let (me, client, batch, ledger, leftovers, files, names) = (self.clone(), client.clone(), batch.clone(), ledger.clone(), leftovers.clone(), files.clone(), names.clone());
            Arc::new(move |i: usize| -> BoxFuture<'static, Result<(), String>> {
                let (me, client, batch, ledger, leftovers, files, names) = (me.clone(), client.clone(), batch.clone(), ledger.clone(), leftovers.clone(), files.clone(), names.clone());
                Box::pin(async move {
                    me.import_one(&client, &files[i], &batch, &ledger, &names, &leftovers).await;
                    Ok(())
                })
            })
        };
        let stopped = {
            let cancel = cancel.clone();
            Arc::new(move || cancel.is_cancelled())
        };
        let pooled = self.work.pool.run(files.len(), work, stopped).await;
        if let Err(e) = c.close_batch(&batch) {
            log::warn!("could not close the Nextcloud import's batch: {e}");
        }
        ledger.save();
        pooled?;
        let fatal = self.work.state.lock().unwrap().fatal.clone();
        if let Some(fatal) = fatal {
            self.log_end(&job);
            return Err(fatal.message);
        }
        self.end(cancel.is_cancelled(), &job);
        Ok(())
    }

    fn end(&self, stopped: bool, job: &NextcloudJob) {
        self.work.state.lock().unwrap().stopped = stopped;
        // Kept while the job is, so a run carried on uses what was already fetched.
        if !self.controller.disposed() {
            let _ = std::fs::remove_dir_all(self.downloads());
        }
        self.log_end(job);
    }

    fn log_end(&self, job: &NextcloudJob) {
        let s = self.work.state.lock().unwrap();
        log::info!(
            "import of {}: {} imported, {} unchanged, {} failed, {} shared folder(s) left out{}",
            label(&job.source),
            s.imported,
            s.unchanged,
            s.failed.len(),
            s.shared_skipped.len(),
            if s.stopped { " (stopped)" } else { "" }
        );
    }

    /// The files the job found when it first looked, if it got that far before the app stopped.
    fn restore(&self, batch_id: &str) -> Option<Vec<NextcloudEntry>> {
        let saved = self.controller.load_listing(batch_id)?;
        let (folders, shared, list) = (saved["folders"].as_u64()?, saved["shared"].as_array()?, saved["files"].as_array()?);
        let files: Vec<NextcloudEntry> = list
            .iter()
            .filter_map(|f| {
                Some(NextcloudEntry {
                    path: f["p"].as_array()?.iter().filter_map(|s| s.as_str().map(String::from)).collect(),
                    is_dir: false,
                    size: f["s"].as_u64()?,
                    etag: f["e"].as_str()?.into(),
                    file_id: f["i"].as_str()?.into(),
                    shared_with_me: false,
                    checksum: f["c"].as_str().map(String::from),
                    modified: f["m"].as_i64(),
                    created: f["t"].as_i64(),
                })
            })
            .collect();
        let mut s = self.work.state.lock().unwrap();
        s.folders_scanned = folders;
        s.shared_skipped.extend(shared.iter().filter_map(|p| p.as_str().map(String::from)));
        s.files_found = files.len() as u64;
        s.bytes_found = files.iter().map(|f| f.size).sum();
        log::info!("carrying on with the {} file(s) found before", files.len());
        Some(files)
    }

    async fn list_with_retries(&self, client: &NextcloudClient, folder: &[String], backoff: &Backoff) -> Result<Vec<NextcloudEntry>, NextcloudError> {
        let cancel = self.controller.cancel_token();
        let mut server_failures = 0;
        loop {
            match client.list(folder).await {
                Ok(entries) => {
                    backoff.reset();
                    return Ok(entries);
                }
                Err(e) => {
                    if !(e.network || (e.transient() && { server_failures += 1; server_failures } < SERVER_ATTEMPTS)) {
                        return Err(e);
                    }
                    log::info!("listing {}: {e} — retrying", folder.join("/"));
                    if !backoff.wait(&cancel).await {
                        return Err(NextcloudError::cancelled());
                    }
                }
            }
        }
    }

    /// Every file under the job's source, walking one folder at a time; shared folders are noted
    /// and not entered, shared files left out, left-out folders not entered. The result is saved,
    /// so a resumed run does not walk again.
    async fn scan(&self, client: &NextcloudClient, job: &NextcloudJob) -> Result<Vec<NextcloudEntry>, NextcloudError> {
        let excluded: HashSet<String> = job.excluded.iter().map(|p| p.join("/")).collect();
        let cancel = self.controller.cancel_token();
        let backoff = Backoff::new();
        let mut files = Vec::new();
        let mut folders = vec![job.source.clone()];
        while let Some(folder) = folders.pop() {
            if cancel.is_cancelled() {
                return Err(NextcloudError::cancelled());
            }
            let entries = self.list_with_retries(client, &folder, &backoff).await?;
            let mut s = self.work.state.lock().unwrap();
            for entry in entries {
                let name = entry.name().to_string();
                if entry.shared_with_me {
                    s.shared_skipped.push(entry.path.join("/"));
                } else if if entry.is_dir { is_system_folder(&name) } else { is_system_file(&name) } {
                    continue;
                } else if entry.is_dir {
                    if !excluded.contains(&entry.path.join("/")) {
                        folders.push(entry.path);
                    }
                } else {
                    s.files_found += 1;
                    s.bytes_found += entry.size;
                    files.push(entry);
                }
            }
            s.folders_scanned += 1;
            drop(s);
            self.controller.notify_throttled();
        }
        let (folders, shared) = {
            let s = self.work.state.lock().unwrap();
            (s.folders_scanned, s.shared_skipped.clone())
        };
        let saved: Vec<Value> = files
            .iter()
            .map(|f| {
                let mut m = serde_json::Map::new();
                m.insert("p".into(), json!(f.path));
                m.insert("s".into(), json!(f.size));
                m.insert("e".into(), json!(f.etag));
                m.insert("i".into(), json!(f.file_id));
                for (k, v) in [("c", f.checksum.as_ref().map(|c| json!(c))), ("m", f.modified.map(|m| json!(m))), ("t", f.created.map(|t| json!(t)))] {
                    if let Some(v) = v {
                        m.insert(k.into(), v);
                    }
                }
                Value::Object(m)
            })
            .collect();
        self.controller.save_listing(&job.batch_id, &json!({"folders": folders, "shared": shared, "files": saved}));
        Ok(files)
    }

    /// What earlier runs of this job downloaded in full, by file: `<file>@<etag>`. Anything cut
    /// off mid-download is removed.
    fn leftovers(&self) -> HashMap<String, PathBuf> {
        let mut found = HashMap::new();
        let Ok(dir) = std::fs::read_dir(self.downloads()) else { return found };
        for entry in dir.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            match name.find('@') {
                Some(at) if at > 0 && !name.ends_with(".part") => {
                    found.insert(name[..at].to_string(), path);
                }
                _ => {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
        if !found.is_empty() {
            log::info!("{} file(s) downloaded before are still here", found.len());
        }
        found
    }

    /// `leftover` (downloaded as the version its name gives) if Nextcloud still has that version
    /// and the file is whole: same etag, size and, when Nextcloud keeps one, checksum. Returns its
    /// etag; otherwise deletes it and returns none. Can't tell right now (no connection, the
    /// server failing, the password refused): kept for the retry and the error returned.
    async fn reusable(&self, client: &NextcloudClient, file: &NextcloudEntry, leftover: &Path) -> Result<Option<String>, NextcloudError> {
        let name = leftover.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let etag = name[name.find('@').map_or(0, |i| i + 1)..].to_string();
        match client.stat(&file.path).await {
            Ok(Some(now)) if safe(&now.etag) == etag && std::fs::metadata(leftover).is_ok_and(|m| m.len() == now.size) => {
                let (path, checksum) = (leftover.to_path_buf(), now.checksum.clone());
                if tokio::task::spawn_blocking(move || matches_checksum(&path, checksum.as_deref())).await.ok().and_then(Result::ok).unwrap_or(false) {
                    return Ok(Some(now.etag));
                }
            }
            Ok(_) => {}
            Err(e) if e.unauthorized() || e.transient() => return Err(e),
            Err(_) => {}
        }
        let _ = std::fs::remove_file(leftover);
        Ok(None)
    }

    fn target_of(&self, source: &[String], path: &[String]) -> Vec<String> {
        let mut target = destination(source);
        target.extend(path[source.len()..].iter().map(|n| bunkerli_core::tree::node::normalize_name(n).into_owned()));
        target
    }

    async fn names_in(&self, names: &Mutex<HashMap<String, Arc<tokio::sync::OnceCell<HashSet<String>>>>>, folder: &[String]) -> HashSet<String> {
        let cell = names.lock().unwrap().entry(folder.join("/")).or_default().clone();
        cell.get_or_init(|| self.vault.names_in(folder.to_vec())).await.clone()
    }

    async fn import_one(
        self: &Arc<Self>,
        client: &NextcloudClient,
        file: &NextcloudEntry,
        batch: &UploadBatch,
        ledger: &NextcloudLedger,
        names: &Mutex<HashMap<String, Arc<tokio::sync::OnceCell<HashSet<String>>>>>,
        leftovers: &Mutex<HashMap<String, PathBuf>>,
    ) {
        let c = &self.controller;
        let cancel = c.cancel_token();
        let (source, batch_id) = {
            let s = self.work.state.lock().unwrap();
            s.job.as_ref().map(|j| (j.source.clone(), j.batch_id.clone())).unwrap_or_default()
        };
        let target = self.target_of(&source, &file.path);
        let parent = target[..target.len() - 1].to_vec();
        let stem = safe(&if file.file_id.is_empty() { file.path.join("/") } else { file.file_id.clone() });
        let mut leftover = leftovers.lock().unwrap().remove(&stem);
        if let Some(known) = ledger.get(&file.file_id) {
            if known.is_version(&file.etag) && known.path == target && self.names_in(names, &parent).await.contains(target.last().unwrap()) {
                if let Some(old) = leftover {
                    let _ = std::fs::remove_file(old);
                }
                {
                    let mut s = self.work.state.lock().unwrap();
                    if known.batch.as_deref() == Some(batch_id.as_str()) {
                        s.carried_on += 1;
                    } else {
                        s.unchanged += 1;
                    }
                    s.bytes_done += file.size as i64;
                    s.bytes_uploaded += file.size as i64;
                }
                c.notify_throttled();
                return;
            }
        }
        let key = if file.file_id.is_empty() { file.path.join("/") } else { file.file_id.clone() };
        let name = file.path[source.len()..].join("/");
        let received = Arc::new(AtomicU64::new(0));
        let uploaded = Arc::new(AtomicI64::new(0));
        let work = self.work.clone();
        let uploaded_to = {
            let (work, uploaded) = (work.clone(), uploaded.clone());
            move |share: i64| {
                let before = uploaded.swap(share, Ordering::SeqCst);
                work.state.lock().unwrap().bytes_uploaded += share - before;
            }
        };
        let event = {
            let (key, name, received, size) = (key.clone(), name.clone(), received.clone(), file.size);
            move |phase: ImportFilePhase, error: Option<String>, upload: Option<FileUploadProgress>| ImportFileEvent { key: key.clone(), name: name.clone(), phase, size: Some(size), bytes: Some(received.load(Ordering::SeqCst)), error, upload }
        };
        let fail = |why: String| {
            {
                let mut s = work.state.lock().unwrap();
                s.failed.push(format!("{}: {why}", file.path.join("/")));
                s.bytes_done += file.size as i64 - received.swap(file.size, Ordering::SeqCst) as i64;
            }
            uploaded_to(file.size as i64);
            c.on_file(event(ImportFilePhase::Failed, Some(why), None));
        };
        let skipped = || c.on_file(event(ImportFilePhase::Skipped, None, None));

        // A dropped connection (the app suspended, the device asleep, the network changing) is
        // retried for as long as the import runs, with backoff that resets when the network
        // wakes; a failing server only a few times. What is already downloaded is kept for the retry.
        let backoff = Backoff::new();
        let mut server_failures = 0;
        let mut local: Option<PathBuf> = None;
        let mut etag: Option<String> = None;
        loop {
            let attempt: Result<(), Failure> = async {
                if local.is_none() {
                    let reused = match &leftover {
                        Some(old) => self.reusable(client, file, old).await?,
                        None => None,
                    };
                    if let Some(reused) = reused {
                        local = leftover.clone();
                        etag = Some(reused);
                        received.store(file.size, Ordering::SeqCst);
                        work.state.lock().unwrap().bytes_done += file.size as i64;
                    } else {
                        leftover = None;
                        c.on_file(event(ImportFilePhase::Downloading, None, None));
                        let downloads = self.downloads();
                        std::fs::create_dir_all(&downloads).map_err(|e| Failure::Local(e.to_string()))?;
                        let fetched = downloads.join(&stem);
                        let on_bytes = |n: u64| {
                            received.fetch_add(n, Ordering::SeqCst);
                            work.state.lock().unwrap().bytes_done += n as i64;
                            c.on_file(event(ImportFilePhase::Downloading, None, None));
                        };
                        let got = client.download(&file.path, &fetched, file, &cancel, &on_bytes).await?;
                        let kept = downloads.join(format!("{stem}@{}", safe(&got)));
                        std::fs::rename(&fetched, &kept).map_err(|e| Failure::Local(e.to_string()))?;
                        etag = Some(got);
                        local = Some(kept);
                    }
                }
                if cancel.is_cancelled() {
                    return Err(Failure::Cancelled);
                }
                let path = local.clone().unwrap();
                let upload = UploadRequest { parent_path: parent.clone(), name: target.last().unwrap().clone(), local_source_path: path.to_string_lossy().into_owned() };
                let times = (file.modified.filter(|t| *t > 0), file.created.filter(|t| *t > 0));
                let stop = Cancel::default();
                let hook = cancel.on_cancel({
                    let stop = stop.clone();
                    move || stop.cancel()
                });
                let on_progress: Arc<dyn Fn(FileUploadProgress) + Send + Sync> = {
                    let (me, event, uploaded_to, size) = (self.clone(), event.clone(), uploaded_to.clone(), file.size as i64);
                    Arc::new(move |p: FileUploadProgress| {
                        if p.to_send > 0 {
                            uploaded_to((size as f64 * p.sent as f64 / p.to_send as f64).round() as i64);
                        }
                        let phase = if p.step == UploadStep::Chunking { ImportFilePhase::Chunking } else { ImportFilePhase::Uploading };
                        me.controller.on_file(event(phase, None, Some(p)));
                    })
                };
                let added = self.vault.add_uploaded(batch.clone(), upload, times, stop, on_progress).await;
                cancel.remove_on_cancel(hook);
                let unreadable = added.map_err(|e| match e {
                    bunkerli_store::Error::Cancelled => Failure::Cancelled,
                    bunkerli_store::Error::Network(m) => Failure::Retry(m),
                    other => Failure::Local(other.to_string()),
                })?;
                if !unreadable.is_empty() {
                    return Err(Failure::Local(unreadable.join("; ")));
                }
                let got = etag.clone().unwrap();
                let listed_etag = (got != file.etag).then(|| file.etag.clone());
                ledger.record(&file.file_id, NextcloudLedgerEntry { etag: got, listed_etag, path: target.clone(), batch: Some(batch_id.clone()) });
                work.state.lock().unwrap().imported += 1;
                uploaded_to(file.size as i64);
                c.on_file(event(ImportFilePhase::Uploaded, None, None));
                let _ = std::fs::remove_file(&path);
                Ok(())
            }
            .await;
            let retry = match attempt {
                Ok(()) => return,
                Err(Failure::Cancelled) => return skipped(),
                Err(Failure::Nextcloud(e)) if e.cancelled => return skipped(),
                Err(Failure::Nextcloud(e)) if e.unauthorized() => {
                    work.state.lock().unwrap().fatal.get_or_insert(e);
                    cancel.cancel();
                    return skipped();
                }
                Err(_) if cancel.is_cancelled() => return skipped(),
                Err(Failure::Nextcloud(e)) => {
                    if !(e.network || (e.transient() && { server_failures += 1; server_failures } < SERVER_ATTEMPTS)) {
                        return fail(e.message);
                    }
                    e.message
                }
                Err(Failure::Retry(m)) => m,
                Err(Failure::Local(m)) => return fail(m),
            };
            log::info!("{}: {retry} — retrying (attempt {})", file.path.join("/"), backoff.failures() + 2);
            if local.is_none() {
                let had = received.swap(0, Ordering::SeqCst);
                work.state.lock().unwrap().bytes_done -= had as i64;
            }
            uploaded_to(0);
            if !backoff.wait(&cancel).await {
                return skipped();
            }
        }
    }
}

enum Failure {
    Nextcloud(NextcloudError),
    /// Worth trying again (the vault's server unreachable).
    Retry(String),
    /// Not worth trying again: a file that can't be written or read.
    Local(String),
    Cancelled,
}

impl From<NextcloudError> for Failure {
    fn from(e: NextcloudError) -> Failure {
        Failure::Nextcloud(e)
    }
}

/// A name for `s` (a file id or an etag) that is safe in a file name.
fn safe(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect()
}

fn label(source: &[String]) -> String {
    if source.is_empty() { "everything".into() } else { source.join("/") }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
