use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;
use crate::time::Instant;
use tokio::sync::Notify;

#[cfg(not(target_arch = "wasm32"))]
const STALL_REPORT: Duration = Duration::from_secs(20);
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Priority { Low = 0, Medium = 1, High = 2 }
impl Priority {
    pub fn parse(value: Option<u64>) -> Self {
        match value { Some(2) => Self::High, Some(1) => Self::Medium, _ => Self::Low }
    }
}
#[derive(Clone)]
pub struct Context(Arc<AtomicU8>, Option<Arc<str>>);
impl Context {
    pub fn new(priority: Priority) -> Self { Self(Arc::new(AtomicU8::new(priority as u8)), None) }
    pub(crate) fn with_log_tag(mut self, tag: Option<&str>) -> Self {
        self.1 = tag.map(Arc::from);
        self
    }
    pub(crate) fn log_tag(&self) -> Option<&str> { self.1.as_deref() }
    pub(crate) fn priority(&self) -> Priority { Priority::parse(Some(self.0.load(Ordering::Acquire) as u64)) }
}
fn contexts() -> &'static Mutex<HashMap<String, Weak<AtomicU8>>> {
    static CONTEXTS: OnceLock<Mutex<HashMap<String, Weak<AtomicU8>>>> = OnceLock::new();
    CONTEXTS.get_or_init(Mutex::default)
}
pub fn context(key: Option<&str>, priority: Priority) -> Context {
    let Some(key) = key else { return Context::new(priority) };
    let mut contexts = contexts().lock().unwrap();
    contexts.retain(|_, value| value.strong_count() > 0);
    if let Some(value) = contexts.get(key).and_then(Weak::upgrade) {
        value.fetch_max(priority as u8, Ordering::AcqRel);
        global().changed.notify_waiters();
        return Context(value, None);
    }
    let value = Context::new(priority);
    contexts.insert(key.to_owned(), Arc::downgrade(&value.0));
    value
}
pub fn promote(key: &str, priority: Priority) {
    if let Some(value) = contexts().lock().unwrap().get(key).and_then(Weak::upgrade) {
        value.fetch_max(priority as u8, Ordering::AcqRel);
        global().changed.notify_waiters();
    }
}
pub fn demote(key: &str, priority: Priority) {
    if let Some(value) = contexts().lock().unwrap().get(key).and_then(Weak::upgrade) {
        value.fetch_min(priority as u8, Ordering::AcqRel);
        global().changed.notify_waiters();
    }
}
thread_local! { static CURRENT: RefCell<Option<Context>> = const { RefCell::new(None) }; }
tokio::task_local! { static ASYNC_CURRENT: Context; }
pub fn current() -> Context {
    ASYNC_CURRENT.try_with(Clone::clone).unwrap_or_else(|_| CURRENT.with(|c| c.borrow().clone()).unwrap_or_else(|| Context::new(Priority::Low)))
}
pub struct Scope(Option<Context>);
pub fn enter(context: Context) -> Scope { Scope(CURRENT.with(|c| c.replace(Some(context)))) }
impl Drop for Scope { fn drop(&mut self) { CURRENT.with(|c| c.replace(self.0.take())); } }
pub async fn scope<T>(context: Context, work: impl Future<Output = T>) -> T { ASYNC_CURRENT.scope(context, work).await }

#[derive(Default)]
struct State { next: u64, waiting: Vec<(u64, Context)>, active: Vec<(u64, Context)>, since: HashMap<u64, Instant> }
#[derive(Default)]
pub struct Scheduler { state: Mutex<State>, changed: Notify }
pub fn global() -> &'static Arc<Scheduler> {
    static SCHEDULER: OnceLock<Arc<Scheduler>> = OnceLock::new();
    SCHEDULER.get_or_init(|| Arc::new(Scheduler::default()))
}
struct Waiting { scheduler: Arc<Scheduler>, id: u64 }
impl Drop for Waiting {
    fn drop(&mut self) {
        self.scheduler.state.lock().unwrap().waiting.retain(|(id, _)| *id != self.id);
        self.scheduler.changed.notify_waiters();
    }
}
pub struct Permit { scheduler: Arc<Scheduler>, id: u64, context: Context }
impl Drop for Permit {
    fn drop(&mut self) {
        let mut s = self.scheduler.state.lock().unwrap();
        s.active.retain(|(id, _)| *id != self.id);
        s.since.remove(&self.id);
        drop(s);
        self.scheduler.changed.notify_waiters();
    }
}
impl Scheduler {
    fn snapshot(&self) -> String {
        let s = self.state.lock().unwrap();
        let counts = |items: &[(u64, Context)]| {
            [Priority::High, Priority::Medium, Priority::Low]
                .map(|p| items.iter().filter(|(_, c)| c.priority() == p).count())
        };
        format!("active_high_medium_low={:?} waiting_high_medium_low={:?}", counts(&s.active), counts(&s.waiting))
    }
    fn holders(&self) -> String {
        let s = self.state.lock().unwrap();
        s.active.iter()
            .map(|(id, c)| format!("{id}:{:?}:{}s:{}", c.priority(), s.since.get(id).map_or(0, |t| t.elapsed().as_secs()), c.log_tag().unwrap_or("-")))
            .collect::<Vec<_>>().join(",")
    }
    pub async fn acquire(self: &Arc<Self>, context: Context) -> Permit {
        let id = {
            let mut s = self.state.lock().unwrap();
            s.next += 1;
            let id = s.next;
            s.waiting.push((id, context.clone()));
            id
        };
        let waiting = Waiting { scheduler: self.clone(), id };
        let start = Instant::now();
        let mut blocked = None;
        self.changed.notify_waiters();
        loop {
            let wake = self.changed.notified();
            tokio::pin!(wake);
            wake.as_mut().enable();
            let admitted = {
                let mut s = self.state.lock().unwrap();
                let priority = context.priority();
                let count = |p| s.active.iter().filter(|(_, c)| c.priority() == p).count();
                let foreground = count(Priority::High) > 0 || s.waiting.iter().any(|(_, c)| c.priority() == Priority::High);
                let first = s.waiting.iter().find(|(_, c)| c.priority() == priority).is_some_and(|(first, _)| *first == id);
                let capacity = match priority {
                    Priority::High => count(Priority::High) < 32,
                    Priority::Medium => count(Priority::Medium) < if foreground { 1 } else { 32 },
                    Priority::Low => !foreground && count(Priority::Low) < 2 && !s.waiting.iter().any(|(_, c)| c.priority() == Priority::Medium),
                };
                if first && capacity {
                    s.waiting.retain(|(queued, _)| *queued != id);
                    s.active.push((id, context.clone()));
                    s.since.insert(id, Instant::now());
                    true
                } else { false }
            };
            if admitted {
                if let Some(blocked) = blocked {
                    let line = format!("network scheduler: request={id} stage=admitted priority={:?} queue_ms={} blocked_by=[{blocked}] now=[{}]", context.priority(), start.elapsed().as_millis(), self.snapshot());
                    log::debug!("{line}");
                }
                drop(waiting);
                return Permit { scheduler: self.clone(), id, context };
            }
            if blocked.is_none() {
                let state = self.snapshot();
                log::debug!("network scheduler: request={id} stage=queue_wait priority={:?} {state}", context.priority());
                blocked = Some(state);
            }
            #[cfg(not(target_arch = "wasm32"))]
            if tokio::time::timeout(STALL_REPORT, wake).await.is_err() {
                log::warn!("network scheduler: request={id} priority={:?} waiting {}s for a slot {} holders=[{}]", context.priority(), start.elapsed().as_secs(), self.snapshot(), self.holders());
            }
            #[cfg(target_arch = "wasm32")]
            wake.await;
        }
    }
}
impl Permit {
    pub async fn transfer_turn(&self) {
        let start = Instant::now();
        let mut blocked = None;
        loop {
            let wake = self.scheduler.changed.notified();
            tokio::pin!(wake);
            wake.as_mut().enable();
            let allowed = {
                let s = self.scheduler.state.lock().unwrap();
                let foreground = s.active.iter().chain(&s.waiting).any(|(_, c)| c.priority() == Priority::High);
                match self.context.priority() {
                    Priority::High => true,
                    Priority::Medium => !foreground || s.active.iter().find(|(_, c)| c.priority() == Priority::Medium).is_some_and(|(id, _)| *id == self.id),
                    Priority::Low => !foreground,
                }
            };
            if allowed {
                if let Some(blocked) = blocked {
                    let line = format!("network scheduler: request={} stage=body_resumed priority={:?} pause_ms={} blocked_by=[{blocked}] now=[{}]", self.id, self.context.priority(), start.elapsed().as_millis(), self.scheduler.snapshot());
                    log::debug!("{line}");
                }
                return;
            }
            if blocked.is_none() {
                let state = self.scheduler.snapshot();
                log::debug!("network scheduler: request={} stage=body_paused priority={:?} {state}", self.id, self.context.priority());
                blocked = Some(state);
            }
            #[cfg(not(target_arch = "wasm32"))]
            if tokio::time::timeout(STALL_REPORT, wake).await.is_err() {
                log::warn!("network scheduler: request={} priority={:?} body paused {}s {} holders=[{}]", self.id, self.context.priority(), start.elapsed().as_secs(), self.scheduler.snapshot(), self.scheduler.holders());
            }
            #[cfg(target_arch = "wasm32")]
            wake.await;
        }
    }
}
/// Timings exclude application processing between calls to `chunk`.
#[derive(Clone, Copy, Default)]
pub struct ResponseTiming {
    pub request_id: u64,
    pub queue: Duration,
    pub headers: Duration,
    pub body_pause: Duration,
    pub body_read: Duration,
}
#[cfg(not(target_arch = "wasm32"))]
mod transport {
    use super::*;

    pub struct Response {
        inner: reqwest::Response,
        permit: Arc<Permit>,
        timing: Arc<Mutex<ResponseTiming>>,
        initial_priority: Priority,
    }
    impl std::ops::Deref for Response {
        type Target = reqwest::Response;
        fn deref(&self) -> &Self::Target { &self.inner }
    }
    impl Response {
        pub fn timing(&self) -> Arc<Mutex<ResponseTiming>> { self.timing.clone() }
        pub fn initial_priority(&self) -> Priority { self.initial_priority }
        pub fn priority(&self) -> Priority { self.permit.context.priority() }
        pub async fn chunk(&mut self) -> std::result::Result<Option<Vec<u8>>, reqwest::Error> {
            let start = Instant::now();
            self.permit.transfer_turn().await;
            let pause = start.elapsed();
            let start = Instant::now();
            let result = self.inner.chunk().await;
            let read = start.elapsed();
            let mut timing = self.timing.lock().unwrap();
            timing.body_pause += pause;
            timing.body_read += read;
            result.map(|chunk| chunk.map(|bytes| bytes.to_vec()))
        }
        pub async fn bytes(mut self) -> std::result::Result<Vec<u8>, reqwest::Error> {
            let mut bytes = Vec::new();
            while let Some(chunk) = self.chunk().await? { bytes.extend_from_slice(&chunk); }
            Ok(bytes)
        }
        pub async fn text(self) -> std::result::Result<String, reqwest::Error> {
            Ok(String::from_utf8_lossy(&self.bytes().await?).into_owned())
        }
    }
    #[bunkerli_wire::exempt("executes a builder made by bunkerli_wire::reqwest_builder; only re-frames its body as a stream")]
    pub async fn send(builder: reqwest::RequestBuilder) -> std::result::Result<Response, reqwest::Error> {
        let context = current();
        let initial_priority = context.priority();
        let start = Instant::now();
        let permit = Arc::new(global().acquire(context).await);
        let queue = start.elapsed();
        let (client, request) = builder.build_split();
        let mut request = request?;
        if let Some(bytes) = request.body().and_then(reqwest::Body::as_bytes) {
            let bytes = bytes.to_vec();
            request.headers_mut().insert(reqwest::header::CONTENT_LENGTH, bytes.len().into());
            let stream = futures_util::stream::unfold((bytes, 0, permit.clone()), |(bytes, offset, permit)| async move {
                if offset == bytes.len() { return None; }
                permit.transfer_turn().await;
                let end = (offset + 64 * 1024).min(bytes.len());
                let chunk = bytes[offset..end].to_vec();
                Some((Ok::<_, std::io::Error>(chunk), (bytes, end, permit)))
            });
            *request.body_mut() = Some(reqwest::Body::wrap_stream(stream));
        }
        log::debug!("network scheduler: request={} stage=send priority={:?} method={} path={}", permit.id, permit.context.priority(), request.method(), request.url().path());
        let start = Instant::now();
        let inner = client.execute(request).await?;
        let timing = Arc::new(Mutex::new(ResponseTiming {
            request_id: permit.id, queue, headers: start.elapsed(), ..ResponseTiming::default()
        }));
        Ok(Response { inner, permit, timing, initial_priority })
    }

    struct Lease { op: crate::vault::Op, permit: Mutex<Option<Arc<Permit>>> }
    fn leases() -> &'static Mutex<HashMap<String, Arc<Lease>>> {
        static LEASES: OnceLock<Mutex<HashMap<String, Arc<Lease>>>> = OnceLock::new();
        LEASES.get_or_init(Mutex::default)
    }
    pub async fn bridge(method: &str, args: serde_json::Value) -> crate::Result<serde_json::Value> {
        let id = args["id"].as_str().ok_or_else(|| crate::Error::Format("missing network lease id".into()))?;
        match method {
            "network_acquire" => {
                let lease = Arc::new(Lease { op: crate::vault::Op::default(), permit: Mutex::new(None) });
                let lease = leases().lock().unwrap().entry(id.to_owned()).or_insert(lease).clone();
                if let Err(error) = lease.op.check() { leases().lock().unwrap().remove(id); return Err(error); }
                let context = Context::new(Priority::parse(args["priority"].as_u64()));
                let result = crate::vault::cancellable(&lease.op, async { Ok(global().acquire(context).await) }).await;
                match result {
                    Ok(permit) => {
                        *lease.permit.lock().unwrap() = Some(Arc::new(permit));
                        lease.op.check()?;
                    }
                    Err(error) => { leases().lock().unwrap().remove(id); return Err(error); }
                }
            }
            "network_turn" => {
                let lease = leases().lock().unwrap().get(id).cloned().ok_or(crate::Error::Cancelled)?;
                let permit = lease.permit.lock().unwrap().clone().ok_or(crate::Error::Cancelled)?;
                crate::vault::cancellable(&lease.op, async { permit.transfer_turn().await; Ok(()) }).await?;
            }
            "network_release" => {
                let mut leases = leases().lock().unwrap();
                if let Some(lease) = leases.remove(id) { lease.op.cancel(); }
                else {
                    let lease = Arc::new(Lease { op: crate::vault::Op::default(), permit: Mutex::new(None) });
                    lease.op.cancel();
                    leases.insert(id.to_owned(), lease);
                }
            }
            "network_promote" => { promote(id, Priority::parse(args["priority"].as_u64())); }
            "network_demote" => { demote(id, Priority::parse(args["priority"].as_u64())); }
            _ => return Err(crate::Error::Format("unknown network method".into())),
        }
        Ok(serde_json::json!({}))
    }


}

#[cfg(not(target_arch = "wasm32"))]
pub use transport::*;

#[cfg(target_arch = "wasm32")]
pub async fn bridge(_method: &str, _args: serde_json::Value) -> crate::Result<serde_json::Value> {
    Ok(serde_json::json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::task::Poll;
    fn pending<T>(future: std::pin::Pin<&mut impl Future<Output = T>>) {
        assert!(matches!(future.poll(&mut std::task::Context::from_waker(std::task::Waker::noop())), Poll::Pending));
    }
    #[test]
    fn foreground_starts_at_full_background_capacity_and_background_yields() {
        crate::blobs::runtime().block_on(async {
            let s = Arc::new(Scheduler::default());
            let mut held = Vec::new();
            for _ in 0..4 { held.push(s.acquire(Context::new(Priority::Medium)).await); }
            for _ in 0..2 { held.push(s.acquire(Context::new(Priority::Low)).await); }
            let high = s.acquire(Context::new(Priority::High)).await;
            let mut low_turn = std::pin::pin!(held[4].transfer_turn());
            pending(low_turn.as_mut());
            let mut medium_turn = std::pin::pin!(held[1].transfer_turn());
            pending(medium_turn.as_mut());
            held[0].transfer_turn().await;
            drop(high);
            low_turn.await;
            medium_turn.await;
        });
    }
    #[test]
    fn cancelled_waiter_does_not_block_following_requests() {
        crate::blobs::runtime().block_on(async {
            let s = Arc::new(Scheduler::default());
            let a = s.acquire(Context::new(Priority::Low)).await;
            let b = s.acquire(Context::new(Priority::Low)).await;
            let mut waiting = Box::pin(s.acquire(Context::new(Priority::Low)));
            pending(waiting.as_mut());
            drop(waiting);
            drop(a);
            let _next = s.acquire(Context::new(Priority::Low)).await;
            assert!(s.state.lock().unwrap().waiting.is_empty());
            drop(b);
        });
    }
    #[test]
    fn promotion_unblocks_an_existing_background_transfer() {
        crate::blobs::runtime().block_on(async {
            let s = Arc::new(Scheduler::default());
            let context = Context::new(Priority::Low);
            let low = s.acquire(context.clone()).await;
            let _high = s.acquire(Context::new(Priority::High)).await;
            let mut turn = std::pin::pin!(low.transfer_turn());
            pending(turn.as_mut());
            context.0.store(Priority::High as u8, Ordering::Release);
            s.changed.notify_waiters();
            turn.await;
        });
    }
}
