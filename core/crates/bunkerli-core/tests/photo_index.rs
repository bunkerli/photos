use std::collections::BTreeMap;
use std::sync::Arc;

use bunkerli_core::blobs::MemoryBlobs;
use bunkerli_core::cbor::Value;
use bunkerli_core::tree::node::EntryKind;
use bunkerli_core::tree::photo_index::{INDEX_NAME, PhotoOp, PhotoRecord, field, flag, record_key};
use bunkerli_core::vault::{Batch, Engine, Vault};

const KEY: [u8; 32] = [7; 32];

fn engine(mem: &Arc<MemoryBlobs>) -> Engine {
    Engine::new(Vault::with_options(KEY, mem.clone(), 4, Box::new(|| "id".into())))
}

fn index_path() -> Vec<String> {
    vec!["Photos".into(), INDEX_NAME.into()]
}

fn create(ms: u64, id: &str) -> PhotoOp {
    PhotoOp::Create(PhotoRecord {
        key: record_key(ms, id),
        fields: BTreeMap::from([(field::FLAGS, Value::Uint(flag::XMP))]),
    })
}

fn edit(b: &Batch, root: Option<&str>, ops: Vec<PhotoOp>) -> String {
    b.photo_index_edit(root, &index_path(), ops).unwrap().root.unwrap()
}

fn index_root(e: &Engine, root: &str) -> String {
    let entry = e.lookup_path(root, &index_path()).unwrap().unwrap();
    assert_eq!(entry.kind, EntryKind::Index);
    entry.hash
}

#[test]
fn edits_land_in_an_index_entry_and_read_back_newest_first() {
    let mem = MemoryBlobs::new();
    let e = engine(&mem);
    let b = e.batch();
    let root = edit(&b, None, (0..40).map(|i| create(1_000 + i, &format!("p{i}"))).collect());
    let root = edit(&b, Some(&root), vec![PhotoOp::Flag { key: record_key(1_005, "p5"), bits: flag::FAVOURITE, on: true }]);
    b.flush().unwrap();

    let records = e.photo_index_read(&index_root(&e, &root)).unwrap();
    assert_eq!(records.len(), 40);
    assert_eq!(records[0].id(), "p39");
    let p5 = records.iter().find(|r| r.id() == "p5").unwrap();
    assert_eq!(p5.flags(), flag::XMP | flag::FAVOURITE);
}

#[test]
fn an_edit_that_changes_nothing_leaves_the_root_alone() {
    let mem = MemoryBlobs::new();
    let e = engine(&mem);
    let b = e.batch();
    let root = edit(&b, None, vec![create(1, "a")]);
    let again = b.photo_index_edit(Some(&root), &index_path(), vec![create(1, "a")]).unwrap();
    assert!(!again.changed);
    assert_eq!(again.root.as_deref(), Some(root.as_str()));
    assert_eq!(again.outcome.skipped, 1);
}

#[test]
fn a_fork_merges_field_by_field_and_keeps_the_losing_location() {
    let mem = MemoryBlobs::new();
    let e = engine(&mem);
    let b = e.batch();
    let ancestor = edit(&b, None, vec![create(1, "a"), create(2, "b")]);
    let loc = |n: i64| Some(Value::Array(vec![Value::int(n), Value::int(n)]));
    let base = edit(
        &b,
        Some(&ancestor),
        vec![
            PhotoOp::Flag { key: record_key(1, "a"), bits: flag::FAVOURITE, on: true },
            PhotoOp::Set { key: record_key(2, "b"), field: field::LOCATION, from: None, to: loc(1), at: Some(10) },
        ],
    );
    let other = edit(
        &b,
        Some(&ancestor),
        vec![
            PhotoOp::Set { key: record_key(1, "a"), field: field::LOCATION, from: None, to: loc(5), at: Some(5) },
            PhotoOp::Set { key: record_key(2, "b"), field: field::LOCATION, from: None, to: loc(2), at: Some(20) },
        ],
    );
    b.flush().unwrap();
    let (merged, conflicts) = b
        .photo_index_merge(
            Some(&index_root(&e, &ancestor)),
            Some(&index_root(&e, &base)),
            Some(&index_root(&e, &other)),
        )
        .unwrap();
    b.flush().unwrap();

    assert_eq!(conflicts, 1);
    let records = e.photo_index_read(&merged.hash).unwrap();
    let a = records.iter().find(|r| r.id() == "a").unwrap();
    assert_eq!(a.flags(), flag::XMP | flag::FAVOURITE);
    assert_eq!(a.fields.get(&field::LOCATION).cloned(), loc(5));
    let rb = records.iter().find(|r| r.id() == "b").unwrap();
    assert_eq!(rb.fields.get(&field::LOCATION).cloned(), loc(2), "the value set last is shown, whichever head reached the server later");
    assert_eq!(rb.conflicts()[&field::LOCATION], vec![(loc(1), 10)], "the other is kept unresolved");
    assert_eq!(rb.times()[&field::LOCATION], 20);
}
