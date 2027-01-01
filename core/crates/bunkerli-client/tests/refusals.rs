//! How the client reads what the server refuses: every call against a scripted transport that
//! answers one status and body, so each failure path is checked without a server.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use bunkerli_client::*;
use serde_json::{Value, json};

const KEY: [u8; 32] = [5; 32];

#[derive(Default)]
struct Scripted {
    routes: Mutex<Vec<(&'static str, u16, Vec<u8>)>>,
    fallback: Mutex<(u16, Vec<u8>)>,
    seen: Mutex<Vec<Request>>,
}

impl Scripted {
    fn always(status: u16, body: Value) -> Arc<Scripted> {
        let s = Scripted::default();
        *s.fallback.lock().unwrap() = (status, body_of(body));
        Arc::new(s)
    }

    fn route(self: Arc<Self>, suffix: &'static str, status: u16, body: Value) -> Arc<Self> {
        self.routes.lock().unwrap().push((suffix, status, body_of(body)));
        self
    }
}

fn body_of(body: Value) -> Vec<u8> {
    match body {
        Value::Null => Vec::new(),
        Value::String(s) => s.into_bytes(),
        other => other.to_string().into_bytes(),
    }
}

impl Http for Scripted {
    fn send<'a>(&'a self, request: Request) -> BoxFuture<'a, ApiResult<Response>> {
        Box::pin(async move {
            let path = request.url.split('?').next().unwrap().to_string();
            let routed = self.routes.lock().unwrap().iter().find(|(suffix, _, _)| path.ends_with(suffix)).map(|(_, s, b)| (*s, b.clone()));
            self.seen.lock().unwrap().push(request);
            let (status, body) = routed.unwrap_or_else(|| self.fallback.lock().unwrap().clone());
            Ok(Response { status, headers: vec![], body })
        })
    }
}

fn run<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(f)
}

fn client(http: &Arc<Scripted>) -> Client {
    Client::new("http://server/", http.clone()).with_token("t")
}

fn record(seq: u64, root: &str, chain: &CommitChain, prev: Option<&str>) -> CommitRecord {
    let seal = chain.seal(seq, prev, &[], root, None).unwrap();
    serde_json::from_value(json!({"seq": seq, "root_hash": root, "parents": [], "seal": seal, "prev": prev, "created_at": "2026-01-01T00:00:00Z"})).unwrap()
}

fn status(e: ApiError) -> Option<u16> {
    e.status()
}

#[test]
fn every_call_reports_a_server_error_with_its_code_and_detail() {
    let http = Scripted::always(500, json!({"code": "boom", "detail": "it broke"}));
    let c = client(&http).with_chain(CommitChain::new(&KEY, Box::new(MemoryPinStore::default())));
    let root = "00".repeat(32);
    run(async {
        let e = c.get_head("v").await.unwrap_err();
        assert_eq!((e.status(), e.code(), e.to_string()), (Some(500), Some("boom"), "server error 500: GET /vault/v/head failed: it broke".to_string()));
        assert_eq!(status(c.commit("v", &[], &root, Some(None)).await.unwrap_err()), Some(500));
        assert_eq!(status(c.get_heads("v").await.unwrap_err()), Some(500));
        assert_eq!(status(c.history("v", 0, 1).await.unwrap_err()), Some(500));
        assert_eq!(status(c.commits_after("v", 0, 1).await.unwrap_err()), Some(500));
        assert_eq!(status(c.rollback("v", &root).await.unwrap_err()), Some(500));
        assert_eq!(status(c.blob_config("v").await.unwrap_err()), Some(500));
        assert_eq!(status(c.delete_blobs("v", &[], 1, 1).await.unwrap_err()), Some(500));
        assert_eq!(status(c.get_index_pointer("v", "photos.v1").await.unwrap_err()), Some(500));
        assert_eq!(status(c.put_index_pointer("v", "photos.v1", 0, 1, &root, &root, "s").await.unwrap_err()), Some(500));
        assert_eq!(status(c.claim_lease("v", "l", "h", "r").await.unwrap_err()), Some(500));
        assert_eq!(status(c.complete_lease("v", "l", "h", 1, "r").await.unwrap_err()), Some(500));
        assert_eq!(status(c.release_lease("v", "l", "h", 1).await.unwrap_err()), Some(500));
        assert_eq!(status(c.account_keys_json().await.unwrap_err()), Some(500));
        assert_eq!(status(c.get_mirror_configs().await.unwrap_err()), Some(500));
        assert_eq!(status(c.put_mirror_config("m1", 0, "aa").await.unwrap_err()), Some(500));
        assert_eq!(status(c.delete_mirror_config("m1", 1).await.unwrap_err()), Some(500));
        assert_eq!(status(c.account().await.unwrap_err()), Some(500));
        assert_eq!(status(c.list_shares("v").await.unwrap_err()), Some(500));
        assert_eq!(status(c.delete_share("v", "s").await.unwrap_err()), Some(500));
        assert_eq!(status(c.share_inbox("v", "s").await.unwrap_err()), Some(500));
        c.ack_inbox("v", "s", &[]).await.unwrap();
        assert_eq!(status(c.ack_inbox("v", "s", &[root.clone()]).await.unwrap_err()), Some(500));
        assert_eq!(status(c.blob_headers("v", &[root.clone()]).await.unwrap_err()), Some(500));
        assert_eq!(status(c.owner_blob("v", &root).await.unwrap_err()), Some(500));
        assert_eq!(status(c.open_share("s").await.unwrap_err()), Some(500));
        assert_eq!(status(c.read_share_blob("s", &root).await.unwrap_err()), Some(500));
        assert_eq!(status(c.contribute("s", &root, vec![1], b"n", b"t").await.unwrap_err()), Some(500));
    });
    let text = Scripted::always(502, json!("bad gateway"));
    let e = run(client(&text).history("v", 0, 1)).unwrap_err();
    assert_eq!((e.code(), e.to_string()), (None, "server error 502: GET /vault/v/history failed: bad gateway".to_string()));
}

#[test]
fn names_that_do_not_belong_in_a_url_are_refused_before_sending() {
    let http = Scripted::always(200, json!({}));
    let c = client(&http);
    for bad in ["", "a/b", "x y"] {
        assert!(matches!(run(c.get_index_pointer("v", bad)), Err(ApiError::Format(m)) if m.starts_with("not a valid name")));
    }
    assert!(http.seen.lock().unwrap().is_empty());
}

#[test]
fn conflicts_carry_what_the_server_holds_now() {
    let chain = CommitChain::new(&KEY, Box::new(MemoryPinStore::default()));
    let root = "11".repeat(32);
    let head = record(1, &root, &chain, None);
    let http = Scripted::always(409, json!({"error": "delete_epoch_changed", "delete_epoch": 4, "current_head": head}));
    let c = client(&http).with_chain(CommitChain::new(&KEY, Box::new(MemoryPinStore::default())));
    c.set_delete_epoch(3);
    assert_eq!(c.delete_epoch(), Some(3));
    let e = run(c.commit("v", &[], &root, Some(None))).unwrap_err();
    assert!(matches!(&e, ApiError::DeleteEpochChanged { epoch: 4, current_head: Some(h) } if h.seq == 1), "{e:?}");
    assert_eq!(e.status(), Some(409));
    let sent: Value = serde_json::from_slice(http.seen.lock().unwrap().last().unwrap().body.as_ref().unwrap()).unwrap();
    assert_eq!(sent["delete_epoch"], 3);

    let moved = Scripted::always(409, json!({"error": "head_moved", "head_n": 7}));
    assert!(matches!(run(client(&moved).delete_blobs("v", &[], 1, 1)), Err(ApiError::HeadMoved { head_n: 7 })));
    let epoch = Scripted::always(409, json!("not json"));
    assert!(matches!(run(client(&epoch).delete_blobs("v", &[], 1, 1)), Err(ApiError::DeleteEpochChanged { epoch: 0, current_head: None })));
    assert!(matches!(run(client(&epoch).delete_mirror_config("m1", 1)), Err(ApiError::MirrorConfigConflict { current: None })));
    assert!(matches!(run(client(&epoch).put_index_pointer("v", "p", 0, 1, &root, &root, "s")), Err(ApiError::IndexPointerConflict { current: None })));
    let lost = Scripted::always(409, json!({"code": "lease_lost"}));
    assert_eq!(run(client(&lost).renew_lease("v", "l", "h", 1, "r")).unwrap().outcome, LeaseOutcome::Lost);
}

#[test]
fn small_answers_that_are_not_errors() {
    let missing = Scripted::always(404, Value::Null);
    let c = client(&missing);
    assert_eq!(run(c.blob_config("v")).unwrap().pack_size, -1, "a server without the endpoint keeps every blob on its own");
    let ok = Scripted::always(204, Value::Null);
    run(client(&ok).complete_lease("v", "l", "h", 1, "r")).unwrap();
    run(client(&ok).release_lease("v", "l", "h", 1)).unwrap();
    run(client(&ok).delete_mirror_config("m1", 1)).unwrap();
    run(client(&ok).change_password("a", "b", "c", "d", "e")).unwrap();
    let keys = Scripted::always(200, json!("{\"k\":1}"));
    assert_eq!(run(client(&keys).account_keys_json()).unwrap(), "{\"k\":1}");
    assert_eq!(Client::new("http://x///", keys.clone()).base_url(), "http://x");
}

#[test]
fn a_refused_session_is_reported_once_per_call_with_a_token() {
    let http = Scripted::always(401, json!({"code": "expired"}));
    let c = client(&http);
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    c.on_unauthorized(move || {
        counted.fetch_add(1, Ordering::SeqCst);
    });
    let e = run(c.account()).unwrap_err();
    assert!(e.is_unauthorized());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    c.set_token(None);
    let _ = run(c.account());
    assert_eq!(calls.load(Ordering::SeqCst), 1, "no session, nothing to report");
}

#[test]
fn a_rollback_needs_a_chain_and_a_head() {
    let http = Scripted::always(404, Value::Null);
    assert!(matches!(run(client(&http).rollback("v", &"00".repeat(32))), Err(ApiError::Format(_))));
    let c = client(&http).with_chain(CommitChain::new(&KEY, Box::new(MemoryPinStore::default())));
    let e = run(c.rollback("v", &"00".repeat(32))).unwrap_err();
    assert_eq!((e.status(), e.to_string().contains("vault has no commits")), (Some(404), true));
}

#[test]
fn errors_name_themselves_and_map_to_the_engines_kinds() {
    let head = None;
    let all: Vec<(ApiError, Option<u16>, &str)> = vec![
        (ApiError::Api { message: "m".into(), status: None, code: None }, None, "m"),
        (ApiError::CommitConflict { current_head: head.clone() }, Some(409), "commit rejected: a parent did not match the vault's current history"),
        (ApiError::DeleteEpochChanged { epoch: 2, current_head: None }, Some(409), "blobs were permanently deleted since this change was checked (deletion 2)"),
        (ApiError::HeadMoved { head_n: 3 }, Some(409), "deletion refused: the vault has moved on (commit 3)"),
        (ApiError::IndexPointerConflict { current: None }, Some(409), "index pointer moved"),
        (ApiError::MirrorConfigConflict { current: None }, Some(409), "mirror settings changed"),
        (ApiError::ShareVersionConflict { current_version: 4 }, Some(409), "the share changed on the server (version 4)"),
        (ApiError::Tampered("t".into()), None, "commit log tampered: t"),
        (ApiError::Network("n".into()), None, "network error: n"),
        (ApiError::Format("f".into()), None, "format error: f"),
        (ApiError::Auth, Some(401), "authentication failed"),
    ];
    for (e, status, text) in all {
        assert_eq!((e.status(), e.to_string()), (status, text.to_string()));
        let engine: bunkerli_crypto::Error = e.into();
        let expected = match status {
            Some(401) => "auth",
            Some(_) => "http",
            None if text.starts_with("network") => "network",
            None if text.starts_with("commit log") => "tampered",
            None => "format",
        };
        assert_eq!(engine.kind(), expected, "{text}");
    }
    let limit = |code: &str| ApiError::Api { message: String::new(), status: Some(403), code: Some(code.into()) };
    assert!(limit("storage_limit_exceeded").is_storage_limit() && !limit("x").is_storage_limit());
    assert!(limit("traffic_limit_exceeded").is_traffic_limit());
    let wrong = ApiError::Api { message: String::new(), status: Some(401), code: Some("invalid_credentials".into()) };
    assert!(!wrong.is_unauthorized());
    assert!(matches!(ApiError::from(bunkerli_crypto::Error::Auth), ApiError::Auth));
    assert!(matches!(ApiError::from(bunkerli_crypto::Error::Tampered("x".into())), ApiError::Tampered(_)));
    assert!(matches!(ApiError::from(bunkerli_crypto::Error::Cancelled), ApiError::Format(_)));
}

#[test]
fn a_refused_rollback_publish_or_registration_is_an_error() {
    let chain = CommitChain::new(&KEY, Box::new(MemoryPinStore::default()));
    let root = "22".repeat(32);
    let head = serde_json::to_value(record(1, &root, &chain, None)).unwrap();
    let http = Scripted::always(500, json!({"code": "down"})).route("/head", 200, head);
    let c = client(&http).with_chain(chain);
    assert_eq!(run(c.rollback("v", &root)).unwrap_err().code(), Some("down"));
    let publish = Publish { share_id: "s", expected_version: 0, sealed_bundle: b"b", owner_sealed: b"o", readable: &[root.clone()], contribute_token: Some(b"t"), max_files: 1, max_bytes: 1, expires_at: None };
    assert_eq!(run(c.publish_share("v", &publish)).unwrap_err().status(), Some(500));
    let e = run(c.register("u", "s", "l", "p", "w", "v", Some("invite"))).unwrap_err();
    assert_eq!(e.status(), Some(500));
    let sent: Value = serde_json::from_slice(http.seen.lock().unwrap().last().unwrap().body.as_ref().unwrap()).unwrap();
    assert_eq!(sent["invite_code"], "invite");
    assert_eq!(ApiError::Auth.code(), None);
}

#[test]
fn an_answer_that_is_not_json_is_a_format_error() {
    let http = Scripted::always(200, json!("{not json"));
    assert!(matches!(run(client(&http).history("v", 0, 1)), Err(ApiError::Format(_))));
}

#[test]
fn the_account_answer_carries_usage() {
    let usage = json!({"storage_used_bytes": 1, "storage_limit_bytes": 2, "traffic_in_bytes": 3, "traffic_out_bytes": 4, "traffic_limit_bytes": 9, "traffic_period_start": "a", "traffic_period_end": "b"});
    let http = Scripted::always(200, json!({"id": "i", "username": "u", "public_key_hex": "p", "usage": usage}));
    let info = run(client(&http).account()).unwrap();
    assert_eq!((info.username.as_str(), info.usage.traffic_used_bytes()), ("u", 7));
}

#[test]
fn methods_have_their_http_names() {
    let names: Vec<_> = [Method::Get, Method::Post, Method::Put, Method::Delete].iter().map(|m| m.as_str()).collect();
    assert_eq!(names, ["GET", "POST", "PUT", "DELETE"]);
}
