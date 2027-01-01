//! A photo is one unit with its sidecar in History: a sidecar change reads as an edit of the photo.

use bunkerli_app::history::as_photo_edits;
use bunkerli_core::blobs::MemoryBlobs;
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_core::vault::{ChangeKind, Engine, PathEntry, Vault};

fn file(name: &str, hash: &str, id: &str) -> TreeEntry {
    TreeEntry { name: name.into(), hash: hash.into(), kind: EntryKind::File, size: Some(1), count: None, id: Some(id.into()), modified: None, created: None, conflicts: Vec::new(), extra: Default::default() }
}

fn put(engine: &Engine, root: Option<&str>, path: &[&str], entry: TreeEntry) -> String {
    let batch = engine.batch();
    let root = batch.set_entries(root, vec![PathEntry { path: path.iter().map(|s| s.to_string()).collect(), entry }], false).unwrap();
    batch.flush().unwrap();
    root
}

#[test]
fn a_sidecar_change_is_a_change_of_its_photo_and_a_new_photo_brings_its_own() {
    let engine = Engine::new(Vault::new([4; 32], MemoryBlobs::new()));
    let photo = file("IMG_1.jpg", &"a1".repeat(32), "p1");
    let before = put(&engine, None, &["Photos", "IMG_1.jpg"], photo.clone());
    let before = put(&engine, Some(&before), &["Photos", ".meta", "p1.xmp"], file("p1.xmp", &"b1".repeat(32), "s1"));
    let after = put(&engine, Some(&before), &["Photos", ".meta", "p1.xmp"], file("p1.xmp", &"b2".repeat(32), "s1"));
    let mut changes = engine.tree_diff(Some(&before), Some(&after)).unwrap();
    as_photo_edits(&engine, Some(&before), &after, &mut changes).unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!((changes[0].path.as_str(), changes[0].kind), ("Photos/IMG_1.jpg", ChangeKind::Modified));
    assert_eq!(changes[0].new.as_ref(), Some(&photo));

    let added = put(&engine, Some(&after), &["Photos", "IMG_2.jpg"], file("IMG_2.jpg", &"a2".repeat(32), "p2"));
    let added = put(&engine, Some(&added), &["Photos", ".meta", "p2.xmp"], file("p2.xmp", &"b3".repeat(32), "s2"));
    let mut changes = engine.tree_diff(Some(&after), Some(&added)).unwrap();
    as_photo_edits(&engine, Some(&after), &added, &mut changes).unwrap();
    assert_eq!(changes.iter().map(|c| (c.path.as_str(), c.kind)).collect::<Vec<_>>(), [("Photos/IMG_2.jpg", ChangeKind::Added)]);
}
