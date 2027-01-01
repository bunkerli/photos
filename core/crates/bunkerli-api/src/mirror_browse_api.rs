//! A window onto a mirror (`PhotosApp::open_mirror`, `KeepApp::open_mirror`, and
//! `open_mirror_with_phrase` on both, which needs no account): the same app
//! objects over a read-only vault read from the mirror, plus what such a window needs: how much
//! an action would cost on the store, and the pause after every so many requests.

use crate::foreign::*;
use std::path::Path;
use std::sync::Arc;

use bunkerli_app::mirror::{MirrorBrowse, connect_estimate, opened};
use bunkerli_app::session::VaultSession;
use bunkerli_app::vault::VaultApp;
use bunkerli_core::mirror::read::{BUDGET_STEP, MirrorBudget, MirrorCost};
use bunkerli_core::mirror::s3::S3Target;
use bunkerli_core::mirror::target::MirrorTarget;

use crate::ApiError;
use crate::core_api::{AppKind, VaultCore, failed, message};
use crate::sync_api::MirrorDestinationInfo;

/// What an action would cost on the mirror, and whether to ask the user first.
#[derive(Clone, Debug, uniffi::Record)]
pub struct MirrorCostInfo {
    pub requests: u64,
    pub bytes: u64,
    pub needs_asking: bool,
}

impl From<MirrorCost> for MirrorCostInfo {
    fn from(c: MirrorCost) -> Self {
        MirrorCostInfo { requests: c.requests, bytes: c.bytes, needs_asking: c.needs_asking() }
    }
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct MirrorBrowseInfo {
    /// `bucket/folder on host`.
    pub label: String,
    /// The commit the shown head is complete up to, none before it is read or for an empty mirror.
    pub head: Option<u64>,
    /// When the window last moved onto that head (ms).
    pub shown_at: Option<i64>,
    /// The mirror's newest commit once read.
    pub newest: Option<u64>,
    /// The window shows an older tree than the newest while that is read.
    pub behind: bool,
}

/// A file of `size` bytes is read as its manifest and at least one chunk per `MIN_CHUNK`.
fn file_requests(size: u64) -> u64 {
    size.div_ceil(bunkerli_crypto::chunker::MIN_CHUNK as u64).max(1)
}

/// Deletes what mirrors opened with a recovery phrase left behind when the app ended without
/// closing them; at launch, before one is opened. Off the main thread.
#[uniffi::export]
pub async fn delete_opened_mirrors(data_dir: String, kind: AppKind) {
    crate::blocking(move || opened::delete_all(Path::new(&data_dir), kind.folder())).await
}

impl VaultCore {
    /// Opens a mirror with its recovery phrase alone, without an account or the server: a
    /// read-only vault kept in a folder of its own until `delete_signed_out`.
    pub fn open_mirror_with_phrase(input: &MirrorDestinationInfo, phrase: &str, data_dir: &str, kind: AppKind) -> Result<Arc<VaultCore>, ApiError> {
        let (root, scope) = (Path::new(data_dir), kind.folder());
        let dir = opened::new_dir(root, scope);
        let open = || {
            let destination = input.destination();
            let target: Arc<dyn MirrorTarget> = Arc::new(S3Target::new(destination.s3.clone())?);
            let session = VaultSession::from_mirror(&*target, &destination.s3, phrase, &dir, root)?;
            let (browse, vault) = MirrorBrowse::open(&session, destination, scope, target, MirrorBudget::new())?;
            if browse.read_newest_blocking()?.is_none() {
                vault.close();
                return Err(bunkerli_crypto::Error::Format(format!("This mirror has no {scope} in it.")));
            }
            Ok((browse, vault))
        };
        let said = |e| match e {
            bunkerli_crypto::Error::Format(text) => message(&text),
            e => failed(e),
        };
        open().map_err(said).and_then(|(browse, vault)| Self::around(vault, kind, Some(browse))).inspect_err(|_| opened::delete(root, &dir))
    }

    fn browse_parts(&self, slot: &str) -> Result<(bunkerli_app::mirror::MirrorDestination, Arc<dyn bunkerli_core::mirror::target::MirrorTarget>), ApiError> {
        if self.browse.is_some() {
            return Err(message("this window already shows a mirror"));
        }
        let service = self.mirrors.by_slot(slot).ok_or_else(|| message("there is no such mirror"))?;
        let destination = service.destination().ok_or_else(|| message("the mirror is not set up"))?;
        let target = (self.mirrors.env().open_target)(&destination.s3).map_err(failed)?;
        Ok((destination, target))
    }

    /// Connects to mirror `slot` and opens a read-only vault over it, with its own store.
    pub fn open_browse(&self, slot: &str) -> Result<(Arc<MirrorBrowse>, Arc<VaultApp>), ApiError> {
        let (destination, target) = self.browse_parts(slot)?;
        MirrorBrowse::open(&self.vault.session, destination, self.kind.folder(), target, MirrorBudget::new()).map_err(failed)
    }

    fn browse(&self) -> Result<&Arc<MirrorBrowse>, ApiError> {
        self.browse.as_ref().ok_or_else(|| message("this window does not show a mirror"))
    }

    /// The cost of reading files of these hashes (their manifests) and sizes from the mirror. A
    /// file whose manifest the window has is taken to be here already: a manifest is only read
    /// when its file is.
    pub fn mirror_cost_of_files(&self, files: &[(String, u64)]) -> MirrorCostInfo {
        let Some(browse) = &self.browse else { return MirrorCost::default().into() };
        let mut cost = MirrorCost::default();
        let mut missing = Vec::new();
        for (hash, size) in files {
            if browse.blobs.estimate(std::slice::from_ref(hash), |_| 0).requests > 0 {
                missing.push(hash.clone());
                cost.requests += file_requests(*size);
                cost.bytes += size;
            }
        }
        let manifests = browse.blobs.estimate(&missing, |_| 0);
        cost.requests += manifests.requests;
        cost.bytes += manifests.bytes;
        cost.into()
    }
}

#[uniffi::export]
impl VaultCore {
    /// Whether this is a window onto a mirror: read-only, nothing from the server.
    pub fn is_mirror(&self) -> bool {
        self.browse.is_some()
    }

    /// Whether anything may be fetched ahead of what is on screen (not in a window onto a mirror).
    pub fn prefetch_allowed(&self) -> bool {
        self.browse.is_none()
    }

    pub fn mirror_browse_info(&self) -> Option<MirrorBrowseInfo> {
        let browse = self.browse.as_ref()?;
        let shown = browse.shown();
        Some(MirrorBrowseInfo {
            label: browse.destination.label(),
            head: shown.as_ref().map(|s| s.head.n),
            shown_at: shown.map(|s| s.at),
            newest: browse.newest().flatten().map(|h| h.n),
            behind: browse.behind(),
        })
    }

    /// What connecting to mirror `slot` costs (lists the mirror's pack indexes to find out).
    /// Slow: call off the main thread.
    pub async fn mirror_connect_cost(self: Arc<Self>, slot: String) -> Result<MirrorCostInfo, ApiError> {
        crate::blocking(move || {
            let (destination, target) = self.browse_parts(&slot)?;
            Ok(connect_estimate(&self.vault.session, &destination, self.kind.folder(), target, MirrorBudget::new()).map_err(failed)?.into())
        })
        .await
    }

    /// Reads the mirror's newest head (two requests), so the window can say what it is about to
    /// read before [show_newest_mirror](Self::show_newest_mirror) moves onto it. Returns its
    /// commit, none for an empty mirror. Call off the main thread.
    pub async fn read_newest_mirror_head(self: Arc<Self>) -> Result<Option<u64>, ApiError> {
        crate::blocking(move || {
            let browse = self.browse()?;
            Ok(browse.read_newest_blocking().map_err(failed)?.map(|h| h.n))
        })
        .await
    }

    /// Reads the mirror's newest head and shows it (the window's store fills from it). Returns the
    /// commit it is complete up to, none for an empty mirror. Slow: call off the main thread.
    pub async fn show_newest_mirror(self: Arc<Self>) -> Result<Option<u64>, ApiError> {
        crate::blocking(move || {
            let browse = self.browse()?;
            Ok(browse.show_newest_blocking(&self.vault).map_err(failed)?.map(|h| h.n))
        })
        .await
    }

    pub fn watch_mirror_reads(&self, listener: Arc<dyn MirrorReadsListener>) {
        if let Some(browse) = &self.browse {
            browse.budget.on_pause(move |used| listener.paused(used));
        }
    }

    /// The user said to go on: another round of requests before asking again.
    pub async fn continue_mirror_reads(self: Arc<Self>) {
        crate::blocking(move || {
            if let Some(browse) = &self.browse {
                browse.budget.grant(BUDGET_STEP);
            }
        })
        .await
    }

    /// The user agreed to an action estimated at `requests`: lets that many go without asking.
    pub async fn allow_mirror_reads(self: Arc<Self>, requests: u64) {
        crate::blocking(move || {
            if let Some(browse) = &self.browse {
                browse.budget.grant(requests);
            }
        })
        .await
    }

    /// The user said to stop: what is waiting fails, and the next request asks again.
    pub async fn stop_mirror_reads(self: Arc<Self>) {
        crate::blocking(move || {
            if let Some(browse) = &self.browse {
                browse.budget.stop();
            }
        })
        .await
    }

    /// The window is closing: everything waiting or still to come fails at once.
    pub fn close_mirror(&self) {
        if let Some(browse) = &self.browse {
            browse.close();
        }
    }
}
