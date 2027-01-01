//! The Photos app's surface: sign in, libraries, the grid's photos, selection edits, albums,
//! importing, scrolling, tiles and the viewer. Everything here that takes keys or paths and does
//! work blocks until it is done: call it off the UI thread.

use crate::foreign::*;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bunkerli_app::gate::{LoadPriority, PlaceFn, TileWait};
use bunkerli_app::grid::{Geometry, Planner, ScrollForecast};
use bunkerli_photos::hub::{Domain, LibraryHub};
use bunkerli_photos::importer::ImportSource;
use bunkerli_photos::clip_stream::ClipSource;
use bunkerli_photos::media::{FastCheck, TileOutcome};
use bunkerli_photos::model::*;
use bunkerli_photos::xmp::XmpSummary;
use bunkerli_app::session::VaultSession;
use bunkerli_app::settings::{LocalDeviceSettings, LocalVaultSettings, SettingsFile};
use bunkerli_app::synced_settings::{AlbumOrder, SyncedSettings};
use bunkerli_app::thumbnailer::{NativeThumbnail, Thumbnailer};
use bunkerli_app::vault::VaultApp;
use bunkerli_core::vault::Op;
use bunkerli_photos::imports::hub::PhotoImports;
use bunkerli_store::Subscription;

use crate::{ApiError, MirrorCostInfo};
use crate::core_api::{failed, message, recover_session, register_session, resume_session, sign_in_session, AppKind, Credentials, VaultCore};

/// The photos on show, borrowed from the library's view (nothing is copied).
struct Shown {
    view: Arc<bunkerli_photos::library::LibraryView>,
    favourites: bool,
}

impl std::ops::Deref for Shown {
    type Target = [Arc<Photo>];
    fn deref(&self) -> &[Arc<Photo>] {
        if self.favourites { &self.view.favorites } else { &self.view.timeline }
    }
}

/// Where a grid outside the timeline is scrolled to (its content offset and viewport height), read
/// when its waiting thumbnail requests are ranked.
#[derive(uniffi::Object, Default)]
pub struct ScrollFocus {
    at: Mutex<(f64, f64)>,
    forecast: Arc<Mutex<ScrollForecast>>,
}

#[uniffi::export]
impl ScrollFocus {
    #[uniffi::constructor]
    pub fn new() -> Arc<ScrollFocus> {
        Arc::new(ScrollFocus::default())
    }

    pub fn set(&self, pixels: f64, viewport: f64) {
        *self.at.lock().unwrap() = (pixels, viewport);
    }

    /// The grid scrolled to `pixels` by `delta`. True when it turned fast or stopped being fast.
    pub fn scroll(&self, pixels: f64, viewport: f64, delta: f64, now_micros: i64) -> bool {
        self.set(pixels, viewport);
        self.forecast.lock().unwrap().on_scroll(pixels, viewport, delta, now_micros)
    }

    /// The scroll ended or paused. True when it had been fast.
    pub fn ended(&self) -> bool {
        self.forecast.lock().unwrap().stop()
    }

    pub fn is_fast(&self) -> bool {
        self.forecast.lock().unwrap().is_fast()
    }
}

/// A grid whose tile size the person picks with its zoom slider.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum GridKind {
    Timeline,
    Trips,
    People,
    Albums,
}

/// Where a player reads a video from: a file, or a local URL that answers as it downloads.
#[derive(Clone, Debug, uniffi::Record)]
pub struct ClipSourceInfo {
    pub location: String,
    pub is_url: bool,
}

/// Photos moved to another library: the keys of those that ended up there, and a token for
/// `VaultCore::undo_change`.
#[derive(Clone, Debug, uniffi::Record)]
pub struct MovedPhotos {
    pub keys: Vec<String>,
    pub undo: Option<String>,
}

/// One photo or video as the grid and the viewer show it.
#[derive(Clone, Debug, uniffi::Record)]
pub struct PhotoInfo {
    /// What tells this photo from every other (its item id): what selections and edits name.
    pub key: String,
    pub record_key: Option<String>,
    pub name: String,
    pub original_hash: Option<String>,
    pub size: Option<i64>,
    pub captured_ms: Option<i64>,
    /// The clock and calendar it was taken by, as milliseconds labelled UTC.
    pub wall_ms: Option<i64>,
    pub thumb: Option<String>,
    pub favourite: bool,
    pub is_live: bool,
    pub is_video: bool,
    pub has_meta: bool,
    pub quarter_turns: i64,
    pub is_pending: bool,
    /// "pending", "failed" or "conflicted" while an operation is on it.
    pub pending_status: Option<String>,
    pub pending_error: Option<String>,
    pub stack: Option<String>,
    pub stack_primary: bool,
    /// How many photos are in the stack it shows (1 when it is in none).
    pub stack_size: u32,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    /// Whether the original is HDR; meaningful once `hdr_checked`.
    pub is_hdr: bool,
    /// Whether the original has been looked at for HDR yet.
    pub hdr_checked: bool,
}

fn info_of(p: &Photo, stack_size: usize) -> PhotoInfo {
    PhotoInfo {
        key: p.key(),
        record_key: p.record.as_ref().map(|r| r.key.clone()),
        name: p.name().to_string(),
        original_hash: p.hash().map(String::from),
        size: p.size_bytes(),
        captured_ms: p.captured_ms,
        wall_ms: p.captured_wall(),
        thumb: p.thumb.as_ref().and_then(|t| t.hash.clone()),
        favourite: p.favorite,
        is_live: p.live,
        is_video: p.is_video(),
        has_meta: p.has_meta,
        quarter_turns: p.quarter_turns,
        is_pending: p.is_pending(),
        pending_status: p.original.pending_status.clone(),
        pending_error: p.original.pending_error.clone(),
        stack: p.stack.clone(),
        stack_primary: p.stack_primary,
        stack_size: stack_size.max(1) as u32,
        latitude: p.latitude,
        longitude: p.longitude,
        is_hdr: p.hdr,
        hdr_checked: p.hdr_checked,
    }
}

/// What the actions on a selection depend on.
#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct SelectionFacts {
    /// How many of the photos the library still has.
    pub count: u64,
    pub all_favorite: bool,
    pub any_video: bool,
    /// How many have an upload or a change on its way, the failed ones among them.
    pub pending: u64,
    /// How many are not wholly in the vault yet (no record, or an upload pending: what a move or
    /// adding to an album skips), and how many could not be uploaded.
    pub uploading: u64,
    pub failed: u64,
    /// The first photo's name, for a link's default title.
    pub first_name: Option<String>,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct LibraryInfo {
    pub id: String,
    pub name: String,
    pub nav_label: String,
    pub is_main: bool,
    pub is_side: bool,
    pub is_hidden: bool,
}

fn library_info(l: &LibraryRef) -> LibraryInfo {
    LibraryInfo { id: l.id.clone(), name: l.name.clone(), nav_label: l.nav_label(), is_main: *l == LibraryRef::main(), is_side: l.is_side(), is_hidden: l.is_hidden() }
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct MonthInfo {
    pub title: String,
    pub start: u64,
    pub len: u64,
}

/// A month group of the grouped timeline: `len` photos from `start`, its header's top at `top`.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct GridSection {
    pub title: String,
    pub start: u64,
    pub len: u64,
    pub top: f64,
}

/// Where the timeline's tiles are: the content's height and, when it is grouped by date, its
/// groups (none when it is one continuous grid).
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct GridLayout {
    pub height: f64,
    pub sections: Vec<GridSection>,
}

/// A date beside the scrollbar, `at` points down its track.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ScrubMark {
    pub label: String,
    pub at: f64,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct AlbumInfo {
    pub name: String,
    pub count: Option<i64>,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct AlbumPreviewInfo {
    pub count: u64,
    pub covers: Vec<PhotoInfo>,
    pub newest_wall_ms: Option<i64>,
}

/// How the album list is sorted: "latestPhoto", "name" or "count".
#[derive(Clone, Debug, uniffi::Record)]
pub struct AlbumSortInfo {
    pub sort: String,
    pub ascending: bool,
}

/// What an album's photos are ordered by: "taken" or "name".
#[derive(Clone, Debug, uniffi::Record)]
pub struct AlbumOrderInfo {
    pub by: String,
    pub ascending: bool,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct ImportOutcomeInfo {
    pub added: u64,
    pub already_there: u64,
    pub not_photos: u64,
    pub failed: Vec<String>,
    pub conflicts: Vec<String>,
    /// The drop was big enough to become an import of its own, which carries on in the background.
    pub import_started: bool,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct WorkProgress {
    pub done: u64,
    pub total: u64,
    pub label: String,
}

/// What a photo's sidecar and record say, for the details card.
#[derive(Clone, Debug, uniffi::Record)]
pub struct PhotoDetails {
    pub name: String,
    pub description: Option<String>,
    pub place: Option<String>,
    pub camera: Option<String>,
    pub tags: Vec<String>,
    pub people: Vec<String>,
    pub rating: Option<i64>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

/// The names `photos` came with, by key, read from their sidecars a few at a time.
fn shown_names(sidecars: &bunkerli_photos::sidecars::PhotoSidecars, photos: &[Photo]) -> HashMap<String, String> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out = Mutex::new(HashMap::new());
    std::thread::scope(|scope| {
        for _ in 0..bunkerli_core::power::parallelism(8).max(1) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let Some(p) = photos.get(i) else { return };
                    let name = sidecars.shown_name(p, bunkerli_core::network::Priority::Low);
                    out.lock().unwrap().insert(p.key(), name);
                }
            });
        }
    });
    out.into_inner().unwrap()
}

fn details_of(p: &Photo, s: Option<XmpSummary>) -> PhotoDetails {
    let s = s.unwrap_or_default();
    PhotoDetails {
        name: s.original_file_name.unwrap_or_else(|| p.name().to_string()),
        description: s.description,
        place: s.place,
        camera: s.camera,
        tags: s.tags,
        people: s.people,
        rating: s.rating,
        latitude: s.latitude.or(p.latitude),
        longitude: s.longitude.or(p.longitude),
    }
}

#[derive(uniffi::Object)]
pub struct TileTicket {
    cancel: Option<Arc<Op>>,
}

#[uniffi::export]
impl TileTicket {
    /// The tile went off screen or was replaced: stop fetching for it.
    pub fn cancel(&self) {
        if let Some(c) = &self.cancel {
            c.cancel();
        }
    }
}

/// The viewer's page on screen holds its neighbours back until its own original has loaded.
#[derive(uniffi::Object)]
pub struct NeighbourHold {
    release: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

#[uniffi::export]
impl NeighbourHold {
    pub fn release(&self) {
        if let Some(f) = self.release.lock().unwrap().take() {
            f();
        }
    }
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct ScrollUpdate {
    /// Whether the grid started or stopped being scrolled fast with this update.
    pub fast_changed: bool,
    pub fast: bool,
    /// Tiles about to scroll into view, nearest to the viewport first: decode the ones whose
    /// thumbnail is already on the device.
    pub preload: Vec<u64>,
}

#[derive(Clone, Debug, Default, uniffi::Record)]
pub struct NativeThumbnailInfo {
    pub captured: Option<String>,
    pub duration: Option<f64>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub iso6709: Option<String>,
}

pub(crate) struct ThumbBridge(pub(crate) Arc<dyn HostThumbnailer>);

impl Thumbnailer for ThumbBridge {
    fn render(&self, source: &str, output: &str, video: bool, max_side: u32) -> Option<NativeThumbnail> {
        let i = self.0.render(source.into(), output.into(), video, max_side)?;
        Some(NativeThumbnail { captured: i.captured, duration: i.duration, latitude: i.latitude, longitude: i.longitude, iso6709: i.iso6709 })
    }

    fn render_kind(&self, source: &str, output: &str, kind: bunkerli_app::thumbnailer::ThumbnailKind, max_side: u32) -> Option<NativeThumbnail> {
        match kind {
            bunkerli_app::thumbnailer::ThumbnailKind::Pdf => self.0.render_pdf(source.into(), output.into(), max_side).then(NativeThumbnail::default),
            other => self.render(source, output, other == bunkerli_app::thumbnailer::ThumbnailKind::Video, max_side),
        }
    }
}

#[derive(uniffi::Object)]
pub struct PhotosApp {
    pub(crate) core: Arc<VaultCore>,
    pub(crate) vault: Arc<VaultApp>,
    hub: Arc<LibraryHub>,
    watching: Mutex<Option<Subscription>>,
    conflicts_watch: Mutex<Option<Subscription>>,
    overlay_watch: Mutex<Option<bunkerli_app::jobs::Listening>>,
    lists_watch: Mutex<Option<Subscription>>,
    work_watch: Mutex<Option<bunkerli_app::jobs::Listening>>,
    work_listener: Mutex<Option<Arc<dyn LibraryListener>>>,
    listener: Mutex<Option<Arc<dyn LibraryListener>>>,
    favourites_only: Mutex<bool>,
    planner: Arc<Mutex<Planner>>,
    device: Arc<SettingsFile<LocalDeviceSettings>>,
    pub(crate) local: Arc<SettingsFile<LocalVaultSettings>>,
    synced: Arc<SyncedSettings>,
    cache_dir: PathBuf,
    pub(crate) geo: Mutex<Option<(Arc<bunkerli_photos::library::LibraryView>, Arc<bunkerli_photos::geo::GeoIndex>)>>,
    pub(crate) people: Arc<bunkerli_photos::people_service::PeopleService>,
    pub(crate) people_watch: Mutex<Vec<bunkerli_app::jobs::Listening>>,
    pub(crate) backup: Arc<bunkerli_photos::device_backup::DeviceBackupController>,
    pub(crate) backup_watch: Mutex<Vec<bunkerli_app::jobs::Listening>>,
    pub(crate) search: Arc<bunkerli_photos::semantic_search::SemanticSearchService>,
    pub(crate) search_watch: Mutex<Vec<bunkerli_app::jobs::Listening>>,
    pub(crate) duplicates: Arc<bunkerli_photos::duplicates_service::DuplicatesService>,
    pub(crate) duplicates_watch: Mutex<Vec<bunkerli_app::jobs::Listening>>,
    pub(crate) catch_up_watch: Mutex<Option<bunkerli_app::jobs::Listening>>,
    pub(crate) imports: Arc<bunkerli_app::imports::hub::ImportsHub>,
    pub(crate) face_hook: Arc<bunkerli_photos::people_service::FaceHookSlot>,
    pub(crate) semantic_hook: Arc<bunkerli_photos::semantic_search::SemanticHookSlot>,
    pub(crate) deleted: Option<Arc<bunkerli_app::lost_found::DeletedIndex>>,
    _deleted_job: Option<Arc<bunkerli_app::lost_found::DeletedFilesJob>>,
    /// The thumbnails of the deleted photos the Deleted section shows, by their key.
    pub(crate) deleted_thumbs: Arc<Mutex<HashMap<String, String>>>,
}

impl PhotosApp {
    /// `reload`'s work, on the calling thread.
    pub(crate) fn reload_now(&self) -> Result<bool, ApiError> {
        let t = std::time::Instant::now(); // LAUNCHDBG
        let d = self.domain();
        let changed = d.library.reload().map_err(failed)?;
        let read_ms = t.elapsed().as_millis(); // LAUNCHDBG
        if changed {
            d.sidecars.index_stacks_once(d.library.view().stacks_need_index);
            d.names.name_once();
        }
        log::debug!("LAUNCHDBG reload: changed={changed} read {read_ms}ms, stacks+names done at {}ms", t.elapsed().as_millis()); // LAUNCHDBG
        Ok(changed)
    }

    fn build(session: VaultSession) -> Result<Arc<PhotosApp>, ApiError> {
        let t = std::time::Instant::now(); // LAUNCHDBG
        let core = VaultCore::open(session, AppKind::Photos)?;
        log::debug!("LAUNCHDBG core open {}ms", t.elapsed().as_millis()); // LAUNCHDBG
        let app = Self::build_over(core)?;
        log::debug!("LAUNCHDBG photos app built at {}ms", t.elapsed().as_millis()); // LAUNCHDBG
        Ok(app)
    }

    fn build_over(core: Arc<VaultCore>) -> Result<Arc<PhotosApp>, ApiError> {
        let t = std::time::Instant::now(); // LAUNCHDBG
        bunkerli_core::blobs::runtime().block_on(bunkerli_photos::projections::register_photo_projections(&core.vault)).map_err(ApiError::from)?;
        log::debug!("LAUNCHDBG photo projections registered {}ms", t.elapsed().as_millis()); // LAUNCHDBG
        let cache_dir = core.vault.session.dir.join("tiles");
        let (vault, device, local, synced) = (core.vault.clone(), core.device.clone(), core.local.clone(), core.synced.clone());
        let face_hook = Arc::new(bunkerli_photos::people_service::FaceHookSlot::default());
        let semantic_hook = Arc::new(bunkerli_photos::semantic_search::SemanticHookSlot::default());
        let hub = LibraryHub::new(vault.clone(), Some(face_hook.clone()), Some(semantic_hook.clone()));
        let power = bunkerli_app::jobs::gate::PowerPolicy::instance();
        let people = bunkerli_photos::people_service::PeopleService::new(vault.clone(), synced.clone(), power);
        *face_hook.0.lock().unwrap() = Some(people.weak());
        let search = bunkerli_photos::semantic_search::SemanticSearchService::new(vault.clone(), synced.clone(), bunkerli_app::jobs::gate::PowerPolicy::instance());
        *semantic_hook.0.lock().unwrap() = Some(Arc::downgrade(&search));
        let backup = bunkerli_photos::device_backup::DeviceBackupController::new(vault.clone(), local.clone(), device.clone(), Some(face_hook.clone()), Some(semantic_hook.clone()));
        let duplicates = bunkerli_photos::duplicates_service::DuplicatesService::new(vault.clone(), local.clone(), bunkerli_app::jobs::gate::PowerPolicy::instance());
        let imports = core.imports.clone();
        imports.enable_dropped(&vault);
        let planner = Arc::new(Mutex::new(Planner::desktop(Geometry::flat(6, 200.0))));
        let deleted = core.browse.is_none().then(|| bunkerli_app::lost_found::DeletedIndex::new(vault.session.clone()));
        let deleted_job = deleted.as_ref().map(|d| bunkerli_app::lost_found::DeletedFilesJob::register(&vault, d.clone(), device.clone()));
        let app = Arc::new(PhotosApp {
            core,
            vault,
            hub,
            watching: Mutex::new(None),
            conflicts_watch: Mutex::new(None),
            overlay_watch: Mutex::new(None),
            lists_watch: Mutex::new(None),
            work_watch: Mutex::new(None),
            work_listener: Mutex::new(None),
            listener: Mutex::new(None),
            favourites_only: Mutex::new(false),
            planner,
            device,
            local,
            synced,
            cache_dir,
            geo: Default::default(),
            people,
            people_watch: Mutex::new(Vec::new()),
            backup,
            backup_watch: Mutex::new(Vec::new()),
            search,
            search_watch: Mutex::new(Vec::new()),
            duplicates,
            duplicates_watch: Mutex::new(Vec::new()),
            catch_up_watch: Mutex::new(None),
            imports,
            face_hook: face_hook.clone(),
            semantic_hook: semantic_hook.clone(),
            deleted,
            _deleted_job: deleted_job,
            deleted_thumbs: Default::default(),
        });
        app.wire(&app.hub.current());
        Ok(app)
    }

    pub(crate) fn infos_of(&self, photos: &[Arc<Photo>]) -> Vec<PhotoInfo> {
        self.infos(photos)
    }

    pub(crate) fn domain_now(&self) -> Arc<Domain> {
        self.domain()
    }

    pub(crate) fn vault_app(&self) -> &Arc<VaultApp> {
        &self.vault
    }

    /// Lets the grid's scroll forecast tell a domain's media whether tiles may be fetched.
    fn wire(&self, d: &Arc<Domain>) {
        if d.wired.swap(true, std::sync::atomic::Ordering::AcqRel) {
            return;
        }
        let planner = self.planner.clone();
        *d.media.is_fast.lock().unwrap() = Arc::new(move || planner.lock().unwrap().forecast.is_fast());
        if d.library.overlay().is_none() && d.library.lib.root == bunkerli_photos::model::LibraryRef::main().root {
            d.library.set_overlay(self.backup.overlay.clone());
        }
    }

    fn domain(&self) -> Arc<Domain> {
        let d = self.hub.current();
        self.wire(&d);
        d
    }

    fn shown(&self) -> Shown {
        Shown { view: self.domain().library.view(), favourites: *self.favourites_only.lock().unwrap() }
    }

    pub(crate) fn photos_of(&self, keys: &[String]) -> Vec<Arc<Photo>> {
        let lib = self.domain().library.clone();
        keys.iter().filter_map(|k| lib.photo_by_key(k)).collect()
    }

    fn stack_size(&self, p: &Photo) -> usize {
        self.domain().library.view().stacks.get(p.stack.as_ref().unwrap_or(&String::new())).map(|s| s.len()).unwrap_or(1)
    }

    fn infos(&self, photos: &[Arc<Photo>]) -> Vec<PhotoInfo> {
        let view = self.domain().library.view();
        photos.iter().map(|p| info_of(p, p.stack.as_ref().and_then(|s| view.stacks.get(s)).map(|s| s.len()).unwrap_or(1))).collect()
    }
}

fn parse_library(app: &PhotosApp, id: &str) -> Option<LibraryRef> {
    app.hub.libraries().into_iter().find(|l| l.id == id)
}

#[uniffi::export]
impl PhotosApp {
    /// Signs in (slow: the password is stretched with Argon2) and opens the vault.
    #[uniffi::constructor]
    pub async fn sign_in(server_url: String, username: String, password: String, data_dir: String) -> Result<Arc<PhotosApp>, ApiError> {
        crate::blocking(move || {
            Self::build(sign_in_session(&server_url, &username, &password, &data_dir)?)
        })
        .await
    }

    /// Creates an account (slow: the password is stretched with Argon2) and opens its empty vault.
    #[uniffi::constructor]
    pub async fn register(server_url: String, username: String, password: String, invite_code: Option<String>, data_dir: String) -> Result<Arc<PhotosApp>, ApiError> {
        crate::blocking(move || {
            Self::build(register_session(&server_url, &username, &password, invite_code.as_deref(), &data_dir)?)
        })
        .await
    }

    /// Gets back into an account with its recovery phrase, sets `new_password` (slow: stretched
    /// with Argon2) and opens the vault. The account's other devices are signed out.
    #[uniffi::constructor]
    pub async fn recover(server_url: String, username: String, phrase: String, new_password: String, data_dir: String) -> Result<Arc<PhotosApp>, ApiError> {
        crate::blocking(move || {
            Self::build(recover_session(&server_url, &username, &phrase, &new_password, &data_dir)?)
        })
        .await
    }

    /// Opens the vault of an account that signed in before, from the vault key and session token it
    /// kept (no password, so no key stretching).
    #[uniffi::constructor]
    pub async fn resume(credentials: Credentials, data_dir: String) -> Result<Arc<PhotosApp>, ApiError> {
        crate::blocking(move || {
            log::debug!("LAUNCHDBG resume start"); // LAUNCHDBG
            let session = resume_session(&credentials, &data_dir)?;
            log::debug!("LAUNCHDBG session resumed"); // LAUNCHDBG
            Self::build(session)
        })
        .await
    }

    /// Opens a mirror with its storage details and the recovery phrase, without an account or the
    /// server: a window as [open_mirror](Self::open_mirror) makes, empty until
    /// `core().show_newest_mirror()`. `core().delete_signed_out()` deletes what it kept.
    #[uniffi::constructor]
    pub async fn open_mirror_with_phrase(destination: crate::MirrorDestinationInfo, phrase: String, data_dir: String) -> Result<Arc<PhotosApp>, ApiError> {
        crate::blocking(move || Self::build_over(VaultCore::open_mirror_with_phrase(&destination, &phrase, &data_dir, AppKind::Photos)?)).await
    }

    /// What both apps share: settings, sync, history, mirrors, links.
    pub fn core(&self) -> Arc<VaultCore> {
        self.core.clone()
    }

    /// A window onto mirror `slot`: the Photos folder as the mirror holds it, read-only, read only
    /// from the mirror, in a store of its own. Empty until `core().show_newest_mirror()`. Slow:
    /// call off the main thread.
    pub async fn open_mirror(self: Arc<Self>, slot: String) -> Result<Arc<PhotosApp>, ApiError> {
        crate::blocking(move || {
            let (browse, vault) = self.core.open_browse(&slot)?;
            Self::build_over(VaultCore::around(vault, AppKind::Photos, Some(browse))?)
        })
        .await
    }

    /// What reading the originals of these photos would cost in a window onto a mirror (nothing
    /// anywhere else).
    pub async fn mirror_cost_of_originals(self: Arc<Self>, keys: Vec<String>) -> MirrorCostInfo {
        crate::blocking(move || {
            let files: Vec<(String, u64)> = self.photos_of(&keys).iter().filter_map(|p| Some((p.hash()?.to_string(), p.size_bytes().unwrap_or(0).max(0) as u64))).collect();
            self.core.mirror_cost_of_files(&files)
        })
        .await
    }

    /// Adds `count` synthetic photos to the library and commits them (slow; for trying the app).
    pub async fn add_sample_photos(self: Arc<Self>, count: u32) -> Result<(), ApiError> {
        crate::blocking(move || {
            use bunkerli_photos::seed::{SeedOptions, seed};
            let newest = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(1_760_000_000_000);
            seed(&self.vault.session, &SeedOptions { count: count as usize, newest_ms: newest, ..Default::default() }).map_err(failed)?;
            self.vault.sync_now().map_err(failed)?;
            Ok(())
        })
        .await
    }

    // --- libraries -------------------------------------------------------------------------

    /// The libraries as the navigation lists them: the others, then Archive and Hidden.
    pub fn libraries(&self) -> Vec<LibraryInfo> {
        let wants_hidden = self.device.value().show_hidden_library;
        self.hub.navigation_order(wants_hidden).iter().map(library_info).collect()
    }

    pub fn current_library(&self) -> LibraryInfo {
        library_info(&self.hub.current_ref())
    }

    /// Reads `Photos/Libraries/` again. True when the list changed.
    pub fn discover_libraries(&self) -> Result<bool, ApiError> {
        self.hub.discover().map_err(failed)
    }

    pub async fn select_library(self: Arc<Self>, id: String) -> Result<LibraryInfo, ApiError> {
        crate::blocking(move || {
            let lib = parse_library(&self, &id).ok_or_else(|| message("no such library"))?;
            self.hub.select(&lib);
            *self.favourites_only.lock().unwrap() = false;
            let d = self.domain();
            d.library.reload().map_err(failed)?;
            self.rewatch();
            Ok(library_info(&lib))
        })
        .await
    }

    /// Makes a new, empty library and switches to it. Returns an error message, or none.
    pub fn create_library(&self, name: String) -> Result<Option<String>, ApiError> {
        let r = self.hub.create(&name).map_err(failed)?;
        if r.is_none() {
            self.rewatch();
        }
        Ok(r)
    }

    // --- reading the timeline ---------------------------------------------------------------

    /// Follows the server's head (a network round trip), then reads the photos unless the library's
    /// watch heard nothing change. True when they changed.
    pub async fn refresh(self: Arc<Self>) -> Result<bool, ApiError> {
        crate::blocking(move || {
            self.vault.sync_now().map_err(failed)?;
            let libraries = self.hub.discover().unwrap_or_else(|e| {
                log::warn!("could not list the libraries: {e}");
                false
            });
            let _ = self.synced.refresh();
            if !libraries && self.domain().library.is_current() {
                return Ok(false);
            }
            self.reload_now()
        })
        .await
    }

    /// Reads the photos from the store, which has this device's changes in it already. No network.
    /// True when the photos changed.
    pub async fn reload(self: Arc<Self>) -> Result<bool, ApiError> {
        crate::blocking(move || {
            self.reload_now()
        })
        .await
    }

    /// Tells `listener` whenever something the current library shows, the list of libraries or a
    /// setting shared between the devices may have changed.
    pub fn watch(&self, listener: Arc<dyn LibraryListener>) {
        *self.listener.lock().unwrap() = Some(listener.clone());
        *self.lists_watch.lock().unwrap() = Some(self.hub.watch_lists(self.synced.clone(), move || listener.changed()));
        self.rewatch();
    }

    /// Tells `listener` whenever `work_progress` changed.
    pub fn watch_work(&self, listener: Arc<dyn LibraryListener>) {
        *self.work_listener.lock().unwrap() = Some(listener);
        self.rewatch();
    }

    /// Shows only the favourites, or everything again. True when the photos shown changed.
    pub fn set_favourites_only(&self, only: bool) -> bool {
        let mut f = self.favourites_only.lock().unwrap();
        let changed = *f != only;
        *f = only;
        changed
    }

    pub fn count(&self) -> u64 {
        self.shown().len() as u64
    }

    pub fn window(&self, start: u64, len: u64) -> Vec<PhotoInfo> {
        let shown = self.shown();
        let slice: Vec<Arc<Photo>> = shown.iter().skip(start as usize).take(len as usize).cloned().collect();
        self.infos(&slice)
    }

    /// The keys of everything shown, in its order: what selecting it all needs.
    pub async fn shown_keys(self: Arc<Self>) -> Vec<String> {
        crate::blocking(move || self.shown().iter().map(|p| p.key()).collect()).await
    }

    /// Which of `keys` the current library no longer has.
    pub async fn missing_keys(self: Arc<Self>, keys: Vec<String>) -> Vec<String> {
        crate::blocking(move || {
            let library = self.domain().library.clone();
            keys.into_iter().filter(|k| library.photo_by_key(k).is_none()).collect()
        })
        .await
    }

    pub async fn selection_facts(self: Arc<Self>, keys: Vec<String>) -> SelectionFacts {
        crate::blocking(move || {
            let photos = self.photos_of(&keys);
            let mut facts = SelectionFacts { count: photos.len() as u64, all_favorite: !photos.is_empty(), first_name: photos.first().map(|p| p.name().to_string()), ..Default::default() };
            for photo in photos {
                let status = photo.original.pending_status.as_deref();
                facts.all_favorite &= photo.favorite;
                facts.any_video |= photo.is_video();
                facts.pending += status.is_some() as u64;
                match status {
                    Some("failed" | "conflicted") => facts.failed += 1,
                    None if photo.record.is_some() => {}
                    _ => facts.uploading += 1,
                }
            }
            facts
        })
        .await
    }

    pub fn photo(&self, index: u64) -> Option<PhotoInfo> {
        let shown = self.shown();
        let p = shown.get(index as usize)?;
        Some(info_of(p, self.stack_size(p)))
    }

    pub fn photo_by_key(&self, key: String) -> Option<PhotoInfo> {
        let p = self.domain().library.photo_by_key(&key)?;
        Some(info_of(&p, self.stack_size(&p)))
    }

    /// The position of the photo `key` in what is shown, if it is there.
    pub fn index_of(&self, key: String) -> Option<u64> {
        self.shown()
            .iter()
            .position(|p| match &p.original.id {
                Some(id) => *id == key,
                None => key.strip_prefix("name:") == Some(p.original.name.as_str()),
            })
            .map(|i| i as u64)
    }

    /// The months of what is shown, newest first, as runs of the list.
    pub fn months(&self) -> Vec<MonthInfo> {
        let view = self.domain().library.view();
        let months = if *self.favourites_only.lock().unwrap() { &view.favorite_months } else { &view.months };
        months.iter().map(|m| MonthInfo { title: m.title.clone(), start: m.start as u64, len: m.len as u64 }).collect()
    }

    /// The header's title for the photos at `top` to `bottom` of the list: the month on screen, or
    /// the range of months, newest first, with " · <library>" when the library isn't the main one.
    pub fn header_title(&self, top: u64, bottom: u64) -> String {
        let months = self.months();
        let title_at = |i: u64| months.iter().find(|m| i >= m.start && i < m.start + m.len).map(|m| m.title.clone());
        let base = match (title_at(top), title_at(bottom.max(top))) {
            (Some(newer), Some(older)) => Some(group_range_title(&newer, &older)),
            (Some(t), None) | (None, Some(t)) => Some(t),
            _ => months.first().map(|m| m.title.clone()),
        };
        let lib = self.hub.current_ref();
        let suffix = if lib == LibraryRef::main() { None } else { Some(lib.name) };
        [base, suffix].into_iter().flatten().collect::<Vec<_>>().join(" · ")
    }

    /// The photos of the stack `key` is in, newest first (just the photo when it is in none).
    /// The starred photos of the current library, newest first (the phone's Favorites screen, which
    /// is not the timeline).
    pub async fn favorite_photos(self: Arc<Self>) -> Vec<PhotoInfo> {
        crate::blocking(move || {
            let favorites = self.domain().library.view().favorites.clone();
            self.infos(&favorites)
        })
        .await
    }

    pub fn stack_members(&self, key: String) -> Vec<PhotoInfo> {
        let Some(p) = self.domain().library.photo_by_key(&key) else { return Vec::new() };
        match self.domain().library.stack_of(&p) {
            Some(members) => self.infos(&members),
            None => vec![info_of(&p, 1)],
        }
    }

    /// What the photo's sidecar says, for the details card (slow the first time: a download).
    pub async fn details(self: Arc<Self>, key: String) -> Result<PhotoDetails, ApiError> {
        crate::blocking(move || {
            let d = self.domain();
            let p = d.library.photo_by_key(&key).ok_or_else(|| message("no such photo"))?;
            let summary = d.sidecars.summary(&p, bunkerli_core::network::Priority::High);
            Ok(details_of(&p, summary))
        })
        .await
    }

    /// The name a photo came with (its sidecar's), else its file's name. A download the first time,
    /// at low priority: for lists that show names (Duplicates).
    pub fn shown_name(&self, key: String) -> Option<String> {
        let d = self.domain();
        let p = d.library.photo_by_key(&key)?;
        Some(d.sidecars.shown_name(&p, bunkerli_core::network::Priority::Low))
    }

    // --- edits (blocking) --------------------------------------------------------------------

    /// Makes the photos favourites, or not. Shown at once; sent to the server in the background.
    /// Returns how many changed.
    pub async fn set_favorite(self: Arc<Self>, keys: Vec<String>, on: bool) -> Result<u64, ApiError> {
        crate::blocking(move || {
            let photos = self.photos_of(&keys);
            Ok(self.domain().editor.set_favorite(&photos, on).map_err(failed)? as u64)
        })
        .await
    }

    /// Records what the viewer found in the photo's original: whether it is HDR. Once per photo.
    pub fn set_hdr(&self, key: String, hdr: bool) -> Result<(), ApiError> {
        let d = self.domain();
        let p = d.library.photo_by_key(&key).ok_or_else(|| message("no such photo"))?;
        d.editor.set_hdr(&p, hdr).map_err(failed)
    }

    pub async fn rotate(self: Arc<Self>, keys: Vec<String>, turns: i64) -> Result<u64, ApiError> {
        crate::blocking(move || {
            let photos = self.photos_of(&keys);
            Ok(self.domain().editor.rotate(&photos, turns).map_err(failed)? as u64)
        })
        .await
    }

    /// Deletes the photos (earlier versions stay in History). Returns a token for
    /// `VaultCore::undo_change`, none when one of them was still uploading.
    pub async fn delete_photos(self: Arc<Self>, keys: Vec<String>) -> Result<Option<String>, ApiError> {
        crate::blocking(move || {
            let photos = self.photos_of(&keys);
            self.domain().editor.delete_photos(&photos).map_err(failed)
        })
        .await
    }

    /// Makes the photos one stack shown by `cover`. Returns how many are in the stack (0: none made).
    pub async fn stack_photos(self: Arc<Self>, keys: Vec<String>, cover: String) -> Result<u64, ApiError> {
        crate::blocking(move || {
            let d = self.domain();
            let photos = self.photos_of(&keys);
            let cover = d.library.photo_by_key(&cover).ok_or_else(|| message("no such photo"))?;
            Ok(d.editor.stack_photos(&photos, &cover).map_err(failed)? as u64)
        })
        .await
    }

    pub async fn set_stack_cover(self: Arc<Self>, key: String) -> Result<u64, ApiError> {
        crate::blocking(move || {
            let d = self.domain();
            let p = d.library.photo_by_key(&key).ok_or_else(|| message("no such photo"))?;
            Ok(d.editor.set_stack_cover(&p).map_err(failed)? as u64)
        })
        .await
    }

    pub async fn unstack(self: Arc<Self>, key: String) -> Result<u64, ApiError> {
        crate::blocking(move || {
            let d = self.domain();
            let p = d.library.photo_by_key(&key).ok_or_else(|| message("no such photo"))?;
            Ok(d.editor.unstack_photos(&p).map_err(failed)? as u64)
        })
        .await
    }

    /// Moves the photos into another library.
    pub async fn move_to_library(self: Arc<Self>, keys: Vec<String>, target: String) -> Result<MovedPhotos, ApiError> {
        crate::blocking(move || {
            let target = parse_library(&self, &target).ok_or_else(|| message("no such library"))?;
            let photos = self.photos_of(&keys);
            let (keys, undo) = self.domain().editor.move_to_library(&photos, &target, vec![], &BTreeSet::new()).map_err(failed)?;
            Ok(MovedPhotos { keys, undo })
        })
        .await
    }

    // --- albums ---------------------------------------------------------------------------------

    pub fn albums(&self) -> Vec<AlbumInfo> {
        self.domain().library.view().albums.iter().map(|a| AlbumInfo { name: a.name.clone(), count: a.count }).collect()
    }

    pub fn album_exists(&self, name: String) -> bool {
        self.domain().albums.album_exists(&name)
    }

    pub async fn create_album(self: Arc<Self>, name: String) -> Result<(), ApiError> {
        crate::blocking(move || {
            self.domain().albums.create_album(&name).map_err(failed)
        })
        .await
    }

    pub async fn rename_album(self: Arc<Self>, name: String, new_name: String) -> Result<(), ApiError> {
        crate::blocking(move || {
            self.domain().albums.rename_album(&name, &new_name).map_err(failed)
        })
        .await
    }

    pub async fn delete_album(self: Arc<Self>, name: String) -> Result<(), ApiError> {
        crate::blocking(move || {
            self.domain().albums.delete_album(&name).map_err(failed)
        })
        .await
    }

    pub async fn move_albums_to_library(self: Arc<Self>, names: Vec<String>, target: String) -> Result<(), ApiError> {
        crate::blocking(move || {
            let target = parse_library(&self, &target).ok_or_else(|| message("no such library"))?;
            self.domain().albums.move_albums_to_library(&names, &target).map_err(failed)
        })
        .await
    }

    pub async fn add_to_album(self: Arc<Self>, album: String, keys: Vec<String>) -> Result<u64, ApiError> {
        crate::blocking(move || {
            let photos = self.photos_of(&keys);
            Ok(self.domain().albums.add_to_album(&album, &photos).map_err(failed)? as u64)
        })
        .await
    }

    /// Takes the photos out of the album. Returns a token for `VaultCore::undo_change`.
    pub async fn remove_from_album(self: Arc<Self>, album: String, keys: Vec<String>) -> Result<Option<String>, ApiError> {
        crate::blocking(move || {
            let photos = self.photos_of(&keys);
            self.domain().albums.remove_from_album(&album, &photos).map_err(failed)
        })
        .await
    }

    /// How the album list is sorted: shared by every device and library.
    pub fn album_sort(&self) -> AlbumSortInfo {
        let o = self.synced.settings.value().album_order.map(|s| s.value).unwrap_or(AlbumOrder::INITIAL);
        let sort = match o.sort {
            AlbumSort::LatestPhoto => "latestPhoto",
            AlbumSort::Name => "name",
            AlbumSort::Count => "count",
        };
        AlbumSortInfo { sort: sort.into(), ascending: o.ascending }
    }

    pub async fn set_album_sort(self: Arc<Self>, sort: String, ascending: bool) -> Result<(), ApiError> {
        crate::blocking(move || {
            let sort = match sort.as_str() {
                "name" => AlbumSort::Name,
                "count" => AlbumSort::Count,
                _ => AlbumSort::LatestPhoto,
            };
            self.synced.update(|s, stamp| bunkerli_app::synced_settings::SyncedVaultSettings { album_order: Some(stamp.of(AlbumOrder { sort, ascending })), ..s.clone() }).map_err(failed)
        })
        .await
    }

    /// Whether albums are "tiles" or a "list" (this device only).
    pub fn album_layout(&self) -> String {
        match self.local.value().album_layout {
            AlbumLayout::Tiles => "tiles".into(),
            AlbumLayout::List => "list".into(),
        }
    }

    pub fn set_album_layout(&self, layout: String) {
        let layout = if layout == "list" { AlbumLayout::List } else { AlbumLayout::Tiles };
        let _ = self.local.update(|s| LocalVaultSettings { album_layout: layout, ..s.clone() });
    }

    /// Whether the timeline is in month groups, each under its date (this device only).
    pub fn group_by_date(&self) -> bool {
        self.local.value().group_by_date
    }

    pub fn set_group_by_date(&self, grouped: bool) {
        let _ = self.local.update(|s| LocalVaultSettings { group_by_date: grouped, ..s.clone() });
    }

    /// The photos of an album in the order the album asks for.
    pub async fn album_photos(self: Arc<Self>, album: String) -> Result<Vec<PhotoInfo>, ApiError> {
        crate::blocking(move || {
            let d = self.domain();
            let order = d.albums.album_photo_order(&album);
            let photos = d.library.photos_in_album(&album).map_err(failed)?;
            let shown = if order.sort == AlbumPhotoSort::Name { shown_names(&d.sidecars, &photos) } else { HashMap::new() };
            let sorted: Vec<Arc<Photo>> = sort_album_photos(&photos, order.sort, order.ascending, &shown).into_iter().map(Arc::new).collect();
            d.library.remember_photos(&sorted);
            Ok(sorted.iter().map(|p| info_of(p, 1)).collect())
        })
        .await
    }

    /// What an album tile shows: how many photos and the four newest.
    pub async fn album_preview(self: Arc<Self>, album: String) -> Result<AlbumPreviewInfo, ApiError> {
        crate::blocking(move || {
            let d = self.domain();
            let items = futures_block(d.library.app.listing_for(&d.library.lib.album_path(&album)))?;
            let preview = preview_album(&items, &d.library.view().records);
            d.library.remember_photos(&preview.covers.iter().cloned().map(Arc::new).collect::<Vec<_>>());
            Ok(AlbumPreviewInfo { count: preview.count as u64, newest_wall_ms: preview.newest(), covers: preview.covers.iter().map(|p| info_of(p, 1)).collect() })
        })
        .await
    }

    pub fn album_photo_order(&self, album: String) -> AlbumOrderInfo {
        let o = self.domain().albums.album_photo_order(&album);
        AlbumOrderInfo { by: o.sort.name().to_string(), ascending: o.ascending }
    }

    pub async fn set_album_photo_order(self: Arc<Self>, album: String, by: String, ascending: bool) -> Result<(), ApiError> {
        crate::blocking(move || {
            let sort = if by == "name" { AlbumPhotoSort::Name } else { AlbumPhotoSort::Taken };
            self.domain().albums.set_album_photo_order(&album, AlbumPhotoOrder { sort, ascending }).map_err(failed)
        })
        .await
    }

    // --- importing -----------------------------------------------------------------------------

    /// Adds files (and, for folders, everything under them) to the current library as one version.
    /// Folders are searched all the way down, dot-files skipped. Blocks until the files are read.
    pub async fn import_paths(self: Arc<Self>, paths: Vec<String>) -> Result<ImportOutcomeInfo, ApiError> {
        crate::blocking(move || {
            let mut sources = Vec::new();
            fn collect(path: &std::path::Path, out: &mut Vec<ImportSource>) {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if name.starts_with('.') {
                    return;
                }
                if path.is_dir() {
                    if let Ok(entries) = std::fs::read_dir(path) {
                        let mut list: Vec<_> = entries.flatten().map(|e| e.path()).collect();
                        list.sort();
                        for p in list {
                            collect(&p, out);
                        }
                    }
                } else {
                    out.push(ImportSource { name, path: path.to_string_lossy().into_owned() });
                }
            }
            for p in &paths {
                collect(std::path::Path::new(p), &mut sources);
            }
            let d = self.domain();
            let media = sources.iter().filter(|s| bunkerli_photos::is_media_file(&s.name)).count();
            let dropped = self.imports.enable_dropped(&self.vault);
            if media > bunkerli_photos::imports::dropped::THRESHOLD && !dropped.controller.is_running() {
                dropped.begin(d.library.clone(), d.library.lib.nav_label(), sources);
                return Ok(ImportOutcomeInfo { added: 0, already_there: 0, not_photos: 0, failed: Vec::new(), conflicts: Vec::new(), import_started: true });
            }
            let outcome = d.importer.import_photos(&sources, &|| false).map_err(failed)?;
            Ok(ImportOutcomeInfo {
                added: outcome.added as u64,
                already_there: outcome.already_there as u64,
                not_photos: outcome.not_photos as u64,
                failed: outcome.failed,
                conflicts: outcome.conflicts,
                import_started: false,
            })
        })
        .await
    }

    /// How far the work the library is doing has got (adding photos, reading details).
    pub fn work_progress(&self) -> Option<WorkProgress> {
        let l = self.domain().library.clone();
        l.import_progress().map(|p| WorkProgress { done: p.done as u64, total: p.total as u64, label: l.progress_label() })
    }

    // --- scrolling and tiles --------------------------------------------------------------------

    /// Lays the timeline out `columns` across in rows `cell` apart and says where everything is.
    /// Grouped by date, each month starts a new row under a header `header` high.
    pub fn set_layout(&self, columns: u32, cell: f64, header: f64) -> GridLayout {
        let columns = columns.max(1) as usize;
        let months = if self.group_by_date() { self.months() } else { Vec::new() };
        let geometry = if months.is_empty() { Geometry::flat(columns, cell) } else { Geometry::banded(columns, cell, header, months.iter().map(|m| (m.start as usize, m.len as usize))) };
        let layout = GridLayout {
            height: geometry.height(self.shown().len()),
            sections: months.into_iter().zip(&geometry.bands).map(|(m, band)| GridSection { title: m.title, start: m.start, len: m.len, top: band.top }).collect(),
        };
        self.planner.lock().unwrap().set_geometry(geometry);
        layout
    }

    /// The dates beside the scrollbar of the grouped timeline as it was last laid out, scrolled in
    /// a viewport `viewport` high, for a knob `knob` long on a track `track` long, labels at least
    /// `gap` apart; each at the middle of the knob as it is when its month reaches the top.
    pub fn scrub_marks(&self, viewport: f64, track: f64, knob: f64, gap: f64) -> Vec<ScrubMark> {
        let months = self.months();
        let planner = self.planner.lock().unwrap();
        let bands = &planner.geometry.bands;
        if bands.len() != months.len() {
            return Vec::new();
        }
        let groups: Vec<(&str, f64)> = months.iter().zip(bands).map(|(m, b)| (m.title.as_str(), b.top)).collect();
        let height = planner.geometry.height(0);
        bunkerli_app::grid::scrub_marks(&groups, height, viewport, track, knob, gap).into_iter().map(|(label, at)| ScrubMark { label, at }).collect()
    }

    /// The grid scrolled to `pixels` (content offset) by `delta`, in a viewport `viewport` high.
    pub fn scroll(&self, pixels: f64, viewport: f64, delta: f64, now_micros: i64) -> ScrollUpdate {
        let count = self.shown().len();
        let (fast_changed, mut preload) = self.planner.lock().unwrap().on_scroll(pixels, viewport, delta, now_micros, count);
        if self.vault.read_only {
            preload.clear();
        }
        ScrollUpdate { fast_changed, fast: self.is_fast(), preload: preload.into_iter().map(|i| i as u64).collect() }
    }

    /// The scroll ended or paused. True when it had been fast.
    pub fn scroll_ended(&self) -> bool {
        self.planner.lock().unwrap().stop()
    }

    pub fn is_fast(&self) -> bool {
        self.planner.lock().unwrap().forecast.is_fast()
    }

    /// The thumbnail of tile `index` if it is already on this device.
    pub fn cached_thumbnail(&self, index: u64) -> Option<String> {
        let shown = self.shown();
        self.domain().media.cached_thumbnail(shown.get(index as usize)?)
    }

    /// Asks for tile `index`'s thumbnail. While the grid is scrolled fast nothing is fetched, only
    /// what is on the device is delivered; the sink hears `deferred` and the tile asks again when
    /// the scroll stops. `high` for a tile on screen (`_isVisible`): it skips the queue and goes out
    /// as foreground traffic; a tile off screen goes as medium traffic, one row at a time on each
    /// side of the viewport, nearest row first (`RowGate`).
    pub fn request_thumbnail(&self, index: u64, high: bool, sink: Arc<dyn TileSink>) -> Arc<TileTicket> {
        let shown = self.shown();
        let Some(photo) = shown.get(index as usize).cloned() else { return Arc::new(TileTicket { cancel: None }) };
        let planner = self.planner.clone();
        let place: PlaceFn = Arc::new(move || planner.lock().unwrap().place(index as usize));
        self.request_tile(photo, TileWait::Rows(place), sink, false, high)
    }

    /// The thumbnail of the photo `key` (an album's tile, a stack strip's), outside the grid's order.
    pub fn request_thumbnail_for_key(&self, key: String, sink: Arc<dyn TileSink>) -> Arc<TileTicket> {
        let Some(photo) = self.domain().library.photo_by_key(&key) else { return Arc::new(TileTicket { cancel: None }) };
        self.request_tile(photo, TileWait::Ranked(Arc::new(|| 1e6)), sink, true, true)
    }

    /// The thumbnail of an album's cover photo, which is a copy with an id of its own: found by
    /// the album it is in.
    /// The thumbnail of a photo outside the timeline (an album's cover, an album's photo): what
    /// the timeline has already fetched is reused, and what is fetched goes to a separate folder
    /// (`tileImage(browse: true)`). Never lists anything: the photo is found by its key.
    pub fn request_browse_thumbnail(&self, key: String, high: bool, sink: Arc<dyn TileSink>) -> Arc<TileTicket> {
        self.request_browse(key, high, TileWait::Ranked(Arc::new(|| 1e6)), None, sink)
    }

    /// `request_browse_thumbnail` for a tile of a grid that is told how it is scrolled through
    /// `focus`: while that is fast nothing is fetched, only what is on the device is delivered, and
    /// the sink hears `deferred`.
    pub fn request_browse_thumbnail_in(&self, key: String, high: bool, focus: Arc<ScrollFocus>, sink: Arc<dyn TileSink>) -> Arc<TileTicket> {
        let forecast = focus.forecast.clone();
        let fast: FastCheck = Arc::new(move || forecast.lock().unwrap().is_fast());
        self.request_browse(key, high, TileWait::Ranked(Arc::new(|| 1e6)), Some(fast), sink)
    }

    /// `request_browse_thumbnail` for a tile of a grid outside the timeline (an album's, a trip's,
    /// a person's). Off screen it waits its row's turn: one row at a time on each side of the
    /// viewport, by where it is (`top` and `height` in the grid's content; `left` is not needed, a
    /// row goes together) and where `focus` says the grid is scrolled now.
    pub fn request_grid_thumbnail(&self, key: String, high: bool, focus: Arc<ScrollFocus>, top: f64, left: f64, height: f64, sink: Arc<dyn TileSink>) -> Arc<TileTicket> {
        let _ = left;
        let forecast = focus.forecast.clone();
        let place: PlaceFn = Arc::new(move || {
            let (pixels, viewport) = *focus.at.lock().unwrap();
            bunkerli_app::grid::scroll_place(top, height, pixels, viewport)
        });
        let fast: FastCheck = Arc::new(move || forecast.lock().unwrap().is_fast());
        self.request_browse(key, high, TileWait::Rows(place), Some(fast), sink)
    }

    /// The original of the photo `key`, downloaded to the cache (slow: call off the main thread).
    pub async fn original(self: Arc<Self>, key: String) -> Result<String, ApiError> {
        crate::blocking(move || {
            let d = self.domain();
            let p = d.library.photo_by_key(&key).ok_or_else(|| message("no such photo"))?;
            Ok(futures_block(d.media.original_to_show(&p))?.to_string_lossy().into_owned())
        })
        .await
    }

    /// The original of `key` as a file named as the photo came with (its sidecar's name), for the
    /// share sheet: a link to the cached copy in a folder of its own, so photos that share a name
    /// never collide. Folders from shares over an hour old are removed. Slow: call off the main thread.
    pub async fn original_to_share(self: Arc<Self>, key: String) -> Result<String, ApiError> {
        crate::blocking(move || {
            let d = self.domain();
            let p = d.library.photo_by_key(&key).ok_or_else(|| message("no such photo"))?;
            let cached = futures_block(d.media.original_to_show(&p))?;
            let name = d.sidecars.shown_name(&p, bunkerli_core::network::Priority::High).replace('/', "_");
            let root = d.library.app.session.dir.join("share");
            if let Ok(entries) = std::fs::read_dir(&root) {
                for entry in entries.flatten() {
                    let old = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age.as_secs() > 3600);
                    if old {
                        let _ = std::fs::remove_dir_all(entry.path());
                    }
                }
            }
            let dir = root.join(bunkerli_core::vault::random_id());
            std::fs::create_dir_all(&dir).map_err(|e| message(&e.to_string()))?;
            let target = dir.join(&name);
            if std::fs::hard_link(&cached, &target).is_err() {
                std::fs::copy(&cached, &target).map_err(|e| message(&e.to_string()))?;
            }
            Ok(target.to_string_lossy().into_owned())
        })
        .await
    }

    /// The motion clip of the live photo `key`, downloaded to the cache, or none when it has none
    /// or it is not on the server yet (slow: call off the main thread).
    pub async fn live_clip(self: Arc<Self>, key: String) -> Result<Option<String>, ApiError> {
        crate::blocking(move || {
            let d = self.domain();
            let p = d.library.photo_by_key(&key).ok_or_else(|| message("no such photo"))?;
            let path = futures_block(d.media.live_clip_file(&p))?;
            Ok(path.map(|p| p.to_string_lossy().into_owned()))
        })
        .await
    }

    /// Where the viewer plays the video `key` from: the file if this device has it whole, otherwise
    /// a local address that answers as its chunks arrive, once the first chunk and the index are
    /// here. If the chunks can't be read the whole file is downloaded instead. Fails when it has
    /// not finished uploading. Slow: call off the main thread.
    pub async fn video_source(self: Arc<Self>, key: String) -> Result<ClipSourceInfo, ApiError> {
        crate::blocking(move || {
            let d = self.domain();
            let p = d.library.photo_by_key(&key).ok_or_else(|| message("no such photo"))?;
            let source = match d.media.video_source(&p) {
                Ok(source) => source,
                Err(e @ (bunkerli_crypto::Error::NotUploaded(_) | bunkerli_crypto::Error::Withheld)) => return Err(failed(e)),
                Err(e) => {
                    log::debug!("video {key}: streaming failed, downloading it whole: {e}");
                    ClipSource::File(d.media.original_file(&p).map_err(failed)?.to_string_lossy().into_owned())
                }
            };
            Ok(match source {
                ClipSource::File(location) => ClipSourceInfo { location, is_url: false },
                ClipSource::Url(location) => ClipSourceInfo { location, is_url: true },
            })
        })
        .await
    }

    /// Starts fetching the start and the index of the video `key` (then the rest) in the
    /// background, so Play has something to start on; [stop_video](Self::stop_video) stops it.
    pub fn prefetch_video(&self, key: String) {
        let d = self.domain();
        let Some(p) = d.library.photo_by_key(&key) else { return };
        let media = d.media.clone();
        std::thread::spawn(move || media.prefetch_video(&p));
    }

    /// Stops the fetching of the video `key` for a page that has been left.
    pub fn stop_video(&self, key: String) {
        let d = self.domain();
        if let Some(p) = d.library.photo_by_key(&key) {
            d.media.stop_video(&p);
        }
    }

    /// Asks for the original of the photo `key` for the viewer: at most two downloads at once, and a
    /// page that is left behind cancels its request. A neighbour (`high` false) does not begin until
    /// every hold is released. The sink hears `started`, then `loaded` or `failed`.
    pub fn request_original(&self, key: String, high: bool, sink: Arc<dyn OriginalSink>) -> Arc<TileTicket> {
        let d = self.domain();
        let Some(photo) = d.library.photo_by_key(&key) else {
            log::warn!("original {key}: no such photo");
            sink.failed("no such photo".into());
            return Arc::new(TileTicket { cancel: None });
        };
        let cancel = Arc::new(Op::default());
        let (media, token) = (d.media.clone(), cancel.clone());
        let started = sink.clone();
        bunkerli_core::blobs::runtime().spawn(async move {
            let on_start: Arc<dyn Fn() + Send + Sync> = Arc::new(move || started.started());
            let priority = if high { LoadPriority::High } else { LoadPriority::Low };
            match media.viewer_original(&photo, token.clone(), priority, Some(on_start)).await {
                Ok(path) => sink.loaded(path.to_string_lossy().into_owned()),
                Err(bunkerli_crypto::Error::Cancelled) => sink.failed("cancelled".into()),
                Err(bunkerli_crypto::Error::Withheld) => sink.withheld(),
                Err(e) => {
                    log::warn!("original {key}: {e}");
                    sink.failed(e.to_string())
                }
            }
        });
        Arc::new(TileTicket { cancel: Some(cancel) })
    }

    /// Moves the viewer download for `key` to high priority (its page is on screen) or low (left).
    pub fn set_original_priority(&self, key: String, high: bool) {
        let d = self.domain();
        if let Some(p) = d.library.photo_by_key(&key) {
            d.media.set_original_priority(&p, if high { bunkerli_core::network::Priority::High } else { bunkerli_core::network::Priority::Low });
        }
    }

    /// How much of the original of `key` the viewer's download has fetched, 0 to 1.
    pub fn original_progress(&self, key: String) -> Option<f64> {
        let d = self.domain();
        d.library.photo_by_key(&key).and_then(|p| d.media.original_progress(&p))
    }

    /// Keeps the viewer's neighbouring pages from starting a download until released.
    pub fn hold_neighbours(&self) -> Arc<NeighbourHold> {
        let release = self.domain().media.hold_neighbours();
        Arc::new(NeighbourHold { release: Mutex::new(Some(Box::new(release))) })
    }

    /// Whether the original of `key` is on this device already.
    pub fn has_original_locally(&self, key: String) -> bool {
        let d = self.domain();
        d.library.photo_by_key(&key).is_some_and(|p| d.media.has_original_locally(&p))
    }

    // --- settings --------------------------------------------------------------------------------

    /// A grid's zoom step, -2 (smallest tiles, most per row) to 2 (largest).
    pub fn grid_zoom(&self, grid: GridKind) -> i32 {
        let s = self.local.value();
        (match grid {
            GridKind::Timeline => s.grid_zoom,
            GridKind::Trips => s.trips_zoom,
            GridKind::People => s.people_zoom,
            GridKind::Albums => s.albums_zoom,
        }) as i32
    }

    pub fn set_grid_zoom(&self, grid: GridKind, zoom: i32) {
        let zoom = bunkerli_app::settings::clamp_zoom(zoom as i64);
        let _ = self.local.update(|s| match grid {
            GridKind::Timeline => LocalVaultSettings { grid_zoom: zoom, ..s.clone() },
            GridKind::Trips => LocalVaultSettings { trips_zoom: zoom, ..s.clone() },
            GridKind::People => LocalVaultSettings { people_zoom: zoom, ..s.clone() },
            GridKind::Albums => LocalVaultSettings { albums_zoom: zoom, ..s.clone() },
        });
    }

    /// Columns of a grid with `base` columns at zoom 0, at `zoom` (trips, people and albums).
    pub fn zoom_columns(&self, base: u32, zoom: i32) -> u32 {
        bunkerli_app::settings::zoom_columns(base as i64, zoom as i64) as u32
    }

    /// Photos per row for a grid `width` points wide at `zoom`.
    pub fn grid_columns(&self, width: f64, zoom: i32) -> u32 {
        bunkerli_app::settings::grid_columns(width, zoom as i64) as u32
    }

    /// How many photos and videos the vault's main library holds.
    pub fn item_count(&self) -> u64 {
        self.hub.main().library.view().photos.len() as u64
    }

    /// Makes a thumbnail for every photo and video that has none. Returns how many were queued.
    pub fn regenerate_missing_thumbnails(&self) -> Result<u64, ApiError> {
        let d = self.domain();
        Ok(d.importer.regenerate_missing_thumbnails(&d.media, &|| false).map_err(failed)? as u64)
    }

    pub fn tile_cache_dir(&self) -> String {
        self.cache_dir.to_string_lossy().into_owned()
    }
}

impl PhotosApp {
    fn rewatch(&self) {
        if let Some(listener) = self.work_listener.lock().unwrap().clone() {
            *self.work_watch.lock().unwrap() = Some(self.domain().library.listen(move || listener.changed()));
        }
        let Some(listener) = self.listener.lock().unwrap().clone() else { return };
        let d = self.domain();
        let shown = listener.clone();
        *self.watching.lock().unwrap() = Some(d.library.watch(move || listener.changed()));
        let library = d.library.clone();
        *self.overlay_watch.lock().unwrap() = library.overlay().map(|o| {
            o.listen(Arc::new(move || {
                if library.reload_overlay().unwrap_or(false) {
                    shown.changed();
                }
            }))
        });
    }

    /// A photo the device has but the vault does not yet: its thumbnail comes from the device.
    fn device_tile(&self, photo: &Photo, sink: &Arc<dyn TileSink>) -> Option<Arc<TileTicket>> {
        let asset = self.backup.overlay.asset_id(&photo.key())?;
        let host = self.backup.library.get()?;
        let _ = std::fs::create_dir_all(&self.cache_dir);
        let path = self.cache_dir.join(format!("device-{}.jpg", photo.key()));
        let (sink, cancel) = (sink.clone(), Arc::new(Op::default()));
        let token = cancel.clone();
        bunkerli_core::blobs::runtime().spawn(async move {
            let (id, destination) = (asset.clone(), path.to_string_lossy().into_owned());
            let done = path.exists() || bunkerli_core::blobs::runtime().spawn_blocking(move || host.thumbnail(&id, &destination)).await.unwrap_or(false);
            log::debug!("device tile {asset}: {}", if done { "drawn" } else { "missing" });
            if token.check().is_err() {
                return;
            }
            if done {
                sink.loaded(format!("device:{asset}"), path.to_string_lossy().into_owned());
            } else {
                sink.failed(String::new(), "this photo has no thumbnail yet".into());
            }
        });
        Some(Arc::new(TileTicket { cancel: Some(cancel) }))
    }

    /// A deleted photo's thumbnail, by its content hash, fetched like History's.
    fn deleted_tile(&self, hash: String, sink: Arc<dyn TileSink>) -> Arc<TileTicket> {
        let cancel = Arc::new(Op::default());
        let s = &self.vault.session;
        let store = bunkerli_app::loader::ThumbnailStore::new(s.engine(), s.dir.join("version_thumbs"));
        let token = cancel.clone();
        bunkerli_core::blobs::runtime().spawn_blocking(move || match store.fetch(&hash, &token) {
            Ok(path) => sink.loaded(hash, path.to_string_lossy().into_owned()),
            Err(e) => {
                if token.check().is_ok() {
                    sink.failed(hash, e.to_string());
                }
            }
        });
        Arc::new(TileTicket { cancel: Some(cancel) })
    }

    fn request_browse(&self, key: String, high: bool, wait: TileWait, fast: Option<FastCheck>, sink: Arc<dyn TileSink>) -> Arc<TileTicket> {
        let Some(photo) = self.domain().library.photo_by_key(&key) else {
            if let Some(hash) = self.deleted_thumbs.lock().unwrap().get(&key).cloned() {
                return self.deleted_tile(hash, sink);
            }
            log::warn!("thumbnail {key}: this photo is not known");
            sink.failed(String::new(), "this photo is not known".into());
            return Arc::new(TileTicket { cancel: None });
        };
        if let Some(ticket) = self.device_tile(&photo, &sink) {
            return ticket;
        }
        let d = self.domain();
        let hash = photo.thumb.as_ref().and_then(|t| t.hash.clone()).unwrap_or_default();
        if hash.is_empty() {
            sink.failed(String::new(), "this photo has no thumbnail yet".into());
            return Arc::new(TileTicket { cancel: None });
        }
        let cancel = Arc::new(Op::default());
        let (media, token) = (d.media.clone(), cancel.clone());
        bunkerli_core::blobs::runtime().spawn(async move {
            let priority = if high { LoadPriority::High } else { LoadPriority::Low };
            match media.tile_image(photo, priority, Some(wait), Some(token.clone()), fast, true).await {
                TileOutcome::Image(image) => sink.loaded(hash, image.path),
                TileOutcome::Deferred => sink.deferred(),
                TileOutcome::Withheld => sink.failed(hash, "in the Hidden library".into()),
                TileOutcome::Missing => {
                    if token.check().is_ok() {
                        log::warn!("thumbnail {hash}: could not be fetched");
                        sink.failed(hash, "the thumbnail could not be fetched".into());
                    }
                }
            }
        });
        Arc::new(TileTicket { cancel: Some(cancel) })
    }

    fn request_tile(&self, photo: Arc<Photo>, wait: TileWait, sink: Arc<dyn TileSink>, browse_order: bool, high: bool) -> Arc<TileTicket> {
        if let Some(ticket) = self.device_tile(&photo, &sink) {
            return ticket;
        }
        let d = self.domain();
        let hash = photo.thumb.as_ref().and_then(|t| t.hash.clone()).unwrap_or_default();
        if hash.is_empty() {
            sink.failed(String::new(), "this photo has no thumbnail yet".into());
            return Arc::new(TileTicket { cancel: None });
        }
        let cancel = Arc::new(Op::default());
        let (media, token) = (d.media.clone(), cancel.clone());
        let planner = self.planner.clone();
        let d_fast: FastCheck = Arc::new(move || planner.lock().unwrap().forecast.is_fast());
        let priority = if high { LoadPriority::High } else { LoadPriority::Low };
        bunkerli_core::blobs::runtime().spawn(async move {
            match media.tile_image(photo, priority, Some(wait), Some(token.clone()), (!browse_order).then(|| d_fast.clone()), false).await {
                TileOutcome::Image(image) => sink.loaded(hash, image.path),
                TileOutcome::Deferred => sink.deferred(),
                TileOutcome::Withheld => sink.failed(hash, "in the Hidden library".into()),
                TileOutcome::Missing => {
                    if token.check().is_ok() {
                        log::warn!("thumbnail {hash}: could not be fetched");
                        sink.failed(hash, "the thumbnail could not be fetched".into());
                    }
                }
            }
        });
        Arc::new(TileTicket { cancel: Some(cancel) })
    }
}

fn futures_block<T>(f: impl std::future::Future<Output = bunkerli_crypto::Result<T>>) -> Result<T, ApiError> {
    bunkerli_core::blobs::runtime().block_on(f).map_err(failed)
}

/// One value of a photo detail two devices set apart.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct PhotoConflictValueInfo {
    /// What to pass back to keep it.
    pub value: String,
    /// Words for it where there are any (a description, tags, a rating, a rotation).
    pub label: Option<String>,
    /// For a location: where, in degrees.
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    /// For a version of a file: its size.
    pub size: Option<u64>,
    /// When it was set or saved, Unix ms.
    pub at: Option<i64>,
    pub shown: bool,
}

/// One detail of a photo with unresolved values: `loc`, `stack`, `description`, `rating`,
/// `tags`, `rotation`, `image` or `sidecar`; the shown value first, then the others newest first.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct PhotoConflictDetailInfo {
    pub field: String,
    pub values: Vec<PhotoConflictValueInfo>,
}

/// A photo two devices changed apart: where it is, when it was taken, and every detail that
/// clashed.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct PhotoConflictInfo {
    pub library: Vec<String>,
    pub id: String,
    pub captured_ms: Option<i64>,
    pub name: Option<String>,
    pub details: Vec<PhotoConflictDetailInfo>,
}

impl From<bunkerli_photos::photo_conflicts::PhotoConflictView> for PhotoConflictInfo {
    fn from(c: bunkerli_photos::photo_conflicts::PhotoConflictView) -> PhotoConflictInfo {
        let details = c
            .details
            .into_iter()
            .map(|d| PhotoConflictDetailInfo {
                field: d.field,
                values: d
                    .values
                    .into_iter()
                    .map(|v| PhotoConflictValueInfo { value: v.value, label: v.label, latitude: v.latitude, longitude: v.longitude, size: v.size, at: v.at, shown: v.shown })
                    .collect(),
            })
            .collect();
        PhotoConflictInfo { library: c.library, id: c.id, captured_ms: c.captured_ms, name: c.name, details }
    }
}

#[uniffi::export]
impl PhotosApp {
    /// Every photo two devices changed apart that still has unresolved values. May read sidecars.
    pub async fn photo_conflicts(self: Arc<Self>) -> Result<Vec<PhotoConflictInfo>, ApiError> {
        crate::blocking(move || {
            Ok(bunkerli_photos::photo_conflicts::photo_conflict_views(&self.vault).map_err(ApiError::from)?.into_iter().map(PhotoConflictInfo::from).collect())
        })
        .await
    }

    /// Calls `listener` whenever [Self::photo_conflicts] may have changed.
    pub fn watch_photo_conflicts(&self, listener: Arc<dyn LibraryListener>) {
        *self.conflicts_watch.lock().unwrap() = Some(bunkerli_photos::photo_conflicts::watch_photo_conflicts(&self.vault.store, move || listener.changed()));
    }

    pub fn unwatch_photo_conflicts(&self) {
        self.conflicts_watch.lock().unwrap().take();
    }

    /// Keeps `value` (one of the listed values, as given) for detail `field` of photo `id` in
    /// `library`. `seen` is the detail's values as shown; if it has others now, nothing is done
    /// and the call fails.
    pub async fn resolve_photo_conflict(self: Arc<Self>, library: Vec<String>, id: String, field: String, value: String, seen: Vec<String>) -> Result<(), ApiError> {
        crate::blocking(move || {
            bunkerli_photos::photo_conflicts::resolve(&self.vault, &library, &id, &field, &value, &seen).map_err(ApiError::from)
        })
        .await
    }
}
