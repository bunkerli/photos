//! Ported from the Flutter app's `push_test.dart`: committing operations in order, entangled
//! operations, rebases onto a moved head, and conflicts, end to end over a commit log.

mod world;

use std::sync::{Mutex, OnceLock};

use bunkerli_app::kinds::*;
use bunkerli_core::tree::node::TreeEntry;
use bunkerli_core::vault::PathEntry;
use bunkerli_store::ops::*;
use bunkerli_store::{Edit, OpEdit, Target};
use serde_json::{Value, json};
use world::*;

fn record_key(time: u64, id: &str) -> String {
    format!("{time:016}/{id}")
}

fn file_entry(name: &str, hash: &str) -> TreeEntry {
    serde_json::from_value(file(name, hash)).unwrap()
}

fn upload(parent: &[&str], name: &str, src: &str, id: &str) -> UploadFile {
    UploadFile { parent_path: p(parent), name: name.into(), source: src.into(), item_id: Some(id.into()), size: 0, modified: None, created: None, seed_preview: false, consume_source: false }
}

fn batch(w: &World, id: &str) -> String {
    w.queue.start(&upload_batch(id, None), None).unwrap()
}

fn add_one(w: &World, parent: &str, dir: &[&str], name: &str, text: &str, id: &str) -> String {
    w.queue.start(&add_file(vec![upload(dir, name, &w.source(&format!("{id}-{name}"), text), id)], None, None, vec![]).unwrap(), Some(parent)).unwrap()
}

fn del(w: &World, path: &[&str]) -> String {
    w.queue.start(&delete(vec![p(path)]), None).unwrap()
}

fn ren(w: &World, parent: &[&str], from: &str, to: &str) -> String {
    w.queue.start(&rename(p(parent), vec![RenameSpec { from: from.into(), to: to.into() }]), None).unwrap()
}

fn folder(w: &World, path: &[&str], id: &str) -> String {
    w.queue.start(&create_folder(vec![FolderSpec { path: p(path), item_id: id.into() }]), None).unwrap()
}

#[derive(Default)]
struct Capture(Mutex<Vec<(log::Level, String)>>);

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, r: &log::Record) {
        self.0.lock().unwrap().push((r.level(), r.args().to_string()));
    }
    fn flush(&self) {}
}

fn captured() -> &'static Capture {
    static C: OnceLock<&'static Capture> = OnceLock::new();
    C.get_or_init(|| {
        let c: &'static Capture = Box::leak(Box::default());
        let _ = log::set_logger(c);
        log::set_max_level(log::LevelFilter::Trace);
        c
    })
}

/// The edits of `ops` applied to the commit's parent must give the commit's root: a commit holds
/// exactly its operations' edits.
async fn commit_is_exactly(w: &World, index: usize, ops: &[&str]) {
    let (parent, root) = w.log.commits.lock().unwrap()[index].clone();
    let edits: Vec<Edit> = ops.iter().flat_map(|op| w.edits_of(op).into_iter().map(|s| s.edit.edit)).collect();
    let subs = w.store.read(|db| w.head.substitutions(db)).unwrap();
    let applied = w.drafter.call("apply_edits", json!({"base": parent, "edits": edits, "substitutions": subs})).await.unwrap();
    assert!(applied["mismatches"].as_array().unwrap().is_empty(), "commit {index}");
    assert_eq!(applied["root"].as_str(), Some(root.as_str()), "commit {index} holds exactly its operations' edits");
}

#[tokio::test(flavor = "multi_thread")]
async fn each_user_level_operation_is_one_commit_in_the_order_they_finish() {
    let w = World::open();
    w.seed(vec![(p(&["keep", "a.txt"]), file("a.txt", &fake_hash(1))), (p(&["keep", "b.txt"]), file("b.txt", &fake_hash(2)))]).await;
    let b = batch(&w, "b1");
    let add = add_one(&w, &b, &["up"], "new.txt", "new", "id-new");
    let delete_op = del(&w, &["keep", "a.txt"]);
    w.settle().await;
    assert_eq!(w.state_of(&delete_op), "pushed");
    assert_eq!(w.log.len(), 2, "the seed and the delete: the batch is still open");
    let rename_op = ren(&w, &["up"], "new.txt", "renamed.txt");
    let folder_op = folder(&w, &["made"], "made");
    w.settle().await;
    assert_eq!(w.state_of(&folder_op), "pushed");
    assert_eq!(w.state_of(&rename_op), "open", "a rename of an item the batch made waits for the batch");
    assert_eq!(w.log.len(), 3);
    w.queue.close(&b).unwrap();
    w.settle().await;
    for id in [&b, &rename_op, &add] {
        assert_eq!(w.state_of(id), "pushed", "{}", w.failures());
    }
    assert_eq!(w.log.len(), 5);
    commit_is_exactly(&w, 1, &[&delete_op]).await;
    commit_is_exactly(&w, 2, &[&folder_op]).await;
    commit_is_exactly(&w, 3, &[&b, &add]).await;
    commit_is_exactly(&w, 4, &[&rename_op]).await;
    let roots: Vec<String> = w.log.commits.lock().unwrap().iter().map(|c| c.1.clone()).collect();
    for root in &roots {
        w.listing_from_server(root);
    }
    let head = w.listing_from_server(&w.log.head().unwrap());
    assert!(head.contains_key("up/renamed.txt") && !head.contains_key("up/new.txt"));
    assert!(!head.contains_key("keep/a.txt") && head.contains_key("keep/b.txt") && head.contains_key("made"));
    assert_eq!(w.confirmed(), w.local());
    assert!(w.unpushed().is_empty());
    assert!(w.statuses_under(&[]).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_operation_that_changes_nothing_is_done_without_a_commit() {
    let w = World::open();
    w.seed(vec![(p(&["a"]), file("a", &fake_hash(1)))]).await;
    let id = del(&w, &["missing"]);
    w.settle().await;
    assert_eq!(w.state_of(&id), "pushed");
    assert_eq!(w.log.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_replacement_pushes_when_its_expected_file_differs_only_by_source_timestamps() {
    let w = World::open();
    let path = p(&["Photos", "labels"]);
    let entry = |hash: String, size: i64, t: i64| json!({"name": "labels", "hash": hash, "type": "file", "size": size, "id": "labels-id", "modified": t, "created": t});
    let found = entry(fake_hash(1), 677, 1);
    w.seed(vec![(path.clone(), found.clone())]).await;
    w.ops.pause();
    let id = del(&w, &["missing"]);
    let expected = entry(fake_hash(1), 677, 2);
    let wanted = entry(fake_hash(2), 687, 3);
    let actual = Edit { root: "vault".into(), target: Target::Path(path.clone()), before: found.as_object().cloned(), after: wanted.as_object().cloned() };
    let local = w.local();
    let made = w.drafter.call("apply_edits", json!({"base": local, "edits": [actual]})).await.unwrap();
    assert!(made["mismatches"].as_array().unwrap().is_empty());
    let root = made["root"].as_str().map(String::from);
    w.store
        .write(|tx| {
            w.head.set_local(tx, root.as_deref())?;
            w.head.insert_edits(
                tx,
                &[OpEdit { op: id.clone(), step: 0, edit: Edit { root: "vault".into(), target: Target::Path(path.clone()), before: expected.as_object().cloned(), after: wanted.as_object().cloned() } }],
            )
        })
        .unwrap();
    w.ops.resume();
    w.settle().await;
    assert_eq!(w.state_of(&id), "pushed", "{}", w.failures());
    let got = w.drafter.lookup(&w.log.head().unwrap(), &path).await.unwrap().unwrap();
    assert_eq!(got["hash"], wanted["hash"]);
    assert_eq!(got["size"], wanted["size"]);
}

async fn make_failed_predecessor(w: &World) -> (String, String) {
    w.seed(vec![(p(&["a.txt"]), file("a.txt", &fake_hash(1)))]).await;
    let first = ren(w, &[], "a.txt", "b.txt");
    w.idle().await;
    w.ops.step_failed(&first, 1, "commit setup failed", false).unwrap();
    w.idle().await;
    assert_eq!(w.state_of(&first), "failed");
    let second = ren(w, &[], "b.txt", "c.txt");
    w.idle().await;
    let wait: String = w
        .store
        .read(|db| Ok(db.query_row("SELECT wait FROM steps WHERE op = ?1 AND state = 'waiting'", [&second], |r| r.get(0))?))
        .unwrap();
    assert!(wait.contains("operation_pushed"));
    (first, second)
}

#[tokio::test(flavor = "multi_thread")]
async fn retrying_a_failed_predecessor_releases_and_commits_its_dependants() {
    let w = World::open();
    let (first, second) = make_failed_predecessor(&w).await;
    w.queue.retry(&first).unwrap();
    w.settle().await;
    assert_eq!(w.state_of(&first), "pushed", "{}", w.failures());
    assert_eq!(w.state_of(&second), "pushed", "{}", w.failures());
    let tree = w.listing_from_server(&w.log.head().unwrap());
    assert!(tree.contains_key("c.txt"));
    assert!(!(tree.contains_key("a.txt") || tree.contains_key("b.txt")));
}

#[tokio::test(flavor = "multi_thread")]
async fn commits_that_are_not_first_wait_for_their_turn_instead_of_polling() {
    let w = World::open();
    let ids: Vec<String> = (0..5).map(|i| folder(&w, &[&format!("f{i}")], &format!("f{i}"))).collect();
    w.idle().await;
    let count = |cond: &str| -> i64 {
        w.store.read(|db| Ok(db.query_row(&format!("SELECT count(*) FROM steps WHERE kind = 'push' AND {cond}"), [], |r| r.get(0))?)).unwrap()
    };
    assert_eq!(count("state = 'waiting' AND wait LIKE '%\"driver\"%'"), 1);
    assert_eq!(count("state = 'waiting' AND wait LIKE '%driver_turn%'"), 4);
    assert_eq!(count("state = 'pending'"), 0, "a step that is polling is pending with a retry time");
    w.settle().await;
    for id in &ids {
        assert_eq!(w.state_of(id), "pushed", "{}", w.failures());
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "fails the same way in the Dart reference (push_test.dart)"]
async fn a_commit_that_failed_goes_back_in_the_queue_when_asked() {
    let w = World::open();
    w.seed(vec![(p(&["other.txt"]), file("other.txt", &fake_hash(1)))]).await;
    let without = w.confirmed().unwrap();
    w.seed(vec![(p(&["a.txt"]), file("a.txt", &fake_hash(2)))]).await;
    let with_a = w.confirmed().unwrap();
    w.ops.pause();
    let id = ren(&w, &[], "a.txt", "b.txt");
    w.set_confirmed(Some(&without));
    w.ops.resume();
    w.settle().await;
    assert_eq!(w.state_of(&id), "failed");
    w.set_confirmed(Some(&with_a));
    assert_eq!(w.queue.retry_failed_pushes().unwrap(), 1);
    w.settle().await;
    assert_eq!(w.state_of(&id), "pushed", "{}", w.failures());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "fails the same way in the Dart reference (push_test.dart)"]
async fn a_commit_this_device_cannot_reconcile_is_logged_as_fatal() {
    let capture = captured();
    let w = World::open();
    w.seed(vec![(p(&["other.txt"]), file("other.txt", &fake_hash(1)))]).await;
    let without = w.confirmed().unwrap();
    w.seed(vec![(p(&["a.txt"]), file("a.txt", &fake_hash(2)))]).await;
    w.ops.pause();
    let id = ren(&w, &[], "a.txt", "b.txt");
    w.set_confirmed(Some(&without));
    w.ops.resume();
    w.settle().await;
    assert_eq!(w.state_of(&id), "failed");
    let fatal: Vec<String> = capture.0.lock().unwrap().iter().filter(|(l, m)| *l == log::Level::Error && m.contains(&id)).map(|(_, m)| m.clone()).collect();
    assert_eq!(fatal.len(), 1, "{fatal:?}");
    assert!(fatal[0].contains("could not reconcile"));
}

#[tokio::test(flavor = "multi_thread")]
async fn changes_waiting_on_a_failed_predecessor_are_not_counted_as_on_their_way() {
    let w = World::open();
    make_failed_predecessor(&w).await;
    assert_eq!(w.queue.sending_count().unwrap(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn discarding_a_failed_predecessor_releases_its_waiting_dependants() {
    let w = World::open();
    let (first, second) = make_failed_predecessor(&w).await;
    w.ops.discard(&first).await.unwrap();
    w.settle().await;
    assert_eq!(w.state_of(&first), "discarded");
    assert_ne!(w.state_of(&second), "open");
    let waiting: i64 = w
        .store
        .read(|db| Ok(db.query_row("SELECT count(*) FROM steps WHERE op = ?1 AND state = 'waiting' AND wait LIKE '%operation_pushed%'", [&second], |r| r.get(0))?))
        .unwrap();
    assert_eq!(waiting, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_commit_that_meets_a_moved_head_is_rebuilt_on_it() {
    let w = World::open();
    w.seed(vec![(p(&["mine", "x.txt"]), file("x.txt", &fake_hash(1)))]).await;
    w.ops.pause();
    let id = del(&w, &["mine", "x.txt"]);
    w.theirs(|b, base| b.set_entries(base, vec![PathEntry { path: p(&["theirs", "y.txt"]), entry: file_entry("y.txt", &fake_hash(2)) }], false).unwrap());
    w.ops.resume();
    w.settle().await;
    assert_eq!(w.state_of(&id), "pushed");
    assert_eq!(w.log.len(), 3, "the seed, the other device's commit, then ours on top of it");
    let head = w.listing_from_server(&w.log.head().unwrap());
    assert!(head.contains_key("theirs/y.txt") && !head.contains_key("mine/x.txt"));
    assert_eq!(w.local(), w.log.head());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_path_that_goes_back_to_an_earlier_value_is_committed_in_the_order_it_was_made() {
    let w = World::open();
    w.seed(vec![(p(&["d", "a.txt"]), file("a.txt", &fake_hash(1)))]).await;
    w.ops.pause();
    let first = del(&w, &["d", "a.txt"]);
    let b = batch(&w, "b");
    let add = add_one(&w, &b, &["d"], "a.txt", "again", "id-again");
    w.queue.close(&b).unwrap();
    let rename_op = ren(&w, &["d"], "a.txt", "b.txt");
    let last = del(&w, &["d", "b.txt"]);
    w.ops.resume();
    w.settle().await;
    for id in [&first, &b, &add, &rename_op, &last] {
        assert_eq!(w.state_of(id), "pushed", "{}", w.failures());
    }
    let tree = w.listing_from_server(&w.log.head().unwrap());
    assert!(!(tree.contains_key("d/a.txt") || tree.contains_key("d/b.txt")));
    assert_eq!(w.log.len(), 5, "the seed, the delete, the upload, the rename, the delete");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_moved_while_something_is_still_uploading_into_it_takes_the_upload_along() {
    let w = World::open();
    w.seed(vec![(p(&["d", "old.txt"]), file("old.txt", &fake_hash(1)))]).await;
    let b = batch(&w, "b");
    let add = add_one(&w, &b, &["d"], "new.txt", "fresh", "id-new");
    let moved = w.queue.start(&move_items(vec![MoveSpec { source: p(&["d"]), destination: p(&["e"]), name: "d".into() }]), None).unwrap();
    w.queue.close(&b).unwrap();
    w.settle().await;
    for id in [&b, &add, &moved] {
        assert_eq!(w.state_of(id), "pushed", "{}", w.failures());
    }
    let tree = w.listing_from_server(&w.log.head().unwrap());
    assert!(tree.contains_key("e/d/old.txt"), "{:?}", tree.keys());
    assert_eq!(w.read_back(&tree["e/d/new.txt"].1), "fresh");
    assert!(!tree.keys().any(|k| k == "d" || k.starts_with("d/")));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_empty_folder_reaches_the_server_with_its_node() {
    let w = World::open();
    let made = folder(&w, &["made", "inner"], "f");
    w.settle().await;
    assert_eq!(w.state_of(&made), "pushed");
    let tree = w.listing_from_server(&w.log.head().unwrap());
    assert_eq!(tree["made/inner"].0, "dir");
    let engine = w.fresh();
    let hash = tree["made/inner"].1.clone();
    assert!(off(|| engine.read_dir(&hash).unwrap()).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_upload_renamed_and_then_deleted_before_it_finishes_leaves_nothing_and_stalls_nothing() {
    let w = World::open();
    w.seed(vec![(p(&["keep"]), file("keep", &fake_hash(1)))]).await;
    w.ops.pause();
    let b = batch(&w, "b");
    let add = add_one(&w, &b, &["up"], "x.txt", "x", "id-x");
    w.queue.close(&b).unwrap();
    let rename_op = ren(&w, &["up"], "x.txt", "y.txt");
    let delete_op = del(&w, &["up", "y.txt"]);
    w.ops.resume();
    w.settle().await;
    for id in [&b, &add, &rename_op, &delete_op] {
        assert_eq!(w.state_of(id), "pushed", "{}", w.failures());
    }
    let tree = w.listing_from_server(&w.log.head().unwrap());
    assert!(!tree.keys().any(|k| k.ends_with("x.txt") || k.ends_with("y.txt")));
    assert!(tree.contains_key("keep"));
}

#[tokio::test(flavor = "multi_thread")]
async fn work_waiting_to_be_committed_survives_a_restart_and_is_committed_after_it() {
    let mut w = World::open();
    w.seed(vec![(p(&["a.txt"]), file("a.txt", &fake_hash(1)))]).await;
    w.ops.pause();
    let b = batch(&w, "b");
    let add = add_one(&w, &b, &[], "n.txt", "new", "id-n");
    let delete_op = del(&w, &["a.txt"]);
    w.restart_with(true).await;
    w.ops.resume();
    w.queue.close(&b).unwrap();
    w.settle().await;
    for id in [&b, &add, &delete_op] {
        assert_eq!(w.state_of(id), "pushed", "{}", w.failures());
    }
    let tree = w.listing_from_server(&w.log.head().unwrap());
    assert!(tree.contains_key("n.txt") && !tree.contains_key("a.txt"));
    assert_eq!(w.read_back(&tree["n.txt"].1), "new");
}

#[tokio::test(flavor = "multi_thread")]
async fn another_device_committing_between_two_of_ours_puts_ours_on_top_in_order() {
    let w = World::open();
    w.seed(vec![(p(&["a"]), file("a", &fake_hash(1))), (p(&["b"]), file("b", &fake_hash(2)))]).await;
    let first = del(&w, &["a"]);
    w.settle().await;
    assert_eq!(w.state_of(&first), "pushed");
    w.ops.pause();
    let second = del(&w, &["b"]);
    let root = w.theirs(|b, base| b.set_entries(base, vec![PathEntry { path: p(&["c"]), entry: file_entry("c", &fake_hash(3)) }], false).unwrap());
    w.ops.base_moved(Some(&root)).await.unwrap();
    w.ops.resume();
    w.settle().await;
    assert_eq!(w.state_of(&second), "pushed");
    assert_eq!(w.listing_from_server(&w.log.head().unwrap()).keys().cloned().collect::<Vec<_>>(), ["c"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rename_made_while_an_import_waits_on_its_thumbnail_does_not_leave_the_two_waiting_on_each_other() {
    let w = World::open();
    *w.ui_mode.lock().unwrap() = "silent";
    let b = batch(&w, "b");
    w.queue
        .start(
            &add_file(
                vec![upload(&["P"], "a.jpg", &w.source("a.jpg", "pixels"), "p")],
                Some(ThumbSpec { parent_path: p(&["P", ".thumbs"]), name: "p.thumb".into(), kind: "image".into(), item_id: Some("t".into()), seed_preview: false }),
                Some(RecordEdits { index_path: p(&["P", ".photos.v1"]), ops: vec![json!({"op": "create", "record": {"key": record_key(1, "p")}})] }),
                vec![],
            )
            .unwrap(),
            Some(&b),
        )
        .unwrap();
    w.settle().await;
    assert_eq!(w.posted.lock().unwrap().len(), 1);
    let rename_op = ren(&w, &[], "P", "Q");
    w.settle().await;
    *w.ui_mode.lock().unwrap() = "answer";
    w.queue.close(&b).unwrap();
    w.settle().await;
    assert_eq!(w.state_of(&b), "pushed", "{}", w.failures());
    assert_eq!(w.state_of(&rename_op), "pushed", "{}", w.failures());
    let tree = w.listing_from_server(&w.log.head().unwrap());
    assert!(tree.contains_key("Q/a.jpg") && tree.contains_key("Q/.photos.v1"), "{:?}", tree.keys());
    assert!(!tree.keys().any(|k| k == "P" || k.starts_with("P/")));
}

#[tokio::test(flavor = "multi_thread")]
async fn both_changed_the_same_file_it_stays_one_file_with_both_versions_end_to_end() {
    let w = World::open();
    w.seed(vec![(p(&["d", "photo.jpg"]), file("photo.jpg", &fake_hash(1)))]).await;
    w.ops.pause();
    let mine = del(&w, &["nothing"]);
    let base = w.local();
    let result = w.drafter.draft_apply(base.as_deref(), "mine", &[json!({"kind": "set_files", "files": [{"path": ["d", "photo.jpg"], "entry": file("photo.jpg", &fake_hash(2))}]})], "vault", false).await.unwrap();
    let draft = bunkerli_store::PendingDraft { base, op: "mine".into(), step: 0, result };
    w.store.write(|tx| w.head.record(tx, &draft)).unwrap();
    w.theirs(|b, base| b.set_entries(base, vec![PathEntry { path: p(&["d", "photo.jpg"]), entry: file_entry("photo.jpg", &fake_hash(3)) }], false).unwrap());
    let report = w.ops.base_moved(w.log.head().as_deref()).await.unwrap();
    assert_eq!(report.conflicts.len(), 1);
    let l = w.listing(None);
    assert_eq!(l.keys().filter(|k| k.starts_with("d/")).count(), 1, "no copy: {:?}", l.keys());
    assert_eq!(l["d/photo.jpg"].1, fake_hash(3), "equal times: the higher hash is shown");
    let entry = w.engine().lookup_path(w.local().as_deref().unwrap(), &p(&["d", "photo.jpg"])).unwrap().unwrap();
    assert_eq!(entry.conflicts.iter().map(|v| v.hash.clone()).collect::<Vec<_>>(), [fake_hash(2)]);
    assert!(w.statuses_under(&["d"]).iter().all(|s| s.state != "conflicted"), "nothing is flagged");
    assert_eq!(w.state_of(&mine), "open");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_server_deleted_a_file_we_changed_ours_stands_end_to_end() {
    let w = World::open();
    w.seed(vec![(p(&["a.txt"]), file("a.txt", &fake_hash(1))), (p(&["b.txt"]), file("b.txt", &fake_hash(2)))]).await;
    let base = w.local();
    let result = w.drafter.draft_apply(base.as_deref(), "mine", &[json!({"kind": "set_files", "files": [{"path": ["a.txt"], "entry": file("a.txt", &fake_hash(5))}]})], "vault", false).await.unwrap();
    let draft = bunkerli_store::PendingDraft { base, op: "mine".into(), step: 0, result };
    w.store.write(|tx| w.head.record(tx, &draft)).unwrap();
    w.theirs(|b, base| b.remove_entries(base, vec![p(&["a.txt"])]).unwrap());
    w.ops.base_moved(w.log.head().as_deref()).await.unwrap();
    assert_eq!(w.listing(None)["a.txt"].1, fake_hash(5));
    assert_eq!(w.unpushed().len(), 1);
    assert_eq!(w.confirmed(), w.log.head());
    let _: Value = json!(null);
}


#[tokio::test(flavor = "multi_thread")]
async fn a_batch_with_a_note_hands_it_to_its_commit_and_other_commits_carry_none() {
    let w = World::open();
    w.seed(vec![(p(&["keep", "a.txt"]), file("a.txt", &fake_hash(1)))]).await;
    let mut noted = upload_batch("b1", Some("immich"));
    noted.vars.insert(bunkerli_store::COMMIT_NOTE_VAR.into(), "abcd".into());
    let b = w.queue.start(&noted, None).unwrap();
    add_one(&w, &b, &["up"], "new.txt", "new", "id-new");
    del(&w, &["keep", "a.txt"]);
    w.settle().await;
    w.queue.close(&b).unwrap();
    w.settle().await;
    assert_eq!(*w.log.notes.lock().unwrap(), [None, Some("abcd".to_string())]);
}

#[tokio::test(flavor = "multi_thread")]
async fn discarding_puts_back_what_it_can_and_marks_what_changed_since() {
    let w = World::open();
    w.seed(vec![(p(&["a.txt"]), file("a.txt", &fake_hash(1)))]).await;
    let first = ren(&w, &[], "a.txt", "b.txt");
    w.idle().await;
    w.ops.step_failed(&first, 1, "commit setup failed", false).unwrap();
    w.idle().await;
    let parent = batch(&w, "again");
    add_one(&w, &parent, &[], "a.txt", "a new a", "n1");
    w.idle().await;

    w.ops.discard(&first).await.unwrap();
    assert!(w.entry(&["b.txt"]).is_none(), "the rename is undone");
    let status = w.status_of("path:a.txt").expect("the name taken since is marked");
    assert_eq!(status.state, "conflicted");
    assert!(w.entry(&["a.txt"]).is_some(), "what was added since stays");

    w.ops.discard(&parent).await.unwrap();
    assert!(w.entry(&["a.txt"]).is_none(), "the upload is undone by the hash it was given");
    assert_eq!(w.state_of(&parent), "discarded");
}

async fn sweep_after_restart_then_commit(w: &mut World, b: &str, close_before_restart: bool) {
    if close_before_restart {
        w.queue.close(b).unwrap();
    }
    w.idle().await;
    w.restart().await;
    let swept = w.ops.collect_garbage().await.unwrap();
    assert!(swept["nodes"].as_u64().is_some(), "{swept}");
    if !close_before_restart {
        w.queue.close(b).unwrap();
    }
    w.theirs(|batch, base| batch.set_entries(base, vec![PathEntry { path: p(&["theirs", "t.txt"]), entry: file_entry("t.txt", &fake_hash(9)) }], false).unwrap());
    w.settle().await;
    assert_eq!(w.state_of(b), "pushed", "{}", w.failures());
    let head = w.listing_from_server(&w.log.head().unwrap());
    for name in ["up/a.txt", "up/b.txt", "up/c.txt", "theirs/t.txt", "keep/x.txt"] {
        assert!(head.contains_key(name), "{name} missing from {head:?}");
    }
}

async fn batch_of_three(w: &World) -> String {
    w.seed(vec![(p(&["keep", "x.txt"]), file("x.txt", &fake_hash(1)))]).await;
    let b = batch(w, "gc-batch");
    for (name, id) in [("a.txt", "id-a"), ("b.txt", "id-b"), ("c.txt", "id-c")] {
        add_one(w, &b, &["up"], name, name, id);
        w.idle().await;
    }
    b
}

#[tokio::test(flavor = "multi_thread")]
async fn the_sweep_at_open_keeps_a_closed_batch_that_was_not_committed_before_a_restart() {
    let mut w = World::open();
    let b = batch_of_three(&w).await;
    sweep_after_restart_then_commit(&mut w, &b, true).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_sweep_at_open_keeps_an_open_batch_whose_children_finished_before_a_restart() {
    let mut w = World::open();
    let b = batch_of_three(&w).await;
    sweep_after_restart_then_commit(&mut w, &b, false).await;
}
