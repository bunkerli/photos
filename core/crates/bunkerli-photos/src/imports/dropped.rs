//! Photos dropped on the window in numbers too big to watch by eye (`DroppedFilesImportController`):
//! they go through [LibraryImporter::import_photos] like any smaller drop, but as an import with
//! a record, so its progress and result can be checked on the Imports screen. Nothing is kept to
//! resume: a drop cut short by a quit is dropped again.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bunkerli_app::imports::{ImportController, ImportFigures, ImportHost, ImportWork};
use bunkerli_app::jobs::CancelToken;
use crate::importer::{ImportSource, PhotoImportOutcome};
use crate::library::PhotoLibrary;

/// Drops of more than this many media files become an import.
pub const THRESHOLD: usize = 20;

pub const OWNER: &str = "dropped";

#[derive(Default)]
struct Inner {
    total: u64,
    done: u64,
    counting: bool,
    outcome: Option<PhotoImportOutcome>,
    into: Option<String>,
    library: Option<Arc<PhotoLibrary>>,
    token: Option<Arc<CancelToken>>,
}

#[derive(Default)]
pub struct DroppedWork {
    inner: Mutex<Inner>,
}

impl ImportWork for DroppedWork {
    fn owner(&self) -> String {
        OWNER.into()
    }

    fn source_name(&self) -> String {
        "Dropped files".into()
    }

    fn record_detail(&self, _figures: &ImportFigures) -> String {
        self.inner.lock().unwrap().into.as_ref().map_or_else(String::new, |into| format!("Dropped into {into}"))
    }

    fn max_workers(&self) -> usize {
        1
    }

    fn measured(&self) -> ImportFigures {
        let i = self.inner.lock().unwrap();
        let progress = i.library.as_ref().filter(|l| l.progress_label() == "Preparing").and_then(|l| l.import_progress());
        let (total, done) = progress.map_or((i.total, i.done), |p| (p.total as u64, p.done as u64));
        let o = i.outcome.as_ref();
        ImportFigures {
            discovering: i.counting && progress.is_none() && o.is_none(),
            files_done: if o.is_some() { total } else { done },
            files_total: total,
            imported: o.map_or(0, |o| o.added as u64),
            already_there: o.map_or(0, |o| o.already_there as u64),
            failed: o.map_or(0, |o| (o.failed.len() + o.conflicts.len()) as u64),
            note: i.into.as_ref().map(|into| format!("Dropped into {into}")),
            ..Default::default()
        }
    }

    fn stopped(&self) -> bool {
        self.inner.lock().unwrap().token.as_ref().is_some_and(|t| t.is_cancelled())
    }

    fn problems(&self) -> Vec<String> {
        self.inner.lock().unwrap().outcome.as_ref().map_or_else(Vec::new, |o| o.failed.iter().chain(o.conflicts.iter()).cloned().collect())
    }

    fn reset_result(&self) {
        let mut i = self.inner.lock().unwrap();
        i.total = 0;
        i.done = 0;
        i.counting = true;
        i.outcome = None;
        i.into = None;
    }
}

pub struct DroppedFiles {
    pub controller: Arc<ImportController>,
    work: Arc<DroppedWork>,
}

impl DroppedFiles {
    pub fn new(host: Arc<dyn ImportHost>) -> DroppedFiles {
        let work = Arc::new(DroppedWork::default());
        DroppedFiles { controller: ImportController::new(host, work.clone(), 1), work }
    }

    /// Imports `sources` into `library` as a run of its own; does nothing while one runs.
    pub fn begin(&self, library: Arc<PhotoLibrary>, label: String, sources: Vec<ImportSource>) {
        if self.controller.is_running() {
            return;
        }
        let (controller, work) = (self.controller.clone(), self.work.clone());
        bunkerli_core::blobs::runtime().spawn(async move {
            let runner = controller.clone();
            controller
                .run_job(
                    move |c| {
                        Box::pin(async move {
                            let token = c.cancel_token();
                            {
                                let mut i = work.inner.lock().unwrap();
                                i.total = sources.len() as u64;
                                i.into = Some(label);
                                i.library = Some(library.clone());
                                i.token = Some(token.clone());
                            }
                            c.notify();
                            let ticker = {
                                let c = c.clone();
                                tokio::spawn(async move {
                                    loop {
                                        tokio::time::sleep(Duration::from_millis(250)).await;
                                        c.notify();
                                    }
                                })
                            };
                            let importer = library.clone();
                            let stop = token.clone();
                            let outcome = tokio::task::spawn_blocking(move || {
                                let importer = crate::importer::LibraryImporter::new(importer);
                                importer.import_photos(&sources, &move || stop.is_cancelled())
                            })
                            .await
                            .map_err(|e| e.to_string())?
                            .map_err(|e| e.to_string());
                            ticker.abort();
                            let mut i = work.inner.lock().unwrap();
                            i.counting = false;
                            i.library = None;
                            i.outcome = Some(outcome?);
                            Ok(())
                        })
                    },
                    None,
                    false,
                )
                .await;
            let _ = runner;
        });
    }
}
