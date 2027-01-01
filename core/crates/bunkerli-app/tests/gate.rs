//! The gates that cap on-screen work: who goes next when a slot frees, and what a cancelled task
//! does.

use std::sync::{Arc, Mutex};

use bunkerli_app::gate::{Beside, LifoGate, LoadPriority, PlaceFn, RankedGate, RowGate};
use bunkerli_core::vault::Op;
use tokio::sync::oneshot;

fn cancelled() -> Option<Arc<Op>> {
    let op = Arc::new(Op::default());
    op.cancel();
    Some(op)
}

#[test]
fn the_lifo_gate_runs_high_before_low_and_the_newest_first() {
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    rt.block_on(async {
        let gate = Arc::new(LifoGate::new(1));
        let order = Arc::new(Mutex::new(Vec::new()));
        assert_eq!(gate.run(|| async { 1 }, LoadPriority::High, cancelled()).await, None, "cancelled before it asked");

        let (release, held) = oneshot::channel::<()>();
        let first = tokio::spawn({
            let gate = gate.clone();
            async move { gate.run(|| async move { held.await.unwrap() }, LoadPriority::High, None).await }
        });
        tokio::task::yield_now().await;
        let mut waiting = Vec::new();
        for (name, priority, cancel) in [("low", LoadPriority::Low, None), ("high", LoadPriority::High, None), ("newer high", LoadPriority::High, None)] {
            let (gate, order) = (gate.clone(), order.clone());
            waiting.push(tokio::spawn(async move { gate.run(|| async move { order.lock().unwrap().push(name) }, priority, cancel).await }));
            tokio::task::yield_now().await;
        }
        let skipped = Arc::new(Op::default());
        let doomed = tokio::spawn({
            let (gate, skipped) = (gate.clone(), skipped.clone());
            async move { gate.run(|| async { "ran" }, LoadPriority::Low, Some(skipped)).await }
        });
        tokio::task::yield_now().await;
        let abandoned = tokio::spawn({
            let gate = gate.clone();
            async move { gate.run(|| async {}, LoadPriority::High, None).await }
        });
        tokio::task::yield_now().await;
        abandoned.abort();
        let _ = abandoned.await;
        skipped.cancel();

        release.send(()).unwrap();
        assert_eq!(first.await.unwrap(), Some(()));
        for w in waiting {
            assert!(w.await.unwrap().is_some());
        }
        assert_eq!(doomed.await.unwrap(), None, "its token fired while it waited");
        assert_eq!(*order.lock().unwrap(), vec!["newer high", "high", "low"]);
        assert_eq!(gate.run(|| async { 2 }, LoadPriority::Low, None).await, Some(2), "every slot came back");
    });
}

#[test]
fn the_ranked_gate_asks_every_waiting_task_for_its_rank_when_a_slot_frees() {
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    rt.block_on(async {
        let gate = Arc::new(RankedGate::new(1));
        let order = Arc::new(Mutex::new(Vec::new()));
        assert_eq!(gate.run(|| async { 1 }, Arc::new(|| 0.0), cancelled()).await, None);
        let (release, held) = oneshot::channel::<()>();
        let first = tokio::spawn({
            let gate = gate.clone();
            async move { gate.run(|| async move { held.await.unwrap() }, Arc::new(|| 0.0), None).await }
        });
        tokio::task::yield_now().await;
        let mut waiting = Vec::new();
        for (name, rank) in [("far", 5.0), ("near", 1.0)] {
            let (gate, order) = (gate.clone(), order.clone());
            waiting.push(tokio::spawn(async move { gate.run(|| async move { order.lock().unwrap().push(name) }, Arc::new(move || rank), None).await }));
            tokio::task::yield_now().await;
        }
        let skipped = Arc::new(Op::default());
        let doomed = tokio::spawn({
            let (gate, skipped) = (gate.clone(), skipped.clone());
            async move { gate.run(|| async { "ran" }, Arc::new(|| 0.0), Some(skipped)).await }
        });
        tokio::task::yield_now().await;
        skipped.cancel();
        release.send(()).unwrap();
        assert_eq!(first.await.unwrap(), Some(()));
        for w in waiting {
            assert!(w.await.unwrap().is_some());
        }
        assert_eq!(doomed.await.unwrap(), None);
        assert_eq!(*order.lock().unwrap(), vec!["near", "far"]);
    });
}

#[test]
fn the_row_gate_loads_one_row_at_a_time_on_each_side_and_skips_cancelled_rows() {
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    rt.block_on(async {
        let gate = Arc::new(RowGate::new());
        let started = Arc::new(Mutex::new(Vec::new()));
        let at = |below: bool, row: u64| -> PlaceFn { Arc::new(move || Some(Beside { below, row })) };
        let held = |name: &'static str, place: PlaceFn| {
            let (release, wait) = oneshot::channel::<()>();
            let (gate, started) = (gate.clone(), started.clone());
            let task = tokio::spawn(async move {
                gate.run(
                    || async move {
                        started.lock().unwrap().push(name);
                        wait.await.unwrap();
                    },
                    place,
                    None,
                )
                .await
            });
            (release, task)
        };
        let quick = |name: &'static str, place: PlaceFn, cancel: Option<Arc<Op>>| {
            let (gate, started) = (gate.clone(), started.clone());
            tokio::spawn(async move { gate.run(|| async move { started.lock().unwrap().push(name) }, place, cancel).await })
        };
        let (release_a, first) = held("below 0 a", at(true, 0));
        let (release_b, second) = held("below 0 b", at(true, 0));
        let next = quick("below 1", at(true, 1), None);
        let dropped = Arc::new(Op::default());
        let doomed = quick("below 1 cancelled", at(true, 1), Some(dropped.clone()));
        let after = quick("below 2", at(true, 2), None);
        let above = quick("above 0", at(false, 0), None);
        let on_screen = quick("on screen", Arc::new(|| None), None);
        for _ in 0..4 {
            tokio::task::yield_now().await;
        }
        assert_eq!(*started.lock().unwrap(), vec!["below 0 a", "below 0 b", "above 0", "on screen"], "the nearest row on each side and the viewport go at once");
        dropped.cancel();
        assert_eq!(doomed.await.unwrap(), None, "cancelled while it waited");
        release_a.send(()).unwrap();
        first.await.unwrap();
        tokio::task::yield_now().await;
        assert!(!started.lock().unwrap().contains(&"below 1"), "the next row waits for the whole row before it");
        release_b.send(()).unwrap();
        second.await.unwrap();
        assert!(next.await.unwrap().is_some());
        assert!(after.await.unwrap().is_some());
        assert!(above.await.unwrap().is_some() && on_screen.await.unwrap().is_some());
        let started = started.lock().unwrap();
        assert_eq!(&started[4..], ["below 1", "below 2"]);
    });
}
