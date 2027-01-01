//! Photo search through the real backend, with a stand-in for the models.
//! Opt-in: `cargo test -p bunkerli-app --test search_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bunkerli_app::jobs::CancelToken;
use bunkerli_photos::editor::PhotoEditor;
use bunkerli_photos::importer::{ImportSource, LibraryImporter};
use bunkerli_photos::library::PhotoLibrary;
use bunkerli_photos::media::PhotoMedia;
use bunkerli_photos::model::{DEFAULT_HIDDEN_LIBRARY_NAME, LibraryRef};
use bunkerli_photos::sidecars::PhotoSidecars;
use bunkerli_photos::semantic::{DIMENSIONS, IMAGE_VALUES, MODEL_ID, SemanticVectorFile, normalized};
use bunkerli_photos::semantic_projection::{embedding_vectors, embeddings_index};
use bunkerli_photos::semantic_search::{SemanticEncoder, SemanticHookSlot, SemanticSearchService};
use bunkerli_photos::seed::{SeedOptions, seed};
use bunkerli_app::session::VaultSession;
use bunkerli_app::synced_settings::{SyncedSettings, SyncedVaultSettings};
use bunkerli_app::vault::device_id;

/// A vector from the picture's mean colour per channel, so different pictures point different
/// ways; a query is answered with the first picture's vector.
#[derive(Default)]
struct FakeEncoder {
    made: Mutex<Vec<Vec<f32>>>,
}

impl SemanticEncoder for FakeEncoder {
    fn encode_image(&self, pixels: Vec<f32>) -> Option<Vec<f32>> {
        assert_eq!(pixels.len(), IMAGE_VALUES);
        let plane = IMAGE_VALUES / 3;
        let mut out = vec![0.01f32; DIMENSIONS];
        for c in 0..3 {
            out[c] = pixels[c * plane..(c + 1) * plane].iter().sum::<f32>() / plane as f32 + 3.0;
        }
        self.made.lock().unwrap().push(out.clone());
        Some(out)
    }

    fn encode_text(&self, input_ids: Vec<i32>, attention_mask: Vec<i32>) -> Option<Vec<f32>> {
        assert_eq!((input_ids.len(), attention_mask.len()), (77, 77));
        self.made.lock().unwrap().first().cloned()
    }

    fn tokenizer(&self) -> Option<String> {
        let letters = ('a'..='z').flat_map(|c| [c.to_string(), format!("{c}</w>")]);
        let mut vocab: serde_json::Map<String, serde_json::Value> = letters.enumerate().map(|(id, token)| (token, id.into())).collect();
        vocab.insert("<|startoftext|>".into(), 49406.into());
        vocab.insert("<|endoftext|>".into(), 49407.into());
        Some(serde_json::json!({"model": {"vocab": vocab, "merges": []}}).to_string())
    }
}

#[test]
#[ignore]
fn the_index_job_makes_vectors_in_one_batch_and_search_finds_the_closest() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let session = VaultSession::register(&backend.url, "search-user", "a good password", None, dir.path()).unwrap();
    seed(&session, &SeedOptions { count: 3, original_edge: 96, thumb_edge: 64, ..Default::default() }).unwrap();
    let app = bunkerli_photos::projections::open_photos(session).unwrap();
    app.sync_now().unwrap();
    runtime.block_on(async {
        app.sync.kick();
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();
    });
    let synced = SyncedSettings::open(app.clone(), &app.session.dir.join("synced_settings.json"), &device_id(&app.session.dir));
    let power = bunkerli_app::jobs::gate::PowerPolicy::new();
    let service = SemanticSearchService::new(app.clone(), synced.clone(), power);
    let encoder = Arc::new(FakeEncoder::default());
    service.encoder.set(encoder.clone());
    synced.update(|s, stamp| SyncedVaultSettings { photo_search_only_while_charging: Some(stamp.of(false)), ..s.clone() }).unwrap();
    service.set_enabled(true).unwrap();
    assert!(service.enabled());
    runtime.block_on(async {
        app.jobs.start();
        app.jobs.poke();

        let lib = LibraryRef::main().root.join("/");
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let rows = app.store.read(|db| embeddings_index(db, &lib)).unwrap();
            if rows.len() == 3 {
                assert!(rows.iter().all(|r| r.model == MODEL_ID));
                break;
            }
            assert!(Instant::now() < deadline, "never indexed: {} of 3", rows.len());
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(encoder.made.lock().unwrap().len(), 3, "each photo is encoded once");

        let found = tokio::task::spawn_blocking({
            let service = service.clone();
            move || service.search(&LibraryRef::main(), "a dog running through snow", &CancelToken::new())
        })
        .await
        .unwrap()
        .unwrap();
        assert!(!found.is_empty());
        let stored = app.store.read(|db| embedding_vectors(db, &lib, std::slice::from_ref(&found[0]))).unwrap();
        let first = normalized(&encoder.made.lock().unwrap()[0]).unwrap();
        let expected = SemanticVectorFile::quantize(MODEL_ID, "x", &first).unwrap();
        assert_eq!(SemanticVectorFile::try_decode(&stored[&found[0]]).unwrap().values, expected.values, "the best match is the photo the query points at");

        app.sync.kick();
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();
        let root = app.local_root().unwrap().unwrap();
        let index = app.cx.engine.lookup(&root, &LibraryRef::main().search()).await.unwrap();
        assert!(index.is_some(), "the vectors reached the vault's .search.v1 index");

    });

    let library = PhotoLibrary::new(app.clone(), LibraryRef::main());
    let media = PhotoMedia::new(library.clone());
    let mut importing = LibraryImporter::new(library.clone());
    importing.semantic = Some(Arc::new(SemanticHookSlot(Mutex::new(Some(Arc::downgrade(&service))))));
    let importer = Arc::new(importing);
    let editor = PhotoEditor::new(library.clone(), Arc::new(PhotoSidecars::new(library.clone())), importer.clone(), media);
    let files = tempfile::tempdir().unwrap();
    let path = files.path().join("IMG_20240105_120000.jpg");
    image::RgbImage::from_fn(96, 64, |x, y| image::Rgb([200, (x * 2) as u8, (y * 3) as u8])).save(&path).unwrap();
    let source = ImportSource { name: "IMG_20240105_120000.jpg".into(), path: path.to_string_lossy().into_owned() };
    assert_eq!(importer.import_photos(&[source], &|| false).unwrap().added, 1);
    let rows_of = |lib: &LibraryRef| app.store.read(|db| embeddings_index(db, &lib.root.join("/"))).unwrap().len();
    let until = |what: &str, done: &dyn Fn() -> bool| {
        let deadline = Instant::now() + Duration::from_secs(60);
        while !done() {
            assert!(Instant::now() < deadline, "never: {what}");
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    app.sync.kick();
    app.jobs.poke();
    until("the imported photo has a vector", &|| rows_of(&LibraryRef::main()) == 4);
    assert_eq!(encoder.made.lock().unwrap().len(), 4, "made once, while importing");

    library.reload().unwrap();
    let photos = library.view().timeline.clone();
    let controller = service.controller_for(&LibraryRef::main());
    assert!(photos.iter().all(|p| !controller.needs_rekey(p) && !controller.needs_embedding(p)));
    assert!(!controller.is_rebuilding(&photos));
    let cancelled = CancelToken::new();
    cancelled.cancel();
    assert!(service.search(&LibraryRef::main(), "snow", &cancelled).unwrap().is_empty());
    assert!(service.search(&LibraryRef::main(), "   ", &CancelToken::new()).unwrap().is_empty());

    let hidden = LibraryRef::named(DEFAULT_HIDDEN_LIBRARY_NAME);
    assert_eq!(editor.move_to_library(&[photos[0].clone()], &hidden, vec![], &std::collections::BTreeSet::new()).unwrap().0.len(), 1);
    app.sync.kick();
    app.jobs.poke();
    until("the vector moves with the photo", &|| rows_of(&hidden) == 1 && rows_of(&LibraryRef::main()) == 3);
    assert_eq!(encoder.made.lock().unwrap().len(), 5, "a photo moved to another library is encoded for that library");

    service.set_enabled(false).unwrap();
    until("turning search off clears this device's vectors", &|| rows_of(&LibraryRef::main()) == 0 && rows_of(&hidden) == 0);
    assert!(service.search(&LibraryRef::main(), "snow", &CancelToken::new()).unwrap().is_empty());
    controller.dispose();
    service.dispose();
    app.jobs.stop_all();
}
