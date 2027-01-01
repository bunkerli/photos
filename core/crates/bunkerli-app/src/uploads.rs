//! Adding files to the vault: queueing uploads, upload batches that land as one version, and
//! waiting for operations to finish (`vault_uploads.dart`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

use bunkerli_core::vault::random_id;
use bunkerli_store::{COMMIT_NOTE_VAR, Error, Result};
use tokio::sync::Notify;

use crate::files::IndexEdits;
use crate::history_events::CommitNote;
use crate::kinds::*;
use crate::system::{THUMBS_FOLDER_NAME, in_system_folder, is_system_file, thumbnail_kind_for, thumbnail_name_for};
use crate::vault::VaultApp;

/// A file to add: where it goes and where its bytes are now.
#[derive(Clone, Debug)]
pub struct UploadRequest {
    pub parent_path: Vec<String>,
    pub name: String,
    pub local_source_path: String,
}

impl UploadRequest {
    fn key(&self) -> String {
        [self.parent_path.as_slice(), std::slice::from_ref(&self.name)].concat().join("/")
    }
}

#[derive(Clone, Default)]
pub struct Cancel(Arc<(AtomicBool, Notify)>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.0.store(true, Ordering::SeqCst);
        self.0.1.notify_waiters();
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.0.load(Ordering::SeqCst)
    }
    pub async fn cancelled(&self) {
        loop {
            let woken = self.0.1.notified();
            if self.is_cancelled() {
                return;
            }
            woken.await;
        }
    }
}

/// Wakes on every change the store publishes for `ops`: each step they finish, and each pass
/// of the batch that sends their blobs.
fn watch_ops(store: &bunkerli_store::Store, ops: &[String]) -> (Arc<Notify>, bunkerli_store::Subscription) {
    let wake = Arc::new(Notify::new());
    let notify = wake.clone();
    let watch = store.subscribe(ops.iter().map(|op| bunkerli_store::Dep::Progress { op: op.clone() }).collect(), move || notify.notify_one());
    (wake, watch)
}

async fn changed(wake: &Notify, cancel: Option<&Cancel>) {
    match cancel {
        Some(cancel) => tokio::select! {
            _ = wake.notified() => {}
            _ = cancel.cancelled() => {}
        },
        None => wake.notified().await,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UploadStep {
    Chunking,
    Uploading,
}

/// How far one `add_uploaded` has got: `chunked` of `chunk_total` plaintext bytes chunked and
/// encrypted, and `sent` of `to_send` encrypted bytes on the server.
#[derive(Clone, Copy, Debug)]
pub struct FileUploadProgress {
    pub step: UploadStep,
    pub chunked: i64,
    pub chunk_total: i64,
    pub sent: i64,
    pub to_send: i64,
}

#[derive(Clone, Default)]
pub struct UploadOptions {
    pub item_ids: HashMap<String, String>,
    pub index_edits: Vec<IndexEdits>,
    pub bundles: HashMap<String, String>,
    pub bundled_index_edits: Vec<(String, IndexEdits)>,
    pub previews: HashSet<String>,
    pub folders: Vec<Vec<String>>,
    pub thumbnails: bool,
    pub consume_sources: bool,
    pub wait_for_local_completion: bool,
}

#[derive(Clone, Debug)]
pub struct UploadBatch {
    pub id: String,
    pub owner: Option<String>,
    /// The store operation that is this batch.
    pub op: String,
}

/// A file's modified and created dates, in Unix ms (`RustEngine.fileTimes`).
pub fn file_times(path: &str) -> (Option<i64>, Option<i64>) {
    let Ok(meta) = std::fs::metadata(path) else { return (None, None) };
    let ms = |t: std::io::Result<std::time::SystemTime>| t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64);
    (ms(meta.modified()), ms(meta.created()))
}

pub struct Added {
    pub ops: Vec<String>,
    pub failed: Vec<String>,
}

impl VaultApp {
    /// Adds `files` (with their thumbnails) to a batch of its own and closes it: the files land
    /// as one version. Returns the files that could not be read, with the reason.
    pub async fn add_files(&self, parent_path: &[String], files: &[(String, String)]) -> Result<Vec<String>> {
        let uploads: Vec<UploadRequest> = files
            .iter()
            .map(|(name, source)| UploadRequest {
                parent_path: parent_path.to_vec(),
                name: bunkerli_core::tree::node::normalize_name(name).into_owned(),
                local_source_path: source.clone(),
            })
            .collect();
        self.queue_uploads(&uploads, UploadOptions { thumbnails: true, ..Default::default() }, None).await
    }

    /// Adds files that go to different folders, still as one tracked batch (one version). Returns
    /// after local processing finishes; uploading and committing continue in the background.
    pub async fn add_uploads(&self, files: &[UploadRequest], options: UploadOptions, into: Option<&UploadBatch>) -> Result<Vec<String>> {
        self.queue_uploads(files, UploadOptions { wait_for_local_completion: true, ..options }, into).await
    }

    /// The ids of the files already at the paths of `files`, so that a file replacing another is
    /// given the same id (its thumbnail then replaces the old one); a new id for the others.
    async fn thumbnail_ids(&self, files: &[UploadRequest]) -> Result<HashMap<String, String>> {
        let mut listings: HashMap<String, HashMap<String, crate::listing::BrowserItem>> = HashMap::new();
        let mut ids = HashMap::new();
        for f in files {
            if thumbnail_kind_for(&f.name).is_none() {
                continue;
            }
            let dir = f.parent_path.join("/");
            if !listings.contains_key(&dir) {
                let items = self.best_effort_listing(&f.parent_path).await?;
                listings.insert(dir.clone(), items.into_iter().map(|i| (i.name.clone(), i)).collect());
            }
            let existing = listings[&dir].get(&f.name).filter(|i| !i.is_dir).and_then(|i| i.id.clone());
            ids.insert(f.key(), existing.unwrap_or_else(random_id));
        }
        Ok(ids)
    }

    /// One tracked batch for a whole action: `folders` to create (parents first), then `files`.
    /// Returns the files that could not be read.
    pub async fn queue_uploads(&self, files: &[UploadRequest], options: UploadOptions, into: Option<&UploadBatch>) -> Result<Vec<String>> {
        let folders: Vec<Vec<String>> = options.folders.iter().filter(|f| !in_system_folder(f)).cloned().collect();
        let files: Vec<UploadRequest> = files.iter().filter(|f| !is_system_file(&f.name) && !in_system_folder(&f.parent_path)).cloned().collect();
        if folders.is_empty() && files.is_empty() && options.index_edits.iter().all(|e| e.ops.is_empty()) {
            return Ok(Vec::new());
        }
        let owned;
        let batch = match into {
            Some(b) => b,
            None => {
                owned = self.open_upload_batch(None, None)?;
                &owned
            }
        };
        let result = self.fill_batch(batch, &folders, &files, &options).await;
        if into.is_none() {
            self.close_batch(batch)?;
        }
        result
    }

    async fn fill_batch(&self, batch: &UploadBatch, folders: &[Vec<String>], files: &[UploadRequest], options: &UploadOptions) -> Result<Vec<String>> {
        if !folders.is_empty() {
            self.add_batch_folders(batch, folders)?;
        }
        let mut by_bundle: BTreeMap<Option<String>, Vec<UploadRequest>> = BTreeMap::new();
        for f in files {
            by_bundle.entry(options.bundles.get(&f.key()).cloned()).or_default().push(f.clone());
        }
        let mut failed = Vec::new();
        let mut operations = Vec::new();
        let mut extra_edits: Vec<(String, Vec<IndexEdits>)> = Vec::new();
        let ids = if options.thumbnails {
            let mut ids = options.item_ids.clone();
            ids.extend(self.thumbnail_ids(files).await?);
            ids
        } else {
            options.item_ids.clone()
        };
        for (bundle, group) in &by_bundle {
            let bundled_edits: Vec<IndexEdits> = match bundle {
                None => Vec::new(),
                Some(b) => options.bundled_index_edits.iter().filter(|(name, e)| name == b && !e.ops.is_empty()).map(|(_, e)| e.clone()).collect(),
            };
            let records = bundled_edits.first().cloned();
            let added = self
                .add_file_operations(batch, group, &ids, &HashMap::new(), &options.previews, bundle.is_some(), options.thumbnails, records.as_ref(), &HashMap::new(), options.consume_sources, true)
                .await?;
            let no_failures = added.failed.is_empty();
            failed.extend(added.failed);
            if no_failures && bundled_edits.len() > 1 {
                for op in &added.ops {
                    extra_edits.push((op.clone(), bundled_edits[1..].to_vec()));
                }
            }
            operations.extend(added.ops);
        }
        for e in &options.index_edits {
            if !e.ops.is_empty() {
                self.add_index_edits(batch, e)?;
            }
        }
        if options.wait_for_local_completion && !operations.is_empty() {
            let errors = self.await_operations(&operations, None, None).await?;
            failed.extend(errors.values().cloned());
            for (op, edits) in &extra_edits {
                if errors.contains_key(op) {
                    continue;
                }
                for e in edits {
                    self.add_index_edits(batch, e)?;
                }
            }
        } else {
            for (_, edits) in &extra_edits {
                for e in edits {
                    self.add_index_edits(batch, e)?;
                }
            }
        }
        Ok(failed)
    }

    /// A bulk upload that files are added to over time (an import) and that is committed once, as
    /// one version, when it is closed and everything has reached the server. With an `owner` the
    /// batch is resumable: if the app stops before it is closed, what it holds stays uncommitted,
    /// and opening it again with the same `id` adds to it.
    pub fn open_upload_batch(&self, id: Option<String>, owner: Option<String>) -> Result<UploadBatch> {
        self.open_upload_batch_noted(id, owner, None)
    }

    /// [`Self::open_upload_batch`], its commit carrying `note` (sealed now, kept on the operation).
    pub fn open_upload_batch_noted(&self, id: Option<String>, owner: Option<String>, note: Option<CommitNote>) -> Result<UploadBatch> {
        let id = id.unwrap_or_else(random_id);
        let existing = self.queue.find_batch(&id)?;
        let op = match existing {
            Some(info) => info.id,
            None => {
                let mut op = upload_batch(&id, owner.as_deref());
                if let Some(note) = note {
                    op.vars.insert(COMMIT_NOTE_VAR.into(), bunkerli_crypto::seals::seal_commit_note(&self.session.vault_key, &serde_json::to_value(note)?)?);
                }
                self.queue.start(&op, None)?
            }
        };
        self.open_batch_ops.lock().unwrap().insert(op.clone());
        Ok(UploadBatch { id, owner, op })
    }

    /// Commits the upload batches a process that has since died left open with no owner to carry
    /// them on, so what they hold lands and they stop counting as unsynced changes.
    pub fn close_orphan_batches(&self) {
        let Ok(open) = self.queue.open_batches(None) else { return };
        for op in open {
            if self.open_batch_ops.lock().unwrap().contains(&op) {
                continue;
            }
            log::info!("committing upload batch {op} left open by an earlier run");
            let _ = self.queue.close(&op);
        }
        self.sync.kick();
    }

    /// Commits `owner`'s resumable batches that are not going to be carried on.
    pub fn release_held_batches(&self, owner: &str) -> Result<()> {
        for op in self.queue.open_batches(Some(owner))? {
            log::info!("releasing held upload batch {op} of {owner}");
            self.open_batch_ops.lock().unwrap().remove(&op);
            self.queue.close(&op)?;
        }
        self.sync.kick();
        Ok(())
    }

    /// No more files: the batch is committed as soon as every file is on the server.
    pub fn close_batch(&self, batch: &UploadBatch) -> Result<()> {
        self.open_batch_ops.lock().unwrap().remove(&batch.op);
        self.queue.close(&batch.op)?;
        log::info!("closed upload batch {} (operation {})", batch.id, batch.op);
        self.sync.kick();
        Ok(())
    }

    fn add_batch_folders(&self, batch: &UploadBatch, folders: &[Vec<String>]) -> Result<()> {
        let specs = folders.iter().map(|path| FolderSpec { path: path.clone(), item_id: random_id() }).collect();
        self.queue.start(&create_folder(specs), Some(&batch.op))?;
        Ok(())
    }

    /// Starts the operations that add `files` and returns their ids with the files that could not
    /// be read. With `bundled` all the files are one operation: they land together or not at all,
    /// with their `records`; otherwise each is its own. Unless `counted`, the batch's file counts
    /// leave them out (they only rewrite files counted elsewhere). Nothing here waits for the upload.
    #[allow(clippy::too_many_arguments)]
    pub async fn add_file_operations(
        &self,
        batch: &UploadBatch,
        files: &[UploadRequest],
        item_ids: &HashMap<String, String>,
        times: &HashMap<String, (Option<i64>, Option<i64>)>,
        previews: &HashSet<String>,
        bundled: bool,
        thumbnails: bool,
        records: Option<&IndexEdits>,
        copies: &HashMap<String, Vec<Vec<String>>>,
        consume_sources: bool,
        counted: bool,
    ) -> Result<Added> {
        let mut readable: Vec<UploadFile> = Vec::new();
        let mut names = Vec::new();
        let mut failed = Vec::new();
        for file in files {
            if is_system_file(&file.name) || in_system_folder(&file.parent_path) {
                continue;
            }
            let size = match std::fs::metadata(&file.local_source_path) {
                Ok(m) => m.len() as i64,
                Err(e) => {
                    failed.push(format!("{}: {}", file.name, e));
                    continue;
                }
            };
            let (modified, created) = times.get(&file.local_source_path).copied().unwrap_or_else(|| file_times(&file.local_source_path));
            readable.push(UploadFile {
                parent_path: file.parent_path.clone(),
                name: file.name.clone(),
                source: file.local_source_path.clone(),
                item_id: Some(item_ids.get(&file.key()).cloned().unwrap_or_else(random_id)),
                size,
                modified,
                created,
                seed_preview: previews.contains(&file.local_source_path) || file.parent_path.last().map(String::as_str) == Some(THUMBS_FOLDER_NAME),
                consume_source: consume_sources,
            });
            names.push(file.name.clone());
        }
        if bundled && !failed.is_empty() {
            let mut all = failed;
            all.extend(names.iter().map(|n| format!("{n}: another file of the same photo could not be read")));
            return Ok(Added { ops: Vec::new(), failed: all });
        }
        if readable.is_empty() {
            return Ok(Added { ops: Vec::new(), failed });
        }
        let thumbnail_of = |file: &UploadFile| -> Option<ThumbSpec> {
            let kind = if thumbnails { thumbnail_kind_for(&file.name) } else { None }?;
            Some(ThumbSpec {
                parent_path: [file.parent_path.as_slice(), &[THUMBS_FOLDER_NAME.to_string()]].concat(),
                name: thumbnail_name_for(file.item_id.as_deref().unwrap_or_default()),
                kind: kind.into(),
                item_id: Some(random_id()),
                seed_preview: true,
            })
        };
        let records_of = |r: Option<&IndexEdits>| r.filter(|r| !r.ops.is_empty()).map(|r| RecordEdits { index_path: r.index_path.clone(), ops: r.ops.clone() });
        let copies_of = |files: &[UploadFile]| -> Vec<CopySpec> {
            files
                .iter()
                .flat_map(|f| copies.get(&f.path().join("/")).cloned().unwrap_or_default().into_iter().map(move |path| CopySpec { from: f.path(), path, item_id: Some(random_id()) }))
                .collect()
        };
        let mark = |mut op: bunkerli_store::ops::NewOperation| {
            if !counted {
                op.vars.insert(bunkerli_store::ops::db::UNCOUNTED.into(), "1".into());
            }
            op
        };
        let mut ops = Vec::new();
        if bundled {
            let op = add_file(readable.clone(), thumbnail_of(&readable[0]), records_of(records), copies_of(&readable))?;
            ops.push(self.queue.start(&mark(op), Some(&batch.op))?);
        } else {
            for file in &readable {
                let op = add_file(vec![file.clone()], thumbnail_of(file), None, copies_of(std::slice::from_ref(file)))?;
                ops.push(self.queue.start(&mark(op), Some(&batch.op))?);
            }
        }
        Ok(Added { ops, failed })
    }

    /// Adds `files` to the batch and waits until each is safely kept by the core (copied aside,
    /// chunked and encrypted) and its encrypted bytes are on the server; the commit needs only
    /// their hashes and waits for the batch to be closed. Returns the files that could not be
    /// read. Files whose local path is in `previews` are also put into the preview cache. With a
    /// `bundle` the files land together or not at all (with `records`, when given).
    #[allow(clippy::too_many_arguments)]
    pub async fn add_uploaded(
        &self,
        batch: &UploadBatch,
        files: &[UploadRequest],
        item_ids: &HashMap<String, String>,
        times: &HashMap<String, (Option<i64>, Option<i64>)>,
        previews: &HashSet<String>,
        on_progress: Option<&(dyn Fn(FileUploadProgress) + Send + Sync)>,
        bundle: bool,
        thumbnails: bool,
        records: Option<&IndexEdits>,
        cancel: Option<&Cancel>,
        copies: &HashMap<String, Vec<Vec<String>>>,
    ) -> Result<Vec<String>> {
        let ids = if thumbnails {
            let mut ids = item_ids.clone();
            ids.extend(self.thumbnail_ids(files).await?);
            ids
        } else {
            item_ids.clone()
        };
        let started = self.add_file_operations(batch, files, &ids, times, previews, bundle, thumbnails, records, copies, false, true).await?;
        self.await_added(started, on_progress, cancel).await
    }

    /// Adds `files` that belong to a photo the batch does not count (a sidecar or live clip for a
    /// photo already in the vault), some with chosen item ids, together with `records`, as one
    /// bundle of `batch` that its file counts leave out. Waits as `add_uploaded` does and returns
    /// the files that could not be read.
    pub async fn add_metadata(&self, batch: &UploadBatch, files: &[UploadRequest], item_ids: &HashMap<String, String>, records: &IndexEdits) -> Result<Vec<String>> {
        let started = self.add_file_operations(batch, files, item_ids, &HashMap::new(), &HashSet::new(), true, false, Some(records), &HashMap::new(), false, false).await?;
        self.await_added(started, None, None).await
    }

    async fn await_added(&self, started: Added, on_progress: Option<&(dyn Fn(FileUploadProgress) + Send + Sync)>, cancel: Option<&Cancel>) -> Result<Vec<String>> {
        let mut failed = started.failed.clone();
        if started.ops.is_empty() {
            return Ok(failed);
        }
        let errors = self.await_operations(&started.ops, on_progress, cancel).await?;
        failed.extend(errors.values().cloned());
        let kept: Vec<String> = started.ops.iter().filter(|op| !errors.contains_key(*op)).cloned().collect();
        if !kept.is_empty() {
            self.await_sent(&kept, on_progress, cancel).await?;
        }
        Ok(failed)
    }

    /// Adds moves to this batch; they are committed with its files.
    pub fn add_batch_moves(&self, batch: &UploadBatch, moves: Vec<MoveSpec>) -> Result<()> {
        if !moves.is_empty() {
            self.queue.start(&move_items(moves), Some(&batch.op))?;
        }
        Ok(())
    }

    /// Adds record edits to this batch; they are committed with its files.
    pub fn add_index_edits(&self, batch: &UploadBatch, edits: &IndexEdits) -> Result<()> {
        self.start_index_edits(&edits.index_path, &edits.ops, Some(batch)).map(|_| ())
    }

    /// Edits the records in the index entry at `index_path`. They are applied to the newest
    /// version of the index when sent, so an edit made offline meets whatever other devices did
    /// meanwhile.
    pub fn edit_index_ops(&self, index_path: &[String], ops: &[serde_json::Value]) -> Result<()> {
        for chunk in ops.chunks(INDEX_OPS_PER_OPERATION) {
            self.queue.start(&edit_records(index_path.to_vec(), chunk.to_vec()), None)?;
        }
        Ok(())
    }

    /// Waits until this device's tree has what `ops` changed, or they ended: every step is done but
    /// the last, the push, which waits for the server and so, offline, for as long as that lasts.
    pub(crate) async fn await_applied(&self, ops: &[String]) -> Result<()> {
        let (wake, _watch) = watch_ops(&self.store, ops);
        while self.queue.infos(ops)?.iter().any(|i| i.state == "open" && i.steps_done + 1 < i.steps_total) {
            changed(&wake, None).await;
        }
        Ok(())
    }

    /// Waits until each of `ops` has finished or failed; returns the failed ones' messages by
    /// operation. With `cancel`, the operations not yet finished are discarded and an error is
    /// returned.
    pub async fn await_operations(
        &self,
        ops: &[String],
        on_progress: Option<&(dyn Fn(FileUploadProgress) + Send + Sync)>,
        cancel: Option<&Cancel>,
    ) -> Result<HashMap<String, String>> {
        let report = |step: UploadStep| {
            if let Some(f) = on_progress {
                f(FileUploadProgress { step, chunked: 0, chunk_total: 0, sent: 0, to_send: 0 });
            }
        };
        report(UploadStep::Chunking);
        let (wake, _watch) = watch_ops(&self.store, ops);
        let mut sending = false;
        loop {
            if cancel.is_some_and(Cancel::is_cancelled) {
                for op in ops {
                    let _ = self.ops.discard(op).await;
                }
                return Err(Error::Cancelled);
            }
            let infos = self.queue.infos(ops)?;
            let running = infos.iter().any(|i| i.state == "open" && ops.contains(&i.id));
            if !running {
                return Ok(infos
                    .iter()
                    .filter(|i| i.state == "failed")
                    .map(|i| (i.id.clone(), format!("{}: {}", i.kind, i.error.clone().unwrap_or_else(|| "it could not be added".into()))))
                    .collect());
            }
            if on_progress.is_some() {
                sending = self.report_sent(ops, on_progress)?.0 || sending;
            }
            if !sending {
                report(UploadStep::Chunking);
            }
            changed(&wake, cancel).await;
        }
    }

    /// Tells `on_progress` how many of the encrypted bytes `ops` have made so far are on the
    /// server, once there are any (the batch sends them as soon as each file is encrypted).
    /// Returns whether there are any, and whether some are still to send.
    fn report_sent(&self, ops: &[String], on_progress: Option<&(dyn Fn(FileUploadProgress) + Send + Sync)>) -> Result<(bool, bool)> {
        let (sent, total, unsent) = bunkerli_core::primitives::local_blobs_sent(&self.session.core_store, ops).map_err(|e| Error::Io(e.to_string()))?;
        if total == 0 {
            return Ok((false, unsent));
        }
        if let Some(f) = on_progress {
            f(FileUploadProgress { step: UploadStep::Uploading, chunked: total, chunk_total: total, sent, to_send: total });
        }
        Ok((true, unsent))
    }

    /// Waits until every blob `ops` made is on the server, telling `on_progress` how many of
    /// their encrypted bytes are. Stops waiting, leaving the blobs to the batch, when `cancel`
    /// fires.
    pub async fn await_sent(&self, ops: &[String], on_progress: Option<&(dyn Fn(FileUploadProgress) + Send + Sync)>, cancel: Option<&Cancel>) -> Result<()> {
        let (wake, _watch) = watch_ops(&self.store, ops);
        while !cancel.is_some_and(Cancel::is_cancelled) {
            if !self.report_sent(ops, on_progress)?.1 {
                return Ok(());
            }
            changed(&wake, cancel).await;
        }
        Ok(())
    }
}
