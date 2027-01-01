//! Ported from the Flutter app's `ops_kinds_test.dart`: the operation and step kinds, over a real
//! engine, a commit log and a thumbnail "UI". Each test is the Dart test's twin.

mod world;

use std::sync::{Arc, Mutex};

use bunkerli_app::kinds::*;
use bunkerli_core::cbor::Value as Cbor;
use bunkerli_core::tree::photo_index::field;
use bunkerli_store::ops::*;
use bunkerli_store::{PendingDraft, StatusChange};
use serde_json::{Value, json};
use world::*;

fn record_key(time: u64, id: &str) -> String {
    format!("{time:016}/{id}")
}

fn create(key: &str, fields: Value) -> Value {
    let mut record = json!({"key": key});
    if let Value::Object(f) = fields {
        record.as_object_mut().unwrap().extend(f);
    }
    json!({"op": "create", "record": record})
}

fn upload(parent: &[&str], name: &str, src: &str, id: &str, seed: bool) -> UploadFile {
    UploadFile {
        parent_path: p(parent),
        name: name.into(),
        source: src.into(),
        item_id: Some(id.into()),
        size: 0,
        modified: Some(1000),
        created: Some(500),
        seed_preview: seed,
        consume_source: false,
    }
}

fn thumb(parent: &[&str], name: &str, id: &str, seed: bool) -> ThumbSpec {
    ThumbSpec { parent_path: p(parent), name: name.into(), kind: "image".into(), item_id: Some(id.into()), seed_preview: seed }
}

fn batch(w: &World, id: &str) -> String {
    w.queue.start(&upload_batch(id, None), None).unwrap()
}

fn thumb_of(w: &World, hash: &str) -> Option<String> {
    let engine = w.engine();
    let records = off(|| engine.photo_index_read(hash).unwrap());
    match records[0].fields.get(&field::THUMB) {
        Some(Cbor::Bytes(b)) => Some(hex::encode(b)),
        _ => None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_upload_batch_adds_files_and_folders_and_sends_their_blobs_as_they_appear() {
    let w = World::open();
    let parent = batch(&w, "b1");
    let folder = w.queue.start(&create_folder(vec![FolderSpec { path: p(&["docs", "empty"]), item_id: "f-empty".into() }]), Some(&parent)).unwrap();
    let a = w.queue.start(&add_file(vec![upload(&["docs"], "a.txt", &w.source("a", "alpha"), "id-a", false)], None, None, vec![]).unwrap(), Some(&parent)).unwrap();
    let big = "beta".repeat(500_000);
    let b = w.queue.start(&add_file(vec![upload(&["docs", "deep"], "b.bin", &w.source("b", &big), "id-b", false)], None, None, vec![]).unwrap(), Some(&parent)).unwrap();
    w.settle().await;
    for id in [&folder, &a, &b] {
        assert_eq!(w.state_of(id), "finished", "{}", w.failures());
    }
    assert_eq!(w.state_of(&parent), "open", "not closed: it keeps taking children");
    assert!(!w.mem.is_empty());
    let files = w.listing(None);
    assert_eq!(files["docs/empty"].0, "dir");
    let ea = w.entry(&["docs", "a.txt"]).unwrap();
    assert!(!is_placeholder(ea["hash"].as_str().unwrap()));
    assert_eq!((ea["id"].as_str(), ea["modified"].as_i64(), ea["created"].as_i64(), ea["size"].as_i64()), (Some("id-a"), Some(1000), Some(500), Some(5)));
    assert_eq!(w.read_back(ea["hash"].as_str().unwrap()), "alpha");
    assert_eq!(w.read_back(&files["docs/deep/b.bin"].1), big);
    let statuses = w.statuses_under(&[]);
    assert!(statuses.iter().all(|s| s.state == "uploading" || s.state == "waiting"));
    assert_eq!(statuses.len(), 3, "the two files and the new folder");
    let staging = w.dir.path().join("staging");
    let leftover = walk_files(&staging);
    assert_eq!(leftover, 0, "staged copies are removed once encrypted");

    w.queue.close(&parent).unwrap();
    w.settle().await;
    assert_eq!(w.state_of(&parent), "pushed");
    assert_eq!(w.log.len(), 1);
    assert!(w.unpushed().is_empty());
    assert_eq!(w.confirmed(), w.log.head());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_added_to_an_open_batch_after_its_upload_went_quiet_is_still_sent() {
    let w = World::open();
    let parent = batch(&w, "b1");
    let a = w.queue.start(&add_file(vec![upload(&["docs"], "a.txt", &w.source("a", "alpha"), "id-a", false)], None, None, vec![]).unwrap(), Some(&parent)).unwrap();
    w.settle().await;
    assert_eq!(w.state_of(&a), "finished", "{}", w.failures());
    let b = w.queue.start(&add_file(vec![upload(&["docs"], "b.txt", &w.source("b", "beta"), "id-b", false)], None, None, vec![]).unwrap(), Some(&parent)).unwrap();
    w.settle().await;
    assert_eq!(w.state_of(&b), "finished", "{}", w.failures());
    assert_eq!(w.read_back(w.entry(&["docs", "b.txt"]).unwrap()["hash"].as_str().unwrap()), "beta");
    w.queue.close(&parent).unwrap();
    w.settle().await;
    assert_eq!(w.state_of(&parent), "pushed", "{}", w.failures());
}

fn walk_files(dir: &std::path::Path) -> usize {
    let Ok(read) = std::fs::read_dir(dir) else { return 0 };
    read.flatten().map(|e| if e.path().is_dir() { walk_files(&e.path()) } else { 1 }).sum()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_photo_bundle_lands_whole_with_its_thumbnail_and_record() {
    let w = World::open();
    let parent = batch(&w, "b1");
    let key = record_key(1000, "photo-1");
    let id = w
        .queue
        .start(
            &add_file(
                vec![
                    upload(&["Photos"], "IMG_1.jpg", &w.source("IMG_1.jpg", "pixels"), "photo-1", true),
                    upload(&["Photos", ".live"], "photo-1.mov", &w.source("clip.mov", "motion"), "live-1", false),
                ],
                Some(thumb(&["Photos", ".thumbs"], "photo-1.thumb", "thumb-1", true)),
                Some(RecordEdits { index_path: p(&["Photos", ".photos.v1"]), ops: vec![create(&key, json!({"thumb": {"path": ["Photos", ".thumbs", "photo-1.thumb"]}}))] }),
                vec![],
            )
            .unwrap(),
            Some(&parent),
        )
        .unwrap();
    w.settle().await;
    assert_eq!(w.state_of(&id), "finished", "{}", w.failures());
    assert_eq!(w.posted.lock().unwrap().len(), 1);
    let t = w.entry(&["Photos", ".thumbs", "photo-1.thumb"]).unwrap();
    let t_hash = t["hash"].as_str().unwrap();
    assert!(!is_placeholder(t_hash));
    assert_eq!(w.read_back(t_hash), "thumb of pixels");
    assert_eq!(w.read_back(w.entry(&["Photos", ".live", "photo-1.mov"]).unwrap()["hash"].as_str().unwrap()), "motion");
    let index = w.entry(&["Photos", ".photos.v1"]).unwrap();
    assert_eq!(thumb_of(&w, index["hash"].as_str().unwrap()).as_deref(), Some(t_hash));
    assert!(w.dir.path().join("previews").join(t_hash).join("photo-1.thumb").exists());
    let original = w.entry(&["Photos", "IMG_1.jpg"]).unwrap();
    assert!(w.dir.path().join("previews").join(original["hash"].as_str().unwrap()).join("IMG_1.jpg").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_thumbnail_the_ui_cannot_make_is_left_out_and_the_rest_lands() {
    let w = World::open();
    *w.ui_mode.lock().unwrap() = "refuse";
    let parent = batch(&w, "b1");
    let key = record_key(5, "p");
    let id = w
        .queue
        .start(
            &add_file(
                vec![upload(&["Photos"], "a.jpg", &w.source("a.jpg", "pixels"), "p", false)],
                Some(thumb(&["Photos", ".thumbs"], "p.thumb", "t", false)),
                Some(RecordEdits { index_path: p(&["Photos", ".photos.v1"]), ops: vec![create(&key, json!({"thumb": {"path": ["Photos", ".thumbs", "p.thumb"]}}))] }),
                vec![],
            )
            .unwrap(),
            Some(&parent),
        )
        .unwrap();
    w.settle().await;
    assert_eq!(w.state_of(&id), "finished", "{}", w.failures());
    assert!(w.entry(&["Photos", ".thumbs", "p.thumb"]).is_none());
    assert_eq!(w.read_back(w.entry(&["Photos", "a.jpg"]).unwrap()["hash"].as_str().unwrap()), "pixels");
    let index = w.entry(&["Photos", ".photos.v1"]).unwrap();
    assert_eq!(thumb_of(&w, index["hash"].as_str().unwrap()), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_thumbnail_the_ui_cannot_make_leaves_nothing_of_its_entry_in_the_commit() {
    let w = World::open();
    *w.ui_mode.lock().unwrap() = "refuse";
    let parent = batch(&w, "b1");
    let id = w
        .queue
        .start(&add_file(vec![upload(&[], "a.jpg", &w.source("a.jpg", "pixels"), "p", false)], Some(thumb(&[".thumbs"], "p.jpg", "t", false)), None, vec![]).unwrap(), Some(&parent))
        .unwrap();
    w.settle().await;
    w.queue.close(&parent).unwrap();
    w.settle().await;
    assert_eq!(w.state_of(&id), "pushed");
    assert_eq!(w.state_of(&parent), "pushed");
    let files = w.listing(None);
    assert!(files.keys().all(|k| !k.starts_with(".thumbs/")));
    assert!(files.contains_key("a.jpg"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bundle_with_a_file_that_cannot_be_read_fails_whole_and_writes_no_record() {
    let w = World::open();
    let parent = batch(&w, "b1");
    let good = w.queue.start(&add_file(vec![upload(&["ok"], "fine.txt", &w.source("fine", "fine"), "ok-1", false)], None, None, vec![]).unwrap(), Some(&parent)).unwrap();
    let missing = w.dir.path().join("src/missing").to_string_lossy().into_owned();
    let bad = w
        .queue
        .start(
            &add_file(
                vec![upload(&["bundle"], "one", &w.source("one", "1"), "b-1", false), upload(&["bundle"], "two", &missing, "b-2", false)],
                None,
                Some(RecordEdits { index_path: p(&["bundle", ".photos.v1"]), ops: vec![create(&record_key(1, "b"), json!({}))] }),
                vec![],
            )
            .unwrap(),
            Some(&parent),
        )
        .unwrap();
    w.settle().await;
    assert_eq!(w.state_of(&good), "finished");
    assert_eq!(w.state_of(&bad), "failed");
    w.queue.close(&parent).unwrap();
    w.settle().await;
    assert_eq!(w.state_of(&parent), "pushed", "a failed child does not hold its parent back");
    assert!(w.entry(&["bundle", ".photos.v1"]).is_none(), "no record was written");
    let statuses = w.statuses_under(&["bundle"]);
    assert!(statuses.iter().all(|s| s.state == "failed" && s.error.is_some()));
    // Reading the missing file can fail before either entry is made.
    assert_eq!(statuses.is_empty(), w.entry(&["bundle", "one"]).is_none() && w.entry(&["bundle", "two"]).is_none());

    w.ops.discard(&bad).await.unwrap();
    assert!(w.entry(&["bundle", "one"]).is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bundle_whose_files_were_removed_never_writes_its_record() {
    let w = World::open();
    *w.ui_mode.lock().unwrap() = "silent";
    let parent = batch(&w, "b1");
    let id = w
        .queue
        .start(
            &add_file(
                vec![upload(&["Photos"], "a.jpg", &w.source("a.jpg", "pixels"), "p", false)],
                Some(thumb(&["Photos", ".thumbs"], "p.thumb", "t", false)),
                Some(RecordEdits { index_path: p(&["Photos", ".photos.v1"]), ops: vec![create(&record_key(1, "p"), json!({}))] }),
                vec![],
            )
            .unwrap(),
            Some(&parent),
        )
        .unwrap();
    w.settle().await;
    assert_eq!(w.posted.lock().unwrap().len(), 1);
    let base = w.local();
    let result = w.drafter.draft_apply(base.as_deref(), "manual", &[json!({"kind": "remove", "paths": [["Photos", "a.jpg"]]})], "vault", false).await.unwrap();
    let draft = PendingDraft { base, op: "manual".into(), step: 0, result };
    w.store.write(|tx| w.head.record(tx, &draft)).unwrap();
    *w.ui_mode.lock().unwrap() = "answer";
    w.settle().await;
    assert_eq!(w.state_of(&id), "finished", "{}", w.failures());
    assert!(w.entry(&["Photos", ".photos.v1"]).is_none());
    assert!(w.entry(&["Photos", "a.jpg"]).is_none(), "the removed file did not come back");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pending_upload_can_be_moved_and_its_real_hash_lands_at_the_new_path() {
    let w = World::open();
    *w.ui_mode.lock().unwrap() = "silent";
    let parent = batch(&w, "b1");
    let add = w
        .queue
        .start(
            &add_file(vec![upload(&["in"], "a.txt", &w.source("a", "alpha"), "id-a", false)], Some(thumb(&["in", ".t"], "a.thumb", "id-t", false)), None, vec![]).unwrap(),
            Some(&parent),
        )
        .unwrap();
    w.settle().await;
    assert_eq!(w.posted.lock().unwrap().len(), 1);
    assert!(is_placeholder(w.entry(&["in", "a.txt"]).unwrap()["hash"].as_str().unwrap()));
    let moved = w.queue.start(&rename(p(&["in"]), vec![RenameSpec { from: "a.txt".into(), to: "renamed.txt".into() }]), None).unwrap();
    w.settle().await;
    assert_eq!(w.state_of(&moved), "open", "the rename waits for earlier writes to this path");
    assert_eq!(w.status_of("id-a").unwrap().path, p(&["in", "a.txt"]));

    *w.ui_mode.lock().unwrap() = "answer";
    w.queue.close(&parent).unwrap();
    w.settle().await;
    assert_eq!(w.state_of(&add), "pushed", "{}", w.failures());
    let landed = w.entry(&["in", "renamed.txt"]).unwrap();
    assert_eq!(w.read_back(landed["hash"].as_str().unwrap()), "alpha");
    assert_eq!(landed["id"], "id-a");
    assert!(w.entry(&["in", "a.txt"]).is_none());
    assert_eq!(w.state_of(&parent), "pushed");
    assert_eq!(w.state_of(&moved), "pushed", "{}", w.failures());
    assert_eq!(w.log.len(), 2, "the upload, then the rename that follows it");
    let then = w.listing(w.log.head().as_deref());
    assert!(then.contains_key("in/renamed.txt") && !then.contains_key("in/a.txt"));
}

#[tokio::test(flavor = "multi_thread")]
async fn folders_moves_renames_deletes_restores_and_record_edits_change_the_local_head() {
    let w = World::open();
    w.seed(vec![
        (p(&["a", "one.txt"]), file("one.txt", &fake_hash(1))),
        (p(&["a", "two.txt"]), file("two.txt", &fake_hash(2))),
        (p(&["b", "two.txt"]), file("two.txt", &fake_hash(3))),
    ])
    .await;
    let two = w.entry(&["a", "two.txt"]).unwrap();
    let ids = vec![
        w.queue.start(&create_folder(vec![FolderSpec { path: p(&["c", "d"]), item_id: "folder-d".into() }]), None).unwrap(),
        w.queue.start(&move_items(vec![MoveSpec { source: p(&["a", "one.txt"]), destination: p(&["c"]), name: "one.txt".into() }]), None).unwrap(),
        w.queue.start(&rename(p(&["a"]), vec![RenameSpec { from: "two.txt".into(), to: "2.txt".into() }]), None).unwrap(),
        w.queue.start(&delete(vec![p(&["b", "two.txt"])]), None).unwrap(),
        w.queue.start(&restore(vec![RestoreSpec { parent: p(&["b"]), name: "two.txt".into(), entry: two }]), None).unwrap(),
        w.queue.start(&edit_records(p(&["b", ".photos.v1"]), vec![create(&record_key(1, "x"), json!({"flags": 1}))]), None).unwrap(),
    ];
    w.settle().await;
    for id in &ids {
        assert_eq!(w.state_of(id), "pushed", "{}", w.failures());
    }
    let l = w.listing(None);
    assert_eq!(l["c/d"].0, "dir");
    assert!(l.contains_key("c/one.txt") && !l.contains_key("a/one.txt"));
    assert!(l.contains_key("a/2.txt") && !l.contains_key("a/two.txt"));
    assert_eq!(l["b/two.txt"].1, fake_hash(2), "the deleted file came back in place of the one deleted");
    assert_eq!(l["b/.photos.v1"].0, "index");
    assert_eq!(w.edits_of(&ids[0]).len(), 2, "the folder and the one it sits in");
    assert_eq!(w.log.len(), 1 + ids.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn structural_changes_apply_in_the_order_they_were_made() {
    let w = World::open();
    w.seed(vec![(p(&["a"]), file("a", &fake_hash(1)))]).await;
    w.ops.pause();
    let ids: Vec<String> = (0..30)
        .map(|i| {
            let from = if i == 0 { "a".to_string() } else { format!("n{i}") };
            w.queue.start(&rename(vec![], vec![RenameSpec { from, to: format!("n{}", i + 1) }]), None).unwrap()
        })
        .collect();
    w.ops.resume();
    w.settle().await;
    for id in &ids {
        assert_eq!(w.state_of(id), "pushed", "{}", w.failures());
    }
    assert_eq!(w.listing(None).keys().cloned().collect::<Vec<_>>(), ["n30"]);
    assert_eq!(w.listing(w.log.head().as_deref()).keys().cloned().collect::<Vec<_>>(), ["n30"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn moves_queued_together_land_in_a_few_local_head_moves_in_their_order() {
    let w = World::open();
    let mut seed: Vec<(Vec<String>, Value)> = (0..40).map(|i| (p(&["a", &format!("f{i}")]), file(&format!("f{i}"), &fake_hash(i)))).collect();
    seed.push((p(&["b", "keep"]), file("keep", &fake_hash(100))));
    seed.push((p(&["c", "keep"]), file("keep", &fake_hash(101))));
    w.seed(seed).await;
    let parent = batch(&w, "migration");
    w.ops.pause();
    for i in 0..40 {
        w.queue.start(&move_items(vec![MoveSpec { source: p(&["a", &format!("f{i}")]), destination: p(&["b"]), name: format!("g{i}") }]), Some(&parent)).unwrap();
    }
    w.queue.start(&move_items(vec![MoveSpec { source: p(&["b", "g0"]), destination: p(&["c"]), name: "h0".into() }]), Some(&parent)).unwrap();
    let moved = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = moved.clone();
    let _watch = w.store.subscribe(vec![bunkerli_store::Dep::Head { root: "vault".into() }], move || {
        count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });
    w.ops.resume();
    w.settle().await;
    w.queue.close(&parent).unwrap();
    w.settle().await;
    assert_eq!(w.state_of(&parent), "pushed", "{}", w.failures());
    let l = w.listing(None);
    assert!((1..40).all(|i| l.contains_key(&format!("b/g{i}"))) && !l.keys().any(|k| k.starts_with("a/")));
    assert!(l.contains_key("c/h0") && !l.contains_key("b/g0"), "the second move of a file moved in the same draft");
    assert!(moved.load(std::sync::atomic::Ordering::SeqCst) < 10, "41 moves moved the local head {} times", moved.load(std::sync::atomic::Ordering::SeqCst));
}

#[tokio::test(flavor = "multi_thread")]
async fn moves_still_queued_are_known_by_their_source_until_they_have_run() {
    let w = World::open();
    w.seed(vec![(p(&["a", "f"]), file("f", &fake_hash(1))), (p(&["b", "keep"]), file("keep", &fake_hash(2)))]).await;
    let parent = batch(&w, "migration");
    w.ops.pause();
    w.queue.start(&move_items(vec![MoveSpec { source: p(&["a", "f"]), destination: p(&["b"]), name: "g".into() }]), Some(&parent)).unwrap();
    assert_eq!(queued_move_sources(&w.store).unwrap(), [p(&["a", "f"])].into_iter().collect());
    assert!(w.listing(None).contains_key("a/f"), "the head still has it under its old name");
    w.ops.resume();
    w.settle().await;
    assert!(queued_move_sources(&w.store).unwrap().is_empty());
    assert!(w.listing(None).contains_key("b/g"));
}

fn crash_operation(w: &World) -> NewOperation {
    add_file(
        vec![upload(&["Photos"], "a.jpg", &w.source("a.jpg", "pixels"), "p", false)],
        Some(thumb(&["Photos", ".thumbs"], "p.thumb", "t", false)),
        Some(RecordEdits {
            index_path: p(&["Photos", ".photos.v1"]),
            ops: vec![create(&record_key(1, "p"), json!({"thumb": {"path": ["Photos", ".thumbs", "p.thumb"]}}))],
        }),
        vec![],
    )
    .unwrap()
}

async fn scenario(step: i64, point: CrashPoint) -> (BTreeMapStrings, usize, usize) {
    let target: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let fired = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (t, f) = (target.clone(), fired.clone());
    let hook: Arc<dyn Fn(&str, i64, CrashPoint) -> bool + Send + Sync> = Arc::new(move |op, s, pt| {
        step >= 0 && t.lock().unwrap().as_deref() == Some(op) && s == step && pt == point && !f.swap(true, std::sync::atomic::Ordering::SeqCst)
    });
    let mut w = World::open_with(Some(hook), None);
    w.ops.pause();
    let parent = batch(&w, "b1");
    let add = w.queue.start(&crash_operation(&w), Some(&parent)).unwrap();
    *target.lock().unwrap() = Some(add.clone());
    w.ops.resume();
    for _ in 0..20 {
        if w.ops.is_dead() {
            break;
        }
        w.ops.run_until_idle().await.unwrap();
        if w.answer_ui() == 0 {
            break;
        }
    }
    if step >= 0 {
        assert!(w.ops.is_dead(), "the crash at step {step} {point:?}");
        w.restart().await;
    }
    w.settle().await;
    w.queue.close(&parent).unwrap();
    w.settle().await;
    assert_eq!(w.state_of(&add), "pushed", "{}", w.failures());
    assert_eq!(w.state_of(&parent), "pushed");
    let listing = w.listing(None).into_iter().map(|(k, (t, h))| (k, if t == "dir" { String::new() } else { h })).collect();
    (listing, w.mem.len(), w.edits_of(&add).len())
}

type BTreeMapStrings = std::collections::BTreeMap<String, String>;

#[tokio::test(flavor = "multi_thread")]
async fn a_crash_at_any_point_of_an_add_file_with_a_thumbnail_ends_as_a_clean_run_does() {
    let clean = scenario(-1, CrashPoint::BeforeRun).await;
    assert!(clean.2 >= 6);
    let probe = World::open();
    let op = crash_operation(&probe);
    let external = op.steps.iter().position(|s| s["type"] == "make_thumbnail").unwrap();
    for step in 0..op.steps.len() as i64 {
        for point in [CrashPoint::BeforeRun, CrashPoint::AfterRun, CrashPoint::AfterCommit] {
            if step as usize == external && point != CrashPoint::BeforeRun {
                continue;
            }
            let got = scenario(step, point).await;
            assert_eq!(got.0, clean.0, "listing after a crash at {point:?} of step {step}");
            assert_eq!(got.1, clean.1, "number of blobs after a crash at {point:?} of step {step}");
            assert_eq!(got.2, clean.2, "edits after a crash at {point:?} of step {step}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn set_files_replaces_a_file_keeping_its_id_and_infos_reports_only_the_operations_asked_for() {
    let w = World::open();
    w.seed(vec![(p(&["d", "a.txt"]), file_id("a.txt", &fake_hash(1), "id-a"))]).await;
    let generic = |kind: &str| {
        NewOperation::new(
            kind,
            vec![
                Step::SetFiles { files: vec![SetFile { path: p(&["d", "a.txt"]), entry: file_id("a.txt", &fake_hash(7), "id-a") }] }.to_json(None),
                Step::Push {}.to_json(None),
            ],
        )
    };
    let id = w.queue.start(&generic("restore_version"), None).unwrap();
    let other = w.queue.start(&generic("other"), None).unwrap();
    w.settle().await;
    let now = w.entry(&["d", "a.txt"]).unwrap();
    assert_eq!((now["hash"].as_str(), now["id"].as_str()), (Some(fake_hash(7).as_str()), Some("id-a")));
    let infos = w.queue.infos(&[id.clone(), "missing".into()]).unwrap();
    assert_eq!(infos.len(), 1);
    assert_eq!(infos[0].id, id);
    assert_ne!(infos[0].id, other);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_open_upload_batch_is_found_by_the_id_it_was_made_with_until_it_is_done() {
    let w = World::open();
    let id = batch(&w, "held-1");
    batch(&w, "held-2");
    assert_eq!(w.queue.find_batch("held-1").unwrap().map(|b| b.id), Some(id.clone()));
    assert!(w.queue.find_batch("nothing").unwrap().is_none());
    w.queue.close(&id).unwrap();
    w.settle().await;
    assert!(w.queue.find_batch("held-1").unwrap().is_none());
    assert_eq!(w.queue.last_batch("held-1").unwrap().map(|b| b.id), Some(id), "an import still counts its files once it is committed");
    let _ = StatusChange::Clear { item: String::new() };
}

