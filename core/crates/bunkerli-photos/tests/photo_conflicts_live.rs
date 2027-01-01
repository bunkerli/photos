//! Two devices editing the same photos apart, against the real backend: different details merge,
//! the same detail is listed as a conflict on both devices until one of them keeps a value.
//! Opt-in: `cargo test -p bunkerli-photos --test photo_conflicts_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::sync::Arc;
use std::time::{Duration, Instant};

use bunkerli_app::session::VaultSession;
use bunkerli_app::vault::VaultApp;
use bunkerli_photos::editor::PhotoEditor;
use bunkerli_photos::importer::{ImportSource, LibraryImporter};
use bunkerli_photos::library::PhotoLibrary;
use bunkerli_photos::media::PhotoMedia;
use bunkerli_photos::model::*;
use bunkerli_photos::photo_conflicts::{PhotoConflictView, photo_conflict_views, resolve};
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
    importer: Arc<LibraryImporter>,
    sidecars: Arc<PhotoSidecars>,
}

fn domain(app: &Arc<VaultApp>) -> Domain {
    let library = PhotoLibrary::new(app.clone(), LibraryRef::main());
    let media = PhotoMedia::new(library.clone());
    let sidecars = Arc::new(PhotoSidecars::new(library.clone()));
    let importer = Arc::new(LibraryImporter::new(library.clone()));
    let editor = Arc::new(PhotoEditor::new(library.clone(), sidecars.clone(), importer.clone(), media));
    Domain { library, editor, importer, sidecars }
}

fn photo(d: &Domain, name: &str) -> Arc<Photo> {
    d.library.reload().unwrap();
    d.library.view().photos.iter().find(|p| d.sidecars.shown_name(p, Priority::High) == name).unwrap_or_else(|| panic!("no {name}")).clone()
}

fn rotation(d: &Domain, p: &Photo) -> Option<i64> {
    let xml = d.sidecars.read_raw(p).ok()??;
    let start = xml.find("<bunkerli:Rotation>")? + "<bunkerli:Rotation>".len();
    xml[start..].split('<').next()?.trim().parse().ok()
}

fn jpeg(path: &std::path::Path, shade: u8) {
    let img = image::RgbImage::from_fn(96, 64, |x, y| image::Rgb([shade, (x * 2) as u8, (y * 3) as u8]));
    img.save(path).unwrap();
}

fn open(url: &str, dir: &std::path::Path) -> Arc<VaultApp> {
    bunkerli_photos::projections::open_photos(VaultSession::sign_in(url, "clasher", "a good password", dir).unwrap()).unwrap()
}

const ROTATED: &str = "IMG_20240101_120000.jpg";
const FAVOURED_B: &str = "IMG_20240102_120000.jpg";
const BOTH: &str = "IMG_20240103_120000.jpg";

#[test]
#[ignore]
fn the_same_detail_set_apart_is_listed_on_both_devices_until_one_value_is_kept() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let backend = runtime.block_on(backend::Backend::start());
    let (dir_a, dir_b, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());

    let a = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "clasher", "a good password", None, dir_a.path()).unwrap()).unwrap();
    let da = domain(&a);
    let sources: Vec<ImportSource> = [ROTATED, FAVOURED_B, BOTH]
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let path = files.path().join(name);
            jpeg(&path, (i * 70) as u8);
            ImportSource { name: name.to_string(), path: path.to_string_lossy().into_owned() }
        })
        .collect();
    assert_eq!(da.importer.import_photos(&sources, &|| false).unwrap().added, 3);
    wait("the import to be sent", || settled(&a));

    let b = open(&backend.url, dir_b.path());
    b.sync_now().unwrap();
    let db = domain(&b);
    db.library.reload().unwrap();
    assert_eq!(db.library.view().photos.len(), 3);

    // B goes offline and edits: a half turn on one photo, a favourite on another, a quarter turn on the third.
    b.sync.stop();
    db.editor.rotate(&[photo(&db, ROTATED)], 2).unwrap();
    db.editor.set_favorite(&[photo(&db, FAVOURED_B)], true).unwrap();
    db.editor.rotate(&[photo(&db, BOTH)], 1).unwrap();
    wait("B's edits in its local head", || {
        let (r, f, both) = (photo(&db, ROTATED), photo(&db, FAVOURED_B), photo(&db, BOTH));
        r.quarter_turns == 2 && f.favorite && both.quarter_turns == 1
            && rotation(&db, &r) == Some(180)
            && db.sidecars.read(&f).ok().flatten().and_then(|s| s.rating) == Some(5)
            && rotation(&db, &both) == Some(90)
    });
    b.close();
    drop((db, b));

    // Meanwhile A turns the first photo a quarter and favourites the third.
    da.editor.rotate(&[photo(&da, ROTATED)], 1).unwrap();
    da.editor.set_favorite(&[photo(&da, BOTH)], true).unwrap();
    wait("A's edits to be sent", || settled(&a));

    // B comes back and sends its edits on top of A's.
    let b = open(&backend.url, dir_b.path());
    let db = domain(&b);
    wait("B's edits to be sent", || settled(&b));
    b.sync_now().unwrap();
    a.sync_now().unwrap();

    for (who, app, d) in [("A", &a, &da), ("B", &b, &db)] {
        let views = photo_conflict_views(app).unwrap();
        eprintln!("{who}: {views:#?}");
        assert_eq!(views.len(), 1, "{who}: only the rotated photo clashed");
        let rotated = photo(d, ROTATED);
        assert_eq!(Some(views[0].id.as_str()), rotated.record_id(), "{who}");
        let fields: Vec<&str> = views[0].details.iter().map(|x| x.field.as_str()).collect();
        assert_eq!(fields, ["rotation"], "{who}");
        let values: Vec<Option<&str>> = views[0].details[0].values.iter().map(|v| v.label.as_deref()).collect();
        assert_eq!(values.len(), 2, "{who}: {values:?}");
        let shown = match values[0] { Some("90°") => 1, Some("180°") => 2, l => panic!("{l:?}") };
        assert_eq!((rotated.quarter_turns, rotation(d, &rotated)), (shown, Some(shown * 90)), "{who}: the record turns as the sidecar shows");
        let (f, both) = (photo(d, FAVOURED_B), photo(d, BOTH));
        assert!(f.favorite && both.favorite, "{who}: both favourites survived");
        assert_eq!(both.quarter_turns, 1, "{who}: B's turn of the third photo survived A's favourite");
        assert_eq!((d.sidecars.read(&both).unwrap().unwrap().rating, rotation(d, &both)), (Some(5), Some(90)), "{who}: the sidecar merged per property");
    }

    // A keeps the value it is not showing.
    let view: PhotoConflictView = photo_conflict_views(&a).unwrap().remove(0);
    let detail = &view.details[0];
    let other = detail.values.iter().find(|v| !v.shown).unwrap();
    let kept_turns = match other.label.as_deref() { Some("180°") => 2, Some("90°") => 1, l => panic!("{l:?}") };
    let seen: Vec<String> = detail.values.iter().map(|v| v.value.clone()).collect();
    resolve(&a, &view.library, &view.id, &detail.field, &other.value, &seen).unwrap();
    wait("the resolution to be sent", || settled(&a));
    b.sync_now().unwrap();

    for (who, app, d) in [("A", &a, &da), ("B", &b, &db)] {
        assert!(photo_conflict_views(app).unwrap().is_empty(), "{who}: resolved");
        let rotated = photo(d, ROTATED);
        assert_eq!(rotated.quarter_turns, kept_turns, "{who}: the record has the kept turn");
        assert_eq!(rotation(d, &rotated), Some(kept_turns * 90), "{who}: so has the sidecar");
    }
}
