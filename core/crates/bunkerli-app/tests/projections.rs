//! Ported from the Flutter `keep/test/store/projections_test.dart`, over the real engine.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use bunkerli_app::CoreDrafter;
use bunkerli_core::blobs::MemoryBlobs;
use bunkerli_core::roots::nodes::{DEFAULT_BUDGET, NodeTable};
use bunkerli_core::vault::Vault;
use bunkerli_store::ops::{Drafter, Projections};
use bunkerli_store::projections::kinds::*;
use bunkerli_store::projections::*;
use bunkerli_store::*;
use rusqlite::types::Value as Sql;
use serde_json::{Value, json};

fn file_item(item: &SourceItem) -> Option<(&Vec<String>, &Value)> {
    match item {
        SourceItem::Entry { path, entry } if entry["type"] == "file" => Some((path, entry)),
        _ => None,
    }
}

fn text(v: &Value) -> Sql {
    v.as_str().map(|s| Sql::Text(s.into())).unwrap_or(Sql::Null)
}

struct FilesByItem;
impl KeyedProjection for FilesByItem {
    fn name(&self) -> &str { "files" }
    fn version(&self) -> i64 { 1 }
    fn source(&self) -> ProjectionSource { ProjectionSource::local(&[]) }
    fn table(&self) -> &str { "items" }
    fn columns(&self) -> Vec<(&str, &str)> { vec![("path", "TEXT"), ("size", "INTEGER"), ("hash", "TEXT")] }
    fn key(&self, item: &SourceItem) -> Option<String> { file_item(item)?.1["id"].as_str().map(String::from) }
    fn row(&self, item: &SourceItem) -> Option<Vec<Sql>> {
        let (path, e) = file_item(item)?;
        Some(vec![Sql::Text(path.join("/")), Sql::Integer(e["size"].as_i64().unwrap_or(0)), text(&e["hash"])])
    }
}

struct Names(i64);
impl KeyedProjection for Names {
    fn name(&self) -> &str { "names" }
    fn version(&self) -> i64 { self.0 }
    fn source(&self) -> ProjectionSource { ProjectionSource::local(&[]) }
    fn table(&self) -> &str { "items" }
    fn columns(&self) -> Vec<(&str, &str)> { vec![("path", "TEXT")] }
    fn reads_hash(&self) -> bool { false }
    fn key(&self, item: &SourceItem) -> Option<String> { file_item(item)?.1["id"].as_str().map(String::from) }
    fn row(&self, item: &SourceItem) -> Option<Vec<Sql>> { Some(vec![Sql::Text(file_item(item)?.0.join("/"))]) }
}

struct PerExtension;
impl GroupedProjection for PerExtension {
    fn name(&self) -> &str { "ext" }
    fn version(&self) -> i64 { 1 }
    fn source(&self) -> ProjectionSource { ProjectionSource::local(&[]) }
    fn table(&self) -> &str { "counts" }
    fn group(&self, item: &SourceItem) -> Option<String> {
        let (path, _) = file_item(item)?;
        let last = path.last()?;
        Some(last.rsplit_once('.').map(|(_, e)| e.to_string()).unwrap_or_default())
    }
    fn weight(&self, item: &SourceItem) -> i64 { file_item(item).map(|f| f.1["size"].as_i64().unwrap_or(0)).unwrap_or(0) }
}

struct BySize;
impl OrderedProjection for BySize {
    fn name(&self) -> &str { "by_size" }
    fn version(&self) -> i64 { 1 }
    fn source(&self) -> ProjectionSource { ProjectionSource::local(&[]) }
    fn table(&self) -> &str { "order" }
    fn sort_key(&self, item: &SourceItem) -> Option<(String, String, String)> {
        let (path, e) = file_item(item)?;
        let id = e["id"].as_str()?;
        Some((format!("{:020}", e["size"].as_i64().unwrap_or(0)), id.into(), path.join("/")))
    }
}

struct NameSearch;
impl SearchProjection for NameSearch {
    fn name(&self) -> &str { "names_fts" }
    fn version(&self) -> i64 { 1 }
    fn source(&self) -> ProjectionSource { ProjectionSource::local(&[]) }
    fn table(&self) -> &str { "text" }
    fn text(&self, item: &SourceItem) -> Option<(String, String)> {
        let (path, e) = file_item(item)?;
        Some((e["id"].as_str()?.into(), path.last()?.replace(['.', '-'], " ")))
    }
}

struct RecordFlags;
impl KeyedProjection for RecordFlags {
    fn name(&self) -> &str { "records" }
    fn version(&self) -> i64 { 1 }
    fn source(&self) -> ProjectionSource { ProjectionSource::local(&[]) }
    fn table(&self) -> &str { "flags" }
    fn columns(&self) -> Vec<(&str, &str)> { vec![("flags", "INTEGER")] }
    fn key(&self, item: &SourceItem) -> Option<String> { item.record_key().map(String::from) }
    fn row(&self, item: &SourceItem) -> Option<Vec<Sql>> {
        match item {
            SourceItem::Record { record, .. } => Some(vec![Sql::Integer(record["flags"].as_i64().unwrap_or(0))]),
            _ => None,
        }
    }
}

fn fake_hash(n: u64) -> String {
    format!("a{n:063x}")
}

fn file(name: &str, hash: &str, size: u64, id: &str) -> Value {
    json!({"name": name, "hash": hash, "type": "file", "size": size, "id": id})
}

fn p(path: &[&str]) -> Vec<String> {
    path.iter().map(|s| s.to_string()).collect()
}

fn set(path: &[&str], hash: u64, size: u64) -> Vec<Value> {
    let id = format!("id-{}-{hash}", path.join("-"));
    vec![json!({"kind": "set_files", "files": [{"path": path, "entry": file(path.last().unwrap(), &fake_hash(hash), size, &id)}]})]
}

fn mv(source: &[&str], dest: &[&str], name: &str) -> Vec<Value> {
    vec![json!({"kind": "move", "moves": [{"source": source, "destination": dest, "name": name}]})]
}

fn del(path: &[&str]) -> Vec<Value> {
    vec![json!({"kind": "remove", "paths": [path]})]
}

fn records(op: Value) -> Vec<Value> {
    vec![json!({"kind": "edit_records", "index_path": ["photos", ".photos.v1"], "ops": [op]})]
}

struct World {
    _dir: tempfile::TempDir,
    path: std::path::PathBuf,
    drafter: Arc<CoreDrafter>,
    store: Store,
    head: LocalHead,
    runner: Arc<ProjectionRunner>,
    seen: Arc<Mutex<ChangeSet>>,
    _tap: Subscription,
}

static IDS: AtomicUsize = AtomicUsize::new(0);

/// An engine over the node table in `dir`, with nothing cached in memory, as each process has.
fn engine(dir: &std::path::Path) -> Arc<CoreDrafter> {
    let counter = Arc::new(AtomicUsize::new(0));
    let vault = Vault::with_options([9; 32], MemoryBlobs::new(), 32, Box::new(move || format!("gen-{}-{}", IDS.fetch_add(1, Ordering::Relaxed), counter.fetch_add(1, Ordering::Relaxed))));
    let core = Arc::new(bunkerli_core::store::Store::open(&dir.join("core.sqlite3")).unwrap());
    vault.attach_nodes(Arc::new(NodeTable::new(core.clone(), DEFAULT_BUDGET).unwrap()));
    Arc::new(CoreDrafter::new(vault, core, Some(dir.join("blobs"))))
}

impl World {
    async fn open() -> World {
        let dir = tempfile::tempdir().unwrap();
        let drafter = engine(dir.path());
        let path = dir.path().join("store.sqlite3");
        let mut w = World::with(dir, path, drafter);
        w.start(None).await;
        w
    }

    fn with(dir: tempfile::TempDir, path: std::path::PathBuf, drafter: Arc<CoreDrafter>) -> World {
        let store = Store::open(&path, OpenOptions::default()).unwrap();
        let head = LocalHead::new("vault");
        store.write(|tx| head.ensure(tx, "vault")).unwrap();
        let runner = ProjectionRunner::new(store.clone(), drafter.clone());
        let seen = Arc::new(Mutex::new(ChangeSet::default()));
        let s = seen.clone();
        let tap = store.tap(move |c| s.lock().unwrap().merge(c));
        World { _dir: dir, path, drafter, store, head, runner, seen, _tap: tap }
    }

    /// Opens the store again, as after a restart, and registers the projections.
    async fn start(&mut self, names: Option<i64>) {
        let store = Store::open(&self.path, OpenOptions::default()).unwrap();
        let head = LocalHead::new("vault");
        store.write(|tx| head.ensure(tx, "vault")).unwrap();
        let runner = ProjectionRunner::new(store.clone(), self.drafter.clone());
        let s = self.seen.clone();
        self._tap = store.tap(move |c| s.lock().unwrap().merge(c));
        (self.store, self.head, self.runner) = (store, head, runner);
        let all: Vec<Arc<dyn Projection>> = vec![
            Arc::new(Keyed(FilesByItem)),
            Arc::new(Keyed(Names(names.unwrap_or(1)))),
            Arc::new(Grouped(PerExtension)),
            Arc::new(Ordered(BySize)),
            Arc::new(Search(NameSearch)),
            Arc::new(Keyed(RecordFlags)),
        ];
        for projection in all {
            self.runner.register(projection).await.unwrap();
        }
    }

    /// Makes `requests` to the local head and brings the projections with it, in one transaction.
    async fn change(&self, requests: Vec<Value>, step: i64) -> ChangeSet {
        *self.seen.lock().unwrap() = ChangeSet::default();
        let base = self.store.read(|db| self.head.local(db)).unwrap();
        let result = self.drafter.draft_apply(base.as_deref(), "op", &requests, "vault", false).await.unwrap();
        let prepared = self.runner.prepare("vault", HeadKind::Local, base.as_deref(), result.root.as_deref()).await.unwrap();
        let draft = PendingDraft { base, op: "op".into(), step, result };
        self.store
            .write(|tx| {
                self.head.record(tx, &draft)?;
                self.runner.apply(tx, &prepared)
            })
            .unwrap();
        self.seen.lock().unwrap().clone()
    }

    fn snapshot(&self, table: &str) -> BTreeMap<String, String> {
        self.store
            .read(|db| {
                let mut stmt = db.prepare(&format!("SELECT * FROM {table}"))?;
                let n = stmt.column_count();
                let rows = stmt.query_map([], |r| {
                    let key: String = r.get(0)?;
                    let rest: Vec<String> = (1..n).map(|i| r.get::<_, rusqlite::types::Value>(i).map(show)).collect::<std::result::Result<_, _>>()?;
                    Ok((key, rest.join("|")))
                })?;
                Ok(rows.collect::<std::result::Result<_, _>>()?)
            })
            .unwrap()
    }

    fn rows(&self, sql: &str) -> Vec<String> {
        self.store
            .read(|db| {
                let mut stmt = db.prepare(sql)?;
                let n = stmt.column_count();
                let rows = stmt.query_map([], |r| {
                    let cols: Vec<String> = (0..n).map(|i| r.get::<_, rusqlite::types::Value>(i).map(show)).collect::<std::result::Result<_, _>>()?;
                    Ok(cols.join("|"))
                })?;
                Ok(rows.collect::<std::result::Result<_, _>>()?)
            })
            .unwrap()
    }

    fn dump(&self) -> BTreeMap<String, Vec<String>> {
        let mut out = BTreeMap::new();
        for (table, order) in [
            ("p_files_items", "key"),
            ("p_names_items", "key"),
            ("p_ext_counts", "grp"),
            ("p_by_size_order", "sort_key, item_key"),
            ("p_names_fts_text_keys", "key"),
            ("p_records_flags", "key"),
        ] {
            let columns = if table.ends_with("_keys") { "key" } else { "*" };
            out.insert(table.to_string(), self.rows(&format!("SELECT {columns} FROM {table} ORDER BY {order}")));
        }
        let mut found = Vec::new();
        for term in ["a", "b", "c", "f1", "f2", "f3", "txt", "bin", "g"] {
            let mut keys = self.store.read(|db| search_find(db, "p_names_fts_text", term, 1000)).unwrap();
            keys.sort();
            found.push(format!("{term}: {keys:?}"));
        }
        out.insert("search".into(), found);
        out
    }

    async fn rebuild_all(&self) {
        for n in ["files", "names", "ext", "by_size", "names_fts", "records"] {
            self.runner.rebuild(n).await.unwrap();
        }
    }
}

fn show(v: rusqlite::types::Value) -> String {
    match v {
        Sql::Null => "null".into(),
        Sql::Integer(n) => n.to_string(),
        Sql::Real(f) => f.to_string(),
        Sql::Text(t) => t,
        Sql::Blob(_) => "blob".into(),
    }
}

fn record_key(time: u64, id: &str) -> String {
    format!("{time:016}/{id}")
}

#[tokio::test(flavor = "multi_thread")]
async fn every_projection_kind_equals_a_from_scratch_rebuild_after_each_kind_of_change_and_reports_what_it_changed() {
    let mut w = World::open().await;
    let key = record_key(100, "p1");
    let script: Vec<(&str, Vec<Value>)> = vec![
        ("a file at the top", set(&["a.txt"], 1, 3)),
        ("a file in a new folder", set(&["x", "b.txt"], 2, 5)),
        ("a file two folders down", set(&["x", "y", "c.bin"], 3, 1)),
        ("the same name in another folder", set(&["y", "a.txt"], 4, 2)),
        ("a file replaced in place, size and hash changed", set(&["a.txt"], 5, 9)),
        ("a file renamed in its folder", mv(&["x", "b.txt"], &["x"], "g-1.bin")),
        ("a file moved to another folder", mv(&["a.txt"], &["x"], "a.txt")),
        ("a file moved onto a taken name", mv(&["y", "a.txt"], &["x"], "a.txt")),
        ("a folder with files moved into another", mv(&["x", "y"], &["y"], "y")),
        ("a file deleted", del(&["x", "g-1.bin"])),
        ("a path deleted and made again", set(&["x", "g-1.bin"], 6, 4)),
        ("a folder with files deleted", del(&["y"])),
        ("a record made", records(json!({"op": "create", "record": {"key": key, "flags": 1}}))),
        ("a record flagged", records(json!({"op": "flag", "key": key, "bits": 2, "on": true}))),
        ("a record unflagged", records(json!({"op": "flag", "key": key, "bits": 3, "on": false}))),
        ("a record deleted", records(json!({"op": "delete", "key": key}))),
        ("a file with a search word in its name", set(&["f1", "f2.txt"], 7, 6)),
    ];
    for (n, (note, requests)) in script.into_iter().enumerate() {
        if n == 8 {
            w.start(None).await;
        }
        let tables = ["p_files_items", "p_names_items", "p_records_flags"];
        let before: Vec<_> = tables.iter().map(|t| w.snapshot(t)).collect();
        let reported = w.change(requests, n as i64).await;
        for (i, table) in tables.iter().enumerate() {
            let after = w.snapshot(table);
            let keys: BTreeSet<&String> = before[i].keys().chain(after.keys()).collect();
            for k in keys {
                if before[i].get(k) != after.get(k) {
                    assert!(
                        reported.tables.iter().any(|(t, r)| t == table && r.meets(&KeyRange::key(k))),
                        "{note}: {table} row {k} changed but was not reported"
                    );
                }
            }
        }
        let incremental = w.dump();
        w.rebuild_all().await;
        assert_eq!(w.dump(), incremental, "{note}: the incremental tables differ from a rebuild");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_version_change_rebuilds_and_the_same_version_after_a_restart_keeps_what_is_there() {
    let mut w = World::open().await;
    w.change(set(&["a.txt"], 1, 1), 0).await;
    w.store.write(|tx| Ok(tx.execute("INSERT INTO p_names_items (key, path) VALUES ('bogus', 'nowhere')", [])?)).unwrap();

    w.start(None).await;
    assert_eq!(w.snapshot("p_names_items").len(), 2, "same version, same head: kept as it was");

    w.start(Some(2)).await;
    let rows = w.snapshot("p_names_items");
    assert_eq!(rows.len(), 1, "a new version is built again from the head");
    assert!(!rows.contains_key("bogus"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_projection_registered_late_is_built_from_the_head_as_it_is() {
    let w = World::open().await;
    w.change(set(&["early.txt"], 1, 1), 0).await;
    let second = ProjectionRunner::new(w.store.clone(), w.drafter.clone());
    second.register(Arc::new(Keyed(Names(1)))).await.unwrap();
    assert!(w.snapshot("p_names_items").values().any(|v| v == "early.txt"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_process_that_missed_head_moves_catches_up_from_where_it_stopped() {
    let mut w = World::open().await;
    w.change(set(&["a.txt"], 1, 1), 0).await;
    // Another process moves the head with only some of the projections registered.
    let other = ProjectionRunner::new(w.store.clone(), w.drafter.clone());
    other.register(Arc::new(Keyed(Names(1)))).await.unwrap();
    let base = w.store.read(|db| w.head.local(db)).unwrap();
    let result = w.drafter.draft_apply(base.as_deref(), "op", &set(&["b.txt"], 2, 2), "vault", false).await.unwrap();
    let prepared = other.prepare("vault", HeadKind::Local, base.as_deref(), result.root.as_deref()).await.unwrap();
    let draft = PendingDraft { base, op: "op".into(), step: 1, result };
    w.store.write(|tx| { w.head.record(tx, &draft)?; other.apply(tx, &prepared) }).unwrap();
    assert_eq!(w.snapshot("p_names_items").len(), 2);
    assert_eq!(w.snapshot("p_files_items").len(), 1, "the projection nobody had registered is behind");

    w.runner.catch_up().await.unwrap();
    assert_eq!(w.snapshot("p_files_items").len(), 2, "caught up from its position, not rebuilt");
    let _ = &mut w;
}

/// Another process moves the head with only the names projection following, then sweeps every
/// unpushed node the new head does not reach (what the sweep of a build before 2026-11-11 did).
async fn another_process_moves_the_head_and_sweeps(w: &World, name: &str, n: u64) {
    let drafter = engine(w._dir.path());
    let other = ProjectionRunner::new(w.store.clone(), drafter.clone());
    other.register(Arc::new(Keyed(Names(1)))).await.unwrap();
    let base = w.store.read(|db| w.head.local(db)).unwrap();
    let result = drafter.draft_apply(base.as_deref(), "op", &set(&[name], n, n), "vault", false).await.unwrap();
    let prepared = other.prepare("vault", HeadKind::Local, base.as_deref(), result.root.as_deref()).await.unwrap();
    let head = result.root.clone();
    let draft = PendingDraft { base, op: "op".into(), step: n as i64, result };
    w.store.write(|tx| { w.head.record(tx, &draft)?; other.apply(tx, &prepared) }).unwrap();
    drafter.call("local_gc", json!({ "keep_roots": [head] })).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_projection_whose_position_was_swept_is_rebuilt_instead_of_failing() {
    let mut w = World::open().await;
    w.change(set(&["a.txt"], 1, 1), 0).await;

    w.drafter = engine(w._dir.path());
    w.start(None).await;
    another_process_moves_the_head_and_sweeps(&w, "b.txt", 2).await;
    w.runner.catch_up().await.unwrap();
    assert_eq!(w.snapshot("p_files_items").len(), 2, "catching up rebuilt it from the head");

    another_process_moves_the_head_and_sweeps(&w, "c.txt", 3).await;
    w.drafter = engine(w._dir.path());
    w.start(None).await;
    assert_eq!(w.snapshot("p_files_items").len(), 3, "registering at open rebuilt it from the head");
    let head = w.store.read(|db| w.head.local(db)).unwrap();
    assert_eq!(w.rows("SELECT position FROM projections WHERE name = 'files'"), vec![head.unwrap()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_upload_finishing_leaves_a_projection_that_reads_no_hash_alone() {
    let w = World::open().await;
    let placeholder = bunkerli_core::roots::placeholder::placeholder_hash("op-1", &p(&["a.txt"]));
    w.change(vec![json!({"kind": "set_files", "files": [{"path": ["a.txt"], "entry": file("a.txt", &placeholder, 1, "item-a")}]})], 0).await;
    assert!(w.snapshot("p_files_items")["item-a"].contains("00000000"));

    let reported = w.change(vec![json!({"kind": "substitute", "placeholder": placeholder, "hash": fake_hash(9), "size": 12, "at": ["a.txt"]})], 1).await;
    assert!(w.snapshot("p_files_items")["item-a"].contains(&fake_hash(9)), "the projection that reads the hash follows it");
    assert!(reported.tables.iter().any(|(t, _)| t == "p_files_items"));
    assert!(!reported.tables.iter().any(|(t, _)| t == "p_names_items"), "the one that does not is not touched");
}

#[tokio::test(flavor = "multi_thread")]
async fn ordered_windows_and_positions_read_the_rows_in_order() {
    let w = World::open().await;
    let files: Vec<Value> = [5u64, 1, 3, 2, 4]
        .iter()
        .enumerate()
        .map(|(i, size)| json!({"path": [format!("f{i}.txt")], "entry": file(&format!("f{i}.txt"), &fake_hash(i as u64), *size, &format!("id{i}"))}))
        .collect();
    w.change(vec![json!({"kind": "set_files", "files": files})], 0).await;
    w.store
        .read(|db| {
            let window: Vec<String> = ordered_window(db, "p_by_size_order", 1, 3)?.into_iter().map(|r| r.0).collect();
            assert_eq!(window, ["id3", "id2", "id4"]);
            assert_eq!(ordered_position(db, "p_by_size_order", "id0")?, Some(4));
            assert_eq!(ordered_position(db, "p_by_size_order", "nope")?, None);
            assert_eq!(ordered_count(db, "p_by_size_order")?, 5);
            Ok(())
        })
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_move_gives_the_removal_before_the_addition_so_the_moved_row_survives() {
    let w = World::open().await;
    w.change(set(&["src", "a.txt"], 1, 1), 0).await;
    w.change(mv(&["src", "a.txt"], &["dst"], "a.txt"), 1).await;
    assert_eq!(w.snapshot("p_files_items").values().collect::<Vec<_>>(), [&format!("dst/a.txt|1|{}", fake_hash(1))]);
    assert_eq!(w.snapshot("p_names_items").values().collect::<Vec<_>>(), [&"dst/a.txt".to_string()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn groups_count_and_sum_by_key_and_a_group_with_nothing_left_goes() {
    let w = World::open().await;
    let files = json!([
        {"path": ["a.txt"], "entry": file("a.txt", &fake_hash(1), 3, "ia")},
        {"path": ["b.txt"], "entry": file("b.txt", &fake_hash(2), 4, "ib")},
        {"path": ["c.bin"], "entry": file("c.bin", &fake_hash(3), 5, "ic")},
    ]);
    w.change(vec![json!({"kind": "set_files", "files": files})], 0).await;
    assert_eq!(w.rows("SELECT grp, n, sum FROM p_ext_counts ORDER BY grp"), ["bin|1|5", "txt|2|7"]);
    w.change(del(&["c.bin"]), 1).await;
    assert_eq!(w.rows("SELECT grp FROM p_ext_counts"), ["txt"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn search_finds_an_item_by_the_words_in_its_name_and_forgets_it_when_it_goes() {
    let w = World::open().await;
    w.change(vec![json!({"kind": "set_files", "files": [{"path": ["holiday-photo.jpg"], "entry": file("holiday-photo.jpg", &fake_hash(1), 1, "i1")}]})], 0).await;
    let find = |q: &str| w.store.read(|db| search_find(db, "p_names_fts_text", q, 10)).unwrap();
    assert_eq!(find("holiday"), ["i1"]);
    assert_eq!(find("photo"), ["i1"]);
    w.change(del(&["holiday-photo.jpg"]), 1).await;
    assert!(find("holiday").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_transaction_that_fails_leaves_the_projections_and_the_head_as_they_were() {
    let w = World::open().await;
    w.change(set(&["a.txt"], 1, 1), 0).await;
    let before = w.dump();
    let local_before = w.store.read(|db| w.head.local(db)).unwrap();
    let base = local_before.clone();
    let result = w.drafter.draft_apply(base.as_deref(), "op", &set(&["b.txt"], 2, 2), "vault", false).await.unwrap();
    let prepared = w.runner.prepare("vault", HeadKind::Local, base.as_deref(), result.root.as_deref()).await.unwrap();
    let draft = PendingDraft { base, op: "op".into(), step: 1, result };
    let failed = w.store.write(|tx| {
        w.head.record(tx, &draft)?;
        w.runner.apply(tx, &prepared)?;
        Err::<(), _>(Error::Format("the step failed after the projections were updated".into()))
    });
    assert!(failed.is_err());
    assert_eq!(w.dump(), before);
    assert_eq!(w.store.read(|db| w.head.local(db)).unwrap(), local_before);
}
