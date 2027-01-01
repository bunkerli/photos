//! Runs work over a list with a number of workers that can change while it runs
//! (`worker_pool.dart`): the number (limited by the power policy) is read whenever a worker frees
//! up, and `resize` starts more straight away; with fewer, the extra ones stop once the item they
//! are on is done.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::jobs::BoxFuture;
use crate::jobs::gate::PowerPolicy;

pub struct WorkerPool {
    workers: AtomicUsize,
    top_up: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

struct Run {
    count: usize,
    next: usize,
    running: usize,
    crash: Option<String>,
}

impl WorkerPool {
    pub fn new(workers: usize) -> Arc<WorkerPool> {
        Arc::new(WorkerPool { workers: AtomicUsize::new(workers), top_up: Mutex::new(None) })
    }

    pub fn workers(&self) -> usize {
        self.workers.load(Ordering::SeqCst)
    }

    pub fn set_workers(&self, workers: usize) {
        self.workers.store(workers, Ordering::SeqCst);
        self.resize();
    }

    /// How many items are worked on at once now: the number asked for, or one while saving energy.
    pub fn limit(&self) -> usize {
        bunkerli_core::power::parallelism(self.workers())
    }

    pub fn resize(&self) {
        let call = self.top_up.lock().unwrap().clone();
        if let Some(call) = call {
            call();
        }
    }

    /// Calls `work` with each index below `count` until they run out or `stopped` says so. An
    /// error that escapes `work` stops the pool and is returned once the running items are done.
    pub async fn run(self: &Arc<Self>, count: usize, work: Arc<dyn Fn(usize) -> BoxFuture<'static, Result<(), String>> + Send + Sync>, stopped: Arc<dyn Fn() -> bool + Send + Sync>) -> Result<(), String> {
        let state = Arc::new(Mutex::new(Run { count, next: 0, running: 0, crash: None }));
        let finished = Arc::new(tokio::sync::Notify::new());
        let this = self.clone();
        let top_up: Arc<dyn Fn() + Send + Sync> = {
            let (state, finished, work, stopped) = (state.clone(), finished.clone(), work.clone(), stopped.clone());
            Arc::new(move || loop {
                let index = {
                    let mut s = state.lock().unwrap();
                    if s.running == 0 && (s.crash.is_some() || s.next >= s.count || stopped()) {
                        finished.notify_one();
                        return;
                    }
                    if s.crash.is_some() || s.running >= this.limit() || s.next >= s.count || stopped() {
                        return;
                    }
                    s.running += 1;
                    s.next += 1;
                    s.next - 1
                };
                let (state, work, finished, again) = (state.clone(), work.clone(), finished.clone(), this.top_up.lock().unwrap().clone());
                let future = work(index);
                bunkerli_core::blobs::runtime().spawn(async move {
                    let result = future.await;
                    {
                        let mut s = state.lock().unwrap();
                        s.running -= 1;
                        if let Err(e) = result {
                            s.crash.get_or_insert(e);
                        }
                    }
                    match again {
                        Some(again) => again(),
                        None => finished.notify_one(),
                    }
                });
            })
        };
        *self.top_up.lock().unwrap() = Some(top_up.clone());
        let listening = PowerPolicy::instance().listen({
            let top_up = top_up.clone();
            Arc::new(move || top_up())
        });
        top_up();
        loop {
            {
                let s = state.lock().unwrap();
                if s.running == 0 && (s.crash.is_some() || s.next >= s.count || stopped()) {
                    break;
                }
            }
            tokio::time::timeout(std::time::Duration::from_millis(200), finished.notified()).await.ok();
        }
        drop(listening);
        *self.top_up.lock().unwrap() = None;
        let crash = state.lock().unwrap().crash.take();
        crash.map_or(Ok(()), Err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[tokio::test]
    async fn items_run_a_few_at_a_time_and_the_number_can_change() {
        let pool = WorkerPool::new(3);
        let (active, peak, done) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (a, p, d, pool_for_work) = (active.clone(), peak.clone(), done.clone(), pool.clone());
        let work: Arc<dyn Fn(usize) -> BoxFuture<'static, Result<(), String>> + Send + Sync> = Arc::new(move |i| {
            let (a, p, d, pool) = (a.clone(), p.clone(), d.clone(), pool_for_work.clone());
            Box::pin(async move {
                let now = a.fetch_add(1, Ordering::SeqCst) + 1;
                p.fetch_max(now, Ordering::SeqCst);
                if i == 4 {
                    pool.set_workers(1);
                }
                tokio::time::sleep(std::time::Duration::from_millis(15)).await;
                a.fetch_sub(1, Ordering::SeqCst);
                d.fetch_add(1, Ordering::SeqCst);
                Ok(())
            })
        });
        pool.run(12, work, Arc::new(|| false)).await.unwrap();
        assert_eq!((done.load(Ordering::SeqCst), peak.load(Ordering::SeqCst)), (12, 3));
    }

    #[tokio::test]
    async fn an_error_stops_the_pool_and_a_stop_ends_it() {
        let pool = WorkerPool::new(2);
        let seen = Arc::new(AtomicUsize::new(0));
        let counted = seen.clone();
        let failing: Arc<dyn Fn(usize) -> BoxFuture<'static, Result<(), String>> + Send + Sync> = Arc::new(move |i| {
            let counted = counted.clone();
            Box::pin(async move {
                counted.fetch_add(1, Ordering::SeqCst);
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                if i == 1 { Err("boom".to_string()) } else { Ok(()) }
            })
        });
        assert_eq!(pool.run(50, failing, Arc::new(|| false)).await, Err("boom".to_string()));
        assert!(seen.load(Ordering::SeqCst) < 50);
        let stopped = Arc::new(AtomicUsize::new(0));
        let counted = stopped.clone();
        let flag = stopped.clone();
        let work: Arc<dyn Fn(usize) -> BoxFuture<'static, Result<(), String>> + Send + Sync> = Arc::new(move |_| {
            let counted = counted.clone();
            Box::pin(async move {
                counted.fetch_add(1, Ordering::SeqCst);
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                Ok(())
            })
        });
        pool.run(50, work, Arc::new(move || flag.load(Ordering::SeqCst) >= 4)).await.unwrap();
        assert!(stopped.load(Ordering::SeqCst) < 50);
    }
}
