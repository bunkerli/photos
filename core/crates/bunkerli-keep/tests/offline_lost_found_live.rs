//! Available offline, Lost & found and a file's versions against the real backend, with two
//! devices. Opt-in: `cargo test -p bunkerli-app --test offline_lost_found_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::time::{Duration, Instant};

use bunkerli_keep::file_versions::{file_history, restore};
use bunkerli_app::lost_found::{DeletedIndex, LostAndFound, LostAndFoundList};
use bunkerli_keep::offline::{OfflineManager, OfflinePin, blob_dir, pins};
use bunkerli_app::session::VaultSession;
use bunkerli_app::settings::{LocalDeviceSettings, SettingsFile};
use bunkerli_app::vault::VaultApp;
use bunkerli_core::blobs::runtime;
use bunkerli_core::tree::node::EntryKind;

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

#[test]
#[ignore]
fn a_pin_follows_a_rename_on_another_device_and_a_deleted_file_comes_back_from_lost_and_found() {
    let backend = tokio::runtime::Runtime::new().unwrap().block_on(backend::Backend::start());
    let (dir_a, dir_b, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let a = VaultApp::open(VaultSession::register(&backend.url, "keeper", "a good password", None, dir_a.path()).unwrap()).unwrap();
    let mut sources = Vec::new();
    for (name, text) in [("a.txt", "alpha"), ("b.txt", "bravo")] {
        let source = files.path().join(name);
        std::fs::write(&source, text).unwrap();
        sources.push((name.to_string(), source.to_string_lossy().into_owned()));
    }
    let failed = runtime().block_on(a.add_files(&path(&["Files", "docs"]), &sources)).unwrap();
    assert!(failed.is_empty());
    sent(&a);

    let settings = SettingsFile::in_memory(LocalDeviceSettings::default());
    let offline = OfflineManager::for_app(&a, settings.clone());
    let docs = runtime().block_on(a.lookup_local(&path(&["Files", "docs"]))).unwrap().unwrap();
    offline.pin(vec![OfflinePin { path: path(&["Files", "docs"]), kind: EntryKind::Dir, id: docs["id"].as_str().map(String::from) }]);
    offline.refresh();
    let pin = offline.pins()[0].clone();
    assert_eq!(offline.last_error(), None);
    let stats = offline.stats_for(&pin).unwrap();
    assert!(stats.is_complete() && stats.files == 2 && stats.bytes == 10, "{stats:?}");
    assert!(blob_dir(&a.session.root, &a.session.vault_id).exists());
    assert_eq!(pins::snapshot(&a.store).unwrap().paths, vec![path(&["Files", "docs"])]);

    let b = VaultApp::open(VaultSession::sign_in(&backend.url, "keeper", "a good password", dir_b.path()).unwrap()).unwrap();
    b.sync_now().unwrap();
    b.rename(&path(&["Files"]), "docs", "papers").unwrap();
    sent(&b);
    a.sync_now().unwrap();
    wait("the pin to follow the rename", || offline.pins()[0].path == path(&["Files", "papers"]));
    offline.refresh();
    assert!(offline.stats_for(&offline.pins()[0]).unwrap().is_complete());

    a.delete_items(&path(&["Files", "papers"]), &["a.txt".to_string()]).unwrap();
    sent(&a);
    let index = DeletedIndex::new(a.session.clone());
    assert!(index.catch_up(&|| true));
    let mut list = LostAndFoundList::open(LostAndFound::new(index.clone(), path(&["Files"]))).unwrap();
    let gone: Vec<_> = list.items().iter().filter(|i| i.path() == path(&["Files", "papers", "a.txt"])).cloned().collect();
    assert_eq!(gone.len(), 1, "{:?}", list.items());
    let names = list.restore(&a, &gone).unwrap();
    assert_eq!(names, vec!["a.txt"]);
    sent(&a);
    let back = runtime().block_on(a.lookup_local(&path(&["Files", "papers", "a.txt"]))).unwrap().unwrap();
    assert_eq!(back["id"].as_str(), gone[0].entry.id.as_deref(), "same identity");
    let again = LostAndFoundList::open(LostAndFound::new(index, path(&["Files"]))).unwrap();
    assert!(again.items().iter().all(|i| i.path() != path(&["Files", "papers", "a.txt"])), "restored items are not listed");

    let versions = file_history(&a.session, &path(&["Files"]), &path(&["Files", "papers", "a.txt"]), None).unwrap();
    assert!(!versions.is_empty());
    let added = versions.iter().find(|v| v.change.new.is_some()).unwrap();
    assert_eq!(added.size, Some(5));
    restore(&a, &path(&["Files", "papers", "a.txt"]), added).unwrap();
    sent(&a);

    offline.refresh();
    let kept = runtime().block_on(a.lookup_local(&path(&["Files", "papers", "b.txt"]))).unwrap().unwrap();
    let hash = kept["hash"].as_str().unwrap().to_string();
    offline.dispose();
    let _ = std::fs::remove_dir_all(a.session.dir.join("core-blobs"));
    drop(backend);
    let target = files.path().join("opened.txt");
    a.session.engine().read_file_to(&hash, &target, &bunkerli_core::vault::Op::default()).expect("a pinned file opens with the server gone");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "bravo");
}
