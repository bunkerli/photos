//! Ported from `photos/test/people_cache_test.dart` and `people_sync_test.dart`, through the real
//! backend. Opt-in: `cargo test -p bunkerli-app --test people_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bunkerli_app::jobs::CancelToken;
use bunkerli_photos::faces::*;
use bunkerli_photos::PHOTOS_FOLDER;
use bunkerli_photos::model::LibraryRef;
use bunkerli_photos::people::PeopleController;
use bunkerli_photos::record::create_faces_op;
use bunkerli_app::session::VaultSession;
use bunkerli_app::synced_settings::SyncedSettings;
use bunkerli_app::uploads::{UploadOptions, UploadRequest};
use bunkerli_app::vault::{VaultApp, device_id};

async fn drained(app: &VaultApp) {
    app.sync.kick();
    tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.expect("the changes are sent");
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn synced(app: &Arc<VaultApp>, dir: &Path) -> Arc<SyncedSettings> {
    SyncedSettings::open(app.clone(), &dir.join("synced_settings.json"), &device_id(dir))
}

/// A vault with one person ("one", named `name`) and one photo's face record naming them.
async fn seeded(app: &Arc<VaultApp>, scratch: &Path, name: &str) {
    app.create_folder(&[], PHOTOS_FOLDER).unwrap();
    drained(app).await;
    app.create_folder(&[PHOTOS_FOLDER.to_string()], PEOPLE_FOLDER).unwrap();
    drained(app).await;
    let mut person = Person::new("one", "test", vec![1.0]);
    person.name = Some(name.into());
    let faces = FaceFile {
        model: "test".into(),
        width: 1,
        height: 1,
        source: "thumb".into(),
        faces: vec![FaceRecord { face_box: FaceBox::new(0.0, 0.0, 1.0, 1.0), quality: None, embedding: vec![1.0], person_id: Some("one".into()) }],
        attributed: vec![],
    };
    let file = scratch.join("person.json");
    std::fs::write(&file, person.encode()).unwrap();
    app.add_uploads(&[UploadRequest { parent_path: vec![PHOTOS_FOLDER.into(), PEOPLE_FOLDER.into()], name: "one.json".into(), local_source_path: file.to_string_lossy().into() }], UploadOptions::default(), None).await.unwrap();
    app.edit_index(&LibraryRef::main().faces_index(), vec![create_faces_op("0000000000001/one", &faces.encode_bytes())]).unwrap();
    drained(app).await;
}

#[test]
#[ignore]
fn people_and_faces_come_back_from_the_cache_on_a_new_controller() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "people-cache", "a good password", None, dir.path()).unwrap()).unwrap();
    runtime.block_on(async {
        seeded(&app, dir.path(), "Ada").await;
        let settings = synced(&app, dir.path());
        let first = PeopleController::new(app.clone(), settings.clone(), LibraryRef::main());
        first.sync(None).await;
        assert_eq!(first.analysed_photos(), 1);
        first.dispose();

        let second = PeopleController::new(app.clone(), settings, LibraryRef::main());
        second.ensure_loaded();
        assert!(second.loaded());
        assert_eq!(second.analysed_photos(), 1);
        let people = second.people();
        assert_eq!(people.len(), 1);
        assert_eq!(people[0].person.name.as_deref(), Some("Ada"));
        assert_eq!(people[0].photos, 1);
        second.dispose();
    });
}

#[test]
#[ignore]
fn one_person_and_face_sync_and_a_remote_rename_updates_the_open_index() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let (dir, peer_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "people-sync", "a good password", None, dir.path()).unwrap()).unwrap();
    runtime.block_on(async {
        seeded(&app, dir.path(), "Before").await;
    });
    let peer = bunkerli_photos::projections::open_photos(VaultSession::sign_in(&backend.url, "people-sync", "a good password", peer_dir.path()).unwrap()).unwrap();
    peer.sync_now().unwrap();
    runtime.block_on(async {
        let (first_settings, second_settings) = (synced(&app, dir.path()), synced(&peer, peer_dir.path()));
        let first = PeopleController::new(app.clone(), first_settings.clone(), LibraryRef::main());
        let second = PeopleController::new(peer.clone(), second_settings.clone(), LibraryRef::main());
        first.sync(None).await;
        second.sync(None).await;
        assert_eq!(second.people()[0].person.name.as_deref(), Some("Before"));
        assert_eq!(second.analysed_photos(), 1);

        let one = first.people()[0].person.id.clone();
        first.rename(&one, "After").await.unwrap();
        drained(&app).await;
        let moved = peer.clone();
        tokio::task::spawn_blocking(move || moved.sync_now()).await.unwrap().unwrap();
        until("the rename arrives", || second.people().first().is_some_and(|p| p.person.name.as_deref() == Some("After"))).await;
        assert_eq!(second.people()[0].photos, 1);

        first.set_minimum_appearances(2).await.unwrap();
        assert!(first.people().is_empty());
        assert_eq!(first.hidden_people()[0].photos, 1);
        drained(&app).await;
        let moved = peer.clone();
        tokio::task::spawn_blocking(move || moved.sync_now()).await.unwrap().unwrap();
        let refreshing = second_settings.clone();
        tokio::task::spawn_blocking(move || refreshing.refresh()).await.unwrap().unwrap();
        until("the setting arrives", || second.minimum_appearances() == 2).await;
        assert!(second.people().is_empty());
        assert_eq!(second.hidden_people()[0].person.name.as_deref(), Some("After"));
        let archive = PeopleController::new(peer.clone(), second_settings.clone(), LibraryRef::named("Archived"));
        assert_eq!(archive.minimum_appearances(), 0);
        archive.dispose();

        first.set_minimum_appearances(1).await.unwrap();
        assert_eq!(first.people()[0].photos, 1);
        first.set_minimum_appearances(2).await.unwrap();
        let restored = first.hidden_people()[0].person.id.clone();
        first.set_hidden(&restored, false).await.unwrap();
        assert!(first.people()[0].person.shown);
        drained(&app).await;
        let moved = peer.clone();
        tokio::task::spawn_blocking(move || moved.sync_now()).await.unwrap().unwrap();
        until("the show arrives", || second.people().first().is_some_and(|p| p.person.shown)).await;
        assert_eq!(second.people()[0].photos, 1);

        first.set_hidden(&restored, true).await.unwrap();
        first.set_minimum_appearances(0).await.unwrap();
        assert!(first.people().is_empty());
        assert!(first.hidden_people()[0].person.hidden);
        first.dispose();
        second.dispose();
    });
}

#[test]
#[ignore]
fn people_recognition_choices_reach_an_already_open_second_device() {
    use bunkerli_app::jobs::gate::PowerPolicy;
    use bunkerli_photos::people_service::PeopleService;
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let (dir, peer_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "people-choices", "a good password", None, dir.path()).unwrap()).unwrap();
    let peer = bunkerli_photos::projections::open_photos(VaultSession::sign_in(&backend.url, "people-choices", "a good password", peer_dir.path()).unwrap()).unwrap();
    let power = PowerPolicy::new();
    power.set(false, true);
    let (first_settings, second_settings) = (synced(&app, dir.path()), synced(&peer, peer_dir.path()));
    let first = PeopleService::new(app.clone(), first_settings.clone(), power.clone());
    let second = PeopleService::new(peer.clone(), second_settings.clone(), power);
    first.set_enabled(true).unwrap();
    first.set_background(false).unwrap();
    first.set_only_while_charging(false).unwrap();
    first_settings.update(|s, stamp| bunkerli_app::synced_settings::SyncedVaultSettings { face_model: Some(stamp.of("remote-model".to_string())), ..s.clone() }).unwrap();
    runtime.block_on(drained(&app));
    peer.sync_now().unwrap();
    second_settings.refresh().unwrap();
    let settings = second.settings();
    assert!(settings.enabled && !settings.background && !settings.only_while_charging);
    assert_eq!(second_settings.settings.value().face_model.map(|s| s.value).as_deref(), Some("remote-model"));
    assert!(second.blocked_reason().is_some());

    second.set_enabled(false).unwrap();
    runtime.block_on(drained(&peer));
    app.sync_now().unwrap();
    first_settings.refresh().unwrap();
    assert!(!first.enabled());
    first.dispose();
    second.dispose();
}

/// Finds one face in every picture, the same person in all of them.
struct OneFace;

impl bunkerli_photos::people::FaceAnalyzer for OneFace {
    fn model(&self) -> Option<String> {
        Some("test".into())
    }

    fn analyze(&self, _path: Option<String>, _bytes: Option<Vec<u8>>, _max_side: u32) -> Option<bunkerli_photos::people::FaceAnalysis> {
        Some(bunkerli_photos::people::FaceAnalysis {
            model: "test".into(),
            width: 100,
            height: 100,
            faces: vec![bunkerli_photos::people::DetectedFace { face_box: FaceBox::new(0.3, 0.3, 0.3, 0.3), quality: Some(0.9), yaw: None, embedding: vec![1.0, 0.0] }],
        })
    }
}

#[test]
#[ignore]
fn a_scan_groups_the_faces_it_finds_and_commits_them_in_one_version_another_device_reads() {
    use bunkerli_app::jobs::JobRun;
    use bunkerli_photos::library::PhotoLibrary;
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let (dir, peer_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let session = VaultSession::register(&backend.url, "people-scan", "a good password", None, dir.path()).unwrap();
    bunkerli_photos::seed::seed(&session, &bunkerli_photos::seed::SeedOptions { count: 3, original_edge: 64, thumb_edge: 32, ..Default::default() }).unwrap();
    let app = bunkerli_photos::projections::open_photos(session).unwrap();
    app.sync_now().unwrap();
    let library = PhotoLibrary::new(app.clone(), LibraryRef::main());
    library.reload().unwrap();
    let settings = synced(&app, dir.path());
    runtime.block_on(async {
        drained(&app).await;
        let controller = PeopleController::new(app.clone(), settings, LibraryRef::main());
        let analyzer: Arc<dyn bunkerli_photos::people::FaceAnalyzer> = Arc::new(OneFace);
        let run = JobRun::new(CancelToken::new(), Arc::new(|| true));
        controller.scan(&library, &run, &analyzer, false).await.unwrap();
        assert_eq!(controller.analysed_photos(), 3);
        let people = controller.people();
        assert_eq!(people.len(), 1, "people {people:?}, hidden {:?}, minimum {}", controller.hidden_people(), controller.minimum_appearances());
        assert_eq!(people[0].photos, 3);
        drained(&app).await;
        controller.dispose();
    });
    let peer = bunkerli_photos::projections::open_photos(VaultSession::sign_in(&backend.url, "people-scan", "a good password", peer_dir.path()).unwrap()).unwrap();
    peer.sync_now().unwrap();
    runtime.block_on(async {
        let second = PeopleController::new(peer.clone(), synced(&peer, peer_dir.path()), LibraryRef::main());
        second.sync(None).await;
        assert_eq!(second.analysed_photos(), 3);
        until("the second device's person with all three photos", || second.people().first().is_some_and(|p| p.photos == 3)).await;
        second.dispose();
    });
}

#[test]
#[ignore]
fn a_chosen_cover_stays_after_syncing_and_reaches_another_device() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let (dir, peer_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "people-cover", "a good password", None, dir.path()).unwrap()).unwrap();
    runtime.block_on(async {
        seeded(&app, dir.path(), "Ada").await;
        let faces = FaceFile {
            model: "test".into(),
            width: 1,
            height: 1,
            source: "thumb".into(),
            faces: vec![FaceRecord { face_box: FaceBox::new(0.0, 0.0, 0.5, 0.5), quality: None, embedding: vec![1.0], person_id: Some("one".into()) }],
            attributed: vec![],
        };
        app.edit_index(&LibraryRef::main().faces_index(), vec![create_faces_op("0000000000002/two", &faces.encode_bytes())]).unwrap();
        drained(&app).await;
    });
    let peer = bunkerli_photos::projections::open_photos(VaultSession::sign_in(&backend.url, "people-cover", "a good password", peer_dir.path()).unwrap()).unwrap();
    peer.sync_now().unwrap();
    runtime.block_on(async {
        let first = PeopleController::new(app.clone(), synced(&app, dir.path()), LibraryRef::main());
        let second = PeopleController::new(peer.clone(), synced(&peer, peer_dir.path()), LibraryRef::main());
        first.sync(None).await;
        let mut photos = first.photo_ids_of("one");
        photos.sort();
        assert_eq!(photos.len(), 2, "{photos:?}");
        let current = first.person_by_id("one").unwrap().cover.map(|c| c.photo);
        let other = photos.iter().find(|p| Some(*p) != current.as_ref()).unwrap().clone();

        assert!(first.set_cover("one", &other).await.unwrap());
        let cover = |c: &PeopleController| c.person_by_id("one").and_then(|p| p.cover).map(|c| (c.photo, c.chosen));
        assert_eq!(cover(&first), Some((other.clone(), true)));
        assert_eq!(first.people()[0].person.cover.as_ref().map(|c| c.photo.clone()), Some(other.clone()));
        drained(&app).await;
        first.sync(None).await;
        assert_eq!(cover(&first), Some((other.clone(), true)), "after this device syncs again");

        let moved = peer.clone();
        tokio::task::spawn_blocking(move || moved.sync_now()).await.unwrap().unwrap();
        second.sync(None).await;
        assert_eq!(cover(&second), Some((other.clone(), true)), "on the other device");
        first.dispose();
        second.dispose();
    });
}

fn upload_person(app: &Arc<VaultApp>, scratch: &Path, person: &Person) {
    let file = scratch.join(format!("{}-{}.json", person.id, person.name.as_deref().unwrap_or("unnamed")));
    std::fs::write(&file, person.encode()).unwrap();
    bunkerli_core::blobs::runtime()
        .block_on(app.add_uploads(&[UploadRequest { parent_path: vec![PHOTOS_FOLDER.into(), PEOPLE_FOLDER.into()], name: "one.json".into(), local_source_path: file.to_string_lossy().into() }], UploadOptions::default(), None))
        .unwrap();
}

/// Two devices wrote the same person file: the unnamed write, made later, is the one shown and
/// the named one is kept as a version. Moving to the people index takes the name back, and the
/// folder goes in the same version.
#[test]
#[ignore]
fn moving_to_the_people_index_keeps_a_name_only_a_lost_version_had() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let (dir, peer_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "people-move", "a good password", None, dir.path()).unwrap()).unwrap();
    runtime.block_on(seeded(&app, dir.path(), "Ada"));
    let peer = bunkerli_photos::projections::open_photos(VaultSession::sign_in(&backend.url, "people-move", "a good password", peer_dir.path()).unwrap()).unwrap();
    peer.sync_now().unwrap();
    let mut renamed = Person::new("one", "test", vec![1.0]);
    renamed.name = Some("Grace".into());
    upload_person(&app, dir.path(), &renamed);
    std::thread::sleep(Duration::from_millis(20));
    upload_person(&peer, peer_dir.path(), &Person::new("one", "test", vec![1.0]));
    runtime.block_on(drained(&app));
    runtime.block_on(drained(&peer));
    runtime.block_on(async {
        let people = PeopleController::new(peer.clone(), synced(&peer, peer_dir.path()), LibraryRef::main());
        people.sync(None).await;
        assert_eq!(people.people()[0].person.name.as_deref(), Some("Grace"), "{:?}", people.people());
        drained(&peer).await;
        assert!(peer.lookup_local(&[PHOTOS_FOLDER.into(), PEOPLE_FOLDER.into()]).await.unwrap().is_none(), "the old folder is gone");
        people.sync(None).await;
        assert_eq!(people.people()[0].person.name.as_deref(), Some("Grace"), "read back from the index");
        people.dispose();
    });
}

/// One device renames someone while another hides them, neither having seen the other's change:
/// both stand on both devices.
#[test]
#[ignore]
fn a_rename_and_a_hide_on_two_devices_both_stand() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let (dir, peer_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "people-fields", "a good password", None, dir.path()).unwrap()).unwrap();
    runtime.block_on(async {
        seeded(&app, dir.path(), "Before").await;
        let first = PeopleController::new(app.clone(), synced(&app, dir.path()), LibraryRef::main());
        first.sync(None).await;
        drained(&app).await;
        first.dispose();
    });
    let peer = bunkerli_photos::projections::open_photos(VaultSession::sign_in(&backend.url, "people-fields", "a good password", peer_dir.path()).unwrap()).unwrap();
    peer.sync_now().unwrap();
    runtime.block_on(async {
        let first = PeopleController::new(app.clone(), synced(&app, dir.path()), LibraryRef::main());
        let second = PeopleController::new(peer.clone(), synced(&peer, peer_dir.path()), LibraryRef::main());
        first.sync(None).await;
        second.sync(None).await;
        first.rename("one", "After").await.unwrap();
        second.set_hidden("one", true).await.unwrap();
        drained(&app).await;
        drained(&peer).await;
        let moved = app.clone();
        tokio::task::spawn_blocking(move || moved.sync_now()).await.unwrap().unwrap();
        for (device, people) in [("first", &first), ("second", &second)] {
            until(device, || people.person_by_id("one").is_some_and(|p| p.name.as_deref() == Some("After") && p.hidden)).await;
        }
        first.dispose();
        second.dispose();
    });
}

/// One face in each picture after the first two: the first has no faces, the second can't be read.
#[derive(Default)]
struct Picky(std::sync::atomic::AtomicUsize);

impl bunkerli_photos::people::FaceAnalyzer for Picky {
    fn model(&self) -> Option<String> {
        Some("test".into())
    }

    fn analyze(&self, path: Option<String>, bytes: Option<Vec<u8>>, max_side: u32) -> Option<bunkerli_photos::people::FaceAnalysis> {
        match self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst) {
            0 => None,
            1 => panic!("this picture breaks the analyser"),
            _ => OneFace.analyze(path, bytes, max_side),
        }
    }
}

struct Blind;

impl bunkerli_photos::people::FaceAnalyzer for Blind {
    fn model(&self) -> Option<String> {
        None
    }

    fn analyze(&self, _path: Option<String>, _bytes: Option<Vec<u8>>, _max_side: u32) -> Option<bunkerli_photos::people::FaceAnalysis> {
        None
    }
}

#[test]
#[ignore]
fn faces_found_elsewhere_are_grouped_and_photos_move_between_people() {
    use bunkerli_app::jobs::JobRun;
    use bunkerli_photos::library::PhotoLibrary;
    use bunkerli_photos::people::FaceAnalyzer;
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let session = VaultSession::register(&backend.url, "people-regroup", "a good password", None, dir.path()).unwrap();
    bunkerli_photos::seed::seed(&session, &bunkerli_photos::seed::SeedOptions { count: 4, original_edge: 64, thumb_edge: 32, ..Default::default() }).unwrap();
    let app = bunkerli_photos::projections::open_photos(session).unwrap();
    app.sync_now().unwrap();
    let library = PhotoLibrary::new(app.clone(), LibraryRef::main());
    library.reload().unwrap();
    let photos = library.view().photos.clone();
    let id = |p: &Arc<bunkerli_photos::model::Photo>| p.record_id().unwrap().to_string();
    runtime.block_on(async {
        drained(&app).await;
        let elsewhere = FaceFile {
            model: "test".into(),
            width: 100,
            height: 100,
            source: "thumb".into(),
            faces: vec![FaceRecord { face_box: FaceBox::new(0.3, 0.3, 0.3, 0.3), quality: Some(0.9), embedding: vec![1.0, 0.0], person_id: None }],
            attributed: vec![],
        };
        app.edit_index(&LibraryRef::main().faces_index(), vec![create_faces_op(&photos[0].record.as_ref().unwrap().key, &elsewhere.encode_bytes())]).unwrap();
        drained(&app).await;
        let controller = PeopleController::new(app.clone(), synced(&app, dir.path()), LibraryRef::main());
        assert!(controller.set_minimum_appearances(-1).await.is_err());

        let cancelled = CancelToken::new();
        cancelled.cancel();
        let picky: Arc<dyn FaceAnalyzer> = Arc::new(Picky::default());
        controller.scan(&library, &JobRun::new(cancelled, Arc::new(|| true)), &picky, false).await.unwrap();
        let blind: Arc<dyn FaceAnalyzer> = Arc::new(Blind);
        controller.scan(&library, &JobRun::new(CancelToken::new(), Arc::new(|| true)), &blind, false).await.unwrap();
        controller.scan(&library, &JobRun::new(CancelToken::new(), Arc::new(|| false)), &picky, false).await.unwrap();
        assert_eq!(controller.people().len(), 0, "nothing is grouped by a run told to stop");

        controller.scan(&library, &JobRun::new(CancelToken::new(), Arc::new(|| true)), &picky, false).await.unwrap();
        assert!(controller.scan_progress().is_none());
        let people = controller.people();
        assert_eq!(people.len(), 1, "{people:?}");
        let ada = people[0].person.id.clone();
        let mut grouped = controller.photo_ids_of(&ada);
        grouped.sort();
        assert!(grouped.contains(&id(&photos[0])), "the face another device found is grouped: {grouped:?}");
        assert_eq!(grouped.len(), 2, "one picture had no faces and one could not be read");
        let faceless: Vec<Arc<_>> = photos.iter().filter(|p| !grouped.contains(&id(p))).cloned().collect();
        drained(&app).await;
        controller.sync(None).await;

        assert_eq!(controller.reassign("nobody", &photos, None).await.unwrap(), 0);
        assert_eq!(controller.reassign(&ada, &photos, Some(&ada)).await.unwrap(), 0);
        assert_eq!(controller.reassign(&ada, &photos[..1], None).await.unwrap(), 1, "not this person: a new one");
        let other = controller.person_by_id(&controller.faces_in(&id(&photos[0]))[0].person_id.clone().unwrap()).unwrap().id;
        assert_ne!(other, ada);
        drained(&app).await;
        controller.sync(None).await;
        assert_eq!(controller.attribute(&ada, &[photos[0].clone(), faceless[0].clone()]).await.unwrap(), 2);
        assert_eq!(controller.attribute(&other, &faceless[1..2]).await.unwrap(), 1);
        drained(&app).await;
        controller.sync(None).await;
        assert_eq!(controller.reassign(&ada, &[photos[0].clone(), faceless[0].clone(), faceless[1].clone()], Some(&other)).await.unwrap(), 2);
        assert!(controller.photo_ids_of(&other).contains(&id(&faceless[0])), "the attribution moves too");
        drained(&app).await;
        controller.sync(None).await;
        assert_eq!(controller.reassign(&ada, &faceless, Some(&other)).await.unwrap(), 0, "nothing of theirs is left there");
        assert!(!controller.merge(&other, &other).await.unwrap());

        controller.forget(&[id(&photos[0]), "never seen".into()]);
        controller.forget(&["never seen".into()]);
        assert!(!controller.is_analysed(&id(&photos[0])));
        drained(&app).await;
        controller.dispose();
    });
}
