//! Ported from `keep/test/deleted_index_test.dart`, over an in-memory server that keeps a commit
//! log and index pointers the way the backend does, plus Lost & found's cache.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use bunkerli_app::lost_found::{DeletedIndex, INDEX_NAME, LostAndFound, LostAndFoundList, dart_utc};
use bunkerli_app::session::VaultSession;
use bunkerli_client::{ApiResult, BoxFuture, Client, Http, Request, Response};
use bunkerli_core::blobs::MemoryBlobs;
use bunkerli_core::store::Store as CoreStore;
use bunkerli_core::tree::node::TreeEntry;
use bunkerli_core::vault::{Engine, PathEntry, Vault};
use serde_json::{Value, json};

#[derive(Default)]
struct Server {
    commits: Mutex<Vec<Value>>,
    pointers: Mutex<HashMap<String, Value>>,
}

fn reply(status: u16, body: Value) -> ApiResult<Response> {
    Ok(Response { status, headers: vec![], body: body.to_string().into_bytes() })
}

fn query(path: &str, name: &str) -> u64 {
    path.split(&format!("{name}=")).nth(1).and_then(|s| s.split('&').next()).and_then(|s| s.parse().ok()).unwrap_or(0)
}

impl Http for Server {
    fn send<'a>(&'a self, request: Request) -> BoxFuture<'a, ApiResult<Response>> {
        Box::pin(async move {
            let path = request.url.split_once("://").and_then(|(_, rest)| rest.find('/').map(|i| rest[i..].to_string())).unwrap();
            let route = path.split('?').next().unwrap().to_string();
            let body: Value = request.body.as_ref().and_then(|b| serde_json::from_slice(b).ok()).unwrap_or(Value::Null);
            let commits = self.commits.lock().unwrap();
            if route.ends_with("/head") {
                return match commits.last() {
                    Some(head) => reply(200, head.clone()),
                    None => reply(404, json!({})),
                };
            }
            if route.ends_with("/commits") {
                let (after, limit) = (query(&path, "after") as usize, query(&path, "limit") as usize);
                let page: Vec<Value> = commits
                    .iter()
                    .enumerate()
                    .skip(after)
                    .take(limit)
                    .map(|(i, c)| {
                        let mut c = c.clone();
                        c["n"] = json!(i + 1);
                        c
                    })
                    .collect();
                return reply(200, json!({"commits": page, "total": commits.len()}));
            }
            if let Some(name) = route.split("/index/").nth(1) {
                let mut pointers = self.pointers.lock().unwrap();
                if request.body.is_none() {
                    return match pointers.get(name) {
                        Some(p) => reply(200, p.clone()),
                        None => reply(404, json!({})),
                    };
                }
                let version = pointers.get(name).and_then(|p| p["version"].as_u64()).unwrap_or(0);
                if body["expected_version"].as_u64() != Some(version) {
                    return reply(409, json!({"current": pointers.get(name)}));
                }
                let pointer = json!({
                    "version": version + 1, "covers_n": body["covers_n"], "covers_root": body["covers_root"], "root_hash": body["root_hash"], "seal": body["seal"],
                });
                pointers.insert(name.to_string(), pointer.clone());
                return reply(200, pointer);
            }
            reply(404, json!({}))
        })
    }
}

struct World {
    _tmp: tempfile::TempDir,
    server: Arc<Server>,
    session: Arc<VaultSession>,
    root: Mutex<Option<String>>,
}

fn file(name: &str, n: u64) -> TreeEntry {
    serde_json::from_value(json!({"name": name, "hash": format!("{n:064x}"), "type": "file", "size": 10, "id": name.to_uppercase()})).unwrap()
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let server = Arc::new(Server::default());
        let key: bunkerli_crypto::crypto::Key = std::array::from_fn(|i| i as u8);
        let vault = Vault::new(key, MemoryBlobs::new());
        let session = Arc::new(VaultSession {
            server_url: "http://fake".into(),
            vault_id: "test-vault".into(),
            username: "tester".into(),
            vault_key: key,
            vault,
            core_store: Arc::new(CoreStore::open(&tmp.path().join("core.sqlite3")).unwrap()),
            client: Client::new("http://fake", server.clone()),
            dir: tmp.path().join("vault"),
            root: tmp.path().to_path_buf(),
        });
        let world = World { _tmp: tmp, server, session, root: Mutex::new(None) };
        world.set(&[(&["a.txt"], file("a.txt", 1)), (&["b.txt"], file("b.txt", 2)), (&["docs", "c.txt"], file("c.txt", 3))]);
        world
    }

    fn engine(&self) -> Engine {
        self.session.engine()
    }

    fn push(&self, next: String) {
        let mut root = self.root.lock().unwrap();
        let mut commits = self.server.commits.lock().unwrap();
        let seq = commits.len() + 1;
        commits.push(json!({"ts": format!("2026-10-{:02}T12:00:00Z", seq), "parents": root.iter().collect::<Vec<_>>(), "root_hash": next, "seq": seq}));
        *root = Some(next);
    }

    fn set(&self, entries: &[(&[&str], TreeEntry)]) {
        let batch = self.engine().batch();
        let root = self.root.lock().unwrap().clone();
        let entries = entries.iter().map(|(p, e)| PathEntry { path: p.iter().map(|s| s.to_string()).collect(), entry: e.clone() }).collect();
        let next = batch.set_entries(root.as_deref(), entries, false).unwrap();
        batch.flush().unwrap();
        self.push(next);
    }

    fn remove(&self, paths: &[&[&str]]) {
        let batch = self.engine().batch();
        let root = self.root.lock().unwrap().clone();
        let next = batch.remove_entries(root.as_deref(), paths.iter().map(|p| p.iter().map(|s| s.to_string()).collect()).collect()).unwrap();
        batch.flush().unwrap();
        self.push(next);
    }

    fn move_to(&self, from: &[&str], to: &[&str], entry: TreeEntry) {
        let batch = self.engine().batch();
        let root = self.root.lock().unwrap().clone();
        let removed = batch.remove_entries(root.as_deref(), vec![from.iter().map(|s| s.to_string()).collect()]).unwrap();
        let next = batch.set_entries(Some(&removed), vec![PathEntry { path: to.iter().map(|s| s.to_string()).collect(), entry }], false).unwrap();
        batch.flush().unwrap();
        self.push(next);
    }

    fn pointer(&self) -> Value {
        self.server.pointers.lock().unwrap()[INDEX_NAME].clone()
    }
}

fn listed(index: &DeletedIndex, limit: usize) -> Vec<String> {
    let mut names = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let page = index.page(cursor.as_deref(), limit).unwrap();
        names.extend(page.items.iter().map(|i| i.path().join("/")));
        cursor = page.next_cursor;
        if cursor.is_none() {
            return names;
        }
    }
}

#[test]
fn a_vault_with_no_deletions_indexes_to_an_empty_list() {
    let w = World::new();
    let index = DeletedIndex::new(w.session.clone());
    assert!(index.catch_up(&|| true));
    assert!(listed(&index, 40).is_empty());
    assert_eq!(w.pointer()["covers_n"], 1);
}

#[test]
fn backfills_history_and_lists_newest_deletion_first() {
    let w = World::new();
    w.remove(&[&["docs", "c.txt"]]);
    w.remove(&[&["a.txt"]]);
    let index = DeletedIndex::new(w.session.clone());
    assert!(index.catch_up(&|| true));
    assert_eq!(listed(&index, 40), vec!["a.txt", "docs/c.txt"]);
    assert_eq!(w.pointer()["covers_n"], 3);
}

#[test]
fn pages_of_one_record_give_the_same_list_as_one_big_page() {
    let w = World::new();
    w.remove(&[&["docs", "c.txt"]]);
    w.remove(&[&["a.txt"]]);
    w.remove(&[&["b.txt"]]);
    let index = DeletedIndex::new(w.session.clone());
    index.catch_up(&|| true);
    assert_eq!(listed(&index, 1), listed(&index, 40));
    assert_eq!(listed(&index, 1), vec!["b.txt", "a.txt", "docs/c.txt"]);
}

#[test]
fn later_commits_are_added_to_the_existing_index_and_bump_the_revision() {
    let w = World::new();
    w.remove(&[&["a.txt"]]);
    let index = DeletedIndex::new(w.session.clone());
    index.catch_up(&|| true);
    let revision = index.revision();

    w.remove(&[&["b.txt"]]);
    assert!(index.catch_up(&|| true));
    assert_eq!(listed(&index, 40), vec!["b.txt", "a.txt"]);
    assert!(index.revision() > revision);
    assert_eq!(w.pointer()["version"], 2);
}

#[test]
fn an_item_that_is_back_in_the_vault_is_not_listed() {
    let w = World::new();
    w.remove(&[&["a.txt"]]);
    w.set(&[(&["a.txt"], file("a.txt", 1))]);
    let index = DeletedIndex::new(w.session.clone());
    index.catch_up(&|| true);
    assert!(listed(&index, 40).is_empty());
}

#[test]
fn a_moved_file_is_not_a_deletion() {
    let w = World::new();
    w.move_to(&["b.txt"], &["docs", "b.txt"], file("b.txt", 2));
    let index = DeletedIndex::new(w.session.clone());
    index.catch_up(&|| true);
    assert!(listed(&index, 40).is_empty());
}

#[test]
fn a_pointer_whose_seal_does_not_verify_is_refused() {
    let w = World::new();
    w.remove(&[&["a.txt"]]);
    let index = DeletedIndex::new(w.session.clone());
    index.catch_up(&|| true);
    w.server.pointers.lock().unwrap().get_mut(INDEX_NAME).unwrap()["seal"] = json!("f".repeat(64));
    assert!(index.page(None, 40).is_err());
    assert!(!index.catch_up(&|| true));
}

#[test]
fn two_devices_racing_end_up_with_the_same_index() {
    let w = World::new();
    w.remove(&[&["a.txt"]]);
    let (one, other) = (DeletedIndex::new(w.session.clone()), DeletedIndex::new(w.session.clone()));
    let results = std::thread::scope(|s| {
        let a = s.spawn(|| one.catch_up(&|| true));
        let b = s.spawn(|| other.catch_up(&|| true));
        [a.join().unwrap(), b.join().unwrap()]
    });
    assert_eq!(results, [true, true]);
    assert_eq!(listed(&one, 40), vec!["a.txt"]);
}

#[test]
fn deletion_times_are_written_as_dart_writes_them() {
    assert_eq!(dart_utc("2026-10-07T12:00:00Z"), "2026-10-07T12:00:00.000Z");
    assert_eq!(dart_utc("2026-10-07T14:00:00.5+02:00"), "2026-10-07T12:00:00.500Z");
    assert_eq!(dart_utc("2026-10-07T12:00:00.123456Z"), "2026-10-07T12:00:00.123456Z");
}

#[test]
fn lost_and_found_is_cached_by_head_and_index_and_brought_up_to_date_incrementally() {
    let w = World::new();
    w.remove(&[&["a.txt"]]);
    w.remove(&[&["docs", "c.txt"]]);
    let index = DeletedIndex::new(w.session.clone());
    index.catch_up(&|| true);
    let list = LostAndFoundList::open(LostAndFound::new(index.clone(), Vec::new())).unwrap();
    assert_eq!(list.items().iter().map(|i| i.path().join("/")).collect::<Vec<_>>(), vec!["docs/c.txt", "a.txt"]);
    assert!(list.exhausted());

    let (key, state) = LostAndFound::new(index.clone(), Vec::new()).load().unwrap();
    assert!(key.is_some());
    assert_eq!(state.unwrap().items.len(), 2, "same head and index: as saved");

    w.remove(&[&["b.txt"]]);
    w.set(&[(&["a.txt"], file("a.txt", 1))]);
    index.catch_up(&|| true);
    let (_, state) = LostAndFound::new(index.clone(), Vec::new()).load().unwrap();
    let names: Vec<String> = state.unwrap().items.iter().map(|i| i.path().join("/")).collect();
    assert_eq!(names, vec!["b.txt", "docs/c.txt"], "the newer deletion first, the restored one gone");

    let docs = LostAndFound::new(index.clone(), vec!["docs".into()]);
    assert_eq!(docs.page(None).unwrap().items.iter().map(|i| i.name().to_string()).collect::<Vec<_>>(), vec!["c.txt"], "only deletions inside the app's folder");
}
