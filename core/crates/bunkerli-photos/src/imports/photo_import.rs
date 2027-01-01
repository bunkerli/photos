//! What the imports that go through [PhotoImporter] share (Google Photos, Apple Photos): the
//! controller's figures, the job file that lets a run carry on after a restart, and running a plan.

use std::sync::{Arc, Mutex};

use serde_json::{Map, Value};

use bunkerli_app::imports::host::AppHost;
use bunkerli_app::imports::job_file::JobFile;
use super::photo_importer::{ContentIds, DEFAULT_WORKERS, MAX_WORKERS, PhotoImportPlan, PhotoImportProgress, PhotoImportResult, PhotoImporter, PhotoSource};
use super::target::ImportTarget;
use bunkerli_app::imports::{ImportController, ImportFigures, ImportWork};
use bunkerli_app::jobs::BoxFuture;
use crate::importer::{FaceImportHook, SemanticImportHook};
use bunkerli_app::vault::VaultApp;

#[derive(Default)]
struct State {
    progress: Option<PhotoImportProgress>,
    result: Option<PhotoImportResult>,
    /// What the run is doing while it still reads the source.
    discovery: Option<String>,
    planned: bool,
    found: u64,
    title: String,
    importer: Option<Arc<PhotoImporter>>,
}

pub struct PhotoImportWork {
    owner: String,
    source_name: String,
    default_title: String,
    jobs: JobFile,
    state: Mutex<State>,
}

impl ImportWork for PhotoImportWork {
    fn owner(&self) -> String {
        self.owner.clone()
    }

    fn source_name(&self) -> String {
        self.source_name.clone()
    }

    fn title(&self) -> String {
        let title = self.state.lock().unwrap().title.clone();
        if title.is_empty() { self.default_title.clone() } else { title }
    }

    fn max_workers(&self) -> usize {
        MAX_WORKERS
    }

    fn measured(&self) -> ImportFigures {
        let s = self.state.lock().unwrap();
        let (r, p) = (s.result.as_ref(), s.progress.as_ref());
        ImportFigures {
            discovering: !s.planned,
            files_done: p.map_or(0, |p| p.committed as u64),
            files_total: if s.planned { p.map_or(0, |p| p.total as u64) } else { s.found },
            bytes_done: p.map_or(0, |p| p.bytes),
            imported: r.map(|r| r.imported).or(p.map(|p| p.imported)).unwrap_or(0) as u64,
            already_there: r.map(|r| r.already_there).or(p.map(|p| p.already_there)).unwrap_or(0) as u64,
            failed: r.map(|r| r.failed).or(p.map(|p| p.failed)).unwrap_or(0) as u64,
            note: if s.planned { p.map(|p| p.phase.clone()) } else { s.discovery.clone() },
            ..Default::default()
        }
    }

    fn stopped(&self) -> bool {
        self.state.lock().unwrap().result.as_ref().is_some_and(|r| r.cancelled)
    }

    fn problems(&self) -> Vec<String> {
        self.state.lock().unwrap().result.as_ref().map_or_else(Vec::new, |r| r.problems.clone())
    }

    fn extra_stats(&self) -> Vec<(String, String)> {
        self.state.lock().unwrap().result.as_ref().map(|r| vec![("Albums".to_string(), format!("{} ({} entries)", r.albums, r.album_entries))]).unwrap_or_default()
    }

    fn forget_job(&self) {
        let loaded = self.jobs.load();
        if loaded.is_some() {
            self.jobs.clear();
        }
    }

    fn save_job_workers(&self, workers: usize) {
        self.jobs.update(Map::from_iter([("workers".to_string(), Value::from(workers))]));
    }

    fn workers_changed(&self, workers: usize) {
        if let Some(importer) = self.state.lock().unwrap().importer.clone() {
            importer.set_workers(workers);
        }
    }

    fn reset_result(&self) {
        let mut s = self.state.lock().unwrap();
        s.progress = None;
        s.result = None;
        s.discovery = None;
        s.planned = false;
    }
}

pub struct PhotoImport {
    pub controller: Arc<ImportController>,
    work: Arc<PhotoImportWork>,
    app: Arc<VaultApp>,
    faces: Option<Arc<dyn FaceImportHook>>,
    semantic: Option<Arc<dyn SemanticImportHook>>,
    duplicates_enabled: Arc<dyn Fn() -> bool + Send + Sync>,
}

impl PhotoImport {
    pub fn new(
        app: Arc<VaultApp>,
        owner: &str,
        source_name: &str,
        default_title: &str,
        faces: Option<Arc<dyn FaceImportHook>>,
        semantic: Option<Arc<dyn SemanticImportHook>>,
        duplicates_enabled: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> Arc<PhotoImport> {
        let work = Arc::new(PhotoImportWork {
            owner: owner.into(),
            source_name: source_name.into(),
            default_title: default_title.into(),
            jobs: JobFile(app.session.dir.join(format!("{owner}_job.json"))),
            state: Mutex::new(State::default()),
        });
        let controller = ImportController::new(Arc::new(AppHost(app.clone())), work.clone(), DEFAULT_WORKERS);
        Arc::new(PhotoImport { controller, work, app, faces, semantic, duplicates_enabled })
    }

    pub fn jobs(&self) -> &JobFile {
        &self.work.jobs
    }

    pub fn set_title(&self, title: &str) {
        self.work.state.lock().unwrap().title = title.into();
    }

    pub fn result(&self) -> Option<PhotoImportResult> {
        self.work.state.lock().unwrap().result.clone()
    }

    /// Says what the run is doing while it still reads the source (`found` files so far).
    pub fn discover(&self, text: &str, found: Option<u64>) {
        {
            let mut s = self.work.state.lock().unwrap();
            s.discovery = Some(text.into());
            if let Some(found) = found {
                s.found = found;
            }
        }
        self.controller.notify_throttled();
    }

    pub fn stopped_early(&self) {
        self.work.state.lock().unwrap().result = Some(PhotoImportResult::stopped());
    }

    /// Runs `body` as the import's run.
    pub fn spawn_run<F>(self: &Arc<Self>, resumed: bool, body: F)
    where
        F: FnOnce(Arc<PhotoImport>) -> BoxFuture<'static, Result<(), String>> + Send + 'static,
    {
        let me = self.clone();
        bunkerli_core::blobs::runtime().spawn(async move {
            let controller = me.controller.clone();
            let runner = me.clone();
            controller.run_job(move |_| body(runner), None, resumed).await;
        });
    }

    /// Imports `plan` from `source`: the whole run is one version, committed at the end.
    pub async fn execute(self: &Arc<Self>, plan: PhotoImportPlan, source: Arc<dyn PhotoSource>, ids: Option<Arc<ContentIds>>, import_albums: bool, batch_id: String, name: &str) -> Result<(), String> {
        let c = self.controller.clone();
        {
            let mut s = self.work.state.lock().unwrap();
            s.planned = true;
        }
        c.notify();
        let workers = c.workers();
        let target = ImportTarget::new(self.app.clone(), self.faces.clone(), self.semantic.clone(), name, Some(batch_id), Some(c.owner()), {
            let c = c.clone();
            Arc::new(move || c.disposed())
        }, self.duplicates_enabled.clone());
        let (progress_to, file_to) = (self.clone(), c.clone());
        let importer = PhotoImporter::new(
            source,
            target,
            plan,
            ids,
            workers,
            import_albums,
            c.cancel_token(),
            Arc::new(move |p| {
                progress_to.work.state.lock().unwrap().progress = Some(p);
                progress_to.controller.notify();
            }),
            Arc::new(move |e| file_to.on_file(e)),
        );
        self.work.state.lock().unwrap().importer = Some(importer.clone());
        let result = importer.run().await;
        {
            let mut s = self.work.state.lock().unwrap();
            if s.importer.as_ref().is_some_and(|i| Arc::ptr_eq(i, &importer)) {
                s.importer = None;
            }
        }
        self.work.state.lock().unwrap().result = Some(result?);
        Ok(())
    }

    /// Whether a run is under way.
    pub fn is_running(&self) -> bool {
        self.controller.is_running()
    }
}
