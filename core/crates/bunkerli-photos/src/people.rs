//! The people of one library (`people_controller.dart` with `people_sync.dart`,
//! `people_scan.dart` and `people_edits.dart`): what its `.faces.v1` and `.people.v1` indexes
//! say, kept in memory and in a local cache so every screen reads it without touching the
//! network, and brought up to date by [PeopleController::sync] (what other devices found) and
//! [PeopleController::scan] (what this one finds).
//!
//! A face record is written when its photo is analysed or its faces are matched. A person's
//! fields are each written on their own: a scan only ever sets `cluster`, and a rename, hide,
//! merge or cover only the fields it changes, so edits on two devices never undo each other.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::faces::*;
use super::faces_projection::{face_payload_rows, faces_index, people_records};
use super::library::PhotoLibrary;
use super::library_job::LibraryWork;
use super::model::{LibraryRef, Photo};
use super::record::{create_faces_op, delete_faces_op};
use bunkerli_app::files::IndexEdits;
use bunkerli_core::tree::node::EntryKind;
use bunkerli_core::tree::photo_index::now_ms;
use bunkerli_app::jobs::{ActivityProgress, BoxFuture, CancelToken, JobRun, Listeners, Listening, WorkUnit};
use bunkerli_app::synced_settings::SyncedSettings;
use bunkerli_app::vault::VaultApp;

/// One face as the index keeps it: where it is and who it was matched to. The vector stays in the
/// face record; the index is what every screen reads.
#[derive(Clone, Debug, PartialEq)]
pub struct IndexedFace {
    pub face_box: FaceBox,
    pub quality: Option<f64>,
    pub person_id: Option<String>,
}

#[derive(Clone, Debug)]
struct PhotoFaces {
    /// The face record's fingerprint when it was read, or none while this device's own write of
    /// it has not been confirmed yet (the next sync supplies it without a re-read).
    hash: Option<String>,
    /// The key of the face record in the faces index.
    rkey: Option<String>,
    model: String,
    faces: Vec<IndexedFace>,
    /// Whether some faces still have to be matched to people.
    unassigned: bool,
    /// The people attributed to the photo without a face.
    attributed: Vec<String>,
    /// False while the record only holds attributions and a scan has not looked at the photo.
    analysed: bool,
}

impl PhotoFaces {
    fn of(hash: Option<String>, file: &FaceFile, rkey: Option<String>) -> PhotoFaces {
        PhotoFaces {
            hash,
            rkey,
            model: file.model.clone(),
            faces: file.faces.iter().map(|f| IndexedFace { face_box: f.face_box, quality: f.quality, person_id: f.person_id.clone() }).collect(),
            unassigned: file.has_unassigned(),
            attributed: file.attributed.clone(),
            analysed: file.analysed(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PersonSummary {
    pub person: Person,
    pub photos: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanProgress {
    pub library: String,
    pub done: usize,
    pub total: usize,
    pub faces: usize,
}

/// One face the operating system found (Vision, through `FaceAnalyzer.swift`).
#[derive(Clone, Debug)]
pub struct DetectedFace {
    pub face_box: FaceBox,
    pub quality: Option<f64>,
    /// How far the face is turned from the camera, in radians, when Vision says.
    pub yaw: Option<f64>,
    pub embedding: Vec<f32>,
}

#[derive(Clone, Debug)]
pub struct FaceAnalysis {
    /// The embedder that made the vectors.
    pub model: String,
    pub width: i64,
    pub height: i64,
    pub faces: Vec<DetectedFace>,
}

impl FaceAnalysis {
    /// The faces worth keeping under `profile`: large enough, sharp enough and not in profile.
    pub fn usable(&self, profile: &FaceModelProfile) -> Vec<DetectedFace> {
        self.faces.iter().filter(|f| f.face_box.w >= profile.min_face_width && f.quality.unwrap_or(1.0) >= profile.min_quality && f.yaw.is_none_or(|y| y.abs() < 1.05)).cloned().collect()
    }

    /// The face record of what was found, none of it matched yet.
    pub fn face_file(&self, source: &str) -> FaceFile {
        let profile = FaceModelProfile::of(&self.model);
        FaceFile {
            model: self.model.clone(),
            width: self.width,
            height: self.height,
            source: source.into(),
            faces: self.usable(&profile).into_iter().map(|f| FaceRecord { face_box: f.face_box, quality: f.quality, embedding: f.embedding, person_id: None }).collect(),
            attributed: Vec::new(),
        }
    }
}

/// What finds faces on this device: the platform's.
pub trait FaceAnalyzer: Send + Sync {
    /// The embedder in use, or none when this device cannot analyse faces.
    fn model(&self) -> Option<String>;
    /// The faces in the picture at `path`, or in the encoded picture `bytes` when given. Slow.
    fn analyze(&self, path: Option<String>, bytes: Option<Vec<u8>>, max_side: u32) -> Option<FaceAnalysis>;
}

#[derive(Default)]
struct State {
    persons: HashMap<String, Person>,
    photos: HashMap<String, PhotoFaces>,
    loaded: bool,
    syncing: bool,
    sync_progress: Option<(usize, usize)>,
    scan_progress: Option<ScanProgress>,
    people: Option<Vec<PersonSummary>>,
    hidden: Option<Vec<PersonSummary>>,
    groups: Option<Arc<HashMap<String, Vec<String>>>>,
    /// Bumped whenever the cached lists are dropped, so a list worked out before a change is not
    /// stored after it.
    version: u64,
    /// People this device wrote whose edits have not reached the local head yet, with the
    /// operations carrying them: a read of the people index does not have them.
    unapplied: HashMap<String, (Person, Vec<String>)>,
}

impl State {
    fn unapplied(&mut self, person: &Person, ops: &[String]) {
        let entry = self.unapplied.entry(person.id.clone()).or_insert_with(|| (person.clone(), Vec::new()));
        entry.0 = person.clone();
        entry.1.extend(ops.iter().cloned());
    }
}

pub struct PeopleController {
    app: Arc<VaultApp>,
    pub lib: LibraryRef,
    synced: Arc<SyncedSettings>,
    state: Mutex<State>,
    listeners: Arc<Listeners>,
    notify_pending: AtomicBool,
    cache_file: PathBuf,
    cache_scheduled: AtomicBool,
    cache_lock: Mutex<()>,
    sync_lock: tokio::sync::Mutex<()>,
    sync_again: AtomicBool,
    sync_requests: AtomicU64,
    synced_through: AtomicU64,
    watching: Mutex<Vec<bunkerli_store::Subscription>>,
    watch_cancel: Mutex<Option<Arc<CancelToken>>>,
    disposed: AtomicBool,
    me: std::sync::Weak<PeopleController>,
}

fn lib_key(lib: &LibraryRef) -> String {
    lib.root.join("/")
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl PeopleController {
    pub fn new(app: Arc<VaultApp>, synced: Arc<SyncedSettings>, lib: LibraryRef) -> Arc<PeopleController> {
        let safe: String = lib.id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
        let cache_file = app.session.dir.join(format!("people_{safe}.json"));
        let controller = Arc::new_cyclic(|me| PeopleController {
            app,
            lib,
            synced: synced.clone(),
            state: Mutex::new(State::default()),
            listeners: Listeners::new(),
            notify_pending: AtomicBool::new(false),
            cache_file,
            cache_scheduled: AtomicBool::new(false),
            cache_lock: Mutex::new(()),
            sync_lock: tokio::sync::Mutex::new(()),
            sync_again: AtomicBool::new(false),
            sync_requests: AtomicU64::new(0),
            synced_through: AtomicU64::new(0),
            watching: Mutex::new(Vec::new()),
            watch_cancel: Mutex::new(None),
            disposed: AtomicBool::new(false),
            me: me.clone(),
        });
        let weak = Arc::downgrade(&controller);
        synced.settings.add_listener(move || {
            if let Some(me) = weak.upgrade() {
                me.visibility_changed();
            }
        });
        controller
    }

    pub fn listen(&self, f: bunkerli_app::jobs::Callback) -> Listening {
        self.listeners.add(f)
    }

    fn people_path(&self) -> Vec<String> {
        let mut path = self.lib.root.clone();
        path.push(PEOPLE_FOLDER.into());
        path
    }

    /// How many photos a person needs to be listed, unless shown by hand (this library's synced
    /// setting).
    pub fn minimum_appearances(&self) -> i64 {
        self.synced.settings.value().people_minimum_appearances.get(&self.lib.id).map(|s| s.value).unwrap_or(0)
    }

    pub async fn set_minimum_appearances(&self, value: i64) -> Result<(), String> {
        if value < 0 {
            return Err(format!("{value} is not a number of photos"));
        }
        let (id, synced) = (self.lib.id.clone(), self.synced.clone());
        tokio::task::spawn_blocking(move || {
            synced.update(|s, stamp| {
                let mut next = s.clone();
                next.people_minimum_appearances.insert(id, stamp.of(value));
                next
            })
        })
        .await
        .map_err(err)?
        .map_err(err)?;
        self.visibility_changed();
        Ok(())
    }

    fn visibility_changed(&self) {
        {
            let mut s = self.state.lock().unwrap();
            s.people = None;
            s.hidden = None;
            s.version += 1;
        }
        self.notify();
    }

    pub fn is_hidden(&self, person: &Person) -> bool {
        person.hidden || (!person.shown && (self.photo_count_of(&person.id) as i64) < self.minimum_appearances())
    }

    pub fn loaded(&self) -> bool {
        self.state.lock().unwrap().loaded
    }

    pub fn syncing(&self) -> bool {
        self.state.lock().unwrap().syncing
    }

    /// How far a sync has got reading face records: done and total.
    pub fn sync_progress(&self) -> Option<(usize, usize)> {
        self.state.lock().unwrap().sync_progress
    }

    pub fn scan_progress(&self) -> Option<ScanProgress> {
        self.state.lock().unwrap().scan_progress.clone()
    }

    /// Photos whose faces have been looked for, by any device.
    pub fn analysed_photos(&self) -> usize {
        self.state.lock().unwrap().photos.len()
    }

    pub fn is_analysed(&self, photo_id: &str) -> bool {
        self.state.lock().unwrap().photos.get(photo_id).is_some_and(|p| p.analysed)
    }

    /// The people to show: not merged away, not hidden, the named first, then most photos first.
    pub fn people(&self) -> Vec<PersonSummary> {
        let version = {
            let s = self.state.lock().unwrap();
            if let Some(people) = s.people.clone() {
                return people;
            }
            s.version
        };
        let people = self.summaries(false);
        let mut s = self.state.lock().unwrap();
        if s.version == version {
            s.people = Some(people.clone());
        }
        people
    }

    pub fn hidden_people(&self) -> Vec<PersonSummary> {
        let version = {
            let s = self.state.lock().unwrap();
            if let Some(hidden) = s.hidden.clone() {
                return hidden;
            }
            s.version
        };
        let hidden = self.summaries(true);
        let mut s = self.state.lock().unwrap();
        if s.version == version {
            s.hidden = Some(hidden.clone());
        }
        hidden
    }

    pub fn photo_count_of(&self, person_id: &str) -> usize {
        self.group_map().get(person_id).map_or(0, Vec::len)
    }

    /// The ids of the photos `person_id` (and anyone merged into them) appears in.
    pub fn photo_ids_of(&self, person_id: &str) -> Vec<String> {
        self.group_map().get(person_id).cloned().unwrap_or_default()
    }

    /// `photos` that `person_id` appears in, in their order.
    pub fn photos_of(&self, person_id: &str, photos: &[Arc<Photo>]) -> Vec<Arc<Photo>> {
        let ids: HashSet<String> = self.photo_ids_of(person_id).into_iter().collect();
        photos.iter().filter(|p| p.record_id().is_some_and(|id| ids.contains(id))).cloned().collect()
    }

    fn group_map(&self) -> Arc<HashMap<String, Vec<String>>> {
        let mut s = self.state.lock().unwrap();
        if let Some(groups) = &s.groups {
            return groups.clone();
        }
        let mut groups: HashMap<String, HashSet<String>> = HashMap::new();
        for (photo, entry) in &s.photos {
            for id in entry.faces.iter().filter_map(|f| f.person_id.as_ref()).chain(&entry.attributed) {
                groups.entry(resolve_person(id, &s.persons)).or_default().insert(photo.clone());
            }
        }
        let groups: Arc<HashMap<String, Vec<String>>> = Arc::new(groups.into_iter().map(|(k, v)| (k, v.into_iter().collect())).collect());
        s.groups = Some(groups.clone());
        groups
    }

    fn summaries(&self, hidden: bool) -> Vec<PersonSummary> {
        let persons: Vec<Person> = {
            let s = self.state.lock().unwrap();
            s.persons.values().filter(|p| resolve_person(&p.id, &s.persons) == p.id).cloned().collect()
        };
        let mut result: Vec<PersonSummary> = persons
            .into_iter()
            .filter(|p| self.is_hidden(p) == hidden)
            .filter_map(|person| {
                let photos = self.photo_count_of(&person.id);
                (photos > 0).then_some(PersonSummary { person, photos })
            })
            .collect();
        result.sort_by(|a, b| {
            b.person
                .is_named()
                .cmp(&a.person.is_named())
                .then(b.photos.cmp(&a.photos))
                .then_with(|| a.person.name.clone().unwrap_or_default().cmp(&b.person.name.clone().unwrap_or_default()))
                .then_with(|| a.person.id.cmp(&b.person.id))
        });
        result
    }

    pub fn person_by_id(&self, id: &str) -> Option<Person> {
        let s = self.state.lock().unwrap();
        s.persons.get(&resolve_person(id, &s.persons)).cloned()
    }

    /// The face People shows for `person` and where it is in its photo: the cover someone chose,
    /// else `newest_cover` of their faces in the photos `rank` knows (how new each is, lower is
    /// newer), else the stored cover.
    pub fn shown_cover(&self, person: &Person, rank: impl Fn(&str) -> Option<usize>) -> Option<(PersonCover, IndexedFace)> {
        let photos = self.photo_ids_of(&person.id);
        let s = self.state.lock().unwrap();
        let face_of = |c: &PersonCover| s.photos.get(&c.photo)?.faces.get(c.face as usize).cloned();
        if let Some(cover) = person.cover.as_ref().filter(|c| c.chosen) {
            if let Some(face) = face_of(cover) {
                return Some((cover.clone(), face));
            }
        }
        let mut candidates = Vec::new();
        for photo in &photos {
            let (Some(rank), Some(entry)) = (rank(photo), s.photos.get(photo)) else { continue };
            for (i, face) in entry.faces.iter().enumerate() {
                if face.person_id.as_ref().is_some_and(|id| resolve_person(id, &s.persons) == person.id) {
                    candidates.push((rank, PersonCover { photo: photo.clone(), face: i as i64, score: PersonCover::score_of(&face.face_box, face.quality), chosen: false }));
                }
            }
        }
        let cover = newest_cover(&candidates).or_else(|| person.cover.clone())?;
        let face = face_of(&cover)?;
        Some((cover, face))
    }

    /// The people in every one of the photos `photo_ids`, by a face or an attribution.
    pub fn people_in_all(&self, photo_ids: &[&str]) -> HashSet<String> {
        let s = self.state.lock().unwrap();
        let in_photo = |id: &str| -> HashSet<String> {
            s.photos.get(id).map_or_else(HashSet::new, |e| e.faces.iter().filter_map(|f| f.person_id.as_ref()).chain(&e.attributed).map(|p| resolve_person(p, &s.persons)).collect())
        };
        let Some((first, rest)) = photo_ids.split_first() else { return HashSet::new() };
        rest.iter().fold(in_photo(first), |all, id| {
            let here = in_photo(id);
            all.into_iter().filter(|p| here.contains(p)).collect()
        })
    }

    /// The faces found in the photo `photo_id`, with who each was matched to.
    pub fn faces_in(&self, photo_id: &str) -> Vec<IndexedFace> {
        self.state.lock().unwrap().photos.get(photo_id).map(|p| p.faces.clone()).unwrap_or_default()
    }

    /// Something changed: the lists are worked out again, the cache is written within ten
    /// seconds, and listeners hear at once with `now`, else within 400 ms.
    fn changed(&self, now: bool) {
        if self.disposed.load(Ordering::SeqCst) {
            return;
        }
        {
            let mut s = self.state.lock().unwrap();
            s.people = None;
            s.hidden = None;
            s.groups = None;
            s.version += 1;
        }
        self.schedule_cache();
        if now {
            self.notify_pending.store(false, Ordering::SeqCst);
            self.notify();
            return;
        }
        if self.notify_pending.swap(true, Ordering::SeqCst) {
            return;
        }
        let weak = self.me.clone();
        bunkerli_core::blobs::runtime().spawn(async move {
            tokio::time::sleep(Duration::from_millis(400)).await;
            if let Some(me) = weak.upgrade() {
                if me.notify_pending.swap(false, Ordering::SeqCst) {
                    me.notify();
                }
            }
        });
    }

    fn notify(&self) {
        if !self.disposed.load(Ordering::SeqCst) {
            self.listeners.notify();
        }
    }

    // --- local cache ---------------------------------------------------------------------------

    fn schedule_cache(&self) {
        if self.cache_scheduled.swap(true, Ordering::SeqCst) {
            return;
        }
        let weak = self.me.clone();
        bunkerli_core::blobs::runtime().spawn(async move {
            tokio::time::sleep(Duration::from_secs(10)).await;
            if let Some(me) = weak.upgrade() {
                let _ = tokio::task::spawn_blocking(move || me.flush_cache()).await;
            }
        });
    }

    /// Writes the cache now if something changed since it was last written.
    pub fn flush_cache(&self) {
        if !self.cache_scheduled.swap(false, Ordering::SeqCst) {
            return;
        }
        let _one = self.cache_lock.lock().unwrap();
        let text = self.encode_cache();
        let part = self.cache_file.with_extension("json.part");
        if let Err(e) = std::fs::write(&part, text).and_then(|()| std::fs::rename(&part, &self.cache_file)) {
            log::warn!("{}: could not write the people cache: {e}", self.lib.name);
        }
    }

    fn encode_cache(&self) -> String {
        let s = self.state.lock().unwrap();
        let people: serde_json::Map<String, Value> = s.persons.iter().map(|(id, p)| (id.clone(), json!({"j": p.encode()}))).collect();
        let photos: serde_json::Map<String, Value> = s
            .photos
            .iter()
            .map(|(id, e)| {
                let mut m = serde_json::Map::new();
                if let Some(h) = &e.hash {
                    m.insert("h".into(), json!(h));
                }
                if let Some(k) = &e.rkey {
                    m.insert("k".into(), json!(k));
                }
                m.insert("m".into(), json!(e.model));
                if e.unassigned {
                    m.insert("u".into(), json!(1));
                }
                if !e.attributed.is_empty() {
                    m.insert("a".into(), json!(e.attributed));
                }
                if !e.analysed {
                    m.insert("n".into(), json!(1));
                }
                let faces: Vec<Value> = e
                    .faces
                    .iter()
                    .map(|f| {
                        let mut row = f.face_box.to_json().as_array().cloned().unwrap_or_default();
                        row.push(json!(f.quality));
                        row.push(json!(f.person_id));
                        Value::Array(row)
                    })
                    .collect();
                m.insert("f".into(), Value::Array(faces));
                (id.clone(), Value::Object(m))
            })
            .collect();
        json!({"v": 2, "people": people, "photos": photos}).to_string()
    }

    /// Reads the cache written by an earlier run, once.
    pub fn ensure_loaded(&self) {
        if self.state.lock().unwrap().loaded {
            return;
        }
        let read = (|| -> Option<(HashMap<String, Person>, HashMap<String, PhotoFaces>)> {
            let json: Value = serde_json::from_slice(&std::fs::read(&self.cache_file).ok()?).ok()?;
            if json["v"].as_i64() != Some(2) {
                return None;
            }
            let (mut persons, mut photos) = (HashMap::new(), HashMap::new());
            for (id, v) in json["people"].as_object()? {
                let Some(person) = v["j"].as_str().and_then(Person::try_decode) else { continue };
                persons.insert(id.clone(), person);
            }
            for (id, m) in json["photos"].as_object()? {
                let faces = m["f"]
                    .as_array()?
                    .iter()
                    .filter_map(|f| {
                        let a = f.as_array()?;
                        Some(IndexedFace { face_box: FaceBox::from_json(&Value::Array(a.get(..4)?.to_vec()))?, quality: a.get(4).and_then(Value::as_f64), person_id: a.get(5).and_then(Value::as_str).map(String::from) })
                    })
                    .collect();
                photos.insert(id.clone(), PhotoFaces { hash: m["h"].as_str().map(String::from), rkey: m["k"].as_str().map(String::from), model: m["m"].as_str()?.into(), faces,
                    unassigned: m["u"].as_i64() == Some(1),
                    attributed: m["a"].as_array().map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect()).unwrap_or_default(),
                    analysed: m["n"].as_i64() != Some(1),
                });
            }
            Some((persons, photos))
        })();
        {
            let mut s = self.state.lock().unwrap();
            if let Some((persons, photos)) = read {
                s.persons = persons;
                s.photos = photos;
            } else if self.cache_file.exists() {
                log::warn!("could not read the {} people cache", self.lib.name);
            }
            s.loaded = true;
        }
        self.changed(true);
    }

    // --- sync ----------------------------------------------------------------------------------

    /// Brings what other devices wrote (new people, new or changed face records) into this one.
    /// Only files whose hash changed are read. A caller that finds a sync running waits for it,
    /// and syncs again after it unless a sync that began after the call has finished meanwhile.
    /// Returns false if it was cut short by `cancel`.
    pub async fn sync(&self, cancel: Option<Arc<CancelToken>>) -> bool {
        if self.disposed.load(Ordering::SeqCst) || cancel.as_ref().is_some_and(|c| c.is_cancelled()) {
            return false;
        }
        self.follow_changes();
        let wanted = self.sync_requests.fetch_add(1, Ordering::SeqCst) + 1;
        let _one = match self.sync_lock.try_lock() {
            Ok(one) => one,
            Err(_) => {
                let one = self.sync_lock.lock().await;
                if self.synced_through.load(Ordering::SeqCst) >= wanted {
                    return true;
                }
                if self.disposed.load(Ordering::SeqCst) || cancel.as_ref().is_some_and(|c| c.is_cancelled()) {
                    return false;
                }
                one
            }
        };
        let through = self.sync_requests.load(Ordering::SeqCst);
        let me = self.me.upgrade().expect("alive while syncing");
        let _ = tokio::task::spawn_blocking(move || me.ensure_loaded()).await;
        {
            let mut s = self.state.lock().unwrap();
            s.syncing = true;
        }
        self.notify();
        let cancel = cancel.unwrap_or_else(CancelToken::new);
        let result = async {
            self.sync_people(&cancel).await?;
            self.sync_faces(&cancel).await
        }
        .await;
        {
            let mut s = self.state.lock().unwrap();
            s.syncing = false;
            s.sync_progress = None;
        }
        self.schedule_cache();
        self.notify();
        if result.is_ok() || !cancel.is_cancelled() {
            self.synced_through.fetch_max(through, Ordering::SeqCst);
        }
        match result {
            Ok(()) => true,
            Err(_) if cancel.is_cancelled() => false,
            Err(e) => {
                log::info!("{}: could not refresh people, using what this device has: {e}", self.lib.name);
                true
            }
        }
    }

    /// Takes the people from the people index as this device has it (with its own edits not yet
    /// sent), after moving any left in the old `.people` folder into it. People this device wrote
    /// whose edits are not in the index yet stay as written.
    async fn sync_people(&self, cancel: &Arc<CancelToken>) -> Result<(), String> {
        let migrated = self.migrate_files(cancel).await?;
        let applied = self.applied_people()?;
        let lib = lib_key(&self.lib);
        let records = self.app.store.read(|db| people_records(db, &lib)).map_err(err)?;
        let mut persons: HashMap<String, Person> = records.iter().filter_map(Person::from_record).map(|p| (p.id.clone(), p)).collect();
        for person in migrated {
            persons.entry(person.id.clone()).or_insert(person);
        }
        {
            let mut s = self.state.lock().unwrap();
            s.unapplied.retain(|id, (_, ops)| applied.get(id) != Some(ops));
            for (id, (person, _)) in &s.unapplied {
                persons.insert(id.clone(), person.clone());
            }
            s.persons = persons;
        }
        self.changed(false);
        Ok(())
    }

    /// The people of `unapplied` whose operations have all reached the local head (or never
    /// will: failed, or gone), with those operations. Asked before the people index is read, so
    /// the read has their edits.
    fn applied_people(&self) -> Result<HashMap<String, Vec<String>>, String> {
        let pending: Vec<(String, Vec<String>)> = self.state.lock().unwrap().unapplied.iter().map(|(id, (_, ops))| (id.clone(), ops.clone())).collect();
        if pending.is_empty() {
            return Ok(HashMap::new());
        }
        let ids: Vec<String> = pending.iter().flat_map(|(_, ops)| ops.iter().cloned()).collect::<HashSet<_>>().into_iter().collect();
        let waiting: HashSet<String> = self.app.queue.infos(&ids).map_err(err)?.into_iter().filter(|op| op.steps_done == 0 && op.state != "failed").map(|op| op.id).collect();
        Ok(pending.into_iter().filter(|(_, ops)| !ops.iter().any(|op| waiting.contains(op))).collect())
    }

    /// Moves the people in the `.people` folder (a JSON file each, before `.people.v1`) into the
    /// people index and deletes the folder, as one version. A person the index already has stays
    /// as it is. Each person's file is read with the versions of it that lost to another
    /// device's write (and any conflicted copy), and a name, merge or chosen cover found only
    /// there is kept. Returns the people moved.
    async fn migrate_files(&self, cancel: &Arc<CancelToken>) -> Result<Vec<Person>, String> {
        let (session, app, path) = (self.app.session.clone(), self.app.clone(), self.people_path());
        let files = tokio::task::spawn_blocking(move || -> Result<Vec<(String, Option<u64>)>, String> {
            let Some(root) = app.local_root().map_err(err)? else { return Ok(Vec::new()) };
            let engine = session.engine();
            let Some(folder) = engine.lookup_path(&root, &path).map_err(err)?.filter(|e| e.kind == EntryKind::Dir) else { return Ok(Vec::new()) };
            let mut files = Vec::new();
            for entry in engine.read_dir(&folder.hash).map_err(err)? {
                if entry.kind != EntryKind::File || !entry.name.ends_with(".json") || bunkerli_core::roots::placeholder::is_placeholder(&entry.hash) {
                    continue;
                }
                let shown = entry.name.strip_suffix(".json").is_some_and(|id| !id.contains(' '));
                files.push((entry.hash.clone(), if shown { Some(u64::MAX) } else { entry.modified }));
                files.extend(entry.conflicts.iter().map(|v| (v.hash.clone(), v.modified)));
            }
            Ok(files)
        })
        .await
        .map_err(err)??;
        if files.is_empty() {
            if self.app.lookup_local(&self.people_path()).await.map_err(err)?.is_some() {
                self.app.delete_across(&[(self.lib.root.clone(), vec![PEOPLE_FOLDER.into()])], &[]).map_err(err)?;
            }
            return Ok(Vec::new());
        }
        let texts = self.read_texts(files.iter().map(|(h, _)| h.clone()).collect(), cancel).await?;
        let mut versions: HashMap<String, Vec<(Option<u64>, Person)>> = HashMap::new();
        for ((_, at), text) in files.iter().zip(texts) {
            if let Some(person) = Person::try_decode(&text) {
                versions.entry(person.id.clone()).or_default().push((*at, person));
            }
        }
        let people: Vec<Person> = versions.into_values().map(|mut found| {
            found.sort_by(|a, b| b.0.cmp(&a.0));
            let mut person = found[0].1.clone();
            let others = || found.iter().skip(1).map(|(_, p)| p);
            if !person.is_named() {
                person.name = others().find(|p| p.is_named()).and_then(|p| p.name.clone());
            }
            if person.merged_into.is_none() {
                person.merged_into = others().find_map(|p| p.merged_into.clone());
            }
            if !person.cover.as_ref().is_some_and(|c| c.chosen) {
                if let Some(chosen) = others().find_map(|p| p.cover.clone().filter(|c| c.chosen)) {
                    person.cover = Some(chosen);
                }
            }
            person
        }).collect();
        let ops = people.iter().map(create_person_op).collect();
        self.app
            .delete_across(&[(self.lib.root.clone(), vec![PEOPLE_FOLDER.into()])], &[IndexEdits { index_path: self.lib.people_index(), ops }])
            .map_err(err)?;
        log::info!("{}: moved {} people from the people folder into the people index", self.lib.name, people.len());
        Ok(people)
    }

    async fn read_texts(&self, hashes: Vec<String>, cancel: &Arc<CancelToken>) -> Result<Vec<String>, String> {
        if hashes.is_empty() {
            return Ok(Vec::new());
        }
        let (previews, op) = (self.app.previews.clone(), cancel.op());
        let together = {
            let (previews, op, hashes) = (previews.clone(), op.clone(), hashes.clone());
            tokio::task::spawn_blocking(move || previews.read_small_files(&hashes, &op)).await.map_err(err)?
        };
        match together {
            Ok(bytes) => return Ok(bytes.into_iter().map(|b| String::from_utf8_lossy(&b).into_owned()).collect()),
            Err(bunkerli_crypto::Error::Cancelled) => return Err("cancelled".into()),
            Err(e @ bunkerli_crypto::Error::Network(_)) => return Err(e.to_string()),
            Err(e) => log::warn!("{}: a people metadata batch was unreadable; retrying its files separately: {e}", self.lib.name),
        }
        let mut texts = Vec::with_capacity(hashes.len());
        for hash in hashes {
            let (previews, op) = (previews.clone(), op.clone());
            let read = tokio::task::spawn_blocking(move || previews.read_small_file(&hash, &op)).await.map_err(err)?;
            match read {
                Ok(bytes) => texts.push(String::from_utf8_lossy(&bytes).into_owned()),
                Err(bunkerli_crypto::Error::Cancelled) => return Err("cancelled".into()),
                Err(e @ bunkerli_crypto::Error::Network(_)) => return Err(e.to_string()),
                Err(e) => {
                    log::warn!("{}: could not read a people file: {e}", self.lib.name);
                    texts.push(String::new());
                }
            }
        }
        Ok(texts)
    }

    fn payloads(&self, photos: &[String]) -> Result<HashMap<String, (String, String, Vec<u8>)>, String> {
        let lib = lib_key(&self.lib);
        let mut out = HashMap::new();
        for chunk in photos.chunks(500) {
            out.extend(self.app.store.read(|db| face_payload_rows(db, &lib, chunk)).map_err(err)?);
        }
        Ok(out)
    }

    async fn sync_faces(&self, cancel: &Arc<CancelToken>) -> Result<(), String> {
        let lib = lib_key(&self.lib);
        let rows = self.app.store.read(|db| faces_index(db, &lib)).map_err(err)?;
        let mut listed = HashSet::new();
        let mut to_read = Vec::new();
        {
            let mut s = self.state.lock().unwrap();
            for (photo, rkey, fp) in rows {
                listed.insert(photo.clone());
                match s.photos.get_mut(&photo) {
                    Some(known) if known.hash.is_none() => {
                        known.hash = Some(fp);
                        known.rkey = Some(rkey);
                    }
                    Some(known) if known.hash.as_ref() == Some(&fp) => known.rkey = Some(rkey),
                    _ => to_read.push(photo),
                }
            }
            s.sync_progress = Some((0, to_read.len()));
        }
        let mut done = 0;
        for chunk in to_read.chunks(500) {
            if cancel.is_cancelled() {
                return Err("cancelled".into());
            }
            let reads = self.payloads(chunk)?;
            {
                let mut s = self.state.lock().unwrap();
                for photo in chunk {
                    if let Some((key, fp, payload)) = reads.get(photo) {
                        if let Some(file) = FaceFile::try_decode_bytes(payload) {
                            s.photos.insert(photo.clone(), PhotoFaces::of(Some(fp.clone()), &file, Some(key.clone())));
                        }
                    }
                    done += 1;
                    s.sync_progress = Some((done, to_read.len()));
                }
            }
            self.changed(false);
            tokio::task::yield_now().await;
        }
        {
            let mut s = self.state.lock().unwrap();
            s.photos.retain(|photo, e| listed.contains(photo) || e.hash.is_none());
        }
        self.changed(true);
        Ok(())
    }

    /// Syncs again whenever the people index, the faces index or the old people folder changes.
    fn follow_changes(&self) {
        let mut watching = self.watching.lock().unwrap();
        if !watching.is_empty() || self.disposed.load(Ordering::SeqCst) {
            return;
        }
        let cancel = CancelToken::new();
        *self.watch_cancel.lock().unwrap() = Some(cancel.clone());
        let lib = lib_key(&self.lib);
        let deps = vec![
            bunkerli_store::Dep::Tree { root: "vault".into(), path: self.people_path() },
            bunkerli_store::Dep::Table { table: "p_photo_faces_version".into(), range: bunkerli_store::KeyRange { from: Some(lib.clone()), to: Some(lib.clone()) } },
            bunkerli_store::Dep::Table { table: "p_photo_people_version".into(), range: bunkerli_store::KeyRange { from: Some(lib.clone()), to: Some(lib) } },
        ];
        let weak = self.me.clone();
        watching.push(self.app.store.subscribe(deps, move || {
            let Some(me) = weak.upgrade() else { return };
            if cancel.is_cancelled() {
                return;
            }
            if me.sync_again.swap(true, Ordering::SeqCst) {
                return;
            }
            let cancel = cancel.clone();
            bunkerli_core::blobs::runtime().spawn(async move {
                me.sync_again.store(false, Ordering::SeqCst);
                me.sync(Some(cancel)).await;
            });
        }));
    }

    /// Stops following remote changes (People turned off); a later sync follows them again.
    pub fn pause(&self) {
        if let Some(cancel) = self.watch_cancel.lock().unwrap().take() {
            cancel.cancel();
        }
        self.watching.lock().unwrap().clear();
    }

    // --- scan ----------------------------------------------------------------------------------

    fn needs_faces(&self, photo: &Photo, stale_model: Option<&str>, photos: &HashMap<String, PhotoFaces>) -> bool {
        let Some(id) = photo.record_id() else { return false };
        !photo.is_video()
            && !photo.is_pending()
            && photo.thumb.as_ref().and_then(|t| t.hash.as_ref()).is_some()
            && match photos.get(id) {
                None => true,
                Some(known) => !known.analysed || stale_model.is_some_and(|m| known.model != m),
            }
    }

    /// Photos of `photos` a scan has not analysed yet: pictures with a thumbnail on the server and
    /// no face record; with `stale_model`, also those whose record came from another model.
    pub fn pending_in(&self, photos: &[Arc<Photo>], stale_model: Option<&str>) -> Vec<Arc<Photo>> {
        let s = self.state.lock().unwrap();
        photos.iter().filter(|p| self.needs_faces(p, stale_model, &s.photos)).cloned().collect()
    }

    /// How many photos still wait to be looked at. Not cheap: call off the main thread.
    pub fn backlog(&self, photos: &[Arc<Photo>]) -> usize {
        let s = self.state.lock().unwrap();
        photos.iter().filter(|p| self.needs_faces(p, None, &s.photos)).count()
    }

    fn record_keys(photos: &[Arc<Photo>]) -> HashMap<String, String> {
        photos.iter().filter_map(|p| Some((p.record_id()?.to_string(), p.record.as_ref()?.key.clone()))).collect()
    }

    /// What is left to do without analysing anything: photos with no compatible face record,
    /// records found at import still to be matched, and records under the wrong key or of
    /// photos that are gone.
    pub async fn catch_up_backlog(&self, photos: &[Arc<Photo>], model: &str, cancel: &Arc<CancelToken>) -> Result<i64, String> {
        if !self.sync(Some(cancel.clone())).await && !cancel.is_cancelled() {
            self.sync(Some(cancel.clone())).await;
        }
        if cancel.is_cancelled() {
            return Err("cancelled".into());
        }
        let pending = self.pending_in(photos, Some(model)).len();
        let s = self.state.lock().unwrap();
        let matchable = s.photos.values().filter(|f| f.unassigned && f.model == model).count();
        let keys = Self::record_keys(photos);
        let upkeep = if keys.is_empty() {
            0
        } else {
            s.photos.iter().filter(|(id, e)| e.hash.is_some() && e.rkey.is_some() && keys.get(*id) != e.rkey.as_ref()).count()
        };
        Ok((pending + matchable + upkeep) as i64)
    }

    /// What keeps the faces index in step with the library: a record whose photo's key changed
    /// moves to the new key, and one whose photo is gone is deleted.
    fn maintenance_ops(&self, keys: &HashMap<String, String>) -> Result<Vec<Value>, String> {
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let moves: Vec<String> = {
            let s = self.state.lock().unwrap();
            s.photos.iter().filter(|(id, e)| e.hash.is_some() && e.rkey.is_some() && keys.get(*id).is_some_and(|k| Some(k) != e.rkey.as_ref())).map(|(id, _)| id.clone()).collect()
        };
        let reads = self.payloads(&moves)?;
        let mut ops = Vec::new();
        let mut s = self.state.lock().unwrap();
        for id in moves {
            let Some((key, _, payload)) = reads.get(&id) else { continue };
            let to = &keys[&id];
            ops.push(delete_faces_op(key));
            ops.push(delete_faces_op(to));
            ops.push(create_faces_op(to, payload));
            if let Some(entry) = s.photos.get_mut(&id) {
                entry.rkey = Some(to.clone());
            }
        }
        let gone: Vec<(String, String)> = s.photos.iter().filter(|(id, e)| !keys.contains_key(*id) && e.hash.is_some()).filter_map(|(id, e)| Some((id.clone(), e.rkey.clone()?))).collect();
        for (id, rkey) in gone {
            ops.push(delete_faces_op(&rkey));
            s.photos.remove(&id);
        }
        Ok(ops)
    }

    /// `analysed`'s faces matched to people, in place in the clusterer's people.
    fn match_faces(photo: &str, analysed: &FaceFile, clusterer: &mut FaceClusterer) -> FaceFile {
        let faces = analysed
            .faces
            .iter()
            .enumerate()
            .map(|(i, face)| {
                if face.person_id.is_some() {
                    return face.clone();
                }
                let cover = PersonCover { photo: photo.into(), face: i as i64, score: PersonCover::score_of(&face.face_box, face.quality), chosen: false };
                let assignment = clusterer.assign(&face.embedding, cover);
                face.with_person(Some(assignment.person))
            })
            .collect();
        FaceFile { faces, ..analysed.clone() }
    }

    /// Queues `file` as `photo`'s face record, replacing any but keeping the people attributed to
    /// the photo, and records it in the index.
    fn queue(&self, photo: &str, file: &FaceFile, keys: &HashMap<String, String>, ops: &mut Vec<Value>) {
        let Some(key) = keys.get(photo) else { return };
        let mut s = self.state.lock().unwrap();
        let file = &FaceFile { attributed: s.photos.get(photo).map(|p| p.attributed.clone()).unwrap_or_default(), ..file.clone() };
        if let Some(previous) = s.photos.get(photo).and_then(|p| p.rkey.clone()) {
            if previous != *key {
                ops.push(delete_faces_op(&previous));
            }
        }
        ops.push(delete_faces_op(key));
        ops.push(create_faces_op(key, &file.encode_bytes()));
        s.photos.insert(photo.into(), PhotoFaces::of(None, file, Some(key.clone())));
    }

    /// The faces in `photo`'s thumbnail, or none if it cannot be had now.
    async fn analyse(&self, photo: &Photo, cancel: &Arc<CancelToken>, model: &str, analyzer: &Arc<dyn FaceAnalyzer>) -> Result<Option<FaceFile>, String> {
        let Some(thumb) = photo.thumb.clone() else { return Ok(None) };
        let Some(hash) = thumb.hash.clone() else { return Ok(None) };
        let previews = self.app.previews.clone();
        let (path, op, analyzer) = (previews.preview_path_for(&hash, &thumb.name, false), cancel.op(), analyzer.clone());
        let analysis = tokio::task::spawn_blocking(move || -> Result<Option<FaceAnalysis>, bunkerli_crypto::Error> {
            if previews.preview_cached(&path) {
                return Ok(analyzer.analyze(Some(path.to_string_lossy().into_owned()), None, 1024));
            }
            let bytes = previews.read_small_file(&hash, &op)?;
            Ok(analyzer.analyze(None, Some(bytes), 1024))
        })
        .await
        .map_err(err)?
        .map_err(|e| match e {
            bunkerli_crypto::Error::Cancelled => "cancelled".to_string(),
            e => e.to_string(),
        })?;
        Ok(analysis.filter(|a| a.model == model).map(|a| a.face_file("thumb")))
    }

    /// Adds what the scan found since the last call to the pass's batch: the face records, and
    /// for each person it touched either the new person or their `cluster` field alone, so the
    /// pass never writes a name, merge or cover. `written` is each person as the pass last wrote
    /// them. Edits made meanwhile (a merge, a hide) are taken into the pass's copy first, so it
    /// stops matching faces to someone merged away.
    fn flush(&self, batch: &bunkerli_app::uploads::UploadBatch, ops: &mut Vec<Value>, touched: &mut HashSet<String>, people: &mut HashMap<String, Person>, written: &mut HashMap<String, Person>) -> Result<(), String> {
        let face_ops = std::mem::take(ops);
        let at = now_ms();
        let mut people_ops = Vec::new();
        let touched: Vec<String> = touched.drain().collect();
        {
            let s = self.state.lock().unwrap();
            for (id, person) in people.iter_mut() {
                let Some(now) = s.persons.get(id) else { continue };
                person.name = now.name.clone();
                person.hidden = now.hidden;
                person.shown = now.shown;
                person.merged_into = now.merged_into.clone();
                if now.cover.as_ref().is_some_and(|c| c.chosen) {
                    person.cover = now.cover.clone();
                }
            }
            for id in &touched {
                let Some(person) = people.get(id) else { continue };
                match written.get(id) {
                    None => people_ops.push(create_person_op(person)),
                    Some(before) => people_ops.extend(person_ops(before, person, at).into_iter().filter(|op| op["field"] == "cluster")),
                }
                written.insert(id.clone(), person.clone());
            }
        }
        let wrote = !face_ops.is_empty() || !people_ops.is_empty();
        if !face_ops.is_empty() {
            self.app.add_index_edits(batch, &IndexEdits { index_path: self.lib.faces_index(), ops: face_ops }).map_err(err)?;
        }
        let started = if people_ops.is_empty() { Vec::new() } else { self.app.start_index_edits(&self.lib.people_index(), &people_ops, Some(batch)).map_err(err)? };
        {
            let mut s = self.state.lock().unwrap();
            for id in touched {
                let Some(person) = people.get(&id) else { continue };
                let shown = s.persons.entry(id).or_insert_with(|| person.clone());
                shown.centroid = person.centroid.clone();
                shown.count = person.count;
                if !shown.cover.as_ref().is_some_and(|c| c.chosen) {
                    shown.cover = person.cover.clone();
                }
                let shown = shown.clone();
                if !started.is_empty() {
                    s.unapplied(&shown, &started);
                }
            }
        }
        if wrote {
            self.changed(false);
        }
        Ok(())
    }

    /// One pass over `library`: sync, then match faces that were found without a person (at
    /// import), then analyse photos nobody has, newest first. Each photo's result is added to one
    /// upload batch as soon as it is done (so the screens update), and the batch is committed as
    /// one version when the pass ends: a photo's face record and the people it touched land
    /// together or not at all. `should_continue` is asked between photos; with `reanalyse`,
    /// photos whose faces another model found are analysed again.
    pub async fn scan(&self, library: &Arc<PhotoLibrary>, run: &JobRun, analyzer: &Arc<dyn FaceAnalyzer>, reanalyse: bool) -> Result<(), String> {
        let cancel = run.cancel.clone();
        if !self.sync(Some(cancel.clone())).await && !cancel.is_cancelled() {
            self.sync(Some(cancel.clone())).await;
        }
        if cancel.is_cancelled() {
            return Ok(());
        }
        let Some(model) = analyzer.model() else {
            log::info!("this device cannot analyse faces");
            return Ok(());
        };
        let view = library.view();
        let keys = Self::record_keys(&view.photos);
        let batch = self.app.open_upload_batch(None, None).map_err(err)?;
        let mut face_count = 0;
        let mut people = {
            let s = self.state.lock().unwrap();
            s.persons.clone()
        };
        let mut written = people.clone();
        let mut touched: HashSet<String> = HashSet::new();
        let mut face_ops = self.maintenance_ops(&keys)?;
        let mut histogram = [0usize; HISTOGRAM_BUCKETS];
        let threshold = FaceModelProfile::of(&model).match_threshold;

        let matchable: Vec<String> = {
            let s = self.state.lock().unwrap();
            s.photos.iter().filter(|(_, e)| e.hash.is_some() && e.unassigned && e.model == model).map(|(id, _)| id.clone()).collect()
        };
        let pending = self.pending_in(&view.photos, reanalyse.then_some(model.as_str()));
        let total = matchable.len() + pending.len();
        let mut done = 0;
        let progress = |done: usize, faces: usize| {
            self.state.lock().unwrap().scan_progress = Some(ScanProgress { library: self.lib.name.clone(), done, total, faces });
            self.changed(false);
            (run.report)(done, total);
        };
        progress(0, 0);

        let result: Result<(), String> = async {
            'matching: for chunk in matchable.chunks(500) {
                if !run.should_continue() {
                    break;
                }
                let reads = self.payloads(chunk)?;
                for photo in chunk {
                    if !run.should_continue() {
                        break 'matching;
                    }
                    if let Some(file) = reads.get(photo).and_then(|(_, _, p)| FaceFile::try_decode_bytes(p)).filter(|f| f.model == model) {
                        let matched = {
                            let mut clusterer = FaceClusterer::with(&mut people, &model, threshold, Box::new(|| uuid_v4().replace('-', "")));
                            let matched = Self::match_faces(photo, &file, &mut clusterer);
                            touched.extend(clusterer.touched.drain());
                            for (h, n) in histogram.iter_mut().zip(clusterer.similarity_histogram) {
                                *h += n;
                            }
                            matched
                        };
                        self.queue(photo, &matched, &keys, &mut face_ops);
                        face_count += matched.faces.len();
                    }
                    done += 1;
                    self.flush(&batch, &mut face_ops, &mut touched, &mut people, &mut written)?;
                    progress(done, face_count);
                }
            }

            for photo in &pending {
                if !run.should_continue() {
                    break;
                }
                match self.analyse(photo, &cancel, &model, analyzer).await {
                    Ok(None) => continue,
                    Ok(Some(analysed)) => {
                        let id = photo.record_id().unwrap_or_default().to_string();
                        let matched = {
                            let mut clusterer = FaceClusterer::with(&mut people, &model, threshold, Box::new(|| uuid_v4().replace('-', "")));
                            let matched = Self::match_faces(&id, &analysed, &mut clusterer);
                            touched.extend(clusterer.touched.drain());
                            for (h, n) in histogram.iter_mut().zip(clusterer.similarity_histogram) {
                                *h += n;
                            }
                            matched
                        };
                        self.queue(&id, &matched, &keys, &mut face_ops);
                        face_count += matched.faces.len();
                    }
                    Err(e) if e == "cancelled" => break,
                    Err(e) if e.contains("network") || e.contains("Network") => break,
                    Err(e) => log::warn!("{}: could not analyse {}: {e}", self.lib.name, photo.name()),
                }
                done += 1;
                self.flush(&batch, &mut face_ops, &mut touched, &mut people, &mut written)?;
                progress(done, face_count);
            }
            self.flush(&batch, &mut face_ops, &mut touched, &mut people, &mut written)
        }
        .await;
        if let Err(e) = self.app.close_batch(&batch) {
            log::warn!("{}: could not commit the faces found: {e}", self.lib.name);
        }
        self.state.lock().unwrap().scan_progress = None;
        if histogram.iter().any(|n| *n > 0) {
            let counts: Vec<String> = histogram.iter().map(|n| n.to_string()).collect();
            log::info!("{}: nearest-person similarity per 0.05 from 0.00: {} (join threshold {threshold})", self.lib.name, counts.join(" "));
        }
        self.changed(true);
        result
    }

    // --- edits ---------------------------------------------------------------------------------

    /// Saves edits of people as one operation, sent at once: a new person (no `before`) with
    /// every field, anyone else with the fields that changed, or only `fields` of them.
    fn write_people(&self, changes: Vec<(Option<Person>, Person)>, fields: Option<&[&str]>) -> Result<(), String> {
        let at = now_ms();
        let ops: Vec<Value> = changes
            .iter()
            .flat_map(|(before, after)| match before {
                None => vec![create_person_op(after)],
                Some(before) => person_ops(before, after, at).into_iter().filter(|op| fields.is_none_or(|f| f.contains(&op["field"].as_str().unwrap_or_default()))).collect(),
            })
            .collect();
        let started = if ops.is_empty() { Vec::new() } else { self.app.start_index_edits(&self.lib.people_index(), &ops, None).map_err(err)? };
        {
            let mut s = self.state.lock().unwrap();
            for (_, person) in &changes {
                s.persons.insert(person.id.clone(), person.clone());
                if !started.is_empty() {
                    s.unapplied(person, &started);
                }
            }
        }
        self.changed(true);
        Ok(())
    }

    /// Names `person`; an empty name clears it.
    pub async fn rename(&self, person_id: &str, name: &str) -> Result<(), String> {
        let Some(mut person) = self.person_by_id(person_id) else { return Ok(()) };
        let before = person.clone();
        let clean = name.trim();
        person.name = (!clean.is_empty()).then(|| clean.to_string());
        self.write_people(vec![(Some(before), person)], None)
    }

    pub async fn set_hidden(&self, person_id: &str, hidden: bool) -> Result<(), String> {
        let Some(mut person) = self.person_by_id(person_id) else { return Ok(()) };
        let before = person.clone();
        person.hidden = hidden;
        person.shown = !hidden;
        self.write_people(vec![(Some(before), person)], None)
    }

    /// Folds `from` into `into`. False if they cannot be merged.
    pub async fn merge(&self, from: &str, into: &str) -> Result<bool, String> {
        let (Some(mut from), Some(mut into)) = (self.person_by_id(from), self.person_by_id(into)) else { return Ok(false) };
        let (from_before, into_before) = (from.clone(), into.clone());
        if into.is_merged() || !merge_people(&mut from, &mut into) {
            return Ok(false);
        }
        self.write_people(vec![(Some(from_before), from), (Some(into_before), into)], None)?;
        Ok(true)
    }

    fn best_cover(&self, person_id: &str) -> Option<PersonCover> {
        let s = self.state.lock().unwrap();
        let mut best: Option<PersonCover> = None;
        for (photo, entry) in &s.photos {
            for (i, face) in entry.faces.iter().enumerate() {
                let Some(id) = &face.person_id else { continue };
                if resolve_person(id, &s.persons) != person_id {
                    continue;
                }
                let score = PersonCover::score_of(&face.face_box, face.quality);
                if best.as_ref().is_none_or(|b| score > b.score) {
                    best = Some(PersonCover { photo: photo.clone(), face: i as i64, score, chosen: false });
                }
            }
        }
        best
    }

    /// Makes the face of `person` in the photo `photo_id` their cover. False if they are not in it.
    pub async fn set_cover(&self, person_id: &str, photo_id: &str) -> Result<bool, String> {
        let Some(mut person) = self.person_by_id(person_id) else { return Ok(false) };
        let faces = self.faces_in(photo_id);
        let persons = self.state.lock().unwrap().persons.clone();
        let score = |f: &IndexedFace| PersonCover::score_of(&f.face_box, f.quality);
        let best = faces.iter().enumerate().filter(|(_, f)| f.person_id.as_ref().is_some_and(|id| resolve_person(id, &persons) == person.id)).max_by(|a, b| score(a.1).total_cmp(&score(b.1)));
        let Some((i, face)) = best else { return Ok(false) };
        let before = person.clone();
        person.cover = Some(PersonCover { photo: photo_id.into(), face: i as i64, score: score(face), chosen: true });
        self.write_people(vec![(Some(before), person)], Some(&["cover"]))?;
        Ok(true)
    }

    /// Moves `from`'s face in each of `photos` to `to`, for photos grouped under the wrong person.
    /// Without `to` they become a new person ("not this person"). Returns how many photos changed.
    pub async fn reassign(&self, from: &str, photos: &[Arc<Photo>], to: Option<&str>) -> Result<usize, String> {
        let Some(mut from) = self.person_by_id(from) else { return Ok(0) };
        let mut target = match to {
            Some(id) => match self.person_by_id(id) {
                Some(t) if t.id != from.id && !t.is_merged() && t.model == from.model => Some(t),
                _ => return Ok(0),
            },
            None => None,
        };
        let mut created = false;
        let ids: Vec<String> = {
            let s = self.state.lock().unwrap();
            photos.iter().filter_map(|p| p.record_id()).filter(|id| s.photos.get(*id).is_some_and(|e| e.hash.is_some())).map(String::from).collect()
        };
        let reads = self.payloads(&ids)?;
        let persons = self.state.lock().unwrap().persons.clone();
        let mut ops = Vec::new();
        let mut moved = HashSet::new();
        let mut next = HashMap::new();
        for photo in photos {
            let Some(photo_id) = photo.record_id() else { continue };
            let Some((read_key, _, payload)) = reads.get(photo_id) else { continue };
            let Some(file) = FaceFile::try_decode_bytes(payload) else { continue };
            let mut changed = false;
            let mut faces = Vec::new();
            for (i, face) in file.faces.iter().enumerate() {
                if file.model == from.model && face.person_id.as_ref().is_some_and(|id| resolve_person(id, &persons) == from.id) {
                    changed = true;
                    let target = target.get_or_insert_with(|| {
                        created = true;
                        let mut person = Person::new(uuid_v4(), file.model.clone(), face.embedding.clone());
                        person.cover = Some(PersonCover { photo: photo_id.into(), face: i as i64, score: PersonCover::score_of(&face.face_box, face.quality), chosen: false });
                        person
                    });
                    faces.push(face.with_person(Some(target.id.clone())));
                } else {
                    faces.push(face.clone());
                }
            }
            let mut attributed = Vec::new();
            for id in &file.attributed {
                if resolve_person(id, &persons) != from.id {
                    attributed.push(id.clone());
                    continue;
                }
                changed = true;
                if let Some(to) = to.and(target.as_ref()) {
                    if !attributed.contains(&to.id) && !faces.iter().any(|f| f.person_id.as_ref() == Some(&to.id)) {
                        attributed.push(to.id.clone());
                    }
                }
            }
            if !changed {
                continue;
            }
            let updated = FaceFile { faces, attributed, ..file };
            let key = photo.record.as_ref().map(|r| r.key.clone()).unwrap_or_else(|| read_key.clone());
            if key != *read_key {
                ops.push(delete_faces_op(read_key));
            }
            ops.push(delete_faces_op(&key));
            moved.insert(photo_id.to_string());
            if updated.analysed() || !updated.attributed.is_empty() {
                ops.push(create_faces_op(&key, &updated.encode_bytes()));
                next.insert(photo_id.to_string(), Some(PhotoFaces::of(None, &updated, Some(key))));
            } else {
                next.insert(photo_id.to_string(), None);
            }
        }
        if ops.is_empty() {
            return Ok(0);
        }
        self.app.edit_index(&self.lib.faces_index(), ops).map_err(err)?;
        {
            let mut s = self.state.lock().unwrap();
            for (id, entry) in next {
                match entry {
                    Some(entry) => s.photos.insert(id, entry),
                    None => s.photos.remove(&id),
                };
            }
        }
        let mut people = Vec::new();
        if from.cover.as_ref().is_some_and(|c| moved.contains(&c.photo)) {
            let before = from.clone();
            from.cover = self.best_cover(&from.id);
            people.push((Some(before), from));
        }
        if let Some(mut target) = target {
            self.state.lock().unwrap().persons.insert(target.id.clone(), target.clone());
            if created {
                people.push((None, target));
            } else if target.cover.is_none() {
                let before = target.clone();
                target.cover = self.best_cover(&target.id);
                people.push((Some(before), target));
            }
        }
        if people.is_empty() {
            self.changed(true);
        } else {
            self.write_people(people, None)?;
        }
        Ok(moved.len())
    }

    /// Attributes each of `photos` to `person_id` without a face, unless they are in it already.
    /// Returns how many photos changed.
    pub async fn attribute(&self, person_id: &str, photos: &[Arc<Photo>]) -> Result<usize, String> {
        let Some(person) = self.person_by_id(person_id) else { return Ok(0) };
        let ids: Vec<String> = photos.iter().filter_map(|p| p.record_id()).map(String::from).collect();
        let reads = self.payloads(&ids)?;
        let persons = self.state.lock().unwrap().persons.clone();
        let is_them = |id: &String| resolve_person(id, &persons) == person.id;
        let mut ops = Vec::new();
        let mut next = HashMap::new();
        for photo in photos {
            let (Some(photo_id), Some(key)) = (photo.record_id(), photo.record.as_ref().map(|r| r.key.clone())) else { continue };
            let read = reads.get(photo_id);
            let mut file = match read {
                Some((_, _, payload)) => match FaceFile::try_decode_bytes(payload) {
                    Some(file) => file,
                    None => continue,
                },
                None => FaceFile::attributions(Vec::new()),
            };
            if file.faces.iter().any(|f| f.person_id.as_ref().is_some_and(is_them)) || file.attributed.iter().any(is_them) {
                continue;
            }
            file.attributed.push(person.id.clone());
            if let Some((read_key, _, _)) = read.filter(|(k, _, _)| *k != key) {
                ops.push(delete_faces_op(read_key));
            }
            ops.push(delete_faces_op(&key));
            ops.push(create_faces_op(&key, &file.encode_bytes()));
            next.insert(photo_id.to_string(), PhotoFaces::of(None, &file, Some(key)));
        }
        if ops.is_empty() {
            return Ok(0);
        }
        self.app.edit_index(&self.lib.faces_index(), ops).map_err(err)?;
        let changed = next.len();
        self.state.lock().unwrap().photos.extend(next);
        self.changed(true);
        Ok(changed)
    }

    /// Removes every trace of the photos with `ids` from the index (their photos were deleted).
    pub fn forget(&self, ids: &[String]) {
        let any = {
            let mut s = self.state.lock().unwrap();
            ids.iter().fold(false, |any, id| s.photos.remove(id).is_some() || any)
        };
        if any {
            self.changed(false);
        }
    }

    /// Forgets everything derived, on this device only (People turned off, or reset). The vault's
    /// files are untouched.
    pub fn clear_local(&self) {
        {
            let mut s = self.state.lock().unwrap();
            s.persons.clear();
            s.photos.clear();
            s.unapplied.clear();
            s.loaded = true;
        }
        self.cache_scheduled.store(false, Ordering::SeqCst);
        let _ = std::fs::remove_file(&self.cache_file);
        self.changed(true);
        self.cache_scheduled.store(false, Ordering::SeqCst);
    }

    pub fn dispose(&self) {
        self.pause();
        self.disposed.store(true, Ordering::SeqCst);
        self.flush_cache();
    }
}

/// Finds the faces in each library's photos and groups them into people (`FaceRecognitionJob`).
pub struct FaceRecognitionWork {
    pub controller_for: Arc<dyn Fn(&LibraryRef) -> Arc<PeopleController> + Send + Sync>,
    pub analyzer: Arc<dyn FaceAnalyzer>,
    /// Whether this pass should analyse again photos another model analysed; asked once a pass.
    pub take_reanalyse: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Told which library's controller is working, and none when none is.
    pub on_active: Arc<dyn Fn(Option<Arc<PeopleController>>) + Send + Sync>,
}

pub const FACES_JOB: &str = "faces";

impl LibraryWork for FaceRecognitionWork {
    fn name(&self) -> String {
        FACES_JOB.into()
    }

    fn describe(&self, unit: &WorkUnit) -> String {
        format!("Looking for faces in {}", unit.label)
    }

    fn coordination_version(&self) -> String {
        format!("faces-2:{}", self.analyzer.model().unwrap_or_default())
    }

    fn scan_progress(&self, lib: &LibraryRef) -> ActivityProgress {
        match (self.controller_for)(lib).scan_progress() {
            Some(p) if p.total > 0 => ActivityProgress::Count { done: p.done as u64, total: p.total as u64, unit: "photo".into() },
            _ => ActivityProgress::Indeterminate,
        }
    }

    fn coverage_backlog<'a>(&'a self, lib: &'a LibraryRef, library: &'a Arc<PhotoLibrary>, cancel: &'a Arc<CancelToken>) -> BoxFuture<'a, Result<Option<i64>, String>> {
        Box::pin(async move {
            let Some(model) = self.analyzer.model() else { return Ok(None) };
            let photos = library.view().photos.clone();
            (self.controller_for)(lib).catch_up_backlog(&photos, &model, cancel).await.map(Some)
        })
    }

    fn scan<'a>(&'a self, lib: &'a LibraryRef, library: &'a Arc<PhotoLibrary>, run: JobRun) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let controller = (self.controller_for)(lib);
            let reanalyse = (self.take_reanalyse)();
            (self.on_active)(Some(controller.clone()));
            let result = controller.scan(library, &run, &self.analyzer, reanalyse).await;
            (self.on_active)(None);
            result
        })
    }
}
