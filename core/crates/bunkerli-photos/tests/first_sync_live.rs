//! What a first sync leaves behind, against a real server.
//! `cargo test -p bunkerli-photos --test first_sync_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use bunkerli_app::session::VaultSession;
use bunkerli_photos::library::PhotoLibrary;
use bunkerli_photos::model::LibraryRef;
use bunkerli_photos::seed::{SeedOptions, seed};

#[test]
#[ignore]
fn sync_now_returns_with_the_photos_readable_even_when_the_head_moved_without_them() {
    let backend = bunkerli_core::blobs::runtime().block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let session = VaultSession::register(&backend.url, "first-sync", "a good password", None, dir.path()).unwrap();
    seed(&session, &SeedOptions { count: 3, original_edge: 96, thumb_edge: 64, ..Default::default() }).unwrap();
    let app = bunkerli_photos::projections::open_photos(session).unwrap();
    app.sync_now().unwrap();

    app.store
        .write(|tx| {
            tx.execute("DELETE FROM p_photo_files_items", [])?;
            tx.execute("UPDATE projections SET position = NULL WHERE name = 'photo_files'", [])?;
            Ok(())
        })
        .unwrap();
    let library = PhotoLibrary::new(app.clone(), LibraryRef::main());
    library.reload().unwrap();
    assert_eq!(library.view().photos.len(), 0);

    app.sync_now().unwrap();
    library.reload().unwrap();
    assert_eq!(library.view().photos.len(), 3);
}
