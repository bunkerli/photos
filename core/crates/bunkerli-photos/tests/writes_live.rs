//! Writes through the operations and sync engine, with two devices on one real backend.
//! Opt-in: `cargo test -p bunkerli-app --test writes_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bunkerli_photos::library_view::Library;
use bunkerli_photos::seed::{SeedOptions, seed};
use bunkerli_app::session::VaultSession;
use bunkerli_app::vault::VaultApp;

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn favourites(app: &VaultApp) -> Vec<String> {
    let lib = Library::new(app.store.clone());
    lib.reload().unwrap();
    lib.window(0, 1000).into_iter().filter(|p| p.favourite).filter_map(|p| p.record_key).collect()
}

#[test]
#[ignore]
fn a_favourite_shows_at_once_reaches_the_server_and_another_device() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let backend = runtime.block_on(backend::Backend::start());
    let (dir_a, dir_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());

    let owner = VaultSession::register(&backend.url, "writer", "a good password", None, dir_a.path()).unwrap();
    seed(&owner, &SeedOptions { count: 24, original_edge: 320, thumb_edge: 120, ..Default::default() }).unwrap();
    drop(owner);

    let a = bunkerli_photos::projections::open_photos(VaultSession::sign_in(&backend.url, "writer", "a good password", dir_a.path()).unwrap()).unwrap();
    a.sync_now().unwrap();
    let lib = Library::new(a.store.clone());
    lib.reload().unwrap();
    assert_eq!(lib.count(), 24);
    let before = favourites(&a);
    let target = lib.window(1, 1)[0].clone();
    let target_key = target.record_key.clone().unwrap();
    assert!(!target.favourite && !before.contains(&target_key));

    // The local head moves as soon as the operation has run, and a subscriber hears of it.
    let heard = Arc::new(AtomicUsize::new(0));
    let h = heard.clone();
    let _sub = a.on_head_changed(move || {
        h.fetch_add(1, Ordering::SeqCst);
    });
    bunkerli_photos::library_view::flag_photos(&a, &[target_key.clone()], 1, true).unwrap();
    wait("the local head to change", || favourites(&a).contains(&target_key));
    assert!(heard.load(Ordering::SeqCst) >= 1, "the head change reached the subscriber");

    // ...and it is sent in the background.
    wait("the commit to reach the server", || a.pending().unwrap().0 == 0);
    assert_eq!(a.pending().unwrap().1, 0, "nothing failed");

    // A second device signs in and sees it.
    let b = bunkerli_photos::projections::open_photos(VaultSession::sign_in(&backend.url, "writer", "a good password", dir_b.path()).unwrap()).unwrap();
    b.sync_now().unwrap();
    assert!(favourites(&b).contains(&target_key), "the other device sees the favourite");

    // It un-favourites there; the first device follows.
    bunkerli_photos::library_view::flag_photos(&b, &[target_key.clone()], 1, false).unwrap();
    wait("b to send", || b.pending().unwrap().0 == 0 && !favourites(&b).contains(&target_key));
    wait("a to follow", || {
        a.sync_now().unwrap();
        !favourites(&a).contains(&target_key)
    });

    // Two devices change different photos at once: both changes survive.
    let (x, y) = (lib.window(2, 1)[0].record_key.clone().unwrap(), lib.window(3, 1)[0].record_key.clone().unwrap());
    bunkerli_photos::library_view::flag_photos(&a, &[x.clone()], 1, true).unwrap();
    bunkerli_photos::library_view::flag_photos(&b, &[y.clone()], 1, true).unwrap();
    wait("both to settle", || {
        a.sync_now().unwrap();
        b.sync_now().unwrap();
        a.pending().unwrap().0 == 0 && b.pending().unwrap().0 == 0 && [&a, &b].iter().all(|d| {
            let f = favourites(d);
            f.contains(&x) && f.contains(&y)
        })
    });
}

fn edit_notes(session: &VaultSession, root: Option<&str>, hash: &str) -> String {
    use bunkerli_core::tree::node::{EntryKind, TreeEntry};
    let entry = TreeEntry { name: "notes.txt".into(), hash: hash.into(), kind: EntryKind::File, size: Some(1), count: None, id: None, modified: None, created: None, conflicts: Vec::new(), extra: Default::default() };
    let batch = session.engine().batch();
    let root = batch.set_entries(root, vec![bunkerli_core::vault::PathEntry { path: vec!["notes.txt".into()], entry }], false).unwrap();
    batch.flush().unwrap();
    root
}

#[test]
#[ignore]
fn two_devices_that_edited_the_same_file_offline_are_merged_into_one_file_with_both_versions() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let backend = runtime.block_on(backend::Backend::start());
    let (dir_a, dir_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (h0, h_a, h_b) = ("a0".repeat(32), "aa".repeat(32), "bb".repeat(32));

    let a = VaultSession::register(&backend.url, "forker", "a good password", None, dir_a.path()).unwrap();
    let ancestor = edit_notes(&a, None, &h0);
    a.commit(&ancestor).unwrap();
    let b = VaultSession::sign_in(&backend.url, "forker", "a good password", dir_b.path()).unwrap();

    // Both edit notes.txt from the same version without seeing each other, then come back.
    let edit_a = edit_notes(&a, Some(&ancestor), &h_a);
    let edit_b = edit_notes(&b, Some(&ancestor), &h_b);
    a.commit(&edit_a).unwrap();
    let head = runtime.block_on(b.client.get_head(&b.vault_id)).unwrap();
    runtime.block_on(b.client.commit(&b.vault_id, &[ancestor.clone()], &edit_b, Some(head))).unwrap();
    assert_eq!(runtime.block_on(b.client.get_heads(&b.vault_id)).unwrap().heads.len(), 2, "the vault forked");
    drop((a, b));

    let app = VaultApp::open(VaultSession::sign_in(&backend.url, "forker", "a good password", dir_a.path()).unwrap()).unwrap();
    app.sync_now().unwrap();
    let heads = runtime.block_on(app.session.client.get_heads(&app.session.vault_id)).unwrap().heads;
    assert_eq!(heads.len(), 1, "merged into one head");
    let mut parents = heads[0].parents.clone();
    parents.sort();
    let mut expected = vec![edit_a, edit_b];
    expected.sort();
    assert_eq!(parents, expected, "the merge commit has both heads as parents");

    let entries = app.session.engine().read_dir(&heads[0].root_hash).unwrap();
    assert_eq!(entries.len(), 1, "one file, no copy");
    assert_eq!(entries[0].hash, h_b, "no dates on either side: the higher hash is shown");
    assert_eq!(entries[0].conflicts.iter().map(|v| v.hash.clone()).collect::<Vec<_>>(), [h_a], "the other edit is kept as an unresolved version");
    assert!(app.sync.last_merge_notice.lock().unwrap().is_none(), "no copy was made");
}
