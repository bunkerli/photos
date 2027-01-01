//! The Keep app's surface against the real backend: register, open a folder, upload, keep it
//! offline. Opt-in: `cargo test -p bunkerli-api --test keep_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use bunkerli_api::Wait;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bunkerli_api::LibraryListener;
use bunkerli_keep_api::{KeepApp, LocalFileInfo};

struct Count(AtomicUsize);

impl LibraryListener for Count {
    fn changed(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
#[ignore]
fn a_folder_lists_an_upload_and_keeps_it_offline() {
    let backend = tokio::runtime::Runtime::new().unwrap().block_on(backend::Backend::start());
    let (data, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let app = KeepApp::register(backend.url.clone(), "keeper".into(), "a good password".into(), None, data.path().to_string_lossy().into_owned()).wait().unwrap();
    assert_eq!(app.root(), vec!["Files".to_string()]);

    app.clone().create_folder(app.root(), "docs".into()).wait().unwrap();
    let docs = vec!["Files".to_string(), "docs".to_string()];
    let heard = Arc::new(Count(AtomicUsize::new(0)));
    let folder = app.clone().open_folder(docs.clone(), heard.clone()).wait().unwrap();
    assert_eq!(folder.count(), 0);

    let source = files.path().join("a.txt");
    std::fs::write(&source, "alpha").unwrap();
    let failed = app.clone().upload_files(docs.clone(), vec![LocalFileInfo { name: "a.txt".into(), path: source.to_string_lossy().into_owned() }]).wait().unwrap();
    assert!(failed.is_empty(), "{failed:?}");
    wait("the row", || folder.count() == 1);
    assert!(heard.0.load(Ordering::SeqCst) > 0);
    wait("uploaded", || app.core().sync_status().pending == 0 && folder.window(0, 1).first().is_some_and(|r| r.hash.is_some() && r.pending_status.is_none()));
    let row = folder.window(0, 1).remove(0);
    assert_eq!((row.name.as_str(), row.size_bytes, row.pending_status), ("a.txt", Some(5), None));

    app.clone().pin(vec![bunkerli_keep_api::ItemsIn { parent: app.root(), names: vec!["docs".into()] }]).wait().unwrap();
    app.clone().offline_refresh().wait();
    wait("kept offline", || app.offline_snapshot().items.first().is_some_and(|i| i.complete));
    let snapshot = app.offline_snapshot();
    assert_eq!((snapshot.items[0].path.clone(), snapshot.items[0].files, snapshot.last_error), (docs.clone(), 1, None));
    wait("the row shows it", || folder.window(0, 1)[0].offline == "ready");
    folder.close();

    assert!(app.core().clone().change_password("the wrong one".into(), "a newer password".into()).wait().is_err());
    app.core().clone().change_password("a good password".into(), "a newer password".into()).wait().unwrap();
    let other = tempfile::tempdir().unwrap();
    KeepApp::sign_in(backend.url.clone(), "keeper".into(), "a newer password".into(), other.path().to_string_lossy().into_owned()).wait().unwrap();
}
