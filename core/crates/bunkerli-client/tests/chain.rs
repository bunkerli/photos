//! Ported from `bunkerli_engine/test/commit_chain_test.dart` and `heads_response_test.dart`, over an
//! in-memory server that keeps a commit log the way the backend does, and a hook that rewrites
//! what it answers.

use std::sync::{Arc, Mutex};

use bunkerli_client::*;
use serde_json::{Value, json};

type Rewrite = Box<dyn Fn(&str, Value) -> Option<Value> + Send + Sync>;

#[derive(Default)]
struct Server {
    log: Mutex<Vec<Value>>,
    rewrite: Mutex<Option<Rewrite>>,
    requests: Mutex<Vec<String>>,
}

fn reply(status: u16, body: Value) -> ApiResult<Response> {
    Ok(Response { status, headers: vec![], body: body.to_string().into_bytes() })
}

impl Http for Server {
    fn send<'a>(&'a self, request: Request) -> BoxFuture<'a, ApiResult<Response>> {
        Box::pin(async move {
            let path = request.url.split_once("://").and_then(|(_, rest)| rest.find('/').map(|i| rest[i..].to_string())).unwrap();
            let route = path.split('?').next().unwrap().to_string();
            self.requests.lock().unwrap().push(format!("{} {route}", request.method.as_str()));
            let body: Value = request.body.as_ref().and_then(|b| serde_json::from_slice(b).ok()).unwrap_or(Value::Null);
            let mut log = self.log.lock().unwrap();
            let response = if route.ends_with("/head") {
                match log.last() {
                    Some(head) => (200, head.clone()),
                    None => (404, json!({})),
                }
            } else if route.ends_with("/heads") {
                (200, json!({"heads": log.last().cloned().into_iter().collect::<Vec<_>>(), "head": log.last()}))
            } else if route.ends_with("/history") {
                let cursor: usize = path.split("cursor=").nth(1).and_then(|s| s.split('&').next()).and_then(|s| s.parse().ok()).unwrap_or(0);
                let limit: usize = path.split("limit=").nth(1).and_then(|s| s.parse().ok()).unwrap_or(50);
                let newest_first: Vec<Value> = log.iter().rev().cloned().collect();
                let page: Vec<Value> = newest_first.iter().skip(cursor).take(limit).cloned().collect();
                let next = (cursor + limit < newest_first.len()).then_some(cursor + limit);
                (200, json!({"commits": page, "next_cursor": next}))
            } else if route.ends_with("/commit") || route.ends_with("/rollback") {
                let expected = log.len() as u64 + 1;
                if body["seq"].as_u64() != Some(expected) {
                    (409, json!({"current_head": log.last()}))
                } else {
                    let parents = body.get("parents").cloned().unwrap_or_else(|| json!([log.last().map(|h| h["root_hash"].clone()).unwrap_or(Value::Null)]));
                    let mut record = json!({
                        "ts": "2026-10-07T00:00:00Z", "parents": parents, "root_hash": body["root_hash"], "seq": body["seq"],
                        "prev": log.last().map(|h| h["seal"].clone()), "seal": body["seal"],
                    });
                    if body.get("note").is_some() {
                        record["note"] = body["note"].clone();
                    }
                    log.push(record.clone());
                    (201, record)
                }
            } else {
                (404, json!({}))
            };
            drop(log);
            let (status, mut body) = response;
            if status == 200 {
                if let Some(rewrite) = self.rewrite.lock().unwrap().as_ref() {
                    if let Some(changed) = rewrite(&route, body.clone()) {
                        body = changed;
                    }
                }
            }
            reply(status, body)
        })
    }
}

fn root(n: u64) -> String {
    format!("{n:064x}")
}

fn key() -> [u8; 32] {
    std::array::from_fn(|i| i as u8 + 1)
}

fn client(server: &Arc<Server>, vault_key: [u8; 32]) -> Client {
    Client::new("http://server.test", server.clone()).with_chain(CommitChain::new(&vault_key, Box::new(MemoryPinStore::default())))
}

#[tokio::test]
async fn commits_chain_by_sequence_and_each_seal_links_to_the_last() {
    let server = Arc::new(Server::default());
    let c = client(&server, key());
    let first = c.commit("v", &[], &root(1), None).await.unwrap();
    let second = c.commit("v", &[root(1)], &root(2), None).await.unwrap();
    assert_eq!((first.seq, second.seq), (1, 2));
    assert_eq!(first.prev, None);
    assert_eq!(second.prev, first.seal);
    assert_eq!(c.get_head("v").await.unwrap().unwrap().seal, second.seal);
}

#[tokio::test]
async fn a_rollback_is_sealed_into_the_chain_too() {
    let server = Arc::new(Server::default());
    let c = client(&server, key());
    c.commit("v", &[], &root(1), None).await.unwrap();
    c.commit("v", &[root(1)], &root(2), None).await.unwrap();
    let rolled = c.rollback("v", &root(1)).await.unwrap();
    assert_eq!((rolled.seq, rolled.root_hash.as_str()), (3, root(1).as_str()));
    assert_eq!(c.get_head("v").await.unwrap().unwrap().seal, rolled.seal);
}

#[tokio::test]
async fn a_merge_commit_with_two_parents_chains_and_verifies_like_any_other() {
    let server = Arc::new(Server::default());
    let c = client(&server, key());
    c.commit("v", &[], &root(1), None).await.unwrap();
    c.commit("v", &[root(1)], &root(2), None).await.unwrap();
    let merge = c.commit("v", &[root(2), root(1)], &root(4), None).await.unwrap();
    assert_eq!((merge.seq, merge.parents.clone(), merge.is_merge()), (3, vec![root(2), root(1)], true));
    assert_eq!(c.get_head("v").await.unwrap().unwrap().seal, merge.seal);
}

#[tokio::test]
async fn a_second_device_with_the_same_key_follows_commits_it_did_not_make_however_many() {
    let server = Arc::new(Server::default());
    let a = client(&server, key());
    let b = client(&server, key());
    a.commit("v", &[], &root(1), None).await.unwrap();
    b.get_head("v").await.unwrap();
    let mut parent = root(1);
    for i in 2..=8 {
        a.commit("v", &[parent.clone()], &root(i), None).await.unwrap();
        parent = root(i);
    }
    assert_eq!(b.get_head("v").await.unwrap().unwrap().seq, 8);
}

fn tampered(result: ApiResult<impl std::fmt::Debug>) {
    assert!(matches!(result, Err(ApiError::Tampered(_))), "{result:?}");
}

#[tokio::test]
async fn a_head_whose_contents_were_altered_does_not_verify() {
    let server = Arc::new(Server::default());
    let c = client(&server, key());
    c.commit("v", &[], &root(1), None).await.unwrap();
    *server.rewrite.lock().unwrap() = Some(Box::new(|path, mut body| {
        path.ends_with("/head").then(|| {
            body["root_hash"] = json!(root(99));
            body
        })
    }));
    tampered(c.get_head("v").await);
}

#[tokio::test]
async fn a_head_sealed_under_a_different_key_does_not_verify() {
    let server = Arc::new(Server::default());
    client(&server, [7; 32]).commit("v", &[], &root(1), None).await.unwrap();
    tampered(client(&server, key()).get_head("v").await);
}

#[tokio::test]
async fn a_log_that_was_cut_back_behind_this_device_is_caught() {
    let server = Arc::new(Server::default());
    let c = client(&server, key());
    let first = c.commit("v", &[], &root(1), None).await.unwrap();
    c.commit("v", &[root(1)], &root(2), None).await.unwrap();
    // A fresh device would be fine with this; this one pinned commit 2 when it made it.
    let cut = serde_json::to_value(&first).unwrap();
    *server.rewrite.lock().unwrap() = Some(Box::new(move |path, _| path.ends_with("/head").then(|| cut.clone())));
    // The pin was recorded by this device's own commit, so the epoch moved after the read began:
    // read again after a quiet moment.
    let epoch_safe = c.get_head("v").await;
    tampered(epoch_safe);
}

#[tokio::test]
async fn a_different_record_at_a_sequence_this_device_already_saw_is_caught() {
    let server = Arc::new(Server::default());
    let honest = client(&server, key());
    honest.commit("v", &[], &root(1), None).await.unwrap();
    let forged = CommitChain::new(&key(), Box::new(MemoryPinStore::default())).seal(1, None, &[], &root(5), None).unwrap();
    *server.rewrite.lock().unwrap() = Some(Box::new(move |path, mut body| {
        path.ends_with("/head").then(|| {
            body["root_hash"] = json!(root(5));
            body["seal"] = json!(forged.clone());
            body
        })
    }));
    tampered(honest.get_head("v").await);
}

#[tokio::test]
async fn history_spliced_between_two_commits_this_device_knows_is_caught() {
    let server = Arc::new(Server::default());
    let a = client(&server, key());
    let b = client(&server, key());
    a.commit("v", &[], &root(1), None).await.unwrap();
    b.get_head("v").await.unwrap();
    let mut parent = root(1);
    for i in 2..=4 {
        a.commit("v", &[parent.clone()], &root(i), None).await.unwrap();
        parent = root(i);
    }
    *server.rewrite.lock().unwrap() = Some(Box::new(|path, mut body| {
        if !path.ends_with("/history") {
            return None;
        }
        for c in body["commits"].as_array_mut().unwrap() {
            if c["seq"] == 3 {
                c["root_hash"] = json!(root(77));
            }
        }
        Some(body)
    }));
    tampered(b.get_head("v").await);
}

#[tokio::test]
async fn committing_without_a_chain_is_refused_rather_than_sent_unsealed() {
    let server = Arc::new(Server::default());
    let c = Client::new("http://server.test", server.clone());
    assert!(c.commit("v", &[], &root(1), None).await.is_err());
    assert!(server.requests.lock().unwrap().iter().all(|r| !r.contains("/commit")));
}

#[tokio::test]
async fn a_stale_commit_is_a_conflict_that_carries_the_current_head() {
    let server = Arc::new(Server::default());
    let a = client(&server, key());
    let b = client(&server, key());
    a.commit("v", &[], &root(1), None).await.unwrap();
    // b believes the vault is empty.
    let result = b.commit("v", &[], &root(2), Some(None)).await;
    match result {
        Err(ApiError::CommitConflict { current_head: Some(head) }) => assert_eq!(head.seq, 1),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn heads_carry_the_head_so_one_request_finds_the_parent() {
    let server = Arc::new(Server::default());
    let c = client(&server, key());
    let heads = c.get_heads("v").await.unwrap();
    assert!(heads.has_head());
    assert_eq!(heads.head, Some(None));
    assert_eq!(*server.requests.lock().unwrap(), ["GET /vault/v/heads"]);
}

#[test]
fn an_older_server_reports_no_head_field() {
    let heads: HeadsResponse = serde_json::from_value(json!({"heads": []})).unwrap();
    assert!(!heads.has_head());
    let with: HeadsResponse = serde_json::from_value(json!({"heads": [], "head": null})).unwrap();
    assert_eq!(with.head, Some(None));
}

#[tokio::test]
async fn a_commit_with_a_known_head_does_not_ask_for_the_head_again() {
    let server = Arc::new(Server::default());
    let c = client(&server, key());
    let record = c.commit("v", &[], &root(1), Some(None)).await.unwrap();
    assert_eq!(record.seq, 1);
    assert_eq!(*server.requests.lock().unwrap(), ["POST /vault/v/commit"]);
}

#[tokio::test]
async fn pins_in_a_file_survive_a_restart_and_keep_the_dart_format() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pins.json");
    let server = Arc::new(Server::default());
    let make = || {
        Client::new("http://server.test", server.clone()).with_chain(CommitChain::new(&key(), Box::new(FilePinStore::new(&path))))
    };
    let first = make().commit("v", &[], &root(1), None).await.unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let parsed: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(parsed["v"], json!({"seq": 1, "seal": first.seal}));

    server.log.lock().unwrap().clear();
    tampered(make().get_head("v").await);
}

fn seal_vectors() -> Value {
    serde_json::from_slice(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../bunkerli-crypto/tests/fixtures/seal_vectors.json")).unwrap()).unwrap()
}

#[test]
fn a_bundle_sealed_by_dart_opens_here_and_round_trips() {
    let v = seal_vectors();
    let b = &v["bundle"];
    let key: [u8; 32] = hex::decode(b["share_key"].as_str().unwrap()).unwrap().try_into().unwrap();
    let sealed = hex::decode(b["sealed"].as_str().unwrap()).unwrap();
    // The format's name is the product's (the public copy has its own), so it is not compared.
    let named = |text: &str| -> Value {
        let mut doc: Value = serde_json::from_str(text).unwrap();
        doc["format"] = json!(BUNDLE_FORMAT);
        doc
    };
    let document = named(&bunkerli_crypto::seals::open_share_bundle(&key, &sealed).unwrap());
    assert_eq!(document, named(&b["json"].to_string()), "the same document Dart sealed");
    let opened = ShareBundle::from_json(&document).unwrap();
    assert_eq!(opened.to_json(), document);
    assert_eq!((opened.title.as_str(), opened.version, opened.allow_contributions, opened.mode), ("Trip ünï", 3, true, ShareMode::Live));
    assert_eq!(opened.members[0].chunks, ["c1", "c2"]);
    assert_eq!(opened.blob_keys["ab"], (0..32).collect::<Vec<u8>>());

    let again = opened.seal(&key);
    assert_ne!(again, sealed);
    assert_eq!(ShareBundle::open(&again, &key).unwrap(), opened);
    assert!(ShareBundle::open(&again, &[1; 32]).is_err(), "another key does not open it");
    assert!(bunkerli_crypto::seals::open_with_aad(&key, &sealed, b"another label").is_err(), "the label is bound to the seal");
}

#[test]
fn links_parse_and_encode_as_dart_does() {
    for l in seal_vectors()["links"].as_array().unwrap() {
        let link = ShareLink::parse(l["url"].as_str().unwrap()).unwrap();
        assert_eq!((link.share_id.as_str(), link.fragment.as_str()), (l["share_id"].as_str().unwrap(), l["fragment"].as_str().unwrap()));
        assert_eq!(link.to_url("https://app.example"), l["url"].as_str().unwrap());
        match l["key"].as_str() {
            Some(key) => assert_eq!(link.key_bytes().unwrap(), hex::decode(key).unwrap()),
            None => {
                assert!(link.needs_passcode());
                assert!(link.key_bytes().is_err());
            }
        }
    }
    assert!(ShareLink::parse("https://app.example/other#x").is_none());
    assert!(ShareLink::parse(&format!("https://app.example/s/{}", "ab".repeat(16))).is_none(), "no fragment");
    assert!(ShareLink::parse("https://app.example/s/short#x").is_none());
    assert_eq!(ShareBundle::new_share_id().len(), 32);
    assert_ne!(ShareBundle::new_share_id(), ShareBundle::new_share_id());
}

#[tokio::test]
async fn a_note_is_sealed_with_its_commit_and_cannot_be_dropped_or_swapped() {
    let server = Arc::new(Server::default());
    let a = client(&server, key());
    let note = bunkerli_crypto::seals::seal_commit_note(&key(), &json!({"op": "import", "source": "Immich"})).unwrap();
    a.commit("v", &[], &root(1), None).await.unwrap();
    let made = a.commit_with_note("v", &[root(1)], &root(2), None, Some(&note)).await.unwrap();
    assert_eq!(made.note.as_deref(), Some(note.as_str()));
    let b = client(&server, key());
    let head = b.get_head("v").await.unwrap().unwrap();
    assert_eq!(bunkerli_crypto::seals::open_commit_note(&key(), head.note.as_deref().unwrap()).unwrap()["source"], "Immich");

    let other = bunkerli_crypto::seals::seal_commit_note(&key(), &json!({"op": "backup", "device": "x"})).unwrap();
    for changed in [Value::Null, json!(other)] {
        *server.rewrite.lock().unwrap() = Some(Box::new(move |path, mut body| {
            path.ends_with("/head").then(|| {
                body["note"] = changed.clone();
                body
            })
        }));
        tampered(client(&server, key()).get_head("v").await);
    }
}

fn genesis() -> CommitRecord {
    serde_json::from_value(json!({"seq": 0, "root_hash": root(0), "parents": [], "ts": "2026-10-07T00:00:00Z"})).unwrap()
}

#[tokio::test]
async fn a_head_without_sealed_records_is_fine_only_for_a_device_that_saw_none() {
    let server = Arc::new(Server::default());
    let fresh = CommitChain::new(&key(), Box::new(MemoryPinStore::default()));
    let c = Client::new("http://server.test", server.clone());
    fresh.check_head(&c, "v", Some(&genesis()), None).await.unwrap();
    fresh.pin("v", &genesis()).await.unwrap();
    let seen = client(&server, key());
    seen.commit("v", &[], &root(1), None).await.unwrap();
    tampered(seen.chain().unwrap().check_head(&seen, "v", Some(&genesis()), None).await);
}

#[tokio::test]
async fn follows_checks_sequence_link_and_seal() {
    let server = Arc::new(Server::default());
    let c = client(&server, key());
    let first = c.commit("v", &[], &root(1), None).await.unwrap();
    let second = c.commit("v", &[root(1)], &root(2), None).await.unwrap();
    let chain = c.chain().unwrap();
    chain.follows(&first, &second).unwrap();
    tampered(chain.follows(&second, &first));
    let mut unsealed = second.clone();
    unsealed.seal = None;
    tampered(chain.follows(&first, &unsealed));
}

#[tokio::test]
async fn a_shorter_log_read_while_this_device_committed_is_not_called_tampering() {
    let server = Arc::new(Server::default());
    let c = client(&server, key());
    let first = c.commit("v", &[], &root(1), None).await.unwrap();
    c.commit("v", &[root(1)], &root(2), None).await.unwrap();
    let chain = c.chain().unwrap();
    let stale = chain.pin_epoch() + 1;
    chain.check_head(&c, "v", Some(&first), Some(stale)).await.unwrap();
    tampered(chain.check_head(&c, "v", Some(&first), Some(chain.pin_epoch())).await);
}

#[tokio::test]
async fn the_next_commit_must_link_to_the_one_this_device_saw() {
    let server = Arc::new(Server::default());
    let a = client(&server, key());
    a.commit("v", &[], &root(1), None).await.unwrap();
    let forged = CommitChain::new(&key(), Box::new(MemoryPinStore::default()));
    let other_prev = forged.seal(1, None, &[], &root(9), None).unwrap();
    let seal = forged.seal(2, Some(&other_prev), &[root(9)], &root(2), None).unwrap();
    let next: CommitRecord = serde_json::from_value(json!({"seq": 2, "root_hash": root(2), "parents": [root(9)], "prev": other_prev, "seal": seal, "ts": "2026-10-07T00:00:00Z"})).unwrap();
    tampered(a.chain().unwrap().check_head(&a, "v", Some(&next), None).await);
}

#[tokio::test]
async fn walking_back_skips_newer_records_and_stops_where_history_ends() {
    let server = Arc::new(Server::default());
    let a = client(&server, key());
    let b = client(&server, key());
    a.commit("v", &[], &root(1), None).await.unwrap();
    a.commit("v", &[root(1)], &root(2), None).await.unwrap();
    b.get_head("v").await.unwrap();
    for i in 3..=5 {
        a.commit("v", &[root(i - 1)], &root(i), None).await.unwrap();
    }
    let head = server.log.lock().unwrap().last().cloned().unwrap();
    *server.rewrite.lock().unwrap() = Some(Box::new(move |path, mut body| {
        path.ends_with("/history").then(|| {
            let commits = body["commits"].as_array_mut().unwrap();
            commits.insert(0, head.clone());
            commits.retain(|c| c["seq"].as_u64().unwrap() > 2);
            body
        })
    }));
    tampered(b.get_head("v").await);
    *server.rewrite.lock().unwrap() = Some(Box::new(|path, _| path.ends_with("/history").then(|| json!({"commits": [], "next_cursor": null}))));
    tampered(b.get_head("v").await);
}

#[tokio::test]
async fn a_rewritten_log_that_chains_but_reaches_another_pinned_commit_is_caught() {
    let server = Arc::new(Server::default());
    let a = client(&server, key());
    a.commit("v", &[], &root(1), None).await.unwrap();
    let b = client(&server, key());
    b.get_head("v").await.unwrap();
    server.log.lock().unwrap().clear();
    let rewriter = client(&server, key());
    rewriter.commit("v", &[], &root(11), None).await.unwrap();
    for i in 12..=14 {
        rewriter.commit("v", &[root(i - 1)], &root(i), None).await.unwrap();
    }
    tampered(b.get_head("v").await);
}

#[tokio::test]
async fn pins_only_move_forward() {
    let server = Arc::new(Server::default());
    let c = client(&server, key());
    let first = c.commit("v", &[], &root(1), None).await.unwrap();
    c.commit("v", &[root(1)], &root(2), None).await.unwrap();
    c.chain().unwrap().pin("v", &first).await.unwrap();
    assert_eq!(c.get_head("v").await.unwrap().unwrap().seq, 2, "the pin is still at 2, so the head verifies");
    let plain = Client::new("http://server.test", server.clone());
    let heads = plain.get_heads("v").await.unwrap();
    assert_eq!(heads.head.unwrap().unwrap().parent_hash(), Some(root(1).as_str()));
}

#[test]
fn a_bundle_of_another_format_is_refused() {
    assert!(matches!(ShareBundle::from_json(&json!({"format": 99})), Err(ApiError::Format(m)) if m == "unsupported share format 99"));
}

#[tokio::test]
async fn a_device_one_commit_behind_follows_the_next_commit() {
    let server = Arc::new(Server::default());
    let a = client(&server, key());
    let b = client(&server, key());
    a.commit("v", &[], &root(1), None).await.unwrap();
    b.get_head("v").await.unwrap();
    a.commit("v", &[root(1)], &root(2), None).await.unwrap();
    assert_eq!(b.get_head("v").await.unwrap().unwrap().seq, 2);
}
