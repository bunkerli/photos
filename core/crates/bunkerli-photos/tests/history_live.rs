//! The history index against the real backend. Opt-in:
//! `cargo test -p bunkerli-app --test history_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::time::{Duration, Instant};

use bunkerli_app::history::{HistoryIndex, changes_for, name_for, restore_app_to, version_thumbnails};
use bunkerli_photos::importer::{ImportSource, LibraryImporter};
use bunkerli_photos::library::PhotoLibrary;
use bunkerli_photos::model::LibraryRef;
use bunkerli_app::session::VaultSession;

#[test]
#[ignore]
fn commits_that_change_photos_are_listed_newest_first() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let backend = runtime.block_on(backend::Backend::start());
    let (dir, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "historian", "a good password", None, dir.path()).unwrap()).unwrap();
    let library = PhotoLibrary::new(app.clone(), LibraryRef::main());
    let importer = LibraryImporter::new(library.clone());
    for (i, name) in ["IMG_20240101_120000.jpg", "IMG_20240102_120000.jpg"].iter().enumerate() {
        let path = files.path().join(name);
        image::RgbImage::from_fn(32, 32, |x, y| image::Rgb([(i * 90) as u8, x as u8, y as u8])).save(&path).unwrap();
        importer.import_photos(&[ImportSource { name: name.to_string(), path: path.to_string_lossy().into_owned() }], &|| false).unwrap();
        let deadline = Instant::now() + Duration::from_secs(60);
        while app.pending().unwrap().0 > 0 {
            assert!(Instant::now() < deadline, "never sent");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let root = vec!["Photos".to_string()];
    assert_eq!(name_for(&root), "history.photos.v3");
    let activities = bunkerli_app::jobs::activity::ActivityRegistry::new();
    let index = HistoryIndex::reporting(app.session.clone(), root, Some(activities.clone()));
    assert!(index.catch_up(&|| true));
    let shown = activities.by_id("history-index").expect("a catch-up with commits to index shows on Sync");
    assert_eq!((shown.description.as_str(), shown.state), ("Indexing history", bunkerli_app::jobs::activity::ActivityState::Done));
    let page = index.page(None, 30).unwrap();
    assert!(!page.entries.is_empty());
    assert!(page.entries.iter().all(|e| e.changes > 0));
    assert!(page.entries.windows(2).all(|w| w[0].commit.seq > w[1].commit.seq), "newest first");
    let covered = index.coverage().unwrap();
    assert_eq!(covered.covered, covered.total);
    let again = HistoryIndex::new(app.session.clone(), vec!["Photos".into()]);
    assert_eq!(again.page(None, 30).unwrap().entries.len(), page.entries.len(), "listed from the root this device kept, before any catch-up");
    assert!(again.catch_up(&|| true));
    assert_eq!(again.page(None, 30).unwrap().entries.len(), page.entries.len());

    let oldest = page.entries.last().unwrap();
    let changes = changes_for(&app.session, &["Photos".to_string()], &oldest.commit, false).unwrap();
    assert_eq!(changes.len() as u64, oldest.changes);
    let thumbs = version_thumbnails(&app.session, &changes, oldest.commit.parents.first().map(String::as_str), &oldest.commit.root_hash);
    assert!(thumbs.len() <= changes.len());
    let path = files.path().join("IMG_20240103_120000.jpg");
    image::RgbImage::from_fn(32, 32, |x, y| image::Rgb([200, x as u8, y as u8])).save(&path).unwrap();
    importer.import_photos(&[ImportSource { name: "IMG_20240103_120000.jpg".into(), path: path.to_string_lossy().into_owned() }], &|| false).unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    while app.pending().unwrap().0 > 0 {
        assert!(Instant::now() < deadline, "never sent");
        std::thread::sleep(Duration::from_millis(50));
    }
    let before = app.session.head_root().unwrap();
    restore_app_to(&app, &["Photos".to_string()], &oldest.commit.root_hash, &oldest.commit.ts).unwrap();
    assert_ne!(app.session.head_root().unwrap(), before, "restoring an earlier version makes a new commit");
}
