//! Files on two devices against the real backend: upload, move, rename, delete and the other
//! device seeing each. Opt-in: `cargo test -p bunkerli-app --test files_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::time::{Duration, Instant};

use bunkerli_app::session::VaultSession;
use bunkerli_app::vault::VaultApp;
use bunkerli_core::blobs::runtime;

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn sent(app: &VaultApp) {
    wait("sent", || app.pending().unwrap().0 == 0);
}

fn path(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

fn names(app: &VaultApp, at: &[&str]) -> Vec<String> {
    let mut names: Vec<String> = runtime().block_on(app.listing_for(&path(at))).unwrap().into_iter().map(|i| i.name).collect();
    names.sort();
    names
}

#[test]
#[ignore]
fn files_uploaded_moved_renamed_and_deleted_on_one_device_show_on_the_other() {
    let backend = tokio::runtime::Runtime::new().unwrap().block_on(backend::Backend::start());
    let (dir_a, dir_b, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let a = VaultApp::open(VaultSession::register(&backend.url, "mover", "a good password", None, dir_a.path()).unwrap()).unwrap();
    let mut sources = Vec::new();
    for name in ["one.txt", "two.txt"] {
        let source = files.path().join(name);
        std::fs::write(&source, name).unwrap();
        sources.push((name.to_string(), source.to_string_lossy().into_owned()));
    }
    assert!(runtime().block_on(a.add_files(&path(&["Files", "inbox"]), &sources)).unwrap().is_empty());
    a.create_folder(&path(&["Files"]), "archive").unwrap();
    sent(&a);

    let b = VaultApp::open(VaultSession::sign_in(&backend.url, "mover", "a good password", dir_b.path()).unwrap()).unwrap();
    b.sync_now().unwrap();
    assert_eq!(names(&b, &["Files", "inbox"]), ["one.txt", "two.txt"]);

    let moving: Vec<_> = runtime().block_on(a.listing_for(&path(&["Files", "inbox"]))).unwrap().into_iter().filter(|i| i.name == "one.txt").collect();
    assert_eq!(runtime().block_on(a.move_items(&path(&["Files", "inbox"]), &moving, &path(&["Files", "archive"]))).unwrap(), 1);
    a.rename(&path(&["Files", "inbox"]), "two.txt", "second.txt").unwrap();
    sent(&a);
    b.sync_now().unwrap();
    assert_eq!(names(&b, &["Files", "inbox"]), ["second.txt"]);
    assert_eq!(names(&b, &["Files", "archive"]), ["one.txt"]);

    b.delete_items(&path(&["Files", "archive"]), &["one.txt".to_string()]).unwrap();
    sent(&b);
    a.sync_now().unwrap();
    assert!(names(&a, &["Files", "archive"]).is_empty());
    assert!(a.sync.index_conflicts.lock().unwrap().is_empty() && b.sync.index_conflicts.lock().unwrap().is_empty());
}

#[test]
#[ignore]
fn a_device_behind_by_a_few_commits_takes_them_in_one_at_a_time() {
    let backend = tokio::runtime::Runtime::new().unwrap().block_on(backend::Backend::start());
    let (dir_a, dir_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let a = VaultApp::open(VaultSession::register(&backend.url, "stepper", "a good password", None, dir_a.path()).unwrap()).unwrap();
    a.create_folder(&path(&["Files"]), "first").unwrap();
    sent(&a);
    let b = VaultApp::open(VaultSession::sign_in(&backend.url, "stepper", "a good password", dir_b.path()).unwrap()).unwrap();
    b.sync_now().unwrap();

    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let (gate, log) = (b.sync.caught_up.clone(), seen.clone());
    let _watch = b.sync.caught_up.watch(std::sync::Arc::new(move || {
        if let Some(p) = gate.progress() {
            log.lock().unwrap().push(p);
        }
    }));
    for name in ["second", "third", "fourth"] {
        a.create_folder(&path(&["Files"]), name).unwrap();
        sent(&a);
    }
    b.sync_now().unwrap();

    assert_eq!(names(&b, &["Files"]), ["first", "fourth", "second", "third"]);
    let seen = seen.lock().unwrap().clone();
    let counted: u64 = seen.iter().filter(|p| p.0 == 0).map(|p| p.1).sum();
    assert_eq!(counted, 3, "{seen:?}");
    assert!(seen.windows(2).all(|w| w[1].0 == 0 || (w[1].1 == w[0].1 && w[1].0 == w[0].0 + 1)), "{seen:?}");
    assert!(seen.last().is_some_and(|p| p.0 == p.1), "{seen:?}");
}
