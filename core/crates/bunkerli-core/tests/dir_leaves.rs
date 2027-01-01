use std::collections::HashSet;

use bunkerli_core::blobs::MemoryBlobs;
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_core::vault::{Engine, Vault};

fn file(i: usize) -> TreeEntry {
    TreeEntry { name: format!("f{i:05}"), hash: format!("{i:064x}"), kind: EntryKind::File, size: Some(i as u64), count: None, id: None, modified: None, created: None, conflicts: Vec::new(), extra: Default::default() }
}

#[test]
fn a_changed_folder_sends_only_the_leaves_the_caller_does_not_have() {
    let mem = MemoryBlobs::new();
    let e = Engine::new(Vault::with_options([3; 32], mem.clone(), 8, Box::new(|| "id".into())));
    let b = e.batch();
    let v1 = b.add_directory((0..400).map(file).collect()).unwrap().hash;
    b.flush().unwrap();

    let first = e.read_dir_leaves(&v1, &HashSet::new()).unwrap();
    assert!(first.len() > 10, "several leaves at one_in 8");
    assert!(first.iter().all(|(_, bytes)| bytes.is_some()));
    let known: HashSet<String> = first.iter().map(|(h, _)| h.clone()).collect();

    let b = e.batch();
    let mut entries: Vec<TreeEntry> = (0..400).map(file).collect();
    entries[123].hash = format!("{:064x}", 999_999);
    let v2 = b.add_directory(entries).unwrap().hash;
    b.flush().unwrap();

    let second = e.read_dir_leaves(&v2, &known).unwrap();
    let sent = second.iter().filter(|(_, bytes)| bytes.is_some()).count();
    assert_eq!(sent, 1, "only the leaf holding the changed entry");
    assert_eq!(e.read_dir(&v2).unwrap()[123].hash, format!("{:064x}", 999_999));
}
