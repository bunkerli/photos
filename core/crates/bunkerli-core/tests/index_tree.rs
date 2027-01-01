use std::sync::Arc;

use serde_json::json;
use bunkerli_core::blobs::MemoryBlobs;
use bunkerli_core::tree::dir_tree::{DirEdit, IndexRecord};
use bunkerli_core::vault::{Batch, Engine, Vault};

const KEY: [u8; 32] = [7; 32];

fn engine(mem: &Arc<MemoryBlobs>, one_in: u32) -> Engine {
    Engine::new(Vault::with_options(KEY, mem.clone(), one_in, Box::new(|| "id".into())))
}

fn upsert(key: &str, n: usize) -> DirEdit<IndexRecord> {
    DirEdit { name: key.into(), entry: Some(IndexRecord { k: key.into(), v: json!({ "n": n }) }) }
}

fn remove(key: &str) -> DirEdit<IndexRecord> {
    DirEdit { name: key.into(), entry: None }
}

fn key(i: usize) -> String {
    format!("{:08}", 99_999_999 - i)
}

fn apply(b: &Batch, root: Option<&str>, edits: Vec<DirEdit<IndexRecord>>) -> String {
    b.index_apply(root, edits).unwrap().hash
}

#[test]
fn scanning_in_pages_returns_every_record_in_key_order() {
    for one_in in [2, 4, 128] {
        let mem = MemoryBlobs::new();
        let e = engine(&mem, one_in);
        let b = e.batch();
        let root = apply(&b, None, (0..500).map(|i| upsert(&key(i), i)).collect());
        b.flush().unwrap();

        let mut seen = Vec::new();
        let mut after: Option<String> = None;
        loop {
            let page = e.index_scan(&root, after.as_deref(), 37).unwrap();
            if page.is_empty() {
                break;
            }
            after = Some(page.last().unwrap().k.clone());
            seen.extend(page.into_iter().map(|r| r.k));
        }

        let mut expected: Vec<String> = (0..500).map(key).collect();
        expected.sort();
        assert_eq!(seen, expected, "one_in {one_in}");
    }
}

#[test]
fn the_same_records_give_the_same_root_however_they_are_batched() {
    let all: Vec<usize> = (0..300).collect();

    let mem_a = MemoryBlobs::new();
    let a = engine(&mem_a, 4).batch();
    let root_a = apply(&a, None, all.iter().map(|&i| upsert(&key(i), i)).collect());

    let mem_b = MemoryBlobs::new();
    let b = engine(&mem_b, 4).batch();
    let mut root_b: Option<String> = None;
    for chunk in all.chunks(23).rev() {
        root_b = Some(apply(&b, root_b.as_deref(), chunk.iter().map(|&i| upsert(&key(i), i)).collect()));
    }

    assert_eq!(Some(root_a), root_b);
}

#[test]
fn upserts_replace_and_removals_delete() {
    let mem = MemoryBlobs::new();
    let e = engine(&mem, 4);
    let b = e.batch();
    let root = apply(&b, None, (0..50).map(|i| upsert(&key(i), i)).collect());
    let root = apply(&b, Some(&root), vec![upsert(&key(3), 1000), remove(&key(4))]);
    b.flush().unwrap();

    assert_eq!(e.index_get(&root, &key(3)).unwrap().unwrap().v, json!({ "n": 1000 }));
    assert!(e.index_get(&root, &key(4)).unwrap().is_none());
    assert!(e.index_get(&root, &key(5)).unwrap().is_some());
    assert_eq!(e.index_scan(&root, None, 1000).unwrap().len(), 49);
}

#[test]
fn scanning_from_a_key_that_is_not_present_starts_after_it() {
    let mem = MemoryBlobs::new();
    let e = engine(&mem, 4);
    let b = e.batch();
    let root = apply(&b, None, vec![upsert("b", 1), upsert("d", 2), upsert("f", 3)]);
    b.flush().unwrap();

    let page = e.index_scan(&root, Some("c"), 10).unwrap();
    assert_eq!(page.iter().map(|r| r.k.as_str()).collect::<Vec<_>>(), ["d", "f"]);
    assert!(e.index_scan(&root, Some("f"), 10).unwrap().is_empty());
}
