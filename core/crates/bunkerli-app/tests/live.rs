//! Ported from the Flutter `keep/test/store/live_store_test.dart`. The Dart hub gathered changes for
//! 50 ms; this one does not, so a burst of changes is a burst of calls.

mod common;

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use common::*;
use bunkerli_store::live::*;
use bunkerli_store::ops::Drafter;
use bunkerli_store::projections::kinds::*;
use bunkerli_store::projections::*;
use bunkerli_store::*;
use rusqlite::types::Value as Sql;
use serde_json::{Value, json};

struct LiveFiles;
impl KeyedProjection for LiveFiles {
    fn name(&self) -> &str { "live_files" }
    fn version(&self) -> i64 { 1 }
    fn source(&self) -> ProjectionSource { ProjectionSource::local(&[]) }
    fn table(&self) -> &str { "items" }
    fn columns(&self) -> Vec<(&str, &str)> { vec![("path", "TEXT")] }
    fn key(&self, item: &SourceItem) -> Option<String> {
        match item {
            SourceItem::Entry { path, entry } if entry["type"] == "file" => Some(path.join("/")),
            _ => None,
        }
    }
    fn row(&self, item: &SourceItem) -> Option<Vec<Sql>> {
        match item {
            SourceItem::Entry { path, .. } => Some(vec![Sql::Text(path.join("/"))]),
            _ => None,
        }
    }
}

/// The subscriptions told, by the id the test gave them.
struct Told(Arc<Mutex<Vec<usize>>>);

impl Told {
    fn new() -> Told {
        Told(Arc::new(Mutex::new(Vec::new())))
    }
    fn watch(&self, rig: &Rig, id: usize, spec: Value) -> Subscription {
        let told = self.0.clone();
        rig.store.subscribe(query(&spec).deps(), move || told.lock().unwrap().push(id))
    }
    fn set(&self) -> BTreeSet<usize> {
        self.0.lock().unwrap().iter().copied().collect()
    }
    fn count(&self) -> usize {
        self.0.lock().unwrap().len()
    }
    fn clear(&self) {
        self.0.lock().unwrap().clear();
    }
}

/// The typed query a test names in JSON, so the expectations read like the Dart ones they port.
fn query(spec: &Value) -> Box<dyn LiveQuery> {
    let text = |key: &str| spec[key].as_str().map(String::from);
    let path = spec["path"].as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default();
    match spec["kind"].as_str().unwrap() {
        "dir_listing" => Box::new(DirListing { root: text("root").unwrap_or("vault".into()), path }),
        "ordered_keys" => Box::new(OrderedKeys { table: text("table").unwrap(), prefix: text("prefix") }),
        "table_get" => Box::new(TableRange { table: text("table").unwrap(), from: text("key"), to: text("key"), limit: 1 }),
        "table_range" => Box::new(TableRange { table: text("table").unwrap(), from: text("from"), to: text("to"), limit: spec["limit"].as_i64().unwrap_or(1000) }),
        other => panic!("no query {other}"),
    }
}

async fn run(rig: &Rig, spec: Value) -> Value {
    query(&spec).run(&rig.cx()).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn ordered_keys_reads_all_keys_once_with_prefix_and_stable_tie_ordering() {
    let rig = Rig::new();
    rig.store
        .write(|tx| {
            tx.execute_batch("CREATE TABLE p_test_order (item_key TEXT, sort_key TEXT, payload TEXT)")?;
            for i in 0..1501 {
                tx.execute("INSERT INTO p_test_order VALUES (?1, ?2, 'unused payload')", (format!("Photos/{i:04}"), (i / 2).to_string()))?;
            }
            tx.execute("INSERT INTO p_test_order VALUES ('Other/a', '0', 'other')", [])?;
            Ok(())
        })
        .unwrap();
    let result = run(&rig, json!({"kind": "ordered_keys", "table": "p_test_order", "prefix": "Photos/"})).await;
    let expected: Vec<String> = rig
        .store
        .read(|db| {
            let mut stmt = db.prepare("SELECT item_key FROM p_test_order WHERE item_key LIKE 'Photos/%' ORDER BY sort_key, item_key")?;
            Ok(stmt.query_map([], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?)
        })
        .unwrap();
    assert_eq!(result["keys"], json!(expected));
    assert_eq!(result["keys"].as_array().unwrap().len(), 1501);
    assert_eq!(run(&rig, json!({"kind": "ordered_keys", "table": "p_test_order"})).await["keys"].as_array().unwrap().len(), 1502);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_subscription_is_told_exactly_when_a_change_meets_what_it_depends_on() {
    let rig = Rig::new();
    rig.add(&["docs", "a.txt"], 1).await;
    rig.add(&["other", "b.txt"], 2).await;
    rig.runner.register(Arc::new(Keyed(LiveFiles))).await.unwrap();

    let told = Told::new();
    let (docs, other, root, one_key, far_key) = (1, 2, 3, 4, 5);
    let _subs = vec![
        told.watch(&rig, docs, json!({"kind": "dir_listing", "root": "vault", "path": ["docs"]})),
        told.watch(&rig, other, json!({"kind": "dir_listing", "root": "vault", "path": ["other"]})),
        told.watch(&rig, root, json!({"kind": "dir_listing", "root": "vault", "path": []})),
        told.watch(&rig, one_key, json!({"kind": "table_get", "table": "p_live_files_items", "key": "docs/a.txt"})),
        told.watch(&rig, far_key, json!({"kind": "table_range", "table": "p_live_files_items", "from": "zzz", "to": "zzzz"})),
    ];

    rig.add(&["docs", "c.txt"], 3).await;
    let first = told.set();
    assert!(first.contains(&docs), "the folder that changed");
    assert!(!first.contains(&other) && !first.contains(&far_key), "nothing else");
    assert!(!first.contains(&one_key), "another key of the table");
    assert!(first.contains(&root), "the listing above shows the folder with its count");

    told.clear();
    rig.add(&["docs", "a.txt"], 9).await;
    let second = told.set();
    assert!(second.contains(&one_key) && second.contains(&docs));

    told.clear();
    rig.add(&["new-top.txt"], 5).await;
    assert!(told.set().contains(&root));

    drop(_subs.into_iter().next());
    told.clear();
    rig.add(&["docs", "d.txt"], 6).await;
    assert!(!told.set().contains(&docs), "a cancelled subscription is never called");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_status_change_tells_the_listings_it_is_in() {
    let rig = Rig::new();
    rig.add(&["docs", "a.txt"], 1).await;
    let told = Told::new();
    let _docs = told.watch(&rig, 1, json!({"kind": "dir_listing", "root": "vault", "path": ["docs"]}));
    let _other = told.watch(&rig, 2, json!({"kind": "dir_listing", "root": "vault", "path": ["other"]}));
    rig.store.write(|tx| rig.head.set_status(tx, "item", &["docs".into(), "a.txt".into()], "failed", "op", Some("no"))).unwrap();
    assert_eq!(told.set(), [1].into());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rolled_back_transaction_tells_nobody() {
    let rig = Rig::new();
    rig.add(&["docs", "a.txt"], 1).await;
    let told = Told::new();
    let _docs = told.watch(&rig, 1, json!({"kind": "dir_listing", "root": "vault", "path": ["docs"]}));
    let failed = rig.store.write(|tx| {
        rig.head.set_status(tx, "item", &["docs".into(), "a.txt".into()], "failed", "op", None)?;
        Err::<(), _>(Error::Cancelled)
    });
    assert!(failed.is_err());
    assert_eq!(told.count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_burst_of_changes_is_a_burst_of_calls_and_the_listing_is_complete() {
    let rig = Rig::new();
    let told = Told::new();
    let _sub = told.watch(&rig, 1, json!({"kind": "dir_listing", "root": "vault", "path": []}));
    for n in 0..60u64 {
        rig.add(&[&format!("f{n}.txt")], n).await;
    }
    assert_eq!(told.count(), 60, "the store gathers nothing: one call per commit");
    let listing = run(&rig, json!({"kind": "dir_listing", "root": "vault", "path": []})).await;
    assert_eq!(listing["rows"].as_array().unwrap().len(), 60);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_listing_is_the_folders_entries_with_their_states() {
    let rig = Rig::new();
    let base = None;
    let result = {
        let files = json!([
            {"path": ["docs", "a.txt"], "entry": file("a.txt", &fake_hash(1), "ia")},
            {"path": ["docs", "b.txt"], "entry": file("b.txt", &fake_hash(2), "ib")},
            {"path": ["docs", "sub", "c.txt"], "entry": file("c.txt", &fake_hash(3), "ic")},
        ]);
        rig.drafter.draft_apply(base, "t", &[json!({"kind": "set_files", "files": files})], "vault", false).await.unwrap()
    };
    let draft = PendingDraft { base: None, op: "t".into(), step: 0, result };
    rig.store
        .write(|tx| {
            rig.head.record(tx, &draft)?;
            rig.head.set_status(tx, "item-a", &["docs".into(), "a.txt".into()], "uploading", "op-1", None)?;
            rig.head.set_status(tx, "item-c", &["docs".into(), "sub".into(), "c.txt".into()], "waiting", "op-1", None)?;
            rig.head.set_status(tx, "item-x", &["docs".into(), "gone.txt".into()], "failed", "op-2", Some("boom"))
        })
        .unwrap();

    let result = run(&rig, json!({"kind": "dir_listing", "root": "vault", "path": ["docs"]})).await;
    let rows = result["rows"].as_array().unwrap();
    let names: Vec<String> = rows.iter().map(|r| r[0].as_str().unwrap().to_string()).collect();
    let local = rig.store.read(|db| rig.head.local(db)).unwrap().unwrap();
    let docs = rig.drafter.lookup(&local, &["docs".to_string()]).await.unwrap().unwrap();
    let expected: Vec<String> =
        rig.drafter.read_dir(docs["hash"].as_str().unwrap()).await.unwrap().iter().map(|e| e["name"].as_str().unwrap().to_string()).collect();
    assert_eq!(names, expected, "in the folder's own order");
    assert_eq!(names.len(), 3);
    let col = |name: &str| LISTING_COLUMNS.iter().position(|c| *c == name).unwrap();
    let row = |name: &str| rows.iter().find(|r| r[0] == name).unwrap();
    assert_eq!(row("a.txt")[col("state")], "uploading");
    assert!(row("b.txt")[col("state")].is_null());
    assert_eq!(row("sub")[col("pending_inside")], 1);
    let missing = result["missing"].as_array().unwrap();
    assert_eq!(missing.len(), 1);
    assert_eq!((missing[0][0].as_str(), missing[0][3].as_str()), (Some("gone.txt"), Some("boom")));

    let nothing = run(&rig, json!({"kind": "dir_listing", "root": "vault", "path": ["nope"]})).await;
    assert!(nothing["rows"].as_array().unwrap().is_empty());
}
