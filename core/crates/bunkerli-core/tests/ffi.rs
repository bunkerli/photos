mod common;

use std::collections::BTreeMap;
use std::ffi::{CStr, CString};
use std::sync::{Arc, Mutex};

use common::serve;
use serde_json::{Value, json};
use bunkerli_core::ffi::*;

fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}

fn take(p: *mut std::ffi::c_char) -> Value {
    let v: Value = serde_json::from_str(unsafe { CStr::from_ptr(p) }.to_str().unwrap()).unwrap();
    bunkerli_free_string(p);
    v
}

fn call(handle: u64, method: &str, args: Value) -> Value {
    take(bunkerli_call(handle, c(method).as_ptr(), c(&args.to_string()).as_ptr()))
}

fn ok(v: Value) -> Value {
    assert!(v.get("error").is_none(), "unexpected error: {v}");
    v["ok"].clone()
}

fn open(url: &str) -> u64 {
    let config = json!({ "server_url": url, "vault_id": "test-vault", "key": hex::encode([5u8; 32]) });
    ok(take(bunkerli_open(c(&config.to_string()).as_ptr())))["handle"].as_u64().unwrap()
}

#[test]
fn a_whole_flow_through_the_c_abi() {
    let h = open(&serve(Arc::new(Mutex::new(BTreeMap::new()))));
    let dir = std::env::temp_dir().join(format!("bunkerli_ffi_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("a.bin");
    let bytes: Vec<u8> = (0..3_000_000u32).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
    std::fs::write(&src, &bytes).unwrap();

    let batch = ok(call(h, "batch_open", json!({})))["batch"].as_u64().unwrap();
    let op = bunkerli_op_new(h);
    let added = ok(call(h, "batch_add_files", json!({ "batch": batch, "paths": [src], "op": op })));
    let file = &added["files"][0];
    assert_eq!(file["size"], 3_000_000);

    let entry = json!({ "name": "a.bin", "hash": file["hash"], "type": "file", "size": file["size"] });
    let root = ok(call(h, "batch_set_entries", json!({ "batch": batch, "root": null, "entries": [{ "path": ["docs", "a.bin"], "entry": entry }] })))["root"].as_str().unwrap().to_string();
    let stats = ok(call(h, "batch_flush", json!({ "batch": batch })));
    assert!(stats["uploaded"].as_u64().unwrap() > 0);
    let (mut sent, mut to_send) = (0u64, 0u64);
    assert_eq!(unsafe { bunkerli_batch_progress(h, batch, &mut sent, &mut to_send) }, 1);
    assert!(to_send > 0 && sent == to_send, "sent {sent} of {to_send}");
    call(h, "batch_close", json!({ "batch": batch }));
    assert_eq!(unsafe { bunkerli_batch_progress(h, batch, &mut sent, &mut to_send) }, 0);

    let top = ok(call(h, "read_dir", json!({ "root": root })));
    assert_eq!(top["entries"][0]["name"], "docs");
    assert_eq!(top["entries"][0]["count"], 1);
    let found = ok(call(h, "lookup_path", json!({ "root": root, "path": ["docs", "a.bin"] })));
    assert_eq!(found["entry"]["name"], "a.bin");
    assert!(ok(call(h, "lookup_path", json!({ "root": root, "path": ["docs", "nope"] })))["entry"].is_null());

    let target = dir.join("out.bin");
    let read_op = bunkerli_op_new(h);
    ok(call(h, "read_file", json!({ "hash": file["hash"], "target": target, "op": read_op })));
    assert_eq!(std::fs::read(&target).unwrap(), bytes);
    let (mut done, mut total) = (0u64, 0u64);
    assert_eq!(unsafe { bunkerli_progress(h, read_op, &mut done, &mut total) }, 1);
    assert_eq!((done, total), (3_000_000, 3_000_000));

    let diff = ok(call(h, "tree_diff", json!({ "old": null, "new": root })));
    assert_eq!(diff["changes"][0]["path"], "docs");

    // Cancelling before the work starts stops it and leaves nothing behind.
    let cancelled = dir.join("cancelled.bin");
    let c_op = bunkerli_op_new(h);
    bunkerli_cancel(h, c_op);
    let err = call(h, "read_file", json!({ "hash": file["hash"], "target": cancelled, "op": c_op }));
    assert_eq!(err["error"]["kind"], "cancelled");
    assert!(!cancelled.exists());

    bunkerli_op_free(h, op);
    bunkerli_close(h);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn errors_carry_a_kind_the_host_can_act_on() {
    let h = open(&serve(Arc::new(Mutex::new(BTreeMap::new()))));
    let missing = call(h, "read_dir", json!({ "root": "f".repeat(64) }));
    assert_eq!(missing["error"]["kind"], "not_found");
    assert_eq!(call(h, "no_such_method", json!({}))["error"]["kind"], "format");
    assert_eq!(call(h, "read_dir", json!({}))["error"]["kind"], "format");
    bunkerli_close(h);

    assert_eq!(call(h, "read_dir", json!({ "root": "x" }))["error"]["kind"], "format", "a closed handle is an error, not a crash");

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let dead = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let h2 = open(&dead);
    assert_eq!(call(h2, "read_dir", json!({ "root": "f".repeat(64) }))["error"]["kind"], "network");
    bunkerli_close(h2);
}

#[test]
fn a_wrong_key_reads_as_an_authentication_error() {
    let store = Arc::new(Mutex::new(BTreeMap::new()));
    let url = serve(store);
    let h = open(&url);
    let batch = ok(call(h, "batch_open", json!({})))["batch"].as_u64().unwrap();
    let root = ok(call(h, "batch_add_directory", json!({ "batch": batch, "entries": [] })))["hash"].as_str().unwrap().to_string();
    call(h, "batch_flush", json!({ "batch": batch }));

    let other = json!({ "server_url": url, "vault_id": "test-vault", "key": hex::encode([6u8; 32]) });
    let h2 = ok(take(bunkerli_open(c(&other.to_string()).as_ptr())))["handle"].as_u64().unwrap();
    assert_eq!(call(h2, "read_dir", json!({ "root": root }))["error"]["kind"], "auth");
    bunkerli_close(h);
    bunkerli_close(h2);
}

#[test]
fn key_derivation_and_wrapping_are_available_without_an_engine() {
    let go = |method: &str, args: Value| ok(take(bunkerli_static(c(method).as_ptr(), c(&args.to_string()).as_ptr())));
    let kek = go("derive_kek", json!({ "passphrase": "pw", "salt": hex::encode([1u8; 16]), "class": "mobile" }))["kek"].as_str().unwrap().to_string();
    let key = go("generate_key", json!({}))["key"].as_str().unwrap().to_string();
    let wrapped = go("wrap_key", json!({ "content_key": key, "kek": kek }))["wrapped"].as_str().unwrap().to_string();
    assert_eq!(go("unwrap_key", json!({ "wrapped": wrapped, "kek": kek }))["key"], key);

    let bad = take(bunkerli_static(c("unwrap_key").as_ptr(), c(&json!({ "wrapped": wrapped, "kek": hex::encode([0u8; 32]) }).to_string()).as_ptr()));
    assert_eq!(bad["error"]["kind"], "auth");
}

#[test]
fn the_tree_primitives_are_reachable_through_the_c_abi_and_need_a_store_dir() {
    let url = serve(Arc::new(Mutex::new(BTreeMap::new())));
    let dir = std::env::temp_dir().join(format!("bunkerli_ffi_prim_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = json!({ "server_url": url, "vault_id": "test-vault", "key": hex::encode([5u8; 32]), "store_dir": dir });
    let h = ok(take(bunkerli_open(c(&config.to_string()).as_ptr())))["handle"].as_u64().unwrap();

    let entry = json!({ "name": "a.txt", "hash": "f".repeat(64), "type": "file", "size": 3 });
    let drafted = ok(call(h, "draft_apply", json!({ "root": "vault", "base": null, "op": "op-1", "requests": [{ "kind": "set_files", "files": [{ "path": ["d", "a.txt"], "entry": entry }] }] })));
    let root = drafted["root"].as_str().unwrap().to_string();
    assert_eq!(drafted["edits"].as_array().unwrap().len(), 2, "the folder and the file");

    let prepared = ok(call(h, "push_prepare", json!({ "confirmed": null, "edits": drafted["edits"], "substitutions": [] })));
    assert_eq!(prepared["root"], root);
    let sent = ok(call(h, "push_upload", json!({ "root": root })));
    assert!(sent["nodes"].as_u64().unwrap() >= 2);
    let changes = ok(call(h, "item_changes", json!({ "old": null, "new": root, "under": [] })));
    assert_eq!(changes["changes"].as_array().unwrap().len(), 2);
    bunkerli_close(h);

    let bare = open(&url);
    assert_eq!(call(bare, "draft_apply", json!({ "base": null, "requests": [] }))["error"]["kind"], "format");
    bunkerli_close(bare);
    std::fs::remove_dir_all(dir).ok();
}
