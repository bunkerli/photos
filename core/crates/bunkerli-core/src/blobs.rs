use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use crate::time::Instant;

use serde::Deserialize;

use crate::error::{Error, Result};

/// `wait` includes scheduler queueing and request-to-headers time; `body` includes
/// scheduler pauses, reads, and application processing. The response timing splits these.
/// A local read has no network timings.
#[derive(Clone, Copy, Default)]
pub struct FetchTiming {
    pub wait: Duration,
    pub body: Duration,
    pub response: crate::network::ResponseTiming,
    pub initial_priority: Option<crate::network::Priority>,
    pub priority: Option<crate::network::Priority>,
    pub bytes: usize,
    pub local: bool,
    /// The most requests to the server under way at once (this one, the other reads, uploads)
    /// seen while this one ran: whether it was alone or competing.
    pub in_flight: usize,
    /// Whether the answer came over HTTP/2 (one connection carrying many requests) rather than
    /// HTTP/1.1 (one connection each).
    pub http2: bool,
}

const MAX_EXISTS_HASHES: usize = 1_000;

static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);

/// Uploads under way and their bytes, and bytes finished since the last [UploadStats] report.
static UPLOADS: AtomicUsize = AtomicUsize::new(0);
static UPLOAD_BYTES: AtomicU64 = AtomicU64::new(0);
static UPLOADED_BYTES: AtomicU64 = AtomicU64::new(0);
static UPLOADS_DONE: AtomicU64 = AtomicU64::new(0);
static UPLOADS_FAILED: AtomicU64 = AtomicU64::new(0);
static LAST_REPORT_MS: AtomicU64 = AtomicU64::new(0);

// Download summaries cover all blob GETs in this process, including metadata and thumbnails.
static DOWNLOADS_DONE: AtomicU64 = AtomicU64::new(0);
static DOWNLOADS_FAILED: AtomicU64 = AtomicU64::new(0);
static DOWNLOADED_BYTES: AtomicU64 = AtomicU64::new(0);
static DOWNLOAD_WAIT_MS: AtomicU64 = AtomicU64::new(0);
static DOWNLOAD_BODY_MS: AtomicU64 = AtomicU64::new(0);
static DOWNLOAD_PEAK: AtomicUsize = AtomicUsize::new(0);
static DOWNLOAD_LAST_REPORT_MS: AtomicU64 = AtomicU64::new(0);

/// A request taking longer than this is logged on its own.
const SLOW_REQUEST: Duration = Duration::from_secs(5);
/// How often, at most, a summary of uploads is logged while they run.
const UPLOAD_REPORT_EVERY: Duration = Duration::from_secs(10);

fn process_start() -> Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    *START.get_or_init(Instant::now)
}

/// One upload counted in [UPLOADS] and [UPLOAD_BYTES] until dropped.
struct Upload {
    bytes: u64,
}

impl Upload {
    fn enter(bytes: u64) -> (Upload, usize, u64) {
        let n = UPLOADS.fetch_add(1, Ordering::Relaxed) + 1;
        let b = UPLOAD_BYTES.fetch_add(bytes, Ordering::Relaxed) + bytes;
        (Upload { bytes }, n, b)
    }
}

impl Drop for Upload {
    fn drop(&mut self) {
        UPLOADS.fetch_sub(1, Ordering::Relaxed);
        UPLOAD_BYTES.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

/// Logs throughput and what is in flight, at most every [UPLOAD_REPORT_EVERY].
fn report_uploads() {
    let now = process_start().elapsed().as_millis() as u64;
    let last = LAST_REPORT_MS.load(Ordering::Relaxed);
    let every = UPLOAD_REPORT_EVERY.as_millis() as u64;
    if now.saturating_sub(last) < every
        || LAST_REPORT_MS.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed).is_err()
    {
        return;
    }
    let secs = (now - last).max(1) as f64 / 1000.0;
    let bytes = UPLOADED_BYTES.swap(0, Ordering::Relaxed);
    let done = UPLOADS_DONE.swap(0, Ordering::Relaxed);
    let failed = UPLOADS_FAILED.swap(0, Ordering::Relaxed);
    log::debug!(
        "uploads: {:.2} MB/s over {:.0}s, {done} done, {failed} failed; in flight: {} request(s), {} upload(s) holding {:.1} MB",
        bytes as f64 / secs / 1_000_000.0,
        secs,
        IN_FLIGHT.load(Ordering::Relaxed),
        UPLOADS.load(Ordering::Relaxed),
        UPLOAD_BYTES.load(Ordering::Relaxed) as f64 / 1_000_000.0,
    );
}

/// Periodic aggregate counts; wait/body times are summed across overlapping requests,
/// so they are not wall time. The peak includes concurrent uploads, as FetchTiming does.
fn report_downloads() {
    let now = process_start().elapsed().as_millis() as u64;
    let last = DOWNLOAD_LAST_REPORT_MS.load(Ordering::Relaxed);
    if now.saturating_sub(last) < 10_000
        || DOWNLOAD_LAST_REPORT_MS.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed).is_err()
    {
        return;
    }
    let done = DOWNLOADS_DONE.swap(0, Ordering::Relaxed);
    let failed = DOWNLOADS_FAILED.swap(0, Ordering::Relaxed);
    let bytes = DOWNLOADED_BYTES.swap(0, Ordering::Relaxed);
    let wait = DOWNLOAD_WAIT_MS.swap(0, Ordering::Relaxed);
    let body = DOWNLOAD_BODY_MS.swap(0, Ordering::Relaxed);
    let peak = DOWNLOAD_PEAK.swap(0, Ordering::Relaxed);
    log::debug!(
        "blob downloads: interval_ms={}, done={done}, failed={failed}, bytes={bytes}, sum_wait_ms={wait}, sum_body_ms={body}, peak_requests={peak}, in_flight={}",
        now - last, IN_FLIGHT.load(Ordering::Relaxed),
    );
}

/// Counts one request to the server as under way until dropped.
struct InFlight;

impl InFlight {
    fn enter() -> (InFlight, usize) {
        (InFlight, IN_FLIGHT.fetch_add(1, Ordering::Relaxed) + 1)
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        IN_FLIGHT.fetch_sub(1, Ordering::Relaxed);
    }
}

/// What a trait method that cannot be `async fn` (the trait is used as `dyn`) returns instead.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// How many threads run the network's work. Requests do not take a thread each: a request in
/// flight is a future waiting on a socket, so a few threads carry hundreds of them (thumbnails
/// alone are dozens at a time), and over HTTP/2 they share one connection.
#[cfg(not(target_arch = "wasm32"))]
const RUNTIME_THREADS: usize = 4;

/// The one runtime everything network-bound runs on. The blocking [Blobs] methods run a request
/// to its end on it from whichever thread called; a future given to [runtime]`().spawn` never
/// holds a thread while it waits. Never call a blocking [Blobs] method from inside a task on it
/// (it would wait for itself): use the `_async` ones.
#[cfg(not(target_arch = "wasm32"))]
pub fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(RUNTIME_THREADS)
            .thread_name("bunkerli-net")
            .enable_all()
            .build()
            .expect("the network runtime starts")
    })
}

/// A browser has one thread and its requests are made synchronously, so the futures given to
/// this runtime are always ready when polled.
#[cfg(target_arch = "wasm32")]
pub fn runtime() -> &'static tokio::runtime::Runtime {
    struct Single(tokio::runtime::Runtime);
    unsafe impl Sync for Single {}
    unsafe impl Send for Single {}
    static RUNTIME: OnceLock<Single> = OnceLock::new();
    &RUNTIME.get_or_init(|| Single(tokio::runtime::Builder::new_current_thread().build().expect("the runtime starts"))).0
}

/// Content-addressed storage of encrypted blobs. Hosts choose the transport;
/// the engine only ever sees ciphertext here.
pub trait Blobs: Send + Sync {
    fn get(&self, hash: &str) -> Result<Vec<u8>>;
    /// [get](Self::get) with its timing. Hosts that can tell waiting from transferring override it.
    fn get_timed(&self, hash: &str) -> Result<(Vec<u8>, FetchTiming)> {
        let start = Instant::now();
        let bytes = self.get(hash)?;
        let timing = FetchTiming { wait: start.elapsed(), bytes: bytes.len(), ..FetchTiming::default() };
        Ok((bytes, timing))
    }
    /// [get_timed](Self::get_timed) as a future, for a task on [runtime] that must not hold a
    /// thread while it waits. What is not on the network answers at once.
    fn get_timed_async<'a>(&'a self, hash: &'a str) -> BoxFuture<'a, Result<(Vec<u8>, FetchTiming)>> {
        Box::pin(async move { self.get_timed(hash) })
    }
    fn get_many(&self, hashes: &[String], op: &crate::vault::Op,
        receive: &mut dyn FnMut(&str, Vec<u8>) -> Result<()>) -> Result<()> {
        for hash in hashes {
            op.check()?;
            let (bytes, _) = runtime().block_on(crate::network::scope(crate::network::current(),
                crate::vault::cancellable(op, self.get_timed_async(hash))))?;
            receive(hash, bytes)?;
        }
        Ok(())
    }
    fn put(&self, hash: &str, bytes: &[u8]) -> Result<()>;
    /// [put](Self::put) that gives up as soon as `op` is cancelled, abandoning the request in
    /// flight. Hosts whose put can't be interrupted only check before starting.
    fn put_cancellable(&self, hash: &str, bytes: &[u8], op: &crate::vault::Op) -> Result<()> {
        op.check()?;
        self.put(hash, bytes)
    }
    /// The subset of `hashes` already stored.
    fn existing(&self, hashes: &[String]) -> Result<HashSet<String>>;
    /// The server's pack size in bytes when it gathers small blobs into packs: blobs smaller than
    /// it are sent together through [put_batch](Self::put_batch), about a pack at a time. None
    /// sends every blob on its own.
    fn pack_size(&self) -> Option<usize> {
        None
    }
    /// Stores several blobs in one request where the host can; by default one [put](Self::put) each.
    fn put_batch(&self, items: &[&(String, Vec<u8>)]) -> Result<()> {
        for (hash, bytes) in items.iter().map(|item| (&item.0, &item.1)) {
            self.put(hash, bytes)?;
        }
        Ok(())
    }
    /// [put_batch](Self::put_batch) that gives up as soon as `op` is cancelled, as
    /// [put_cancellable](Self::put_cancellable) does.
    fn put_batch_cancellable(&self, items: &[&(String, Vec<u8>)], op: &crate::vault::Op) -> Result<()> {
        op.check()?;
        self.put_batch(items)
    }
}

#[derive(Default)]
pub struct MemoryBlobs {
    map: Mutex<HashMap<String, Vec<u8>>>,
    pub gets: AtomicUsize,
    pub puts: AtomicUsize,
    /// Blobs stored through [Blobs::put_batch], and the sizes (in bytes) of those batches.
    pub batched: AtomicUsize,
    pub batch_sizes: Mutex<Vec<usize>>,
    pack: Option<usize>,
}

impl MemoryBlobs {
    pub fn new() -> Arc<MemoryBlobs> {
        Arc::new(MemoryBlobs::default())
    }

    /// A store that answers [Blobs::pack_size] like a server packing blobs into `pack` bytes.
    pub fn with_pack_size(pack: usize) -> Arc<MemoryBlobs> {
        Arc::new(MemoryBlobs { pack: Some(pack), ..MemoryBlobs::default() })
    }

    pub fn keys(&self) -> HashSet<String> {
        self.map.lock().unwrap().keys().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.map.lock().unwrap().len()
    }

    /// Forgets `hash`, as a server does after a permanent deletion.
    pub fn remove(&self, hash: &str) -> bool {
        self.map.lock().unwrap().remove(hash).is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Blobs for MemoryBlobs {
    fn get(&self, hash: &str) -> Result<Vec<u8>> {
        self.gets.fetch_add(1, Ordering::Relaxed);
        self.map.lock().unwrap().get(hash).cloned().ok_or_else(|| Error::NotFound(hash.to_string()))
    }

    fn put(&self, hash: &str, bytes: &[u8]) -> Result<()> {
        self.puts.fetch_add(1, Ordering::Relaxed);
        self.map.lock().unwrap().insert(hash.to_string(), bytes.to_vec());
        Ok(())
    }

    fn existing(&self, hashes: &[String]) -> Result<HashSet<String>> {
        let map = self.map.lock().unwrap();
        Ok(hashes.iter().filter(|h| map.contains_key(*h)).cloned().collect())
    }

    fn pack_size(&self) -> Option<usize> {
        self.pack
    }

    fn put_batch(&self, items: &[&(String, Vec<u8>)]) -> Result<()> {
        self.batched.fetch_add(items.len(), Ordering::Relaxed);
        self.batch_sizes.lock().unwrap().push(items.iter().map(|item| item.1.len()).sum());
        let mut map = self.map.lock().unwrap();
        for item in items {
            map.insert(item.0.clone(), item.1.clone());
        }
        Ok(())
    }
}

/// The rule the server applies to vault ids (letters, digits, `-` and `_`, 1 to 128 long). The
/// id goes into a URL path, so anything else is refused before it can reach one.
pub fn is_valid_vault_id(id: &str) -> bool {
    (1..=128).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[cfg(not(target_arch = "wasm32"))]
mod http {
    use super::*;
    use bunkerli_wire::{Wire, endpoints};

    /// The backend's blob API over HTTP(S), for one vault: `<server>/vault/<vault_id>/blob/...`.
    /// A vault's blobs are its own on the server; another vault's cannot be read or probed.
    pub struct HttpBlobs {
        client: reqwest::Client,
        /// Downloads below High priority go through this client: its own connection, with small
        /// HTTP/2 windows, so a body paused for foreground work has little already on the way.
        background: reqwest::Client,
        /// The server's address: scheme, host and any path prefix.
        server: String,
        vault_id: String,
        /// The server's answer to [Blobs::pack_size] once it has given one.
        pack_size: Mutex<Option<Option<usize>>>,
        batch_reads: AtomicBool,
    }

    /// The first 12 characters of a blob hash: enough to find it in the server's log.
    fn short(hash: &str) -> &str {
        &hash[..hash.len().min(12)]
    }


    /// Every request in this crate goes to the one host in [HttpBlobs::base], from up to a few
    /// dozen threads at once (`UPLOAD_THREADS` in vault.rs, times however many flushes happen to
    /// overlap). Over HTTP/2 (negotiated by TLS when the server offers it, which Caddy does) they
    /// are all streams of one connection, so a handshake is paid once, not per request. This is for
    /// a server that only speaks HTTP/1.1: one connection per concurrent request, and how many to
    /// keep warm between requests. (The `ureq` client this replaced could only do HTTP/1.1, and
    /// thumbnails were measured at ~170 ms minimum per request against ~36 ms on a reused
    /// connection: a new connection nearly every time.)
    const MAX_IDLE_CONNECTIONS_PER_HOST: usize = 32;

    /// HTTP/2 flow control: how much the server may send on one request, and on the whole
    /// connection, before we have to say more is welcome. The defaults are 64 KB each: with dozens
    /// of ~50 KB thumbnails coming down one connection at once, the connection window alone would
    /// have the server stopping and waiting for an update every second thumbnail or so. (The
    /// adaptive window that could stand in for these starts small and grows with measured traffic,
    /// which does no good to a burst of small requests.)
    const HTTP2_STREAM_WINDOW: u32 = 2 * 1024 * 1024;
    const HTTP2_CONNECTION_WINDOW: u32 = 16 * 1024 * 1024;

    /// The same for [HttpBlobs::background]. A paused body stops being read, but the server still
    /// sends up to these windows: with the large ones above, two paused 4 MB chunks held about 4 MiB
    /// ahead of a foreground photo's request on a shared connection (about 10 s at 3 Mbps).
    const BACKGROUND_STREAM_WINDOW: u32 = 256 * 1024;
    const BACKGROUND_CONNECTION_WINDOW: u32 = 512 * 1024;

    /// How often an idle HTTP/2 connection is pinged, so a scroll after a pause finds it still open
    /// instead of paying a new handshake (a middlebox or the server would close it otherwise).
    const HTTP2_PING_EVERY: Duration = Duration::from_secs(20);

    /// How long a connection is kept open with nothing to do, so a scroll after a pause finds it
    /// still there instead of paying a new handshake (the default is 90 s).
    const POOL_IDLE_TIMEOUT: Duration = Duration::from_secs(300);

    impl HttpBlobs {
        /// Panics if [vault_id] is not a valid vault id; callers validate it first (see
        /// [is_valid_vault_id]).
        pub fn new(server_url: &str, vault_id: &str) -> HttpBlobs {
            HttpBlobs::with_token(server_url, vault_id, None)
        }

        /// [HttpBlobs::new] for a server that wants a signed-in account: every request carries
        /// `token` as a bearer credential. Panics if [vault_id] is invalid, or if [token] cannot
        /// be sent in a header.
        pub fn with_token(server_url: &str, vault_id: &str, token: Option<&str>) -> HttpBlobs {
            assert!(is_valid_vault_id(vault_id), "invalid vault id");
            let mut headers = reqwest::header::HeaderMap::new();
            if let Some(token) = token {
                let mut value = reqwest::header::HeaderValue::from_str(&format!("Bearer {token}"))
                    .expect("a session token is header-safe text");
                value.set_sensitive(true);
                headers.insert(reqwest::header::AUTHORIZATION, value);
            }
            let build = |stream_window: u32, connection_window: u32| {
                reqwest::Client::builder()
                    .default_headers(headers.clone())
                    .connect_timeout(Duration::from_secs(15))
                    .timeout(Duration::from_secs(120))
                    .pool_max_idle_per_host(MAX_IDLE_CONNECTIONS_PER_HOST)
                    .pool_idle_timeout(POOL_IDLE_TIMEOUT)
                    .http2_initial_stream_window_size(stream_window)
                    .http2_initial_connection_window_size(connection_window)
                    .http2_keep_alive_interval(HTTP2_PING_EVERY)
                    .http2_keep_alive_while_idle(true)
                    .build()
                    .expect("the HTTP client is built from fixed settings")
            };
            let client = build(HTTP2_STREAM_WINDOW, HTTP2_CONNECTION_WINDOW);
            let background = build(BACKGROUND_STREAM_WINDOW, BACKGROUND_CONNECTION_WINDOW);
            let server = server_url.trim_end_matches('/').to_string();
            log::info!("blob client for {server}/vault/{vault_id}/blob: connect timeout 15s, request timeout 120s, HTTP/2 when offered");
            HttpBlobs { client, background, server, vault_id: vault_id.to_string(), pack_size: Mutex::new(None), batch_reads: AtomicBool::new(true) }
        }

        fn download_client(&self) -> &reqwest::Client {
            if crate::network::current().priority() == crate::network::Priority::High { &self.client } else { &self.background }
        }

        /// The whole chain of causes, since `reqwest`'s own message stops at "error sending request".
        fn network(err: reqwest::Error) -> Error {
            let mut message = err.to_string();
            let mut cause = std::error::Error::source(&err);
            while let Some(e) = cause {
                message.push_str(": ");
                message.push_str(&e.to_string());
                cause = e.source();
            }
            Error::Network(message)
        }

        async fn checked(resp: crate::network::Response) -> Result<crate::network::Response> {
            if !resp.status().is_success() && resp.status() != reqwest::StatusCode::NOT_FOUND {
                log::warn!("{} ({:?}) answered {}", resp.url().path(), resp.version(), resp.status());
            }
            let status = resp.status();
            if status.is_success() {
                return Ok(resp);
            }
            Err(Error::Http { status: status.as_u16(), message: resp.text().await.unwrap_or_default() })
        }

        async fn fetch(&self, hash: &str) -> Result<(Vec<u8>, FetchTiming)> {
            let (_in_flight, at_start) = InFlight::enter();
            DOWNLOAD_PEAK.fetch_max(at_start, Ordering::Relaxed);
            let start = Instant::now();
            log::debug!("blob GET started: hash={}, in_flight={at_start}", short(hash));
            let result = async {
                let resp = crate::network::send(self.request(self.download_client(), endpoints::GetBlob { vault_id: &self.vault_id, hash })?).await.map_err(Self::network)?;
                let wait = start.elapsed();
                let http2 = resp.version() == reqwest::Version::HTTP_2;
                if resp.status() == reqwest::StatusCode::NOT_FOUND {
                    return Err(Error::NotFound(hash.to_string()));
                }
                let initial_priority = Some(resp.initial_priority());
                let priority = Some(resp.priority());
                let response_timing = resp.timing();
                let bytes = Self::checked(resp).await?.bytes().await.map_err(Self::network)?;
                let response = *response_timing.lock().unwrap();
                let in_flight = at_start.max(IN_FLIGHT.load(Ordering::Relaxed));
                let timing = FetchTiming { wait, body: start.elapsed() - wait, response, initial_priority, priority, bytes: bytes.len(), local: false, in_flight, http2 };
                Ok((bytes, timing))
            }.await;
            match &result {
                Ok((_, timing)) => {
                    DOWNLOADS_DONE.fetch_add(1, Ordering::Relaxed);
                    DOWNLOADED_BYTES.fetch_add(timing.bytes as u64, Ordering::Relaxed);
                    DOWNLOAD_WAIT_MS.fetch_add(timing.wait.as_millis() as u64, Ordering::Relaxed);
                    DOWNLOAD_BODY_MS.fetch_add(timing.body.as_millis() as u64, Ordering::Relaxed);
                    let slow = start.elapsed() >= SLOW_REQUEST;
                    if log::log_enabled!(log::Level::Debug) {
                        let line = format!(
                            "blob GET: hash={}, bytes={}, wait_ms={}, body_ms={}, total_ms={}, in_flight={}, http2={}, request={}, priority_initial={:?}, priority_at_headers={:?}, queue_ms={}, headers_ms={}, body_pause_ms={}, body_read_ms={}",
                            short(hash), timing.bytes, timing.wait.as_millis(), timing.body.as_millis(),
                            start.elapsed().as_millis(), timing.in_flight, timing.http2,
                            timing.response.request_id, timing.initial_priority, timing.priority, timing.response.queue.as_millis(),
                            timing.response.headers.as_millis(), timing.response.body_pause.as_millis(),
                            timing.response.body_read.as_millis(),
                        );
                        log::debug!("{}{line}", if slow { "slow " } else { "" });
                    }
                }
                Err(err) => {
                    DOWNLOADS_FAILED.fetch_add(1, Ordering::Relaxed);
                    log::warn!(
                        "blob GET failed: hash={}, elapsed_ms={}, requests_at_start={at_start}, in_flight={}: {err}",
                        short(hash), start.elapsed().as_millis(), IN_FLIGHT.load(Ordering::Relaxed),
                    );
                }
            }
            drop(_in_flight);
            report_downloads();
            result
        }

        async fn fetch_individuals(&self, hashes: &[String],
            receive: &mut dyn FnMut(&str, Vec<u8>) -> Result<()>) -> Result<()> {
            use futures_util::{stream, StreamExt};
            let mut pending = stream::iter(hashes.iter().map(|hash| async move { (hash, self.fetch(hash).await) }))
                .buffered(crate::power::parallelism(8));
            while let Some((hash, result)) = pending.next().await { receive(hash, result?.0)?; }
            Ok(())
        }

        async fn fetch_many(&self, hashes: &[String],
            receive: &mut dyn FnMut(&str, Vec<u8>) -> Result<()>) -> Result<()> {
            for hashes in hashes.chunks(1024) {
                if !self.batch_reads.load(Ordering::Acquire) {
                    self.fetch_individuals(hashes, receive).await?;
                    continue;
                }
                let (_flight, at_start) = InFlight::enter();
                DOWNLOAD_PEAK.fetch_max(at_start, Ordering::Relaxed);
                let start = Instant::now();
                let response = crate::network::send(self.request(self.download_client(), endpoints::ReadBlobs { vault_id: &self.vault_id, hashes })?)
                    .await.map_err(Self::network)?;
                if matches!(response.status().as_u16(), 404 | 405 | 501) {
                    self.batch_reads.store(false, Ordering::Release);
                    drop(response);
                    drop(_flight);
                    log::info!("server does not support blob read batches; using individual GETs");
                    self.fetch_individuals(hashes, receive).await?;
                    continue;
                }
                let wait = start.elapsed();
                let http2 = response.version() == reqwest::Version::HTTP_2;
                let initial_priority = response.initial_priority();
                let priority = response.priority();
                let response_timing = response.timing();
                let mut bytes = 0;
                let mut completed = 0;
                let result = async {
                    let response = Self::checked(response).await?;
                    let mut body = BatchBody { response, chunk: Vec::new(), at: 0 };
                    for hash in hashes {
                        let header = body.read(36).await?;
                        if hex::encode(&header[..32]) != *hash {
                            return Err(Error::Format("unexpected hash in blob read batch".into()));
                        }
                        let length = u32::from_le_bytes(header[32..].try_into().unwrap());
                        if length == u32::MAX { return Err(Error::NotFound(hash.clone())); }
                        if length > 128 * 1024 * 1024 {
                            return Err(Error::Format("oversized blob read record".into()));
                        }
                        let cipher = body.read(length as usize).await?;
                        bytes += cipher.len();
                        receive(hash, crate::vault::checked(hash, cipher)?)?;
                        completed += 1;
                    }
                    body.finish().await
                }.await;
                let body_time = start.elapsed() - wait;
                DOWNLOADED_BYTES.fetch_add(bytes as u64, Ordering::Relaxed);
                DOWNLOAD_WAIT_MS.fetch_add(wait.as_millis() as u64, Ordering::Relaxed);
                DOWNLOAD_BODY_MS.fetch_add(body_time.as_millis() as u64, Ordering::Relaxed);
                if result.is_ok() { DOWNLOADS_DONE.fetch_add(1, Ordering::Relaxed); }
                else { DOWNLOADS_FAILED.fetch_add(1, Ordering::Relaxed); }
                let timing = *response_timing.lock().unwrap();
                log::debug!("blob read batch: nodes={}, completed={completed}, bytes={bytes}, wait_ms={}, body_ms={}, total_ms={}, in_flight={at_start}, http2={http2}, success={}, request={}, priority_initial={initial_priority:?}, priority_at_headers={priority:?}, queue_ms={}, headers_ms={}, body_pause_ms={}, body_read_ms={}",
                    hashes.len(), wait.as_millis(), body_time.as_millis(), start.elapsed().as_millis(), result.is_ok(), timing.request_id,
                    timing.queue.as_millis(), timing.headers.as_millis(), timing.body_pause.as_millis(), timing.body_read.as_millis());
                report_downloads();
                result?;
            }
            Ok(())
        }

        async fn store(&self, hash: &str, bytes: Vec<u8>) -> Result<()> {
            let what = format!("PUT {}", short(hash));
            let size = bytes.len() as u64;
            self.upload(what, self.request(&self.client, endpoints::PutBlob { vault_id: &self.vault_id, hash, bytes })?, size).await
        }

        /// One request carrying `items` framed as the server's pack records:
        /// `hash (32 bytes) ‖ length (u32, little-endian) ‖ ciphertext`, back to back.
        async fn store_batch(&self, items: &[&(String, Vec<u8>)]) -> Result<()> {
            let size = items.iter().map(|item| 36 + item.1.len() as u64).sum();
            let what = format!("POST batch of {} blob(s)", items.len());
            self.upload(what, self.request(&self.client, endpoints::PutBlobBatch { vault_id: &self.vault_id, items })?, size).await
        }

        /// `wire` as a request to the server by `client`.
        fn request<W: Wire>(&self, client: &reqwest::Client, wire: W) -> Result<reqwest::RequestBuilder> {
            bunkerli_wire::reqwest_builder(client, &self.server, wire).map_err(|e| Error::Format(e.0))
        }

        async fn upload(&self, what: String, request: reqwest::RequestBuilder, size: u64) -> Result<()> {
            let (_in_flight, requests) = InFlight::enter();
            let (_upload, uploads, upload_bytes) = Upload::enter(size);
            let start = Instant::now();
            let sent = crate::network::send(request).await;
            let result = match sent {
                Ok(resp) => {
                    let version = resp.version();
                    Self::checked(resp).await.map(|_| version)
                }
                Err(e) => Err(Self::network(e)),
            };
            let took = start.elapsed();
            match &result {
                Ok(version) => {
                    UPLOADED_BYTES.fetch_add(size, Ordering::Relaxed);
                    UPLOADS_DONE.fetch_add(1, Ordering::Relaxed);
                    let line = format!(
                        "{what} {:.2} MB in {:.1}s ({:.2} MB/s, {version:?}); at the start {requests} request(s), {uploads} upload(s) holding {:.1} MB",
                        size as f64 / 1_000_000.0,
                        took.as_secs_f64(),
                        size as f64 / took.as_secs_f64().max(0.001) / 1_000_000.0,
                        upload_bytes as f64 / 1_000_000.0,
                    );
                    log::debug!("{}{line}", if took >= SLOW_REQUEST { "slow " } else { "" });
                }
                Err(err) => {
                    UPLOADS_FAILED.fetch_add(1, Ordering::Relaxed);
                    log::warn!(
                        "{what} ({:.2} MB) failed after {:.1}s; at the start {requests} request(s), {uploads} upload(s) holding {:.1} MB; now {} request(s): {err}",
                        size as f64 / 1_000_000.0,
                        took.as_secs_f64(),
                        upload_bytes as f64 / 1_000_000.0,
                        IN_FLIGHT.load(Ordering::Relaxed),
                    );
                }
            }
            report_uploads();
            result.map(|_| ())
        }

        /// `GET <base>/config`: the pack size, or None when the server keeps every blob on its own.
        /// A server from before packing refuses the path (it reads it as a malformed hash), which
        /// means the same.
        async fn fetch_pack_size(&self) -> Result<Option<usize>> {
            #[derive(Deserialize)]
            struct Reply {
                pack_size: i64,
            }
            let resp = crate::network::send(self.request(&self.client, endpoints::BlobConfig { vault_id: &self.vault_id })?).await.map_err(Self::network)?;
            if resp.status().is_client_error() {
                return Ok(None);
            }
            let bytes = Self::checked(resp).await?.bytes().await.map_err(Self::network)?;
            let reply: Reply = serde_json::from_slice(&bytes)?;
            Ok(usize::try_from(reply.pack_size).ok().filter(|&size| size > 0))
        }

        async fn which_exist(&self, hashes: &[String]) -> Result<HashSet<String>> {
            let mut existing = HashSet::new();
            for chunk in hashes.chunks(MAX_EXISTS_HASHES) {
                let start = Instant::now();
                let result = self.which_exist_inner(chunk).await;
                if let Err(err) = &result {
                    log::warn!("exists check of {} hash(es) failed after {:.1}s: {err}", chunk.len(), start.elapsed().as_secs_f64());
                }
                existing.extend(result?);
            }
            Ok(existing)
        }

        async fn which_exist_inner(&self, hashes: &[String]) -> Result<HashSet<String>> {
            #[derive(Deserialize)]
            struct Reply {
                existing: Vec<String>,
            }
            let resp = crate::network::send(self.request(&self.client, endpoints::BlobsExist { vault_id: &self.vault_id, hashes })?)
                .await
                .map_err(Self::network)?;
            let bytes = Self::checked(resp).await?.bytes().await.map_err(Self::network)?;
            let reply: Reply = serde_json::from_slice(&bytes)?;
            Ok(reply.existing.into_iter().collect())
        }
    }

    struct BatchBody {
        response: crate::network::Response,
        chunk: Vec<u8>,
        at: usize,
    }
    impl BatchBody {
        async fn read(&mut self, length: usize) -> Result<Vec<u8>> {
            let mut out = Vec::with_capacity(length.min(64 * 1024));
            while out.len() < length {
                if self.at == self.chunk.len() {
                    self.chunk = self.response.chunk().await.map_err(HttpBlobs::network)?
                        .ok_or_else(|| Error::Format("truncated blob read batch".into()))?;
                    self.at = 0;
                }
                let count = (length - out.len()).min(self.chunk.len() - self.at);
                out.extend_from_slice(&self.chunk[self.at..self.at + count]);
                self.at += count;
            }
            Ok(out)
        }
        async fn finish(&mut self) -> Result<()> {
            if self.at != self.chunk.len() { return Err(Error::Format("extra blob read records".into())); }
            while let Some(chunk) = self.response.chunk().await.map_err(HttpBlobs::network)? {
                if !chunk.is_empty() { return Err(Error::Format("extra blob read records".into())); }
            }
            Ok(())
        }
    }

    impl Blobs for HttpBlobs {
        fn get_many(&self, hashes: &[String], op: &crate::vault::Op,
            receive: &mut dyn FnMut(&str, Vec<u8>) -> Result<()>) -> Result<()> {
            if hashes.iter().any(|hash| hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
                || hashes.iter().collect::<HashSet<_>>().len() != hashes.len() {
                return Err(Error::Format("invalid or duplicate blob read hashes".into()));
            }
            runtime().block_on(crate::network::scope(crate::network::current(),
                crate::vault::cancellable(op, self.fetch_many(hashes, receive))))
        }

        fn get(&self, hash: &str) -> Result<Vec<u8>> {
            self.get_timed(hash).map(|(bytes, _)| bytes)
        }

        fn get_timed(&self, hash: &str) -> Result<(Vec<u8>, FetchTiming)> {
            runtime().block_on(self.fetch(hash))
        }

        fn get_timed_async<'a>(&'a self, hash: &'a str) -> BoxFuture<'a, Result<(Vec<u8>, FetchTiming)>> {
            Box::pin(self.fetch(hash))
        }

        fn put(&self, hash: &str, bytes: &[u8]) -> Result<()> {
            runtime().block_on(self.store(hash, bytes.to_vec()))
        }

        fn put_cancellable(&self, hash: &str, bytes: &[u8], op: &crate::vault::Op) -> Result<()> {
            op.check()?;
            runtime().block_on(crate::vault::cancellable(op, self.store(hash, bytes.to_vec())))
        }

        fn existing(&self, hashes: &[String]) -> Result<HashSet<String>> {
            if hashes.is_empty() {
                return Ok(HashSet::new());
            }
            runtime().block_on(self.which_exist(hashes))
        }

        /// Asked once; until the server answers (it may be unreachable), blobs go one by one.
        fn pack_size(&self) -> Option<usize> {
            let mut known = self.pack_size.lock().unwrap();
            if let Some(size) = *known {
                return size;
            }
            match runtime().block_on(self.fetch_pack_size()) {
                Ok(size) => {
                    match size {
                        Some(bytes) => log::info!("the server packs small blobs: sending them in batches of about {bytes} bytes"),
                        None => log::info!("the server keeps every blob on its own: sending them one by one"),
                    }
                    *known = Some(size);
                    size
                }
                Err(err) => {
                    log::warn!("could not ask the server whether it packs blobs, sending them one by one for now: {err}");
                    None
                }
            }
        }

        fn put_batch(&self, items: &[&(String, Vec<u8>)]) -> Result<()> {
            if items.is_empty() {
                return Ok(());
            }
            runtime().block_on(self.store_batch(items))
        }

        fn put_batch_cancellable(&self, items: &[&(String, Vec<u8>)], op: &crate::vault::Op) -> Result<()> {
            op.check()?;
            if items.is_empty() {
                return Ok(());
            }
            runtime().block_on(crate::vault::cancellable(op, self.store_batch(items)))
        }
    }


}

#[cfg(not(target_arch = "wasm32"))]
pub use http::HttpBlobs;

/// Reads from a directory of blobs kept on the device (`<dir>/<hash[0..2]>/<hash>`)
/// before asking `inner`. Writes and existence checks go straight to `inner`.
pub struct LocalFirst {
    pub dir: PathBuf,
    pub inner: Arc<dyn Blobs>,
}

impl Blobs for LocalFirst {
    fn get_many(&self, hashes: &[String], op: &crate::vault::Op,
        receive: &mut dyn FnMut(&str, Vec<u8>) -> Result<()>) -> Result<()> {
        let mut missing = Vec::new();
        for hash in hashes {
            op.check()?;
            if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
                return Err(Error::Format("invalid blob hash".into()));
            }
            match crate::fsx::read(self.dir.join(&hash[..2]).join(hash)) {
                Ok(bytes) => receive(hash, bytes)?,
                Err(_) => missing.push(hash.clone()),
            }
        }
        self.inner.get_many(&missing, op, receive)
    }

    fn get(&self, hash: &str) -> Result<Vec<u8>> {
        if hash.len() >= 2 {
            if let Ok(bytes) = crate::fsx::read(self.dir.join(&hash[..2]).join(hash)) {
                return Ok(bytes);
            }
        }
        self.inner.get(hash)
    }

    fn get_timed(&self, hash: &str) -> Result<(Vec<u8>, FetchTiming)> {
        if hash.len() >= 2 {
            if let Ok(bytes) = crate::fsx::read(self.dir.join(&hash[..2]).join(hash)) {
                let timing = FetchTiming { bytes: bytes.len(), local: true, ..FetchTiming::default() };
                return Ok((bytes, timing));
            }
        }
        self.inner.get_timed(hash)
    }

    fn get_timed_async<'a>(&'a self, hash: &'a str) -> BoxFuture<'a, Result<(Vec<u8>, FetchTiming)>> {
        Box::pin(async move {
            if hash.len() >= 2 {
                if let Ok(bytes) = crate::fsx::read(self.dir.join(&hash[..2]).join(hash)) {
                    let timing = FetchTiming { bytes: bytes.len(), local: true, ..FetchTiming::default() };
                    return Ok((bytes, timing));
                }
            }
            self.inner.get_timed_async(hash).await
        })
    }

    fn put(&self, hash: &str, bytes: &[u8]) -> Result<()> {
        self.inner.put(hash, bytes)
    }

    fn put_cancellable(&self, hash: &str, bytes: &[u8], op: &crate::vault::Op) -> Result<()> {
        self.inner.put_cancellable(hash, bytes, op)
    }

    fn existing(&self, hashes: &[String]) -> Result<HashSet<String>> {
        self.inner.existing(hashes)
    }

    fn pack_size(&self) -> Option<usize> {
        self.inner.pack_size()
    }

    fn put_batch(&self, items: &[&(String, Vec<u8>)]) -> Result<()> {
        self.inner.put_batch(items)
    }

    fn put_batch_cancellable(&self, items: &[&(String, Vec<u8>)], op: &crate::vault::Op) -> Result<()> {
        self.inner.put_batch_cancellable(items, op)
    }
}
