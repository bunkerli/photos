//! The C ABI's methods beyond the whole flow in `ffi.rs`: the static ones, the reads and edits a
//! handle offers, binary buffers, and the calls that answer on a Dart port.

mod common;
#[allow(dead_code)]
mod s3;

use std::collections::BTreeMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::serve;
use bunkerli_core::ffi::*;
use serde_json::{Value, json};

fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}

fn take(p: *mut c_char) -> Value {
    let v: Value = serde_json::from_str(unsafe { CStr::from_ptr(p) }.to_str().unwrap()).unwrap();
    bunkerli_free_string(p);
    v
}

fn call(handle: u64, method: &str, args: Value) -> Value {
    take(bunkerli_call(handle, c(method).as_ptr(), c(&args.to_string()).as_ptr()))
}

fn stat(method: &str, args: Value) -> Value {
    take(bunkerli_static(c(method).as_ptr(), c(&args.to_string()).as_ptr()))
}

fn ok(v: Value) -> Value {
    assert!(v.get("error").is_none(), "unexpected error: {v}");
    v["ok"].clone()
}

fn error(v: Value) -> String {
    let message = v["error"]["message"].as_str().unwrap_or_else(|| panic!("expected an error: {v}"));
    message.strip_prefix("format error: ").unwrap_or(message).to_string()
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bunkerli_ffi_methods_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn open_with(url: &str, store_dir: Option<&Path>) -> u64 {
    let mut config = json!({ "server_url": url, "vault_id": "test-vault", "key": hex::encode([5u8; 32]) });
    if let Some(dir) = store_dir {
        config["store_dir"] = json!(dir);
    }
    ok(take(bunkerli_open(c(&config.to_string()).as_ptr())))["handle"].as_u64().unwrap()
}

fn png(path: &Path, w: u32, h: u32, shift: u32) {
    image::RgbImage::from_fn(w, h, |x, y| image::Rgb([((x + shift) * 7 % 256) as u8, (y * 5 % 256) as u8, ((x + y) % 256) as u8])).save(path).unwrap();
}

fn take_buffer(id: u64) -> Vec<u8> {
    let mut len = 0u64;
    let ptr = bunkerli_buffer_take(id, &mut len);
    assert!(!ptr.is_null());
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len as usize) }.to_vec();
    bunkerli_buffer_free(ptr, len);
    bytes
}

#[test]
fn static_methods_answer_without_a_handle() {
    let dir = temp("static");
    let (a, b, text) = (dir.join("a.png"), dir.join("b.png"), dir.join("t.txt"));
    png(&a, 64, 48, 0);
    png(&b, 64, 48, 1);
    std::fs::write(&text, "not a picture").unwrap();

    let times = ok(stat("file_times", json!({ "path": a })));
    assert!(times["modified"].as_u64().unwrap() > 0);
    let hashed = ok(stat("phash_file", json!({ "path": a })));
    assert_eq!((hashed["w"].as_u64(), hashed["h"].as_u64()), (Some(64), Some(48)));
    let compared = ok(stat("phash_compare", json!({ "a": a, "b": b })));
    assert!(compared["correlation"].as_f64().unwrap() > 0.5);
    assert_eq!(ok(stat("image_size", json!({ "path": b }))), json!({ "w": 64, "h": 48 }));
    assert_eq!(ok(stat("image_size", json!({ "path": text }))), json!({ "w": null, "h": null }));
    let groups = ok(stat("phash_group", json!({ "hashes": ["0", "1", "ffffffffffffffff"], "max_distance": 1 })));
    assert_eq!(groups["groups"].as_array().unwrap().len(), 1);
    assert!(error(stat("phash_group", json!({ "hashes": ["zz"] }))).contains("bad hash"));
    assert!(error(stat("phash_group", json!({}))).contains("missing hashes"));

    let key = hex::encode([9u8; 32]);
    let sealed = ok(stat("mirror_seal", json!({ "key": key, "json": "{\"a\":1}" })))["sealed_hex"].as_str().unwrap().to_string();
    assert_eq!(ok(stat("mirror_open", json!({ "key": key, "sealed_hex": sealed })))["json"], "{\"a\":1}");
    let not_text = ok(stat("mirror_seal", json!({ "key": key, "json": "x" })))["sealed_hex"].as_str().unwrap().to_string();
    assert!(error(stat("mirror_open", json!({ "key": key, "sealed_hex": "zz" }))).contains("Invalid"));
    assert!(stat("mirror_open", json!({ "key": hex::encode([8u8; 32]), "sealed_hex": not_text })).get("error").is_some());

    ok(stat("set_conserve", json!({ "enabled": true })));
    ok(stat("set_conserve", json!({})));
    assert_eq!(ok(stat("is_system_item", json!({ "name": ".DS_Store" })))["system"], true);
    assert_eq!(ok(stat("is_system_item", json!({ "name": "notes", "is_dir": true })))["system"], false);
    assert!(error(stat("teleport", json!({}))).contains("unknown static method teleport"));
    assert!(error(stat("chunk_keys", json!({ "vault_key": key }))).contains("missing headers"));
    assert!(stat("chunk_keys", json!({ "vault_key": key, "headers": ["zz"] })).get("error").is_some());
    assert!(stat("open_chunk_blob", json!({ "key": key, "blob": "zz" })).get("error").is_some());

    assert_eq!(error(take(bunkerli_static(std::ptr::null(), c("{}").as_ptr()))), "null string");
    let bad = [0xffu8, 0];
    assert_eq!(error(take(bunkerli_static(bad.as_ptr() as *const c_char, c("{}").as_ptr()))), "invalid UTF-8");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_reader_without_the_vault_key_opens_blobs_with_their_chunk_keys() {
    let store = Arc::new(Mutex::new(BTreeMap::new()));
    let h = open_with(&serve(store.clone()), None);
    let dir = temp("chunks");
    let file = dir.join("a.txt");
    std::fs::write(&file, "chunk me").unwrap();
    let batch = ok(call(h, "batch_open", json!({})))["batch"].as_u64().unwrap();
    let hash = ok(call(h, "batch_upload_files", json!({ "batch": batch, "paths": [file] })))["files"][0]["hash"].as_str().unwrap().to_string();
    let blob = store.lock().unwrap().iter().find(|(k, _)| k.ends_with(&hash)).map(|(_, v)| v.clone()).unwrap();

    let vault_key = hex::encode([5u8; 32]);
    let keys = ok(stat("chunk_keys", json!({ "vault_key": vault_key, "headers": [hex::encode(&blob), "00"] })))["keys"].clone();
    assert!(keys[1].is_null(), "a header that is not one has no key");
    let open = |key: &Value, blob: &[u8]| hex::decode(ok(stat("open_chunk_blob", json!({ "key": key, "blob": hex::encode(blob) })))["plain"].as_str().unwrap()).unwrap();
    let manifest: Value = serde_json::from_slice(&open(&keys[0], &blob)).unwrap();
    let chunk = manifest["chunks"][0].as_str().unwrap().to_string();
    let chunk_blob = store.lock().unwrap().iter().find(|(k, _)| k.ends_with(&chunk)).map(|(_, v)| v.clone()).unwrap();
    let chunk_key = ok(stat("chunk_keys", json!({ "vault_key": vault_key, "headers": [hex::encode(&chunk_blob)] })))["keys"][0].clone();
    assert_eq!(open(&chunk_key, &chunk_blob), b"chunk me");
    bunkerli_close(h);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn mirror_settings_are_checked_against_the_store() {
    let store = s3::FakeS3::start();
    let s3 = json!({ "endpoint": store.url, "region": "eu", "bucket": "vault", "access_key": "k", "secret_key": "s" });
    let id = ok(stat("mirror_id", json!({ "s3": s3 })))["id"].as_str().unwrap().to_string();
    assert!(!id.is_empty());
    assert_eq!(ok(stat("mirror_frontier", json!({ "s3": s3, "vault_id": "test-vault" }))), json!({ "head": null, "indexes": {} }));
    assert!(ok(stat("mirror_test", json!({ "s3": s3, "vault_id": "test-vault" })))["head"].is_null());
    assert!(stat("mirror_id", json!({ "s3": {} })).get("error").is_some());
}

#[test]
fn a_handle_needs_a_valid_vault_and_a_buffer_is_taken_once() {
    let config = json!({ "server_url": "http://127.0.0.1:1", "vault_id": "../x", "key": hex::encode([5u8; 32]) });
    assert_eq!(error(take(bunkerli_open(c(&config.to_string()).as_ptr()))), "not a valid vault id");
    assert_eq!(error(take(bunkerli_open(std::ptr::null()))), "null string");
    assert!(bunkerli_buffer_take(u64::MAX, std::ptr::null_mut()).is_null());
    bunkerli_buffer_free(std::ptr::null_mut(), 0);
    let h = open_with("http://127.0.0.1:1", None);
    assert!(error(call(h, "teleport", json!({}))).contains("unknown method teleport"));
    assert!(error(call(h, "local_gc", json!({}))).contains("without a store_dir"));
    assert!(error(call(h, "batch_flush", json!({ "batch": 0 }))).contains("no batch 0"));
    bunkerli_close(h);
    assert!(error(call(h, "read_dir", json!({}))).contains("no engine with handle"));
}

#[test]
fn a_handle_reads_searches_and_edits_what_it_wrote() {
    let store = Arc::new(Mutex::new(BTreeMap::new()));
    let url = serve(store);
    let dir = temp("reads");
    let state = dir.join("state");
    std::fs::create_dir_all(&state).unwrap();
    let h = open_with(&url, Some(&state));
    let (a, b, big, twin) = (dir.join("a.png"), dir.join("b.png"), dir.join("big.bin"), dir.join("twin.png"));
    png(&a, 64, 48, 0);
    png(&b, 64, 48, 1);
    std::fs::copy(&a, &twin).unwrap();
    std::fs::write(&big, (0..3_000_000u32).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect::<Vec<u8>>()).unwrap();

    let batch = ok(call(h, "batch_open", json!({})))["batch"].as_u64().unwrap();
    let files = ok(call(h, "batch_upload_files", json!({ "batch": batch, "paths": [a, b, big, twin] })))["files"].clone();
    let hash = |i: usize| files[i]["hash"].as_str().unwrap().to_string();
    let entry = |name: &str, i: usize| json!({ "name": name, "hash": hash(i), "type": "file", "size": files[i]["size"] });
    let entries = json!([
        { "path": ["pics", "a.png"], "entry": entry("a.png", 0) },
        { "path": ["pics", "b.png"], "entry": entry("b.png", 1) },
        { "path": ["big.bin"], "entry": entry("big.bin", 2) },
        { "path": ["copies", "twin.png"], "entry": entry("twin.png", 3) },
    ]);
    let root = ok(call(h, "batch_set_entries", json!({ "batch": batch, "root": null, "entries": entries })))["root"].as_str().unwrap().to_string();
    let found = ok(call(h, "batch_lookup", json!({ "batch": batch, "root": root, "path": ["pics", "a.png"] })))["entry"].clone();
    assert_eq!(found["hash"], hash(0));
    let fewer = ok(call(h, "batch_remove_entries", json!({ "batch": batch, "root": root, "paths": [["copies", "twin.png"]] })))["root"].as_str().unwrap().to_string();
    let edited = ok(call(h, "batch_apply_edits", json!({ "batch": batch, "root": null, "edits": [{ "name": "x.png", "entry": entry("x.png", 1) }, { "name": "gone", "entry": null }] })));
    assert_eq!(edited["count"], 1);
    ok(call(h, "batch_flush", json!({ "batch": batch })));

    let pics = ok(call(h, "lookup_path", json!({ "root": root, "path": ["pics"] })))["entry"]["hash"].as_str().unwrap().to_string();
    let leaves = ok(call(h, "read_dir_leaves", json!({ "root": pics, "known": [] })));
    assert_eq!(leaves["count"].as_u64().unwrap() as usize, ok(call(h, "read_dir", json!({ "root": pics })))["entries"].as_array().unwrap().len());
    assert_eq!(take_buffer(leaves["buffer"].as_u64().unwrap()).len(), leaves["len"].as_u64().unwrap() as usize);

    let manifest = ok(call(h, "read_manifest", json!({ "hash": hash(2) })));
    assert_eq!(manifest["size"], 3_000_000);
    let chunk = manifest["chunks"][0].as_str().unwrap().to_string();
    let chunk_size = ok(call(h, "read_chunk", json!({ "hash": chunk, "target": dir.join("chunk") })))["size"].as_u64().unwrap();
    assert_eq!(std::fs::metadata(dir.join("chunk")).unwrap().len(), chunk_size);

    assert!(ok(call(h, "tree_diff_size", json!({ "old": fewer, "new": root, "skip": ["big.bin"] })))["size"].as_u64().unwrap() > 0);
    assert_eq!(ok(call(h, "subtree_stats", json!({ "root": root })))["files"], 4);
    let dupes = ok(call(h, "find_duplicates", json!({ "root": root, "base": [], "skip": [] })))["groups"].clone();
    assert_eq!(dupes[0]["paths"].as_array().unwrap().len(), 2);
    let by_content = ok(call(h, "files_by_content", json!({ "root": root, "base": [], "skip": ["copies"] })))["groups"].clone();
    assert_eq!(by_content.as_array().unwrap().len(), 3);

    let copies = [dir.join("a.copy"), dir.join("b.copy")];
    ok(call(h, "read_small_files", json!({ "files": [{ "hash": hash(0), "target": copies[0] }, { "hash": hash(1), "target": copies[1] }] })));
    assert_eq!(std::fs::read(&copies[0]).unwrap(), std::fs::read(&a).unwrap());
    assert!(error(call(h, "read_small_files", json!({ "files": [{ "hash": hash(0) }] }))).contains("missing target"));
    assert!(error(call(h, "read_small_files", json!({ "files": [{}] }))).contains("missing hash"));
    assert!(error(call(h, "read_small_files", json!({}))).contains("missing files"));
    let bytes = ok(call(h, "read_small_files_bytes", json!({ "hashes": [hash(0), hash(1)] })));
    assert_eq!(bytes["count"], 2);
    let buffer = take_buffer(bytes["buffer"].as_u64().unwrap());
    assert_eq!(u32::from_be_bytes(buffer[..4].try_into().unwrap()) as u64, files[0]["size"].as_u64().unwrap());
    assert!(error(call(h, "read_small_files_bytes", json!({ "hashes": [1] }))).contains("missing hash"));
    assert!(error(call(h, "read_small_files_bytes", json!({}))).contains("missing hashes"));

    assert_eq!(ok(call(h, "phash_vault_file", json!({ "hash": hash(0) })))["w"], 64);
    assert!(ok(call(h, "compare_vault_files", json!({ "a": hash(0), "b": hash(1) })))["correlation"].as_f64().unwrap() > 0.5);
    assert_eq!(ok(call(h, "image_size_vault_file", json!({ "hash": hash(1) }))), json!({ "w": 64, "h": 48 }));

    let plan = ok(call(h, "offline_plan", json!({ "root": root, "paths": [["pics"], ["nowhere"]] })));
    assert_eq!(plan["files"][0].as_array().unwrap().len(), 2);
    assert!(error(call(h, "offline_plan", json!({ "root": root }))).contains("missing paths"));
    let cache = dir.join("cache");
    let cached = ok(call(h, "cache_blobs", json!({ "dir": cache, "hashes": [hash(0)] })))["blobs"].clone();
    assert_eq!(cached[0]["hash"], hash(0));
    assert!(!ok(call(h, "offline_cache_file", json!({ "dir": cache, "hash": hash(2) })))["blobs"].as_array().unwrap().is_empty());
    assert!(error(call(h, "cache_blobs", json!({ "dir": cache, "hashes": [1] }))).contains("invalid hash"));
    assert!(error(call(h, "cache_blobs", json!({ "dir": cache }))).contains("missing hashes"));

    let ib = ok(call(h, "batch_open", json!({})))["batch"].as_u64().unwrap();
    let index = ok(call(h, "batch_index_apply", json!({ "batch": ib, "root": null, "edits": [{ "key": "k1", "value": { "n": 1 } }, { "key": "k2", "value": { "n": 2 } }, { "key": "k3", "value": null }] })));
    let index_root = index["hash"].as_str().unwrap().to_string();
    let record = json!({ "key": "p1", "taken": 1_700_000_000_000u64 });
    let photos = ok(call(h, "batch_photo_index_edit", json!({ "batch": ib, "root": null, "path": ["photos"], "ops": [{ "op": "create", "record": record }] })));
    let photo_root = photos["root"].as_str().unwrap().to_string();
    ok(call(h, "batch_flush", json!({ "batch": ib })));
    assert_eq!(ok(call(h, "index_scan", json!({ "root": index_root, "limit": 1 })))["records"].as_array().unwrap().len(), 1);
    assert_eq!(ok(call(h, "index_scan", json!({ "root": index_root, "after": "k1" })))["records"].as_array().unwrap().len(), 1);
    let photo_index_root = ok(call(h, "lookup_path", json!({ "root": photo_root, "path": ["photos"] })))["entry"]["hash"].as_str().unwrap().to_string();
    let merged = ok(call(h, "batch_photo_index_merge", json!({ "batch": ib, "ancestor": null, "base": photo_index_root, "other": null })));
    assert_eq!(merged["count"], 1);
    let records = ok(call(h, "photo_index_read", json!({ "root": photo_index_root })))["records"].clone();
    assert_eq!(records[0]["key"], "p1");
    let changes = ok(call(h, "photo_index_diff", json!({ "old": null, "new": photo_index_root })))["changes"].clone();
    assert!(changes[0]["old"].is_null());

    let fork = ok(call(h, "fork_merge", json!({ "device": "a", "ancestor": fewer, "base": root, "other": fewer })));
    assert_eq!(fork["root"], root);

    let local = dir.join("local.txt");
    std::fs::write(&local, "local first").unwrap();
    let encrypted = ok(call(h, "encrypt_file_local", json!({ "path": local, "op": "op-1" })));
    let blobs: Vec<String> = encrypted["blobs"].as_array().unwrap().iter().map(|b| b["hash"].as_str().unwrap().to_string()).collect();
    assert_eq!(ok(call(h, "local_blobs_pending", json!({ "ops": ["op-1"] })))["items"].as_array().unwrap().len(), blobs.len());
    assert_eq!(ok(call(h, "send_blobs", json!({ "hashes": blobs })))["sent"], blobs.len());
    assert_eq!(ok(call(h, "local_blobs_missing", json!({ "ops": ["op-1"] })))["missing"], json!([]));
    assert_eq!(ok(call(h, "local_blobs_delete", json!({ "ops": ["op-1"] })))["deleted"], blobs.len());
    ok(call(h, "local_gc", json!({ "keep_roots": [] })));
    ok(call(h, "node_cache_trim", json!({ "max_bytes": 0 })));
    assert!(ok(call(h, "placeholder_hash", json!({ "op": "op-1", "path": ["a"] })))["hash"].is_string());
    bunkerli_close(h);
    std::fs::remove_dir_all(dir).ok();
}

static POSTED: Mutex<Vec<(i64, i64, String)>> = Mutex::new(Vec::new());

#[repr(C)]
struct CObject {
    kind: i32,
    value: [u64; 5],
}

unsafe extern "C" fn post(port: i64, message: *mut CObject) -> bool {
    let array = unsafe { &*message };
    assert_eq!(array.kind, 6);
    let items = array.value[1] as *const *const CObject;
    let (number, text) = unsafe { (&**items, &**items.add(1)) };
    let text = unsafe { CStr::from_ptr(text.value[0] as *const c_char) }.to_string_lossy().into_owned();
    POSTED.lock().unwrap().push((port, number.value[0] as i64, text));
    true
}

fn reply(port: i64, id: i64) -> Value {
    let start = Instant::now();
    loop {
        if let Some((_, _, text)) = POSTED.lock().unwrap().iter().find(|(p, n, _)| *p == port && *n == id) {
            return serde_json::from_str(text).unwrap();
        }
        assert!(start.elapsed() < Duration::from_secs(20), "no reply {id} on port {port}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn call_async(handle: u64, method: &str, args: Value, id: u64, port: i64) -> Value {
    bunkerli_call_async(handle, c(method).as_ptr(), c(&args.to_string()).as_ptr(), id, port);
    reply(port, id as i64)
}

#[test]
fn async_calls_and_log_records_are_posted_to_dart_ports() {
    bunkerli_set_dart_post(post as *mut c_void);
    bunkerli_set_log_port(77, 5);
    log::error!(target: "bunkerli_core", "to the log port");
    assert!(POSTED.lock().unwrap().iter().any(|(p, _, t)| *p == 77 && t.contains("to the log port")));

    let h = open_with(&serve(Arc::new(Mutex::new(BTreeMap::new()))), None);
    let dir = temp("async");
    let file = dir.join("a.txt");
    std::fs::write(&file, "async").unwrap();
    let batch = ok(call(h, "batch_open", json!({})))["batch"].as_u64().unwrap();
    let hash = ok(call(h, "batch_upload_files", json!({ "batch": batch, "paths": [file] })))["files"][0]["hash"].as_str().unwrap().to_string();

    let port = 5;
    assert_eq!(ok(call_async(h, "hash_files", json!({ "paths": [file] }), 1, port))["files"][0]["hash"], hash);
    let target = dir.join("read");
    ok(call_async(h, "read_file", json!({ "hash": hash, "target": target }), 2, port));
    assert_eq!(std::fs::read(&target).unwrap(), b"async");
    let small = dir.join("small");
    let op = bunkerli_op_new(h);
    ok(call_async(h, "read_file", json!({ "hash": hash, "target": small, "small": true, "op": op, "network_key": "grid", "network_priority": 2 }), 3, port));
    assert_eq!(std::fs::read(&small).unwrap(), b"async");
    assert!(error(call_async(h, "read_file", json!({ "target": small, "small": true }), 4, port)).contains("missing hash"));
    let prefetched = dir.join("manifest");
    assert!(call_async(h, "prefetch_manifest", json!({ "hash": hash, "target": prefetched }), 5, port).is_object());
    assert!(error(call_async(h, "prefetch_manifest", json!({}), 6, port)).contains("missing hash"));
    assert!(error(call_async(999_999, "read_file", json!({ "small": true }), 7, port)).contains("no engine"));

    ok(call_async(h, "network_acquire", json!({ "id": "lease" }), 8, port));
    ok(call_async(h, "network_release", json!({ "id": "lease" }), 9, port));
    bunkerli_network_call_async(c("network_release").as_ptr(), c("{\"id\":\"other\"}").as_ptr(), 10, port as i64);
    ok(reply(port, 10));
    bunkerli_network_call_async(std::ptr::null(), c("{}").as_ptr(), 11, port as i64);
    assert_eq!(error(reply(port, 11)), "null string");
    bunkerli_op_free(h, op);
    bunkerli_close(h);
    std::fs::remove_dir_all(dir).ok();
}
