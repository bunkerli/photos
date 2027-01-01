//! The duplicates scan through the real backend: identical files, a re-encoded and resized copy,
//! and an unrelated picture. Opt-in: `cargo test -p bunkerli-app --test duplicates_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::sync::Arc;
use std::time::Duration;

use image::codecs::jpeg::JpegEncoder;
use bunkerli_app::jobs::{CancelToken, JobRun};
use bunkerli_photos::duplicates::{DuplicateKind, DuplicatesController};
use bunkerli_photos::file_header::PhotoFormat;
use bunkerli_photos::library::PhotoLibrary;
use bunkerli_photos::model::LibraryRef;
use bunkerli_photos::seed::{SeedOptions, picture, seed};
use bunkerli_app::session::VaultSession;

fn save(path: &std::path::Path, n: usize, width: u32, height: u32, quality: u8) {
    let file = std::fs::File::create(path).unwrap();
    JpegEncoder::new_with_quality(file, quality).encode_image(&picture(n, width, height)).unwrap();
}

#[test]
#[ignore]
fn the_scan_hashes_compares_and_groups() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let files = tempfile::tempdir().unwrap();
    let path = |name: &str| files.path().join(name);
    save(&path("Holiday.jpg"), 1, 640, 480, 92);
    save(&path("Holiday copy.jpg"), 1, 320, 240, 55);
    save(&path("Other.jpg"), 6, 640, 480, 92);
    save(&path("Twin.jpg"), 9, 640, 480, 92);
    std::fs::copy(path("Twin.jpg"), path("Twin again.jpg")).unwrap();
    let session = VaultSession::register(&backend.url, "dupes-live", "a good password", None, dir.path()).unwrap();
    seed(&session, &SeedOptions { count: 0, original_edge: 96, thumb_edge: 96, photos: ["Holiday.jpg", "Holiday copy.jpg", "Other.jpg", "Twin.jpg", "Twin again.jpg"].map(path).to_vec(), ..Default::default() }).unwrap();
    let app = bunkerli_photos::projections::open_photos(session).unwrap();
    app.sync_now().unwrap();
    runtime.block_on(async {
        app.sync.kick();
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();

        let lib = LibraryRef::main();
        let library = PhotoLibrary::new(app.clone(), lib.clone());
        let deadline = std::time::Instant::now() + Duration::from_secs(90);
        loop {
            let loading = library.clone();
            tokio::task::spawn_blocking(move || loading.reload()).await.unwrap().unwrap();
            if library.view().photos.len() == 5 {
                break;
            }
            let shown = || library.view().photos.iter().map(|p| format!("{} pending {}", p.name(), p.is_pending())).collect::<Vec<_>>();
            assert!(std::time::Instant::now() < deadline, "the five photos never showed: {:?}, pending operations {:?}", shown(), app.pending());
            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        let controller = DuplicatesController::new(app.clone(), lib, Arc::new(|| true));
        let run = JobRun::new(CancelToken::new(), Arc::new(|| true));
        controller.scan(&library, &run).await.unwrap();
        assert!(controller.loaded() && controller.error().is_none(), "{:?}", controller.error());

        let names = |clusters: &[bunkerli_photos::duplicates::DuplicateCluster]| -> Vec<Vec<String>> {
            let spaced = SeedOptions::default();
            let given = |taken: i64| ["Holiday", "Holiday copy", "Other", "Twin", "Twin again"][(taken as u64 - spaced.newest_ms) as usize / spaced.spacing_ms as usize - 1].to_string();
            clusters.iter().map(|c| { let mut n: Vec<String> = c.members.iter().map(|m| given(m.photo.captured_ms.unwrap())).collect(); n.sort(); n }).collect()
        };
        assert_eq!(names(&controller.exact()), vec![vec!["Twin".to_string(), "Twin again".to_string()]], "identical files are found without the thumbnail hashes");
        assert_eq!(names(&controller.duplicates()), vec![vec!["Holiday".to_string(), "Holiday copy".to_string()]], "a resized re-encode is the same picture");
        assert_eq!(controller.duplicates()[0].verdict.lost.len(), 1, "every other copy is explained");
        assert!(controller.duplicates()[0].members.iter().all(|m| m.record.pixels().is_some() && m.record.header_read()), "grouped originals are measured: {:?}", controller.duplicates()[0].members.iter().map(|m| m.record.clone()).collect::<Vec<_>>());
        let reread = DuplicatesController::new(app.clone(), LibraryRef::main(), Arc::new(|| true));
        reread.attach(&library);
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        loop {
            reread.refresh(None).await;
            let read = reread.duplicates().first().map(|c| c.members.iter().filter(|m| m.record.header_read() && m.record.format == Some(PhotoFormat::Jpeg) && m.record.jpeg_quality.is_some()).count());
            if read == Some(2) {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "the header fields never reached the index");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        reread.detach();

        let before = controller.backlog();
        assert_eq!(before, 0, "nothing is left to hash or compare");

        controller.attach(&library);
        let cluster = controller.duplicates()[0].clone();
        assert_eq!(cluster.kind, DuplicateKind::Duplicates);
        controller.keep_apart(&cluster).await.unwrap();
        assert!(controller.duplicates().is_empty(), "kept apart, they are no longer duplicates");

        let again = DuplicatesController::new(app.clone(), LibraryRef::main(), Arc::new(|| true));
        again.attach(&library);
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        loop {
            again.refresh(None).await;
            if again.duplicates().is_empty() {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "the verdict never reached the index");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        assert_eq!(again.exact().len(), 1);
    });
}
