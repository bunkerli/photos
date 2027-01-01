//! Caps how many tasks run at once (`lifo_gate.dart`). Built for on-screen work (photo tiles, lazy
//! captions): while the user scrolls, work on screen right now goes ahead of work just off screen,
//! and within a priority the most recently queued task (what the user is looking at now) goes first.
//! A task whose cancel token fires before its turn comes is skipped instead of run.

use std::collections::VecDeque;
use std::future::Future;
use std::sync::{Arc, Mutex};

use bunkerli_core::vault::Op;
use tokio::sync::oneshot;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadPriority {
    High,
    Low,
}

fn cancelled(cancel: &Option<Arc<Op>>) -> bool {
    cancel.as_ref().is_some_and(|c| c.check().is_err())
}

struct LifoState {
    running: usize,
    high: VecDeque<oneshot::Sender<()>>,
    low: VecDeque<oneshot::Sender<()>>,
}

pub struct LifoGate {
    limit: usize,
    state: Mutex<LifoState>,
}

impl LifoGate {
    pub fn new(limit: usize) -> LifoGate {
        LifoGate { limit, state: Mutex::new(LifoState { running: 0, high: VecDeque::new(), low: VecDeque::new() }) }
    }

    pub async fn run<T, F: Future<Output = T>>(&self, task: impl FnOnce() -> F, priority: LoadPriority, cancel: Option<Arc<Op>>) -> Option<T> {
        if cancelled(&cancel) {
            return None;
        }
        let turn = {
            let mut s = self.state.lock().unwrap();
            if s.running >= self.limit {
                let (tx, rx) = oneshot::channel();
                (if priority == LoadPriority::High { &mut s.high } else { &mut s.low }).push_back(tx);
                Some(rx)
            } else {
                s.running += 1;
                None
            }
        };
        if let Some(rx) = turn {
            let _ = rx.await;
        }
        if cancelled(&cancel) {
            self.hand_off();
            return None;
        }
        let out = task().await;
        self.hand_off();
        Some(out)
    }

    fn hand_off(&self) {
        let mut s = self.state.lock().unwrap();
        loop {
            let next = if let Some(t) = s.high.pop_back() { Some(t) } else { s.low.pop_back() };
            match next {
                Some(tx) => {
                    if tx.send(()).is_ok() {
                        return;
                    }
                }
                None => {
                    s.running -= 1;
                    return;
                }
            }
        }
    }
}

struct Waiting {
    rank: Arc<dyn Fn() -> f64 + Send + Sync>,
    cancel: Option<Arc<Op>>,
    turn: Option<oneshot::Sender<bool>>,
}

/// Caps how many tasks run at once like [`LifoGate`], but the next one is chosen when a slot frees,
/// not when it was queued: every waiting task is asked for its rank then, and the lowest goes (the
/// latest queued among equals). For work whose urgency changes while it waits, such as photo tiles
/// the user scrolls past. A waiting task whose cancel token has fired is dropped when its turn would
/// have come.
pub struct RankedGate {
    limit: usize,
    state: Mutex<(usize, Vec<Waiting>)>,
}

impl RankedGate {
    pub fn new(limit: usize) -> RankedGate {
        RankedGate { limit, state: Mutex::new((0, Vec::new())) }
    }

    pub async fn run<T, F: Future<Output = T>>(&self, task: impl FnOnce() -> F, rank: Arc<dyn Fn() -> f64 + Send + Sync>, cancel: Option<Arc<Op>>) -> Option<T> {
        if cancelled(&cancel) {
            return None;
        }
        let turn = {
            let mut s = self.state.lock().unwrap();
            if s.0 >= self.limit {
                let (tx, rx) = oneshot::channel();
                s.1.push(Waiting { rank, cancel: cancel.clone(), turn: Some(tx) });
                Some(rx)
            } else {
                s.0 += 1;
                None
            }
        };
        if let Some(rx) = turn {
            if !rx.await.unwrap_or(false) {
                return None;
            }
        }
        if cancelled(&cancel) {
            self.hand_off();
            return None;
        }
        let out = task().await;
        self.hand_off();
        Some(out)
    }

    fn hand_off(&self) {
        let mut s = self.state.lock().unwrap();
        let mut i = 0;
        while i < s.1.len() {
            if cancelled(&s.1[i].cancel) {
                let mut w = s.1.remove(i);
                if let Some(tx) = w.turn.take() {
                    let _ = tx.send(false);
                }
            } else {
                i += 1;
            }
        }
        let mut next: Option<usize> = None;
        let mut best = f64::INFINITY;
        for (i, w) in s.1.iter().enumerate() {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (w.rank)())).unwrap_or(0.0);
            if r <= best {
                best = r;
                next = Some(i);
            }
        }
        match next {
            None => s.0 -= 1,
            Some(i) => {
                let mut w = s.1.remove(i);
                if let Some(tx) = w.turn.take() {
                    if tx.send(true).is_err() {
                        drop(s);
                        self.hand_off();
                    }
                }
            }
        }
    }
}

/// Which side of the viewport a tile is on, and how many rows from it (0: the row next to it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Beside {
    pub below: bool,
    pub row: u64,
}

/// Where a tile is now, or none while it is in the viewport.
pub type PlaceFn = Arc<dyn Fn() -> Option<Beside> + Send + Sync>;

/// How a tile that is not on screen waits for its fetch.
#[derive(Clone)]
pub enum TileWait {
    /// Ranked against every other waiting tile ([`RankedGate`]), as background traffic: a strip's
    /// or a single thumbnail.
    Ranked(Arc<dyn Fn() -> f64 + Send + Sync>),
    /// One row at a time on each side of the viewport ([`RowGate`]), ahead of background traffic:
    /// a grid's tile.
    Rows(PlaceFn),
}

struct RowEntry {
    id: u64,
    place: PlaceFn,
    cancel: Option<Arc<Op>>,
    turn: Option<oneshot::Sender<()>>,
}

/// Lets the tiles beside the viewport load one row at a time on each side: a tile goes once no
/// tile on its side nearer the viewport is waiting or loading, and a tile in the viewport goes at
/// once. Where each tile is is asked again whenever one is added, finishes or is cancelled, so a
/// scroll re-orders what waits.
#[derive(Default)]
pub struct RowGate {
    state: Mutex<(u64, Vec<RowEntry>)>,
}

struct Leave<'a> {
    gate: &'a RowGate,
    id: u64,
}

impl Drop for Leave<'_> {
    fn drop(&mut self) {
        self.gate.state.lock().unwrap().1.retain(|e| e.id != self.id);
        self.gate.admit();
    }
}

impl RowGate {
    pub fn new() -> RowGate {
        RowGate::default()
    }

    pub async fn run<T, F: Future<Output = T>>(&self, task: impl FnOnce() -> F, place: PlaceFn, cancel: Option<Arc<Op>>) -> Option<T> {
        if cancelled(&cancel) {
            return None;
        }
        let (tx, rx) = oneshot::channel();
        let id = {
            let mut s = self.state.lock().unwrap();
            s.0 += 1;
            let id = s.0;
            s.1.push(RowEntry { id, place, cancel: cancel.clone(), turn: Some(tx) });
            id
        };
        let _leave = Leave { gate: self, id };
        self.admit();
        let turned = match &cancel {
            Some(op) => bunkerli_core::vault::cancellable(op, async move { rx.await.map_err(|_| bunkerli_core::Error::Cancelled) }).await.is_ok(),
            None => rx.await.is_ok(),
        };
        if !turned || cancelled(&cancel) {
            return None;
        }
        Some(task().await)
    }

    fn admit(&self) {
        let mut s = self.state.lock().unwrap();
        let mut nearest = [u64::MAX; 2];
        let places: Vec<Option<Option<Beside>>> = s
            .1
            .iter()
            .map(|e| {
                if e.turn.is_some() && cancelled(&e.cancel) {
                    return None;
                }
                let place = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (e.place)())).unwrap_or(None);
                if let Some(b) = place {
                    let side = &mut nearest[b.below as usize];
                    *side = (*side).min(b.row);
                }
                Some(place)
            })
            .collect();
        for (e, place) in s.1.iter_mut().zip(places) {
            let Some(place) = place else { continue };
            let go = match place {
                None => true,
                Some(b) => b.row <= nearest[b.below as usize],
            };
            if go {
                if let Some(tx) = e.turn.take() {
                    let _ = tx.send(());
                }
            }
        }
    }
}
