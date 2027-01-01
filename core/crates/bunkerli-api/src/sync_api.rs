//! The Sync screen (`MirrorsScreen`, `MirrorFormScreen`, `ActivityList`): this device's switches,
//! the account's mirrors, and what the background work is doing.

use std::sync::Arc;

use bunkerli_app::jobs::activity::{ActivityKind, ActivityProgress, ActivityRow, ActivityState};
use bunkerli_app::mirror::{MirrorBehind, MirrorDestination, MirrorError, MirrorService, MirrorView};
use bunkerli_core::mirror::S3Config;

use crate::{ApiError, LibraryListener, VaultCore};

/// One row of Sync > Activity.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ActivityInfo {
    pub id: String,
    /// "job", "projection", "import", "syncUpload" or "syncDownload".
    pub kind: String,
    pub description: String,
    /// "queued", "running", "failed" or "done".
    pub state: String,
    pub waiting_for: Option<String>,
    pub error: Option<String>,
    /// Counted progress, with what is counted ("photo", "bytes"); both none while it cannot be told.
    pub progress_done: Option<u64>,
    pub progress_total: Option<u64>,
    pub progress_unit: Option<String>,
    pub can_run_now: bool,
    pub can_stop: bool,
}

fn activity_info(row: ActivityRow) -> ActivityInfo {
    let (done, total, unit) = match row.progress {
        ActivityProgress::Count { done, total, unit } => (Some(done), Some(total), Some(unit)),
        _ => (None, None, None),
    };
    ActivityInfo {
        id: row.id,
        kind: match row.kind {
            ActivityKind::Job => "job",
            ActivityKind::Projection => "projection",
            ActivityKind::Import => "import",
            ActivityKind::SyncUpload => "syncUpload",
            ActivityKind::SyncDownload => "syncDownload",
        }
        .into(),
        description: row.description,
        state: match row.state {
            ActivityState::Queued => "queued",
            ActivityState::Running => "running",
            ActivityState::Failed => "failed",
            ActivityState::Done => "done",
        }
        .into(),
        waiting_for: row.waiting_for,
        error: row.error,
        progress_done: done,
        progress_total: total,
        progress_unit: unit,
        can_run_now: row.can_run_now,
        can_stop: row.can_stop,
    }
}

/// Where a mirror is, as the form edits it.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MirrorDestinationInfo {
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub prefix: String,
    pub access_key: String,
    pub secret_key: String,
    /// Pack size in KiB; 0 for no packing.
    pub pack_kb: u32,
}

impl MirrorDestinationInfo {
    pub(crate) fn destination(&self) -> MirrorDestination {
        MirrorDestination {
            s3: S3Config {
                endpoint: MirrorDestination::normalize_endpoint(&self.endpoint),
                region: self.region.trim().into(),
                bucket: self.bucket.trim().into(),
                prefix: self.prefix.trim().into(),
                access_key: self.access_key.trim().into(),
                secret_key: self.secret_key.trim().into(),
            },
            pack_kb: self.pack_kb,
        }
    }
}

fn destination_info(d: &MirrorDestination) -> MirrorDestinationInfo {
    MirrorDestinationInfo { endpoint: d.s3.endpoint.clone(), region: d.s3.region.clone(), bucket: d.s3.bucket.clone(), prefix: d.s3.prefix.clone(), access_key: d.s3.access_key.clone(), secret_key: d.s3.secret_key.clone(), pack_kb: d.pack_kb }
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MirrorBehindInfo {
    pub versions: Option<u64>,
    pub files: u64,
    pub bytes: u64,
    pub items: Option<u64>,
    pub current: bool,
    pub cached: bool,
    /// Milliseconds since the epoch.
    pub seen_at: Option<i64>,
}

fn behind_info(b: MirrorBehind) -> MirrorBehindInfo {
    MirrorBehindInfo { versions: b.versions, files: b.files, bytes: b.bytes, items: b.items, current: b.current, cached: b.cached, seen_at: b.seen_at }
}

/// What the last successful run did.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MirrorLastInfo {
    pub at: i64,
    pub head: u64,
    pub blobs: u64,
    pub bytes: u64,
    pub verified: u64,
    pub unverified: u64,
}

/// One mirror as the Sync screen shows it.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MirrorInfo {
    pub slot: String,
    pub destination: Option<MirrorDestinationInfo>,
    /// `bucket/folder on host`.
    pub label: Option<String>,
    /// "notSetUp", "idle", "running", "waiting", "paused", "off" or "error".
    pub state: String,
    pub note: Option<String>,
    pub last: Option<MirrorLastInfo>,
    pub sent_bytes: Option<u64>,
    pub behind: Option<MirrorBehindInfo>,
    pub checking_behind: bool,
    pub behind_note: Option<String>,
    pub running: bool,
    pub paused: bool,
    pub preparing_to_upload: bool,
    /// Pack indexes read, of those a run reads before it uploads.
    pub indexing_done: Option<u64>,
    pub indexing_total: Option<u64>,
    pub progress_done: Option<u64>,
    pub progress_total: Option<u64>,
    pub mirrored_commit_at: Option<i64>,
    /// What the app counts among the files a mirror lacks ("photo").
    pub item_name: String,
}

fn mirror_info(v: MirrorView) -> MirrorInfo {
    MirrorInfo {
        slot: v.slot,
        label: v.destination.as_ref().map(MirrorDestination::label),
        destination: v.destination.as_ref().map(destination_info),
        state: v.state.as_str().into(),
        note: v.note,
        last: v.last.map(|l| MirrorLastInfo { at: l.at, head: l.head, blobs: l.blobs, bytes: l.bytes, verified: l.verified, unverified: l.unverified }),
        sent_bytes: v.sent_bytes,
        behind: v.behind.map(behind_info),
        checking_behind: v.checking_behind,
        behind_note: v.behind_note,
        running: v.running,
        paused: v.paused,
        preparing_to_upload: v.preparing_to_upload,
        indexing_done: v.indexing.map(|p| p.0),
        indexing_total: v.indexing.map(|p| p.1),
        progress_done: v.progress.map(|p| p.0),
        progress_total: v.progress.map(|p| p.1),
        mirrored_commit_at: v.mirrored_commit_at,
        item_name: "photo".into(),
    }
}

/// What the form still needs, by the names it uses; empty when the destination is complete.
#[uniffi::export]
pub fn mirror_missing(input: MirrorDestinationInfo) -> Vec<String> {
    input.destination().missing().into_iter().map(String::from).collect()
}

/// What was typed as an endpoint, made into a URL.
#[uniffi::export]
pub fn mirror_normalize_endpoint(typed: String) -> String {
    MirrorDestination::normalize_endpoint(&typed)
}

fn failed(e: MirrorError) -> ApiError {
    ApiError::Failed { message: e.to_string() }
}

impl VaultCore {
    fn mirror_service(&self, slot: &str) -> Result<Arc<MirrorService>, ApiError> {
        self.mirrors.by_slot(slot).ok_or_else(|| ApiError::Failed { message: "That mirror is gone".into() })
    }
}

#[uniffi::export]
impl VaultCore {
    // --- activity --------------------------------------------------------------------------

    /// Everything running, queued, failed or just done, in the order it started.
    pub async fn activities(self: Arc<Self>) -> Vec<ActivityInfo> {
        crate::blocking(move || {
            self.vault_app().activities.all().into_iter().map(activity_info).collect()
        })
        .await
    }

    /// Calls `listener` whenever an activity changes.
    pub fn watch_activities(&self, listener: Arc<dyn LibraryListener>) {
        *self.activity_watch.lock().unwrap() = Some(self.vault_app().activities.listen(Arc::new(move || listener.changed())));
    }

    pub fn unwatch_activities(&self) {
        self.activity_watch.lock().unwrap().take();
    }

    pub fn activity_run_now(&self, id: String) {
        self.vault_app().activities.run_now(&id);
    }

    pub fn activity_stop(&self, id: String) {
        self.vault_app().activities.stop(&id);
    }

    // --- mirrors ---------------------------------------------------------------------------

    pub async fn mirrors(self: Arc<Self>) -> Vec<MirrorInfo> {
        crate::blocking(move || {
            self.mirrors.mirrors().iter().map(|m| mirror_info(m.view())).collect()
        })
        .await
    }

    /// Calls `listener` whenever a mirror changes or one is added or removed.
    pub fn watch_mirrors(&self, listener: Arc<dyn LibraryListener>) {
        *self.mirror_watch.lock().unwrap() = Some(self.mirrors.listen(Arc::new(move || listener.changed())));
    }

    pub fn unwatch_mirrors(&self) {
        self.mirror_watch.lock().unwrap().take();
    }

    /// Fetches the mirrors' settings from the server and works out how far behind each is (slow:
    /// call off the main thread).
    pub async fn mirrors_refresh(self: Arc<Self>) {
        crate::blocking(move || {
            let hub = self.mirrors.clone();
            bunkerli_core::blobs::runtime().block_on(async move {
                hub.refresh().await;
                for mirror in hub.mirrors() {
                    if mirror.is_set_up() {
                        mirror.refresh_behind().await;
                    }
                }
            });
        })
        .await
    }

    /// Whether another mirror is already at this store (`except` is the one being changed).
    pub fn mirror_exists(&self, input: MirrorDestinationInfo, except: Option<String>) -> bool {
        self.mirrors.holds(&input.destination(), except.as_deref())
    }

    /// Proves the endpoint, bucket and keys work. Returns how many versions the store holds.
    pub async fn mirror_test(self: Arc<Self>, input: MirrorDestinationInfo) -> Result<u64, ApiError> {
        crate::blocking(move || {
            let hub = self.mirrors.clone();
            bunkerli_core::blobs::runtime().block_on(async move { hub.test(&input.destination()).await }).map_err(|e| ApiError::Failed { message: e.to_string() })
        })
        .await
    }

    /// Adds a mirror for every device and starts a run; returns its slot.
    pub async fn mirror_add(self: Arc<Self>, input: MirrorDestinationInfo) -> Result<String, ApiError> {
        crate::blocking(move || {
            let hub = self.mirrors.clone();
            bunkerli_core::blobs::runtime().block_on(async move { hub.add(input.destination()).await }).map(|m| m.slot.clone()).map_err(failed)
        })
        .await
    }

    /// Saves new settings for the mirror in `slot`, for every device.
    pub async fn mirror_change(self: Arc<Self>, slot: String, input: MirrorDestinationInfo) -> Result<(), ApiError> {
        crate::blocking(move || {
            let service = self.mirror_service(&slot)?;
            bunkerli_core::blobs::runtime().block_on(async move { service.save_destination(input.destination()).await }).map_err(failed)
        })
        .await
    }

    /// Forgets the mirror for every device. What is already in its store stays there.
    pub async fn mirror_remove(self: Arc<Self>, slot: String) -> Result<(), ApiError> {
        crate::blocking(move || {
            let service = self.mirror_service(&slot)?;
            let hub = self.mirrors.clone();
            bunkerli_core::blobs::runtime().block_on(async move { hub.remove(&service).await }).map_err(failed)
        })
        .await
    }

    pub async fn mirror_pause(self: Arc<Self>, slot: String) -> Result<(), ApiError> {
        crate::blocking(move || {
            self.mirror_service(&slot)?.pause();
            Ok(())
        })
        .await
    }

    pub async fn mirror_resume(self: Arc<Self>, slot: String) -> Result<(), ApiError> {
        crate::blocking(move || {
            self.mirror_service(&slot)?.resume();
            Ok(())
        })
        .await
    }

    /// Works out how far behind one mirror is (slow: call off the main thread).
    pub async fn mirror_check_behind(self: Arc<Self>, slot: String) {
        crate::blocking(move || {
            if let Ok(service) = self.mirror_service(&slot) {
                bunkerli_core::blobs::runtime().block_on(async move { service.refresh_behind().await });
            }
        })
        .await
    }

    /// "Mirror now": runs at once, whatever the power state says.
    pub fn mirror_now(&self) {
        self.mirrors.run_now();
    }

    /// Stops the run in progress.
    pub fn mirror_stop(&self) {
        self.mirrors.stop_all("it was asked to stop");
    }

    // --- the route out ---------------------------------------------------------------------

    /// What the host knows of the route out: on a hotspot (macOS), on cellular data (elsewhere).
    pub fn set_network_state(&self, on_hotspot: bool, on_cellular: bool) {
        bunkerli_app::jobs::gate::NetworkPolicy::instance().set(on_hotspot, on_cellular);
    }

    /// The network came back or the device woke: jobs that failed for want of a connection try again.
    pub fn network_woke(&self) {
        bunkerli_app::jobs::gate::NetworkPolicy::instance().wake();
    }
}
