//! Two apps on one vault folder (Photos and Keep, or Keep and its extension): the first runs the
//! operations, the second queues its own for it and takes over when it goes. Opt-in:
//! `cargo test -p bunkerli-app --test two_apps_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::time::{Duration, Instant};

use bunkerli_app::session::VaultSession;
use bunkerli_app::vault::VaultApp;
use bunkerli_core::blobs::runtime;
use bunkerli_keep::files_view::contents::FileProjections;

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn path(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

/// `name` is in the Files folder and the server's head is the one this app confirmed.
fn on_server(app: &VaultApp, name: &str) -> bool {
    let here = runtime().block_on(app.lookup_local(&path(&["Files", name]))).ok().flatten().is_some();
    here && app.pending().unwrap().0 == 0 && app.session.head_root().unwrap() == app.ops.queue_confirmed().unwrap()
}

#[test]
#[ignore]
fn the_second_app_queues_for_the_first_and_takes_over_when_it_goes() {
    let backend = tokio::runtime::Runtime::new().unwrap().block_on(backend::Backend::start());
    let (dir, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let first = VaultApp::open(VaultSession::register(&backend.url, "keeper", "a good password", None, dir.path()).unwrap()).unwrap();
    let s = &first.session;
    let second = VaultSession::resume(&s.server_url, &s.vault_id, &s.username, s.vault_key, &s.token().unwrap(), dir.path()).unwrap();
    let second = VaultApp::open_named(second, "jobs.files.json").unwrap();
    assert!(first.ops.is_lead() && !second.ops.is_lead());
    runtime().block_on(second.register_file_projections()).unwrap();

    let source = files.path().join("a.txt");
    std::fs::write(&source, "alpha").unwrap();
    let failed = runtime().block_on(second.add_files(&path(&["Files"]), &[("a.txt".into(), source.to_string_lossy().into_owned())])).unwrap();
    assert!(failed.is_empty());
    wait("the first app sent the second's file", || on_server(&first, "a.txt"));
    wait("the second sees it sent", || on_server(&second, "a.txt"));
    wait("the second's projection follows a head the first moved", || bunkerli_keep::files_view::contents::file_count(&second.store).unwrap() == 1);

    first.close();
    drop(first);
    wait("the second leads", || second.ops.is_lead());
    second.create_folder(&path(&["Files"]), "docs").unwrap();
    wait("the second sent its own change", || on_server(&second, "docs"));
}
