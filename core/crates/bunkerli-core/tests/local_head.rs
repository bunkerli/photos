mod common;

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use common::rig::{Rig, fake_hash, file};
use serde_json::json;
use bunkerli_core::primitives::{self, Ctx};
use bunkerli_core::roots::edits::unique_name;
use bunkerli_core::roots::nodes::NodeTable;
use bunkerli_core::vault::Engine;

fn draft(rig: &Rig, base: Option<&str>, files: Vec<serde_json::Value>) -> String {
    let engine = rig.engine();
    let a = json!({ "base": base, "op": "t", "requests": [{ "kind": "set_files", "files": files }] });
    let ctx = Ctx { engine: &engine, store: &rig.store, blob_dir: None };
    primitives::draft_apply(&ctx, &a).unwrap()["root"].as_str().unwrap().to_string()
}

fn files(n: u64, prefix: &str, base: u64) -> Vec<serde_json::Value> {
    (0..n).map(|i| json!({ "path": [format!("{prefix}{i}")], "entry": file(&format!("{prefix}{i}"), &fake_hash(base + i)) })).collect()
}

#[test]
fn reopening_the_store_gives_back_the_nodes_of_a_root_without_going_to_the_network() {
    let rig = Rig::new("reopen");
    let root = draft(&rig, None, files(200, "f", 0));
    let before = rig.engine().read_dir(&root).unwrap();

    let rig = rig.reopen();
    assert_eq!(rig.engine().read_dir(&root).unwrap(), before);
    assert_eq!(rig.mem.gets.load(Ordering::Relaxed), 0);
    assert_eq!(rig.mem.puts.load(Ordering::Relaxed), 0);
}

#[test]
fn eviction_never_removes_unpushed_nodes_and_pushed_ones_are_fetched_again() {
    let rig = Rig::new("evict");
    let table = Arc::new(NodeTable::new(rig.store.clone(), 0).unwrap());
    let vault = bunkerli_core::vault::Vault::with_options(common::rig::KEY, rig.mem.clone(), 32, Box::new(|| "id".into()));
    vault.attach_nodes(table.clone());
    let engine = Engine::new(vault.clone());

    let local_root = {
        let a = json!({ "base": null, "op": "t", "requests": [{ "kind": "set_files", "files": files(100, "f", 0) }] });
        primitives::draft_apply(&Ctx { engine: &engine, store: &rig.store, blob_dir: None }, &a).unwrap()["root"].as_str().unwrap().to_string()
    };
    let batch = engine.batch();
    let confirmed = batch.add_directory((0..100).map(|i| file(&format!("c{i}"), &fake_hash(1000 + i))).collect()).unwrap();
    batch.flush().unwrap();
    table.flush().unwrap();
    table.evict().unwrap();

    let gets = rig.mem.gets.load(Ordering::Relaxed);
    assert_eq!(engine.read_dir(&local_root).unwrap().len(), 100);
    assert_eq!(rig.mem.gets.load(Ordering::Relaxed), gets, "unpushed nodes are never evicted");
    let fresh = bunkerli_core::vault::Vault::with_options(common::rig::KEY, rig.mem.clone(), 32, Box::new(|| "id".into()));
    fresh.attach_nodes(Arc::new(NodeTable::new(rig.store.clone(), 0).unwrap()));
    assert_eq!(Engine::new(fresh).read_dir(&confirmed.hash).unwrap().len(), 100);
    assert!(rig.mem.gets.load(Ordering::Relaxed) > gets, "an evicted node comes from the network again");
}

#[test]
fn unique_name_follows_the_dart_rules() {
    let taken: HashSet<String> = ["a.txt", "a (2).txt", "dir.v1", "noext"].map(String::from).into();
    assert_eq!(unique_name("a.txt", &taken, false), "a (3).txt");
    assert_eq!(unique_name("b.txt", &taken, false), "b.txt");
    assert_eq!(unique_name("dir.v1", &taken, true), "dir.v1 (2)");
    assert_eq!(unique_name("dir.v1", &taken, false), "dir (2).v1");
    assert_eq!(unique_name("noext", &taken, false), "noext (2)");
    assert_eq!(unique_name(".hidden", &[".hidden".to_string()].into(), false), ".hidden (2)");
}

#[test]
fn a_migrated_store_loses_the_tables_the_host_now_keeps() {
    let rig = Rig::new("migrated");
    let tables: Vec<String> = rig
        .store
        .read(|db| {
            let mut q = db.prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")?;
            Ok(q.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<_, _>>()?)
        })
        .unwrap();
    assert!(tables.contains(&"nodes".to_string()) && tables.contains(&"local_blobs".to_string()), "{tables:?}");
    for gone in ["roots", "edits", "item_status", "operations", "steps", "vars", "projections"] {
        assert!(!tables.contains(&gone.to_string()), "{gone} is still there");
    }
}
