//! Google Photos and Apple Photos imports through the real backend.
//! Opt-in: `cargo test -p bunkerli-app --test photo_imports_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use image::codecs::jpeg::JpegEncoder;
use bunkerli_photos::imports::apple::ApplePhotosImport;
use bunkerli_photos::imports::takeout::controller::TakeoutImport;
use bunkerli_app::imports::{ImportController, ImportEnd, ImportStage};
use bunkerli_app::jobs::CancelToken;
use bunkerli_photos::device_backup::{DeviceAlbum, DeviceAsset, DeviceLibrarySlot, DevicePhotoLibrary, DeviceResource};
use bunkerli_photos::model::LibraryRef;
use bunkerli_photos::seed::picture;
use bunkerli_app::session::VaultSession;

fn jpeg(n: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, 90).encode_image(&picture(n, 160, 120)).unwrap();
    bytes
}

async fn finished(c: &Arc<ImportController>) {
    let deadline = Instant::now() + Duration::from_secs(120);
    while c.stage() != ImportStage::Done {
        assert!(Instant::now() < deadline, "the import never ended: {:?} {:?}", c.figures(), c.error());
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

#[test]
#[ignore]
fn a_takeout_folder_brings_in_photos_metadata_and_albums() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let takeout = tempfile::tempdir().unwrap();
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "takeout-live", "a good password", None, dir.path()).unwrap()).unwrap();
    let year = takeout.path().join("Takeout/Google Photos/Photos from 2023");
    write(&year.join("IMG_0001.jpg"), &jpeg(1));
    write(&year.join("IMG_0001.jpg.supplemental-metadata.json"), br#"{"title":"IMG_0001.jpg","description":"On the beach","photoTakenTime":{"timestamp":"1690000000"},"geoData":{"latitude":48.85,"longitude":2.35},"favorited":true}"#);
    write(&year.join("IMG_0002.jpg"), &jpeg(2));
    write(&year.join("IMG_0002.jpg.supplemental-metadata.json"), br#"{"title":"IMG_0002.jpg","photoTakenTime":{"timestamp":"1690100000"}}"#);
    write(&year.join("IMG_0003.jpg"), &jpeg(3));
    write(&year.join("IMG_0003.jpg.supplemental-metadata.json"), br#"{"title":"IMG_0003.jpg","photoTakenTime":{"timestamp":"1690200000"},"trashed":true}"#);
    let trip = takeout.path().join("Takeout/Google Photos/Trip");
    write(&trip.join("IMG_0001.jpg"), &jpeg(1));
    write(&trip.join("IMG_0001.jpg.supplemental-metadata.json"), br#"{"title":"IMG_0001.jpg","photoTakenTime":{"timestamp":"1690000000"}}"#);
    write(&trip.join("metadata.json"), br#"{"title":"Trip","description":"Paris"}"#);
    write(&takeout.path().join("Takeout/Other/stray.jpg"), &jpeg(9));
    runtime.block_on(async {
        app.create_folder(&[], "Photos").unwrap();
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();
        let import = TakeoutImport::new(app.clone(), None, None, Arc::new(|| true));
        import.begin(Vec::new(), vec![takeout.path().to_string_lossy().into_owned()], true, true, 3);
        let c = import.import.controller.clone();
        finished(&c).await;
        let record = c.last_record().unwrap();
        assert_eq!((record.outcome, record.imported, record.failed), (ImportEnd::Finished, 2, 0), "{record:?} {:?}", import.import.result().map(|r| r.problems));
        assert_eq!(record.title.as_deref(), Some(format!("Google Photos from {}", takeout.path().file_name().unwrap().to_string_lossy()).as_str()));
        let result = import.import.result().unwrap();
        assert_eq!((result.albums, result.album_entries), (1, 1), "the album folder becomes an album");
        assert!(result.problems.iter().any(|p| p.contains("trash")) && result.problems.iter().any(|p| p.contains("outside Google Photos")), "{:?}", result.problems);
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();
        let photos = app.listing_for(&LibraryRef::main().root).await.unwrap().into_iter().filter(|i| !i.is_dir && !i.name.starts_with('.')).count();
        assert_eq!(photos, 2);
        assert_eq!(app.listing_for(&LibraryRef::main().album_path("Trip")).await.unwrap().len(), 1);

        c.dismiss();
        import.begin(Vec::new(), vec![takeout.path().to_string_lossy().into_owned()], true, true, 3);
        finished(&c).await;
        let again = c.last_record().unwrap();
        assert_eq!((again.imported, again.already_there, again.outcome), (0, 2, ImportEnd::Finished), "{again:?}");
    });
}

struct FakeLibrary {
    assets: Vec<DeviceAsset>,
    files: HashMap<String, Vec<u8>>,
}

impl DevicePhotoLibrary for FakeLibrary {
    fn changes_since(&self, _: Option<f64>) -> Vec<DeviceAsset> {
        self.assets.clone()
    }
    fn all_assets(&self, include_hidden: bool) -> Vec<DeviceAsset> {
        self.assets.iter().filter(|a| include_hidden || !a.hidden).cloned().collect()
    }
    fn materialize(&self, id: &str, destination: &str, resource: DeviceResource) -> bool {
        let key = match resource {
            DeviceResource::Original => id.to_string(),
            DeviceResource::Edited => format!("{id}#edited"),
            DeviceResource::LiveClip => format!("{id}#clip"),
        };
        self.files.get(&key).is_some_and(|bytes| std::fs::write(destination, bytes).is_ok())
    }
    fn albums(&self) -> Vec<DeviceAlbum> {
        vec![DeviceAlbum { id: "al1".into(), title: "Family".into() }]
    }
    fn album_asset_ids(&self, _: &str) -> Vec<String> {
        vec!["A".into(), "B".into()]
    }
}

#[test]
#[ignore]
fn the_apple_photos_library_is_imported_with_albums_and_a_hidden_library() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "apple-live", "a good password", None, dir.path()).unwrap()).unwrap();
    let asset = |id: &str, name: &str, hidden: bool, n: i64| DeviceAsset {
        id: id.into(),
        file_name: name.into(),
        created_seconds: 1_690_000_000.0 + n as f64 * 1000.0,
        is_video: false,
        is_live_photo: false,
        favorite: id == "A",
        latitude: None,
        longitude: None,
        duration_seconds: None,
        hidden,
        edited_file_name: (id == "B").then(|| "Render.jpg".to_string()),
    };
    let library = Arc::new(FakeLibrary {
        assets: vec![asset("A", "IMG_1.jpg", false, 1), asset("B", "IMG_2.jpg", false, 2), asset("H", "IMG_3.jpg", true, 3)],
        files: HashMap::from([("A".to_string(), jpeg(1)), ("B".to_string(), jpeg(2)), ("B#edited".to_string(), jpeg(5)), ("H".to_string(), jpeg(3))]),
    });
    let slot = Arc::new(DeviceLibrarySlot::default());
    slot.set(library);
    runtime.block_on(async {
        app.create_folder(&[], "Photos").unwrap();
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();
        let import = ApplePhotosImport::new(app.clone(), slot, None, None, Arc::new(|| true));
        import.begin(true, true, true, 3);
        let c = import.import.controller.clone();
        finished(&c).await;
        let record = c.last_record().unwrap();
        assert_eq!((record.outcome, record.imported, record.failed), (ImportEnd::Finished, 4, 0), "{record:?} {:?}", import.import.result().map(|r| r.problems));
        let result = import.import.result().unwrap();
        assert_eq!((result.albums, result.album_entries), (1, 2));
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();
        let main = app.listing_for(&LibraryRef::main().root).await.unwrap().into_iter().filter(|i| !i.is_dir && !i.name.starts_with('.')).collect::<Vec<_>>();
        assert_eq!(main.len(), 3, "two photos and the edited version: {:?}", main.iter().map(|m| &m.name).collect::<Vec<_>>());
        assert!(main.iter().all(|m| bunkerli_photos::model::photo_id_of_original(&m.name).is_some()), "named by id");
        let hidden = app.listing_for(&LibraryRef::named("Hidden").root).await.unwrap().into_iter().filter(|i| !i.is_dir && !i.name.starts_with('.')).count();
        assert_eq!(hidden, 1);
        assert_eq!(app.listing_for(&LibraryRef::main().album_path("Family")).await.unwrap().len(), 2);
    });
}
