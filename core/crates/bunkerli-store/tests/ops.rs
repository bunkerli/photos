//! Ported from the Flutter `keep/test/store/ops_test.dart` and `ops_dag_test.dart`: the scheduler's
//! behaviour, over a fake engine.

mod ops_support;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use ops_support::*;
use bunkerli_store::ops::*;
use serde_json::json;

fn config() -> OpsConfig {
    OpsConfig {
        staging_dir: Some("/tmp/staging".into()),
        preview_dir: Some("/tmp/previews".into()),
        device_id: "dev-a".into(),
        ..Default::default()
    }
}

fn limits(cpu: usize, disk: usize, network: usize, host: usize) -> Limits {
    Limits { cpu, disk, network, host, none: 64 }
}

fn checkvar(name: &str, expect: &str, then: Option<&str>) -> serde_json::Value {
    json!({"type": "checkvar", "name": name, "expect": expect, "then": then})
}

fn flaky(tag: &str, times: u32, how: &str) -> serde_json::Value {
    json!({"type": "flaky", "tag": tag, "times": times, "how": how})
}

#[tokio::test(flavor = "multi_thread")]
async fn variables_flow_between_steps_and_a_parent_finishes_after_its_children_and_close() {
    let w = Rig::open(config());
    let mut parent_op = op("batch", vec![checkvar("seed", "s", None)]);
    parent_op.open_for_children = true;
    parent_op.vars.insert("seed".into(), "s".into());
    let parent = w.queue.start(&parent_op, None).unwrap();
    let steps = || vec![json!({"type": "setvar", "name": "x", "value": "hello"}), checkvar("x", "hello", Some("y")), checkvar("y", "seen", None)];
    let children: Vec<String> = (0..3).map(|_| w.queue.start(&op("child", steps()), Some(&parent)).unwrap()).collect();
    w.idle().await;
    assert!(children.iter().all(|c| w.finished(c)));
    assert_eq!(w.state_of(&parent), "open", "not closed yet");
    w.queue.close(&parent).unwrap();
    w.idle().await;
    assert!(w.finished(&parent));
    assert_eq!(w.vars(&children[0]).get("y").map(String::as_str), Some("seen"));
    assert!(w.queue.start(&op("late", vec![]), Some(&parent)).is_err());
    assert!(w.queue.list().unwrap().iter().all(|o| o.steps_done == o.steps_total));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_crash_at_any_point_of_any_step_still_ends_with_every_effect_applied_once() {
    for step_no in 0..6i64 {
        for point in [CrashPoint::BeforeRun, CrashPoint::AfterRun, CrashPoint::AfterCommit] {
            let fired = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let f = fired.clone();
            let hook: Arc<dyn Fn(&str, i64, CrashPoint) -> bool + Send + Sync> =
                Arc::new(move |_, s, p| s == step_no && p == point && !f.swap(true, Ordering::SeqCst));
            let mut w = Rig::open_with(config(), Some(hook));
            let id = w.queue.start(&op("six", (0..6).map(|i| json!({"type": "both", "tag": format!("t{i}"), "n": i})).collect()), None).unwrap();
            w.idle().await;
            assert!(w.ops.is_dead(), "step {step_no} {point:?}");
            w.restart();
            w.idle().await;
            assert!(w.finished(&id), "step {step_no} {point:?}");
            for i in 0..6 {
                let runs = w.world.runs(&format!("t{i}"));
                let expected = match point {
                    CrashPoint::AfterRun if i == step_no => 2..=2,
                    // The commit wakes the scheduler, so the next step may have begun before the crash.
                    CrashPoint::AfterCommit if i == step_no + 1 => 1..=2,
                    _ => 1..=1,
                };
                assert!(expected.contains(&runs), "step {i} ran {runs} times after a crash at {point:?} of step {step_no}");
            }
            let edits = w.store.read(|db| w.head().edits_of(db, &id)).unwrap();
            assert_eq!(edits.len(), 6, "each step's edit is stored once");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn runnable_steps_go_by_priority_then_age() {
    let w = Rig::open(OpsConfig { limits: limits(1, 1, 1, 1), paused: true, ..config() });
    for (tag, priority) in [
        ("bg1", Priority::Background),
        ("up1", Priority::Upload),
        ("ua1", Priority::UserAction),
        ("bg2", Priority::Background),
        ("ua2", Priority::UserAction),
    ] {
        let mut o = op(tag, vec![json!({"type": "log", "tag": tag, "resource": "cpu"})]);
        o.priority = priority;
        o.user_level = false;
        w.queue.start(&o, None).unwrap();
    }
    w.ops.resume();
    w.idle().await;
    assert_eq!(w.world.log(), ["ua1", "ua2", "up1", "bg1", "bg2"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn resource_limits_are_never_exceeded_and_are_reached() {
    let w = Rig::open(OpsConfig { limits: limits(3, 1, 2, 1), ..config() });
    for (prefix, resource, count, expected) in [("n", "network", 10, 2), ("c", "cpu", 12, 3)] {
        w.world.max_running.store(0, Ordering::SeqCst);
        for i in 0..count {
            let mut o = op(prefix, vec![log_on(&format!("{prefix}{i}"), resource, 30)]);
            o.priority = Priority::Upload;
            o.user_level = false;
            w.queue.start(&o, None).unwrap();
        }
        w.idle().await;
        assert_eq!(w.world.max_running.load(Ordering::SeqCst), expected, "{resource}");
    }
}

#[test]
fn backoff_doubles_from_the_base_and_stops_at_the_cap() {
    let (base, cap) = (Duration::from_secs(5), Duration::from_secs(300));
    let secs: Vec<u64> = (1..=9).map(|n| backoff_delay(base, cap, n, 0.0).as_secs()).collect();
    assert_eq!(secs, [5, 10, 20, 40, 80, 160, 300, 300, 300]);
    let jittered = backoff_delay(base, cap, 3, 1.0);
    assert_eq!(jittered, Duration::from_secs(24));
    assert_eq!(backoff_delay(base, cap, 3, 5.0), jittered);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failing_request_is_retried_after_growing_delays() {
    let w = Rig::open(OpsConfig { backoff_base: Duration::from_millis(20), backoff_max: Duration::from_millis(80), ..config() });
    let id = w.queue.start(&op("http", vec![flaky("h", 5, "http")]), None).unwrap();
    for _ in 0..12 {
        if w.finished(&id) {
            break;
        }
        w.idle().await;
        w.advance_to_next_retry();
    }
    assert!(w.finished(&id));
    let times = w.world.stamps();
    assert_eq!(times.len(), 6);
    let gaps: Vec<i64> = times.windows(2).map(|p| p[1] - p[0]).collect();
    assert_eq!(gaps, [20, 40, 80, 80, 80]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_network_error_goes_offline_and_waits_to_be_told_it_is_back() {
    let w = Rig::open(OpsConfig { backoff_base: Duration::from_secs(3600), backoff_max: Duration::from_secs(3600), ..config() });
    let mut o = op("net", vec![flaky("net", 2, "network")]);
    o.priority = Priority::Upload;
    o.user_level = false;
    let id = w.queue.start(&o, None).unwrap();
    w.idle().await;
    assert!(!w.ops.flags().online);
    w.idle().await;
    assert_eq!(w.world.stamps().len(), 1, "an hour of backoff means no second try by itself");
    w.ops.set_conditions(Some(true), None, None).unwrap();
    w.idle().await;
    assert_eq!(w.world.stamps().len(), 2);
    assert!(!w.ops.flags().online, "offline again");
    w.ops.set_conditions(Some(true), None, None).unwrap();
    w.idle().await;
    assert!(w.finished(&id));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_vault_parks_the_step_until_the_host_says_there_is_room() {
    let w = Rig::open(OpsConfig { backoff_base: Duration::from_millis(1), backoff_max: Duration::from_millis(1), ..config() });
    let id = w.queue.start(&op("full", vec![flaky("full", 1, "full")]), None).unwrap();
    w.idle().await;
    assert!(w.ops.flags().storage_full);
    assert_eq!(w.step_state(&id, 0), "waiting");
    w.idle().await;
    assert_eq!(w.world.stamps().len(), 1, "no retry on a timer while full");
    w.ops.set_storage_full(false).unwrap();
    w.idle().await;
    assert!(w.finished(&id));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_step_waiting_on_a_condition_runs_when_it_becomes_true() {
    let w = Rig::open(config());
    let id = w.queue.start(&op("w", vec![json!({"type": "wait_charging"}), log("after")]), None).unwrap();
    w.idle().await;
    assert_eq!(w.step_state(&id, 0), "waiting");
    w.idle().await;
    assert!(w.world.log().is_empty());
    w.ops.set_conditions(None, None, Some(true)).unwrap();
    w.idle().await;
    assert!(w.finished(&id));
    assert_eq!(w.world.log(), ["after"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_child_of_a_user_level_operation_is_reported_and_can_be_retried() {
    let w = Rig::open(config());
    let mut batch = op("batch", vec![log("batch")]);
    batch.open_for_children = true;
    let parent = w.queue.start(&batch, None).unwrap();
    let mut file = op("file", vec![flaky("c", 1, "fail")]);
    file.user_level = false;
    let child = w.queue.start(&file, Some(&parent)).unwrap();
    w.idle().await;
    assert_eq!(w.state_of(&child), "failed");
    let summary = w.ops.summary().unwrap();
    assert_eq!(summary.failed, 1);
    assert_eq!(summary.failed_operations, [FailedOperation { id: child.clone(), kind: "file".into(), error: Some("broken".into()) }]);
    w.queue.retry(&child).unwrap();
    w.idle().await;
    assert!(w.finished(&child));
    assert_eq!(w.ops.summary().unwrap().failed, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_step_ready_to_start_keeps_the_phase_working_while_others_wait() {
    let w = Rig::open(config());
    let waiter = w.queue.start(&op("later", vec![json!({"type": "wait_charging"})]), None).unwrap();
    let next = w.queue.start(&op("next", vec![log("n")]), None).unwrap();
    w.idle().await;
    assert!(w.finished(&next));
    assert_eq!(w.step_state(&waiter, 0), "waiting");
    assert_eq!(w.ops.summary().unwrap().phase, "waiting");
    let now = w.now();
    let phases = w
        .store
        .write(|tx| {
            tx.execute("UPDATE operations SET state = 'open' WHERE id = ?1", [&next])?;
            tx.execute("UPDATE steps SET state = 'pending', not_before = NULL WHERE op = ?1", [&next])?;
            let ready = db::summary(tx, now)?.phase;
            tx.execute("UPDATE steps SET not_before = ?1 WHERE op = ?2", rusqlite::params![now + 60_000, next])?;
            let delayed = db::summary(tx, now)?.phase;
            Ok((ready, delayed))
        })
        .unwrap();
    assert_eq!(phases, ("working".to_string(), "waiting".to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn changes_waiting_on_a_child_of_a_failed_operation_are_not_counted_as_on_their_way() {
    let w = Rig::open(config());
    let mut batch = op("batch", vec![log("b")]);
    batch.open_for_children = true;
    let batch = w.queue.start(&batch, None).unwrap();
    let mut file = op("file", vec![log("c")]);
    file.user_level = false;
    let child = w.queue.start(&file, Some(&batch)).unwrap();
    let waiter = w.queue.start(&op("later", vec![json!({"type": "wait_charging"})]), None).unwrap();
    w.idle().await;
    assert!(w.finished(&child));
    assert_eq!(w.queue.sending_count().unwrap(), 1);
    w.store
        .write(|tx| {
            tx.execute(
                "UPDATE steps SET wait = ?1 WHERE op = ?2 AND state = 'waiting'",
                rusqlite::params![format!("{{\"c\":\"operation_pushed\",\"op\":\"{child}\"}}"), waiter],
            )?;
            tx.execute("UPDATE operations SET state = 'failed' WHERE id = ?1", [&batch])?;
            Ok(())
        })
        .unwrap();
    assert_eq!(w.queue.sending_count().unwrap(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_batch_reports_each_of_its_files_as_committed_uploaded_failed_or_pending() {
    let w = Rig::open(config());
    let mut batch = op("batch", vec![log("b")]);
    batch.open_for_children = true;
    let batch = w.queue.start(&batch, None).unwrap();
    let file = |step: serde_json::Value| {
        let mut o = op("add_file", vec![step]);
        o.user_level = false;
        w.queue.start(&o, Some(&batch)).unwrap()
    };
    let done = file(log("done"));
    file(flaky("f", 1, "fail"));
    file(json!({"type": "wait_charging"}));
    w.idle().await;
    let status = || w.queue.batch_file_status(&batch).unwrap();
    let expect = |c: i64, u: i64, f: i64, p: i64| -> std::collections::BTreeMap<String, i64> {
        [("committed", c), ("uploaded", u), ("failed", f), ("pending", p)].into_iter().map(|(k, v)| (k.to_string(), v)).collect()
    };
    assert_eq!(status(), expect(0, 1, 1, 1));
    w.store.write(|tx| Ok(tx.execute("UPDATE operations SET state = 'pushed' WHERE id = ?1", [&done])?)).unwrap();
    assert_eq!(status(), expect(1, 0, 1, 1));
    w.store.write(|tx| Ok(tx.execute("UPDATE operations SET state = 'failed' WHERE id = ?1", [&batch])?)).unwrap();
    assert_eq!(status(), expect(1, 0, 2, 0), "a file that cannot be committed because its batch failed is failed");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_diagnostics_say_what_is_open_waiting_and_failed() {
    let w = Rig::open(config());
    let ok = w.queue.start(&op("first", vec![json!({"type": "wait_charging"})]), None).unwrap();
    w.queue.start(&op("second", vec![json!({"type": "wait_charging"})]), None).unwrap();
    let failed = w.queue.start(&op("third", vec![flaky("f", 1, "fail")]), None).unwrap();
    w.idle().await;
    let d = w.queue.diagnostics().unwrap();
    for key in ["operations", "steps", "waiting", "failed", "batches"] {
        assert!(d.contains_key(key), "{key}");
    }
    let by_state: std::collections::BTreeMap<String, i64> =
        d["operations"].iter().map(|r| (format!("{}/{}", r["kind"].as_str().unwrap(), r["state"].as_str().unwrap()), r["n"].as_i64().unwrap())).collect();
    assert_eq!(by_state, [("first/open", 1), ("second/open", 1), ("third/failed", 1)].map(|(k, v)| (k.to_string(), v)).into());
    assert_eq!(d["failed"].len(), 1);
    assert_eq!(d["failed"][0]["error"], "broken");
    assert_eq!(d["failed"][0]["op"], failed[..8]);
    assert_eq!(d["waiting"][0]["n"], 2, "both {} and the other wait on charging", &ok[..8]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_step_fails_its_operation_until_it_is_retried() {
    let w = Rig::open(config());
    let id = w.queue.start(&op("f", vec![flaky("f", 1, "fail"), log("next")]), None).unwrap();
    w.idle().await;
    assert_eq!(w.state_of(&id), "failed");
    assert_eq!(w.queue.info(&id).unwrap().error.as_deref(), Some("broken"));
    assert!(w.world.log().is_empty());
    w.queue.retry(&id).unwrap();
    w.idle().await;
    assert!(w.finished(&id));
    assert_eq!(w.world.log(), ["next"]);

    let panicked = w.queue.start(&op("p", vec![json!({"type": "panic"})]), None).unwrap();
    let unknown = w.queue.start(&op("bad", vec![json!({"type": "no_such_step"})]), None);
    assert!(unknown.is_err(), "an unknown step is refused when it is started");
    w.idle().await;
    assert_eq!(w.state_of(&panicked), "failed");
    assert!(w.queue.info(&panicked).unwrap().error.unwrap().contains("boom"));
}

#[tokio::test(flavor = "multi_thread")]
async fn host_steps_are_handed_to_the_host_and_continue_when_it_answers() {
    let w = Rig::open(config());
    let mut o = op("thumb", vec![
        json!({"type": "make_thumbnail", "input": {"source": {"$var": "path"}, "size": 256}}),
        checkvar("out", "thumb.jpg", None),
    ]);
    o.priority = Priority::Upload;
    o.vars.insert("path".into(), "/tmp/a.jpg".into());
    let id = w.queue.start(&o, None).unwrap();
    w.idle().await;
    let posted = w.world.posted.lock().unwrap().clone();
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0], (id.clone(), 0, "make_thumbnail".to_string(), json!({"source": "/tmp/a.jpg", "size": 256}), false));
    w.ops.step_done(&id, 0, json!({"out": "thumb.jpg"}).as_object().unwrap()).unwrap();
    w.idle().await;
    assert!(w.finished(&id));
    assert_eq!(w.world.posted.lock().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn host_steps_run_two_at_a_time_and_a_running_one_is_posted_again_after_a_restart() {
    let mut w = Rig::open(config());
    for _ in 0..4 {
        w.queue.start(&op("t", vec![json!({"type": "make_thumbnail", "input": {}})]), None).unwrap();
    }
    w.idle().await;
    assert_eq!(w.world.posted.lock().unwrap().len(), 2, "the limit is two");
    let first = w.world.posted.lock().unwrap()[0].0.clone();
    w.ops.step_done(&first, 0, &Default::default()).unwrap();
    w.idle().await;
    assert_eq!(w.world.posted.lock().unwrap().len(), 3);

    w.world.posted.lock().unwrap().clear();
    w.restart();
    w.idle().await;
    let again: Vec<String> = w.world.posted.lock().unwrap().iter().map(|p| p.0.clone()).collect();
    assert_eq!(again.len(), 2);
    assert!(!again.contains(&first));
    let one = again[0].clone();
    w.ops.step_failed(&one, 0, "no decoder", false).unwrap();
    assert_eq!(w.state_of(&one), "failed");
    assert_eq!(w.queue.info(&one).unwrap().error.as_deref(), Some("no decoder"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_step_the_host_cannot_do_is_left_out_when_it_is_optional() {
    let w = Rig::open(config());
    let id = w.queue.start(&op("thumb", vec![json!({"type": "make_thumbnail", "input": {}, "optional": true}), log("after")]), None).unwrap();
    w.idle().await;
    w.ops.step_failed(&id, 0, "cannot draw this", false).unwrap();
    w.idle().await;
    assert!(w.finished(&id));
    assert_eq!(w.world.log(), ["after"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn parent_progress_replaces_each_child_byte_contribution_and_counts_settled_children() {
    let mut w = Rig::open(config());
    let mut parent = op("parent", vec![]);
    parent.open_for_children = true;
    let parent = w.queue.start(&parent, None).unwrap();
    let first = w.queue.start(&op("first", vec![]), Some(&parent)).unwrap();
    let second = w.queue.start(&op("second", vec![]), Some(&parent)).unwrap();
    // Reported through a step context in real use; the env hook is the same.
    let ctx_progress = |op: &str, done, total| w.ops.report_progress(op, done, total);
    ctx_progress(&parent, 3, 4);
    ctx_progress(&first, 10, 100);
    ctx_progress(&second, 20, 200);
    ctx_progress(&first, 40, 100);
    let progress = w.ops.progress_of(&parent).unwrap();
    assert_eq!((progress.bytes_done, progress.bytes_total), (63, 304));
    assert_eq!((progress.children_done, progress.children_total, progress.children_failed), (2, 2, 0));
    w.restart();
    assert_eq!(w.ops.progress_of(&parent).unwrap().bytes_total, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn summary_and_progress_changes_reach_subscribers_at_once_and_each_one_does() {
    let w = Rig::open(config());
    let heard = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let h = heard.clone();
    let _sub = w.store.subscribe(vec![bunkerli_store::Dep::Summary], move || {
        h.fetch_add(1, Ordering::SeqCst);
    });
    let ids: Vec<String> = (0..20).map(|_| w.queue.start(&op("p", vec![json!({"type": "progress"})]), None).unwrap()).collect();
    w.idle().await;
    assert!(ids.iter().all(|i| w.finished(i)));
    assert!(heard.load(Ordering::SeqCst) >= 40, "starting and finishing each tell the summary on their own: {}", heard.load(Ordering::SeqCst));
    let summary = w.ops.summary().unwrap();
    assert_eq!((summary.open, summary.failed, summary.phase.as_str()), (0, 0, "idle"));
    let end = w.ops.progress_of(&ids[0]).unwrap();
    assert_eq!((end.steps_done, end.steps_total, end.bytes_done, end.bytes_total), (1, 1, 100, 100));
}

#[tokio::test(flavor = "multi_thread")]
async fn only_one_process_can_run_the_steps_and_others_can_still_enqueue() {
    let w = Rig::open(config());
    let second_lock = bunkerli_store::VaultLock::new(w.dir.path()).unwrap().try_acquire("ops").unwrap();
    assert!(second_lock.is_none(), "the ops lock is held by the runner");

    let other = bunkerli_store::Store::open(&w.dir.path().join("store.sqlite3"), Default::default()).unwrap();
    let queue = Queue::new(other, w.head(), w.queue.registry.clone());
    let id = queue.start(&op("from-elsewhere", vec![log("ran")]), None).unwrap();
    w.ops.queue_store_catch_up();
    w.idle().await;
    assert!(w.finished(&id));
    assert_eq!(w.world.log(), ["ran"]);
}

fn probe(name: &str) -> serde_json::Value {
    json!({"type": "probe", "name": name})
}

fn probe_after(name: &str, deps: &[i64]) -> serde_json::Value {
    json!({"type": "probe", "name": name, "deps": deps})
}

async fn until(what: &str, mut condition: impl FnMut() -> bool) {
    for _ in 0..2000 {
        if condition() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    panic!("never: {what}");
}

#[tokio::test(flavor = "multi_thread")]
async fn independent_steps_run_together_and_a_join_waits_for_both() {
    let w = Rig::open(OpsConfig { paused: true, ..config() });
    w.world.gate("left");
    w.world.gate("right");
    let id = w.queue.start(&op("dag", vec![probe_after("left", &[]), probe_after("right", &[]), probe_after("joined", &[0, 1])]), None).unwrap();
    w.ops.resume();
    let ops = w.ops.clone();
    let running = tokio::spawn(async move { ops.run_until_idle().await.unwrap() });
    until("both started", || w.world.started().len() == 2).await;
    w.world.open_gate("left");
    until("left done", || w.vars(&id).get("left").is_some()).await;
    let mut started = w.world.started();
    started.sort();
    assert_eq!(started, ["left", "right"]);
    let remaining: i64 =
        w.store.read(|db| Ok(db.query_row("SELECT remaining FROM steps WHERE op = ?1 AND idx = 2", [&id], |r| r.get(0))?)).unwrap();
    assert_eq!(remaining, 1);
    w.world.open_gate("right");
    running.await.unwrap();
    let mut started = w.world.started();
    assert_eq!(started.pop().as_deref(), Some("joined"));
    started.sort();
    assert_eq!(started, ["left", "right"]);
    assert_eq!(w.state_of(&id), "finished");
}

#[tokio::test(flavor = "multi_thread")]
async fn legacy_null_dependencies_and_corrupt_derived_counters_rebuild_on_restart() {
    let mut w = Rig::open(OpsConfig { paused: true, ..config() });
    let id = w.queue.start(&op("legacy", vec![probe("first"), probe("second")]), None).unwrap();
    w.store
        .write(|tx| {
            tx.execute("DELETE FROM step_deps WHERE op = ?1", [&id])?;
            tx.execute("UPDATE steps SET kind = NULL, lane = NULL, remaining = 99 WHERE op = ?1", [&id])?;
            Ok(())
        })
        .unwrap();
    w.restart();
    let rows: Vec<(Option<String>, i64)> = w
        .store
        .read(|db| {
            let mut stmt = db.prepare("SELECT deps, remaining FROM steps WHERE op = ?1 ORDER BY idx")?;
            Ok(stmt.query_map([&id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?)
        })
        .unwrap();
    assert_eq!(rows, [(None, 0), (None, 1)]);
    w.ops.resume();
    w.idle().await;
    assert_eq!(w.world.started(), ["first", "second"]);
    assert_eq!(w.state_of(&id), "finished");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_later_remove_waits_for_the_same_path_while_unrelated_entries_proceed() {
    let w = Rig::open(OpsConfig { paused: true, ..config() });
    w.world.gate("slow");
    let add = w.queue.start(&op("add", vec![probe("slow"), json!({"type": "entry", "name": "a", "n": 1})]), None).unwrap();
    let remove = w.queue.start(&op("remove", vec![json!({"type": "remove_entry", "name": "a"})]), None).unwrap();
    let unrelated = w.queue.start(&op("add", vec![json!({"type": "entry", "name": "b", "n": 2})]), None).unwrap();
    w.ops.resume();
    let ops = w.ops.clone();
    let running = tokio::spawn(async move { ops.run_until_idle().await.unwrap() });
    until("the unrelated entry finished", || w.state_of(&unrelated) == "finished").await;
    assert_eq!(w.state_of(&remove), "open");
    assert_eq!(w.state_of(&add), "open");
    w.world.open_gate("slow");
    running.await.unwrap();
    assert_eq!(w.state_of(&remove), "finished");
    assert_eq!(w.state_of(&add), "finished");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_core_batch_resumes_atomically_after_a_crash_at_any_point() {
    for point in [CrashPoint::BeforeRun, CrashPoint::AfterRun, CrashPoint::AfterCommit] {
        let target = Arc::new(std::sync::Mutex::new(None::<String>));
        let t = target.clone();
        let hook: Arc<dyn Fn(&str, i64, CrashPoint) -> bool + Send + Sync> =
            Arc::new(move |op, _, reached| t.lock().unwrap().as_deref() == Some(op) && reached == point);
        let mut w = Rig::open_with(OpsConfig { paused: true, ..config() }, Some(hook));
        let ids: Vec<String> = (0..4)
            .map(|i| w.queue.start(&op("entry", vec![json!({"type": "entry", "name": format!("photo{i}"), "n": i})]), None).unwrap())
            .collect();
        *target.lock().unwrap() = Some(ids[1].clone());
        w.ops.resume();
        w.idle().await;
        assert!(w.ops.is_dead(), "{point:?}");
        let states: Vec<String> = w
            .store
            .read(|db| {
                let marks = vec!["?"; ids.len()].join(",");
                let mut stmt = db.prepare(&format!("SELECT DISTINCT state FROM steps WHERE op IN ({marks})"))?;
                Ok(stmt.query_map(rusqlite::params_from_iter(&ids), |r| r.get(0))?.collect::<Result<_, _>>()?)
            })
            .unwrap();
        assert_eq!(states.len(), 1, "{point:?}: the whole batch is in one state: {states:?}");
        let expected = match point {
            CrashPoint::AfterCommit => "done",
            CrashPoint::AfterRun => "running",
            CrashPoint::BeforeRun => "pending",
        };
        assert_eq!(states[0], expected, "{point:?}");
        let local = w.store.read(|db| w.head().local(db)).unwrap();
        assert_eq!(local.is_none(), point != CrashPoint::AfterCommit, "{point:?}");
        *target.lock().unwrap() = None;
        w.restart();
        w.idle().await;
        for id in &ids {
            assert_eq!(w.state_of(id), "finished", "{point:?}");
            let edits = w.store.read(|db| w.head().edits_of(db, id)).unwrap();
            assert_eq!(edits.len(), 1, "{point:?}: each operation's edit is stored once");
        }
        let (unfinished, touches): (i64, i64) = w
            .store
            .read(|db| {
                Ok((
                    db.query_row("SELECT COUNT(*) FROM steps WHERE remaining != 0 OR state != 'done'", [], |r| r.get(0))?,
                    db.query_row("SELECT COUNT(*) FROM step_touches", [], |r| r.get(0))?,
                ))
            })
            .unwrap();
        assert_eq!((unfinished, touches), (0, 0), "{point:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn each_apps_runner_runs_only_the_operations_of_its_own_folder() {
    let rig = Rig::open(config());
    let photos_queue = rig.queue.clone().scoped("Photos");
    let files_queue = rig.queue.clone().scoped("Files");
    let photos = rig.scoped_runner(&photos_queue);
    let files = rig.scoped_runner(&files_queue);
    let mut batch_op = op("batch", vec![log("batch")]);
    batch_op.open_for_children = true;
    let batch = files_queue.start(&batch_op, None).unwrap();
    let child = photos_queue.start(&op("child", vec![log("child")]), Some(&batch)).unwrap();
    let mine = photos_queue.start(&op("photo", vec![log("photo")]), None).unwrap();
    assert_eq!(rig.scope_of(&child).as_deref(), Some("Files"), "a child is its parent's");
    assert_eq!((rig.queue.summary().unwrap().open, photos_queue.summary().unwrap().open), (2, 1), "each app counts its own folder's work");
    photos.run_until_idle().await.unwrap();
    assert!(rig.finished(&mine));
    assert_eq!(rig.world.log(), vec!["photo".to_string()], "the Files work waits for the Files app");
    files_queue.close(&batch).unwrap();
    files.run_until_idle().await.unwrap();
    assert!(rig.finished(&batch) && rig.finished(&child));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_file_upload_is_pointed_at_a_new_copy_and_put_back_to_work() {
    let w = Rig::open(config());
    let mut batch = op("batch", vec![log("batch")]);
    batch.open_for_children = true;
    let parent = w.queue.start(&batch, None).unwrap();
    let mut file = op("file", vec![flaky("upload", 1, "fail"), json!({"type": "stage_file", "source": "/gone/a.jpg"})]);
    file.user_level = false;
    let child = w.queue.start(&file, Some(&parent)).unwrap();
    w.idle().await;
    assert_eq!(w.state_of(&child), "failed");
    let spec = json!({"files": [{"parent_path": ["Photos"], "name": "a.jpg", "source": "/gone/a.jpg"}, {"parent_path": ["Photos"], "name": "b.jpg", "source": "/gone/b.jpg"}]});
    w.store.write(|tx| Ok(tx.execute("UPDATE operations SET kind = 'add_file', spec = ?2 WHERE id = ?1", [&child, &spec.to_string()])?)).unwrap();
    let sources = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<std::collections::HashMap<_, _>>();
    let early = w.queue.repair_upload_sources(&child, &sources(&[("Photos/a.jpg", "/new/a.jpg")])).unwrap_err();
    assert!(early.to_string().contains("wait for the original upload batch"), "{early}");

    w.queue.close(&parent).unwrap();
    w.idle().await;
    w.store.write(|tx| Ok(tx.execute("UPDATE operations SET state = 'pushed' WHERE id = ?1", [&parent])?)).unwrap();
    assert!(w.queue.repair_upload_sources(&child, &sources(&[("Elsewhere/a.jpg", "/new/a.jpg")])).unwrap_err().to_string().contains("no upload sources matched"));
    assert!(w.queue.repair_upload_sources(&parent, &sources(&[])).is_err(), "only a failed file upload");
    assert!(w.queue.repair_upload_sources("missing", &sources(&[])).is_err());
    w.queue.repair_upload_sources(&child, &sources(&[("Photos/a.jpg", "/new/a.jpg")])).unwrap();
    w.idle().await;
    assert!(w.finished(&child));
    assert!(w.world.log().contains(&"staged /new/a.jpg".to_string()), "{:?}", w.world.log());
}

#[tokio::test(flavor = "multi_thread")]
async fn collecting_garbage_keeps_both_heads_commit_and_projection_roots_and_the_open_operations() {
    let w = Rig::open(config());
    let mut open = op("batch", vec![]);
    open.open_for_children = true;
    let open = w.queue.start(&open, None).unwrap();
    let head = w.head();
    w.store
        .write(|tx| {
            head.set_confirmed(tx, Some("confirmed-root"))?;
            head.set_local(tx, Some("local-root"))?;
            tx.execute("INSERT INTO vars (op, name, value) VALUES (?1, 'push_root', 'waiting-root')", [&open])?;
            tx.execute("INSERT INTO projections (name, version, root, head, position) VALUES ('lagging', 1, 'vault', 'local', 'projection-root')", [])?;
            Ok(())
        })
        .unwrap();
    w.ops.collect_garbage().await.unwrap();
    let calls = w.world.engine_calls.lock().unwrap().clone();
    let (_, args) = calls.iter().find(|(m, _)| m == "local_gc").expect("the engine was asked to sweep");
    let mut roots: Vec<&str> = args["keep_roots"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    roots.sort_unstable();
    assert_eq!(roots, ["confirmed-root", "local-root", "projection-root", "waiting-root"]);
    assert_eq!(args["keep_ops"], json!([open]));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_discarded_operation_is_left_out_of_the_scheduler_at_once_and_after_a_restart() {
    let mut w = Rig::open(config());
    let id = w.queue.start(&op("t", vec![json!({"type": "make_thumbnail", "input": {}, "touch": ["a", "b"]})]), None).unwrap();
    w.idle().await;
    assert_eq!(w.world.posted.lock().unwrap().len(), 1);
    let touches = |w: &Rig| w.store.read(|db| Ok(db.query_row("SELECT count(*) FROM step_touches", [], |r| r.get::<_, i64>(0))?)).unwrap();
    assert!(touches(&w) > 0);

    w.ops.discard(&id).await.unwrap();
    assert_eq!(w.state_of(&id), "discarded");
    assert_eq!(w.step_state(&id, 0), "failed");
    assert_eq!(touches(&w), 0, "a discarded step touches nothing");

    w.world.posted.lock().unwrap().clear();
    w.restart();
    w.idle().await;
    assert_eq!(touches(&w), 0, "and is not planned again by the next runner");
    assert_eq!(w.step_state(&id, 0), "failed");
    assert!(w.world.posted.lock().unwrap().is_empty());
}

struct NoProjections;

impl Projections for NoProjections {
    fn prepare<'a>(&'a self, _root: &'a str, _kind: HeadKind, _base: Option<&'a str>, _new: Option<&'a str>) -> BoxFuture<'a, bunkerli_store::Result<Prepared>> {
        Box::pin(async { Ok(None) })
    }

    fn apply(&self, _tx: &mut bunkerli_store::Tx, _prepared: &Prepared) -> bunkerli_store::Result<()> {
        Ok(())
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_suspended_runner_waits_for_its_step_lets_go_of_every_lock_and_takes_the_lead_back_after() {
    let w = Rig::open(config());
    let ops = Ops::open(
        w.queue.clone(),
        Arc::new(FakeDrafter { world: w.world.clone() }),
        bunkerli_store::VaultLock::new(w.dir.path()).unwrap(),
        config(),
        tokio::runtime::Handle::current(),
        Some(Arc::new(Poster(w.world.clone()))),
        Arc::new(NoProjections),
    )
    .unwrap();
    ops.run();
    w.ops.shutdown().await;
    until("took the lead", || ops.is_lead()).await;

    w.world.gate("slow");
    let slow = w.queue.start(&op("slow", vec![probe("slow")]), None).unwrap();
    until("started", || w.world.started() == ["slow"]).await;
    let suspending = {
        let ops = ops.clone();
        tokio::spawn(async move { ops.suspend().await })
    };
    until("suspending", || ops.is_suspended()).await;
    let other = bunkerli_store::VaultLock::new(w.dir.path()).unwrap();
    assert!(ops.is_lead() && other.try_acquire("ops").unwrap().is_none(), "the lead is kept while a step runs");
    w.world.open_gate("slow");
    suspending.await.unwrap();
    assert!(w.finished(&slow));
    assert!(!ops.is_lead());
    let taken = other.try_acquire("ops").unwrap().expect("the lead is free while suspended");
    assert!(other.try_acquire("head").unwrap().is_some() && other.try_acquire("commit").unwrap().is_some());

    let later = w.queue.start(&op("later", vec![log("later")]), None).unwrap();
    ops.unsuspend();
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert!(!ops.is_lead(), "follows while another process has the lead");
    drop(taken);
    until("took the lead back", || ops.is_lead()).await;
    until("ran what was queued meanwhile", || w.finished(&later)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_suspension_stops_an_upload_in_flight_and_lets_go_of_the_lead() {
    let w = Rig::open(config());
    let ops = Ops::open(
        w.queue.clone(),
        Arc::new(FakeDrafter { world: w.world.clone() }),
        bunkerli_store::VaultLock::new(w.dir.path()).unwrap(),
        config(),
        tokio::runtime::Handle::current(),
        Some(Arc::new(Poster(w.world.clone()))),
        Arc::new(NoProjections),
    )
    .unwrap();
    ops.run();
    w.ops.shutdown().await;
    until("took the lead", || ops.is_lead()).await;

    let upload = w.queue.start(&op("upload", vec![json!({"type": "send_blobs", "tag": "blob"})]), None).unwrap();
    until("uploading", || w.world.started() == ["blob"]).await;
    tokio::time::timeout(Duration::from_secs(5), ops.suspend()).await.expect("the upload does not hold the suspension up");
    assert!(!ops.is_lead());
    let other = bunkerli_store::VaultLock::new(w.dir.path()).unwrap();
    assert!(other.try_acquire("ops").unwrap().is_some(), "the lead is free while suspended");
    assert_eq!(w.step_state(&upload, 0), "pending", "the upload runs again later");
}
