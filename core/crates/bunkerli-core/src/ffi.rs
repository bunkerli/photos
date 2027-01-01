//! C ABI over the engine, for Dart (dart:ffi) and Swift. Everything crosses
//! as UTF-8 JSON; binary data never does (files go by path). Handles are
//! checked ids, not raw pointers, so a stale one is an error rather than
//! undefined behaviour.
//!
//! Every call is blocking and thread-safe, and is meant to be made from a
//! background thread or isolate — never from a UI thread (or use `bunkerli_call_async`, which
//! returns at once and posts its reply to a Dart port). `bunkerli_cancel` and
//! `bunkerli_progress` are non-blocking and safe to call from anywhere.

use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};

use serde::Deserialize;
use serde_json::{Value, json};

#[cfg(not(target_arch = "wasm32"))]
use crate::blobs::{HttpBlobs, LocalFirst};
use crate::blobs::{Blobs, is_valid_vault_id};
use crate::crypto::Key;
use crate::error::{Error, Result};
use crate::kdf::{self, DeviceClass};
use crate::tree::dir_tree::{DirEdit, IndexRecord};
use crate::tree::photo_index;
use crate::tree::node::TreeEntry;
use crate::vault::{Batch, ChangeKind, Engine, FileAdded, Ingest, Op, PathEntry, ReadStats, Vault, file_worker_count};

pub(crate) struct Handle {
    pub(crate) engine: Engine,
    #[allow(dead_code)]
    store: Option<Arc<crate::store::Store>>,
    blob_dir: Option<PathBuf>,
    batches: Mutex<HashMap<u64, Arc<Batch>>>,
    pub(crate) ops: Mutex<HashMap<u64, Arc<Op>>>,
}

pub(crate) fn registry() -> &'static Mutex<HashMap<u64, Arc<Handle>>> {
    static R: OnceLock<Mutex<HashMap<u64, Arc<Handle>>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT: AtomicU64 = AtomicU64::new(1);

pub(crate) fn next_id() -> u64 {
    NEXT.fetch_add(1, Ordering::Relaxed)
}

pub(crate) fn handle(id: u64) -> Result<Arc<Handle>> {
    registry().lock().unwrap().get(&id).cloned().ok_or_else(|| Error::Format(format!("no engine with handle {id}")))
}

pub(crate) fn reply_json(result: Result<Value>) -> String {
    let value = match result {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "error": { "kind": e.kind(), "message": e.to_string() } }),
    };
    value.to_string().replace('\0', "")
}

#[cfg(not(target_arch = "wasm32"))]
fn into_c(json: String) -> *mut c_char {
    CString::new(json).unwrap().into_raw()
}

#[cfg(not(target_arch = "wasm32"))]
fn reply(result: Result<Value>) -> *mut c_char {
    into_c(reply_json(result))
}

fn read_stats_json(s: &ReadStats) -> Value {
    let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
    json!({ "stats": {
        "blobs": s.blobs, "local": s.local, "in_flight": s.in_flight, "http2": s.http2, "wire_bytes": s.wire_bytes,
        "wait_ms": ms(s.wait), "body_ms": ms(s.body), "decrypt_ms": ms(s.decrypt),
        "manifest_ms": ms(s.manifest), "chunks_ms": ms(s.chunks),
    } })
}

#[cfg(not(target_arch = "wasm32"))]
fn guarded(f: impl FnOnce() -> Result<Value> + std::panic::UnwindSafe) -> *mut c_char {
    reply(std::panic::catch_unwind(f).unwrap_or_else(|_| Err(Error::Io("internal panic".into()))))
}

#[cfg(not(target_arch = "wasm32"))]
fn text<'a>(p: *const c_char) -> Result<&'a str> {
    if p.is_null() {
        return Err(Error::Format("null string".into()));
    }
    unsafe { CStr::from_ptr(p) }.to_str().map_err(|_| Error::Format("invalid UTF-8".into()))
}

pub(crate) fn key_of(hex_str: &str) -> Result<Key> {
    hex::decode(hex_str)
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| Error::Format("a key is 32 bytes of hex".into()))
}

#[derive(Deserialize)]
struct Config {
    server_url: String,
    /// The vault whose blobs this engine reads and writes on the server.
    vault_id: String,
    /// The signed-in account's session token, sent with every request; none for a server
    /// that does not ask for one.
    token: Option<String>,
    key: String,
    local_blob_dir: Option<PathBuf>,
    /// Where the vault's `core.sqlite3` lives; without it the engine keeps no local head.
    store_dir: Option<PathBuf>,
}

fn entry_json(e: &TreeEntry) -> Value {
    serde_json::to_value(e).expect("entries serialise")
}

pub(crate) static BUFFERS: OnceLock<Mutex<HashMap<u64, Vec<u8>>>> = OnceLock::new();

pub(crate) fn buffers() -> &'static Mutex<HashMap<u64, Vec<u8>>> {
    BUFFERS.get_or_init(Default::default)
}

/// Keeps binary results (a directory's leaves) for the caller to collect with
/// [`bunkerli_buffer_take`] after it has the JSON reply naming them, rather than hex or base64 in
/// the JSON.
pub(crate) fn put_buffer(bytes: Vec<u8>) -> u64 {
    let id = next_id();
    buffers().lock().unwrap().insert(id, bytes);
    id
}

/// Hands over a buffer a call named in its reply: its bytes and, in `len`, their length. The
/// caller frees it with [`bunkerli_buffer_free`]. Null if there is no such buffer.
#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub extern "C" fn bunkerli_buffer_take(id: u64, len: *mut u64) -> *mut u8 {
    let Some(bytes) = buffers().lock().unwrap().remove(&id) else { return std::ptr::null_mut() };
    let boxed = bytes.into_boxed_slice();
    if !len.is_null() {
        unsafe { *len = boxed.len() as u64 };
    }
    Box::into_raw(boxed) as *mut u8
}

#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub extern "C" fn bunkerli_buffer_free(ptr: *mut u8, len: u64) {
    if !ptr.is_null() {
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len as usize)) });
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub extern "C" fn bunkerli_free_string(p: *mut c_char) {
    if !p.is_null() {
        drop(unsafe { CString::from_raw(p) });
    }
}

pub(crate) fn open_engine(config_json: &str) -> Result<Value> {
    let config: Config = serde_json::from_str(config_json)?;
    if !is_valid_vault_id(&config.vault_id) {
        return Err(Error::Format("not a valid vault id".into()));
    }
    #[cfg(not(target_arch = "wasm32"))]
    let mut blobs: Arc<dyn Blobs> = Arc::new(HttpBlobs::with_token(&config.server_url, &config.vault_id, config.token.as_deref()));
    #[cfg(target_arch = "wasm32")]
    let blobs: Arc<dyn Blobs> = Arc::new(crate::web_blobs::WebBlobs::new(&config.server_url, &config.vault_id, config.token.as_deref()));
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(dir) = config.local_blob_dir {
        blobs = Arc::new(LocalFirst { dir, inner: blobs });
    }
    // Blobs encrypted here and not sent yet are read from where they wait.
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(dir) = &config.store_dir {
        blobs = Arc::new(LocalFirst { dir: dir.join("core-blobs"), inner: blobs });
    }
    let vault = Vault::new(key_of(&config.key)?, blobs);
    let (store, blob_dir) = match &config.store_dir {
        Some(dir) => {
            #[cfg(not(target_arch = "wasm32"))]
            let store = Arc::new(crate::store::Store::open(&dir.join("core.sqlite3"))?);
            #[cfg(target_arch = "wasm32")]
            let store = Arc::new(crate::store::Store::open(dir)?);
            vault.attach_nodes(Arc::new(crate::roots::nodes::NodeTable::new(store.clone(), crate::roots::nodes::DEFAULT_BUDGET)?));
            (Some(store), Some(dir.join("core-blobs")))
        }
        None => (None, None),
    };
    let engine = Engine::new(vault);
    let id = next_id();
    registry()
        .lock()
        .unwrap()
        .insert(id, Arc::new(Handle {
            engine,
            store,
            blob_dir,
            batches: Mutex::new(HashMap::new()),
            ops: Mutex::new(HashMap::new()),
        }));
    Ok(json!({ "handle": id }))
}

#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub extern "C" fn bunkerli_open(config_json: *const c_char) -> *mut c_char {
    let config_json = text(config_json).map(str::to_owned);
    guarded(move || open_engine(&config_json?))
}

#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub extern "C" fn bunkerli_close(handle_id: u64) {
    registry().lock().unwrap().remove(&handle_id);
}

#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub extern "C" fn bunkerli_op_new(handle_id: u64) -> u64 {
    let Ok(h) = handle(handle_id) else { return 0 };
    let id = next_id();
    h.ops.lock().unwrap().insert(id, Arc::new(Op::default()));
    id
}

#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub extern "C" fn bunkerli_op_free(handle_id: u64, op: u64) {
    if let Ok(h) = handle(handle_id) {
        h.ops.lock().unwrap().remove(&op);
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub extern "C" fn bunkerli_cancel(handle_id: u64, op: u64) {
    if let Ok(h) = handle(handle_id) {
        if let Some(o) = h.ops.lock().unwrap().get(&op) {
            o.cancel();
        }
    }
}

/// Writes how far an operation has got. Returns 0 if the handle or operation is unknown.
///
/// # Safety
/// `done` and `total` must be valid for writes.
#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bunkerli_progress(handle_id: u64, op: u64, done: *mut u64, total: *mut u64) -> i32 {
    let Ok(h) = handle(handle_id) else { return 0 };
    let Some(o) = h.ops.lock().unwrap().get(&op).cloned() else { return 0 };
    unsafe {
        *done = o.done.load(Ordering::Relaxed);
        *total = o.total.load(Ordering::Relaxed);
    }
    1
}

/// Writes how many encrypted bytes of a batch's files have reached the server and how many
/// have been handed to it so far. Chunking and sending overlap inside one file, so a caller
/// polls this while `batch_add_files` and `batch_flush` run. Returns 0 if the handle or batch
/// is unknown.
///
/// # Safety
/// `sent` and `to_send` must be valid for writes.
#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bunkerli_batch_progress(handle_id: u64, batch: u64, sent: *mut u64, to_send: *mut u64) -> i32 {
    let Ok(h) = handle(handle_id) else { return 0 };
    let Some(b) = h.batches.lock().unwrap().get(&batch).cloned() else { return 0 };
    let (s, t) = b.upload_progress();
    unsafe {
        *sent = s;
        *to_send = t;
    }
    1
}

/// Hands over the VM's `Dart_PostCObject` (Dart: `NativeApi.postCObject`), which replies and
/// log records are posted with; see [crate::dart_port]. Call before [bunkerli_set_log_port] and
/// [bunkerli_call_async].
#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub extern "C" fn bunkerli_set_dart_post(post: *mut std::ffi::c_void) {
    crate::dart_port::set_post(post);
}

/// Sends the core's log records to the Dart port `port` (see [crate::logging]), replacing any
/// before; `level` is the most detailed of this library's own records to send, 1 (errors) to 5
/// (trace).
#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub extern "C" fn bunkerli_set_log_port(port: i64, level: u32) {
    crate::logging::install(port, level as usize);
}

/// Posts a call's reply (made by [guarded] or [into_c]) to `port` as `[id, reply]`.
fn post_reply(port: i64, id: u64, reply: *mut c_char) {
    let reply = unsafe { CString::from_raw(reply) };
    crate::dart_port::post(port, id as i64, &reply.to_string_lossy());
}

pub(crate) fn static_call(method: &str, a: &Value) -> Result<Value> {
    let s = |k: &str| a[k].as_str().ok_or_else(|| Error::Format(format!("missing {k}"))).map(str::to_string);
    match method {
        "derive_kek" => {
            let salt = hex::decode(s("salt")?).map_err(|e| Error::Format(e.to_string()))?;
            let kek = kdf::derive_kek(&s("passphrase")?, &salt, DeviceClass::parse(&s("class")?)?)?;
            Ok(json!({ "kek": hex::encode(kek) }))
        }
        "wrap_key" => {
            let wrapped = kdf::wrap(&key_of(&s("content_key")?)?, &key_of(&s("kek")?)?);
            Ok(json!({ "wrapped": hex::encode(wrapped) }))
        }
        "unwrap_key" => {
            let wrapped = hex::decode(s("wrapped")?).map_err(|e| Error::Format(e.to_string()))?;
            Ok(json!({ "key": hex::encode(kdf::unwrap(&wrapped, &key_of(&s("kek")?)?)?) }))
        }
        "chunk_keys" => {
            let vault_key = key_of(&s("vault_key")?)?;
            let headers = a["headers"].as_array().ok_or_else(|| Error::Format("missing headers".into()))?;
            let keys = headers
                .iter()
                .map(|h| {
                    let bytes = hex::decode(h.as_str().unwrap_or_default()).map_err(|e| Error::Format(e.to_string()))?;
                    Ok(crate::crypto::blob_chunk_key(&bytes, &vault_key).ok().map(hex::encode))
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(json!({ "keys": keys }))
        }
        "open_chunk_blob" => {
            let blob = hex::decode(s("blob")?).map_err(|e| Error::Format(e.to_string()))?;
            let plain = crate::crypto::open_with_chunk_key(&blob, &key_of(&s("key")?)?)?;
            Ok(json!({ "plain": hex::encode(plain) }))
        }
        "store_probe" => Ok(json!({ "ok": true, "sqlite": crate::store::probe()? })),
        "generate_key" => Ok(json!({ "key": hex::encode(kdf::generate_key()) })),
        #[cfg(not(target_arch = "wasm32"))]
        "file_times" => {
            // Creation time is the birth time where the file system keeps one (APFS, NTFS);
            // either is null when unavailable or before 1970.
            let meta = crate::fsx::metadata(s("path")?)?;
            let ms = |t: std::io::Result<crate::time::SystemTime>| {
                t.ok()
                    .and_then(|t| t.duration_since(crate::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64)
            };
            Ok(json!({ "modified": ms(meta.modified()), "created": ms(meta.created()) }))
        }
        "phash_file" => {
            let h = crate::phash::hash_file(&s("path")?)?;
            Ok(json!({ "hash": format!("{:016x}", h.hash), "w": h.width, "h": h.height }))
        }
        "phash_compare" => {
            let c = crate::phash::compare_files(&s("a")?, &s("b")?)?;
            Ok(json!({ "correlation": c.correlation, "rms": c.rms_difference, "pixel": c.pixel_correlation, "close": c.close_fraction, "aspect": c.aspect_difference }))
        }
        "image_size" => {
            use std::io::Read;
            let mut prefix = Vec::new();
            crate::fsx::File::open(s("path")?)?.take(1 << 20).read_to_end(&mut prefix)?;
            let size = crate::phash::image_size(&prefix);
            Ok(json!({ "w": size.map(|s| s.0), "h": size.map(|s| s.1) }))
        }
        "phash_group" => {
            let hashes = a["hashes"]
                .as_array()
                .ok_or_else(|| Error::Format("missing hashes".into()))?
                .iter()
                .map(|v| v.as_str().and_then(|s| u64::from_str_radix(s, 16).ok()).ok_or_else(|| Error::Format("bad hash".into())))
                .collect::<Result<Vec<_>>>()?;
            let max = a["max_distance"].as_u64().unwrap_or(6) as u32;
            Ok(json!({ "groups": crate::phash::group_similar(&hashes, max) }))
        }
        #[cfg(not(target_arch = "wasm32"))]
        "mirror_seal" => {
            let sealed = crate::mirror::seal_config(&key_of(&s("key")?)?, s("json")?.as_bytes());
            Ok(json!({ "sealed_hex": hex::encode(sealed) }))
        }
        #[cfg(not(target_arch = "wasm32"))]
        "mirror_open" => {
            let sealed = hex::decode(s("sealed_hex")?).map_err(|e| Error::Format(e.to_string()))?;
            let plain = crate::mirror::open_config(&key_of(&s("key")?)?, &sealed)?;
            Ok(json!({ "json": String::from_utf8(plain).map_err(|_| Error::Format("the mirror settings are not text".into()))? }))
        }
        #[cfg(not(target_arch = "wasm32"))]
        "mirror_id" => {
            let config: crate::mirror::S3Config = serde_json::from_value(a["s3"].clone())?;
            Ok(json!({ "id": config.mirror_id() }))
        }
        #[cfg(not(target_arch = "wasm32"))]
        "mirror_frontier" => {
            let config: crate::mirror::S3Config = serde_json::from_value(a["s3"].clone())?;
            Ok(match crate::mirror::frontier(&crate::mirror::s3::S3Target::new(config.clone())?, &config, &s("vault_id")?, a["scope"].as_str())? {
                Some(head) => json!({ "head": head.n, "root": head.root, "indexes": head.indexes }),
                None => json!({ "head": null, "indexes": {} }),
            })
        }
        #[cfg(not(target_arch = "wasm32"))]
        "mirror_test" => {
            let config: crate::mirror::S3Config = serde_json::from_value(a["s3"].clone())?;
            Ok(json!({ "head": crate::mirror::test_connection(&crate::mirror::s3::S3Target::new(config.clone())?, &config, &s("vault_id")?, a["scope"].as_str())? }))
        }
        "set_conserve" => {
            crate::power::set_conserve(a["enabled"].as_bool().unwrap_or(false));
            Ok(json!({}))
        }
        "is_system_item" => Ok(json!({
            "system": crate::system_items::is_system_item(&s("name")?, a["is_dir"].as_bool().unwrap_or(false)),
        })),
        other => Err(Error::Format(format!("unknown static method {other}"))),
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub extern "C" fn bunkerli_static(method: *const c_char, args: *const c_char) -> *mut c_char {
    let (method, args) = (text(method).map(str::to_owned), text(args).map(str::to_owned));
    guarded(move || static_call(&method?, &serde_json::from_str(&args?)?))
}

#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub extern "C" fn bunkerli_call(handle_id: u64, method: *const c_char, args: *const c_char) -> *mut c_char {
    let (method, args) = (text(method).map(str::to_owned), text(args).map(str::to_owned));
    guarded(move || dispatch(handle(handle_id)?, &method?, serde_json::from_str(&args?)?))
}

/// Threads that run the [bunkerli_call_async] calls that are not reads of small files (listings,
/// lookups: a few at a time, each a handful of quick requests). Reads of small files, the
/// hundreds a photo grid asks for, run as futures on the network runtime and take no thread
/// while they wait.
const BLOCKING_THREADS: usize = 8;

/// Calls that each get a thread of their own instead of one of [BLOCKING_THREADS]: long uploads,
/// where how many run at once is the caller's to decide (the importer's worker count), and
/// which must not keep listings and lookups waiting for a free thread.
const OWN_THREAD_METHODS: &[&str] = &[
    "offline_plan", "cache_blobs", "offline_cache_file", "batch_upload_files", "mirror_run", "read_file",
    "read_small_files", "read_small_files_bytes", "phash_vault_file",
    "compare_vault_files", "image_size_vault_file",
];

type Job = Box<dyn FnOnce() + Send>;

fn async_pool() -> &'static Sender<Job> {
    static POOL: OnceLock<Sender<Job>> = OnceLock::new();
    POOL.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..BLOCKING_THREADS {
            let rx = rx.clone();
            std::thread::spawn(move || {
                loop {
                    let job = rx.lock().unwrap().recv();
                    match job {
                        Ok(job) => job(),
                        Err(_) => break,
                    }
                }
            });
        }
        tx
    })
}

fn spawn_network_call(method: Result<String>, args: Result<String>, id: u64, port: i64) {
    crate::blobs::runtime().spawn(async move {
        let result: Result<Value> = async {
            crate::network::bridge(&method?, serde_json::from_str(&args?)?).await
        }.await;
        crate::dart_port::post(port, id as i64, &reply_json(result));
    });
}

/// Process-wide networking, available before a vault engine has been opened.
#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub extern "C" fn bunkerli_network_call_async(
    method: *const c_char,
    args: *const c_char,
    id: u64,
    port: i64,
) {
    spawn_network_call(text(method).map(str::to_owned), text(args).map(str::to_owned), id, port);
}

/// [bunkerli_call] that returns at once: the call runs on one of a fixed set of native threads and
/// `[id, reply]` is posted to the Dart port `port` when it is done, `reply` being the text
/// [bunkerli_call] would have returned (see [crate::dart_port]; [bunkerli_set_dart_post] first). This
/// is what lets a host with a limited number of threads that may run its own code (Dart's
/// isolates) keep hundreds of network reads in flight without parking one of them on each.
///
/// The reply is posted exactly once per call. A port closed meanwhile (the isolate was restarted)
/// just drops it, where a callback into that isolate would crash.
#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub extern "C" fn bunkerli_call_async(
    handle_id: u64,
    method: *const c_char,
    args: *const c_char,
    id: u64,
    port: i64,
) {
    let (method, args) = (text(method).map(str::to_owned), text(args).map(str::to_owned));
    if matches!(method.as_deref(), Ok(m) if m.starts_with("network_")) {
        spawn_network_call(method, args, id, port);
        return;
    }
    let network_context = args.as_ref().ok().and_then(|text| serde_json::from_str::<Value>(text).ok())
        .filter(|args| args["network_key"].is_string())
        .map(|args| crate::network::context(args["network_key"].as_str(), crate::network::Priority::parse(args["network_priority"].as_u64())).with_log_tag(args["catchup_tag"].as_str()));
    let small_read = matches!(method.as_deref(), Ok("read_file"))
        && args
            .as_ref()
            .ok()
            .and_then(|a| serde_json::from_str::<Value>(a).ok())
            .is_some_and(|a| a["small"].as_bool() == Some(true));
    if small_read {
        spawn_network_read(handle_id, args, id, port, network_context, |h, a, op| {
            Box::pin(async move {
                let field = |k: &str| a[k].as_str().map(str::to_string).ok_or_else(|| Error::Format(format!("missing {k}")));
                let stats = h.engine.read_small_file_to(&field("hash")?, &PathBuf::from(field("target")?), &op).await?;
                Ok(read_stats_json(&stats))
            })
        });
        return;
    }
    if matches!(method.as_deref(), Ok("prefetch_manifest")) {
        spawn_network_read(handle_id, args, id, port, network_context, |h, a, op| {
            Box::pin(async move {
                let field = |k: &str| a[k].as_str().ok_or_else(|| Error::Format(format!("missing {k}")));
                h.engine.prefetch_manifest(field("hash")?, &PathBuf::from(field("target")?), &op).await?;
                Ok(json!({}))
            })
        });
        return;
    }
    let own_thread = matches!(method.as_deref(), Ok(m) if OWN_THREAD_METHODS.contains(&m));
    let job: Job = Box::new(move || {
        let _network_context = network_context;
        let reply = guarded(move || dispatch(handle(handle_id)?, &method?, serde_json::from_str(&args?)?));
        post_reply(port, id, reply);
    });
    if own_thread {
        std::thread::spawn(job);
    } else {
        let _ = async_pool().send(job);
    }
}

/// Chunks and encrypts the files named in `a["paths"]` with a small worker pool pulling from one
/// shared queue rather than one at a time: `Batch` is internally thread-safe (its upload buffer
/// and tree edits are all Mutex-guarded), so with several files in flight one file's network
/// upload, triggered when its chunks fill the shared UploadBatch, overlaps with another file's
/// CPU-bound chunking. With [Ingest::Hash] nothing is staged and only the hashes come back.
fn ingest_files(b: &Batch, a: &Value, op: &Op, mode: Ingest) -> Result<Vec<Value>> {
    let paths: Vec<PathBuf> = a["paths"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|p| PathBuf::from(p.as_str().unwrap_or_default()))
        .collect();
    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let results: Vec<Mutex<Option<Result<FileAdded>>>> = paths.iter().map(|_| Mutex::new(None)).collect();
    let workers = if paths.is_empty() { 0 } else { file_worker_count().min(paths.len()) };
    let start = crate::time::Instant::now();
    let network_context = crate::network::current();
    crate::threads::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                    let _network = crate::network::enter(network_context.clone());
                    loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= paths.len() || failed.load(Ordering::Relaxed) {
                    break;
                }
                let added = b.ingest_file(&paths[i], op, mode);
                if added.is_err() {
                    failed.store(true, Ordering::Relaxed);
                }
                *results[i].lock().unwrap() = Some(added);
                }
            });
        }
    });
    let mut files = Vec::with_capacity(paths.len());
    let mut bytes = 0u64;
    for (i, r) in results.into_iter().enumerate() {
        let Some(added) = r.into_inner().unwrap() else { continue };
        let added = match added {
            Ok(added) => added,
            Err(e) => {
                if mode != Ingest::Hash && !matches!(e, Error::Cancelled) {
                    log::warn!(
                        "{} of {} file(s) failed after {:.1}s at {}: {e}",
                        if mode == Ingest::Send { "uploading" } else { "staging" },
                        paths.len(),
                        start.elapsed().as_secs_f64(),
                        paths[i].file_name().map(|n| n.to_string_lossy()).unwrap_or_default(),
                    );
                }
                return Err(e);
            }
        };
        bytes += added.size;
        files.push(json!({ "hash": added.hash, "size": added.size }));
    }
    if mode == Ingest::Send {
        let secs = start.elapsed().as_secs_f64();
        log::debug!(
            "uploaded {} file(s), {:.2} MB, in {secs:.1}s ({:.2} MB/s) with {workers} thread(s)",
            files.len(),
            bytes as f64 / 1_000_000.0,
            bytes as f64 / secs.max(0.001) / 1_000_000.0,
        );
    }
    Ok(files)
}

/// Runs `work` (a read that is a future, such as a small file or a manifest) as a task on the
/// network runtime and posts its reply when it is done, as [bunkerli_call_async] does. Nothing waits
/// on a thread: it is cancelled by dropping it (see [Engine::read_small_file_to]). A second task
/// waits for the first so that a panic in it still gets an answer.
fn spawn_network_read(
    handle_id: u64,
    args: Result<String>,
    id: u64,
    port: i64,
    context: Option<crate::network::Context>,
    work: fn(Arc<Handle>, Value, Arc<Op>) -> std::pin::Pin<Box<dyn Future<Output = Result<Value>> + Send>>,
) {
    let runtime = crate::blobs::runtime();
    let read = runtime.spawn(async move {
        let result: Result<Value> = async {
            let h = handle(handle_id)?;
            let a: Value = serde_json::from_str(&args?)?;
            let op = a["op"].as_u64().and_then(|op| h.ops.lock().unwrap().get(&op).cloned()).unwrap_or_default();
            let context = context.unwrap_or_else(|| crate::network::context(a["network_key"].as_str(), crate::network::Priority::parse(a["network_priority"].as_u64())).with_log_tag(a["catchup_tag"].as_str()));
            crate::network::scope(context, work(h, a, op)).await
        }
        .await;
        reply_json(result)
    });
    runtime.spawn(async move {
        let json = read.await.unwrap_or_else(|_| reply_json(Err(Error::Io("internal panic".into()))));
        crate::dart_port::post(port, id as i64, &json);
    });
}

pub(crate) fn dispatch(h: Arc<Handle>, method: &str, a: Value) -> Result<Value> {
    let default_priority = match method {
        "send_blobs" | "push_upload" | "batch_flush" | "batch_upload_files" | "batch_add_files" | "add_files" => 1,
        _ => 0,
    };
    let context = crate::network::context(a["network_key"].as_str(), crate::network::Priority::parse(Some(a["network_priority"].as_u64().unwrap_or(default_priority)))).with_log_tag(a["catchup_tag"].as_str());
    let _network = crate::network::enter(context);
    let opt = |k: &str| a[k].as_str().map(str::to_string);
    let req = |k: &str| opt(k).ok_or_else(|| Error::Format(format!("missing {k}")));
    let op = || -> Arc<Op> {
        a["op"].as_u64().and_then(|id| h.ops.lock().unwrap().get(&id).cloned()).unwrap_or_default()
    };
    let _read_scope = crate::vault::enter_read_op(op());
    let batch = || -> Result<Arc<Batch>> {
        let id = a["batch"].as_u64().unwrap_or(0);
        h.batches.lock().unwrap().get(&id).cloned().ok_or_else(|| Error::Format(format!("no batch {id}")))
    };
    let path_of = |v: &Value| -> Vec<String> { v.as_array().map(|p| p.iter().filter_map(|s| s.as_str().map(str::to_string)).collect()).unwrap_or_default() };


    match method {
        "draft_apply" | "apply_edits_cas" | "rebase" | "push_prepare" | "push_upload" | "item_changes" | "encrypt_file_local" | "local_blobs_pending"
        | "send_blobs" | "local_blobs_missing" | "local_blobs_delete" | "local_gc" | "node_cache_trim" => {
            let store = h.store.as_ref().ok_or_else(|| Error::Format("this engine was opened without a store_dir".into()))?;
            let ctx = crate::primitives::Ctx { engine: &h.engine, store, blob_dir: h.blob_dir.as_deref() };
            use crate::primitives as p;
            match method {
                "draft_apply" => p::draft_apply(&ctx, &a),
                "apply_edits_cas" => p::apply_edits(&ctx, &a),
                "rebase" => p::rebase(&ctx, &a),
                "push_prepare" => p::push_prepare(&ctx, &a),
                "push_upload" => p::push_upload(&ctx, &a),
                "item_changes" => p::item_changes(&ctx, &a),
                "encrypt_file_local" => p::encrypt_file_local(&ctx, &a),
                "local_blobs_pending" => p::local_blobs_pending(&ctx, &a),
                "send_blobs" => p::send_blobs(&ctx, &a),
                "local_blobs_missing" => p::local_blobs_missing(&ctx, &a),
                "local_blobs_delete" => p::local_blobs_delete(&ctx, &a),
                "local_gc" => p::local_gc(&ctx, &a),
                _ => p::node_cache_trim(&ctx, &a),
            }
        }
        "placeholder_hash" => Ok(json!({ "hash": crate::roots::placeholder::placeholder_hash(&req("op")?, &path_of(&a["path"])) })),
        "offline_plan" => {
            let paths = a["paths"].as_array().ok_or_else(|| Error::Format("missing paths".into()))?.iter().map(path_of).collect::<Vec<_>>();
            let plan = h.engine.offline_plan(&req("root")?, &paths, &op())?;
            Ok(json!({"files": plan.files.iter().map(|f| f.as_ref().map(|entries| entries.iter().map(entry_json).collect::<Vec<_>>())).collect::<Vec<_>>(), "metadata": plan.metadata}))
        }
        "cache_blobs" | "offline_cache_file" => {
            let dir = PathBuf::from(req("dir")?);
            let sizes = if method == "cache_blobs" {
                let hashes = a["hashes"].as_array().ok_or_else(|| Error::Format("missing hashes".into()))?.iter()
                    .map(|v| v.as_str().map(str::to_owned).ok_or_else(|| Error::Format("invalid hash".into()))).collect::<Result<Vec<_>>>()?;
                h.engine.cache_blobs(&hashes, &dir, &op())?
            } else { h.engine.offline_cache_file(&req("hash")?, &dir, &op())? };
            Ok(json!({"blobs": sizes.iter().map(|(hash, size)| json!({"hash": hash, "size": size})).collect::<Vec<_>>()}))
        }
        "read_dir" => {
            let entries = h.engine.read_dir(&req("root")?)?;
            Ok(json!({ "entries": entries.iter().map(entry_json).collect::<Vec<_>>() }))
        }
        "read_dir_leaves" => {
            let root = req("root")?;
            let known: std::collections::HashSet<String> =
                a["known"].as_array().map(|k| k.iter().filter_map(|h| h.as_str().map(str::to_string)).collect()).unwrap_or_default();
            let leaves = h.engine.read_dir_leaves(&root, &known)?;
            let mut out = Vec::new();
            for (hash, bytes) in &leaves {
                out.extend_from_slice(&hex::decode(hash).map_err(|_| Error::Format(format!("{hash} is not a hash")))?);
                match bytes {
                    Some(b) => {
                        out.extend_from_slice(&(b.len() as u32).to_be_bytes());
                        out.extend_from_slice(b);
                    }
                    None => out.extend_from_slice(&u32::MAX.to_be_bytes()),
                }
            }
            let len = out.len();
            Ok(json!({ "buffer": put_buffer(out), "len": len, "leaves": leaves.len(), "count": h.engine.dir_count(&root)? }))
        }
        "dir_count" => Ok(json!({ "count": h.engine.dir_count(&req("root")?)? })),
        "dir_lookup" => Ok(json!({ "entry": h.engine.dir_lookup(&req("root")?, &req("name")?)?.as_ref().map(entry_json) })),
        "lookup_path" => Ok(json!({ "entry": h.engine.lookup_path(&req("root")?, &path_of(&a["path"]))?.as_ref().map(entry_json) })),
        "read_manifest" => {
            let m = h.engine.read_manifest(&req("hash")?)?;
            Ok(json!({ "chunks": m.chunks, "size": m.size }))
        }
        "tree_diff" => {
            let changes = h.engine.tree_diff(opt("old").as_deref(), opt("new").as_deref())?;
            Ok(json!({ "changes": changes.iter().map(|c| json!({
                "path": c.path,
                "kind": match c.kind { ChangeKind::Added => "added", ChangeKind::Removed => "removed", ChangeKind::Modified => "modified" },
                "old": c.old.as_ref().map(entry_json),
                "new": c.new.as_ref().map(entry_json),
            })).collect::<Vec<_>>() }))
        }
        "fork_merge" => {
            let m = crate::conflict::fork::merge_trees(&h.engine, &req("device")?, &req("ancestor")?, &req("base")?, &req("other")?)?;
            Ok(json!({ "root": m.merged_root, "conflicts": m.conflict_count, "index_conflicts": m.index_conflicts }))
        }
        "tree_diff_size" => {
            let skip: Vec<String> = path_of(&a["skip"]);
            let limit = a["limit"].as_u64().unwrap_or(u64::MAX) as usize;
            let size = h.engine.tree_diff_size(opt("old").as_deref(), opt("new").as_deref(), limit, &skip)?;
            Ok(json!({ "size": size }))
        }
        "subtree_stats" => {
            let (files, bytes) = h.engine.subtree_stats(&req("root")?, &op())?;
            Ok(json!({ "files": files, "bytes": bytes }))
        }
        #[cfg(not(target_arch = "wasm32"))]
        "mirror_run" => {
            let s3: crate::mirror::S3Config = serde_json::from_value(a["s3"].clone())?;
            let vault_id = req("vault_id")?;
            let scope = a["scope"].as_str().filter(|scope| !scope.is_empty());
            let server = Arc::new(crate::mirror::server::HttpServer::new(&req("server_url")?, &vault_id, &req("token")?, &s3.scoped_id(scope))?);
            let target = Arc::new(crate::mirror::s3::S3Target::new(s3.clone())?);
            let layout = crate::mirror::layout_for(&s3, &vault_id, scope)?;
            let mut params = crate::mirror::run::Params::new(&req("holder")?);
            params.index_names = path_of(&a["index_names"]);
            params.deletions_index = opt("deletions_index");
            params.account_doc = opt("account_doc").map(String::into_bytes);
            if let Some(size) = a["pack_size"].as_u64() {
                params.pack_size = size as usize;
            }
            if let Some(dir) = opt("cache_dir").map(PathBuf::from) {
                let shared = dir.join(format!("{}.packs", s3.scoped_id(None)));
                if let Err(e) = crate::mirror::packs::PackIndex::adopt(&dir.join(format!("{}.packs", s3.scoped_id(scope))), &shared, true) {
                    log::warn!("could not fold this scope's pack cache into the shared one: {e}");
                }
                params.pack_cache = Some(shared);
                params.open_cache = Some(dir.join(format!("{}.open", s3.scoped_id(scope))));
            }
            let outcome = crate::mirror::run::run(&*server, server.clone(), target, &layout, h.engine.vault().clone(), op(), &params)?;
            use crate::mirror::run::Outcome;
            Ok(match outcome {
                Outcome::UpToDate => json!({ "outcome": "up_to_date" }),
                Outcome::Busy { retry_after } => json!({ "outcome": "busy", "retry_after_ms": retry_after.as_millis() as u64 }),
                Outcome::Copied(c) => json!({
                    "outcome": "copied", "commits": c.commits, "blobs": c.blobs, "bytes": c.bytes, "found": c.found, "head": c.head,
                    "verified": c.verified, "unverified": c.unverified,
                }),
            })
        }
        "find_duplicates" => {
            let skip: Vec<String> = path_of(&a["skip"]);
            let groups = h.engine.find_duplicates(&req("root")?, &path_of(&a["base"]), &skip, &op())?;
            Ok(json!({ "groups": groups.iter().map(|g| json!({ "hash": g.hash, "size": g.size, "paths": g.paths })).collect::<Vec<_>>() }))
        }
        "files_by_content" => {
            let skip: Vec<String> = path_of(&a["skip"]);
            let groups = h.engine.files_by_content(&req("root")?, &path_of(&a["base"]), &skip, &op())?;
            Ok(json!({ "groups": groups.iter().map(|g| json!({ "hash": g.hash, "size": g.size, "paths": g.paths })).collect::<Vec<_>>() }))
        }
        "index_scan" => {
            let limit = a["limit"].as_u64().unwrap_or(50).clamp(1, 1000) as usize;
            let records = h.engine.index_scan(&req("root")?, opt("after").as_deref(), limit)?;
            Ok(json!({ "records": records }))
        }
        "index_get" => Ok(json!({ "record": h.engine.index_get(&req("root")?, &req("key")?)? })),
        "photo_index_read" => {
            let records = h.engine.photo_index_read(&req("root")?)?;
            Ok(json!({ "records": records.iter().map(photo_index::record_to_json).collect::<Vec<_>>() }))
        }
        "photo_index_diff" => {
            let changes = h.engine.photo_index_diff(opt("old").as_deref(), opt("new").as_deref())?;
            Ok(json!({ "changes": changes.iter().map(|c| json!({
                "old": c.old.as_ref().map(photo_index::record_to_json),
                "new": c.new.as_ref().map(photo_index::record_to_json),
            })).collect::<Vec<_>>() }))
        }
        "read_file" => {
            let manifest = opt("manifest").map(PathBuf::from);
            let s = h.engine.read_file_to_cached(&req("hash")?, &PathBuf::from(req("target")?), manifest.as_deref(), &op())?;
            Ok(read_stats_json(&s))
        }
        "read_small_files" => {
            let files = a["files"]
                .as_array()
                .ok_or_else(|| Error::Format("missing files".into()))?
                .iter()
                .map(|file| {
                    let hash = file["hash"]
                        .as_str()
                        .ok_or_else(|| Error::Format("missing hash".into()))?;
                    let target = file["target"]
                        .as_str()
                        .ok_or_else(|| Error::Format("missing target".into()))?;
                    Ok((hash.to_string(), PathBuf::from(target)))
                })
                .collect::<Result<Vec<_>>>()?;
            h.engine.read_small_files_to(&files, &op())?;
            Ok(json!({}))
        }
        "phash_vault_file" => {
            let r = h.engine.phash_vault_file(&req("hash")?, &op())?;
            Ok(json!({ "hash": format!("{:016x}", r.hash), "w": r.width, "h": r.height }))
        }
        "compare_vault_files" => {
            let c = h.engine.compare_vault_files(&req("a")?, &req("b")?, &op())?;
            Ok(json!({ "correlation": c.correlation, "rms": c.rms_difference, "pixel": c.pixel_correlation, "close": c.close_fraction, "aspect": c.aspect_difference }))
        }
        "image_size_vault_file" => {
            let size = h.engine.image_size_vault_file(&req("hash")?, &op())?;
            Ok(json!({ "w": size.map(|s| s.0), "h": size.map(|s| s.1) }))
        }
        "read_small_files_bytes" => {
            let hashes = a["hashes"]
                .as_array()
                .ok_or_else(|| Error::Format("missing hashes".into()))?
                .iter()
                .map(|hash| hash.as_str().map(str::to_string).ok_or_else(|| Error::Format("missing hash".into())))
                .collect::<Result<Vec<_>>>()?;
            let files = h.engine.read_small_files_bytes(&hashes, &op())?;
            let mut out = Vec::with_capacity(files.iter().map(|f| f.len() + 4).sum());
            for file in &files {
                out.extend_from_slice(&(file.len() as u32).to_be_bytes());
                out.extend_from_slice(file);
            }
            Ok(json!({ "buffer": put_buffer(out), "count": files.len() }))
        }
        "read_chunk" => {
            let size = h.engine.read_chunk_to(&req("hash")?, &PathBuf::from(req("target")?), &op())?;
            Ok(json!({ "size": size }))
        }
        "batch_open" => {
            let id = next_id();
            h.batches.lock().unwrap().insert(id, Arc::new(h.engine.batch()));
            Ok(json!({ "batch": id }))
        }
        "batch_close" => {
            h.batches.lock().unwrap().remove(&a["batch"].as_u64().unwrap_or(0));
            Ok(json!({}))
        }
        "batch_flush" => {
            let s = batch()?.flush()?;
            Ok(json!({ "uploaded": s.uploaded, "deduped": s.deduped }))
        }
        "batch_add_files" => {
            let b = batch()?;
            Ok(json!({ "files": ingest_files(&b, &a, &op(), Ingest::Stage)? }))
        }
        "batch_upload_files" => {
            let b = batch()?;
            Ok(json!({ "files": ingest_files(&b, &a, &op(), Ingest::Send)? }))
        }
        "hash_files" => Ok(json!({ "files": ingest_files(&h.engine.batch(), &a, &op(), Ingest::Hash)? })),
        "batch_add_directory" => {
            let entries: Vec<TreeEntry> = serde_json::from_value(a["entries"].clone())?;
            let r = batch()?.add_directory(entries)?;
            Ok(json!({ "hash": r.hash, "count": r.count }))
        }
        "batch_set_entries" => {
            let entries = a["entries"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|e| Ok(PathEntry { path: path_of(&e["path"]), entry: serde_json::from_value(e["entry"].clone())? }))
                .collect::<Result<Vec<_>>>()?;
            let root = batch()?.set_entries(opt("root").as_deref(), entries, a["keep_ids"].as_bool().unwrap_or(true))?;
            Ok(json!({ "root": root }))
        }
        "batch_remove_entries" => {
            let paths = a["paths"].as_array().cloned().unwrap_or_default().iter().map(path_of).collect();
            Ok(json!({ "root": batch()?.remove_entries(opt("root").as_deref(), paths)? }))
        }
        "batch_lookup" => {
            let e = batch()?.lookup_entry(opt("root").as_deref(), &path_of(&a["path"]))?;
            Ok(json!({ "entry": e.as_ref().map(entry_json) }))
        }
        "batch_apply_edits" => {
            let edits = a["edits"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|e| {
                    Ok(DirEdit {
                        name: e["name"].as_str().unwrap_or_default().to_string(),
                        entry: if e["entry"].is_null() { None } else { Some(serde_json::from_value(e["entry"].clone())?) },
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            let r = batch()?.apply_edits(opt("root").as_deref(), edits, a["keep_ids"].as_bool().unwrap_or(true))?;
            Ok(json!({ "hash": r.hash, "count": r.count }))
        }
        "batch_index_apply" => {
            let edits = a["edits"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|e| {
                    let key = e["key"].as_str().unwrap_or_default().to_string();
                    let entry = if e["value"].is_null() { None } else { Some(IndexRecord { k: key.clone(), v: e["value"].clone() }) };
                    Ok(DirEdit { name: key, entry })
                })
                .collect::<Result<Vec<_>>>()?;
            let r = batch()?.index_apply(opt("root").as_deref(), edits)?;
            Ok(json!({ "hash": r.hash, "count": r.count }))
        }
        "batch_photo_index_edit" => {
            let ops = a["ops"].as_array().cloned().unwrap_or_default().iter().map(photo_index::op_from_json).collect::<Result<Vec<_>>>()?;
            let r = batch()?.photo_index_edit(opt("root").as_deref(), &path_of(&a["path"]), ops)?;
            Ok(json!({
                "root": r.root,
                "changed": r.changed,
                "skipped": r.outcome.skipped,
                "conflicts": r.outcome.conflicts.iter().map(photo_index::conflict_to_json).collect::<Vec<_>>(),
            }))
        }
        "batch_photo_index_merge" => {
            let (merged, conflicts) =
                batch()?.photo_index_merge(opt("ancestor").as_deref(), opt("base").as_deref(), opt("other").as_deref())?;
            Ok(json!({ "hash": merged.hash, "count": merged.count, "conflicts": conflicts }))
        }
        other => Err(Error::Format(format!("unknown method {other}"))),
    }
}
