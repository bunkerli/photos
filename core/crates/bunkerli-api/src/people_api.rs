//! The People section (`people_screen.dart`, `person_screen.dart`, `PeopleSettingsGroup`): who is
//! in the current library, each person's photos, the edits, the switches, and the face finder the
//! host provides.

use crate::foreign::*;
use std::sync::Arc;

use bunkerli_photos::faces::FaceBox;
use bunkerli_photos::people::{DetectedFace, FaceAnalysis, FaceAnalyzer, PeopleController, PersonSummary};
use bunkerli_photos::people_service::PeopleState;

use crate::{ApiError, LibraryListener, PhotoInfo, PhotosApp};

/// One face the host found: its box as fractions of the upright picture (origin top left).
#[derive(Clone, Debug, uniffi::Record)]
pub struct DetectedFaceInfo {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub quality: Option<f64>,
    pub yaw: Option<f64>,
    pub embedding: Vec<f32>,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FaceAnalysisInfo {
    pub model: String,
    pub width: i64,
    pub height: i64,
    pub faces: Vec<DetectedFaceInfo>,
}

struct HostAnalyzer(Arc<dyn FaceAnalyzerHost>);

impl FaceAnalyzer for HostAnalyzer {
    fn model(&self) -> Option<String> {
        self.0.model()
    }

    fn analyze(&self, path: Option<String>, bytes: Option<Vec<u8>>, max_side: u32) -> Option<FaceAnalysis> {
        let found = self.0.analyze(path, bytes, max_side)?;
        Some(FaceAnalysis {
            model: found.model,
            width: found.width,
            height: found.height,
            faces: found.faces.into_iter().map(|f| DetectedFace { face_box: FaceBox::new(f.x, f.y, f.w, f.h), quality: f.quality, yaw: f.yaw, embedding: f.embedding }).collect(),
        })
    }
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct PersonInfo {
    pub id: String,
    pub name: Option<String>,
    pub named: bool,
    /// Hidden from People, by hand or for having too few photos.
    pub hidden: bool,
    pub model: String,
    pub photos: u64,
    /// The photo the cover face is in (its key, for its thumbnail), and where the face is.
    pub cover_key: Option<String>,
    pub cover_turns: i64,
    pub cover_box: Option<Vec<f64>>,
}

/// Where People stands, for its screen, its status box and the Settings group.
#[derive(Clone, Debug, uniffi::Record)]
pub struct PeopleStatusInfo {
    pub enabled: bool,
    pub only_while_charging: bool,
    pub background: bool,
    /// "off", "waiting", "scanning" or "idle".
    pub state: String,
    pub status_line: String,
    pub blocked_reason: Option<String>,
    pub minimum_appearances: i64,
    pub loaded: bool,
    pub syncing: bool,
    pub sync_done: Option<u64>,
    pub sync_total: Option<u64>,
    pub running: bool,
    pub forced: bool,
    pub held_reason: Option<String>,
    pub progress_done: Option<u64>,
    pub progress_total: Option<u64>,
}

fn failed(message: String) -> ApiError {
    ApiError::Failed { message }
}

impl PhotosApp {
    fn people_controller(&self) -> Arc<PeopleController> {
        self.people.controller_for(&self.domain_now().library.lib)
    }

    fn person_info(&self, controller: &PeopleController, summary: &PersonSummary) -> PersonInfo {
        let person = &summary.person;
        let view = self.domain_now().library.view();
        let shown = controller.shown_cover(person, |id| view.by_record_id.get(id).copied());
        let cover = shown.as_ref().and_then(|(c, _)| view.by_record_id.get(&c.photo).map(|&i| view.photos[i].clone()));
        let face = shown.map(|(_, f)| f);
        PersonInfo {
            id: person.id.clone(),
            name: person.name.clone(),
            named: person.is_named(),
            hidden: controller.is_hidden(person),
            model: person.model.clone(),
            photos: summary.photos as u64,
            cover_key: cover.as_ref().map(|p| p.key()),
            cover_turns: cover.as_ref().map_or(0, |p| p.quarter_turns),
            cover_box: face.map(|f| vec![f.face_box.x, f.face_box.y, f.face_box.w, f.face_box.h]),
        }
    }
}

#[uniffi::export]
impl PhotosApp {
    /// Hands over the face finder and starts the background jobs (`session.jobs.start()`).
    pub fn start_jobs(&self, analyzer: Arc<dyn FaceAnalyzerHost>) {
        self.people.analyzer.set(Arc::new(HostAnalyzer(analyzer)));
        self.core.start_jobs();
    }

    /// Calls `listener` whenever the people of the current library, or the scan, change.
    pub fn watch_people(&self, listener: Arc<dyn LibraryListener>) {
        let controller = self.people_controller();
        let (a, b) = (listener.clone(), listener);
        *self.people_watch.lock().unwrap() = vec![controller.listen(Arc::new(move || a.changed())), self.people.listen(Arc::new(move || b.changed()))];
    }

    pub fn unwatch_people(&self) {
        self.people_watch.lock().unwrap().clear();
    }

    /// Reads this device's cache, then what other devices found (slow: call off the main thread).
    pub async fn people_sync(self: Arc<Self>) {
        crate::blocking(move || {
            let controller = self.people_controller();
            controller.ensure_loaded();
            if self.people.enabled() {
                bunkerli_core::blobs::runtime().spawn(async move {
                    controller.sync(None).await;
                });
            }
        })
        .await
    }

    pub async fn people_status(self: Arc<Self>) -> PeopleStatusInfo {
        crate::blocking(move || {
            let controller = self.people_controller();
            let settings = self.people.settings();
            let progress = self.people.progress_for(&controller);
            let sync = controller.sync_progress();
            PeopleStatusInfo {
                enabled: settings.enabled,
                only_while_charging: settings.only_while_charging,
                background: settings.background,
                state: match self.people.state() {
                    PeopleState::Off => "off",
                    PeopleState::Waiting => "waiting",
                    PeopleState::Scanning => "scanning",
                    PeopleState::Idle => "idle",
                }
                .into(),
                status_line: self.people.status_line(),
                blocked_reason: self.people.blocked_reason(),
                minimum_appearances: controller.minimum_appearances(),
                loaded: controller.loaded(),
                syncing: controller.syncing(),
                sync_done: sync.map(|s| s.0 as u64),
                sync_total: sync.map(|s| s.1 as u64),
                running: self.people.running(),
                forced: self.people.forced(),
                held_reason: self.people.held_reason(),
                progress_done: progress.as_ref().map(|p| p.done as u64),
                progress_total: progress.as_ref().map(|p| p.total as u64),
            }
        })
        .await
    }

    /// How many photos of the current library still wait to be looked at (O(photos): off the main
    /// thread).
    pub async fn people_backlog(self: Arc<Self>) -> u64 {
        crate::blocking(move || {
            let photos = self.domain_now().library.view().photos.clone();
            self.people_controller().backlog(&photos) as u64
        })
        .await
    }

    /// The people to show, the named first, then most photos first.
    pub async fn people(self: Arc<Self>) -> Vec<PersonInfo> {
        crate::blocking(move || {
            let controller = self.people_controller();
            controller.people().iter().map(|s| self.person_info(&controller, s)).collect()
        })
        .await
    }

    pub async fn hidden_people(self: Arc<Self>) -> Vec<PersonInfo> {
        crate::blocking(move || {
            let controller = self.people_controller();
            controller.hidden_people().iter().map(|s| self.person_info(&controller, s)).collect()
        })
        .await
    }

    pub fn person(&self, id: String) -> Option<PersonInfo> {
        let controller = self.people_controller();
        let person = controller.person_by_id(&id)?;
        let photos = controller.photo_count_of(&person.id);
        Some(self.person_info(&controller, &PersonSummary { person, photos }))
    }

    /// The photos `id` appears in, newest first.
    pub async fn person_photos(self: Arc<Self>, id: String) -> Vec<PhotoInfo> {
        crate::blocking(move || {
            let photos = self.domain_now().library.view().photos.clone();
            let mine = self.people_controller().photos_of(&id, &photos);
            self.infos_of(&mine)
        })
        .await
    }

    pub async fn people_set_enabled(self: Arc<Self>, on: bool) -> Result<(), ApiError> {
        crate::blocking(move || {
            self.people.set_enabled(on).map_err(failed)
        })
        .await
    }

    pub fn people_set_only_while_charging(&self, on: bool) -> Result<(), ApiError> {
        self.people.set_only_while_charging(on).map_err(failed)
    }

    pub fn people_set_background(&self, on: bool) -> Result<(), ApiError> {
        self.people.set_background(on).map_err(failed)
    }

    pub async fn people_set_minimum_appearances(self: Arc<Self>, value: i64) -> Result<(), ApiError> {
        crate::blocking(move || {
            let controller = self.people_controller();
            bunkerli_core::blobs::runtime().block_on(controller.set_minimum_appearances(value)).map_err(failed)
        })
        .await
    }

    /// Looks at what there is to do now (Scan now).
    pub fn people_poke(&self) {
        self.people.poke();
    }

    pub async fn people_run_now(self: Arc<Self>) {
        crate::blocking(move || {
            self.people.run_now();
        })
        .await
    }

    pub fn people_stop(&self) {
        self.people.stop();
    }

    pub fn people_reanalyse(&self) {
        self.people.reanalyse();
    }

    pub async fn person_rename(self: Arc<Self>, id: String, name: String) -> Result<(), ApiError> {
        crate::blocking(move || {
            let controller = self.people_controller();
            bunkerli_core::blobs::runtime().block_on(controller.rename(&id, &name)).map_err(failed)
        })
        .await
    }

    pub async fn person_set_hidden(self: Arc<Self>, id: String, hidden: bool) -> Result<(), ApiError> {
        crate::blocking(move || {
            let controller = self.people_controller();
            bunkerli_core::blobs::runtime().block_on(controller.set_hidden(&id, hidden)).map_err(failed)
        })
        .await
    }

    /// Folds `from` into `into`. False if they cannot be merged.
    pub async fn person_merge(self: Arc<Self>, from: String, into: String) -> Result<bool, ApiError> {
        crate::blocking(move || {
            let controller = self.people_controller();
            bunkerli_core::blobs::runtime().block_on(controller.merge(&from, &into)).map_err(failed)
        })
        .await
    }

    /// Makes the person's face in the photo `key` their cover. False if they are not in it.
    pub async fn person_set_cover(self: Arc<Self>, id: String, key: String) -> Result<bool, ApiError> {
        crate::blocking(move || {
            let controller = self.people_controller();
            let Some(photo) = self.domain_now().library.photo_by_key(&key) else { return Ok(false) };
            let Some(photo_id) = photo.record_id().map(String::from) else { return Ok(false) };
            bunkerli_core::blobs::runtime().block_on(controller.set_cover(&id, &photo_id)).map_err(failed)
        })
        .await
    }

    /// Moves the person's face in the photos `keys` to `to`, or to a new person without it ("Not
    /// this person"). Returns how many photos changed.
    pub async fn person_reassign(self: Arc<Self>, id: String, keys: Vec<String>, to: Option<String>) -> Result<u64, ApiError> {
        crate::blocking(move || {
            let controller = self.people_controller();
            let library = self.domain_now().library.clone();
            let photos: Vec<_> = keys.iter().filter_map(|k| library.photo_by_key(k)).collect();
            bunkerli_core::blobs::runtime().block_on(controller.reassign(&id, &photos, to.as_deref())).map(|n| n as u64).map_err(failed)
        })
        .await
    }

    /// The ids of the people already in every one of the photos `keys`.
    pub async fn people_in_photos(self: Arc<Self>, keys: Vec<String>) -> Vec<String> {
        crate::blocking(move || {
            let library = self.domain_now().library.clone();
            let photos: Vec<_> = keys.iter().filter_map(|k| library.photo_by_key(k)).collect();
            let ids: Vec<&str> = photos.iter().filter_map(|p| p.record_id()).collect();
            self.people_controller().people_in_all(&ids).into_iter().collect()
        })
        .await
    }

    /// Attributes the photos `keys` to the person `id` without a face. Returns how many changed.
    pub async fn person_attribute(self: Arc<Self>, id: String, keys: Vec<String>) -> Result<u64, ApiError> {
        crate::blocking(move || {
            let controller = self.people_controller();
            let library = self.domain_now().library.clone();
            let photos: Vec<_> = keys.iter().filter_map(|k| library.photo_by_key(k)).collect();
            bunkerli_core::blobs::runtime().block_on(controller.attribute(&id, &photos)).map(|n| n as u64).map_err(failed)
        })
        .await
    }
}

#[cfg(test)]
mod live {
    use crate::Wait;
    use super::*;
    use bunkerli_app::jobs::CancelToken;
    use bunkerli_photos::faces::{FaceFile, FaceRecord, Person, create_person_op};
    use bunkerli_photos::model::LibraryRef;
    use bunkerli_photos::record::create_faces_op;

    use crate::test_backend as backend;

    fn server() -> backend::Backend {
        bunkerli_core::blobs::runtime().block_on(backend::Backend::start())
    }

    /// Each starts a throwaway local `bunkerli-server`: `cargo test -p bunkerli-api live -- --ignored`
    #[test]
    #[ignore]
    fn the_chosen_cover_is_what_people_shows() {
        let server = server();
        let dir = tempfile::tempdir().unwrap();
        let app = PhotosApp::register(server.url.clone(), "cover".into(), "cover-password-1".into(), None, dir.path().to_string_lossy().into()).wait().unwrap();
        app.clone().add_sample_photos(3).wait().unwrap();
        app.clone().refresh().wait().unwrap();
        let photos = app.domain_now().library.view().photos.clone();
        assert!(photos.len() >= 2);
        let runtime = bunkerli_core::blobs::runtime();
        let mut ops = Vec::new();
        for (i, photo) in photos.iter().take(2).enumerate() {
            let size = if i == 0 { 0.2 } else { 0.6 };
            let faces = FaceFile { model: "test".into(), width: 1, height: 1, source: "thumb".into(), faces: vec![FaceRecord { face_box: FaceBox::new(0.1, 0.1, size, size), quality: None, embedding: vec![1.0], person_id: Some("one".into()) }], attributed: vec![] };
            ops.push(create_faces_op(&photo.record.as_ref().unwrap().key, &faces.encode_bytes()));
        }
        app.vault.edit_index(&LibraryRef::main().people_index(), vec![create_person_op(&Person::new("one", "test", vec![1.0]))]).unwrap();
        app.vault.edit_index(&LibraryRef::main().faces_index(), ops).unwrap();
        app.vault.sync.kick();
        runtime.block_on(app.vault.wait_for_sync_idle(&CancelToken::new()));
        runtime.block_on(app.people_controller().sync(None));

        let shown = app.clone().people().wait();
        assert_eq!(shown.len(), 1, "{shown:?}");
        let before = shown[0].cover_key.clone().unwrap();
        let other = photos.iter().take(2).map(|p| p.key()).find(|k| *k != before).unwrap();
        assert!(app.clone().person_set_cover("one".into(), other.clone()).wait().unwrap());
        assert_eq!(app.clone().people().wait()[0].cover_key, Some(other.clone()), "right after");
        app.vault.sync.kick();
        runtime.block_on(app.vault.wait_for_sync_idle(&CancelToken::new()));
        runtime.block_on(app.people_controller().sync(None));
        assert_eq!(app.clone().people().wait()[0].cover_key, Some(other), "after syncing");
    }

    #[test]
    #[ignore]
    fn an_attributed_photo_is_one_of_the_persons_photos() {
        let server = server();
        let dir = tempfile::tempdir().unwrap();
        let app = PhotosApp::register(server.url.clone(), "attribute".into(), "attribute-password-1".into(), None, dir.path().to_string_lossy().into()).wait().unwrap();
        app.clone().add_sample_photos(3).wait().unwrap();
        app.clone().refresh().wait().unwrap();
        let photos = app.domain_now().library.view().photos.clone();
        let runtime = bunkerli_core::blobs::runtime();
        let face = |person: Option<&str>| FaceRecord { face_box: FaceBox::new(0.1, 0.1, 0.5, 0.5), quality: None, embedding: vec![1.0], person_id: person.map(String::from) };
        let file = |person| FaceFile { model: "test".into(), width: 1, height: 1, source: "thumb".into(), faces: vec![face(person)], attributed: vec![] };
        let key = |i: usize| photos[i].record.as_ref().unwrap().key.clone();
        app.vault.edit_index(&LibraryRef::main().people_index(), vec![create_person_op(&Person::new("one", "test", vec![1.0]))]).unwrap();
        app.vault.edit_index(&LibraryRef::main().faces_index(), vec![create_faces_op(&key(0), &file(Some("one")).encode_bytes()), create_faces_op(&key(2), &file(None).encode_bytes())]).unwrap();
        app.vault.sync.kick();
        runtime.block_on(app.vault.wait_for_sync_idle(&CancelToken::new()));
        runtime.block_on(app.people_controller().sync(None));
        assert_eq!(app.clone().person_photos("one".into()).wait().len(), 1);

        let keys: Vec<String> = photos.iter().map(|p| p.key()).collect();
        assert_eq!(app.clone().people_in_photos(vec![keys[0].clone()]).wait(), vec!["one".to_string()]);
        assert!(app.clone().people_in_photos(keys.clone()).wait().is_empty(), "not in every photo yet");
        assert_eq!(app.clone().person_attribute("one".into(), keys.clone()).wait().unwrap(), 2, "the photo they are in already is left alone");
        assert_eq!(app.clone().people_in_photos(keys.clone()).wait(), vec!["one".to_string()]);
        assert_eq!(app.clone().person_photos("one".into()).wait().len(), 3);
        let unanalysed = photos[1].record_id().unwrap();
        assert!(!app.people_controller().is_analysed(unanalysed), "an attribution alone does not count as a scan");
        assert_eq!(app.people_controller().faces_in(photos[2].record_id().unwrap()).len(), 1, "the face found is kept");

        app.vault.sync.kick();
        runtime.block_on(app.vault.wait_for_sync_idle(&CancelToken::new()));
        runtime.block_on(app.people_controller().sync(None));
        assert_eq!(app.clone().person_photos("one".into()).wait().len(), 3, "after syncing");

        assert_eq!(app.clone().person_reassign("one".into(), vec![keys[1].clone()], None).wait().unwrap(), 1);
        assert_eq!(app.clone().person_photos("one".into()).wait().len(), 2, "not this person removes the attribution");
    }
}
