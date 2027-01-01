//! The file provider's adapter on the shared store, with Keep open beside it (Keep runs the
//! operations, the provider queues its own): writes show at once, are held until the system has
//! nothing more to hand over, then land as one version. Opt-in:
//! `cargo test -p bunkerli-app --test finder_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::time::{Duration, Instant};

use bunkerli_keep::finder::{Finder, WriteMode};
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

fn p(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

#[test]
#[ignore]
fn finder_writes_show_at_once_and_land_as_one_version_when_the_system_is_done() {
    let backend = tokio::runtime::Runtime::new().unwrap().block_on(backend::Backend::start());
    let (dir, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let keep = VaultApp::open(VaultSession::register(&backend.url, "finder", "a good password", None, dir.path()).unwrap()).unwrap();
    keep.create_folder(&[], "Files").unwrap();
    wait("Files exists on the server", || keep.pending().unwrap().0 == 0 && keep.session.head_root().unwrap() == keep.ops.queue_confirmed().unwrap());
    let s = &keep.session;
    let ext = VaultApp::open_named(VaultSession::resume(&s.server_url, &s.vault_id, &s.username, s.vault_key, &s.token().unwrap(), dir.path()).unwrap(), "jobs.finder.json").unwrap();
    let finder = Finder::open(ext.clone()).unwrap();
    finder.set_pending_empty(false);
    let start = finder.anchor().unwrap();
    let head_before = keep.session.head_root().unwrap();

    let source = files.path().join("a.txt");
    std::fs::write(&source, "alpha").unwrap();
    let written = runtime().block_on(finder.write_file(&p(&["a.txt"]), &source, WriteMode::Create, Some(1_700_000_000_000), None)).unwrap();
    assert_eq!(written.item.status.as_deref(), Some("pending"));
    std::fs::remove_file(&source).unwrap();
    runtime().block_on(finder.create_folder(&p(&["docs"]), false)).unwrap();
    runtime().block_on(finder.move_item(&p(&["a.txt"]), &p(&["docs"]), "a.txt")).unwrap();
    wait("the writes are in the local head", || runtime().block_on(finder.item(&p(&["docs", "a.txt"]))).is_ok());

    let changes = runtime().block_on(finder.changes(&start)).unwrap().expect("the anchor answers");
    let names: Vec<String> = changes.updated.iter().map(|i| i.path.join("/")).collect();
    assert!(names.contains(&"docs".to_string()), "{names:?}");

    wait("the content is encrypted and on its way", || runtime().block_on(finder.item(&p(&["docs", "a.txt"]))).map(|i| i.hash.is_some()).unwrap_or(false));
    std::thread::sleep(bunkerli_keep::finder::QUIET + Duration::from_secs(1));
    assert_eq!(keep.session.head_root().unwrap(), head_before, "nothing is committed while the system holds changes");
    assert!(!runtime().block_on(finder.remove(&p(&["docs"]), false)).unwrap(), "a folder with something in it needs recursive");

    let before_settle = finder.anchor().unwrap();
    finder.set_pending_empty(true);
    wait("the batch landed", || keep.pending().unwrap().0 == 0 && keep.session.head_root().unwrap() != head_before);
    let landed = runtime().block_on(finder.item(&p(&["docs", "a.txt"]))).unwrap();
    assert_eq!(landed.status, None);
    assert_eq!(landed.modified, Some(1_700_000_000_000));
    let settled = runtime().block_on(finder.changes(&before_settle)).unwrap().expect("the anchor answers");
    assert!(settled.updated.iter().any(|i| i.path == p(&["docs", "a.txt"]) && i.status.is_none()), "{:?}", settled.updated);

    let edit = files.path().join("edit.txt");
    std::fs::write(&edit, "beta").unwrap();
    let stale = runtime().block_on(finder.write_file(&p(&["docs", "a.txt"]), &edit, WriteMode::Replace { base: Some("old".into()) }, None, None)).unwrap();
    assert!(stale.kept.is_some());
    assert!(stale.item.path.last().unwrap().contains("conflicted copy"), "{:?}", stale.item.path);
    let fresh = runtime().block_on(finder.write_file(&p(&["docs", "a.txt"]), &edit, WriteMode::Replace { base: Some(landed.content_version()) }, None, None)).unwrap();
    assert_eq!(fresh.item.id, landed.id, "a replace keeps the item's identity");
    assert_eq!(fresh.item.modified, bunkerli_app::uploads::file_times(&edit.to_string_lossy()).0, "a date the system has not set is the file's own");
    let head_edits = keep.session.head_root().unwrap();
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(keep.session.head_root().unwrap(), head_edits, "not committed before it is quiet");
    wait("the edits landed", || keep.pending().unwrap().0 == 0 && runtime().block_on(finder.item(&p(&["docs", "a.txt"]))).map(|i| i.size == Some(4) && i.status.is_none()).unwrap_or(false));

    let target = files.path().join("out.txt");
    let item = runtime().block_on(finder.item(&p(&["docs", "a.txt"]))).unwrap();
    finder.fetch(item.hash.as_deref().unwrap(), "a.txt", &target, &Default::default()).unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "beta");
}

#[test]
#[ignore]
fn finder_reads_the_thumbnails_keep_made_by_item_id() {
    use bunkerli_app::kinds::{UploadFile, add_file, upload_batch};
    let backend = tokio::runtime::Runtime::new().unwrap().block_on(backend::Backend::start());
    let (dir, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let keep = VaultApp::open(VaultSession::register(&backend.url, "thumbs", "a good password", None, dir.path()).unwrap()).unwrap();
    keep.create_folder(&[], "Files").unwrap();
    let upload = |parent: &[&str], name: &str, body: &str, id: &str| {
        let source = files.path().join(name);
        std::fs::write(&source, body).unwrap();
        UploadFile { parent_path: p(parent), name: name.into(), source: source.to_string_lossy().into_owned(), item_id: Some(id.into()), size: 0, modified: Some(1000), created: None, seed_preview: false, consume_source: false }
    };
    let batch = keep.queue.start(&upload_batch("t1", None), None).unwrap();
    let photo = upload(&["Files", "pics"], "a.jpg", "pixels", "id-a");
    let thumb = upload(&["Files", "pics", ".thumbs"], "id-a.jpg", "jpeg-bytes", "t-a");
    keep.queue.start(&add_file(vec![photo, thumb], None, None, vec![]).unwrap(), Some(&batch)).unwrap();
    keep.queue.close(&batch).unwrap();
    wait("the upload landed", || keep.pending().unwrap().0 == 0 && keep.session.head_root().unwrap() == keep.ops.queue_confirmed().unwrap());

    let s = &keep.session;
    let ext = VaultApp::open_named(VaultSession::resume(&s.server_url, &s.vault_id, &s.username, s.vault_key, &s.token().unwrap(), dir.path()).unwrap(), "jobs.finder.json").unwrap();
    let finder = Finder::open(ext).unwrap();
    let asked = vec![(p(&["pics", "a.jpg"]), "id-a".to_string()), (p(&["pics", "b.jpg"]), "id-b".to_string()), (p(&["notes.txt"]), "id-n".to_string())];
    let got = finder.thumbnails(&asked, &Default::default()).unwrap();
    assert_eq!(got, vec![Some(b"jpeg-bytes".to_vec()), None, None]);
}
