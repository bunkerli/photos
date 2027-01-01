//! Permanent deletion over an in-memory server that keeps a commit log, index pointers and blobs
//! the way the backend does (features.md "Permanent deletion").

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use bunkerli_app::lost_found::{DeletedIndex, LostAndFound, LostAndFoundList};
use bunkerli_app::purge::{Purger, owner_of};
use bunkerli_app::session::VaultSession;
use bunkerli_client::{ApiResult, BoxFuture, Client, Http, Request, Response};
use bunkerli_core::blobs::MemoryBlobs;
use bunkerli_core::store::Store as CoreStore;
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_core::vault::{Op, PathEntry, Vault};
use serde_json::{Value, json};

struct Server {
    commits: Mutex<Vec<Value>>,
    pointers: Mutex<HashMap<String, Value>>,
    blobs: Arc<MemoryBlobs>,
    epoch: Mutex<u64>,
    refuse_index_once: Mutex<bool>,
    allow_delete: Mutex<bool>,
    delete_replies: Mutex<Vec<(u16, Value)>>,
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
            if route.ends_with("/blob/config") {
                return reply(200, json!({"pack_size": -1, "allow_delete": *self.allow_delete.lock().unwrap(), "delete_epoch": *self.epoch.lock().unwrap()}));
            }
            if route.ends_with("/blob/delete") {
                let mut epoch = self.epoch.lock().unwrap();
                if let Some((status, forced)) = self.delete_replies.lock().unwrap().pop() {
                    if forced["error"] == "delete_epoch_changed" {
                        *epoch += 1;
                        return reply(status, json!({"error": "delete_epoch_changed", "delete_epoch": *epoch}));
                    }
                    return reply(status, forced);
                }
                if body["head_n"].as_u64() != Some(commits.len() as u64) {
                    return reply(409, json!({"error": "head_moved", "head_n": commits.len()}));
                }
                if body["delete_epoch"].as_u64() != Some(*epoch) {
                    return reply(409, json!({"error": "delete_epoch_changed", "delete_epoch": *epoch}));
                }
                let deleted = body["hashes"].as_array().unwrap().iter().filter(|h| self.blobs.remove(h.as_str().unwrap())).count();
                *epoch += 1;
                return reply(200, json!({"deleted": deleted, "bytes": 0, "delete_epoch": *epoch}));
            }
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
                if std::mem::take(&mut *self.refuse_index_once.lock().unwrap()) {
                    return reply(409, json!({"current": pointers.get(name)}));
                }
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
    tmp: tempfile::TempDir,
    blobs: Arc<MemoryBlobs>,
    server: Arc<Server>,
    session: Arc<VaultSession>,
    root: Mutex<Option<String>>,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let blobs = MemoryBlobs::new();
        let server = Arc::new(Server { commits: Mutex::default(), pointers: Mutex::default(), blobs: blobs.clone(), epoch: Mutex::new(0), refuse_index_once: Mutex::new(false), allow_delete: Mutex::new(true), delete_replies: Mutex::default() });
        let key: bunkerli_crypto::crypto::Key = std::array::from_fn(|i| i as u8);
        let dir = tmp.path().join("vault");
        std::fs::create_dir_all(&dir).unwrap();
        let session = Arc::new(VaultSession {
            server_url: "http://fake".into(),
            vault_id: "test-vault".into(),
            username: "tester".into(),
            vault_key: key,
            vault: Vault::new(key, blobs.clone()),
            core_store: Arc::new(CoreStore::open(&tmp.path().join("core.sqlite3")).unwrap()),
            client: Client::new("http://fake", server.clone()),
            dir,
            root: tmp.path().to_path_buf(),
        });
        World { tmp, blobs, server, session, root: Mutex::new(None) }
    }

    /// A file with `content`, stored for real so it has a manifest and chunks.
    fn file(&self, name: &str, id: &str, content: &str) -> TreeEntry {
        let source = self.tmp.path().join(format!("{id}.src"));
        std::fs::write(&source, content.repeat(2000)).unwrap();
        let batch = self.session.engine().batch();
        let added = batch.add_file(&source, &Op::default()).unwrap();
        batch.flush().unwrap();
        serde_json::from_value(json!({"name": name, "hash": added.hash, "type": "file", "size": added.size, "id": id})).unwrap()
    }

    fn commit(&self, next: String) {
        let mut root = self.root.lock().unwrap();
        let mut commits = self.server.commits.lock().unwrap();
        let seq = commits.len() + 1;
        commits.push(json!({"ts": format!("2026-10-{:02}T12:00:00Z", seq), "parents": root.iter().collect::<Vec<_>>(), "root_hash": next, "seq": seq}));
        *root = Some(next);
    }

    fn set(&self, entries: Vec<(Vec<&str>, TreeEntry)>) {
        let batch = self.session.engine().batch();
        let root = self.root.lock().unwrap().clone();
        let entries = entries.into_iter().map(|(p, entry)| PathEntry { path: p.iter().map(|s| s.to_string()).collect(), entry }).collect();
        let next = batch.set_entries(root.as_deref(), entries, false).unwrap();
        batch.flush().unwrap();
        self.commit(next);
    }

    fn remove(&self, paths: &[&[&str]]) {
        let batch = self.session.engine().batch();
        let root = self.root.lock().unwrap().clone();
        let next = batch.remove_entries(root.as_deref(), paths.iter().map(|p| p.iter().map(|s| s.to_string()).collect()).collect()).unwrap();
        batch.flush().unwrap();
        self.commit(next);
    }

    fn chunks(&self, entry: &TreeEntry) -> Vec<String> {
        self.session.engine().read_manifest(&entry.hash).unwrap().chunks
    }
}

#[test]
fn deletes_what_only_the_items_held_keeps_what_a_live_copy_shares_and_tombstones_every_version() {
    let w = World::new();
    let alpha_v1 = w.file("alpha.txt", "ALPHA", "first ");
    let shared = w.file("shared.txt", "SHARED", "shared ");
    let copy = TreeEntry { name: "copy.txt".into(), id: Some("COPY".into()), ..shared.clone() };
    let thumb = w.file("ALPHA.jpg", "THUMB", "thumbnail ");
    w.set(vec![(vec!["Files", "alpha.txt"], alpha_v1.clone()), (vec!["Files", "shared.txt"], shared.clone()), (vec!["Files", ".thumbs", "ALPHA.jpg"], thumb.clone())]);
    let alpha_v2 = w.file("alpha.txt", "ALPHA", "second ");
    w.set(vec![(vec!["Files", "alpha.txt"], alpha_v2.clone()), (vec!["Files", "copy.txt"], copy)]);
    w.remove(&[&["Files", "alpha.txt"], &["Files", "shared.txt"], &["Files", ".thumbs", "ALPHA.jpg"]]);

    let index = DeletedIndex::new(w.session.clone());
    assert!(index.catch_up(&|| true));
    let purger = Purger::new(w.session.clone());
    let list = LostAndFoundList::open(LostAndFound::new(index.clone(), vec!["Files".into()]).with_purged(purger.purged.clone())).unwrap();
    let chosen: Vec<_> = list.items().iter().filter(|i| i.name() != "ALPHA.jpg").cloned().collect();
    assert_eq!(chosen.len(), 2);

    let report = purger.purge(&chosen).unwrap();

    let held = w.blobs.keys();
    for gone in [&alpha_v1, &alpha_v2, &thumb] {
        assert!(!held.contains(&gone.hash), "{} should be gone", gone.name);
    }
    assert!(held.contains(&shared.hash), "the copy at the head still uses it");
    assert!(w.chunks(&shared).iter().all(|c| held.contains(c)));
    assert_eq!(report.items, 2);
    assert!(purger.purged.is_tombstone(&alpha_v1) && purger.purged.is_tombstone(&alpha_v2));
    assert!(purger.purged.is_tombstone(&shared), "the removed item is a tombstone even though its content stays for the copy");
    assert!(!purger.purged.is_tombstone(&TreeEntry { id: Some("COPY".into()), ..shared.clone() }));
    assert!(purger.purged.is_tombstone(&TreeEntry { kind: EntryKind::File, ..thumb.clone() }), "its thumbnail went with it");
    assert_eq!(owner_of(&alpha_v1), "ALPHA");
    let purged_root = w.server.pointers.lock().unwrap()["purged.v1"]["root_hash"].as_str().unwrap().to_string();
    let replayed = w.session.engine().index_scan(&purged_root, Some("x/"), 100).unwrap();
    let at_three: Vec<_> = replayed.iter().filter(|r| r.k.starts_with("x/000000000003/000000000001/")).collect();
    assert_eq!(at_three.len() as u64, report.blobs, "a mirror replays exactly what the server deleted, after commit 3");

    let reopened = LostAndFoundList::open(LostAndFound::new(index, vec!["Files".into()]).with_purged(purger.purged.clone())).unwrap();
    assert!(reopened.items().iter().all(|i| i.name() == "ALPHA.jpg" || !chosen.contains(i)));
}

#[test]
fn a_change_whose_content_was_deleted_elsewhere_keeps_the_lost_files_as_tombstones() {
    let w = World::new();
    let kept = w.file("kept.txt", "KEPT", "kept ");
    w.set(vec![(vec!["Files", "kept.txt"], kept.clone())]);
    let head = w.root.lock().unwrap().clone().unwrap();
    let purger = Purger::new(w.session.clone());
    assert_eq!(purger.revalidate(None, &head).unwrap(), 0, "everything is still there");

    let whole = w.file("whole.txt", "WHOLE", "whole ");
    let no_manifest = w.file("gone.txt", "GONE", "gone ");
    let no_chunk = w.file("half.txt", "HALF", "half ");
    let batch = w.session.engine().batch();
    let entries = [("whole.txt", &whole), ("gone.txt", &no_manifest), ("half.txt", &no_chunk)]
        .into_iter()
        .map(|(name, e)| PathEntry { path: vec!["Files".into(), "new".into(), "deeper".into(), name.into()], entry: e.clone() })
        .collect();
    let pending = batch.set_entries(Some(&head), entries, false).unwrap();
    batch.flush().unwrap();
    w.blobs.remove(&no_manifest.hash);
    w.blobs.remove(&w.chunks(&no_chunk)[0]);

    *w.server.refuse_index_once.lock().unwrap() = true;
    assert_eq!(purger.revalidate(Some(&head), &pending).unwrap(), 2);
    assert!(purger.purged.is_tombstone(&no_manifest) && purger.purged.is_tombstone(&no_chunk));
    assert!(!purger.purged.is_tombstone(&whole));
    assert_eq!(purger.revalidate(Some(&head), &pending).unwrap(), 0, "tombstones are not checked again");

    let lost = w.file("lost.txt", "LOST", "lost ");
    let batch = w.session.engine().batch();
    let later = batch.set_entries(Some(&pending), vec![PathEntry { path: vec!["Files".into(), "lost.txt".into()], entry: lost.clone() }], false).unwrap();
    batch.flush().unwrap();
    w.blobs.remove(&lost.hash);
    assert_eq!(purger.revalidate(Some(&pending), &later).unwrap(), 1, "a second deletion extends the index");
}

fn deleted(w: &World) -> (Arc<DeletedIndex>, Vec<bunkerli_app::lost_found::DeletedItem>) {
    let index = DeletedIndex::new(w.session.clone());
    assert!(index.catch_up(&|| true));
    let list = LostAndFoundList::open(LostAndFound::new(index.clone(), vec!["Files".into()])).unwrap();
    (index, list.items().to_vec())
}

#[test]
fn a_deletion_works_out_again_when_the_vault_moves_and_gives_up_when_it_keeps_moving() {
    let w = World::new();
    let a = w.file("a.txt", "A", "a ");
    let b = w.file("b.txt", "B", "b ");
    w.set(vec![(vec!["Files", "a.txt"], a.clone()), (vec!["Files", "b.txt"], b.clone())]);
    w.remove(&[&["Files", "a.txt"], &["Files", "b.txt"]]);
    let (_, items) = deleted(&w);
    let purger = Purger::new(w.session.clone());

    *w.server.allow_delete.lock().unwrap() = false;
    assert!(!purger.allowed().unwrap());
    assert!(purger.catch_up(&|| true), "nothing to index where nothing may be deleted");
    assert!(purger.purge(&items).unwrap_err().to_string().contains("does not allow"));
    *w.server.allow_delete.lock().unwrap() = true;

    assert!(!purger.catch_up(&|| false), "stopped before it started");
    let asked = std::sync::atomic::AtomicUsize::new(0);
    assert!(!purger.catch_up(&|| asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0), "stopped between commits");
    *w.server.refuse_index_once.lock().unwrap() = true;
    assert!(purger.catch_up(&|| true), "a pointer written meanwhile is read again");

    let busy = || (409, json!({"error": "head_moved", "head_n": 99}));
    w.set(vec![(vec!["Files", "b.txt"], b.clone())]);
    *w.server.delete_replies.lock().unwrap() = vec![(409, json!({"error": "delete_epoch_changed"})), busy()];
    let report = purger.purge(&items).unwrap();
    assert_eq!((report.items, report.kept), (1, 1), "b is back in the vault and is kept");
    assert!(purger.purged.is_tombstone(&a) && !purger.purged.is_tombstone(&b));
    assert!(purger.purged.is_purged(Some("A"), "") && !purger.purged.is_purged(None, &b.hash));

    w.remove(&[&["Files", "b.txt"]]);
    let (_, items) = deleted(&w);
    *w.server.delete_replies.lock().unwrap() = vec![busy(); 8];
    assert!(purger.purge(&items).unwrap_err().to_string().contains("kept changing"));
    *w.server.delete_replies.lock().unwrap() = vec![(500, json!({"error": "broken"}))];
    assert!(purger.purge(&items).is_err());
    assert!(purger.purged.refresh(&w.session).unwrap());
    assert!(purger.purged.is_tombstone(&b), "what a failed deletion may have removed stays a tombstone");
}

#[test]
fn items_being_deleted_are_hidden_until_the_deletion_ends() {
    let w = World::new();
    let a = w.file("a.txt", "A", "a ");
    w.set(vec![(vec!["Files", "a.txt"], a)]);
    w.remove(&[&["Files", "a.txt"]]);
    let (index, items) = deleted(&w);
    let purger = Purger::new(w.session.clone());
    purger.purged.mark_pending(items.iter().map(|i| i.key()));
    let list = LostAndFoundList::open(LostAndFound::new(index.clone(), vec!["Files".into()]).with_purged(purger.purged.clone())).unwrap();
    assert!(list.items().is_empty());
    assert!(Purger::new(w.session.clone()).purged.hides(&items[0]), "kept on disk for the next start");
    purger.purged.clear_pending(&[items[0].key()]);
    let list = LostAndFoundList::open(LostAndFound::new(index, vec!["Files".into()]).with_purged(purger.purged.clone())).unwrap();
    assert_eq!(list.items().len(), 1);

    std::fs::remove_dir_all(&w.session.dir).unwrap();
    purger.purged.mark_pending([items[0].key()]);
    assert!(purger.purged.hides(&items[0]), "kept in memory when it cannot be saved");
}
