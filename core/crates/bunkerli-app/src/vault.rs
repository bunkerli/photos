//! A signed-in vault as the app uses it: the session, the local store with its operations and
//! their runner, and the sync engine that keeps the store and the server together.

use std::path::Path;
use std::sync::Arc;

use bunkerli_core::blobs::runtime;
use bunkerli_store::ops::{Ops, OpsConfig, Queue};
use bunkerli_store::live::QueryCx;
use bunkerli_store::projections::ProjectionRunner;
use bunkerli_store::{Dep, LocalHead, OpenOptions, Store, Subscription, VaultLock};
use bunkerli_crypto::Result;

use crate::drafter::CoreDrafter;
use crate::jobs::gate::CatchUp;
use crate::session::VaultSession;
use crate::kinds::{AppSteps, INDEX_OPS_PER_OPERATION, edit_records};
use crate::sync::SyncEngine;

pub struct VaultApp {
    pub session: Arc<VaultSession>,
    pub store: Store,
    pub head: LocalHead,
    pub queue: Queue,
    pub ops: Ops,
    pub projections: Arc<ProjectionRunner>,
    pub cx: QueryCx,
    pub previews: Arc<crate::previews::Previews>,
    pub host: Arc<crate::host::AppHost>,
    pub open_batch_ops: std::sync::Mutex<std::collections::HashSet<String>>,
    /// The last deletes and moves, which can be taken back.
    pub undos: crate::undo::Undos,
    pub sync: Arc<SyncEngine>,
    /// The background jobs (finding people, duplicates): registered by the apps, started with
    /// `jobs.start()` once they are.
    pub jobs: Arc<crate::jobs::scheduler::JobScheduler>,
    pub activities: Arc<crate::jobs::activity::ActivityRegistry>,
    /// Held while this device is sending its changes (`SyncIdleGate`).
    pub sync_idle: Arc<crate::jobs::gate::SyncIdleGate>,
    /// Closed while the account's storage is full ("Vault full"): work that would only add to
    /// what cannot be sent waits.
    pub storage_gate: Arc<crate::jobs::gate::SettingGate>,
    /// Shows a mirror: no operation can start, nothing syncs and no job runs.
    pub read_only: bool,
    /// Permanent deletion, and what this device knows has been deleted for good.
    pub purger: Arc<crate::purge::Purger>,
    /// What is in the Hidden library now, so nothing outside it shows it.
    pub hidden_content: crate::hidden_content::HiddenContent,
    _job_watch: Vec<Subscription>,
    _download_watch: Vec<crate::jobs::Listening>,
}

pub fn device_id(dir: &Path) -> String {
    let path = dir.join("device_id");
    if let Ok(id) = std::fs::read_to_string(&path) {
        return id.trim().to_string();
    }
    let id = format!("mac-{}", &bunkerli_core::vault::random_id()[..8]);
    let _ = std::fs::write(&path, &id);
    id
}

impl VaultApp {
    /// Deletes Lost & found `items` for good, as one operation. They are hidden from Lost & found
    /// at once, before the operation runs.
    pub fn purge(&self, items: &[crate::lost_found::DeletedItem]) -> bunkerli_crypto::Result<()> {
        self.purger.purged.mark_pending(items.iter().map(|i| i.key()));
        let values = items.iter().map(serde_json::to_value).collect::<std::result::Result<Vec<_>, _>>()?;
        log::info!("queued permanent deletion: {} item(s)", items.len());
        if let Err(e) = self.queue.start(&crate::kinds::purge(values), None) {
            self.purger.purged.clear_pending(&items.iter().map(|i| i.key()).collect::<Vec<_>>());
            return Err(bunkerli_crypto::Error::Format(e.to_string()));
        }
        Ok(())
    }

    /// Opens the local store and starts the sync engine. The first process to open the vault runs
    /// its operations; another (the other app, an extension) queues its own for that one to run
    /// and takes over when it goes. Its jobs keep their state in `jobs.json`.
    pub fn open(session: VaultSession) -> Result<Arc<VaultApp>> {
        Self::open_named(session, "jobs.json")
    }

    /// [open](Self::open), with the jobs' state in `jobs_file`: each app that opens the vault runs
    /// its own jobs.
    pub fn open_named(session: VaultSession, jobs_file: &str) -> Result<Arc<VaultApp>> {
        Self::open_with(session, jobs_file, None, false)
    }

    /// [open_named](Self::open_named) for one app's folder (`Photos`, `Files`): this process
    /// queues that folder's changes and runs only those, while the app of another folder runs its
    /// own from the same store.
    pub fn open_scoped(session: VaultSession, jobs_file: &str, scope: &str) -> Result<Arc<VaultApp>> {
        Self::open_with(session, jobs_file, Some(scope), false)
    }

    /// A vault that only shows what `session` reads (a mirror, [VaultSession::over_mirror]):
    /// its queue refuses every operation and its sync engine is never started. Its head is set
    /// with `ops.base_moved`.
    pub fn open_read_only(session: VaultSession) -> Result<Arc<VaultApp>> {
        Self::open_with(session, "jobs.json", None, true)
    }

    fn open_with(session: VaultSession, jobs_file: &str, scope: Option<&str>, read_only: bool) -> Result<Arc<VaultApp>> {
        let session = Arc::new(session);
        let dir = &session.dir;
        let t = std::time::Instant::now(); // LAUNCHDBG
        let store = Store::open(&dir.join("store.sqlite3"), OpenOptions::default())?;
        let store_ms = t.elapsed().as_millis(); // LAUNCHDBG
        bunkerli_store::across::watch_other_processes(&store);
        let head = LocalHead::new("vault");
        store.write(|tx| head.ensure(tx, "vault"))?;
        let head_ms = t.elapsed().as_millis(); // LAUNCHDBG
        let purger = crate::purge::Purger::new(session.clone());
        let purger_ms = t.elapsed().as_millis(); // LAUNCHDBG
        let queue = Queue::new(store.clone(), head.clone(), Arc::new(AppSteps { purger: Some(purger.clone()) }));
        let queue = if read_only { queue.read_only() } else { queue };
        let queue = match scope {
            Some(scope) => queue.scoped(scope),
            None => queue,
        };
        let drafter = Arc::new(CoreDrafter::new(session.vault.clone(), session.core_store.clone(), Some(dir.join("core-blobs"))));
        let config = OpsConfig {
            device_id: device_id(dir),
            staging_dir: Some(dir.join("staging")),
            preview_dir: Some(dir.join("previews")),
            ..Default::default()
        };
        let drafter_ms = t.elapsed().as_millis(); // LAUNCHDBG
        let projections = ProjectionRunner::new(store.clone(), drafter.clone());
        let host = crate::host::AppHost::new(dir.join("thumb_tmp"));
        let host_ms = t.elapsed().as_millis(); // LAUNCHDBG
        log::debug!("LAUNCHDBG vault open parts: purger at {purger_ms}ms, drafter at {drafter_ms}ms, projections+host at {host_ms}ms"); // LAUNCHDBG
        let ops = Ops::open(queue.clone(), drafter.clone(), VaultLock::new(dir)?, config, runtime().handle().clone(), Some(host.clone()), projections.clone())?;
        host.attach(ops.clone());
        let ops_ms = t.elapsed().as_millis(); // LAUNCHDBG
        if !read_only {
            let sweeper = ops.clone();
            runtime().spawn(async move {
                if let Err(e) = sweeper.collect_garbage().await {
                    log::warn!("could not sweep: {e}");
                }
            });
        }
        ops.run();
        let client = Arc::new(session_client(&session));
        let sync = SyncEngine::new(ops.clone(), client.clone(), &session.vault_id);
        let mut job_watch = Vec::new();
        if !read_only {
            sync.enable_merge(session.vault.clone(), &device_id(dir));
            sync.enable_revalidation(purger.clone());
            sync.spawn(runtime().handle());
            // Every step of an operation changes the summary, also when it starts waiting for its commit.
            let local = sync.clone();
            job_watch.push(store.subscribe(vec![Dep::Summary], move || local.store_changed()));
        }
        let cx = QueryCx { store: store.clone(), head: head.clone(), engine: drafter.clone(), queue: queue.clone(), bytes: Arc::new(|_| (0, 0)) };
        let previews = crate::previews::Previews::new(session.engine(), dir.join("previews"), dir.join("browse"));
        let activities = crate::jobs::activity::ActivityRegistry::new();
        let sync_ms = t.elapsed().as_millis(); // LAUNCHDBG
        let jobs = Self::scheduler(&session, &store, &head, &ops, client, activities.clone(), jobs_file);
        let jobs_ms = t.elapsed().as_millis(); // LAUNCHDBG
        let sync_idle = crate::jobs::gate::SyncIdleGate::new(false);
        let room = ops.clone();
        let storage_gate = crate::jobs::gate::SettingGate::with_reason(Arc::new(move || !room.flags().storage_full), crate::jobs::STORAGE_FULL);
        if !read_only {
            job_watch.push(projections.follow("vault", runtime().handle().clone()));
        }
        let moved = jobs.clone();
        job_watch.push(store.subscribe(vec![Dep::Head { root: "vault".into() }], move || moved.heads_changed()));
        let (summary_ops, gate, registry, marks, room_gate) = (ops.clone(), sync_idle.clone(), activities.clone(), jobs.clone(), storage_gate.clone());
        let was_full = Arc::new(std::sync::atomic::AtomicBool::new(false));
        // One read of the summary for however many changes came while the last one ran; the task
        // ends when the subscription (and with it the sender) goes with the app.
        let (changed, mut heard) = tokio::sync::mpsc::channel::<()>(1);
        job_watch.push(store.subscribe(vec![Dep::Summary], move || {
            let _ = changed.try_send(());
        }));
        runtime().spawn(async move {
            while heard.recv().await.is_some() {
                let (ops, gate, registry, marks, room_gate, was_full) = (summary_ops.clone(), gate.clone(), registry.clone(), marks.clone(), room_gate.clone(), was_full.clone());
                let _ = tokio::task::spawn_blocking(move || {
                    let full = ops.flags().storage_full;
                    if was_full.swap(full, std::sync::atomic::Ordering::AcqRel) != full {
                        room_gate.notify_changed();
                    }
                    if let Ok(summary) = ops.summary() {
                        report_upload(&registry, &summary, ops.flags());
                        // Every change is on the server and nothing was refused since: the jobs
                        // that stopped for storage try again.
                        if summary.open == 0 && !ops.flags().storage_full && marks.store.clear_storage_full() {
                            marks.poke();
                        }
                        gate.set_sending(summary.phase == "working" && ops.flags().online);
                    }
                })
                .await;
            }
        });
        let download_watch = {
            let (gate, registry) = (Arc::downgrade(&sync.caught_up), activities.clone());
            crate::jobs::gate::JobGate::listen(&*sync.caught_up, Arc::new(move || {
                if let Some(gate) = gate.upgrade() {
                    report_download(&registry, &gate);
                }
            }))
        };
        let app = Arc::new(VaultApp { session, store, head, queue, ops, projections, cx, previews, host, open_batch_ops: Default::default(), undos: Default::default(), sync, jobs, activities, sync_idle, storage_gate, read_only, purger, hidden_content: Default::default(), _job_watch: job_watch, _download_watch: download_watch });
        crate::suspension::opened(&app);
        let made_ms = t.elapsed().as_millis(); // LAUNCHDBG
        if app.ops.is_lead() {
            app.close_orphan_batches();
            log::debug!("LAUNCHDBG vault open: store {store_ms}ms, head at {head_ms}ms, ops at {ops_ms}ms, sync at {sync_ms}ms, scheduler at {jobs_ms}ms, app at {made_ms}ms, orphan batches at {}ms", t.elapsed().as_millis()); // LAUNCHDBG
        } else {
            log::debug!("LAUNCHDBG vault open (not lead): store {store_ms}ms, head at {head_ms}ms, ops at {ops_ms}ms, sync at {sync_ms}ms, scheduler at {jobs_ms}ms, app at {made_ms}ms"); // LAUNCHDBG
            let weak = Arc::downgrade(&app);
            let ops = app.ops.clone();
            runtime().spawn(async move {
                ops.lead().await;
                if let Some(app) = weak.upgrade() {
                    app.close_orphan_batches();
                }
            });
        }
        Ok(app)
    }

    fn scheduler(session: &Arc<VaultSession>, store: &Store, head: &LocalHead, ops: &Ops, client: Arc<bunkerli_client::Client>, activities: Arc<crate::jobs::activity::ActivityRegistry>, jobs_file: &str) -> Arc<crate::jobs::scheduler::JobScheduler> {
        use crate::jobs::scheduler::{JobScheduler, SchedulerOptions};
        let flag_ops = ops.clone();
        let (store, head, ops) = (store.clone(), head.clone(), ops.clone());
        let heads: crate::jobs::scheduler::HeadsFn = Arc::new(move || {
            let local = store.read(|db| head.local(db)).map_err(|e| e.to_string());
            let confirmed = ops.queue_confirmed().map_err(|e| e.to_string());
            Box::pin(async move { Ok(crate::jobs::Heads { confirmed: confirmed?, local: local? }) })
        });
        let job_store = Arc::new(crate::jobs::store::JobStore::load(session.dir.join(jobs_file)));
        let mut options = SchedulerOptions::new(heads, job_store, runtime().handle().clone());
        options.activities = Some(activities);
        let full = flag_ops;
        options.on_storage_full = Some(Arc::new(move || {
            let _ = full.set_storage_full(true);
        }));
        options.coordinator = Some(Arc::new(crate::jobs::coordination::ServerJobCoordinator::new(client, &session.vault_id, &device_id(&session.dir), &session.vault_key)));
        let owner = session.clone();
        options.diff_size = Some(Arc::new(move |old, new, limit| {
            let session = owner.clone();
            Box::pin(async move {
                tokio::task::spawn_blocking(move || session.engine().tree_diff_size(Some(&old), Some(&new), limit, &crate::system::diff_skip_names()))
                    .await
                    .map_err(|e| e.to_string())?
                    .map_err(|e| e.to_string())
            })
        }));
        JobScheduler::new(options)
    }

    /// The app is going to the background: the jobs stop between items, then the operations let
    /// go of the vault's file locks ([`Ops::suspend`]). Sync waits meanwhile.
    pub async fn suspend(&self) {
        self.jobs.suspend().await;
        self.ops.suspend().await;
    }

    /// Back from [`VaultApp::suspend`]: hears what other processes did meanwhile, then the
    /// operations, sync and jobs go on.
    pub fn unsuspend(&self) {
        let _ = self.store.catch_up();
        self.ops.unsuspend();
        self.sync.kick();
        self.jobs.unsuspend();
    }

    /// The app is done with the vault (signed out, switched account, quitting): sync stops, the
    /// running steps finish and another process may take over the operations.
    pub fn close(&self) {
        self.sync.stop();
        self.ops.close();
    }

    /// The account signed out: the vault's work ends, then everything this device holds of it is
    /// deleted. Work still running after five seconds is not waited for; what it writes after
    /// goes at the next launch ([`crate::signed_out`]). The session then ends on the server too, if
    /// it can be reached. A mirror opened with its recovery phrase is deleted the same way; a window
    /// onto a mirror from a signed-in account deletes nothing.
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn delete_signed_out(&self) -> std::io::Result<()> {
        let opened = crate::mirror::opened::dir_of(&self.session);
        if self.read_only && opened.is_none() {
            return Ok(());
        }
        let (root, vault_id) = (self.session.root.clone(), self.session.vault_id.clone());
        if opened.is_none() {
            crate::signed_out::mark(&root, &vault_id)?;
        }
        self.sync.stop();
        let ended = async {
            self.jobs.suspend().await;
            self.ops.shutdown().await;
        };
        let limit = std::time::Duration::from_secs(5);
        if tokio::time::timeout(limit, ended).await.is_err() {
            log::warn!("signing out: work was still running when the vault's data was deleted");
        }
        self.store.close_connections();
        self.session.core_store.close_connections();
        if let Some(dir) = opened {
            return tokio::task::spawn_blocking(move || crate::signed_out::delete_dir(&root, &dir)).await.map_err(std::io::Error::other)?;
        }
        let deleted = tokio::task::spawn_blocking(move || crate::signed_out::delete_data(&root, &vault_id)).await.map_err(std::io::Error::other)?;
        if let Ok(Err(e)) = tokio::time::timeout(limit, self.session.client.logout()).await {
            log::info!("signing out: the server still has the session until it expires: {e}");
        }
        deleted
    }

    /// Resolves once this device has nothing left to send, or `cancel` fires.
    pub async fn wait_for_sync_idle(&self, cancel: &crate::jobs::CancelToken) {
        self.wait_for_sync_settled(cancel).await;
    }

    /// Waits until this device's changes are on the server, or until they cannot go because the
    /// account's storage is full (`false`), or `cancel` fires.
    pub async fn wait_for_sync_settled(&self, cancel: &crate::jobs::CancelToken) -> bool {
        let wake = Arc::new(tokio::sync::Notify::new());
        let notify = wake.clone();
        let _watch = self.store.subscribe(vec![Dep::Summary], move || notify.notify_one());
        loop {
            if cancel.is_cancelled() || self.queue.summary().map(|s| s.open == 0).unwrap_or(true) {
                return true;
            }
            if self.ops.flags().storage_full {
                return false;
            }
            tokio::select! {
                _ = wake.notified() => {}
                _ = cancel.cancelled() => return true,
            }
        }
    }

    /// A processing window the system gave the app: every job runs once past its power checks,
    /// then this waits up to five minutes for this device's changes to reach the server. When
    /// `cancel` fires the jobs stop between items and this returns.
    pub async fn run_background_window(&self, cancel: &crate::jobs::CancelToken) {
        let work = async {
            self.jobs.run_window().await;
            let _ = tokio::time::timeout(std::time::Duration::from_secs(5 * 60), self.wait_for_sync_idle(cancel)).await;
        };
        tokio::select! {
            _ = work => {}
            _ = cancel.cancelled() => self.jobs.stop_all(),
        }
    }

    /// The root of the local head: the server's, with this device's changes on top.
    pub fn local_root(&self) -> Result<Option<String>> {
        self.store.read(|db| self.head.local(db))
    }

    /// The entry (as JSON: `hash`, `type`, `size`, `id`, ...) at `path` in the local head.
    pub async fn lookup_local(&self, path: &[String]) -> Result<Option<serde_json::Value>> {
        let Some(root) = self.local_root()? else { return Ok(None) };
        self.cx.engine.lookup(&root, path).await
    }

    /// Follows the server's head once, now (slow: a network round trip). The projections are at the
    /// head when it returns, also one registered while the head was already moving.
    pub fn sync_now(&self) -> Result<()> {
        if self.read_only || self.ops.is_suspended() {
            return Ok(());
        }
        runtime().block_on(async {
            self.sync.pass().await?;
            self.projections.catch_up().await
        })
    }

    /// This device has never held the vault's head and is fetching it for the first time. Being
    /// behind after that does not count.
    pub fn first_catch_up(&self) -> bool {
        !self.read_only && self.sync.caught_up.state() != CatchUp::Current && matches!(self.ops.queue_confirmed(), Ok(None))
    }

    /// Calls `callback` at once whenever the local head changes.
    pub fn on_head_changed(&self, callback: impl Fn() + Send + Sync + 'static) -> Subscription {
        self.store.subscribe(vec![Dep::Head { root: "vault".into() }], callback)
    }

    /// One operation per `INDEX_OPS_PER_OPERATION` edits (`VaultUploads.editIndex`).
    pub fn edit_index(&self, index_path: &[String], ops: Vec<serde_json::Value>) -> Result<()> {
        self.start_index_edits(index_path, &ops, None).map(|_| ())
    }

    /// Starts the operations that make `ops` to the index at `index_path`, in `batch` if given,
    /// and returns their ids. Their edits reach the local head (and the projections) when each
    /// operation's first step is done, not when this returns.
    pub fn start_index_edits(&self, index_path: &[String], ops: &[serde_json::Value], batch: Option<&crate::uploads::UploadBatch>) -> Result<Vec<String>> {
        ops.chunks(INDEX_OPS_PER_OPERATION)
            .map(|chunk| self.queue.start(&edit_records(index_path.to_vec(), chunk.to_vec()), batch.map(|b| b.op.as_str())))
            .collect()
    }

    /// How many operations are not yet on the server, and how many of those failed.
    pub fn pending(&self) -> Result<(i64, i64)> {
        let s = self.queue.summary()?;
        Ok((s.open, s.failed))
    }
}

const UPLOAD_ACTIVITY: &str = "sync:metadata";
pub const DOWNLOAD_ACTIVITY: &str = "sync:download";

/// Sync > Activity's row for this device taking in another device's changes: it exists exactly
/// while they are being applied, counting the commits when they are taken in one at a time.
fn report_download(registry: &Arc<crate::jobs::activity::ActivityRegistry>, gate: &Arc<crate::jobs::gate::DeviceCaughtUpGate>) {
    use crate::jobs::activity::{Activity, ActivityKind, ActivityProgress, ActivityState};
    let applying = gate.state() == crate::jobs::gate::CatchUp::Applying;
    match (applying, registry.state_of(DOWNLOAD_ACTIVITY).is_some()) {
        (true, false) => {
            let gate = Arc::downgrade(gate);
            registry.add(Activity {
                id: DOWNLOAD_ACTIVITY.into(),
                kind: ActivityKind::SyncDownload,
                describe: Arc::new(|| "Catching up with your vault".into()),
                state: ActivityState::Running,
                waiting_for: None,
                error: None,
                progress: Some(Arc::new(move || match gate.upgrade().and_then(|g| g.progress()) {
                    Some((done, total)) => ActivityProgress::Count { done, total, unit: "commit".into() },
                    None => ActivityProgress::None,
                })),
                run_now: None,
                stop: None,
            })
        }
        (true, true) => registry.progressed(),
        (false, true) => registry.remove(DOWNLOAD_ACTIVITY, false),
        _ => {}
    }
}

/// Sync > Activity's row for this device sending its changes: running while it does, queued with
/// the reason while it waits, failed with the error. It exists exactly while there is something
/// to say.
fn report_upload(registry: &Arc<crate::jobs::activity::ActivityRegistry>, summary: &bunkerli_store::ops::Summary, flags: bunkerli_store::ops::Flags) {
    use crate::jobs::activity::{Activity, ActivityKind, ActivityState};
    let (state, waiting_for, error) = match summary.phase.as_str() {
        "working" => (ActivityState::Running, None, None),
        "waiting" => {
            let reason = if flags.storage_full {
                "Vault full"
            } else if !flags.online {
                "Waiting for a connection"
            } else if !flags.uploads_allowed {
                if crate::jobs::gate::NetworkPolicy::instance().on_hotspot() { "Paused on a hotspot" } else { "Waiting for Wi-Fi" }
            } else {
                "Waiting for earlier changes"
            };
            (ActivityState::Queued, Some(reason.to_string()), None)
        }
        "failed" => (ActivityState::Failed, None, summary.failed_operations.first().and_then(|f| f.error.clone())),
        _ => {
            if registry.state_of(UPLOAD_ACTIVITY).is_some() {
                registry.remove(UPLOAD_ACTIVITY, false);
            }
            return;
        }
    };
    if registry.state_of(UPLOAD_ACTIVITY).is_none() {
        registry.add(Activity { id: UPLOAD_ACTIVITY.into(), kind: ActivityKind::SyncUpload, describe: Arc::new(|| "Uploading changes".into()), state, waiting_for: None, error: None, progress: None, run_now: None, stop: None });
    }
    registry.update(UPLOAD_ACTIVITY, |a| {
        a.state = state;
        a.waiting_for = waiting_for;
        a.error = error;
    });
}

fn session_client(session: &VaultSession) -> bunkerli_client::Client {
    use bunkerli_client::{Client, CommitChain, FilePinStore, ReqwestHttp};
    let client = Client::new(&session.server_url, Arc::new(ReqwestHttp::new().expect("an HTTP client")))
        .with_chain(CommitChain::new(&session.vault_key, Box::new(FilePinStore::new(session.dir.join("pins-sync.json")))));
    client.set_token(session.client.token());
    client
}

/// Runs a store future to its end on the caller's (plain) thread.
pub fn futures_block<T>(f: impl std::future::Future<Output = Result<T>>) -> Result<T> {
    runtime().block_on(f)
}
