//! Notes on a real server: saved as `.notes/<id>.txt`, listed pinned first then newest first,
//! locked, read on another device, deleted with their pin and lock. Opt-in:
//! `cargo test -p bunkerli-keep --test notes_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::time::{Duration, Instant};

use bunkerli_app::session::VaultSession;
use bunkerli_app::vault::VaultApp;
use bunkerli_core::blobs::runtime;
use bunkerli_keep::notes::{NoteRow, Notes};

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn titles(rows: &[NoteRow]) -> Vec<(Option<String>, bool)> {
    rows.iter().map(|r| (r.title.clone(), r.pinned)).collect()
}

fn sent(app: &VaultApp) -> bool {
    app.pending().unwrap().0 == 0 && app.session.head_root().unwrap() == app.ops.queue_confirmed().unwrap()
}

#[test]
#[ignore]
fn notes_are_saved_pinned_read_elsewhere_and_deleted() {
    let backend = tokio::runtime::Runtime::new().unwrap().block_on(backend::Backend::start());
    let (dir, other_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let app = VaultApp::open(VaultSession::register(&backend.url, "noter", "a good password", None, dir.path()).unwrap()).unwrap();
    let notes = Notes::open(app.clone());

    let first = notes.create();
    assert_eq!(titles(&notes.rows()), vec![(None, false)], "a new note shows at once");
    notes.edit(&first, "Groceries\nmilk".into());
    runtime().block_on(notes.flush(&first)).unwrap();
    std::thread::sleep(Duration::from_millis(5));
    let second = notes.create();
    notes.edit(&second, "Ideas\n\nnotes app".into());
    runtime().block_on(notes.flush(&second)).unwrap();
    wait("both are in .notes", || notes.rows().iter().filter(|r| !r.loading).count() == 2 && runtime().block_on(app.listing_for(&[".notes".into()])).unwrap().len() == 2);
    assert_eq!(titles(&notes.rows()), vec![(Some("Ideas".into()), false), (Some("Groceries".into()), false)], "newest first");
    assert_eq!(notes.rows()[0].preview.as_deref(), Some("notes app"));

    notes.set_pinned(&first, true).unwrap();
    wait("the pinned note is first", || titles(&notes.rows()) == vec![(Some("Groceries".into()), true), (Some("Ideas".into()), false)]);
    notes.set_locked(&first, true).unwrap();
    wait("the locked note hides its preview", || notes.rows()[0].locked && notes.rows()[0].preview.is_none());

    let empty = notes.create();
    runtime().block_on(notes.flush(&empty)).unwrap();
    assert_eq!(notes.rows().len(), 2, "an empty note left is dropped");

    wait("sent", || sent(&app));
    let s = &app.session;
    let other = VaultApp::open(VaultSession::resume(&s.server_url, &s.vault_id, &s.username, s.vault_key, &s.token().unwrap(), other_dir.path()).unwrap()).unwrap();
    other.sync_now().unwrap();
    let elsewhere = Notes::open(other.clone());
    wait("another device reads them", || titles(&elsewhere.rows()) == vec![(Some("Groceries".into()), true), (Some("Ideas".into()), false)]);
    wait("another device sees the lock", || elsewhere.rows()[0].locked);
    assert_eq!(elsewhere.text(&first).unwrap(), "Groceries\nmilk");

    notes.delete(&first).unwrap();
    wait("deleted with its pin and lock", || {
        let empty = |f: &str| runtime().block_on(app.listing_for(&[".notes".into(), f.into()])).unwrap().is_empty();
        titles(&notes.rows()) == vec![(Some("Ideas".into()), false)] && empty("pins") && empty("locks")
    });
}
