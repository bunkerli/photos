//! The Photos editing domain against the real backend: import, favourite, rotate, stack, albums,
//! move and delete, and a second device following them. Opt-in:
//! `cargo test -p bunkerli-app --test photos_edit_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bunkerli_photos::albums::AlbumEditor;
use bunkerli_photos::editor::PhotoEditor;
use bunkerli_photos::importer::{ImportSource, LibraryImporter};
use bunkerli_photos::library::PhotoLibrary;
use bunkerli_photos::media::PhotoMedia;
use bunkerli_photos::model::*;
use bunkerli_photos::sidecars::PhotoSidecars;
use bunkerli_photos::xmp::parse_xmp_summary;
use bunkerli_app::session::VaultSession;
use bunkerli_app::vault::VaultApp;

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
    sidecars: Arc<PhotoSidecars>,
    media: Arc<PhotoMedia>,
}

fn domain(app: &Arc<VaultApp>, lib: LibraryRef) -> Domain {
    let library = PhotoLibrary::new(app.clone(), lib);
    let media = PhotoMedia::new(library.clone());
    let sidecars = Arc::new(PhotoSidecars::new(library.clone()));
    let importer = Arc::new(LibraryImporter::new(library.clone()));
    let editor = Arc::new(PhotoEditor::new(library.clone(), sidecars.clone(), importer.clone(), media.clone()));
    let albums = AlbumEditor::new(library.clone(), editor.clone());
    Domain { library, editor, albums, importer, sidecars, media }
}

fn jpeg(path: &std::path::Path, shade: u8) {
    let img = image::RgbImage::from_fn(96, 64, |x, y| image::Rgb([shade, (x * 2) as u8, (y * 3) as u8]));
    img.save(path).unwrap();
}

#[test]
#[ignore]
fn import_edit_and_follow_on_another_device() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let backend = runtime.block_on(backend::Backend::start());
    let (dir_a, dir_b, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());

    let a = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "editor", "a good password", None, dir_a.path()).unwrap()).unwrap();
    let d = domain(&a, LibraryRef::main());

    // Import three photos and a note that is not one.
    let mut sources = Vec::new();
    for (i, name) in ["IMG_20240101_120000.jpg", "IMG_20240102_120000.jpg", "IMG_20240103_120000.jpg"].iter().enumerate() {
        let path = files.path().join(name);
        jpeg(&path, (i * 70) as u8);
        sources.push(ImportSource { name: name.to_string(), path: path.to_string_lossy().into_owned() });
    }
    std::fs::write(files.path().join("notes.txt"), "hi").unwrap();
    sources.push(ImportSource { name: "notes.txt".into(), path: files.path().join("notes.txt").to_string_lossy().into_owned() });
    let outcome = d.importer.import_photos(&sources, &|| false).unwrap();
    assert_eq!((outcome.added, outcome.not_photos, outcome.failed.len(), outcome.conflicts.len()), (3, 1, 0, 0), "{outcome:?}");
    wait("the import to be sent", || settled(&a));
    assert!(d.library.reload().unwrap());
    let view = d.library.view();
    assert_eq!(view.timeline.len(), 3);
    assert_eq!(d.sidecars.shown_name(&view.timeline[0], bunkerli_core::network::Priority::High), "IMG_20240103_120000.jpg", "newest first");
    assert!(view.timeline.iter().all(|p| p.thumb.is_some() && p.has_meta && p.record.is_some()));
    let months: Vec<&str> = view.months.iter().map(|m| m.title.as_str()).collect();
    assert_eq!(months, ["January 2024"]);
    let summary = d.sidecars.read(&view.timeline[0]).unwrap().expect("a sidecar");
    assert_eq!(summary.date_source.as_deref(), Some("file-name"));

    // The same file again is already there.
    let again = d.importer.import_photos(&sources[..1], &|| false).unwrap();
    assert_eq!((again.added, again.already_there), (0, 1));

    // Favourite writes the record flag and a five star rating into the sidecar.
    let first = view.timeline[0].clone();
    assert_eq!(d.editor.set_favorite(&[first.clone()], true).unwrap(), 1);
    wait("the favourite to be sent", || settled(&a));
    d.library.reload().unwrap();
    let favourite = d.library.view().timeline[0].clone();
    assert!(favourite.favorite);
    assert_eq!(d.library.view().favorites.len(), 1);
    assert_eq!(d.sidecars.read(&favourite).unwrap().unwrap().rating, Some(5));
    d.editor.set_favorite(&[favourite.clone()], false).unwrap();
    wait("the unfavourite to be sent", || settled(&a));
    d.library.reload().unwrap();
    assert!(d.library.view().favorites.is_empty());
    assert_eq!(d.sidecars.read(&d.library.view().timeline[0]).unwrap().unwrap().rating, None);

    // Rotation.
    let target = d.library.view().timeline[1].clone();
    assert_eq!(d.editor.rotate(&[target.clone()], 1).unwrap(), 1);
    wait("the rotation to be sent", || settled(&a));
    d.library.reload().unwrap();
    assert_eq!(d.library.view().timeline[1].quarter_turns, 1);

    // Stacking: two photos become one tile with the cover shown; unstacking restores them.
    let all = d.library.view().timeline.clone();
    assert_eq!(d.editor.stack_photos(&all[..2], &all[1]).unwrap(), 2);
    wait("the stack to be sent", || settled(&a));
    d.library.reload().unwrap();
    let view = d.library.view();
    assert_eq!(view.timeline.len(), 2, "a stack is one tile");
    assert_eq!(view.photos.len(), 3);
    let stacked = view.photos.iter().find(|p| p.stack.is_some()).unwrap().clone();
    assert_eq!(d.library.stack_of(&stacked).unwrap().len(), 2);
    assert_eq!(d.sidecars.read(&stacked).unwrap().unwrap().stack_id, stacked.stack);
    assert_eq!(d.editor.unstack_photos(&stacked).unwrap(), 2);
    wait("the unstack to be sent", || settled(&a));
    d.library.reload().unwrap();
    assert_eq!(d.library.view().timeline.len(), 3);

    // Albums.
    d.albums.create_album("Trip").unwrap();
    wait("the album folder", || settled(&a));
    d.library.reload().unwrap();
    assert!(d.albums.album_exists("trip"));
    let photos = d.library.view().timeline.clone();
    assert_eq!(d.albums.add_to_album("Trip", &photos[..2]).unwrap(), 2);
    wait("the album entries", || settled(&a));
    assert_eq!(d.library.photos_in_album("Trip").unwrap().len(), 2);
    d.albums.set_album_photo_order("Trip", AlbumPhotoOrder { sort: AlbumPhotoSort::Name, ascending: true }).unwrap();
    wait("the order file", || settled(&a));
    assert_eq!(d.albums.album_photo_order("Trip"), AlbumPhotoOrder { sort: AlbumPhotoSort::Name, ascending: true });
    d.albums.rename_album("Trip", "Journey").unwrap();
    wait("the rename", || settled(&a));
    d.library.reload().unwrap();
    assert_eq!(d.library.view().albums.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Journey"]);
    assert_eq!(d.albums.album_photo_order("Journey").ascending, true);

    // A second device sees all of it.
    let b = bunkerli_photos::projections::open_photos(VaultSession::sign_in(&backend.url, "editor", "a good password", dir_b.path()).unwrap()).unwrap();
    b.sync_now().unwrap();
    let db = domain(&b, LibraryRef::main());
    wait("the second device's timeline and album", || {
        db.library.reload().unwrap();
        db.library.view().timeline.len() == 3 && db.library.view().albums.len() == 1
    });
    assert_eq!(db.library.photos_in_album("Journey").unwrap().len(), 2);
    // ...and can fetch the thumbnail and the original of what a has.
    let seen = db.library.view().timeline[0].clone();
    let thumb = db.media.cached_thumbnail(&seen);
    assert!(thumb.is_none(), "not fetched yet on this device");
    let original = db.media.original_file(&seen).unwrap();
    assert!(image::open(&original).is_ok());

    // Move one photo to Archived: out of the library, into the other, with its record and sidecar.
    let archived = LibraryRef::named(DEFAULT_ARCHIVED_LIBRARY_NAME);
    let moving = d.library.view().timeline[2].clone();
    assert_eq!(d.editor.move_to_library(&[moving.clone()], &archived, vec![], &BTreeSet::new()).unwrap().0.len(), 1);
    wait("the move", || settled(&a));
    d.library.reload().unwrap();
    assert_eq!(d.library.view().timeline.len(), 2);
    let da = domain(&a, archived.clone());
    da.library.reload().unwrap();
    let there = da.library.view();
    assert_eq!(there.timeline.len(), 1);
    assert_eq!(there.timeline[0].name(), moving.name());
    assert!(there.timeline[0].record.is_some() && there.timeline[0].has_meta && there.timeline[0].thumb.is_some());
    assert!(parse_xmp_summary(&da.sidecars.read_raw(&there.timeline[0]).unwrap().unwrap()).is_some());

    // Delete one: its record, thumbnail and sidecar go, and so does its album entry.
    let album_names = |d: &Domain| d.library.photos_in_album("Journey").unwrap().iter().map(|p| p.name().to_string()).collect::<BTreeSet<_>>();
    let in_album = album_names(&d);
    let doomed = d.library.view().timeline[0].clone();
    let undo = d.editor.delete_photos(&[doomed.clone()]).unwrap().unwrap();
    wait("the delete", || settled(&a));
    d.library.reload().unwrap();
    assert_eq!(d.library.view().timeline.len(), 1);

    // Undo puts it back as it was, in its album too; it works once.
    assert!(a.undo(&undo).unwrap());
    assert!(!a.undo(&undo).unwrap());
    wait("the undo", || settled(&a));
    d.library.reload().unwrap();
    let back = d.library.view().timeline[0].clone();
    assert_eq!((back.key(), &back.original.id, &back.thumb, back.has_meta), (doomed.key(), &doomed.original.id, &doomed.thumb, doomed.has_meta));
    assert_eq!(d.sidecars.read_raw(&back).unwrap(), d.sidecars.read_raw(&doomed).unwrap());
    assert_eq!(album_names(&d), in_album);

    // So does undoing a removal from the album, and a move to another library.
    let undo = d.albums.remove_from_album("Journey", &[back.clone()]).unwrap().unwrap();
    wait("the removal", || settled(&a));
    assert_eq!(album_names(&d).len(), in_album.len() - 1);
    assert!(a.undo(&undo).unwrap());
    wait("the undone removal", || settled(&a));
    assert_eq!(album_names(&d), in_album);
    let (_, undo) = d.editor.move_to_library(&[back.clone()], &archived, vec![], &BTreeSet::new()).unwrap();
    // Undone before the move is sent: the undo waits for it.
    assert!(a.undo(&undo.unwrap()).unwrap());
    wait("the undone move", || settled(&a));
    d.library.reload().unwrap();
    da.library.reload().unwrap();
    assert_eq!(da.library.view().photos.len(), 1, "only the one moved before");
    let again = d.library.view().timeline[0].clone();
    assert_eq!((again.key(), &again.thumb, again.has_meta), (doomed.key(), &doomed.thumb, doomed.has_meta));
    assert_eq!(album_names(&d), in_album);

    d.editor.delete_photos(&[again]).unwrap();
    wait("the second delete", || settled(&a));
    d.library.reload().unwrap();
    assert!(d.library.photos_in_album("Journey").unwrap().iter().all(|p| p.name() != doomed.name()));

    d.albums.delete_album("Journey").unwrap();
    wait("the album delete", || settled(&a));
    d.library.reload().unwrap();
    assert!(d.library.view().albums.is_empty());

    b.sync_now().unwrap();
    db.library.reload().unwrap();
    assert_eq!(db.library.view().timeline.len(), 1);

    // Offline, a delete and its undo both take effect at once: neither waits for the server.
    drop(backend);
    let last = d.library.view().timeline[0].clone();
    let undo = d.editor.delete_photos(&[last.clone()]).unwrap().unwrap();
    let undone = std::thread::spawn({
        let a = a.clone();
        move || a.undo(&undo)
    });
    wait("the offline undo", || undone.is_finished());
    assert!(undone.join().unwrap().unwrap());
    wait("the photo to be back", || {
        d.library.reload().unwrap();
        d.library.view().timeline.first().is_some_and(|p| p.key() == last.key())
    });
}
