//! Merging duplicate photos through the real backend: albums, favorite, live clip and sidecar
//! fields reach the photo kept, several groups land as one version, a bundle whose upload fails
//! changes nothing, and Undo puts everything back. Opt-in:
//! `cargo test -p bunkerli-photos --test duplicate_merge_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::sync::Arc;
use std::time::{Duration, Instant};

use image::codecs::jpeg::JpegEncoder;
use bunkerli_app::files::IndexEdits;
use bunkerli_app::history::HistoryIndex;
use bunkerli_app::jobs::{CancelToken, JobRun};
use bunkerli_app::session::VaultSession;
use bunkerli_app::uploads::{UploadOptions, UploadRequest};
use bunkerli_app::vault::VaultApp;
use bunkerli_photos::albums::AlbumEditor;
use bunkerli_photos::duplicate_merge::{MergeField, MergeUndos};
use bunkerli_photos::duplicates::DuplicatesController;
use bunkerli_photos::editor::PhotoEditor;
use bunkerli_photos::flag;
use bunkerli_photos::importer::LibraryImporter;
use bunkerli_photos::library::{PhotoLibrary, futures_block};
use bunkerli_photos::media::PhotoMedia;
use bunkerli_photos::model::*;
use bunkerli_photos::record::{flag_op, set_field_op};
use bunkerli_photos::seed::{SeedOptions, picture, seed};
use bunkerli_photos::sidecars::PhotoSidecars;
use bunkerli_photos::xmp::{SidecarData, build_xmp};
use serde_json::{Value, json};

fn save(path: &std::path::Path, n: usize) {
    let file = std::fs::File::create(path).unwrap();
    JpegEncoder::new_with_quality(file, 90).encode_image(&picture(n, 320, 240)).unwrap();
}

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(90);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn idle(app: &VaultApp) -> bool {
    app.pending().unwrap().0 == 0
}

fn versions(app: &Arc<VaultApp>) -> usize {
    let index = HistoryIndex::new(app.session.clone(), vec!["Photos".into()]);
    assert!(index.catch_up(&|| true));
    index.page(None, 200).unwrap().entries.len()
}

#[test]
#[ignore]
fn groups_merge_into_the_keeper_in_one_version_and_undo_puts_them_back() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let (dir, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let path = |name: &str| files.path().join(name);
    for (name, n) in [("a.jpg", 1), ("b.jpg", 2), ("c.jpg", 3)] {
        save(&path(name), n);
    }
    std::fs::copy(path("b.jpg"), path("b2.jpg")).unwrap();
    std::fs::copy(path("c.jpg"), path("c2.jpg")).unwrap();
    std::fs::copy(path("a.jpg"), path("a2.jpg")).unwrap();
    std::fs::write(path("clip.mov"), b"not really a movie").unwrap();
    let session = VaultSession::register(&backend.url, "merge-live", "a good password", None, dir.path()).unwrap();
    let photos = ["a.jpg", "b.jpg", "b2.jpg", "c.jpg", "c2.jpg"].map(path).to_vec();
    seed(&session, &SeedOptions { count: 0, original_edge: 96, thumb_edge: 96, photos, live: vec![(path("a2.jpg"), path("clip.mov"))], ..Default::default() }).unwrap();
    let app = bunkerli_photos::projections::open_photos(session).unwrap();
    app.sync_now().unwrap();
    let lib = LibraryRef::main();
    let library = PhotoLibrary::new(app.clone(), lib.clone());
    let media = PhotoMedia::new(library.clone());
    let sidecars = Arc::new(PhotoSidecars::new(library.clone()));
    let importer = Arc::new(LibraryImporter::new(library.clone()));
    let editor = Arc::new(PhotoEditor::new(library.clone(), sidecars.clone(), importer, media));
    let albums = AlbumEditor::new(library.clone(), editor.clone());
    wait("the six photos show", || {
        library.reload().unwrap();
        library.view().photos.len() == 6
    });
    let spaced = SeedOptions::default();
    let photo = |n: u64| library.view().photos.iter().find(|p| p.captured_ms == Some((spaced.newest_ms + n * spaced.spacing_ms) as i64)).cloned().unwrap();
    let (a, b, b2, c, c2, a2) = (photo(1), photo(2), photo(3), photo(4), photo(5), photo(6));
    assert!(a2.live);
    let caption = |p: &Photo| sidecars.read(p).unwrap().map(|s| (s.original_file_name, s.description));
    let (a_caption, c_caption) = (caption(&a), caption(&c));
    assert!(a_caption.as_ref().is_some_and(|(name, description)| name.is_some() && description.is_none()));

    albums.create_album("Trip").unwrap();
    wait("the album is made", || idle(&app));
    library.reload().unwrap();
    albums.add_to_album("Trip", &[a2.clone(), c2.clone()]).unwrap();
    editor.set_favorite(&[a2.clone()], true).unwrap();
    for other in [&a2, &c2] {
        let record = other.record.clone().unwrap();
        let xml = path(&format!("{}.xmp", record.id()));
        std::fs::write(&xml, build_xmp(&SidecarData { description: Some("Lake".into()), latitude: Some(46.5), longitude: Some(8.0), ..Default::default() })).unwrap();
        let ops = vec![flag_op(&record.key, flag::XMP, true), set_field_op(&record.key, "loc", Value::Null, json!([465_000, 80_000]))];
        futures_block(app.add_uploads(
            &[UploadRequest { parent_path: lib.meta(), name: meta_name_for(record.id()), local_source_path: xml.to_string_lossy().into_owned() }],
            UploadOptions { index_edits: vec![IndexEdits { index_path: lib.index(), ops }], ..Default::default() },
            None,
        ))
        .unwrap();
    }
    wait("the copies' albums, favorite and sidecars are sent", || idle(&app));
    library.reload().unwrap();

    let controller = DuplicatesController::new(app.clone(), lib.clone(), Arc::new(|| true));
    runtime.block_on(controller.scan(&library, &JobRun::new(CancelToken::new(), Arc::new(|| true)))).unwrap();
    let group_of = |p: &Photo| controller.exact().iter().find(|g| g.members.iter().any(|m| m.photo.key() == p.key())).cloned().unwrap();
    assert_eq!(controller.exact().len(), 3);

    let first = editor.prepare_merge(&group_of(&a), &a.key()).unwrap();
    assert_eq!(first.adds.albums, vec!["Trip".to_string()]);
    assert!(first.adds.favorite && first.adds.live_clip && first.adds.deleted == 1);
    assert_eq!(first.adds.fields, vec![MergeField::Location, MergeField::Caption]);
    let second = editor.prepare_merge(&group_of(&b), &b.key()).unwrap();
    assert!(second.adds.albums.is_empty() && !second.adds.favorite && second.adds.fields.is_empty(), "an exact copy with nothing of its own adds nothing");

    let before = versions(&app);
    let undos = MergeUndos::default();
    let outcome = editor.merge_duplicates(vec![first, second], &undos).unwrap();
    assert_eq!((outcome.merged.len(), outcome.failed.len()), (2, 0), "{:?}", outcome.failed);
    let token = outcome.undo.clone().unwrap();
    library.reload().unwrap();
    let shown: Vec<String> = library.view().photos.iter().map(|p| p.key()).collect();
    assert!(!shown.contains(&a2.key()) && !shown.contains(&b2.key()), "the copies go at once, before the batch is sent");
    wait("the batch is sent", || idle(&app));
    assert_eq!(versions(&app), before + 1, "both groups are one version");

    library.reload().unwrap();
    let kept = library.photo_by_key(&a.key()).unwrap();
    assert!(kept.favorite && kept.live && kept.has_meta, "favorite, live clip and sidecar reach the keeper");
    assert_eq!(kept.record.as_ref().unwrap().location(), Some([465_000, 80_000]));
    let summary = sidecars.read(&kept).unwrap().unwrap();
    assert_eq!(summary.description.as_deref(), Some("Lake"));
    let in_trip = |p: &Photo| library.photos_in_album("Trip").unwrap().iter().any(|q| q.record_id() == p.record_id());
    assert!(in_trip(&a) && !in_trip(&a2), "the album entry is the keeper's now");
    let clips: Vec<String> = futures_block(app.listing_for(&lib.live())).unwrap().into_iter().map(|i| i.name).collect();
    assert_eq!(clips, vec![live_name_for(a.record_id().unwrap(), "mov")], "the clip is the keeper's now");

    let failing = editor.prepare_merge(&group_of(&c), &c.key()).unwrap();
    let uploads = failing.uploads();
    assert_eq!(uploads.len(), 1, "the keeper's new sidecar");
    std::fs::remove_file(&uploads[0]).unwrap();
    let outcome = editor.merge_duplicates(vec![failing], &undos).unwrap();
    assert_eq!((outcome.merged.len(), outcome.failed.len(), outcome.undo.is_none()), (0, 1, true));
    wait("the empty batch closes", || idle(&app));
    library.reload().unwrap();
    assert!(library.photo_by_key(&c2.key()).is_some_and(|p| p.record.is_some()), "the copy is not deleted when its metadata could not move");
    let c_now = library.photo_by_key(&c.key()).unwrap();
    assert!(caption(&c_now) == c_caption && !in_trip(&c) && in_trip(&c2), "nothing of the failed bundle landed");
    assert_eq!(versions(&app), before + 1, "a failed bundle makes no version");

    assert_eq!(editor.undo_merge("unknown", &undos).unwrap(), 0);
    assert_eq!(editor.undo_merge(&token, &undos).unwrap(), 2);
    wait("the undo is sent", || idle(&app));
    assert_eq!(versions(&app), before + 2, "Undo is one more version");
    library.reload().unwrap();
    for p in [&a2, &b2] {
        assert!(library.photo_by_key(&p.key()).is_some_and(|q| q.record.is_some()), "{} is back with its record", p.name());
    }
    let kept = library.photo_by_key(&a.key()).unwrap();
    assert!(!kept.favorite && !kept.live && caption(&kept) == a_caption && kept.record.as_ref().unwrap().location().is_none(), "the keeper is as it was");
    assert!(in_trip(&a2) && !in_trip(&a));
    let clips: Vec<String> = futures_block(app.listing_for(&lib.live())).unwrap().into_iter().map(|i| i.name).collect();
    assert_eq!(clips, vec![live_name_for(a2.record_id().unwrap(), "mov")]);
}
