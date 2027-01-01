//! Ported from the Flutter `keep/test/store/local_head_test.dart` (the cases that need no engine).

use bunkerli_store::*;
use serde_json::json;

fn rig() -> (tempfile::TempDir, Store, LocalHead) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("store.sqlite3"), OpenOptions::default()).unwrap();
    let head = LocalHead::new("vault");
    store.write(|tx| head.ensure(tx, "vault")).unwrap();
    (dir, store, head)
}

fn p(s: &str) -> Vec<String> {
    if s.is_empty() { vec![] } else { s.split('/').map(String::from).collect() }
}

fn set(head: &LocalHead, tx: &mut Tx, item: &str, path: &str, state: &str, op: &str) {
    head.set_status(tx, item, &p(path), state, op, None).unwrap();
}

fn file_edit(path: &str, hash: &str) -> Edit {
    let obj = |v: serde_json::Value| v.as_object().cloned();
    Edit { root: "vault".into(), target: Target::Path(p(path)), before: None, after: obj(json!({"hash": hash})) }
}

fn draft(base: Option<&str>, op: &str, root: &str, paths: &[&str]) -> PendingDraft {
    PendingDraft {
        base: base.map(String::from),
        op: op.into(),
        step: 0,
        result: DraftResult { root: Some(root.into()), edits: paths.iter().map(|x| file_edit(x, "h")).collect(), ..Default::default() },
    }
}

fn items(head: &LocalHead, store: &Store) -> Vec<String> {
    store.read(|db| Ok(head.statuses_under(db, &[])?.into_iter().map(|s| s.item).collect())).unwrap()
}

#[test]
fn reopening_gives_back_the_local_head_its_edits_and_the_statuses() {
    let (dir, store, head) = rig();
    let paths: Vec<String> = (0..50).map(|i| format!("f{i}")).collect();
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    store.write(|tx| {
        head.record(tx, &draft(None, "op-1", "root-1", &refs))?;
        set(&head, tx, "item-1", "f1", "waiting", "op-1");
        Ok(())
    }).unwrap();
    drop(store);

    let store = Store::open(&dir.path().join("store.sqlite3"), OpenOptions::default()).unwrap();
    store.read(|db| {
        assert_eq!(head.local(db)?.as_deref(), Some("root-1"));
        let edits = head.unpushed_edits(db, None)?;
        assert_eq!(edits.len(), 50);
        assert_eq!(edits[0].edit.op, "op-1");
        assert_eq!(head.statuses_under(db, &[])?.len(), 1);
        assert_eq!(head.statuses_under(db, &p("f1"))?[0].item, "item-1");
        assert!(head.statuses_under(db, &p("f10"))?.is_empty());
        Ok(())
    }).unwrap();
}

#[test]
fn a_draft_is_refused_when_the_local_head_moved_and_nothing_of_it_is_kept() {
    let (_dir, store, head) = rig();
    let first = draft(None, "op-1", "r1", &["a"]);
    let second = draft(None, "op-2", "r2", &["b"]);
    store.write(|tx| head.record(tx, &first)).unwrap();
    let refused = store.write(|tx| head.record(tx, &second));
    assert!(matches!(refused, Err(Error::Busy(_))));
    store.read(|db| {
        assert_eq!(head.local(db)?.as_deref(), Some("r1"));
        let ops: std::collections::BTreeSet<_> = head.unpushed_edits(db, None)?.into_iter().map(|e| e.edit.op).collect();
        assert_eq!(ops, ["op-1".to_string()].into());
        Ok(())
    }).unwrap();
}

#[test]
fn recording_a_draft_tells_the_listings_it_changed_and_the_one_above() {
    let (_dir, store, head) = rig();
    let heard = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let h = heard.clone();
    let _sub = store.subscribe(vec![Dep::Tree { root: "vault".into(), path: p("d") }], move || {
        h.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });
    let _other = store.subscribe(vec![Dep::Tree { root: "vault".into(), path: p("elsewhere") }], || panic!("not this one"));
    store.write(|tx| head.record(tx, &draft(None, "op", "r", &["d/sub/f"]))).unwrap();
    assert_eq!(heard.load(std::sync::atomic::Ordering::SeqCst), 1, "d is the folder above d/sub");
}

fn operation(tx: &Tx, id: &str, state: &str) {
    tx.execute(
        "INSERT INTO operations (id, kind, spec, parent, user_level, priority, state, closed, created_at) VALUES (?1, 'add_file', '{}', NULL, 0, 0, ?2, 1, 0)",
        [id, state],
    ).unwrap();
}

#[test]
fn statuses_nothing_stands_behind_are_removed() {
    let (_dir, store, head) = rig();
    store.write(|tx| {
        operation(tx, "pushed", "pushed");
        operation(tx, "discarded", "discarded");
        operation(tx, "done", "finished");
        for op in ["pushed", "discarded", "done"] {
            set(&head, tx, &format!("s-{op}"), op, "waiting", op);
        }
        head.set_status(tx, "s-gone", &p("gone"), "uploading", "gone", None)?;
        assert_eq!(head.sweep_statuses(tx)?, 4);
        Ok(())
    }).unwrap();
    assert!(items(&head, &store).is_empty());
}

#[test]
fn statuses_with_an_open_unsent_failed_or_conflicted_operation_are_kept() {
    let (_dir, store, head) = rig();
    store.write(|tx| {
        operation(tx, "open", "open");
        operation(tx, "sending", "finished");
        tx.execute("INSERT INTO edits (op, step, root, target, before, after, pushed) VALUES ('sending', 0, 'vault', '{}', NULL, NULL, 0)", [])?;
        operation(tx, "failing", "failed");
        operation(tx, "clash", "pushed");
        set(&head, tx, "s-open", "open", "waiting", "open");
        set(&head, tx, "s-sending", "sending", "waiting", "sending");
        head.set_status(tx, "s-failing", &p("failing"), "failed", "failing", Some("no"))?;
        head.set_status(tx, "s-clash", &p("clash"), "conflicted", "clash", Some("taken"))?;
        assert_eq!(head.sweep_statuses(tx)?, 0);
        Ok(())
    }).unwrap();
    assert_eq!(items(&head, &store).len(), 4);
}

#[test]
fn statuses_are_counted_by_their_state_and_that_of_their_operation() {
    let (_dir, store, head) = rig();
    store.write(|tx| {
        operation(tx, "a", "finished");
        operation(tx, "b", "finished");
        set(&head, tx, "1", "1", "waiting", "a");
        set(&head, tx, "2", "2", "waiting", "b");
        set(&head, tx, "3", "3", "failed", "zzz");
        Ok(())
    }).unwrap();
    assert_eq!(store.read(|db| head.status_census(db)).unwrap(), "waiting/finished: 2, failed/missing: 1");
}

#[test]
fn two_items_swapping_places_end_in_each_others_place() {
    let (_dir, store, head) = rig();
    store.write(|tx| {
        set(&head, tx, "ix", "x", "waiting", "op");
        set(&head, tx, "iy", "y", "failed", "op");
        head.apply_status_changes(tx, &[
            StatusChange::Move { from: p("x"), to: p("y") },
            StatusChange::Move { from: p("y"), to: p("x") },
        ])
    }).unwrap();
    store.read(|db| {
        assert_eq!(head.status_of(db, "ix")?.unwrap().path, p("y"));
        assert_eq!(head.status_of(db, "iy")?.unwrap().path, p("x"));
        Ok(())
    }).unwrap();
}

#[test]
fn a_path_that_is_a_prefix_of_another_name_is_not_moved_with_it() {
    let (_dir, store, head) = rig();
    store.write(|tx| {
        set(&head, tx, "a", "dir/f", "waiting", "op");
        set(&head, tx, "b", "directory/f", "waiting", "op");
        head.apply_status_changes(tx, &[StatusChange::Move { from: p("dir"), to: p("elsewhere") }])
    }).unwrap();
    store.read(|db| {
        assert_eq!(head.status_of(db, "a")?.unwrap().path, p("elsewhere/f"));
        assert_eq!(head.status_of(db, "b")?.unwrap().path, p("directory/f"));
        Ok(())
    }).unwrap();
}

#[test]
fn a_drop_removes_everything_under_the_prefix_and_nothing_beside_it() {
    let (_dir, store, head) = rig();
    store.write(|tx| {
        set(&head, tx, "a", "d/a", "waiting", "op");
        set(&head, tx, "b", "d/sub/b", "waiting", "op");
        set(&head, tx, "c", "d2", "waiting", "op");
        head.apply_status_changes(tx, &[StatusChange::Drop { prefix: p("d") }])
    }).unwrap();
    assert_eq!(items(&head, &store), vec!["c"]);
}

#[test]
fn a_conflict_mark_goes_on_the_item_at_the_path_or_a_new_one_named_for_it() {
    let (_dir, store, head) = rig();
    store.write(|tx| {
        set(&head, tx, "mine", "d/copy.txt", "waiting", "op-1");
        head.apply_status_changes(tx, &[
            StatusChange::Conflicted { path: p("d/copy.txt"), op: "op-1".into(), message: "changed there too".into() },
            StatusChange::Conflicted { path: p("d/other"), op: "op-2".into(), message: "gone".into() },
        ])
    }).unwrap();
    store.read(|db| {
        let mine = head.status_of(db, "mine")?.unwrap();
        assert_eq!((mine.state.as_str(), mine.error.as_deref()), ("conflicted", Some("changed there too")));
        assert_eq!(head.status_of(db, "path:d/other")?.unwrap().path, p("d/other"));
        Ok(())
    }).unwrap();
}

#[test]
fn statuses_of_finished_operations_are_cleared_except_conflicts() {
    let (_dir, store, head) = rig();
    store.write(|tx| {
        set(&head, tx, "a", "a", "waiting", "op-1");
        set(&head, tx, "b", "b", "conflicted", "op-1");
        set(&head, tx, "c", "c", "waiting", "op-2");
        head.clear_statuses_of(tx, &["op-1".to_string()])?;
        Ok(())
    }).unwrap();
    assert_eq!(items(&head, &store), vec!["b", "c"]);
}

#[test]
fn edits_are_marked_pushed_or_discarded_by_operation_and_substitutions_are_read_back() {
    let (_dir, store, head) = rig();
    let placeholder = format!("{}{}", "0".repeat(32), "ab".repeat(16));
    store.write(|tx| {
        head.record(tx, &draft(None, "op-1", "r1", &["a"]))?;
        head.record(tx, &draft(Some("r1"), "op-2", "r2", &["b"]))?;
        let sub = Edit {
            root: "vault".into(),
            target: Target::Substitute(placeholder.clone()),
            before: None,
            after: json!({"hash": "real", "size": 12}).as_object().cloned(),
        };
        head.insert_edits(tx, &[OpEdit { op: "op-2".into(), step: 1, edit: sub }])
    }).unwrap();
    store.read(|db| {
        let subs = head.substitutions(db)?;
        assert_eq!(subs, vec![Substitution { placeholder: placeholder.clone(), hash: "real".into(), size: Some(12) }]);
        let steps: std::collections::BTreeSet<_> =
            head.unpushed_edits(db, Some(&["op-2".to_string()]))?.into_iter().map(|e| e.edit.step).collect();
        assert_eq!(steps, [0, 1].into());
        Ok(())
    }).unwrap();

    store.write(|tx| head.mark_pushed(tx, &["op-1".to_string()])).unwrap();
    store.read(|db| {
        let ops: std::collections::BTreeSet<_> = head.unpushed_edits(db, None)?.into_iter().map(|e| e.edit.op).collect();
        assert_eq!(ops, ["op-2".to_string()].into());
        Ok(())
    }).unwrap();
    store.write(|tx| head.mark_discarded(tx, &["op-2".to_string()])).unwrap();
    store.read(|db| {
        assert!(head.unpushed_edits(db, None)?.is_empty());
        assert_eq!(head.edits_of(db, "op-2")?.len(), 2, "they are kept, marked");
        Ok(())
    }).unwrap();
}

#[test]
fn replacing_the_unpushed_edits_keeps_the_pushed_ones_and_the_order_given() {
    let (_dir, store, head) = rig();
    store.write(|tx| {
        head.record(tx, &draft(None, "op-1", "r1", &["a"]))?;
        head.mark_pushed(tx, &["op-1".to_string()])?;
        head.record(tx, &draft(Some("r1"), "op-2", "r2", &["b", "c"]))
    }).unwrap();
    let names = |db: &rusqlite::Connection| -> Vec<String> {
        head.unpushed_edits(db, None).unwrap().into_iter().map(|e| match e.edit.edit.target {
            Target::Path(p) => p.join("/"),
            _ => unreachable!(),
        }).collect()
    };
    store.read(|db| Ok(assert_eq!(names(db), ["b", "c"]))).unwrap();
    let mut mine: Vec<OpEdit> = store.read(|db| Ok(head.unpushed_edits(db, None)?.into_iter().map(|s| s.edit).collect())).unwrap();
    mine.reverse();
    store.write(|tx| head.replace_unpushed_edits(tx, &mine)).unwrap();
    store.read(|db| {
        assert_eq!(names(db), ["c", "b"]);
        assert_eq!(head.edits_of(db, "op-1")?.len(), 1, "the pushed one is untouched");
        Ok(())
    }).unwrap();
}

#[test]
fn the_json_of_edits_and_status_changes_is_what_the_dart_store_wrote() {
    let target: Target = serde_json::from_value(json!({"t": "record", "v": {"index": ["i"], "key": "k"}})).unwrap();
    assert_eq!(target, Target::Record { index: p("i"), key: "k".into() });
    assert_eq!(serde_json::to_value(Target::Substitute("x".into())).unwrap(), json!({"t": "substitute", "v": "x"}));
    let c: StatusChange = serde_json::from_value(json!({"kind": "conflicted", "path": ["a"], "op": "o", "message": "m"})).unwrap();
    assert!(matches!(c, StatusChange::Conflicted { .. }));
    let d: DraftResult = serde_json::from_value(json!({"root": "r", "edits": [], "substitutions": [], "status_changes": [], "results": [null]})).unwrap();
    assert_eq!(d.results.len(), 1);
}
