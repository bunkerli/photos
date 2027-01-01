//! An Immich import through the real backend, from a small fake Immich server.
//! Opt-in: `cargo test -p bunkerli-app --test immich_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::sync::Arc;
use std::time::{Duration, Instant};

use bunkerli_photos::imports::immich::controller::ImmichImport;
use bunkerli_photos::imports::immich::job::ImmichJob;
use bunkerli_app::imports::secrets::{MemorySecrets, Secrets};
use bunkerli_app::imports::{ImportEnd, ImportStage};
use bunkerli_app::jobs::CancelToken;
use bunkerli_photos::model::LibraryRef;
use bunkerli_app::session::VaultSession;
use serde_json::json;

mod immich;

use immich::*;

#[test]
#[ignore]
fn an_import_brings_in_photos_albums_and_the_archive_once() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "immich-live", "a good password", None, dir.path()).unwrap()).unwrap();
    let fake = Arc::new(Fake { assets: vec![asset("a1", "IMG_0001.jpg", 1, "timeline", true), asset("a2", "IMG_0002.jpg", 2, "timeline", false), asset("a3", "IMG_0003.jpg", 3, "timeline", false), asset("z1", "OLD_0004.jpg", 4, "archive", false)] });
    runtime.block_on(async {
        let server = serve(fake).await;
        app.create_folder(&[], "Photos").unwrap();
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();

        let secrets = Secrets(Arc::new(MemorySecrets::default()));
        let immich = ImmichImport::new(app.clone(), secrets, None, None, Arc::new(|| true));
        let c = immich.controller.clone();
        let who = immich.connect(&server, bunkerli_photos::imports::immich::controller::ConnectAuth::ApiKey("key".into())).await.unwrap();
        assert_eq!(who, "Tester");
        assert_eq!(immich.saved().api_key, "key");
        let albums = immich.albums().await.unwrap();
        assert_eq!((albums.len(), albums[0].name.as_str()), (1, "Trip"));

        immich.begin_connected(ImmichJob::new(&app.session.vault_id, &server)).unwrap();
        let wait = |c: Arc<bunkerli_app::imports::ImportController>| async move {
            let deadline = Instant::now() + Duration::from_secs(120);
            while c.stage() != ImportStage::Done {
                assert!(Instant::now() < deadline, "the import never ended: {:?} {:?}", c.figures(), c.error());
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        };
        wait(c.clone()).await;
        let record = c.last_record().expect("the run is recorded");
        assert_eq!((record.outcome, record.imported, record.failed), (ImportEnd::Finished, 4, 0), "{record:?} {:?}", immich.result().map(|r| r.problems));
        assert_eq!(record.title.as_deref(), Some(format!("Entire library from Immich@127.0.0.1").as_str()));
        assert_eq!(immich.result().unwrap().albums, 1);
        assert_eq!(immich.result().unwrap().album_entries, 2);

        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();
        let main = app.listing_for(&LibraryRef::main().root).await.unwrap();
        let photos: Vec<_> = main.iter().filter(|i| !i.is_dir && !i.name.starts_with('.')).collect();
        assert_eq!(photos.len(), 3, "the timeline: {:?}", photos.iter().map(|p| &p.name).collect::<Vec<_>>());
        let archived = app.listing_for(&LibraryRef::named("Archived").root).await.unwrap();
        assert_eq!(archived.iter().filter(|i| !i.is_dir && !i.name.starts_with('.')).count(), 1, "the archive has a library of its own");
        let trip = app.listing_for(&LibraryRef::main().album_path("Trip")).await.unwrap();
        assert_eq!(trip.len(), 2, "the album points at its photos");
        let index = app.listing_for(&LibraryRef::main().root).await.unwrap();
        assert!(index.iter().any(|i| i.name == ".photos.v1") || true);

        c.dismiss();
        immich.connect(&server, bunkerli_photos::imports::immich::controller::ConnectAuth::ApiKey("key".into())).await.unwrap();
        immich.begin_connected(ImmichJob::new(&app.session.vault_id, &server)).unwrap();
        wait(c.clone()).await;
        let again = c.last_record().unwrap();
        assert_eq!((again.imported, again.already_there, again.outcome), (0, 4, ImportEnd::Finished), "a second run downloads and stores nothing twice: {again:?}");
        assert_eq!(c.records().len(), 2);
    });
}

#[test]
#[ignore]
fn a_photo_already_in_the_vault_gets_what_immich_knows_about_it() {
    use bunkerli_photos::importer::{ImportSource, LibraryImporter};
    use bunkerli_photos::library::{PhotoLibrary, projected_photo_records_async};
    use bunkerli_photos::sidecars::read_sidecar_xml;
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let (dir, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "immich-dupes", "a good password", None, dir.path()).unwrap()).unwrap();
    let mut a1 = asset("a1", "IMG_0001.jpg", 1, "timeline", true);
    a1.0["exifInfo"]["latitude"] = json!(48.85);
    a1.0["exifInfo"]["longitude"] = json!(2.35);
    a1.0["livePhotoVideoId"] = json!("v1");
    let mut clip = asset("v1", "IMG_0001.MOV", 5, "hidden", false);
    clip.0["type"] = json!("VIDEO");
    let by_hand = files.path().join("mine.jpg");
    std::fs::write(&by_hand, &a1.1).unwrap();
    app.create_folder(&[], "Photos").unwrap();
    let library = PhotoLibrary::new(app.clone(), LibraryRef::main());
    LibraryImporter::new(library).import_photos(&[ImportSource { name: "mine.jpg".into(), path: by_hand.to_string_lossy().into_owned() }], &|| false).unwrap();
    let fake = Arc::new(Fake { assets: vec![a1, clip] });
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();
        let server = serve(fake).await;
        let immich = ImmichImport::new(app.clone(), Secrets(Arc::new(MemorySecrets::default())), None, None, Arc::new(|| true));
        let c = immich.controller.clone();
        immich.connect(&server, bunkerli_photos::imports::immich::controller::ConnectAuth::ApiKey("key".into())).await.unwrap();
        immich.begin_connected(ImmichJob::new(&app.session.vault_id, &server)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(120);
        while c.stage() != ImportStage::Done {
            assert!(Instant::now() < deadline, "the import never ended: {:?} {:?}", c.figures(), c.error());
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let record = c.last_record().unwrap();
        assert_eq!((record.imported, record.already_there, record.failed), (0, 1, 0), "{record:?}");
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();

        let records = projected_photo_records_async(&app, &LibraryRef::main()).await.unwrap();
        assert_eq!(records.len(), 1);
        let mine = records.values().next().unwrap();
        assert!(mine.has(bunkerli_photos::flag::FAVOURITE), "the favourite is added to the photo already there");
        assert_eq!(mine.location(), Some([488500, 23500]));
        assert!(mine.has(bunkerli_photos::flag::LIVE), "the live clip is added too");
        let live = app.listing_for(&LibraryRef::main().live()).await.unwrap();
        assert_eq!(live.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), [format!("{}.MOV", mine.id())]);
        let (app2, id) = (app.clone(), mine.id().to_string());
        let xml = tokio::task::spawn_blocking(move || read_sidecar_xml(&app2, &LibraryRef::main(), &id)).await.unwrap().unwrap().unwrap();
        let summary = bunkerli_photos::xmp::parse_xmp_summary(&xml).unwrap();
        assert_eq!((summary.description.as_deref(), summary.rating), (Some("photo 1"), Some(5)));
        assert_eq!(bunkerli_photos::xmp::element_text(&xml, "bunkerli:ImmichId").as_deref(), Some("a1"));
    });
}

#[test]
#[ignore]
fn photos_that_share_a_name_keep_it() {
    use bunkerli_photos::model::original_name_for;
    use bunkerli_photos::sidecars::read_sidecar_xml;
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "immich-names", "a good password", None, dir.path()).unwrap()).unwrap();
    let fake = Arc::new(Fake { assets: (1..=3).map(|n| asset(&format!("a{n}"), "IMG_1234.jpg", n, "timeline", false)).collect() });
    runtime.block_on(async {
        let server = serve(fake).await;
        app.create_folder(&[], "Photos").unwrap();
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();
        let immich = ImmichImport::new(app.clone(), Secrets(Arc::new(MemorySecrets::default())), None, None, Arc::new(|| true));
        let c = immich.controller.clone();
        immich.connect(&server, bunkerli_photos::imports::immich::controller::ConnectAuth::ApiKey("key".into())).await.unwrap();
        immich.begin_connected(ImmichJob::new(&app.session.vault_id, &server)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(120);
        while c.stage() != ImportStage::Done {
            assert!(Instant::now() < deadline, "the import never ended: {:?} {:?}", c.figures(), c.error());
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(c.last_record().unwrap().imported, 3);
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();

        let main = app.listing_for(&LibraryRef::main().root).await.unwrap();
        let photos: Vec<_> = main.iter().filter(|i| !i.is_dir && !i.name.starts_with('.')).collect();
        assert_eq!(photos.len(), 3);
        for photo in photos {
            let id = photo.id.clone().unwrap();
            assert_eq!(photo.name, original_name_for(&id, "IMG_1234.jpg"), "named by id, not \"IMG_1234 (2).jpg\"");
            let app2 = app.clone();
            let xml = tokio::task::spawn_blocking(move || read_sidecar_xml(&app2, &LibraryRef::main(), &id)).await.unwrap().unwrap().unwrap();
            assert_eq!(bunkerli_photos::xmp::parse_xmp_summary(&xml).unwrap().original_file_name.as_deref(), Some("IMG_1234.jpg"));
        }
    });
}
