//! A photo in the Hidden library is not shown from another library, wherever the same content
//! turns up there (an album copy left behind), against the real backend. Opt-in:
//! `cargo test -p bunkerli-photos --test hidden_withheld_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bunkerli_app::gate::LoadPriority;
use bunkerli_app::session::VaultSession;
use bunkerli_app::vault::VaultApp;
use bunkerli_core::vault::Op;
use bunkerli_photos::albums::AlbumEditor;
use bunkerli_photos::editor::PhotoEditor;
use bunkerli_photos::importer::{ImportSource, LibraryImporter};
use bunkerli_photos::library::PhotoLibrary;
use bunkerli_photos::media::{PhotoMedia, TileOutcome};
use bunkerli_photos::model::*;
use bunkerli_core::network::Priority;
use bunkerli_photos::sidecars::PhotoSidecars;

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(90);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn settled(app: &VaultApp) -> bool {
    let (open, failed) = app.pending().unwrap();
    assert_eq!(failed, 0, "an operation failed");
    open == 0
}

struct Domain {
    library: Arc<PhotoLibrary>,
    editor: Arc<PhotoEditor>,
    albums: AlbumEditor,
    importer: Arc<LibraryImporter>,
    media: Arc<PhotoMedia>,
    sidecars: Arc<PhotoSidecars>,
}

fn domain(app: &Arc<VaultApp>, lib: LibraryRef) -> Domain {
    let library = PhotoLibrary::new(app.clone(), lib);
    let media = PhotoMedia::new(library.clone());
    let sidecars = Arc::new(PhotoSidecars::new(library.clone()));
    let importer = Arc::new(LibraryImporter::new(library.clone()));
    let editor = Arc::new(PhotoEditor::new(library.clone(), sidecars.clone(), importer.clone(), media.clone()));
    let albums = AlbumEditor::new(library.clone(), editor.clone());
    Domain { library, editor, albums, importer, media, sidecars }
}

fn tile(media: &Arc<PhotoMedia>, photo: &Photo) -> TileOutcome {
    bunkerli_core::blobs::runtime().block_on(media.tile_image(Arc::new(photo.clone()), LoadPriority::High, None, None, None, false))
}

fn original(media: &Arc<PhotoMedia>, photo: &Photo) -> bunkerli_crypto::Result<std::path::PathBuf> {
    bunkerli_core::blobs::runtime().block_on(media.viewer_original(photo, Arc::new(Op::default()), LoadPriority::High, None))
}

#[test]
#[ignore]
fn a_hidden_photo_shows_only_from_hidden() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let backend = runtime.block_on(backend::Backend::start());
    let (dir, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "hider", "a good password", None, dir.path()).unwrap()).unwrap();
    let d = domain(&app, LibraryRef::main());

    let mut sources = Vec::new();
    for (i, name) in ["IMG_20240101_120000.jpg", "IMG_20240102_120000.jpg"].iter().enumerate() {
        let path = files.path().join(name);
        image::RgbImage::from_fn(96, 64, |x, y| image::Rgb([(i * 120) as u8, (x * 2) as u8, (y * 3) as u8])).save(&path).unwrap();
        sources.push(ImportSource { name: name.to_string(), path: path.to_string_lossy().into_owned() });
    }
    assert_eq!(d.importer.import_photos(&sources, &|| false).unwrap().added, 2);
    wait("the import", || settled(&app));
    d.library.reload().unwrap();
    let timeline = d.library.view().timeline.clone();
    let named = |name: &str| timeline.iter().find(|p| d.sidecars.shown_name(p, Priority::High) == name).unwrap().clone();
    let (hiding, staying) = (named("IMG_20240101_120000.jpg"), named("IMG_20240102_120000.jpg"));
    assert_eq!(d.albums.add_to_album("Trip", &[hiding.clone(), staying.clone()]).unwrap(), 2);
    wait("the album", || settled(&app));
    assert!(matches!(tile(&d.media, &hiding), TileOutcome::Image(_)), "shown while it is in the library");

    let hidden = LibraryRef::named(DEFAULT_HIDDEN_LIBRARY_NAME);
    assert_eq!(d.editor.move_to_library(&[hiding.clone()], &hidden, vec![], &BTreeSet::new()).unwrap().0.len(), 1);
    wait("the move", || settled(&app));
    d.library.reload().unwrap();
    let copies = d.library.photos_in_album("Trip").unwrap();
    let copy = copies.iter().find(|p| p.hash() == hiding.hash()).expect("the album copy stays in the library's album");

    assert!(matches!(tile(&d.media, copy), TileOutcome::Withheld), "its album copy is not shown from the library");
    assert!(matches!(original(&d.media, copy), Err(bunkerli_crypto::Error::Withheld)));
    assert!(matches!(runtime.block_on(d.media.original_to_show(copy)), Err(bunkerli_crypto::Error::Withheld)));
    assert!(d.media.cached_thumbnail(copy).is_none());
    let other = copies.iter().find(|p| p.hash() == staying.hash()).unwrap();
    assert!(matches!(tile(&d.media, other), TileOutcome::Image(_)), "the other photo still shows");
    assert!(original(&d.media, other).is_ok());

    let h = domain(&app, hidden);
    h.library.reload().unwrap();
    let moved = h.library.view().timeline.iter().find(|p| p.hash() == hiding.hash()).expect("in Hidden").clone();
    assert!(matches!(tile(&h.media, &moved), TileOutcome::Image(_)), "shown from Hidden");
    assert!(original(&h.media, &moved).is_ok());
}
