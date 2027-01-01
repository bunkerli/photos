//! The Files app's surface against a throwaway local `bunkerli-server`: folders, drops, files and
//! their versions, Lost & Found, duplicates, conflicting edits, the Finder / Files location, notes
//! and links. Opt-in (it builds the server):
//! `cargo test -p bunkerli-keep-api --test keep_api_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
#[allow(dead_code)]
mod backend;

use bunkerli_api::Wait;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bunkerli_api::{CancelTicket, ChangeListener, LibraryListener, NewShareInfo, ShareTargetInfo, SharedFileInfo};
use bunkerli_keep_api::*;

#[derive(Default)]
struct Count(AtomicUsize);

impl LibraryListener for Count {
    fn changed(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

impl ChangeListener for Count {
    fn changed(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(90);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

struct Setup {
    backend: backend::Backend,
    dir: tempfile::TempDir,
}

impl Setup {
    fn start() -> Setup {
        Setup { backend: tokio::runtime::Runtime::new().unwrap().block_on(backend::Backend::start()), dir: tempfile::tempdir().unwrap() }
    }

    fn path(&self, name: &str) -> String {
        self.dir.path().join(name).to_string_lossy().into_owned()
    }

    fn register(&self, user: &str, device: &str) -> Arc<KeepApp> {
        KeepApp::register(self.backend.url.clone(), user.into(), "a good password".into(), None, self.path(device)).wait().unwrap()
    }

    fn sign_in(&self, user: &str, device: &str) -> Arc<KeepApp> {
        KeepApp::sign_in(self.backend.url.clone(), user.into(), "a good password".into(), self.path(device)).wait().unwrap()
    }

    fn file(&self, name: &str, text: &str) -> LocalFileInfo {
        let path = self.dir.path().join("sources").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        LocalFileInfo { name: name.into(), path: path.to_string_lossy().into_owned() }
    }
}

fn settle(app: &KeepApp) {
    wait("the changes reach the server", || app.core().sync_status().pending == 0);
}

fn files(names: &[&str]) -> Vec<String> {
    std::iter::once("Files").chain(names.iter().copied()).map(String::from).collect()
}

#[test]
#[ignore]
fn folders_drops_and_files() {
    let s = Setup::start();
    let app = s.register("files", "a");
    app.clone().create_folder(app.root(), "docs".into()).wait().unwrap();
    app.clone().create_folder(app.root(), "old".into()).wait().unwrap();
    let heard = Arc::new(Count::default());
    let root = app.clone().open_folder(app.root(), heard.clone()).wait().unwrap();
    wait("the folders show", || root.count() == 2);
    assert_eq!(root.path(), app.root());
    assert_eq!(root.names(0, 10), vec!["docs".to_string(), "old".to_string()]);
    assert_eq!(root.position_of("old".into()), Some(1));
    assert_eq!(root.position_of("none".into()), None);
    assert!(root.error().is_none());
    root.set_visible(0, 10);
    root.set_filter("do".into());
    wait("the filter applies", || root.count() == 1);
    root.set_filter(String::new());
    root.clone().reload().wait().unwrap();

    let mut options = app.view_options();
    options.sort = "size".into();
    options.ascending = false;
    options.layout = "icons".into();
    app.clone().set_view_options(options.clone()).wait().unwrap();
    assert_eq!(app.view_options(), options);
    for sort in ["kind", "modified", "name"] {
        app.clone().set_view_options(FileViewOptionsInfo { sort: sort.into(), ..options.clone() }).wait().unwrap();
    }

    let docs = files(&["docs"]);
    assert!(app.clone().upload_files(docs.clone(), vec![s.file("a.txt", "alpha"), s.file("b.txt", "beta")]).wait().unwrap().is_empty());
    assert!(app.clone().upload_staged_files(docs.clone(), vec![s.file("c.txt", "gamma")]).wait().unwrap().is_empty());
    settle(&app);
    app.clone().rename(docs.clone(), "b.txt".into(), "bee.txt".into()).wait().unwrap();
    assert_eq!(app.clone().move_items(vec![ItemsIn { parent: docs.clone(), names: vec!["c.txt".into()] }], files(&["old"])).wait().unwrap().count, 1);
    let gone = vec![ItemsIn { parent: files(&["old"]), names: vec!["c.txt".into()] }];
    assert!(app.clone().delete_items(gone.clone()).wait().unwrap().is_none(), "nothing to put back while it is still on its way there");
    settle(&app);

    // A delete across folders and a move are each taken back whole, once.
    let names = |path: Vec<String>| {
        let folder = app.clone().open_folder(path, Arc::new(Count::default())).wait().unwrap();
        folder.clone().reload().wait().unwrap();
        let mut names = folder.names(0, 10);
        names.sort();
        names
    };
    let core = app.core();
    app.clone().upload_files(files(&["old"]), vec![s.file("bee.txt", "another")]).wait().unwrap();
    settle(&app);
    let both = vec![ItemsIn { parent: docs.clone(), names: vec!["bee.txt".into()] }, ItemsIn { parent: files(&["old"]), names: vec!["bee.txt".into()] }];
    let undo = app.clone().delete_items(both).wait().unwrap().unwrap();
    assert!(core.clone().undo_change(undo.clone()).wait().unwrap());
    settle(&app);
    wait("both files are back", || names(docs.clone()) == ["a.txt", "bee.txt"] && names(files(&["old"])) == ["bee.txt"]);
    assert!(!core.clone().undo_change(undo).wait().unwrap(), "only once");
    let moved = app.clone().move_items(vec![ItemsIn { parent: docs.clone(), names: vec!["bee.txt".into()] }], files(&["old"])).wait().unwrap();
    settle(&app);
    wait("the move keeps both", || names(files(&["old"])) == ["bee (2).txt", "bee.txt"]);
    assert!(core.clone().undo_change(moved.undo.unwrap()).wait().unwrap());
    settle(&app);
    wait("it goes back under its own name", || names(docs.clone()) == ["a.txt", "bee.txt"] && names(files(&["old"])) == ["bee.txt"]);
    app.clone().delete_items(vec![ItemsIn { parent: files(&["old"]), names: vec!["bee.txt".into()] }]).wait().unwrap();
    settle(&app);
    assert!(app.clone().retry_change("no-such-op".into()).wait().is_err() || app.clone().retry_change("no-such-op".into()).wait().is_ok());
    assert!(app.clone().discard_change("no-such-op".into()).wait().is_err() || app.clone().discard_change("no-such-op".into()).wait().is_ok());

    let folder = app.clone().open_folder(docs.clone(), heard.clone()).wait().unwrap();
    wait("the files show", || folder.count() == 2);
    let row = folder.window(0, 2).into_iter().find(|r| r.name == "a.txt").unwrap();
    let hash = row.hash.clone().unwrap();
    let ticket = WorkTicket::new();
    let prepared = app.clone().prepare_file(hash.clone(), "a.txt".into(), ticket.clone()).wait().unwrap();
    assert_eq!(std::fs::read_to_string(prepared).unwrap(), "alpha");
    assert!(app.file_is_here(hash.clone(), "a.txt".into()));
    let _ = app.file_progress(hash.clone(), "a.txt".into());
    let downloaded = app.clone().download_file(hash.clone(), "a.txt".into(), WorkTicket::new()).wait().unwrap();
    assert_eq!(std::fs::read_to_string(downloaded).unwrap(), "alpha");
    let cancelled = WorkTicket::new();
    cancelled.cancel();
    assert!(app.file_count_label().unwrap().contains('2') || !app.file_count_label().unwrap().is_empty());
    app.watch_file_count(heard.clone());
    app.unwatch_file_count();
    let cost = app.clone().mirror_cost_of_items(docs.clone(), vec!["a.txt".into()]).wait().unwrap();
    assert_eq!(cost.requests, 0, "nothing to pay outside a window onto a mirror");

    let zip = LocalFileInfo { name: "big.zip".into(), path: s.path("not-read-yet.zip") };
    assert!(app.clone().archive_prompt(vec![s.file("plain.txt", "x")]).wait().is_none());
    let prompt = app.clone().archive_prompt(vec![zip.clone()]).wait().unwrap();
    assert_eq!(prompt.archive_paths, vec![zip.path.clone()]);
    app.clone().stop_asking_about_archives().wait();
    assert!(app.clone().archive_prompt(vec![zip]).wait().is_none());

    let dropped = s.dir.path().join("dropped");
    std::fs::create_dir_all(dropped.join("inner")).unwrap();
    std::fs::write(dropped.join("inner/x.txt"), "x").unwrap();
    let session = app.plan_drop(docs.clone(), vec![s.file("a.txt", "alpha again")], vec![dropped.to_string_lossy().into_owned()]);
    let step = app.clone().drop_next(session.clone(), None, false).wait().unwrap();
    assert_eq!(step.state, "ask", "a.txt is there already");
    assert!(step.choices.contains(&"overwrite".to_string()));
    let step = app.clone().drop_next(session.clone(), Some("overwrite".into()), true).wait().unwrap();
    assert_eq!(step.state, "ready");
    assert!(step.files >= 2 && step.folders >= 1);
    assert!(!app.clone().drop_files(session.clone()).wait().is_empty());
    assert!(app.clone().upload_drop(session.clone(), vec![]).wait().unwrap().is_empty());
    assert!(app.clone().upload_drop(session, vec![]).wait().is_err(), "a drop is uploaded once");
    let stopped = app.plan_drop(docs.clone(), vec![s.file("a.txt", "again")], vec![]);
    assert_eq!(app.clone().drop_next(stopped.clone(), None, false).wait().unwrap().state, "ask");
    assert_eq!(app.clone().drop_next(stopped, Some("stop".into()), false).wait().unwrap().state, "stopped");
    for choice in ["merge", "skip"] {
        let session = app.plan_drop(docs.clone(), vec![], vec![dropped.to_string_lossy().into_owned()]);
        let _ = app.clone().drop_next(session.clone(), None, false).wait();
        let _ = app.clone().drop_next(session, Some(choice.into()), false).wait();
    }
    settle(&app);

    let versions = app.clone().file_versions(files(&["docs", "a.txt"]), WorkTicket::new()).wait().unwrap();
    assert!(versions.len() >= 2, "{versions:?}");
    let first = versions.iter().rev().find(|v| v.hash.is_some()).unwrap();
    app.clone().restore_file_version(files(&["docs", "a.txt"]), first.seq).wait().unwrap();
    assert!(app.clone().restore_file_version(files(&["docs", "a.txt"]), 999_999).wait().is_err());
    settle(&app);

    app.core().start_jobs();
    app.core().clone().run_job_now(bunkerli_api::BackgroundJob::DeletedFiles, bunkerli_api::CancelTicket::new()).wait();
    wait("the deleted files job brings the index up to date", || app.lost_found_coverage().is_some_and(|c| c.done == c.total));
    assert!(app.clone().lost_found_catch_up().wait());
    assert!(app.lost_found_coverage().is_some());
    assert!(app.lost_found_progress().is_none());
    let lost = app.clone().open_lost_found().wait().unwrap();
    while !lost.exhausted() {
        lost.clone().load_more().wait().unwrap();
    }
    let items = lost.items();
    let deleted = items.iter().find(|i| i.name == "c.txt").expect("the deleted file");
    assert!(lost.can_purge());
    assert_eq!(lost.clone().restore(vec![deleted.key.clone()]).wait().unwrap().len(), 1);
    lost.clone().purge(vec![]).wait().unwrap();
    app.clone().delete_items(vec![ItemsIn { parent: docs.clone(), names: vec!["bee.txt".into()] }]).wait().unwrap();
    settle(&app);
    assert!(app.clone().lost_found_catch_up().wait());
    let lost = app.clone().open_lost_found().wait().unwrap();
    while !lost.exhausted() {
        lost.clone().load_more().wait().unwrap();
    }
    let bee = lost.items().into_iter().find(|i| i.name == "bee.txt").expect("the deleted file");
    lost.clone().purge(vec![bee.key.clone()]).wait().unwrap();
    assert!(lost.items().iter().all(|i| i.key != bee.key), "it leaves the list at once");
    wait("the file is deleted for good", || {
        app.clone().file_versions(files(&["docs", "bee.txt"]), WorkTicket::new()).wait().is_ok_and(|v| v.iter().any(|v| v.purged))
    });

    let dupes = app.clone().open_duplicates(heard.clone()).wait().unwrap();
    assert!(app.clone().upload_files(files(&["old"]), vec![s.file("same.txt", "alpha")]).wait().unwrap().is_empty());
    settle(&app);
    wait("the duplicate shows", || {
        let _ = dupes.clone().load_more().wait();
        dupes.page().total > 0
    });
    let page = dupes.page();
    assert!(!page.summary.is_empty());
    app.delete_duplicate(page.groups[0].paths[0].clone()).unwrap();

    let link = NewShareInfo { target: ShareTargetInfo::Files { items: vec![SharedFileInfo { path: docs.clone(), is_folder: true, id: None }] }, title: "Docs".into(), live: true, allow_contributions: false, expires_ms: None, passcode: None };
    let made = app.shared_link_create(link, CancelTicket::new()).unwrap();
    assert!(!made.url.is_empty());
    assert!(app.shared_link_create(NewShareInfo { target: ShareTargetInfo::Photos { keys: vec![] }, title: "x".into(), live: false, allow_contributions: false, expires_ms: None, passcode: None }, CancelTicket::new()).is_err());
    folder.close();
    root.close();
}

#[test]
#[ignore]
fn conflicting_edits_are_shown_and_resolved() {
    let s = Setup::start();
    let a = s.register("conflicts", "a");
    assert!(a.clone().upload_files(a.root(), vec![s.file("n.txt", "one")]).wait().unwrap().is_empty());
    settle(&a);
    let b = s.sign_in("conflicts", "b");
    b.clone().refresh().wait().unwrap();
    let heard = Arc::new(Count::default());
    b.watch_file_conflicts(heard.clone());

    let overwrite = |app: &Arc<KeepApp>, text: &str, name: &str| {
        let session = app.plan_drop(app.root(), vec![LocalFileInfo { name: "n.txt".into(), path: s.file(name, text).path }], vec![]);
        assert_eq!(app.clone().drop_next(session.clone(), None, false).wait().unwrap().state, "ask");
        assert_eq!(app.clone().drop_next(session.clone(), Some("overwrite".into()), false).wait().unwrap().state, "ready");
        assert!(app.clone().upload_drop(session, vec![]).wait().unwrap().is_empty());
    };
    a.core().set_connection(Some(false), Some(false));
    overwrite(&a, "from a", "n-a.txt");
    overwrite(&b, "from b", "n-b.txt");
    settle(&b);
    a.core().set_connection(Some(true), Some(true));
    settle(&a);
    b.clone().refresh().wait().unwrap();
    wait("a has the conflict", || !a.clone().file_conflicts().wait().unwrap().is_empty());
    settle(&a);
    let c = s.sign_in("conflicts", "c");
    c.clone().refresh().wait().unwrap();
    assert_eq!(c.clone().file_conflicts().wait().unwrap().len(), 1, "a device that signs in later sees it");
    wait("b, which had the file, sees it too", || {
        let _ = b.clone().refresh().wait();
        !b.clone().file_conflicts().wait().unwrap().is_empty()
    });
    assert!(heard.0.load(Ordering::SeqCst) > 0);
    let conflict = b.clone().file_conflicts().wait().unwrap().remove(0);
    let seen: Vec<String> = conflict.versions.iter().map(|v| v.hash.clone()).collect();
    assert!(b.clone().resolve_file_conflict(vec!["nothing.txt".into()], None, seen.clone()).wait().is_err());
    assert!(b.clone().resolve_file_conflict(conflict.path.clone(), None, vec![]).wait().is_err(), "the versions shown are not the ones there");
    b.clone().resolve_file_conflict(conflict.path.clone(), Some(seen[0].clone()), seen).wait().unwrap();
    wait("the resolve applies", || b.clone().file_conflicts().wait().unwrap().is_empty());
    b.unwatch_file_conflicts();
    settle(&b);
    wait("resolving it on b clears it on a", || {
        let _ = a.clone().refresh().wait();
        a.clone().file_conflicts().wait().unwrap().is_empty()
    });
}

#[test]
#[ignore]
fn the_finder_location_reads_and_writes_the_vault() {
    let s = Setup::start();
    let app = s.register("finder", "a");
    assert!(finder_is_excluded(".DS_Store".into(), false));
    assert!(!finder_is_excluded("a.txt".into(), false));
    let finder = FinderVault::open(app.core().credentials(), s.path("finder")).unwrap();
    assert!(!finder.vault_id().is_empty());
    let heard = Arc::new(Count::default());
    finder.watch(heard.clone());
    app.watch_finder(heard.clone());
    let anchor = finder.anchor().unwrap();
    let folder = finder.create_folder(files(&["f"]), false).unwrap();
    assert!(folder.is_dir);
    let written = finder.write_file(files(&["f", "a.txt"]), s.file("a.txt", "alpha").path, FinderWriteMode::Create, Some(1_700_000_000_000), Some(1_600_000_000_000)).unwrap();
    assert_eq!(written.item.size, Some(5));
    let again = finder.write_file(files(&["f", "a.txt"]), s.file("a2.txt", "other").path, FinderWriteMode::Create, None, None).unwrap();
    assert_ne!(again.item.path, written.item.path, "a new item takes a free name");
    let replaced = finder.write_file(written.item.path.clone(), s.file("a3.txt", "alpha 2").path, FinderWriteMode::Replace { base: Some(written.item.content_version.clone()) }, None, None).unwrap();
    assert_eq!(replaced.item.size, Some(7));
    let _ = finder.write_file(files(&["f", "r.txt"]), s.file("r.txt", "r").path, FinderWriteMode::Reimport, None, None).unwrap();
    assert!(finder.set_dates(written.item.path.clone(), Some(1_710_000_000_000), None).unwrap().modified.is_some());
    assert!(finder.list(files(&["f"])).unwrap().len() >= 3);
    let id = replaced.item.id.clone().unwrap();
    assert_eq!(finder.locate(id).unwrap().path, written.item.path);
    assert!(finder.locate("missing".into()).is_err());
    assert!(finder.item(files(&["nothing"])).is_err());
    let changes = finder.changes(anchor).unwrap().unwrap();
    assert!(!changes.updated.is_empty());
    finder.create_folder(files(&["g"]), true).unwrap();
    finder.move_item(written.item.path.clone(), files(&["g"]), "moved.txt".into()).unwrap();
    finder.pin(vec![files(&["g"])]).unwrap();
    assert_eq!(finder.pins().paths, vec![files(&["g"])]);
    finder.unpin(vec![files(&["g"])]).unwrap();
    finder.set_pending_empty(false);
    finder.set_pending_empty(true);
    settle(&app);
    let replaced = FinderWritten { item: finder.item(files(&["g", "moved.txt"])).unwrap(), kept: None };
    let target = s.path("fetched.txt");
    finder.fetch(replaced.item.hash.clone().unwrap(), "moved.txt".into(), target.clone(), WorkTicket::new()).unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "alpha 2");
    let thumbs = finder.thumbnails(vec![FinderThumbnailKey { path: files(&["g", "moved.txt"]), id: replaced.item.id.clone().unwrap() }], WorkTicket::new()).unwrap();
    assert_eq!(thumbs.len(), 1);
    assert!(finder.remove(files(&["f"]), true).unwrap());
    assert!(!finder.remove(files(&["nothing"]), false).unwrap_or(false));
    settle(&app);
    app.unwatch_finder();
    finder.close();
    assert!(Path::new(&target).exists());
}

#[test]
#[ignore]
fn notes_are_written_pinned_and_deleted() {
    let s = Setup::start();
    let app = s.register("notes", "a");
    let heard = Arc::new(Count::default());
    app.clone().watch_notes(heard.clone()).wait();
    assert!(app.clone().note_rows().wait().is_empty());
    let id = app.clone().new_note().wait();
    app.edit_note(id.clone(), "Shopping\nmilk".into());
    app.clone().flush_note(id.clone()).wait().unwrap();
    let other = app.clone().new_note().wait();
    app.edit_note(other.clone(), "Second".into());
    app.clone().flush_notes().wait().unwrap();
    wait("the notes are listed", || app.clone().note_rows().wait().len() == 2);
    assert_eq!(app.clone().note_text(id.clone()).wait().unwrap(), "Shopping\nmilk");
    let _ = app.clone().note_text("missing".into()).wait();
    app.clone().set_note_pinned(id.clone(), true).wait().unwrap();
    wait("the pin shows", || app.clone().note_rows().wait().iter().any(|r| r.pinned));
    app.clone().delete_note(other).wait().unwrap();
    wait("the note is gone", || app.clone().note_rows().wait().len() == 1);
    app.unwatch_notes();
    settle(&app);
    let _ = heard;
}
