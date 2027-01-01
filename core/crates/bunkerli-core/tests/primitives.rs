mod common;

use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::Ordering;

use common::rig::{Rig, fake_hash, file, strs};
use serde_json::{Value, json};
use bunkerli_core::Error;
use bunkerli_core::primitives::{self, Ctx, OpEdit, Substitution};
use bunkerli_core::roots::edits::{Edit, Target};
use bunkerli_core::roots::placeholder::placeholder_hash;
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_core::tree::photo_index::{PhotoRecord, record_key, record_to_json};
use bunkerli_core::vault::{Engine, PathEntry, Vault};

type Listing = BTreeMap<Vec<String>, (EntryKind, String, Option<String>)>;

/// What the host does with the primitives: keeps the confirmed and local roots, the unpushed
/// edits, the substitutions and the item statuses, and feeds each answer into the next call.
struct Host {
    rig: Rig,
    confirmed: Option<String>,
    local: Option<String>,
    edits: Vec<OpEdit>,
    subs: Vec<Substitution>,
    statuses: BTreeMap<String, (Vec<String>, String)>,
    blob_dir: std::path::PathBuf,
}

const STAMP: &str = "2026-09-30T10-00-00-000Z";
const COPY: &str = "(conflicted copy dev-a 2026-09-30T10-00-00-000Z)";

impl Host {
    fn new(name: &str) -> Host {
        let rig = Rig::new(name);
        let blob_dir = rig.dir.join("blobs");
        Host { rig, confirmed: None, local: None, edits: Vec::new(), subs: Vec::new(), statuses: BTreeMap::new(), blob_dir }
    }

    fn seeded(name: &str, entries: Vec<(Vec<String>, TreeEntry)>) -> Host {
        let mut host = Host::new(name);
        let root = host.rig.seed(entries);
        host.confirmed = Some(root.clone());
        host.local = Some(root);
        host
    }

    fn engine(&self) -> Engine {
        self.rig.engine()
    }

    fn call<T>(&self, f: impl FnOnce(&Ctx) -> T) -> T {
        let engine = self.engine();
        f(&Ctx { engine: &engine, store: &self.rig.store, blob_dir: Some(&self.blob_dir) })
    }

    /// Makes `requests` as step 0 of operation `op` on the local root.
    fn draft(&mut self, op: &str, requests: Value) -> Value {
        let answer = self.try_draft(op, requests).unwrap();
        answer
    }

    fn try_draft(&mut self, op: &str, requests: Value) -> bunkerli_core::Result<Value> {
        let a = json!({ "root": "vault", "base": self.local, "op": op, "requests": requests });
        let answer = self.call(|c| primitives::draft_apply(c, &a))?;
        self.local = answer["root"].as_str().map(str::to_string);
        let edits: Vec<OpEdit> = answer["edits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                let mut e = e.clone();
                e["op"] = json!(op);
                e["step"] = json!(0);
                serde_json::from_value(e).unwrap()
            })
            .collect();
        self.edits.extend(edits);
        let subs: Vec<Substitution> = serde_json::from_value(answer["substitutions"].clone()).unwrap();
        self.subs.extend(subs);
        self.apply_statuses(&answer["status_changes"]);
        Ok(answer)
    }

    fn set_files(&mut self, files: Vec<(&[&str], TreeEntry)>) -> Value {
        let files: Vec<Value> = files.into_iter().map(|(p, e)| json!({ "path": strs(p), "entry": e })).collect();
        self.draft("op", json!([{ "kind": "set_files", "files": files }]))
    }

    fn remove(&mut self, paths: &[&[&str]]) -> Value {
        let paths: Vec<Vec<String>> = paths.iter().map(|p| strs(p)).collect();
        self.draft("op", json!([{ "kind": "remove", "paths": paths }]))
    }

    /// The order the contract gives: sets, clears and drops as listed, then every move at once
    /// (so items swapping places end in each other's), then the conflict marks.
    fn apply_statuses(&mut self, changes: &Value) {
        let path_of = |v: &Value| -> Vec<String> { v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect() };
        let mut moves: Vec<(String, String)> = Vec::new();
        let mut conflicts: Vec<Vec<String>> = Vec::new();
        for c in changes.as_array().unwrap() {
            match c["kind"].as_str().unwrap() {
                "set" => {
                    self.statuses.insert(c["item"].as_str().unwrap().into(), (path_of(&c["path"]), c["state"].as_str().unwrap().into()));
                }
                "clear" => {
                    self.statuses.remove(c["item"].as_str().unwrap());
                }
                "drop" => {
                    let prefix = path_of(&c["prefix"]);
                    self.statuses.retain(|_, (p, _)| !p.starts_with(&prefix));
                }
                "move" => moves.push((path_of(&c["from"]).join("/"), path_of(&c["to"]).join("/"))),
                "conflicted" => conflicts.push(path_of(&c["path"])),
                other => panic!("unknown status change {other}"),
            }
        }
        let marker = |k: usize| format!("\u{1}{k}\u{2}");
        for (k, (from, _)) in moves.iter().enumerate() {
            for (p, _) in self.statuses.values_mut() {
                let joined = p.join("/");
                if joined == *from || joined.starts_with(&format!("{from}/")) {
                    *p = vec![format!("{}{}", marker(k), &joined[from.len()..])];
                }
            }
        }
        for (k, (_, to)) in moves.iter().enumerate() {
            for (p, _) in self.statuses.values_mut() {
                if p.len() == 1 && p[0].starts_with(&marker(k)) {
                    let rest = p[0][marker(k).len()..].to_string();
                    *p = format!("{to}{rest}").split('/').filter(|s| !s.is_empty()).map(str::to_string).collect();
                }
            }
        }
        for path in conflicts {
            let item = self.statuses.iter().find(|(_, (p, _))| p == &path).map(|(i, _)| i.clone()).unwrap_or_else(|| format!("path:{}", path.join("/")));
            self.statuses.insert(item, (path, "conflicted".into()));
        }
    }

    fn list_root(&self, root: Option<&str>) -> Listing {
        let mut out = Listing::new();
        let Some(root) = root else { return out };
        let engine = self.engine();
        let mut todo = vec![(root.to_string(), Vec::<String>::new())];
        while let Some((dir, path)) = todo.pop() {
            for e in engine.read_dir(&dir).unwrap() {
                let mut p = path.clone();
                p.push(e.name.clone());
                if e.kind == EntryKind::Dir {
                    todo.push((e.hash.clone(), p.clone()));
                }
                out.insert(p, (e.kind, e.hash, e.id));
            }
        }
        out
    }

    fn list(&self) -> Listing {
        self.list_root(self.local.as_deref())
    }

    fn replay(&self, base: Option<&str>) -> (Option<String>, Value) {
        let edits: Vec<Value> = self.edits.iter().map(|e| serde_json::to_value(&e.edit).unwrap()).collect();
        let a = json!({ "base": base, "edits": edits, "substitutions": self.subs });
        let answer = self.call(|c| primitives::apply_edits(c, &a)).unwrap();
        (answer["root"].as_str().map(str::to_string), answer["mismatches"].clone())
    }

    /// Another device's commit on top of the confirmed head, made by `work`.
    fn theirs(&self, work: impl FnOnce(&bunkerli_core::vault::Batch, Option<String>) -> Option<String>) -> Option<String> {
        let batch = Engine::new(Vault::new(common::rig::KEY, self.rig.mem.clone())).batch();
        let root = work(&batch, self.confirmed.clone());
        batch.flush().unwrap();
        root
    }

    /// The host's side of a rebase: what it stores from the answer, which is also checked to fit.
    fn rebase(&mut self, theirs: Option<String>) -> Value {
        let a = json!({ "old_confirmed": self.confirmed, "new_confirmed": theirs, "edits": self.edits, "substitutions": self.subs, "device": "dev-a", "stamp": STAMP });
        let answer = self.call(|c| primitives::rebase(c, &a)).unwrap();
        self.confirmed = theirs.clone();
        self.local = answer["root"].as_str().map(str::to_string);
        self.edits = serde_json::from_value(answer["edits"].clone()).unwrap();
        self.apply_statuses(&answer["status_changes"]);
        let (replayed, mismatches) = self.replay(theirs.as_deref());
        assert!(mismatches.as_array().unwrap().is_empty(), "the rewritten edits must fit the new head");
        assert_eq!(replayed, self.local, "the local head is the new head plus the edits");
        answer
    }
}

fn set(batch: &bunkerli_core::vault::Batch, root: Option<String>, path: &[&str], entry: TreeEntry) -> Option<String> {
    Some(batch.set_entries(root.as_deref(), vec![PathEntry { path: strs(path), entry }], true).unwrap())
}

fn remove(batch: &bunkerli_core::vault::Batch, root: Option<String>, path: &[&str]) -> Option<String> {
    Some(batch.remove_entries(root.as_deref(), vec![strs(path)]).unwrap())
}

fn hash_of(l: &Listing, path: &[&str]) -> String {
    l[&strs(path)].1.clone()
}

#[test]
fn the_diff_size_counts_a_file_replaced_by_a_folder_once_and_stops_at_the_limit() {
    let mut h = Host::new("prim-diff-size");
    let files: Vec<Value> = (0..40).map(|i| json!({ "path": [format!("f{i}.txt")], "entry": file(&format!("f{i}.txt"), &fake_hash(100 + i)) })).collect();
    h.draft("op", json!([{ "kind": "set_files", "files": files }, { "kind": "set_files", "files": [{ "path": ["x"], "entry": file("x", &fake_hash(1)) }] }]));
    let before = h.local.clone().unwrap();
    h.draft("op2", json!([{ "kind": "remove", "paths": [["x"]] }, { "kind": "set_files", "files": [{ "path": ["x", "y.txt"], "entry": file("y.txt", &fake_hash(2)) }] }]));
    let after = h.local.clone().unwrap();
    let engine = h.engine();
    assert_eq!(engine.tree_diff(Some(&before), Some(&after)).unwrap().len(), 1);
    assert_eq!(engine.tree_diff_size(Some(&before), Some(&after), 10, &[]).unwrap(), 1);
    assert_eq!(engine.tree_diff_size(None, Some(&after), 100, &[]).unwrap(), 41);
    assert_eq!(engine.tree_diff_size(None, Some(&after), 5, &[]).unwrap(), 5);
}

// ---- drafting

#[test]
fn a_draft_writes_no_blobs_and_its_root_is_readable_by_every_reader() {
    let mut h = Host::new("prim-readers");
    h.draft(
        "op",
        json!([
            { "kind": "set_files", "files": [
                { "path": ["docs", "a.txt"], "entry": file("a.txt", &fake_hash(1)) },
                { "path": ["b.txt"], "entry": file("b.txt", &fake_hash(2)) } ] },
            { "kind": "edit_records", "index_path": ["docs", ".photos.v1"],
              "ops": [{ "op": "create", "record": { "key": record_key(5, "x"), "thumb": fake_hash(9) } }] }
        ]),
    );
    let root = h.local.clone().unwrap();
    assert_eq!(h.rig.mem.puts.load(Ordering::Relaxed), 0);
    let engine = h.engine();
    let top: Vec<String> = engine.read_dir(&root).unwrap().into_iter().map(|e| e.name).collect();
    assert_eq!(top, ["docs", "b.txt"]);
    assert_eq!(engine.lookup_path(&root, &strs(&["docs", "a.txt"])).unwrap().unwrap().hash, fake_hash(1));
    let paths: HashSet<String> = engine.tree_diff(None, Some(&root)).unwrap().into_iter().map(|c| c.path).collect();
    assert_eq!(paths, HashSet::from(["docs".to_string(), "b.txt".to_string()]));
    assert_eq!(engine.tree_diff_size(None, Some(&root), 10, &[]).unwrap(), 2);
    assert_eq!(engine.tree_diff_size(None, Some(&root), 1, &[]).unwrap(), 1);
    assert_eq!(engine.tree_diff_size(None, Some(&root), 10, &strs(&["b.txt"])).unwrap(), 1);
    assert_eq!(engine.tree_diff_size(Some(&root), Some(&root), 10, &[]).unwrap(), 0);
    let index = engine.lookup_path(&root, &strs(&["docs", ".photos.v1"])).unwrap().unwrap();
    assert_eq!(index.kind, EntryKind::Index);
    assert_eq!(engine.photo_index_read(&index.hash).unwrap().len(), 1);
    assert_eq!(h.rig.mem.gets.load(Ordering::Relaxed), 0);
}

#[test]
fn a_draft_that_fails_halfway_makes_no_root_and_keeps_no_nodes() {
    let mut h = Host::new("prim-atomic");
    h.set_files(vec![(&["a"], file("a", &fake_hash(1)))]);
    let before = h.local.clone();
    let nodes = |h: &Host| h.rig.store.read(|db| Ok(db.query_row("SELECT count(*) FROM nodes", [], |r| r.get::<_, i64>(0))?)).unwrap();
    let count = nodes(&h);
    let answer = h.try_draft(
        "op",
        json!([
            { "kind": "set_files", "files": [{ "path": ["b"], "entry": file("b", &fake_hash(2)) }] },
            { "kind": "move", "moves": [{ "source": ["nope"], "destination": [], "name": "x" }] }
        ]),
    );
    assert!(matches!(answer, Err(Error::NotFound(_))));
    assert_eq!(h.local, before);
    assert_eq!(nodes(&h), count, "the nodes of the first request were not kept either");
}

#[test]
fn the_same_edits_through_a_draft_and_an_upload_batch_give_the_same_root() {
    let mut h = Host::new("prim-same-root");
    let files: Vec<Value> = (0..40).map(|i| json!({ "path": ["deep", format!("d{}", i % 3), format!("f{i}")], "entry": file(&format!("f{i}"), &fake_hash(i)) })).collect();
    h.draft(
        "op",
        json!([
            { "kind": "create_folders", "folders": [{ "path": ["empty"], "item_id": "folder-id" }] },
            { "kind": "set_files", "files": files },
            { "kind": "move", "moves": [{ "source": ["deep", "d0"], "destination": ["empty"], "name": "moved" }] },
            { "kind": "remove", "paths": [["deep", "d1", "f1"]] },
            { "kind": "edit_records", "index_path": ["lib", ".photos.v1"], "ops": [{ "op": "create", "record": { "key": record_key(1, "k") } }] }
        ]),
    );
    let local = h.local.clone();
    let edits: Vec<bunkerli_core::roots::edits::Edit> = h.edits.iter().map(|e| e.edit.clone()).collect();
    let upload = h.engine().batch();
    let (root, mismatches) = bunkerli_core::roots::edits::apply_edits_cas(&upload, None, &edits).unwrap();
    upload.flush().unwrap();
    assert!(mismatches.is_empty());
    assert_eq!(root, local);
    assert!(h.rig.mem.puts.load(Ordering::Relaxed) > 0);
}

#[test]
fn a_folder_is_created_empty_only_when_nothing_is_created_inside_it() {
    let mut h = Host::new("prim-empty-folder");
    h.draft(
        "op",
        json!([
            { "kind": "create_folders", "folders": [{ "path": ["with"], "item_id": "with-id" }, { "path": ["without"], "item_id": "without-id" }], "contents": [["with", "f"]] },
            { "kind": "set_files", "files": [{ "path": ["with", "f"], "entry": file("f", &fake_hash(1)) }] }
        ]),
    );
    let l = h.list();
    assert_eq!(l[&strs(&["without"])].2.as_deref(), Some("without-id"));
    assert_ne!(l[&strs(&["with"])].2.as_deref(), Some("with-id"));
    assert!(l.contains_key(&strs(&["with", "f"])));
}

#[test]
fn moves_keep_identity_and_take_a_free_name() {
    let mut h = Host::new("prim-moves");
    let mut a = file("a.txt", &fake_hash(1));
    a.id = Some("id-a".into());
    a.modified = Some(77);
    h.set_files(vec![(&["src", "a.txt"], a), (&["dst", "a.txt"], file("a.txt", &fake_hash(2)))]);
    h.statuses.insert("id-a".into(), (strs(&["src", "a.txt"]), "waiting".into()));
    let answer = h.draft("op", json!([{ "kind": "move", "moves": [{ "source": ["src", "a.txt"], "destination": ["dst"], "name": "a.txt" }] }]));
    assert_eq!(answer["results"][0]["placed"], json!([["dst", "a (2).txt"]]));
    assert_eq!(answer["status_changes"], json!([{ "kind": "move", "from": ["src", "a.txt"], "to": ["dst", "a (2).txt"] }]));
    assert_eq!(h.statuses["id-a"].0, strs(&["dst", "a (2).txt"]), "the item's status followed it");
    let l = h.list();
    assert_eq!(l[&strs(&["dst", "a (2).txt"])].2.as_deref(), Some("id-a"));
    assert_eq!(hash_of(&l, &["dst", "a (2).txt"]), fake_hash(1));
    assert!(!l.contains_key(&strs(&["src", "a.txt"])));
    assert_eq!(hash_of(&l, &["dst", "a.txt"]), fake_hash(2));
    let refused = h.try_draft("op", json!([{ "kind": "move", "moves": [{ "source": ["nope"], "destination": [], "name": "x" }] }]));
    assert!(matches!(refused, Err(Error::NotFound(_))));
}

#[test]
fn restores_put_the_entry_back_or_under_a_free_name() {
    let mut h = Host::new("prim-restores");
    let mut e = file("a.txt", &fake_hash(1));
    e.id = Some("id-a".into());
    h.set_files(vec![(&["a.txt"], e)]);
    let entry = h.list()[&strs(&["a.txt"])].clone();
    let restored = TreeEntry { hash: entry.1.clone(), id: entry.2.clone(), ..file("a.txt", &entry.1) };
    h.remove(&[&["a.txt"]]);
    h.set_files(vec![(&["a.txt"], file("a.txt", &fake_hash(2)))]);
    let answer = h.draft(
        "op",
        json!([{ "kind": "restore", "items": [
            { "parent": [], "name": "a.txt", "entry": restored },
            { "parent": ["gone"], "name": "a.txt", "entry": restored } ] }]),
    );
    assert_eq!(answer["results"][0]["placed"], json!([["a (2).txt"], ["gone", "a.txt"]]));
    let l = h.list();
    assert_eq!((l[&strs(&["a (2).txt"])].2.as_deref(), hash_of(&l, &["a (2).txt"])), (Some("id-a"), fake_hash(1)));
    assert_eq!(hash_of(&l, &["a.txt"]), fake_hash(2));
}

#[test]
fn removing_drops_the_statuses_under_the_path() {
    let mut h = Host::new("prim-drop");
    h.set_files(vec![(&["d", "a"], file("a", &fake_hash(1))), (&["d", "b"], file("b", &fake_hash(2))), (&["keep"], file("keep", &fake_hash(3)))]);
    h.statuses.insert("a".into(), (strs(&["d", "a"]), "waiting".into()));
    h.statuses.insert("b".into(), (strs(&["d", "b"]), "waiting".into()));
    h.statuses.insert("k".into(), (strs(&["keep"]), "waiting".into()));
    let answer = h.remove(&[&["d"]]);
    assert_eq!(answer["status_changes"], json!([{ "kind": "drop", "prefix": ["d"] }]));
    assert_eq!(h.statuses.keys().collect::<Vec<_>>(), ["k"]);
}

#[test]
fn two_items_swapping_places_end_in_each_others_status() {
    let mut h = Host::new("prim-swap");
    h.set_files(vec![(&["x"], file("x", &fake_hash(1))), (&["y"], file("y", &fake_hash(2)))]);
    h.statuses.insert("ix".into(), (strs(&["x"]), "waiting".into()));
    h.statuses.insert("iy".into(), (strs(&["y"]), "failed".into()));
    h.apply_statuses(&json!([{ "kind": "move", "from": ["x"], "to": ["y"] }, { "kind": "move", "from": ["y"], "to": ["x"] }]));
    assert_eq!(h.statuses["ix"].0, strs(&["y"]));
    assert_eq!(h.statuses["iy"].0, strs(&["x"]));
}

#[test]
fn a_path_value_in_a_record_is_resolved_to_the_files_hash_and_a_missing_one_is_dropped() {
    let mut h = Host::new("prim-index-paths");
    h.set_files(vec![(&["lib", ".thumbs", "t1.thumb"], file("t1.thumb", &fake_hash(7)))]);
    let key = record_key(9, "one");
    h.draft(
        "op",
        json!([{ "kind": "edit_records", "index_path": ["lib", ".photos.v1"], "ops": [{ "op": "create", "record": {
            "key": key, "thumb": { "path": ["lib", ".thumbs", "t1.thumb"] }, "stack": { "path": ["lib", "missing"] } } }] }]),
    );
    let root = h.local.clone().unwrap();
    let engine = h.engine();
    let idx = engine.lookup_path(&root, &strs(&["lib", ".photos.v1"])).unwrap().unwrap();
    let records = engine.photo_index_read(&idx.hash).unwrap();
    assert_eq!(records.len(), 1);
    let j = record_to_json(&records[0]);
    assert_eq!(j["thumb"], fake_hash(7));
    assert!(j.get("stack").is_none());
}

#[test]
fn a_record_edit_reports_what_it_skipped_and_what_clashed() {
    let mut h = Host::new("prim-record-outcome");
    let key = record_key(9, "gone");
    let answer = h.draft("op", json!([{ "kind": "edit_records", "index_path": ["lib", ".photos.v1"], "ops": [{ "op": "flag", "key": key, "bits": 1, "on": true }] }]));
    assert_eq!(answer["results"][0]["skipped"], 1);
    assert_eq!(answer["results"][0]["conflicts"], json!([]));
}

#[test]
fn a_record_edit_finding_the_record_already_as_wanted_is_not_a_clash() {
    let h = Host::new("prim-record-already-gone");
    let key = record_key(9, "gone");
    let edit = Edit {
        root: "vault".into(),
        target: Target::Record { index: strs(&["lib", ".photos.v1"]), key: key.clone() },
        before: Some(json!({ "cbor": "a201183c0258202f1e7ab47e417b92e52e25b02271bcd57182d582082c475febb5627341f554da", "key": key })),
        after: None,
    };
    let batch = h.engine().batch();
    let (_, mismatches) = bunkerli_core::roots::edits::apply_edits_cas(&batch, h.confirmed.clone(), &[edit]).unwrap();
    assert!(mismatches.is_empty(), "a delete of a record that is not there has nothing to reconcile");
}

#[test]
fn a_placeholder_is_never_fetched_and_a_substitution_is_reported_as_data() {
    let mut h = Host::new("prim-placeholders");
    let p = placeholder_hash("op-1", &strs(&["a", "b.jpg"]));
    h.set_files(vec![(&["a", "b.jpg"], file("b.jpg", &p))]);
    let root = h.local.clone().unwrap();
    let gets = h.rig.mem.gets.load(Ordering::Relaxed);
    let entry = h.engine().lookup_path(&root, &strs(&["a", "b.jpg"])).unwrap().unwrap();
    assert!(matches!(h.engine().read_manifest(&entry.hash), Err(Error::NotUploaded(_))));
    assert_eq!(h.rig.mem.gets.load(Ordering::Relaxed), gets);

    let answer = h.draft("op", json!([{ "kind": "substitute", "placeholder": p, "hash": fake_hash(4), "size": 12, "at": ["a", "b.jpg"] }]));
    assert_eq!(answer["substitutions"], json!([{ "placeholder": p, "hash": fake_hash(4), "size": 12 }]));
    let now = h.list();
    assert_eq!(hash_of(&now, &["a", "b.jpg"]), fake_hash(4));
    let (replayed, mismatches) = h.replay(None);
    assert!(mismatches.as_array().unwrap().is_empty());
    assert_eq!(replayed, h.local, "replaying the edits and the substitution gives the same root");
}

#[test]
fn an_edit_whose_before_no_longer_holds_is_reported_and_skipped() {
    let mut h = Host::new("prim-cas");
    h.set_files(vec![(&["a"], file("a", &fake_hash(1)))]);
    let mut stale = h.edits.last().unwrap().edit.clone();
    stale.before = Some(serde_json::to_value(file("a", &fake_hash(99))).unwrap());
    stale.after = Some(serde_json::to_value(file("a", &fake_hash(5))).unwrap());
    let a = json!({ "base": h.local, "edits": [stale.clone()], "substitutions": [] });
    let answer = h.call(|c| primitives::apply_edits(c, &a)).unwrap();
    assert_eq!(answer["root"].as_str().map(str::to_string), h.local);
    let mismatches = answer["mismatches"].as_array().unwrap();
    assert_eq!(mismatches.len(), 1);
    assert_eq!(mismatches[0]["position"], 0);
    assert!(matches!(serde_json::from_value::<Target>(mismatches[0]["edit"]["target"].clone()).unwrap(), Target::Path(p) if p == strs(&["a"])));
}

#[test]
fn a_path_edit_finding_the_path_already_as_wanted_is_not_a_clash() {
    let mut found = file("labels", &fake_hash(2));
    found.id = Some("labels-id".into());
    let h = Host::seeded("prim-cas-already-wanted", vec![(strs(&["Photos", "labels"]), found.clone())]);
    let changed = Edit {
        root: "vault".into(),
        target: Target::Path(strs(&["Photos", "labels"])),
        before: Some(serde_json::to_value(file("labels", &fake_hash(1))).unwrap()),
        after: Some(serde_json::to_value(&found).unwrap()),
    };
    let gone = Edit {
        root: "vault".into(),
        target: Target::Path(strs(&["Photos", "never-there"])),
        before: Some(serde_json::to_value(file("never-there", &fake_hash(3))).unwrap()),
        after: None,
    };
    let batch = h.engine().batch();
    let (root, mismatches) = bunkerli_core::roots::edits::apply_edits_cas(&batch, h.confirmed.clone(), &[changed, gone]).unwrap();
    assert!(mismatches.is_empty(), "an edit that is already done, or a delete of what is not there, has nothing to reconcile: {:?}", mismatches.iter().map(|m| (m.position, m.current.clone())).collect::<Vec<_>>());
    assert_eq!(root, h.confirmed, "and it changes nothing");
}

#[test]
fn a_path_edit_that_matches_neither_before_nor_after_is_still_a_clash() {
    let h = Host::seeded("prim-cas-neither", vec![(strs(&["Photos", "labels"]), file("labels", &fake_hash(2)))]);
    let edit = Edit {
        root: "vault".into(),
        target: Target::Path(strs(&["Photos", "labels"])),
        before: Some(serde_json::to_value(file("labels", &fake_hash(1))).unwrap()),
        after: Some(serde_json::to_value(file("labels", &fake_hash(3))).unwrap()),
    };
    let batch = h.engine().batch();
    let (_, mismatches) = bunkerli_core::roots::edits::apply_edits_cas(&batch, h.confirmed.clone(), &[edit]).unwrap();
    assert_eq!(mismatches.len(), 1);
}

#[test]
fn a_file_edit_accepts_the_same_content_with_different_source_timestamps() {
    let mut found = file("labels", &fake_hash(1));
    found.id = Some("labels-id".into());
    found.size = Some(677);
    found.modified = Some(1);
    found.created = Some(1);
    let h = Host::seeded("prim-cas-timestamps", vec![(strs(&["Photos", "labels"]), found.clone())]);

    let mut expected = found.clone();
    expected.modified = Some(2);
    expected.created = Some(2);
    let mut wanted = expected.clone();
    wanted.hash = fake_hash(2);
    wanted.size = Some(687);
    wanted.modified = Some(3);
    wanted.created = Some(3);
    let edit = Edit {
        root: "vault".into(),
        target: Target::Path(strs(&["Photos", "labels"])),
        before: Some(serde_json::to_value(expected).unwrap()),
        after: Some(serde_json::to_value(&wanted).unwrap()),
    };

    let batch = h.engine().batch();
    let (root, mismatches) = bunkerli_core::roots::edits::apply_edits_cas(&batch, h.confirmed.clone(), &[edit]).unwrap();
    assert!(mismatches.is_empty());
    batch.flush().unwrap();
    let applied = h.engine().lookup_path(root.as_deref().unwrap(), &strs(&["Photos", "labels"])).unwrap().unwrap();
    assert_eq!(applied, wanted);
}

#[test]
fn a_scripted_run_of_every_kind_of_change_gives_the_expected_tree_at_each_step_and_replays_to_the_same_root() {
    let mut h = Host::new("prim-scripted");
    let (h1, h2, h3, h4) = (fake_hash(1), fake_hash(2), fake_hash(3), fake_hash(4));
    let files = |h: &Host| -> BTreeMap<Vec<String>, String> { h.list().into_iter().filter(|(_, v)| v.0 == EntryKind::File).map(|(p, v)| (p, v.1)).collect() };
    let want = |pairs: &[(&[&str], &String)]| -> BTreeMap<Vec<String>, String> { pairs.iter().map(|(p, h)| (strs(p), (*h).clone())).collect() };

    h.set_files(vec![(&["a", "x.txt"], file("x.txt", &h1)), (&["a", "b", "y.txt"], file("y.txt", &h2))]);
    assert_eq!(files(&h), want(&[(&["a", "x.txt"], &h1), (&["a", "b", "y.txt"], &h2)]));
    h.set_files(vec![(&["a", "x.txt"], file("x.txt", &h3))]);
    assert_eq!(files(&h), want(&[(&["a", "x.txt"], &h3), (&["a", "b", "y.txt"], &h2)]), "a file replaced in place");
    h.draft("op", json!([{ "kind": "move", "moves": [{ "source": ["a", "b"], "destination": ["c"], "name": "b" }] }]));
    assert_eq!(files(&h), want(&[(&["a", "x.txt"], &h3), (&["c", "b", "y.txt"], &h2)]), "a folder moved into a new one");
    h.draft("op", json!([{ "kind": "move", "moves": [{ "source": ["c", "b", "y.txt"], "destination": ["a"], "name": "x.txt" }] }]));
    assert_eq!(files(&h), want(&[(&["a", "x.txt"], &h3), (&["a", "x (2).txt"], &h2)]), "a file moved onto a taken name keeps both");
    h.remove(&[&["c"]]);
    h.set_files(vec![(&["a", "x.txt"], file("x.txt", &h4))]);
    h.remove(&[&["a", "x.txt"]]);
    h.set_files(vec![(&["a", "x.txt"], file("x.txt", &h1))]);
    assert_eq!(files(&h), want(&[(&["a", "x.txt"], &h1), (&["a", "x (2).txt"], &h2)]), "a path deleted and made again");

    let index = strs(&["photos", ".photos.v1"]);
    let key = record_key(100, "p1");
    h.draft("op", json!([{ "kind": "edit_records", "index_path": index, "ops": [{ "op": "create", "record": { "key": key, "flags": 1 } }] }]));
    h.draft(
        "op",
        json!([{ "kind": "edit_records", "index_path": index, "ops": [
            { "op": "flag", "key": key, "bits": 2, "on": true },
            { "op": "set", "key": key, "field": "stack", "from": null, "to": "s1" } ] }]),
    );
    let read = |h: &Host| -> Vec<PhotoRecord> {
        let root = h.local.clone().unwrap();
        let idx = h.engine().lookup_path(&root, &index).unwrap();
        idx.map(|i| h.engine().photo_index_read(&i.hash).unwrap()).unwrap_or_default()
    };
    let records = read(&h);
    assert_eq!(records.len(), 1);
    let j = record_to_json(&records[0]);
    assert_eq!((j["flags"].as_u64(), j["stack"].as_str()), (Some(3), Some("s1")));
    h.draft("op", json!([{ "kind": "edit_records", "index_path": index, "ops": [{ "op": "delete", "key": key }] }]));
    assert!(read(&h).is_empty());

    let (replayed, mismatches) = h.replay(None);
    assert!(mismatches.as_array().unwrap().is_empty());
    assert_eq!(replayed, h.local);
}

// ---- rebase: the conflict table

fn at(h: &Host, path: &[&str]) -> TreeEntry {
    h.engine().lookup_path(h.local.as_deref().unwrap(), &strs(path)).unwrap().expect("an entry at the path")
}

fn edited(name: &str, n: u64, modified: u64) -> TreeEntry {
    TreeEntry { modified: Some(modified), ..file(name, &fake_hash(n)) }
}

#[test]
fn both_changed_the_same_file_it_stays_one_file_with_the_later_edit_shown() {
    for (ours_at, theirs_at, shown, kept) in [(20, 10, 2, 3), (10, 20, 3, 2)] {
        let mut h = Host::seeded("prim-rebase-both", vec![(strs(&["d", "photo.jpg"]), edited("photo.jpg", 1, 1))]);
        let id = h.list()[&strs(&["d", "photo.jpg"])].2.clone();
        h.set_files(vec![(&["d", "photo.jpg"], edited("photo.jpg", 2, ours_at))]);
        h.statuses.insert("mine".into(), (strs(&["d", "photo.jpg"]), "waiting".into()));
        let theirs = h.theirs(|b, r| set(b, r, &["d", "photo.jpg"], TreeEntry { id: id.clone(), ..edited("photo.jpg", 3, theirs_at) }));
        let answer = h.rebase(theirs);
        assert_eq!(h.list().len(), 2, "no copy beside it");
        let e = at(&h, &["d", "photo.jpg"]);
        assert_eq!((e.hash, e.id), (fake_hash(shown), id.clone()));
        assert_eq!(e.conflicts.iter().map(|v| v.hash.clone()).collect::<Vec<_>>(), [fake_hash(kept)]);
        assert_eq!(answer["conflicts"][0]["copy"], Value::Null);
        assert_eq!(h.statuses["mine"], (strs(&["d", "photo.jpg"]), "waiting".to_string()), "no conflicted flag on the item");
    }
}

/// A host whose `a.txt` shows our later edit (hash 2) with theirs (hash 3) unresolved.
fn conflicted(name: &str) -> Host {
    let mut h = Host::seeded(name, vec![(strs(&["a.txt"]), edited("a.txt", 1, 1))]);
    h.set_files(vec![(&["a.txt"], edited("a.txt", 2, 20))]);
    let theirs = h.theirs(|b, r| set(b, r, &["a.txt"], edited("a.txt", 3, 10)));
    h.rebase(theirs);
    h
}

#[test]
fn a_losing_version_still_uploading_gets_its_real_hash_when_the_upload_finishes() {
    let mut h = Host::seeded("prim-conflict-placeholder", vec![(strs(&["a.txt"]), edited("a.txt", 1, 1))]);
    let p = placeholder_hash("op", &strs(&["a.txt"]));
    h.set_files(vec![(&["a.txt"], TreeEntry { modified: Some(5), ..file("a.txt", &p) })]);
    let theirs = h.theirs(|b, r| set(b, r, &["a.txt"], edited("a.txt", 3, 10)));
    h.rebase(theirs);
    assert_eq!(at(&h, &["a.txt"]).conflicts[0].hash, p);
    h.draft("op", json!([{ "kind": "substitute", "placeholder": p, "hash": fake_hash(4), "size": 12, "at": ["a.txt"] }]));
    let e = at(&h, &["a.txt"]);
    assert_eq!((e.hash, e.conflicts[0].hash.clone(), e.conflicts[0].size), (fake_hash(3), fake_hash(4), Some(12)));
    let (replayed, mismatches) = h.replay(h.confirmed.clone().as_deref());
    assert!(mismatches.as_array().unwrap().is_empty());
    assert_eq!(replayed, h.local, "the pushed edits carry the real hash");
}

#[test]
fn a_new_version_of_a_file_keeps_its_unresolved_versions() {
    let mut h = conflicted("prim-conflict-save");
    h.set_files(vec![(&["a.txt"], edited("a.txt", 4, 30))]);
    let e = at(&h, &["a.txt"]);
    assert_eq!(e.hash, fake_hash(4));
    assert_eq!(e.conflicts.iter().map(|v| v.hash.clone()).collect::<Vec<_>>(), [fake_hash(3)], "saving again leaves the conflict open");
}

#[test]
fn resolving_keeps_one_version_or_all_of_them_and_fails_once_the_file_changed() {
    let mut h = conflicted("prim-resolve-one");
    let e = at(&h, &["a.txt"]);
    h.draft("op", json!([{ "kind": "resolve_conflict", "path": ["a.txt"], "keep": fake_hash(3), "expected": e }]));
    let kept = at(&h, &["a.txt"]);
    assert_eq!((kept.hash, kept.modified, kept.conflicts.len(), h.list().len()), (fake_hash(3), Some(10), 0, 1));
    assert!(h.try_draft("op", json!([{ "kind": "resolve_conflict", "path": ["a.txt"], "expected": e }])).is_err(), "resolving what is no longer there fails");

    let mut h = conflicted("prim-resolve-all");
    let e = at(&h, &["a.txt"]);
    let answer = h.draft("op", json!([{ "kind": "resolve_conflict", "path": ["a.txt"], "expected": e }]));
    assert_eq!(answer["results"][0]["placed"], json!([["a (2).txt"]]));
    let l = h.list();
    assert_eq!((hash_of(&l, &["a.txt"]), hash_of(&l, &["a (2).txt"])), (fake_hash(2), fake_hash(3)));
    assert!(at(&h, &["a.txt"]).conflicts.is_empty());
    assert_ne!(l[&strs(&["a.txt"])].2, l[&strs(&["a (2).txt"])].2, "the extra file is a new item");
    let (replayed, mismatches) = h.replay(h.confirmed.clone().as_deref());
    assert!(mismatches.as_array().unwrap().is_empty());
    assert_eq!(replayed, h.local);
}

#[test]
fn we_deleted_and_the_server_changed_the_servers_change_stands() {
    let mut h = Host::seeded("prim-rebase-del-changed", vec![(strs(&["a.txt"]), file("a.txt", &fake_hash(1))), (strs(&["b.txt"]), file("b.txt", &fake_hash(2)))]);
    h.remove(&[&["a.txt"]]);
    let theirs = h.theirs(|b, r| set(b, r, &["a.txt"], file("a.txt", &fake_hash(9))));
    h.rebase(theirs);
    assert_eq!(hash_of(&h.list(), &["a.txt"]), fake_hash(9));
    assert!(h.edits.is_empty(), "the delete was dropped");
}

#[test]
fn the_server_deleted_and_we_changed_ours_stands() {
    let mut h = Host::seeded("prim-rebase-changed-del", vec![(strs(&["a.txt"]), file("a.txt", &fake_hash(1))), (strs(&["b.txt"]), file("b.txt", &fake_hash(2)))]);
    h.set_files(vec![(&["a.txt"], file("a.txt", &fake_hash(5)))]);
    let theirs = h.theirs(|b, r| remove(b, r, &["a.txt"]));
    h.rebase(theirs);
    assert_eq!(hash_of(&h.list(), &["a.txt"]), fake_hash(5));
    assert_eq!(h.edits.len(), 1);
}

#[test]
fn the_server_deleted_a_folder_we_edited_inside_and_it_comes_back_with_our_edit() {
    let mut h = Host::seeded(
        "prim-rebase-folder-gone",
        vec![
            (strs(&["dir", "one.txt"]), file("one.txt", &fake_hash(1))),
            (strs(&["dir", "two.txt"]), file("two.txt", &fake_hash(2))),
            (strs(&["other"]), file("other", &fake_hash(3))),
        ],
    );
    let folder_id = h.list()[&strs(&["dir"])].2.clone();
    h.set_files(vec![(&["dir", "two.txt"], file("two.txt", &fake_hash(7)))]);
    let theirs = h.theirs(|b, r| remove(b, r, &["dir"]));
    h.rebase(theirs);
    let l = h.list();
    assert_eq!(hash_of(&l, &["dir", "two.txt"]), fake_hash(7));
    assert!(!l.contains_key(&strs(&["dir", "one.txt"])), "only our edit comes back");
    assert_eq!(l[&strs(&["dir"])].2, folder_id, "the folder keeps its identity");
}

#[test]
fn we_deleted_a_folder_the_server_edited_inside_the_servers_folder_becomes_a_copy() {
    let mut h = Host::seeded("prim-rebase-folder-edited", vec![(strs(&["dir", "one.txt"]), file("one.txt", &fake_hash(1))), (strs(&["other"]), file("other", &fake_hash(3)))]);
    h.remove(&[&["dir"]]);
    let theirs = h.theirs(|b, r| set(b, r, &["dir", "one.txt"], file("one.txt", &fake_hash(8))));
    let answer = h.rebase(theirs);
    let l = h.list();
    assert!(!l.contains_key(&strs(&["dir"])), "our delete stands");
    let copy = format!("dir {COPY}");
    assert_eq!(hash_of(&l, &[&copy, "one.txt"]), fake_hash(8));
    assert_eq!(answer["conflicts"].as_array().unwrap().len(), 1);
}

#[test]
fn both_made_the_same_thing_and_both_made_the_same_folder() {
    let mut h = Host::seeded("prim-rebase-same", vec![(strs(&["x"]), file("x", &fake_hash(1)))]);
    h.set_files(vec![(&["same.txt"], file("same.txt", &fake_hash(4))), (&["shared", "mine.txt"], file("mine.txt", &fake_hash(5)))]);
    let theirs = h.theirs(|b, r| {
        let r = set(b, r, &["same.txt"], file("same.txt", &fake_hash(4)));
        set(b, r, &["shared", "theirs.txt"], file("theirs.txt", &fake_hash(6)))
    });
    h.rebase(theirs);
    let l = h.list();
    assert_eq!(hash_of(&l, &["same.txt"]), fake_hash(4));
    assert!(l.contains_key(&strs(&["shared", "mine.txt"])) && l.contains_key(&strs(&["shared", "theirs.txt"])), "one folder holding both");
    assert!(!l.keys().any(|k| k[0].contains("conflicted")));
    assert!(h.edits.iter().all(|e| !matches!(&e.edit.target, Target::Path(p) if p == &strs(&["same.txt"]))), "nothing left to do for the file both made");
}

#[test]
fn records_merge_field_by_field_with_the_value_set_last_shown_and_the_other_kept() {
    let index = strs(&["Photos", ".photos.v1"]);
    let key = record_key(1, "p");
    let mut h = Host::seeded("prim-rebase-records", vec![(strs(&["Photos", "keep"]), file("keep", &fake_hash(1)))]);
    h.draft("op", json!([{ "kind": "edit_records", "index_path": index, "ops": [
        { "op": "create", "record": { "key": key, "flags": 1 } },
        { "op": "set", "key": key, "field": "stack", "from": null, "to": "ours", "at": 20 },
    ] }]));
    let theirs = h.theirs(|b, r| {
        let mut record = PhotoRecord {
            key: key.clone(),
            fields: [(1u64, bunkerli_core::cbor::Value::Uint(2)), (5u64, bunkerli_core::cbor::Value::Text("theirs".into())), (4u64, bunkerli_core::cbor::Value::Text("legacy".into()))].into(),
        };
        record.set_times(&[(5u64, 10u64)].into());
        b.photo_index_put(r.as_deref(), &index, vec![(key.clone(), Some(record))], None).unwrap()
    });
    let answer = h.rebase(theirs);
    let root = h.local.clone().unwrap();
    let idx = h.engine().lookup_path(&root, &index).unwrap().unwrap();
    let stored = h.engine().photo_index_read(&idx.hash).unwrap().remove(0);
    let j = record_to_json(&stored);
    assert_eq!(j["stack"], "ours", "set later than theirs");
    assert_eq!(stored.conflicts()[&5], vec![(Some(bunkerli_core::cbor::Value::Text("theirs".into())), 10)], "theirs is kept unresolved");
    assert_eq!(j["conflicts"]["stack"]["others"][0]["value"], "theirs");
    assert_eq!(stored.fields.get(&4), Some(&bunkerli_core::cbor::Value::Text("legacy".into())), "their field we never touched is kept");
    assert_eq!(j["flags"].as_u64().unwrap(), 3, "flag bits merge");
    assert_eq!(answer["record_conflicts"].as_array().unwrap().len(), 1);
    assert_eq!(answer["record_conflicts"][0]["field"], 5);
}

#[test]
fn changes_to_different_places_just_stack() {
    let mut h = Host::seeded("prim-rebase-disjoint", vec![(strs(&["a"]), file("a", &fake_hash(1))), (strs(&["b"]), file("b", &fake_hash(2)))]);
    h.remove(&[&["a"]]);
    let theirs = h.theirs(|b, r| set(b, r, &["b"], file("b", &fake_hash(9))));
    let answer = h.rebase(theirs);
    let l = h.list();
    assert!(!l.contains_key(&strs(&["a"])) && hash_of(&l, &["b"]) == fake_hash(9));
    assert!(answer["conflicts"].as_array().unwrap().is_empty());
}

#[test]
fn rebasing_onto_the_head_it_already_has_changes_nothing() {
    let mut h = Host::seeded("prim-rebase-same-head", vec![(strs(&["a"]), file("a", &fake_hash(1)))]);
    h.set_files(vec![(&["b"], file("b", &fake_hash(2)))]);
    let (before, edits) = (h.local.clone(), h.edits.clone());
    h.rebase(h.confirmed.clone());
    assert_eq!((h.local.clone(), h.edits.clone()), (before, edits));
}

// ---- pushing

#[test]
fn push_prepare_refuses_a_root_with_a_placeholder_and_resolves_one_that_was_substituted() {
    let mut h = Host::seeded("prim-push-prepare", vec![(strs(&["seed"]), file("seed", &fake_hash(1)))]);
    let p = placeholder_hash("op-1", &strs(&["up", "a.bin"]));
    h.set_files(vec![(&["up", "a.bin"], file("a.bin", &p))]);
    let edits: Vec<Value> = h.edits.iter().map(|e| serde_json::to_value(&e.edit).unwrap()).collect();
    let refused = h.call(|c| primitives::push_prepare(c, &json!({ "confirmed": h.confirmed, "edits": edits, "substitutions": [] })));
    assert!(matches!(refused, Err(Error::NotUploaded(_))));

    h.draft("op-1", json!([{ "kind": "substitute", "placeholder": p, "hash": fake_hash(5), "size": 3 }]));
    let edits: Vec<Value> = h.edits.iter().map(|e| serde_json::to_value(&e.edit).unwrap()).collect();
    let prepared = h.call(|c| primitives::push_prepare(c, &json!({ "confirmed": h.confirmed, "edits": edits, "substitutions": h.subs }))).unwrap();
    let root = prepared["root"].as_str().unwrap().to_string();
    assert!(prepared["mismatches"].as_array().unwrap().is_empty());
    let l = h.list_root(Some(&root));
    assert_eq!(hash_of(&l, &["up", "a.bin"]), fake_hash(5));
}

#[test]
fn push_prepare_accepts_a_placeholder_entry_that_a_later_edit_removed() {
    let mut h = Host::seeded("prim-push-dropped", vec![(strs(&["seed"]), file("seed", &fake_hash(1)))]);
    let p = placeholder_hash("op-1", &strs(&["up", "t.jpg"]));
    h.set_files(vec![(&["up", "t.jpg"], file("t.jpg", &p))]);
    h.draft("op-1", json!([{ "kind": "remove", "paths": [["up", "t.jpg"]] }]));
    let edits: Vec<Value> = h.edits.iter().map(|e| serde_json::to_value(&e.edit).unwrap()).collect();
    let prepared = h.call(|c| primitives::push_prepare(c, &json!({ "confirmed": h.confirmed, "edits": edits, "substitutions": h.subs }))).unwrap();
    assert!(prepared["mismatches"].as_array().unwrap().is_empty());
    let l = h.list_root(Some(prepared["root"].as_str().unwrap()));
    assert!(!l.contains_key(&strs(&["up", "t.jpg"])));
}

fn total_puts(h: &Host) -> usize {
    h.rig.mem.puts.load(Ordering::Relaxed)
}

#[test]
fn push_upload_sends_exactly_the_unpushed_nodes_under_the_root_and_a_second_call_sends_nothing() {
    let mut h = Host::seeded("prim-push-upload", vec![(strs(&["old", "f"]), file("f", &fake_hash(1)))]);
    h.set_files(vec![(&["new", "deep", "g"], file("g", &fake_hash(2)))]);
    let root = h.local.clone().unwrap();
    let puts = total_puts(&h);
    let first = h.call(|c| primitives::push_upload(c, &json!({ "root": root }))).unwrap();
    let sent = first["nodes"].as_u64().unwrap() as usize;
    assert!(sent >= 3, "the root, new and deep were made here");
    assert_eq!(total_puts(&h) - puts, sent);
    assert!(h.engine().lookup_path(&root, &strs(&["new", "deep", "g"])).unwrap().is_some());
    let again = h.call(|c| primitives::push_upload(c, &json!({ "root": root }))).unwrap();
    assert_eq!(again["nodes"], 0);
    assert_eq!(total_puts(&h) - puts, sent, "nothing more was sent");

    let untouched = h.confirmed.clone().unwrap();
    let old = h.call(|c| primitives::push_upload(c, &json!({ "root": untouched }))).unwrap();
    assert_eq!(old["nodes"], 0, "the server's own root is not sent again");
}

#[test]
fn push_upload_sends_the_node_of_an_empty_folder() {
    let mut h = Host::new("prim-push-empty");
    h.draft("op", json!([{ "kind": "create_folders", "folders": [{ "path": ["made", "inner"], "item_id": "f" }] }]));
    let root = h.local.clone().unwrap();
    h.call(|c| primitives::push_upload(c, &json!({ "root": root }))).unwrap();
    let fresh = Engine::new(Vault::new(common::rig::KEY, h.rig.mem.clone()));
    let inner = fresh.lookup_path(&root, &strs(&["made", "inner"])).unwrap().unwrap();
    assert_eq!(inner.kind, EntryKind::Dir);
    assert!(fresh.read_dir(&inner.hash).unwrap().is_empty());
}

// ---- changes between two roots

#[test]
fn a_move_gives_the_removal_before_the_addition() {
    let mut h = Host::seeded("prim-changes-move", vec![(strs(&["a", "x.txt"]), file("x.txt", &fake_hash(1)))]);
    h.draft("op", json!([{ "kind": "move", "moves": [{ "source": ["a", "x.txt"], "destination": ["b"], "name": "x.txt" }] }]));
    let answer = h.call(|c| primitives::item_changes(c, &json!({ "old": h.confirmed, "new": h.local, "under": [] }))).unwrap();
    let changes = answer["changes"].as_array().unwrap();
    let kinds: Vec<(bool, bool)> = changes.iter().map(|c| (!c["old"].is_null(), !c["new"].is_null())).collect();
    let first_add = kinds.iter().position(|k| *k == (false, true)).unwrap();
    let last_removal = kinds.iter().rposition(|k| *k == (true, false)).unwrap();
    assert!(last_removal < first_add, "{kinds:?}");
    let gone = changes.iter().find(|c| c["old"]["kind"] == "entry" && c["new"].is_null() && c["old"]["path"] == json!(["a", "x.txt"]));
    assert!(gone.is_some());
    let added = changes.iter().find(|c| c["old"].is_null() && c["new"]["path"] == json!(["b", "x.txt"]));
    assert!(added.is_some());
}

#[test]
fn an_upload_finishing_is_flagged_uploaded() {
    let mut h = Host::new("prim-changes-uploaded");
    let p = placeholder_hash("op-1", &strs(&["a.bin"]));
    h.set_files(vec![(&["a.bin"], file("a.bin", &p))]);
    let before = h.local.clone();
    h.draft("op-1", json!([{ "kind": "substitute", "placeholder": p, "hash": fake_hash(5), "size": 1, "at": ["a.bin"] }]));
    let answer = h.call(|c| primitives::item_changes(c, &json!({ "old": before, "new": h.local, "under": [] }))).unwrap();
    let changes = answer["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0]["uploaded"], true);
    let other = h.call(|c| primitives::item_changes(c, &json!({ "old": null, "new": h.local, "under": [] }))).unwrap();
    assert_eq!(other["changes"][0]["uploaded"], false, "an item appearing is not an upload finishing");
}

#[test]
fn a_folder_added_whole_is_walked_and_records_of_an_index_are_items() {
    let mut h = Host::new("prim-changes-walk");
    h.draft(
        "op",
        json!([
            { "kind": "set_files", "files": [
                { "path": ["lib", "sub", "a"], "entry": file("a", &fake_hash(1)) },
                { "path": ["lib", "sub", "b"], "entry": file("b", &fake_hash(2)) } ] },
            { "kind": "edit_records", "index_path": ["lib", ".photos.v1"], "ops": [{ "op": "create", "record": { "key": record_key(1, "k") } }] }
        ]),
    );
    let answer = h.call(|c| primitives::item_changes(c, &json!({ "old": null, "new": h.local, "under": [] }))).unwrap();
    let changes = answer["changes"].as_array().unwrap();
    let entries: HashSet<String> =
        changes.iter().filter(|c| c["new"]["kind"] == "entry").map(|c| c["new"]["path"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect::<Vec<_>>().join("/")).collect();
    assert_eq!(entries, HashSet::from(["lib", "lib/sub", "lib/sub/a", "lib/sub/b", "lib/.photos.v1"].map(String::from)));
    assert_eq!(changes.iter().filter(|c| c["new"]["kind"] == "record").count(), 1);
    let narrowed = h.call(|c| primitives::item_changes(c, &json!({ "old": null, "new": h.local, "under": ["lib", "sub"] }))).unwrap();
    assert_eq!(narrowed["changes"].as_array().unwrap().len(), 2, "only what is under the folder followed");
}

// ---- blobs and collecting garbage

#[test]
fn an_encrypted_file_is_recorded_sent_once_and_forgotten() {
    let h = Host::new("prim-blobs");
    let source = h.rig.dir.join("src.bin");
    std::fs::write(&source, vec![7u8; 100_000]).unwrap();
    let enc = h.call(|c| primitives::encrypt_file_local(c, &json!({ "path": source, "op": "op-1" }))).unwrap();
    let blobs = enc["blobs"].as_array().unwrap().len();
    assert!(blobs >= 2, "chunk and manifest");
    assert_eq!(h.rig.mem.puts.load(Ordering::Relaxed), 0);
    let pending = h.call(|c| primitives::local_blobs_pending(c, &json!({ "ops": ["op-1"] }))).unwrap();
    assert_eq!(pending["items"].as_array().unwrap().len(), blobs);
    assert_eq!(pending["sent"], 0);
    let hashes: Vec<Value> = pending["items"].as_array().unwrap().iter().map(|i| i["hash"].clone()).collect();
    h.call(|c| primitives::send_blobs(c, &json!({ "hashes": hashes }))).unwrap();
    assert_eq!(total_puts(&h), blobs);
    let after = h.call(|c| primitives::local_blobs_pending(c, &json!({ "ops": ["op-1"] }))).unwrap();
    assert!(after["items"].as_array().unwrap().is_empty());
    assert_eq!(after["sent"], after["total"]);
    let deleted = h.call(|c| primitives::local_blobs_delete(c, &json!({ "ops": ["op-1"] }))).unwrap();
    assert_eq!(deleted["deleted"], blobs);
    let gone = h.call(|c| primitives::local_blobs_pending(c, &json!({ "ops": ["op-1"] }))).unwrap();
    assert_eq!(gone["total"], 0);
}

#[test]
fn a_batch_finds_its_own_blobs_and_adopts_ones_recorded_without_it() {
    let h = Host::new("prim-blobs-batch");
    let write = |name: &str, fill: u8| {
        let path = h.rig.dir.join(name);
        std::fs::write(&path, vec![fill; 50_000]).unwrap();
        path
    };
    let (a, b, c) = (write("a.bin", 1), write("b.bin", 2), write("c.bin", 3));
    h.call(|x| primitives::encrypt_file_local(x, &json!({ "path": a, "op": "op-a", "batch": "batch-1" }))).unwrap();
    h.call(|x| primitives::encrypt_file_local(x, &json!({ "path": b, "op": "op-b", "batch": "batch-2" }))).unwrap();
    h.call(|x| primitives::encrypt_file_local(x, &json!({ "path": c, "op": "op-c" }))).unwrap();
    let pending = |batch: &str| h.call(|x| primitives::local_blobs_pending(x, &json!({ "batch": batch }))).unwrap();
    let first = pending("batch-1");
    let ops: HashSet<String> = first["items"].as_array().unwrap().iter().map(|i| i["op"].as_str().unwrap().to_string()).collect();
    assert_eq!(ops, HashSet::from(["op-a".to_string()]), "only its own blobs");
    assert_eq!(first["unassigned"], true, "op-c's blobs have no batch yet");
    let adopted = h.call(|x| primitives::local_blobs_adopt(x, &json!({ "batch": "batch-1", "ops": ["op-a", "op-c"] }))).unwrap();
    assert!(adopted["adopted"].as_u64().unwrap() >= 1);
    let after = pending("batch-1");
    let ops: HashSet<String> = after["items"].as_array().unwrap().iter().map(|i| i["op"].as_str().unwrap().to_string()).collect();
    assert_eq!(ops, HashSet::from(["op-a".to_string(), "op-c".to_string()]));
    assert_eq!((after["unassigned"].as_bool(), after["sent"].as_i64()), (Some(false), Some(0)));
    assert!(after["total"].as_i64().unwrap() > first["total"].as_i64().unwrap());
}

#[test]
fn sending_reports_each_blob_once_as_it_lands_already_marked_sent() {
    let h = Host::new("prim-blobs-reported");
    let source = h.rig.dir.join("src.bin");
    let data: Vec<u8> = (0..3_000_000u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
    std::fs::write(&source, data).unwrap();
    h.call(|c| primitives::encrypt_file_local(c, &json!({ "path": source, "op": "op-1" }))).unwrap();
    let pending = h.call(|c| primitives::local_blobs_pending(c, &json!({ "ops": ["op-1"] }))).unwrap();
    let hashes: Vec<String> = pending["items"].as_array().unwrap().iter().map(|i| i["hash"].as_str().unwrap().to_string()).collect();
    assert!(hashes.len() >= 2);
    let heard = std::sync::Mutex::new(Vec::<(String, bool)>::new());
    h.call(|c| {
        primitives::send_blobs_reporting(c, &hashes, &|done: &[String]| {
            let (sent, _, _) = primitives::local_blobs_sent(c.store, &["op-1".to_string()]).unwrap();
            heard.lock().unwrap().extend(done.iter().map(|h| (h.clone(), sent > 0)));
        }, &bunkerli_core::vault::Op::default())
    })
    .unwrap();
    let heard = heard.into_inner().unwrap();
    let mut told: Vec<String> = heard.iter().map(|(h, _)| h.clone()).collect();
    told.sort();
    let mut all = hashes.clone();
    all.sort();
    assert_eq!(told, all, "every blob is told once");
    assert!(heard.iter().all(|(_, marked)| *marked), "a blob is marked sent before it is told");
}

#[test]
fn collecting_garbage_removes_the_nodes_of_an_abandoned_draft_and_keeps_the_ones_kept() {
    let mut h = Host::seeded("prim-gc", vec![(strs(&["base"]), file("base", &fake_hash(1)))]);
    h.set_files(vec![(&["kept", "f"], file("f", &fake_hash(2)))]);
    let kept = h.local.clone().unwrap();
    let abandoned = h
        .call(|c| primitives::draft_apply(c, &json!({ "root": "vault", "base": kept, "op": "lost", "requests": [{ "kind": "set_files", "files": [{ "path": ["lost", "g"], "entry": file("g", &fake_hash(3)) }] }] })))
        .unwrap();
    let lost_root = abandoned["root"].as_str().unwrap().to_string();
    let confirmed = h.confirmed.clone().unwrap();
    let answer = h.call(|c| primitives::local_gc(c, &json!({ "keep_roots": [confirmed, kept], "keep_blobs": [] }))).unwrap();
    assert!(answer["nodes"].as_u64().unwrap() >= 2, "the abandoned root and its new folder");
    let engine = h.engine();
    assert!(engine.read_dir(&kept).is_ok() && engine.lookup_path(&kept, &strs(&["kept", "f"])).unwrap().is_some());
    let gets = h.rig.mem.gets.load(Ordering::Relaxed);
    assert!(engine.read_dir(&lost_root).is_err(), "gone from the store, and the server never had it");
    assert!(h.rig.mem.gets.load(Ordering::Relaxed) > gets);
    let second = h.call(|c| primitives::local_gc(c, &json!({ "keep_roots": [h.confirmed, kept], "keep_blobs": [] }))).unwrap();
    assert_eq!(second["nodes"], 0);
}

#[test]
fn collecting_garbage_keeps_only_the_blobs_named() {
    let h = Host::new("prim-gc-blobs");
    let (a, b) = (h.rig.dir.join("a.bin"), h.rig.dir.join("b.bin"));
    std::fs::write(&a, vec![1u8; 10_000]).unwrap();
    std::fs::write(&b, vec![2u8; 10_000]).unwrap();
    let ea = h.call(|c| primitives::encrypt_file_local(c, &json!({ "path": a, "op": "op-a" }))).unwrap();
    h.call(|c| primitives::encrypt_file_local(c, &json!({ "path": b, "op": "op-b" }))).unwrap();
    let keep: Vec<Value> = ea["blobs"].as_array().unwrap().iter().map(|b| b["hash"].clone()).collect();
    let answer = h.call(|c| primitives::local_gc(c, &json!({ "keep_roots": [], "keep_blobs": keep }))).unwrap();
    assert!(answer["blobs"].as_u64().unwrap() >= 2);
    let a_left = h.call(|c| primitives::local_blobs_pending(c, &json!({ "ops": ["op-a"] }))).unwrap();
    let b_left = h.call(|c| primitives::local_blobs_pending(c, &json!({ "ops": ["op-b"] }))).unwrap();
    assert_eq!((a_left["items"].as_array().unwrap().len() > 0, b_left["items"].as_array().unwrap().len()), (true, 0));
}

#[test]
fn collecting_garbage_keeps_the_blobs_of_the_operations_named() {
    let h = Host::new("prim-gc-ops");
    let (a, b) = (h.rig.dir.join("a.bin"), h.rig.dir.join("b.bin"));
    std::fs::write(&a, vec![1u8; 10_000]).unwrap();
    std::fs::write(&b, vec![2u8; 10_000]).unwrap();
    h.call(|c| primitives::encrypt_file_local(c, &json!({ "path": a, "op": "op-a" }))).unwrap();
    h.call(|c| primitives::encrypt_file_local(c, &json!({ "path": b, "op": "op-b" }))).unwrap();
    h.call(|c| primitives::local_gc(c, &json!({ "keep_roots": [], "keep_ops": ["op-b"] }))).unwrap();
    let a_left = h.call(|c| primitives::local_blobs_pending(c, &json!({ "ops": ["op-a"] }))).unwrap();
    let b_left = h.call(|c| primitives::local_blobs_pending(c, &json!({ "ops": ["op-b"] }))).unwrap();
    assert_eq!((a_left["items"].as_array().unwrap().len(), b_left["items"].as_array().unwrap().len() > 0), (0, true));
}

#[test]
fn trimming_the_node_cache_removes_nodes_the_server_has_and_never_the_ones_it_lacks() {
    let mut h = Host::seeded("prim-trim", (0..30).map(|i| (strs(&[&format!("d{i}"), "f"]), file("f", &fake_hash(i)))).collect());
    h.set_files(vec![(&["local", "x"], file("x", &fake_hash(99)))]);
    let root = h.local.clone().unwrap();
    let evicted = h.call(|c| primitives::node_cache_trim(c, &json!({ "max_bytes": 0 }))).unwrap()["evicted"].as_u64().unwrap();
    assert!(evicted > 0);
    assert!(h.engine().lookup_path(&root, &strs(&["local", "x"])).unwrap().is_some(), "the unpushed nodes stayed");
    let sent = h.call(|c| primitives::push_upload(c, &json!({ "root": root }))).unwrap();
    assert!(sent["nodes"].as_u64().unwrap() >= 2);
}

#[test]
fn consecutive_substitutions_share_a_rewrite_and_repeated_paths_keep_request_order() {
    let mut h = Host::new("prim-substitute-run");
    let a = placeholder_hash("a", &strs(&["Photos", "a"]));
    let b = placeholder_hash("b", &strs(&["Photos", "b"]));
    h.set_files(vec![(&["Photos", "a"], file("a", &a)), (&["Photos", "b"], file("b", &b))]);
    let answer = h.draft("resolve", json!([
        {"kind": "substitute", "placeholder": a, "hash": fake_hash(1), "size": 10, "at": ["Photos", "a"]},
        {"kind": "substitute", "placeholder": b, "hash": fake_hash(2), "size": 20, "at": ["Photos", "b"]},
        {"kind": "substitute", "placeholder": fake_hash(1), "hash": fake_hash(3), "size": 30, "at": ["Photos", "a"]}
    ]));
    assert_eq!(hash_of(&h.list(), &["Photos", "a"]), fake_hash(3));
    assert_eq!(hash_of(&h.list(), &["Photos", "b"]), fake_hash(2));
    assert_eq!(answer["edit_owners"], json!([0, 1, 2]));
    assert_eq!(answer["results"], json!([null, null, null]));
    assert_eq!(answer["edits"].as_array().unwrap().len(), 3);
}

#[test]
fn a_mixed_core_batch_keeps_each_requests_edits_and_statuses_identifiable() {
    let h = Host::new("prim-batch-owners");
    let a = placeholder_hash("a", &strs(&["Photos", "a"]));
    let b = placeholder_hash("b", &strs(&["Photos", "b"]));
    let first = record_key(1, "a");
    let second = record_key(2, "b");
    let answer = h.call(|ctx| primitives::draft_apply(ctx, &json!({
        "op": "batch", "batch": true, "requests": [
            {"kind": "set_files", "files": [{"path": ["Photos", "a"], "entry": file("a", &a)}]},
            {"kind": "set_files", "files": [{"path": ["Photos", "b"], "entry": file("b", &b)}]},
            {"kind": "substitute", "placeholder": a, "hash": fake_hash(1), "size": 1, "at": ["Photos", "a"]},
            {"kind": "substitute", "placeholder": b, "hash": fake_hash(2), "size": 2, "at": ["Photos", "b"]},
            {"kind": "edit_records", "index_path": ["Photos", ".photos.v1"], "ops": [{"op": "create", "record": {"key": first, "thumb": {"path": ["Photos", "a"]}}}]},
            {"kind": "edit_records", "index_path": ["Photos", ".photos.v1"], "ops": [{"op": "create", "record": {"key": second, "thumb": {"path": ["Photos", "b"]}}}]},
            {"kind": "remove", "paths": [["Photos", "b"]]}
        ]
    }))).unwrap();
    let edits = answer["edits"].as_array().unwrap();
    let owners = answer["edit_owners"].as_array().unwrap();
    assert_eq!(edits.len(), owners.len());
    for (edit, owner) in edits.iter().zip(owners) {
        let target: Target = serde_json::from_value(edit["target"].clone()).unwrap();
        match target {
            Target::Record { key, .. } => assert_eq!(owner.as_u64(), Some(if key == first { 4 } else { 5 })),
            Target::Substitute(hash) => assert_eq!(owner.as_u64(), Some(if hash == a { 2 } else { 3 })),
            Target::Path(path) if path == strs(&["Photos", "b"]) => {
                assert_eq!(owner.as_u64(), Some(if edit["after"].is_null() { 6 } else { 1 }));
            }
            _ => {}
        }
    }
    assert_eq!(answer["status_owners"], json!([6]));
    let root = answer["root"].as_str().unwrap();
    let index = h.engine().lookup_path(root, &strs(&["Photos", ".photos.v1"])).unwrap().unwrap();
    assert_eq!(h.engine().photo_index_read(&index.hash).unwrap().len(), 2);
}

#[test]
fn undoing_a_created_folder_preserves_another_operations_children() {
    let mut h = Host::new("prim-batch-undo-folder");
    let made = h.draft("first", json!([{"kind": "set_files", "files": [{"path": ["Photos", "a"], "entry": file("a", &fake_hash(1))}]}]));
    h.set_files(vec![(&["Photos", "b"], file("b", &fake_hash(2)))]);
    let edits: Vec<bunkerli_core::roots::edits::Edit> = serde_json::from_value(made["edits"].clone()).unwrap();
    let reversed: Vec<_> = edits.iter().rev().map(|edit| edit.reversed()).collect();
    let answer = h.draft("discard", json!([{"kind": "apply_untracked", "edits": reversed}]));
    assert_eq!(hash_of(&h.list(), &["Photos", "b"]), fake_hash(2));
    assert!(!h.list().contains_key(&strs(&["Photos", "a"])));
    assert_eq!(answer["results"][0]["mismatches"].as_array().unwrap().len(), 1);
}

fn sidecar_entry(h: &Host, props: &str, modified: u64) -> TreeEntry {
    let xml = format!(r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/">{props}</rdf:Description></rdf:RDF></x:xmpmeta>"#);
    let path = h.rig.dir.join(format!("side-{modified}.xmp"));
    std::fs::write(&path, xml).unwrap();
    let batch = h.engine().batch();
    let added = batch.add_file(&path, &bunkerli_core::vault::Op::default()).unwrap();
    batch.flush().unwrap();
    TreeEntry { size: Some(added.size), modified: Some(modified), ..file("p1.xmp", &added.hash) }
}

#[test]
fn a_sidecar_both_changed_is_merged_per_property_in_a_rebase_and_the_clash_goes_to_the_record() {
    use bunkerli_core::tree::photo_index::field;
    let side = ["Photos", "Library", ".meta", "p1.xmp"];
    let index = strs(&["Photos", "Library", ".photos.v1"]);
    let mut h = Host::new("prim-rebase-sidecar");
    let first = sidecar_entry(&h, "<xmp:Rating>1</xmp:Rating>", 1);
    let root = h.rig.seed(vec![(strs(&side), first)]);
    let key = record_key(5, "p1");
    let batch = h.engine().batch();
    let record = PhotoRecord { key: key.clone(), fields: [(1u64, bunkerli_core::cbor::Value::Uint(1))].into() };
    let root = batch.photo_index_put(Some(&root), &index, vec![(key.clone(), Some(record))], None).unwrap().unwrap();
    batch.flush().unwrap();
    (h.confirmed, h.local) = (Some(root.clone()), Some(root));
    let ours = sidecar_entry(&h, "<xmp:Rating>4</xmp:Rating>", 10);
    h.set_files(vec![(&side, ours)]);
    let theirs_entry = sidecar_entry(&h, "<xmp:Rating>5</xmp:Rating><xmp:Label>Red</xmp:Label>", 20);
    let theirs = h.theirs(|b, r| set(b, r, &side, theirs_entry));
    h.rebase(theirs);
    let merged = at(&h, &side);
    assert!(merged.conflicts.is_empty());
    let text = String::from_utf8(h.engine().read_small_files_bytes(&[merged.hash], &bunkerli_core::vault::Op::default()).unwrap().remove(0)).unwrap();
    assert!(text.contains("<xmp:Rating>5</xmp:Rating>") && text.contains("Red"), "{text}");
    let idx = h.engine().lookup_path(h.local.as_deref().unwrap(), &index).unwrap().unwrap();
    let stored = h.engine().photo_index_read(&idx.hash).unwrap().remove(0);
    assert_eq!(stored.conflicts()[&field::RATING], vec![(Some(bunkerli_core::cbor::Value::Text("<xmp:Rating>4</xmp:Rating>".into())), 10)]);
}

#[test]
fn collecting_garbage_gives_back_the_space_when_most_of_the_node_file_is_free() {
    let h = Host::new("prim-gc-compact");
    let plain = vec![7u8; 64 * 1024];
    h.rig
        .store
        .write(|tx| {
            for i in 0..1600 {
                tx.execute("INSERT INTO nodes (hash, plain, pushed, last_used, bytes) VALUES (?1, ?2, 0, ?3, ?4)", rusqlite::params![format!("orphan-{i}"), plain, i, plain.len() as i64])?;
            }
            Ok(())
        })
        .unwrap();
    let file = h.rig.store.path().to_path_buf();
    let size = || std::fs::metadata(&file).unwrap().len() + std::fs::metadata(file.with_extension("sqlite3-wal")).map(|m| m.len()).unwrap_or(0);
    let before = size();
    let answer = h.call(|c| primitives::local_gc(c, &json!({ "keep_roots": [] }))).unwrap();
    assert_eq!(answer["nodes"], 1600);
    assert!(answer["reclaimed"].as_u64().unwrap() >= 64 * 1024 * 1024);
    assert!(size() < before / 4, "{} of {before} left", size());
    let again = h.call(|c| primitives::local_gc(c, &json!({ "keep_roots": [] }))).unwrap();
    assert_eq!(again["reclaimed"], 0);
}
