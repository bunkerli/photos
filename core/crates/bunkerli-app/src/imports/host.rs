//! The open vault as an import's host.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use super::ImportHost;
use crate::history_events::CommitNote;
use crate::jobs::activity::ActivityRegistry;
use crate::uploads::UploadBatch;
use crate::vault::VaultApp;

pub struct AppHost(pub Arc<VaultApp>);

impl ImportHost for AppHost {
    fn dir(&self) -> PathBuf {
        self.0.session.dir.clone()
    }

    fn activities(&self) -> Arc<ActivityRegistry> {
        self.0.activities.clone()
    }

    fn open_batch(&self, id: &str, owner: &str) -> Result<UploadBatch, String> {
        let note = CommitNote::Import { source: owner.into() };
        self.0.open_upload_batch_noted(Some(id.into()), Some(owner.into()), Some(note)).map_err(|e| e.to_string())
    }

    fn close_batch(&self, batch: &UploadBatch) -> Result<(), String> {
        self.0.close_batch(batch).map_err(|e| e.to_string())
    }

    fn release_held(&self, owner: &str) -> Result<(), String> {
        self.0.release_held_batches(owner).map_err(|e| e.to_string())
    }

    fn batch_files(&self, batch_id: &str) -> Option<BTreeMap<String, i64>> {
        let op = self.0.queue.last_batch(batch_id).ok()??;
        let mut status = self.0.queue.batch_file_status(&op.id).ok()?;
        let unsent = bunkerli_core::primitives::ops_with_unsent_blobs(&self.0.session.core_store).ok()?;
        if !unsent.is_empty() {
            let sending = self.0.queue.batch_finished_files(&op.id).ok()?.iter().filter(|id| unsent.contains(*id)).count() as i64;
            *status.entry("uploaded".into()).or_default() -= sending;
            *status.entry("pending".into()).or_default() += sending;
        }
        Some(status)
    }

    fn watch_batch(&self, batch_id: Option<&str>, on_change: Arc<dyn Fn() + Send + Sync>) -> Option<(bunkerli_store::Subscription, bool)> {
        let op = batch_id.and_then(|id| self.0.queue.find_batch(id).ok().flatten());
        let deps = match &op {
            Some(op) => vec![bunkerli_store::Dep::Progress { op: op.id.clone() }],
            None => vec![bunkerli_store::Dep::Summary],
        };
        Some((self.0.store.subscribe(deps, move || on_change()), op.is_some()))
    }
}
