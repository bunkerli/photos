//! A big drop of photos as an import with a record, through the real backend.
//! Opt-in: `cargo test -p bunkerli-app --test imports_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::time::{Duration, Instant};

use image::codecs::jpeg::JpegEncoder;
use bunkerli_app::imports::hub::ImportsHub;
use bunkerli_photos::imports::hub::PhotoImports;
use bunkerli_app::imports::{ImportEnd, ImportStage};
use bunkerli_app::jobs::CancelToken;
use bunkerli_photos::importer::ImportSource;
use bunkerli_photos::library::PhotoLibrary;
use bunkerli_photos::model::LibraryRef;
use bunkerli_photos::seed::picture;
use bunkerli_app::session::VaultSession;

#[test]
#[ignore]
fn a_big_drop_is_an_import_with_a_record() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let files = tempfile::tempdir().unwrap();
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "imports-live", "a good password", None, dir.path()).unwrap()).unwrap();
    let sources: Vec<ImportSource> = (0..25)
        .map(|n| {
            let path = files.path().join(format!("IMG_{:04}.jpg", 2000 + n));
            JpegEncoder::new_with_quality(std::fs::File::create(&path).unwrap(), 90).encode_image(&picture(n, 160, 120)).unwrap();
            ImportSource { name: format!("IMG_{:04}.jpg", 2000 + n), path: path.to_string_lossy().into_owned() }
        })
        .collect();
    runtime.block_on(async {
        app.create_folder(&[], "Photos").unwrap();
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();
        let library = PhotoLibrary::new(app.clone(), LibraryRef::main());
        let hub = ImportsHub::new();
        let dropped = hub.enable_dropped(&app);
        let controller = dropped.controller.clone();
        let heard = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = heard.clone();
        let _listening = controller.listen(std::sync::Arc::new(move || {
            counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }));

        dropped.begin(library, "Library".into(), sources);
        let deadline = Instant::now() + Duration::from_secs(90);
        while controller.stage() != ImportStage::Done {
            assert!(Instant::now() < deadline, "the import never ended: {:?}", controller.figures());
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(heard.load(std::sync::atomic::Ordering::SeqCst) > 2, "progress is told as it happens");
        let record = controller.last_record().expect("the run is recorded");
        assert_eq!((record.source.as_str(), record.outcome, record.imported, record.failed), ("Dropped files", ImportEnd::Finished, 25, 0), "{record:?}");
        assert_eq!(record.detail, "Dropped into Library");
        assert_eq!(hub.past().len(), 1);

        controller.dismiss();
        assert_eq!(controller.stage(), ImportStage::Idle);

        let again = ImportsHub::new();
        again.enable_dropped(&app);
        assert_eq!(again.past().len(), 1, "the record is kept for the next launch");
    });
}
