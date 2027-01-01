//! Imports a Google Photos Takeout (zip parts, an unpacked folder, or both) into Photos
//! (`takeout_import_controller.dart`); see `ImportController` for how it outlives its screen. The
//! selection is a set of paths; each is kept in the job, so a run cut short by a quit is carried
//! on at the next launch (as one version, like Immich's) and reads the same files again. Files
//! already imported are skipped by their remembered ids, without extracting.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Map, Value, json};

use super::planner::plan_takeout;
use super::source::{TakeoutSource, list_takeout, takeout_plan};
use crate::imports::photo_import::PhotoImport;
use crate::imports::photo_importer::ContentIds;
use crate::importer::{FaceImportHook, SemanticImportHook};
use bunkerli_app::vault::VaultApp;

pub const OWNER: &str = "takeout";

pub struct TakeoutImport {
    pub import: Arc<PhotoImport>,
    app: Arc<VaultApp>,
}

impl TakeoutImport {
    pub fn new(app: Arc<VaultApp>, faces: Option<Arc<dyn FaceImportHook>>, semantic: Option<Arc<dyn SemanticImportHook>>, duplicates_enabled: Arc<dyn Fn() -> bool + Send + Sync>) -> Arc<TakeoutImport> {
        Arc::new(TakeoutImport { import: PhotoImport::new(app.clone(), OWNER, "Google Photos", "Google Photos", faces, semantic, duplicates_enabled), app })
    }

    /// Carries on a run that was under way when the app last stopped, if there was one.
    pub fn resume(self: &Arc<Self>) {
        if self.import.is_running() {
            return;
        }
        let c = &self.import.controller;
        let Some(job) = self.import.jobs().load().filter(|j| j["vaultId"].as_str() == Some(self.app.session.vault_id.as_str())) else { return c.nothing_to_resume() };
        let (mut zips, mut folders) = (Vec::new(), Vec::new());
        for entry in job["sources"].as_array().into_iter().flatten() {
            let Some(path) = entry["path"].as_str() else { continue };
            if !Path::new(path).exists() {
                self.import.jobs().clear();
                let name = Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                return c.cannot_resume(&format!("Could not open {name} again to carry on the import. Start it again to continue."));
            }
            if entry["zip"] == Value::Bool(true) { zips.push(path.to_string()) } else { folders.push(path.to_string()) }
        }
        if let Some(title) = job["title"].as_str() {
            self.import.set_title(title);
        }
        if let Some(workers) = job["workers"].as_u64() {
            c.set_workers(workers as usize);
        }
        let (archived, albums, batch_id) = (job["archived"] != Value::Bool(false), job["albums"] != Value::Bool(false), job["batchId"].as_str().unwrap_or_default().to_string());
        let me = self.clone();
        self.import.spawn_run(true, move |_| Box::pin(async move { me.run(zips, folders, archived, albums, batch_id).await }));
    }

    pub fn begin(self: &Arc<Self>, zips: Vec<String>, folders: Vec<String>, include_archived: bool, import_albums: bool, workers: usize) {
        if self.import.is_running() {
            return;
        }
        let names: Vec<String> = zips.iter().chain(&folders).map(|p| Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).collect();
        let title = if names.len() == 1 { format!("Google Photos from {}", names[0]) } else { format!("Google Photos from {} files", names.len()) };
        self.import.set_title(&title);
        self.import.controller.set_workers(workers);
        let batch_id = self.import.controller.new_batch_id();
        let me = self.clone();
        self.import.spawn_run(false, move |_| {
            Box::pin(async move {
                let sources: Vec<Value> = zips.iter().map(|p| json!({"path": p, "zip": true})).chain(folders.iter().map(|p| json!({"path": p, "zip": false}))).collect();
                let job: Map<String, Value> = Map::from_iter([
                    ("vaultId".to_string(), json!(me.app.session.vault_id)),
                    ("batchId".to_string(), json!(batch_id)),
                    ("title".to_string(), json!(title)),
                    ("workers".to_string(), json!(me.import.controller.workers())),
                    ("archived".to_string(), json!(include_archived)),
                    ("albums".to_string(), json!(import_albums)),
                    ("sources".to_string(), Value::Array(sources)),
                ]);
                me.import.jobs().save(&job);
                me.run(zips, folders, include_archived, import_albums, batch_id).await
            })
        });
    }

    async fn run(self: Arc<Self>, zips: Vec<String>, folders: Vec<String>, include_archived: bool, import_albums: bool, batch_id: String) -> Result<(), String> {
        let import = self.import.clone();
        let cancelled = import.controller.cancel_token();
        import.discover("Opening the Takeout", None);
        let note = {
            let import = import.clone();
            move |label: &str, done: usize, total: usize| import.discover(&if total == 0 { label.to_string() } else { format!("{label} ({done} of {total})") }, None)
        };
        let listed = tokio::task::spawn_blocking(move || list_takeout(&zips, &folders, &note)).await.map_err(|e| e.to_string())??;
        import.discover("Reading the Takeout", Some(listed.len() as u64));
        if cancelled.is_cancelled() {
            return Ok(import.stopped_early());
        }
        let (planner_import, planner_cancel) = (import.clone(), cancelled.clone());
        let scan = tokio::task::spawn_blocking(move || {
            let note = |label: &str, done: usize, total: usize| planner_import.discover(&format!("{label} ({done} of {total})"), None);
            plan_takeout(&listed, &note, &|| planner_cancel.is_cancelled())
        })
        .await
        .map_err(|e| e.to_string())?;
        if cancelled.is_cancelled() {
            return Ok(import.stopped_early());
        }
        let mut plan = takeout_plan(&scan, include_archived, import_albums);
        if plan.items.is_empty() {
            plan.problems.push("No Google Photos files were found in the selection. Choose the Takeout zip files or the folder they were unpacked into.".into());
        }
        if scan.ignored > 0 {
            plan.problems.push(format!("{} media file(s) outside Google Photos folders were left out.", scan.ignored));
        }
        if scan.trashed > 0 {
            plan.problems.push(format!("{} item(s) that were in Google Photos' trash were left out.", scan.trashed));
        }
        let ids = Arc::new(ContentIds::new(self.app.session.dir.join("takeout_content_ids.json")));
        import.execute(plan, Arc::new(TakeoutSource), Some(ids), import_albums, batch_id, "takeout").await
    }
}
