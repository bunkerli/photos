//! Loading a library's pictures on a device that has none of them yet: tiles while the grid is
//! scrolled fast or the request is dropped, the viewer's neighbouring pages held back, originals
//! asked for ahead of time, and live photo clips. Against the real backend. Opt-in:
//! `cargo test -p bunkerli-photos --test media_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bunkerli_app::gate::{LoadPriority, TileWait};
use bunkerli_app::session::VaultSession;
use bunkerli_app::uploads::{UploadOptions, UploadRequest};
use bunkerli_core::network::Priority;
use bunkerli_core::vault::Op;
use bunkerli_photos::importer::{ImportSource, LibraryImporter};
use bunkerli_photos::library::PhotoLibrary;
use bunkerli_photos::media::{FastCheck, PhotoMedia, TileOutcome};
use bunkerli_photos::model::*;

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(90);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn settled(app: &bunkerli_app::vault::VaultApp) -> bool {
    let (open, failed) = app.pending().unwrap();
    assert_eq!(failed, 0, "an operation failed");
    open == 0
}

fn fake_hash(i: usize) -> String {
    format!("{i:064x}")
}

#[test]
#[ignore]
fn pictures_load_as_the_screen_needs_them() {
    let rt = bunkerli_core::blobs::runtime();
    let backend = rt.block_on(backend::Backend::start());
    let (dir, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "media", "a good password", None, dir.path()).unwrap()).unwrap();
    let library = PhotoLibrary::new(app.clone(), LibraryRef::main());
    let media = PhotoMedia::new(library.clone());
    let importer = LibraryImporter::new(library.clone());
    let mut sources = Vec::new();
    for (i, name) in ["IMG_20240101_120000.jpg", "IMG_20240102_120000.jpg"].iter().enumerate() {
        let path = files.path().join(name);
        image::RgbImage::from_fn(96, 64, |x, y| image::Rgb([(i * 120) as u8, (x * 2) as u8, (y * 3) as u8])).save(&path).unwrap();
        sources.push(ImportSource { name: name.to_string(), path: path.to_string_lossy().into_owned() });
    }
    assert_eq!(importer.import_photos(&sources, &|| false).unwrap().added, 2);
    wait("the import", || settled(&app));
    library.reload().unwrap();
    let photos = library.view().timeline.clone();
    let (first, second) = (photos[0].clone(), photos[1].clone());
    app.previews.clear().unwrap();
    let tile = |photo: Arc<Photo>, priority, rank, cancel, fast, browse| rt.block_on(media.tile_image(photo, priority, rank, cancel, fast, browse));

    let fast: FastCheck = Arc::new(|| true);
    assert_eq!(tile(first.clone(), LoadPriority::Low, None, None, Some(fast), false), TileOutcome::Deferred, "left alone while the grid is flung");
    let asked = Arc::new(AtomicUsize::new(0));
    let flung_later: FastCheck = {
        let asked = asked.clone();
        Arc::new(move || asked.fetch_add(1, Ordering::SeqCst) > 0)
    };
    assert_eq!(tile(first.clone(), LoadPriority::Low, Some(TileWait::Ranked(Arc::new(|| 1.0))), None, Some(flung_later), false), TileOutcome::Deferred, "flung while it waited its turn");
    let dropped = Arc::new(Op::default());
    dropped.cancel();
    assert_eq!(tile(first.clone(), LoadPriority::Low, None, Some(dropped.clone()), None, false), TileOutcome::Missing, "dropped before its turn");
    assert_eq!(tile(first.clone(), LoadPriority::High, None, Some(dropped.clone()), None, false), TileOutcome::Missing, "dropped as it began");
    let mut broken = (*first).clone();
    broken.thumb.as_mut().unwrap().hash = Some(fake_hash(1));
    assert_eq!(tile(Arc::new(broken), LoadPriority::High, None, None, None, false), TileOutcome::Missing, "a thumbnail that can't be fetched");
    let mut bare = (*first).clone();
    bare.original.hash = None;
    bare.original.id = None;
    bare.thumb = None;
    assert_eq!(tile(Arc::new(bare.clone()), LoadPriority::High, None, None, None, false), TileOutcome::Missing);
    assert!(matches!(tile(first.clone(), LoadPriority::Low, None, None, None, true), TileOutcome::Image(_)));

    let mut listed = (*first).clone();
    listed.original.hash = None;
    assert!(!media.has_original_locally(&listed) && !media.has_original_locally(&bare), "found by its id as the library lists it now");

    let release = media.hold_neighbours();
    let started = Arc::new(AtomicBool::new(false));
    let neighbour = rt.spawn({
        let (media, photo, started) = (media.clone(), second.clone(), started.clone());
        async move { media.viewer_original(&photo, Arc::new(Op::default()), LoadPriority::Low, Some(Arc::new(move || started.store(true, Ordering::SeqCst)))).await }
    });
    std::thread::sleep(Duration::from_millis(300));
    assert!(!started.load(Ordering::SeqCst), "held while the page on screen loads");
    let left = Arc::new(Op::default());
    let abandoned = rt.spawn({
        let (media, photo, left) = (media.clone(), (*first).clone(), left.clone());
        async move { media.viewer_original(&photo, left, LoadPriority::Low, None).await }
    });
    std::thread::sleep(Duration::from_millis(50));
    left.cancel();
    assert!(matches!(rt.block_on(abandoned).unwrap(), Err(bunkerli_crypto::Error::Cancelled)), "a page left while held asks for nothing");
    release();
    assert!(rt.block_on(neighbour).unwrap().unwrap().exists());
    assert!(started.load(Ordering::SeqCst));
    assert!(media.has_original_locally(&second));

    rt.block_on(media.warm_original(&first, None, false));
    rt.block_on(media.warm_original(&first, None, false));
    bunkerli_core::power::set_conserve(true);
    let mut other = (*first).clone();
    other.original.hash = Some(fake_hash(2));
    rt.block_on(media.warm_original(&other, None, true));
    bunkerli_core::power::set_conserve(false);
    rt.block_on(media.warm_original(&other, None, false));
    for i in 0..20_001 {
        other.original.hash = Some(fake_hash(10 + i));
        rt.block_on(media.warm_original(&other, Some(dropped.clone()), false));
    }

    assert_eq!(rt.block_on(media.live_clip_file(&first)).unwrap(), None, "a still photo has no clip");
    let _ = app.create_folder(&LibraryRef::main().root, LIVE_FOLDER);
    let clip = files.path().join("clip.mov");
    std::fs::write(&clip, b"\0\0\0\x18ftypqt  a short clip").unwrap();
    let upload = UploadRequest { parent_path: LibraryRef::main().live(), name: format!("{}.mov", first.record_id().unwrap()), local_source_path: clip.to_string_lossy().into_owned() };
    rt.block_on(app.add_uploads(&[upload], UploadOptions::default(), None)).unwrap();
    wait("the clip is uploaded", || settled(&app));
    let fetched = rt.block_on(media.live_clip_file(&first)).unwrap().expect("the clip is found by the photo's id");
    assert_eq!(std::fs::read(fetched).unwrap(), std::fs::read(&clip).unwrap());

    assert!(!media.prefetch_clip(&fake_hash(3), "nowhere.mov"), "a clip that can't be read");
    assert!(matches!(media.video_source(&bare), Err(bunkerli_crypto::Error::NotUploaded(_))));
    media.set_original_priority(&bare, Priority::High);
    media.dispose();
    library.dispose();
    media.set_original_priority(&second, Priority::High);
}
