//! The merge engine (`merge_engine_test.dart`): non-overlapping auto-merge, the same file changed
//! on both sides, three-way divergence by repeated pairwise merges, the closest common ancestor,
//! and reading a long history in few requests.

use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use bunkerli_app::merge::{CommitLog, MergeEngine};
use bunkerli_core::conflict::naming::{format_stamp_micros, insert_before_extension};
use bunkerli_client::{CommitRecord, CommitsPage, OrderedCommit};
use bunkerli_core::blobs::MemoryBlobs;
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_core::vault::{Engine, PathEntry, Vault};
use bunkerli_store::Result;
use bunkerli_store::ops::registry::BoxFuture;

#[derive(Default)]
struct MemoryLog {
    commits: Mutex<Vec<CommitRecord>>,
    page_requests: AtomicUsize,
}

impl MemoryLog {
    fn commit(&self, parents: &[&str], root: &str) -> String {
        let mut commits = self.commits.lock().unwrap();
        let seq = commits.len() as u64 + 1;
        commits.push(CommitRecord { ts: String::new(), parents: parents.iter().map(|p| p.to_string()).collect(), root_hash: root.into(), seq, prev: None, seal: None, note: None });
        root.into()
    }

    fn heads(&self) -> HashSet<String> {
        let commits = self.commits.lock().unwrap();
        let parents: HashSet<&String> = commits.iter().flat_map(|c| c.parents.iter()).collect();
        commits.iter().map(|c| &c.root_hash).filter(|r| !parents.contains(r)).cloned().collect()
    }
}

struct Shared(Arc<MemoryLog>);

impl CommitLog for Shared {
    fn commits_after(&self, after: u64, limit: u64) -> BoxFuture<'static, Result<CommitsPage>> {
        self.0.page_requests.fetch_add(1, Ordering::SeqCst);
        let commits = self.0.commits.lock().unwrap();
        let page = CommitsPage {
            commits: commits.iter().enumerate().skip(after as usize).take(limit as usize).map(|(i, c)| OrderedCommit { n: i as u64 + 1, record: c.clone() }).collect(),
            total: commits.len() as u64,
        };
        Box::pin(async move { Ok(page) })
    }
}

struct Rig {
    vault: Arc<Vault>,
    log: Arc<MemoryLog>,
    merge: MergeEngine,
}

fn rig() -> Rig {
    let vault = Vault::new([3; 32], MemoryBlobs::new());
    let log = Arc::new(MemoryLog::default());
    let merge = MergeEngine::new(vault.clone(), Arc::new(Shared(log.clone())), "0a1b2c3d");
    Rig { vault, log, merge }
}

fn file(name: &str, hash: &str) -> TreeEntry {
    TreeEntry { name: name.into(), hash: hash.into(), kind: EntryKind::File, size: Some(1), count: None, id: None, modified: None, created: None, conflicts: Vec::new(), extra: Default::default() }
}

impl Rig {
    fn engine(&self) -> Engine {
        Engine::new(self.vault.clone())
    }

    fn set(&self, root: Option<&str>, entries: &[(&[&str], TreeEntry)]) -> String {
        let batch = self.engine().batch();
        let entries = entries.iter().map(|(path, entry)| PathEntry { path: path.iter().map(|s| s.to_string()).collect(), entry: entry.clone() }).collect();
        let root = batch.set_entries(root, entries, false).unwrap();
        batch.flush().unwrap();
        root
    }

    fn remove(&self, root: &str, path: &[&str]) -> String {
        let batch = self.engine().batch();
        let root = batch.remove_entries(Some(root), vec![path.iter().map(|s| s.to_string()).collect()]).unwrap();
        batch.flush().unwrap();
        root
    }

    fn names(&self, root: &str) -> HashSet<String> {
        self.engine().read_dir(root).unwrap().into_iter().map(|e| e.name).collect()
    }

    fn hash_of(&self, root: &str, name: &str) -> String {
        self.engine().read_dir(root).unwrap().into_iter().find(|e| e.name == name).unwrap().hash
    }
}

fn set_of(items: &[&str]) -> HashSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn non_overlapping_changes_on_both_sides_auto_merge_into_one_head_with_both_changes() {
    let r = rig();
    let ancestor = r.log.commit(&[], &r.set(None, &[(&["shared.txt"], file("shared.txt", "h-shared"))]));
    let head_a = r.log.commit(&[&ancestor], &r.set(Some(&ancestor), &[(&["a.txt"], file("a.txt", "h-a"))]));
    let head_b = r.log.commit(&[&ancestor], &r.set(Some(&ancestor), &[(&["b.txt"], file("b.txt", "h-b"))]));
    assert_eq!(r.log.heads(), set_of(&[&head_a, &head_b]));

    let result = r.merge.merge(&head_a, &head_b).await.unwrap();
    assert_eq!(result.conflict_count, 0);
    assert_eq!(r.names(&result.merged_root), set_of(&["shared.txt", "a.txt", "b.txt"]));
    assert_eq!(r.hash_of(&result.merged_root, "a.txt"), "h-a");
    assert_eq!(r.hash_of(&result.merged_root, "b.txt"), "h-b");

    let merged = r.log.commit(&[&head_a, &head_b], &result.merged_root);
    assert_eq!(r.log.heads(), set_of(&[&merged]));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_file_changed_differently_on_both_sides_stays_one_file_with_the_later_edit_shown() {
    let r = rig();
    let edit = |hash: &str, modified: u64| TreeEntry { id: Some("item".into()), modified: Some(modified), ..file("notes.txt", hash) };
    let ancestor = r.log.commit(&[], &r.set(None, &[(&["notes.txt"], edit("h-original", 1))]));
    let head_a = r.log.commit(&[&ancestor], &r.set(Some(&ancestor), &[(&["notes.txt"], edit("h-a-edit", 30))]));
    let head_b = r.log.commit(&[&ancestor], &r.set(Some(&ancestor), &[(&["notes.txt"], edit("h-b-edit", 20))]));

    let result = r.merge.merge(&head_a, &head_b).await.unwrap();
    assert_eq!((result.conflict_count, result.version_conflicts), (0, 1));
    let entries = r.engine().read_dir(&result.merged_root).unwrap();
    assert_eq!(entries.len(), 1, "no copy beside it");
    let notes = &entries[0];
    assert_eq!((notes.hash.as_str(), notes.id.as_deref()), ("h-a-edit", Some("item")), "the later edit is shown although its head is older");
    assert_eq!(notes.conflicts.iter().map(|v| (v.hash.as_str(), v.modified)).collect::<Vec<_>>(), [("h-b-edit", Some(20))], "the other edit is kept, not lost");
}

#[tokio::test(flavor = "multi_thread")]
async fn three_way_divergence_merges_correctly_via_repeated_pairwise_merges() {
    let r = rig();
    let ancestor = r.log.commit(&[], &r.set(None, &[(&["root.txt"], file("root.txt", "h-root"))]));
    let mut heads = Vec::new();
    for letter in ["a", "b", "c"] {
        let name = format!("{letter}.txt");
        heads.push(r.log.commit(&[&ancestor], &r.set(Some(&ancestor), &[(&[name.as_str()], file(&name, &format!("h-{letter}")))])));
    }
    assert_eq!(r.log.heads(), heads.iter().cloned().collect());

    let mut pending = heads;
    while pending.len() > 1 {
        let result = r.merge.merge(&pending[0], &pending[1]).await.unwrap();
        let merged = r.log.commit(&[&pending[0], &pending[1]], &result.merged_root);
        pending.splice(0..2, [merged]);
    }
    assert_eq!(r.log.heads(), set_of(&[&pending[0]]));
    assert_eq!(r.names(&pending[0]), set_of(&["root.txt", "a.txt", "b.txt", "c.txt"]));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_untouched_since_the_fork_file_does_not_spuriously_conflict_with_the_other_sides_edit() {
    let r = rig();
    let genesis = r.log.commit(&[], &r.set(None, &[(&["shared.txt"], file("shared.txt", "h0"))]));
    let fork_point = r.log.commit(&[&genesis], &r.set(Some(&genesis), &[(&["shared.txt"], file("shared.txt", "h1"))]));
    let head_a = fork_point.clone();
    let head_b = r.log.commit(&[&fork_point], &r.set(Some(&fork_point), &[(&["shared.txt"], file("shared.txt", "h2"))]));

    let result = r.merge.merge(&head_a, &head_b).await.unwrap();
    assert_eq!(result.conflict_count, 0, "A made no edit here — B's edit should win cleanly");
    assert_eq!(r.hash_of(&result.merged_root, "shared.txt"), "h2");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_history_is_read_in_a_few_requests_and_only_its_new_commits_the_next_time() {
    let r = rig();
    let mut previous: Option<String> = None;
    for i in 0..450u64 {
        let root = format!("{:a>64}", format!("{i:x}"));
        let parents: Vec<&str> = previous.iter().map(String::as_str).collect();
        previous = Some(r.log.commit(&parents, &root));
    }
    let fork_point = r.log.commit(&[previous.as_deref().unwrap()], &r.set(None, &[(&["shared.txt"], file("shared.txt", "h1"))]));
    let head_b = r.log.commit(&[&fork_point], &r.set(Some(&fork_point), &[(&["b.txt"], file("b.txt", "h-b"))]));

    r.log.page_requests.store(0, Ordering::SeqCst);
    r.merge.merge(&fork_point, &head_b).await.unwrap();
    assert_eq!(r.log.page_requests.load(Ordering::SeqCst), 3);

    r.log.page_requests.store(0, Ordering::SeqCst);
    r.merge.merge(&fork_point, &head_b).await.unwrap();
    assert_eq!(r.log.page_requests.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_file_the_other_side_edited_comes_back_without_a_copy() {
    let r = rig();
    let ancestor = r.log.commit(&[], &r.set(None, &[(&["notes.txt"], file("notes.txt", "h0"))]));
    let head_a = r.log.commit(&[&ancestor], &r.set(Some(&ancestor), &[(&["notes.txt"], file("notes.txt", "h-edit"))]));
    let head_b = r.log.commit(&[&ancestor], &r.remove(&ancestor, &["notes.txt"]));

    let result = r.merge.merge(&head_a, &head_b).await.unwrap();
    assert_eq!(result.conflict_count, 0);
    assert_eq!(r.names(&result.merged_root), set_of(&["notes.txt"]));
    assert_eq!(r.hash_of(&result.merged_root, "notes.txt"), "h-edit");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_the_later_head_deleted_keeps_the_other_sides_nested_edits_as_a_copy() {
    let r = rig();
    let ancestor = r.log.commit(&[], &r.set(None, &[(&["Docs", "a.txt"], file("a.txt", "h0"))]));
    let head_a = r.log.commit(&[&ancestor], &r.set(Some(&ancestor), &[(&["Docs", "a.txt"], file("a.txt", "h-edit"))]));
    let head_b = r.log.commit(&[&ancestor], &r.remove(&ancestor, &["Docs"]));

    let result = r.merge.merge(&head_a, &head_b).await.unwrap();
    assert_eq!(result.conflict_count, 1);
    let entries = r.engine().read_dir(&result.merged_root).unwrap();
    assert_eq!(entries.len(), 1);
    assert!(entries[0].name.starts_with("Docs (conflicted copy 0a1b2c3d ") && entries[0].name.ends_with(')'), "{}", entries[0].name);
    assert_eq!(entries[0].kind, EntryKind::Dir);
    assert_eq!(r.hash_of(&entries[0].hash, "a.txt"), "h-edit");
}

#[test]
fn conflicted_copy_names_match_dart() {
    assert_eq!(insert_before_extension("notes.txt", "m"), "notes (m).txt");
    assert_eq!(insert_before_extension("archive.tar.gz", "m"), "archive.tar (m).gz");
    assert_eq!(insert_before_extension(".env", "m"), ".env (m)");
    assert_eq!(insert_before_extension("README", "m"), "README (m)");
    assert_eq!(format_stamp_micros(1_792_238_096_789_123), "2026-10-17T11-54-56-789123Z");
    assert_eq!(format_stamp_micros(1_792_238_096_789_000), "2026-10-17T11-54-56-789Z");
}

fn sidecar_xml(props: &str) -> String {
    format!(r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/">{props}</rdf:Description></rdf:RDF></x:xmpmeta>"#)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sidecar_both_sides_changed_is_merged_per_property_and_the_clash_lands_in_the_photos_record() {
    use bunkerli_core::tree::photo_index::{PhotoRecord, field, record_key};
    use bunkerli_core::vault::Op;
    let r = rig();
    let dir = tempfile::tempdir().unwrap();
    let (head_a, head_b, at, index) = tokio::task::block_in_place(|| {
    let sidecar = |name: &str, props: &str, modified: u64| {
        let path = dir.path().join(name);
        std::fs::write(&path, sidecar_xml(props)).unwrap();
        let batch = r.engine().batch();
        let added = batch.add_file(&path, &Op::default()).unwrap();
        batch.flush().unwrap();
        TreeEntry { id: Some("side".into()), size: Some(added.size), modified: Some(modified), ..file("p1.xmp", &added.hash) }
    };
    let at = ["Photos", "Library", ".meta", "p1.xmp"];
    let index = vec!["Photos".to_string(), "Library".into(), ".photos.v1".into()];
    let start = r.set(None, &[(&at, sidecar("a.xmp", "<xmp:Rating>1</xmp:Rating>", 1))]);
    let batch = r.engine().batch();
    let record = PhotoRecord { key: record_key(5, "p1"), fields: [(field::FLAGS, bunkerli_core::cbor::Value::Uint(1))].into() };
    let start = batch.photo_index_put(Some(&start), &index, vec![(record.key.clone(), Some(record))], None).unwrap().unwrap();
    batch.flush().unwrap();
    let ancestor = r.log.commit(&[], &start);
    let head_a = r.log.commit(&[&ancestor], &r.set(Some(&ancestor), &[(&at, sidecar("b.xmp", "<xmp:Rating>4</xmp:Rating>", 10))]));
    let described = r#"<xmp:Rating>5</xmp:Rating><dc:description><rdf:Alt><rdf:li xml:lang="x-default">Beach</rdf:li></rdf:Alt></dc:description>"#;
    let head_b = r.log.commit(&[&ancestor], &r.set(Some(&ancestor), &[(&at, sidecar("c.xmp", described, 20))]));
    (head_a, head_b, at, index)
    });

    let result = r.merge.merge(&head_a, &head_b).await.unwrap();
    tokio::task::block_in_place(|| {
    let path: Vec<String> = at.iter().map(|s| s.to_string()).collect();
    let merged = r.engine().lookup_path(&result.merged_root, &path).unwrap().unwrap();
    assert!(merged.conflicts.is_empty(), "no file versions: merged per property");
    let text = String::from_utf8(r.engine().read_small_files_bytes(&[merged.hash.clone()], &Op::default()).unwrap().remove(0)).unwrap();
    assert!(text.contains("<xmp:Rating>5</xmp:Rating>") && text.contains("Beach"), "{text}");
    let index_entry = r.engine().lookup_path(&result.merged_root, &index).unwrap().unwrap();
    let record = r.engine().photo_index_read(&index_entry.hash).unwrap().remove(0);
    assert_eq!(record.conflicts()[&field::RATING], vec![(Some(bunkerli_core::cbor::Value::Text("<xmp:Rating>4</xmp:Rating>".into())), 10)]);
    assert_eq!(record.flags(), 1, "the rest of the record is as it was");
    });
}
