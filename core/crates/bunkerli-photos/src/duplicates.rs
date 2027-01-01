//! Finding duplicates among a library's photos (`duplicate_finder.dart`, `dupe_record.dart`):
//! hashes the thumbnail of every photo with no record in the duplicates index and writes the
//! hashes there (so any device does it once), measures the originals of photos in a group,
//! compares the thumbnails of photos whose hashes are close, and groups. When it runs is the
//! scheduler's say; this holds one library's state for the screens and does the work of a pass.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fancy_regex::Regex;
use bunkerli_core::phash;
use bunkerli_core::vault::random_id;
use bunkerli_store::Subscription;
use serde_json::{Value, json};

use super::file_header::{FileHeader, HEADER_VERSION, PhotoFormat, SoftwareKind, read_header, software_kind};
use super::image_compare::{PairMeasures, Picture, measure_pair};
use super::keeper_verdict::{Pairs, Verdict, pair_key, rank};
use super::library::PhotoLibrary;
use super::library_job::LibraryWork;
use super::model::{LibraryRef, Photo, photo_id_of_original};
use super::sidecars::read_sidecar_xml;
use super::xmp::parse_xmp_summary;
use super::record::{create_dupe_op, delete_dupe_op, set_field_op};
use bunkerli_app::jobs::{ActivityProgress, BoxFuture, CancelToken, Callback, JobRun, Listeners, Listening, WorkUnit};
use bunkerli_app::vault::VaultApp;

pub const DUPLICATES_JOB: &str = "duplicates";

/// How many bits two hashes may differ in and still count as similar (a group to stack), and the
/// most they may differ in for their thumbnails to be compared as a possible duplicate.
pub const SIMILAR_HASH_DISTANCE: u32 = 8;

/// What the pixel comparison of two thumbnails must show for them to be the same picture, every
/// pixel of the normalised grey thumbnails counted: the correlation, the share of pixels that are
/// unchanged, and how far apart their shapes may be.
pub(crate) const MIN_PIXEL_CORRELATION: f64 = 0.98;
pub(crate) const MIN_CLOSE_FRACTION: f64 = 0.9;
pub(crate) const MAX_ASPECT_DIFFERENCE: f64 = 0.02;

/// The least correlation of the pictures reduced to 64x64 for them to be of the same scene.
pub(crate) const MIN_SIMILAR_CORRELATION: f64 = 0.6;

/// How far apart two photos of the same scene may have been taken.
const SIMILAR_WINDOW_MS: i64 = 10 * 60 * 1000;

/// How far a capture time may be from another and still be the same moment: copies made by
/// something that rewrote the time zone differ by whole hours, and clocks round to the second.
const SAME_MOMENT_TOLERANCE_S: i64 = 2;

/// A group of photos with close hashes larger than this is left out: it is mostly plain pictures
/// whose hashes agree by chance, and comparing every pair would be slow.
const MAX_COMPARED_GROUP: usize = 40;

const DUPLICATE_TAG: &str = "d:";
const SIMILAR_TAG: &str = "s:";
const WORKERS: usize = 3;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// One photo's entry in the duplicates index: the perceptual hash of its thumbnail (16 lowercase
/// hex digits; none for a photo that has been looked at and cannot be hashed), the original's size
/// in pixels, the id shared by photos a person said are not duplicates of one another, and what
/// the start of the original says about how it was stored (`header` says which reading of it).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DupeRecord {
    pub id: String,
    pub hash: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub apart: Option<String>,
    pub format: Option<PhotoFormat>,
    pub jpeg_quality: Option<u8>,
    pub camera: Option<bool>,
    pub software: Option<String>,
    pub header: Option<i64>,
}

impl DupeRecord {
    pub fn pixels(&self) -> Option<i64> {
        Some(self.width? * self.height?)
    }

    pub fn header_read(&self) -> bool {
        self.header.is_some_and(|v| v >= HEADER_VERSION)
    }

    pub fn software_kind(&self) -> Option<SoftwareKind> {
        self.software.as_deref().and_then(software_kind)
    }

    fn stored(&self) -> [(&'static str, Value); 7] {
        let number = |v: Option<i64>| v.map_or(Value::Null, Value::from);
        [
            ("w", number(self.width)),
            ("h", number(self.height)),
            ("fmt", self.format.map_or(Value::Null, |f| json!(f.key()))),
            ("q", number(self.jpeg_quality.map(i64::from))),
            ("cam", number(self.camera.map(i64::from))),
            ("sw", self.software.as_ref().map_or(Value::Null, |s| json!(s))),
            ("hv", number(self.header)),
        ]
    }

    /// The edit that adds this record with every field it has (a merge's undo puts it back).
    pub fn create_op(&self) -> Value {
        let mut r = serde_json::Map::new();
        r.insert("key".into(), json!(self.id));
        if let Some(h) = &self.hash {
            r.insert("phash".into(), json!(h));
        }
        if let Some(a) = &self.apart {
            r.insert("apart".into(), json!(a));
        }
        for (field, value) in self.stored() {
            if !value.is_null() {
                r.insert(field.into(), value);
            }
        }
        json!({"op": "create", "record": r})
    }

    /// This record with `header`, read from the start of the original, and the edits that store it.
    fn with_header(&self, header: FileHeader) -> (DupeRecord, Vec<Value>) {
        let mut read = self.clone();
        if let Some((w, h)) = header.size {
            read.width = Some(i64::from(w));
            read.height = Some(i64::from(h));
        }
        read.format = Some(header.format);
        read.jpeg_quality = header.jpeg_quality;
        read.camera = Some(header.camera);
        read.software = header.software;
        read.header = Some(HEADER_VERSION);
        let ops = self.stored().into_iter().zip(read.stored()).filter(|((_, from), (_, to))| from != to).map(|((field, from), (_, to))| set_field_op(&self.id, field, from, to)).collect();
        (read, ops)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DuplicateKind {
    /// The same file more than once (identical bytes): keep one.
    Exact,
    /// The same picture in different files (re-encoded, resized): keep one.
    Duplicates,
    /// Pictures of the same scene (a burst, an edit): stack them.
    Similar,
}

impl DuplicateKind {
    pub fn name(self) -> &'static str {
        match self {
            DuplicateKind::Exact => "exact",
            DuplicateKind::Duplicates => "duplicates",
            DuplicateKind::Similar => "similar",
        }
    }
}

#[derive(Clone, Debug)]
pub struct DuplicateMember {
    pub photo: Arc<Photo>,
    pub record: DupeRecord,
}

/// Photos that belong together, the one to keep or show first at the front (see [`rank`]), and
/// why.
#[derive(Clone, Debug)]
pub struct DuplicateCluster {
    pub kind: DuplicateKind,
    pub members: Vec<DuplicateMember>,
    pub verdict: Verdict,
}

impl DuplicateCluster {
    pub fn best(&self) -> &DuplicateMember {
        &self.members[0]
    }

    pub fn key(&self) -> String {
        format!("{}:{}", self.kind.name(), self.members.iter().map(|m| m.record.id.as_str()).collect::<Vec<_>>().join("|"))
    }

    /// What deleting every photo but the first frees: nothing for similar photos, which are
    /// stacked.
    pub fn freed_bytes(&self) -> u64 {
        if self.kind == DuplicateKind::Similar {
            return 0;
        }
        self.members.iter().skip(1).map(|m| m.photo.size_bytes().unwrap_or(0).max(0) as u64).sum()
    }
}

/// What comparing two thumbnails showed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Compared {
    pub correlation: f64,
    pub pixel: f64,
    pub close: f64,
    pub aspect: f64,
}

impl Compared {
    const FAILED: Compared = Compared { correlation: -1.0, pixel: -1.0, close: 0.0, aspect: 1.0 };
}

/// Whether `a` and `b` could be the same moment: within a couple of seconds, or that plus a whole
/// number of hours (a copy whose time zone was rewritten). Unknown times could be.
pub fn same_moment(a: Option<i64>, b: Option<i64>) -> bool {
    let (Some(a), Some(b)) = (a, b) else { return true };
    let apart = (a - b).abs() / 1000;
    if apart <= SAME_MOMENT_TOLERANCE_S {
        return true;
    }
    if apart > 15 * 3600 {
        return false;
    }
    let off = apart % 3600;
    off <= SAME_MOMENT_TOLERANCE_S || 3600 - off <= SAME_MOMENT_TOLERANCE_S
}

pub fn taken_near(a: Option<i64>, b: Option<i64>) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => (x - y).abs() <= SIMILAR_WINDOW_MS || same_moment(a, b),
        _ => true,
    }
}

/// Whether the names say these are two different shots: both are camera numbered (IMG_1977,
/// DSC01234) and the numbers differ. A copy's " (1)" and an edited copy's "E" do not count.
pub fn different_shots(a: &str, b: &str) -> bool {
    static CAMERA: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let camera = CAMERA.get_or_init(|| Regex::new(r"^[A-Za-z]{0,6}_?[Ee]?(\d{4,})(?:[ _-]?\(\d+\))?\.[A-Za-z0-9]+$").unwrap());
    let number = |name: &str| camera.captures(name).ok().flatten().and_then(|c| c.get(1)).map(|m| m.as_str().to_string());
    matches!((number(a), number(b)), (Some(x), Some(y)) if x != y)
}

fn hash_value(hash: &str) -> Option<u64> {
    (hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))).then(|| u64::from_str_radix(hash, 16).ok()).flatten()
}

/// A photo as a comparison cache key: its id and which thumbnail it was compared by.
fn compare_key(photo: &Photo) -> String {
    let thumb = photo.thumb.as_ref().and_then(|t| t.hash.as_deref()).unwrap_or("");
    format!("{}~{}", photo.record_id().unwrap_or_default(), &thumb[..thumb.len().min(8)])
}

fn by_size_then_newest(a: &DuplicateCluster, b: &DuplicateCluster) -> std::cmp::Ordering {
    b.members.len().cmp(&a.members.len()).then_with(|| b.best().photo.captured_ms.unwrap_or(0).cmp(&a.best().photo.captured_ms.unwrap_or(0)))
}

/// How many groups of one kind there are and what acting on all of them frees.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KindTotals {
    pub groups: usize,
    pub bytes: u64,
}

impl KindTotals {
    pub fn of(clusters: &[DuplicateCluster]) -> KindTotals {
        KindTotals { groups: clusters.len(), bytes: clusters.iter().map(DuplicateCluster::freed_bytes).sum() }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DuplicateTotals {
    pub exact: KindTotals,
    pub duplicates: KindTotals,
    pub similar: KindTotals,
}

impl DuplicateTotals {
    pub fn of(exact: &[DuplicateCluster], duplicates: &[DuplicateCluster], similar: &[DuplicateCluster]) -> DuplicateTotals {
        DuplicateTotals { exact: KindTotals::of(exact), duplicates: KindTotals::of(duplicates), similar: KindTotals::of(similar) }
    }

    pub fn groups(&self) -> usize {
        self.exact.groups + self.duplicates.groups + self.similar.groups
    }

    pub fn bytes(&self) -> u64 {
        self.exact.bytes + self.duplicates.bytes + self.similar.bytes
    }
}

/// The groups worked out from a library's photos, its records and the verdicts so far.
#[derive(Default)]
pub struct Grouped {
    pub exact: Vec<DuplicateCluster>,
    pub duplicates: Vec<DuplicateCluster>,
    pub similar: Vec<DuplicateCluster>,
    /// Pairs whose hashes are close and whose thumbnails have not been compared.
    pub unverified: Vec<(DuplicateMember, DuplicateMember)>,
}

fn root(parent: &mut HashMap<usize, usize>, mut i: usize) -> usize {
    while parent[&i] != i {
        let grand = parent[&parent[&i]];
        parent.insert(i, grand);
        i = parent[&i];
    }
    i
}

/// Groups the photos: identical files first, then pictures with close hashes that the thumbnails
/// agree are one picture, then the same scene. Grouping is never stored, since it depends on the
/// thresholds and on which photos exist. `name` gives the name a photo came with (its sidecar's),
/// asked only for pairs the thumbnails already say are one picture.
pub fn group(photos: &[Arc<Photo>], records: &HashMap<String, DupeRecord>, compared: &HashMap<String, Compared>, pairs: &Pairs, name: &dyn Fn(&Photo) -> String) -> Grouped {
    let by_record: HashMap<&str, &Arc<Photo>> = photos.iter().filter(|p| !p.is_video()).filter_map(|p| Some((p.record_id()?, p))).collect();
    let mut by_content: HashMap<&str, Vec<&Arc<Photo>>> = HashMap::new();
    for photo in photos {
        if photo.record.is_some() && !photo.is_video() {
            if let Some(hash) = photo.hash() {
                by_content.entry(hash).or_default().push(photo);
            }
        }
    }
    let record_of = |photo: &Photo| records.get(photo.record_id().unwrap_or_default()).cloned().unwrap_or_else(|| DupeRecord { id: photo.record_id().unwrap_or_default().to_string(), ..Default::default() });
    let mut exact = Vec::new();
    let mut extra_copies: HashSet<String> = HashSet::new();
    for same in by_content.values().filter(|s| s.len() >= 2) {
        let mut copies: Vec<DuplicateMember> = same.iter().map(|p| DuplicateMember { photo: (*p).clone(), record: record_of(p) }).collect();
        let verdict = rank(&mut copies, pairs);
        extra_copies.extend(copies.iter().skip(1).map(|m| m.record.id.clone()));
        exact.push(DuplicateCluster { kind: DuplicateKind::Exact, members: copies, verdict });
    }
    exact.sort_by(by_size_then_newest);

    let mut hashed: Vec<DupeRecord> = Vec::new();
    let mut hashed_photos: Vec<Arc<Photo>> = Vec::new();
    let mut malformed = 0;
    for record in records.values() {
        let Some(hash) = &record.hash else { continue };
        if hash_value(hash).is_none() {
            malformed += 1;
        } else if !extra_copies.contains(&record.id) {
            if let Some(photo) = by_record.get(record.id.as_str()) {
                hashed.push(record.clone());
                hashed_photos.push((*photo).clone());
            }
        }
    }
    if malformed > 0 {
        log::warn!("{malformed} duplicate record(s) have a hash that is not 16 hex digits; skipped");
    }
    let mut out = Grouped { exact, ..Default::default() };
    if hashed.len() < 2 {
        return out;
    }
    let values: Vec<u64> = hashed.iter().map(|r| hash_value(r.hash.as_deref().unwrap_or_default()).unwrap_or(0)).collect();
    let member = |i: usize| DuplicateMember { photo: hashed_photos[i].clone(), record: hashed[i].clone() };

    let mut duplicate_groups: HashMap<usize, Vec<DuplicateMember>> = HashMap::new();
    let mut dupes = Vec::new();
    let mut similar = Vec::new();
    let mut unverified = Vec::new();

    for indexes in phash::group_similar(&values, SIMILAR_HASH_DISTANCE) {
        if indexes.len() > MAX_COMPARED_GROUP {
            log::debug!("{} photos with close hashes left out (more than {MAX_COMPARED_GROUP} to compare)", indexes.len());
            continue;
        }
        let mut same: HashMap<usize, usize> = indexes.iter().map(|&i| (i, i)).collect();
        let mut scene = same.clone();
        for (x, &i) in indexes.iter().enumerate() {
            for &j in &indexes[x + 1..] {
                if phash::distance(values[i], values[j]) > SIMILAR_HASH_DISTANCE {
                    continue;
                }
                let (pa, pb) = (&hashed_photos[i], &hashed_photos[j]);
                let near = taken_near(pa.captured_ms, pb.captured_ms);
                let Some(result) = compared.get(&pair_key(&compare_key(pa), &compare_key(pb))) else {
                    unverified.push((member(i), member(j)));
                    if near {
                        let (ri, rj) = (root(&mut scene, i), root(&mut scene, j));
                        scene.insert(ri, rj);
                    }
                    continue;
                };
                if near && result.correlation >= MIN_SIMILAR_CORRELATION {
                    let (ri, rj) = (root(&mut scene, i), root(&mut scene, j));
                    scene.insert(ri, rj);
                }
                let kept = hashed[i].apart.is_some() && hashed[i].apart == hashed[j].apart;
                if !kept && result.pixel >= MIN_PIXEL_CORRELATION && result.close >= MIN_CLOSE_FRACTION && result.aspect <= MAX_ASPECT_DIFFERENCE && !different_shots(&name(pa), &name(pb)) {
                    let (ri, rj) = (root(&mut same, i), root(&mut same, j));
                    same.insert(ri, rj);
                }
            }
        }
        let mut same_sets: HashMap<usize, Vec<usize>> = HashMap::new();
        for &i in &indexes {
            same_sets.entry(root(&mut same, i)).or_default().push(i);
        }
        for set in same_sets.values().filter(|s| s.len() >= 2) {
            let mut members: Vec<DuplicateMember> = set.iter().map(|&i| member(i)).collect();
            let verdict = rank(&mut members, pairs);
            for &i in set {
                duplicate_groups.insert(i, members.clone());
            }
            dupes.push(DuplicateCluster { kind: DuplicateKind::Duplicates, members, verdict });
        }
        let mut scene_sets: HashMap<usize, Vec<usize>> = HashMap::new();
        for &i in &indexes {
            scene_sets.entry(root(&mut scene, i)).or_default().push(i);
        }
        for set in scene_sets.values() {
            let mut units: Vec<DuplicateMember> = Vec::new();
            for &i in set {
                match duplicate_groups.get(&i) {
                    None => units.push(member(i)),
                    Some(in_group) if in_group[0].record.id == hashed[i].id => units.push(in_group[0].clone()),
                    Some(_) => {}
                }
            }
            let all_apart = units.first().and_then(|m| m.record.apart.as_ref()).is_some_and(|a| a.starts_with(SIMILAR_TAG) && units.iter().all(|m| m.record.apart.as_ref() == Some(a)));
            if units.len() < 2 || all_apart {
                continue;
            }
            let stacks: HashSet<Option<&String>> = units.iter().map(|m| m.photo.stack.as_ref()).collect();
            if stacks.len() == 1 && stacks.iter().next().is_some_and(|s| s.is_some()) {
                continue;
            }
            let verdict = rank(&mut units, pairs);
            similar.push(DuplicateCluster { kind: DuplicateKind::Similar, members: units, verdict });
        }
    }
    dupes.sort_by(by_size_then_newest);
    similar.sort_by(by_size_then_newest);
    out.duplicates = dupes;
    out.similar = similar;
    out.unverified = unverified;
    out
}

/// A record for a hashed thumbnail: a placeholder too small to mean anything has none.
fn record_of_hash(id: &str, hashed: phash::Hashed) -> DupeRecord {
    if hashed.width < 8 || hashed.height < 8 {
        DupeRecord { id: id.into(), ..Default::default() }
    } else {
        DupeRecord { id: id.into(), hash: Some(format!("{:016x}", hashed.hash)), ..Default::default() }
    }
}

fn is_network(e: &str) -> bool {
    e.contains("network") || e.contains("Network")
}

#[derive(Clone, Copy, Debug)]
pub struct ScanProgress {
    pub done: usize,
    pub total: usize,
}

#[derive(Default)]
struct State {
    records: HashMap<String, DupeRecord>,
    exact: Arc<Vec<DuplicateCluster>>,
    duplicates: Arc<Vec<DuplicateCluster>>,
    similar: Arc<Vec<DuplicateCluster>>,
    unverified: Vec<(DuplicateMember, DuplicateMember)>,
    compared: HashMap<String, Compared>,
    /// What measuring the originals of two copies showed, by the pair of their content hashes.
    pairs: Pairs,
    cache_read: bool,
    size_tried: HashSet<String>,
    loaded: bool,
    scanning: bool,
    refreshes: usize,
    progress: Option<ScanProgress>,
    error: Option<String>,
    attached: Option<Arc<PhotoLibrary>>,
    scan_library: Option<Arc<PhotoLibrary>>,
    attachments: usize,
    follow: Option<Subscription>,
    debounce: u64,
}

/// One library's duplicates: its groups for the screens, and the scan the job runs.
pub struct DuplicatesController {
    app: Arc<VaultApp>,
    lib: LibraryRef,
    may_work: Arc<dyn Fn() -> bool + Send + Sync>,
    state: Mutex<State>,
    listeners: Arc<Listeners>,
    me: std::sync::Weak<DuplicatesController>,
}

impl DuplicatesController {
    pub fn new(app: Arc<VaultApp>, lib: LibraryRef, may_work: Arc<dyn Fn() -> bool + Send + Sync>) -> Arc<DuplicatesController> {
        Arc::new_cyclic(|me| DuplicatesController { app, lib, may_work, state: Mutex::new(State::default()), listeners: Listeners::new(), me: me.clone() })
    }

    pub fn listen(&self, f: Callback) -> Listening {
        self.listeners.add(f)
    }

    fn notify(&self) {
        self.listeners.notify();
    }

    pub fn loaded(&self) -> bool {
        self.state.lock().unwrap().loaded
    }

    pub fn error(&self) -> Option<String> {
        self.state.lock().unwrap().error.clone()
    }

    pub fn scan_progress(&self) -> Option<ScanProgress> {
        self.state.lock().unwrap().progress
    }

    pub fn exact(&self) -> Arc<Vec<DuplicateCluster>> {
        self.state.lock().unwrap().exact.clone()
    }

    pub fn duplicates(&self) -> Arc<Vec<DuplicateCluster>> {
        self.state.lock().unwrap().duplicates.clone()
    }

    pub fn similar(&self) -> Arc<Vec<DuplicateCluster>> {
        self.state.lock().unwrap().similar.clone()
    }

    /// The groups of each kind and what they free.
    pub fn totals(&self) -> DuplicateTotals {
        let s = self.state.lock().unwrap();
        DuplicateTotals::of(&s.exact, &s.duplicates, &s.similar)
    }

    pub fn cluster(&self, key: &str) -> Option<DuplicateCluster> {
        let s = self.state.lock().unwrap();
        s.exact.iter().chain(s.duplicates.iter()).chain(s.similar.iter()).find(|c| c.key() == key).cloned()
    }

    /// Reading and regrouping results already present in the projection.
    pub fn refreshing(&self) -> bool {
        self.state.lock().unwrap().refreshes > 0
    }

    fn library(&self) -> Option<Arc<PhotoLibrary>> {
        let s = self.state.lock().unwrap();
        s.scan_library.clone().or_else(|| s.attached.clone())
    }

    /// Photos of the library not hashed yet, and pairs not compared: the work still to do.
    pub fn backlog(&self) -> usize {
        let Some(library) = self.library() else { return 0 };
        let photos = library.view().photos.clone();
        let s = self.state.lock().unwrap();
        photos.iter().filter(|p| Self::is_unhashed(p, &s.records)).count() + s.unverified.len()
    }

    fn is_unhashed(photo: &Photo, records: &HashMap<String, DupeRecord>) -> bool {
        photo.record.is_some()
            && !photo.is_video()
            && !photo.is_pending()
            && photo.thumb.as_ref().is_some_and(|t| t.hash.is_some() && t.pending_status.is_none())
            && !records.contains_key(photo.record_id().unwrap_or_default())
    }

    /// The library a screen shows: its changes regroup what is shown. Every `attach` is paired
    /// with a `detach`; the library is let go when the last has detached.
    pub fn attach(self: &Arc<Self>, library: &Arc<PhotoLibrary>) {
        let mut s = self.state.lock().unwrap();
        s.attachments += 1;
        if s.attached.as_ref().is_some_and(|a| Arc::ptr_eq(a, library)) {
            return;
        }
        s.attached = Some(library.clone());
        let me = self.me.clone();
        s.follow = Some(library.watch(move || {
            if let Some(me) = me.upgrade() {
                me.library_changed();
            }
        }));
    }

    pub fn detach(&self) {
        let mut s = self.state.lock().unwrap();
        s.attachments = s.attachments.saturating_sub(1);
        if s.attachments == 0 {
            s.attached = None;
            s.follow = None;
        }
    }

    fn library_changed(self: &Arc<Self>) {
        let generation = {
            let mut s = self.state.lock().unwrap();
            if !s.loaded || s.scanning || s.attached.is_none() {
                return;
            }
            s.debounce += 1;
            s.debounce
        };
        let me = self.clone();
        bunkerli_core::blobs::runtime().spawn(async move {
            tokio::time::sleep(Duration::from_secs(2)).await;
            if me.state.lock().unwrap().debounce == generation {
                me.refresh(None).await;
            }
        });
    }

    // --- the index and the cache ---------------------------------------------------------------

    fn cache_path(&self) -> std::path::PathBuf {
        let id: String = self.lib.id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
        self.app.session.dir.join(format!("dupes_compared_{id}.json"))
    }

    fn read_cache(&self) {
        {
            let mut s = self.state.lock().unwrap();
            if std::mem::replace(&mut s.cache_read, true) {
                return;
            }
        }
        let Ok(text) = std::fs::read_to_string(self.cache_path()) else { return };
        let Ok(json) = serde_json::from_str::<Value>(&text) else { return };
        if json["v"] != 1 {
            return;
        }
        let mut s = self.state.lock().unwrap();
        for (key, v) in json["pairs"].as_object().into_iter().flatten() {
            let n = |i: usize| v[i].as_f64().unwrap_or(0.0);
            s.compared.entry(key.clone()).or_insert(Compared { correlation: n(0), pixel: n(1), close: n(2), aspect: n(3) });
        }
        for (key, v) in json["measures"].as_object().into_iter().flatten() {
            let n = |i: usize| v[i].as_f64().unwrap_or(0.0);
            s.pairs.entry(key.clone()).or_insert(PairMeasures { scale: (n(0) as usize, n(1) as usize), artifacts: [n(2), n(3)], extra_detail: [n(4), n(5)] });
        }
    }

    fn write_cache(&self) {
        let (pairs, measures): (serde_json::Map<String, Value>, serde_json::Map<String, Value>) = {
            let s = self.state.lock().unwrap();
            (
                s.compared.iter().map(|(k, c)| (k.clone(), json!([c.correlation, c.pixel, c.close, c.aspect]))).collect(),
                s.pairs.iter().map(|(k, m)| (k.clone(), json!([m.scale.0, m.scale.1, m.artifacts[0], m.artifacts[1], m.extra_detail[0], m.extra_detail[1]]))).collect(),
            )
        };
        if let Err(e) = std::fs::write(self.cache_path(), json!({"v": 1, "pairs": pairs, "measures": measures}).to_string()) {
            log::debug!("{}: could not write the comparison cache: {e}", self.lib.name);
        }
    }

    async fn read_records(&self) -> Result<(), String> {
        let (app, lib) = (self.app.clone(), self.lib.clone());
        let records = projected_dupe_records(&app, &lib).await.map_err(err)?;
        self.state.lock().unwrap().records = records;
        Ok(())
    }

    async fn regroup(&self) -> Result<(), String> {
        let Some(library) = self.library() else { return Ok(()) };
        let photos = library.view().photos.clone();
        let (records, compared, pairs) = {
            let s = self.state.lock().unwrap();
            (s.records.clone(), s.compared.clone(), s.pairs.clone())
        };
        let (app, lib) = (self.app.clone(), self.lib.clone());
        let grouped = tokio::task::spawn_blocking(move || {
            let names: Mutex<HashMap<String, String>> = Mutex::new(HashMap::new());
            let name = |photo: &Photo| -> String {
                let (Some(id), true) = (photo.record_id(), photo_id_of_original(photo.name()).is_some()) else { return photo.name().to_string() };
                if let Some(known) = names.lock().unwrap().get(id) {
                    return known.clone();
                }
                let shown = read_sidecar_xml(&app, &lib, id).ok().flatten().and_then(|xml| parse_xmp_summary(&xml)).and_then(|s| s.original_file_name).unwrap_or_else(|| photo.name().to_string());
                names.lock().unwrap().insert(id.to_string(), shown.clone());
                shown
            };
            group(&photos, &records, &compared, &pairs, &name)
        })
        .await
        .map_err(err)?;
        let mut s = self.state.lock().unwrap();
        s.exact = Arc::new(grouped.exact);
        s.duplicates = Arc::new(grouped.duplicates);
        s.similar = Arc::new(grouped.similar);
        s.unverified = grouped.unverified;
        Ok(())
    }

    /// Reads the index and groups what it holds, comparing the thumbnails of photos that might be
    /// the same picture while `cancel` is not cancelled.
    pub async fn refresh(&self, cancel: Option<Arc<CancelToken>>) {
        let result: Result<(), String> = async {
            self.state.lock().unwrap().refreshes += 1;
            self.notify();
            let read = async {
                let me = self.me.upgrade();
                if let Some(me) = &me {
                    let reading = me.clone();
                    tokio::task::spawn_blocking(move || reading.read_cache()).await.map_err(err)?;
                }
                self.read_records().await?;
                self.regroup().await
            }
            .await;
            self.state.lock().unwrap().refreshes -= 1;
            self.notify();
            read?;
            if let Some(token) = &cancel {
                if !token.is_cancelled() && (self.may_work)() && !self.state.lock().unwrap().unverified.is_empty() {
                    self.verify(token, &|| true).await;
                    self.regroup().await?;
                }
            }
            Ok(())
        }
        .await;
        {
            let mut s = self.state.lock().unwrap();
            match result {
                Ok(()) => s.error = None,
                Err(e) => {
                    log::warn!("{}: could not read the duplicates index: {e}", self.lib.name);
                    s.error = Some(e);
                }
            }
            s.loaded = true;
        }
        self.notify();
    }

    // --- scanning ------------------------------------------------------------------------------

    fn set_progress(&self, run: &JobRun, done: usize, total: usize) {
        self.state.lock().unwrap().progress = Some(ScanProgress { done, total });
        (run.report)(done, total);
        self.notify();
    }

    /// One pass over `library`: hashes the photos nobody has, compares the ones that might be the
    /// same picture, measures grouped originals and drops records of deleted photos. `run` says
    /// when to stop (between photos); what is done is kept.
    pub async fn scan(self: &Arc<Self>, library: &Arc<PhotoLibrary>, run: &JobRun) -> Result<(), String> {
        {
            let mut s = self.state.lock().unwrap();
            if s.scanning {
                return Ok(());
            }
            s.scan_library = Some(library.clone());
            s.scanning = true;
        }
        self.notify();
        let cancel = run.cancel.clone();
        let halted = || cancel.is_cancelled() || !run.should_continue();
        let result: Result<(), String> = async {
            let reading = self.clone();
            tokio::task::spawn_blocking(move || reading.read_cache()).await.map_err(err)?;
            self.read_records().await?;
            self.hash_new(run).await?;
            if !halted() {
                self.regroup().await?;
                self.verify(&cancel, &|| run.should_continue()).await;
                self.measure_grouped(&cancel, run).await?;
            }
            self.prune(&cancel, run).await
        }
        .await;
        let regrouped = self.regroup().await;
        {
            let mut s = self.state.lock().unwrap();
            s.scanning = false;
            s.progress = None;
            s.scan_library = None;
        }
        {
            let mut s = self.state.lock().unwrap();
            if let Err(e) = &regrouped {
                log::warn!("{}: could not group: {e}", self.lib.name);
                s.error.get_or_insert_with(|| e.clone());
            }
            if let Err(e) = &result {
                if !halted() {
                    log::warn!("{}: duplicate scan failed: {e}", self.lib.name);
                    if !is_network(e) {
                        s.error = Some(e.clone());
                    }
                }
            }
            s.loaded = true;
        }
        self.notify();
        match result {
            Err(e) if !halted() && !is_network(&e) => Err(e),
            _ => Ok(()),
        }
    }

    async fn hash_new(&self, run: &JobRun) -> Result<(), String> {
        let todo: Vec<Arc<Photo>> = {
            let library = self.library().ok_or("no library")?;
            let s = self.state.lock().unwrap();
            library.view().photos.iter().filter(|p| Self::is_unhashed(p, &s.records)).cloned().collect()
        };
        let total = todo.len();
        let batch = self.app.open_upload_batch(None, None).map_err(err)?;
        let next = Arc::new(AtomicUsize::new(0));
        let done = Arc::new(AtomicUsize::new(0));
        self.set_progress(run, 0, total);
        let todo = Arc::new(todo);
        let mut workers = Vec::new();
        for _ in 0..WORKERS {
            let (this, todo, next, done, run, batch) = (self.me.upgrade().ok_or("gone")?, todo.clone(), next.clone(), done.clone(), run.clone(), batch.clone());
            workers.push(tokio::spawn(async move {
                while run.should_continue() && !run.cancel.is_cancelled() {
                    let index = next.fetch_add(1, Ordering::SeqCst);
                    let Some(photo) = todo.get(index) else { return };
                    let id = photo.record_id().unwrap_or_default().to_string();
                    let record = match this.hash(photo, &id, &run.cancel).await {
                        Ok(record) => record,
                        Err(e) if e == "cancelled" => return,
                        Err(e) if is_network(&e) => {
                            next.store(todo.len(), Ordering::SeqCst);
                            return;
                        }
                        Err(e) => {
                            log::debug!("{}: could not hash {}: {e}", this.lib.name, photo.name());
                            DupeRecord { id: id.clone(), ..Default::default() }
                        }
                    };
                    let op = create_dupe_op(&id, record.hash.as_deref(), record.width, record.height);
                    this.state.lock().unwrap().records.insert(id, record);
                    this.set_progress(&run, done.fetch_add(1, Ordering::SeqCst) + 1, total);
                    let edits = bunkerli_app::files::IndexEdits { index_path: this.lib.dupes(), ops: vec![op] };
                    let _ = this.app.add_index_edits(&batch, &edits);
                }
            }));
        }
        for worker in workers {
            let _ = worker.await;
        }
        // Each hash is kept as a pending change as it is made, and the batch is committed once,
        // whether the pass ran to the end or was stopped: one commit for the pass, not one per photo.
        self.app.close_batch(&batch).map_err(err)?;
        Ok(())
    }

    async fn hash(&self, photo: &Photo, id: &str, cancel: &Arc<CancelToken>) -> Result<DupeRecord, String> {
        let thumb = photo.thumb.as_ref().ok_or("no thumbnail")?;
        let hash = thumb.hash.clone().ok_or("no thumbnail")?;
        let (previews, engine, op) = (self.app.previews.clone(), self.app.session.engine(), cancel.op());
        let path = previews.preview_path_for(&hash, &thumb.name, false);
        let hashed = tokio::task::spawn_blocking(move || -> bunkerli_crypto::Result<phash::Hashed> {
            if previews.preview_cached(&path) {
                phash::hash_file(&path.to_string_lossy())
            } else {
                engine.phash_vault_file(&hash, &op)
            }
        })
        .await
        .map_err(err)?
        .map_err(|e| match e {
            bunkerli_crypto::Error::Cancelled => "cancelled".to_string(),
            e => e.to_string(),
        })?;
        Ok(record_of_hash(id, hashed))
    }

    /// Compares the thumbnails of photos whose hashes are close, in grey and normalised, so a
    /// different compression or a slight colour change still matches, and remembers which pairs
    /// are the same picture.
    async fn verify(&self, cancel: &Arc<CancelToken>, may_continue: &(dyn Fn() -> bool + Sync)) {
        let pairs = self.state.lock().unwrap().unverified.clone();
        if pairs.is_empty() {
            return;
        }
        let mut done = 0;
        for (a, b) in &pairs {
            if cancel.is_cancelled() || !may_continue() {
                break;
            }
            if let Some(progress) = &mut self.state.lock().unwrap().progress {
                progress.done = done;
                progress.total = pairs.len();
            } else {
                self.state.lock().unwrap().progress = Some(ScanProgress { done, total: pairs.len() });
            }
            done += 1;
            self.notify();
            let key = pair_key(&compare_key(&a.photo), &compare_key(&b.photo));
            match self.compare(&a.photo, &b.photo, cancel).await {
                Ok(result) => {
                    self.state.lock().unwrap().compared.insert(key, result);
                }
                Err(e) if e == "cancelled" => break,
                Err(e) if is_network(&e) => break,
                Err(e) => {
                    log::debug!("{}: could not compare {}: {e}", self.lib.name, a.photo.name());
                    self.state.lock().unwrap().compared.insert(key, Compared::FAILED);
                }
            }
        }
        self.state.lock().unwrap().progress = None;
        let writing = self.me.upgrade();
        if let Some(me) = writing {
            let _ = tokio::task::spawn_blocking(move || me.write_cache()).await;
        }
    }

    async fn compare(&self, a: &Photo, b: &Photo, cancel: &Arc<CancelToken>) -> Result<Compared, String> {
        let thumb = |p: &Photo| p.thumb.as_ref().and_then(|t| Some((t.hash.clone()?, t.name.clone()))).ok_or_else(|| "no thumbnail".to_string());
        let ((ha, na), (hb, nb)) = (thumb(a)?, thumb(b)?);
        let (previews, engine, op) = (self.app.previews.clone(), self.app.session.engine(), cancel.op());
        let (pa, pb) = (previews.preview_path_for(&ha, &na, false), previews.preview_path_for(&hb, &nb, false));
        let c = tokio::task::spawn_blocking(move || -> bunkerli_crypto::Result<phash::Comparison> {
            if previews.preview_cached(&pa) && previews.preview_cached(&pb) {
                phash::compare_files(&pa.to_string_lossy(), &pb.to_string_lossy())
            } else {
                engine.compare_vault_files(&ha, &hb, &op)
            }
        })
        .await
        .map_err(err)?
        .map_err(|e| match e {
            bunkerli_crypto::Error::Cancelled => "cancelled".to_string(),
            e => e.to_string(),
        })?;
        Ok(Compared { correlation: c.correlation as f64, pixel: c.pixel_correlation as f64, close: c.close_fraction as f64, aspect: c.aspect_difference as f64 })
    }

    /// Reads the start of each grouped photo's original (its size, format and metadata) and records
    /// it so no device reads it again. A record read by an older reading of the header is read
    /// again: that is how records from before a field was added get it. Each record's edits are
    /// added to one batch as it is read, so what is done is kept however the pass ends, and the
    /// batch is committed once.
    async fn measure_grouped(&self, cancel: &Arc<CancelToken>, run: &JobRun) -> Result<(), String> {
        self.regroup().await?;
        let members: Vec<DuplicateMember> = {
            let s = self.state.lock().unwrap();
            s.duplicates.iter().chain(s.similar.iter()).flat_map(|c| c.members.iter().cloned()).filter(|m| !m.record.header_read()).collect()
        };
        if members.is_empty() {
            return Ok(());
        }
        let batch = self.app.open_upload_batch(None, None).map_err(err)?;
        let result = self.read_headers(members, &batch, cancel, run).await;
        self.app.close_batch(&batch).map_err(err)?;
        result
    }

    async fn read_headers(&self, members: Vec<DuplicateMember>, batch: &bunkerli_app::uploads::UploadBatch, cancel: &Arc<CancelToken>, run: &JobRun) -> Result<(), String> {
        for member in members {
            if cancel.is_cancelled() || !run.should_continue() {
                return Ok(());
            }
            let Some(hash) = member.photo.original.hash.clone() else { continue };
            if !self.state.lock().unwrap().size_tried.insert(member.record.id.clone()) {
                continue;
            }
            let (engine, op) = (self.app.session.engine(), cancel.op());
            let head = tokio::task::spawn_blocking(move || engine.head_vault_file(&hash, &op)).await.map_err(err)?;
            let header = match head {
                Ok(Some(prefix)) => read_header(&prefix),
                Ok(None) => continue,
                Err(bunkerli_crypto::Error::Cancelled) => return Ok(()),
                Err(e) if is_network(&e.to_string()) => return Ok(()),
                Err(e) => {
                    log::debug!("{}: could not read the start of {}: {e}", self.lib.name, member.photo.name());
                    continue;
                }
            };
            let current = self.state.lock().unwrap().records.get(&member.record.id).cloned().unwrap_or(member.record);
            let (read, ops) = current.with_header(header);
            if !ops.is_empty() {
                let edits = bunkerli_app::files::IndexEdits { index_path: self.lib.dupes(), ops };
                self.app.add_index_edits(batch, &edits).map_err(err)?;
            }
            self.state.lock().unwrap().records.insert(read.id.clone(), read);
        }
        Ok(())
    }

    /// Drops records of photos that are no longer in the library (deleted elsewhere), once the
    /// library has loaded.
    async fn prune(&self, cancel: &Arc<CancelToken>, run: &JobRun) -> Result<(), String> {
        let Some(library) = self.library() else { return Ok(()) };
        if cancel.is_cancelled() || !run.should_continue() || !library.loaded() {
            return Ok(());
        }
        let present: HashSet<String> = library.view().photos.iter().filter_map(|p| p.record_id().map(String::from)).collect();
        let gone: Vec<String> = self.state.lock().unwrap().records.keys().filter(|id| !present.contains(*id)).cloned().collect();
        if gone.is_empty() {
            return Ok(());
        }
        self.app.edit_index(&self.lib.dupes(), gone.iter().map(|id| delete_dupe_op(id)).collect()).map_err(err)?;
        let mut s = self.state.lock().unwrap();
        for id in &gone {
            s.records.remove(id);
        }
        Ok(())
    }

    // --- acting on a group ---------------------------------------------------------------------

    /// Says the photos of `cluster` are not duplicates of one another (a similar group stops being
    /// offered at all).
    pub async fn keep_apart(&self, cluster: &DuplicateCluster) -> Result<(), String> {
        let prefix = if cluster.kind == DuplicateKind::Similar { SIMILAR_TAG } else { DUPLICATE_TAG };
        let tag = format!("{prefix}{}", random_id());
        let ops = cluster.members.iter().map(|m| set_field_op(&m.record.id, "apart", m.record.apart.as_ref().map_or(Value::Null, |a| json!(a)), json!(tag))).collect();
        self.app.edit_index(&self.lib.dupes(), ops).map_err(err)?;
        {
            let mut s = self.state.lock().unwrap();
            for member in &cluster.members {
                if let Some(record) = s.records.get_mut(&member.record.id) {
                    record.apart = Some(tag.clone());
                }
            }
        }
        self.regroup().await?;
        self.notify();
        Ok(())
    }

    /// Measures each pair of `cluster`'s photos at their common scale for its review (each decoded
    /// by the platform, named by its photo key), judges the group again with them and returns it as
    /// it now stands. Kept next to the comparison cache by the pair of content hashes.
    pub async fn measure(&self, cluster: &DuplicateCluster, pictures: Vec<(String, Picture)>) -> Result<Option<DuplicateCluster>, String> {
        let hashes: HashMap<String, String> = cluster.members.iter().filter_map(|m| Some((m.photo.key(), m.photo.hash()?.to_string()))).collect();
        let ids: HashMap<String, String> = cluster.members.iter().map(|m| (m.photo.key(), m.record.id.clone())).collect();
        if let Some((key, _)) = pictures.iter().find(|(key, _)| !ids.contains_key(key)) {
            return Err(format!("{key} is not in that group"));
        }
        let mut keyed: Vec<(String, Picture)> = pictures.into_iter().filter(|(key, _)| hashes.contains_key(key)).collect();
        keyed.sort_by(|a, b| hashes[&a.0].cmp(&hashes[&b.0]));
        let measured = tokio::task::spawn_blocking(move || {
            let mut out: Vec<(String, PairMeasures)> = Vec::new();
            for (i, (ka, pa)) in keyed.iter().enumerate() {
                for (kb, pb) in &keyed[i + 1..] {
                    out.push((format!("{ka}\u{0}{kb}"), measure_pair(pa, pb)));
                }
            }
            out
        })
        .await
        .map_err(err)?;
        {
            let mut s = self.state.lock().unwrap();
            for (joined, m) in measured {
                let Some((ka, kb)) = joined.split_once('\u{0}') else { continue };
                s.pairs.insert(pair_key(&hashes[ka], &hashes[kb]), m);
            }
        }
        self.write_cache();
        self.regroup().await?;
        self.notify();
        let members: HashSet<&str> = ids.values().map(String::as_str).collect();
        let s = self.state.lock().unwrap();
        Ok(s.exact.iter().chain(s.duplicates.iter()).chain(s.similar.iter()).find(|c| c.kind == cluster.kind && c.members.len() == members.len() && c.members.iter().all(|m| members.contains(m.record.id.as_str()))).cloned())
    }

    pub fn dispose(&self) {
        let mut s = self.state.lock().unwrap();
        s.follow = None;
        s.attached = None;
    }
}

/// A library's duplicate records, with edits that have yet to upload (`projectedDupeRecords`).
pub async fn projected_dupe_records(app: &VaultApp, lib: &LibraryRef) -> bunkerli_crypto::Result<HashMap<String, DupeRecord>> {
    use bunkerli_store::live::{LiveQuery, TableRange};
    let prefix = super::projections::photo_projection_prefix(&lib.root);
    let to = format!("{prefix}\u{ffff}");
    let mut rows = HashMap::new();
    let mut after: Option<String> = None;
    loop {
        let query = TableRange { table: "p_dupe_records_items".into(), from: Some(after.clone().unwrap_or_else(|| prefix.clone())), to: Some(to.clone()), limit: 1000 };
        let result = query.run(&app.cx).await?;
        let page = result["rows"].as_array().cloned().unwrap_or_default();
        for row in &page {
            let Some(key) = row["key"].as_str() else { continue };
            if Some(key) == after.as_deref() {
                continue;
            }
            let id = key[prefix.len()..].to_string();
            rows.insert(
                id.clone(),
                DupeRecord {
                    id,
                    hash: row["hash"].as_str().map(String::from),
                    width: row["w"].as_i64(),
                    height: row["h"].as_i64(),
                    apart: row["apart"].as_str().map(String::from),
                    format: row["fmt"].as_str().and_then(PhotoFormat::from_key),
                    jpeg_quality: row["q"].as_i64().and_then(|q| u8::try_from(q).ok()),
                    camera: row["cam"].as_i64().map(|c| c != 0),
                    software: row["sw"].as_str().map(String::from),
                    header: row["hv"].as_i64(),
                },
            );
        }
        if page.len() < 1000 {
            break;
        }
        after = page.last().and_then(|r| r["key"].as_str()).map(String::from);
    }
    Ok(rows)
}

/// What the duplicates job does with a library (`DuplicateJob`).
pub struct DuplicateWork {
    pub controller_for: Arc<dyn Fn(&LibraryRef) -> Arc<DuplicatesController> + Send + Sync>,
}

impl LibraryWork for DuplicateWork {
    fn name(&self) -> String {
        DUPLICATES_JOB.into()
    }

    fn describe(&self, unit: &WorkUnit) -> String {
        format!("Checking {} for duplicates", unit.label)
    }

    fn coordination_version(&self) -> String {
        "phash-1".into()
    }

    fn scan_progress(&self, lib: &LibraryRef) -> ActivityProgress {
        match (self.controller_for)(lib).scan_progress() {
            Some(p) if p.total > 0 => ActivityProgress::Count { done: p.done as u64, total: p.total as u64, unit: "photo".into() },
            _ => ActivityProgress::Indeterminate,
        }
    }

    fn coverage_backlog<'a>(&'a self, lib: &'a LibraryRef, library: &'a Arc<PhotoLibrary>, cancel: &'a Arc<CancelToken>) -> BoxFuture<'a, Result<Option<i64>, String>> {
        Box::pin(async move {
            let controller = (self.controller_for)(lib);
            controller.attach(library);
            controller.refresh(Some(cancel.clone())).await;
            let backlog = controller.backlog() as i64;
            controller.detach();
            Ok(Some(backlog))
        })
    }

    fn scan<'a>(&'a self, lib: &'a LibraryRef, library: &'a Arc<PhotoLibrary>, run: JobRun) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move { (self.controller_for)(lib).scan(library, &run).await })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_numbers_tell_shots_apart() {
        assert!(different_shots("IMG_1977.jpg", "IMG_1978.jpg"));
        assert!(!different_shots("IMG_1977.jpg", "IMG_1977 (1).jpg"));
        assert!(!different_shots("IMG_1977.jpg", "IMG_E1977.jpg"));
        assert!(!different_shots("holiday.jpg", "IMG_1978.jpg"));
        assert!(different_shots("DSC01234.JPG", "DSC01235.JPG"));
    }

    #[test]
    fn moments_allow_whole_hours() {
        assert!(same_moment(Some(1_000), Some(2_500)));
        assert!(same_moment(Some(0), Some(3_600_000 + 1_000)));
        assert!(!same_moment(Some(0), Some(1_800_000)));
        assert!(!same_moment(Some(0), Some(16 * 3_600_000)));
        assert!(same_moment(None, Some(5)));
        assert!(taken_near(Some(0), Some(9 * 60_000)));
        assert!(!taken_near(Some(0), Some(11 * 60_000)));
    }

    #[test]
    fn hashes_are_sixteen_lowercase_hex_digits() {
        assert_eq!(hash_value("00000000000000ff"), Some(255));
        assert_eq!(hash_value("00000000000000FF"), None);
        assert_eq!(hash_value("ff"), None);
    }

    use crate::keeper_verdict::ladder::{header, member};

    #[test]
    fn old_records_are_read_again_for_the_header() {
        use crate::file_header::tests::{MAKE, MODEL, SOFTWARE, jpeg_with};
        let old = |w: i64| DupeRecord { hash: Some("0000000000000001".into()), width: Some(w), height: Some(w), ..Default::default() };
        let (camera, copy) = (old(64), old(96));
        assert!(!camera.header_read() && !copy.header_read());
        let (camera, ops) = DupeRecord { id: "a".into(), ..camera }.with_header(read_header(&jpeg_with(92, 64, 64, &[(MAKE, "Apple"), (MODEL, "iPhone"), (SOFTWARE, "17.1")])));
        let fields: Vec<&str> = ops.iter().filter_map(|op| op["field"].as_str()).collect();
        assert_eq!(fields, ["fmt", "q", "cam", "sw", "hv"]);
        for op in &ops {
            bunkerli_core::tree::photo_index::op_from_json(op).unwrap();
        }
        let (copy, _) = DupeRecord { id: "b".into(), ..copy }.with_header(read_header(&jpeg_with(95, 96, 96, &[])));
        assert!(camera.header_read() && copy.header_read());
        assert_eq!((copy.format, copy.camera, copy.width), (Some(PhotoFormat::Jpeg), Some(false), Some(96)));
        assert!(camera.with_header(read_header(&jpeg_with(92, 64, 64, &[(MAKE, "Apple"), (MODEL, "iPhone"), (SOFTWARE, "17.1")]))).1.is_empty(), "reading it again changes nothing");
    }

    #[test]
    fn totals_count_groups_and_what_merging_frees() {
        let photo = |id: &str, hash: &str, bytes: i64| {
            let original = member(id, bytes, DupeRecord::default()).photo.original.clone();
            let original = bunkerli_app::listing::BrowserItem { hash: Some(hash.into()), ..original };
            Arc::new(Photo::of(original, Some(crate::record::PhotoRecord::new(&format!("r/{id}"))), None))
        };
        let photos = vec![
            photo("a1", "same", 3_000_000),
            photo("a2", "same", 2_000_000),
            photo("a3", "same", 500_000),
            photo("b1", "b1", 4_000_000),
            photo("b2", "b2", 1_000_000),
            photo("c1", "c1", 5_000_000),
            photo("c2", "c2", 6_000_000),
        ];
        let hashed = |id: &str, hash: &str| (id.to_string(), DupeRecord { id: id.into(), hash: Some(hash.into()), ..Default::default() });
        let records: HashMap<String, DupeRecord> = [hashed("b1", "00000000000000f0"), hashed("b2", "00000000000000f1"), hashed("c1", "ff00000000000000"), hashed("c2", "ff00000000000001")].into();
        let key = |a: usize, b: usize| pair_key(&compare_key(&photos[a]), &compare_key(&photos[b]));
        let compared: HashMap<String, Compared> = [
            (key(3, 4), Compared { correlation: 0.99, pixel: 0.99, close: 0.95, aspect: 0.0 }),
            (key(5, 6), Compared { correlation: 0.7, pixel: 0.5, close: 0.2, aspect: 0.0 }),
        ]
        .into();
        let grouped = group(&photos, &records, &compared, &Pairs::new(), &|p| p.name().to_string());
        assert_eq!((grouped.exact.len(), grouped.duplicates.len(), grouped.similar.len()), (1, 1, 1));
        assert_eq!(grouped.exact[0].freed_bytes(), 2_500_000);
        assert_eq!(grouped.duplicates[0].freed_bytes(), 1_000_000);
        assert_eq!(grouped.similar[0].freed_bytes(), 0, "similar photos are stacked, not deleted");
        let totals = DuplicateTotals::of(&grouped.exact, &grouped.duplicates, &grouped.similar);
        assert_eq!(totals.exact, KindTotals { groups: 1, bytes: 2_500_000 });
        assert_eq!(totals.duplicates, KindTotals { groups: 1, bytes: 1_000_000 });
        assert_eq!(totals.similar, KindTotals { groups: 1, bytes: 0 });
        assert_eq!((totals.groups(), totals.bytes()), (3, 3_500_000));
    }

    #[test]
    fn a_placeholder_thumbnail_has_no_hash() {
        let small = phash::Hashed { hash: 5, width: 4, height: 4 };
        assert_eq!(record_of_hash("x", small).hash, None);
        let real = phash::Hashed { hash: 5, width: 100, height: 80 };
        assert_eq!(record_of_hash("x", real).hash.as_deref(), Some("0000000000000005"));
    }
}
