use std::collections::{BTreeMap, HashSet};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

mod common;
use common::serve;
use bunkerli_core::Error;
use bunkerli_core::blobs::{Blobs, HttpBlobs, LocalFirst, MemoryBlobs};
use bunkerli_core::tree::dir_tree::DirEdit;
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_core::vault::{Engine, Op, PathEntry, Vault};

const KEY: [u8; 32] = [9; 32];

fn vault(mem: &Arc<MemoryBlobs>, one_in: u32) -> Arc<Vault> {
    let counter = AtomicUsize::new(0);
    Vault::with_options(
        KEY,
        mem.clone(),
        one_in,
        Box::new(move || format!("gen-{}", counter.fetch_add(1, Ordering::Relaxed))),
    )
}

fn file(name: &str, hash: &str) -> TreeEntry {
    TreeEntry { name: name.into(), hash: hash.into(), kind: EntryKind::File, size: Some(1), count: None, id: None, modified: None, created: None, conflicts: Vec::new(), extra: Default::default() }
}

fn with_id(name: &str, hash: &str, id: &str) -> TreeEntry {
    TreeEntry { id: Some(id.into()), ..file(name, hash) }
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

fn scratch(one_in: u32, entries: Vec<TreeEntry>) -> (String, u64) {
    let mem = MemoryBlobs::new();
    let b = Engine::new(vault(&mem, one_in)).batch();
    let r = b.add_directory(entries).unwrap();
    (r.hash, r.count)
}

#[test]
fn incremental_edits_always_equal_a_from_scratch_build_at_every_depth() {
    for one_in in [2, 4, 16, 128] {
        let mem = MemoryBlobs::new();
        let v = vault(&mem, one_in);
        let mut rng = Lcg(one_in as u64);
        let mut expected: BTreeMap<String, TreeEntry> = BTreeMap::new();
        let mut root: Option<String> = None;

        for round in 0..60 {
            let mut edits = Vec::new();
            let ops = 1 + rng.next(if round % 7 == 0 { 200 } else { 6 });
            for k in 0..ops {
                let name = format!("f{:04}", rng.next(400));
                if rng.next(4) == 0 {
                    edits.push(DirEdit { name: name.clone(), entry: None });
                    expected.remove(&name);
                } else {
                    let e = with_id(&name, &format!("h{round}-{k}"), &format!("i-{name}"));
                    edits.push(DirEdit { name: name.clone(), entry: Some(e.clone()) });
                    expected.insert(name, e);
                }
            }
            let b = Engine::new(v.clone()).batch();
            let r = b.apply_edits(root.as_deref(), edits, false).unwrap();
            b.flush().unwrap();
            root = Some(r.hash.clone());

            let (want_hash, want_count) = scratch(one_in, expected.values().cloned().collect());
            assert_eq!(r.hash, want_hash, "one_in {one_in}, round {round} diverged from the canonical tree");
            assert_eq!(r.count, want_count);
            let names: Vec<String> = Engine::new(v.clone()).read_dir(&r.hash).unwrap().into_iter().map(|e| e.name).collect();
            assert_eq!(names, expected.keys().cloned().collect::<Vec<_>>());
        }
    }
}

#[test]
fn a_big_directory_is_small_nodes_and_an_edit_touches_only_a_few() {
    let mem = MemoryBlobs::new();
    let v = vault(&mem, 128);
    let entries: Vec<TreeEntry> = (0..20_000).map(|i| file(&format!("file_{i:06}.jpg"), &format!("h{i}"))).collect();
    let b = Engine::new(v.clone()).batch();
    let big = b.add_directory(entries).unwrap();
    b.flush().unwrap();

    assert_eq!(big.count, 20_000);
    assert!(mem.len() > 100, "many nodes, not one blob");

    let before = mem.keys();
    let b = Engine::new(v.clone()).batch();
    let r = b.apply_edits(Some(&big.hash), vec![DirEdit { name: "file_009999_new.jpg".into(), entry: Some(file("file_009999_new.jpg", "n")) }], true).unwrap();
    b.flush().unwrap();
    let written = mem.keys().difference(&before).count();
    assert!(written <= 6, "one added file wrote {written} blobs");
    assert_eq!(r.count, 20_001);

    mem.gets.store(0, Ordering::Relaxed);
    let engine = Engine::new(vault(&mem, 128));
    assert!(engine.dir_lookup(&big.hash, "file_012345.jpg").unwrap().is_some());
    assert!(mem.gets.load(Ordering::Relaxed) <= 3, "a lookup reads only the nodes on its path");
    assert!(engine.dir_lookup(&big.hash, "nope").unwrap().is_none());
    assert_eq!(engine.dir_count(&big.hash).unwrap(), 20_000);
}

fn patched(paths: Vec<(Vec<&str>, TreeEntry)>, root: Option<&str>, keep: bool, b: &bunkerli_core::vault::Batch) -> String {
    b.set_entries(root, paths.into_iter().map(|(p, e)| PathEntry { path: p.into_iter().map(String::from).collect(), entry: e }).collect(), keep).unwrap()
}

fn strs(p: &[&str]) -> Vec<String> {
    p.iter().map(|s| s.to_string()).collect()
}

#[test]
fn path_edits_create_folders_keep_identity_through_edits_and_renames() {
    let mem = MemoryBlobs::new();
    let engine = Engine::new(vault(&mem, 128));
    let b = engine.batch();

    let r1 = patched(vec![(vec!["docs", "a.txt"], file("a.txt", "v1"))], None, true, &b);
    let docs = engine.dir_lookup(&r1, "docs");
    assert!(docs.is_err(), "nodes staged in a batch aren't readable from the engine until flushed");
    b.flush().unwrap();

    let top = engine.read_dir(&r1).unwrap();
    let folder_id = top[0].id.clone().unwrap();
    let file_id = engine.read_dir(&top[0].hash).unwrap()[0].id.clone().unwrap();
    assert_ne!(file_id, folder_id);

    let b = engine.batch();
    let r2 = patched(vec![(vec!["docs", "a.txt"], file("a.txt", "v2"))], Some(&r1), true, &b);
    b.flush().unwrap();
    let top2 = engine.read_dir(&r2).unwrap();
    assert_eq!(top2[0].id.as_deref(), Some(folder_id.as_str()), "the folder keeps its identity");
    let a2 = engine.read_dir(&top2[0].hash).unwrap().remove(0);
    assert_eq!((a2.hash.as_str(), a2.id.as_deref()), ("v2", Some(file_id.as_str())), "an edit is the same file");

    // A rename passes keep_existing_ids = false so the moved entry's id wins, even onto a taken name.
    let b = engine.batch();
    let base = patched(vec![(vec!["old"], with_id("old", "h1", "moved-id")), (vec!["taken"], with_id("taken", "h2", "other-id"))], None, true, &b);
    let removed = b.remove_entries(Some(&base), vec![strs(&["old"])]).unwrap();
    let renamed = patched(vec![(vec!["taken"], with_id("taken", "h1", "moved-id"))], Some(&removed), false, &b);
    b.flush().unwrap();
    let final_dir = engine.read_dir(&renamed).unwrap();
    assert_eq!(final_dir.len(), 1);
    assert_eq!((final_dir[0].hash.as_str(), final_dir[0].id.as_deref()), ("h1", Some("moved-id")));
}

#[test]
fn remove_entries_across_directories_and_lookup_entry() {
    let mem = MemoryBlobs::new();
    let engine = Engine::new(vault(&mem, 128));
    let b = engine.batch();
    let root = patched(
        vec![
            (vec!["a.txt"], file("a.txt", "1")),
            (vec!["b.txt"], file("b.txt", "2")),
            (vec!["docs", "c.txt"], file("c.txt", "3")),
            (vec!["docs", "d.txt"], file("d.txt", "4")),
            (vec!["docs", "deep", "e.txt"], file("e.txt", "5")),
        ],
        None,
        true,
        &b,
    );
    // The batch can read what it just wrote, before any flush.
    assert_eq!(b.lookup_entry(Some(&root), &strs(&["docs", "deep", "e.txt"])).unwrap().unwrap().hash, "5");
    assert!(b.lookup_entry(Some(&root), &strs(&["docs", "nope"])).unwrap().is_none());
    assert!(b.lookup_entry(Some(&root), &strs(&["a.txt", "x"])).unwrap().is_none());

    let next = b
        .remove_entries(
            Some(&root),
            vec![strs(&["a.txt"]), strs(&["docs", "c.txt"]), strs(&["docs", "deep", "e.txt"]), strs(&["missing"]), strs(&["nowhere", "x"])],
        )
        .unwrap();
    b.flush().unwrap();

    let top = engine.read_dir(&next).unwrap();
    assert_eq!(top.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["docs", "b.txt"]);
    assert_eq!(top[0].count, Some(2));
    assert_eq!(engine.read_dir(&top[0].hash).unwrap().iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["deep", "d.txt"]);

    let b = engine.batch();
    assert_eq!(b.remove_entries(Some(&next), vec![strs(&["nope.txt"])]).unwrap(), next, "removing nothing changes nothing");
    let gone = b.remove_entries(Some(&next), vec![strs(&["docs"]), strs(&["docs", "d.txt"])]).unwrap();
    b.flush().unwrap();
    assert_eq!(engine.read_dir(&gone).unwrap().len(), 1);

    let err = patched_err(&b, &next);
    assert!(matches!(err, Error::Format(_)));
}

fn patched_err(b: &bunkerli_core::vault::Batch, root: &str) -> Error {
    b.set_entries(Some(root), vec![PathEntry { path: strs(&["b.txt", "x"]), entry: file("x", "h") }], true).unwrap_err()
}

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("bunkerli_{name}_{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn data(len: usize, seed: u64) -> Vec<u8> {
    let mut r = Lcg(seed);
    (0..len).map(|_| r.next(256) as u8).collect()
}

#[test]
fn files_round_trip_and_leave_no_partial_file() {
    let dir = temp_dir("roundtrip");
    let mem = MemoryBlobs::new();
    let engine = Engine::new(vault(&mem, 128));

    for (len, name) in [(0usize, "empty"), (1, "one"), (1_048_577, "just-over-min"), (9 * 1_048_576 + 3, "nine")] {
        let src = dir.join(format!("{name}.src"));
        let bytes = data(len, len as u64 + 1);
        std::fs::write(&src, &bytes).unwrap();

        let b = engine.batch();
        let added = b.add_file(&src, &Op::default()).unwrap();
        b.flush().unwrap();
        assert_eq!(added.size, len as u64);

        let target = dir.join(format!("{name}.out"));
        let op = Op::default();
        let told = Arc::new(std::sync::Mutex::new((0u64, 0u64)));
        let last = told.clone();
        op.on_progress(move |done, total| *last.lock().unwrap() = (done, total));
        engine.read_file_to(&added.hash, &target, &op).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), bytes, "{name}");
        assert!(!PathBuf::from(format!("{}.part", target.display())).exists());
        assert_eq!(op.done.load(Ordering::Relaxed), len as u64);
        if len > 0 {
            assert_eq!(*told.lock().unwrap(), (len as u64, len as u64), "{name}");
        }
    }
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_chunk_can_be_read_on_its_own_and_the_chunks_make_the_file() {
    let dir = temp_dir("chunks");
    let mem = MemoryBlobs::new();
    let engine = Engine::new(vault(&mem, 128));
    let bytes = data(9 * 1_048_576 + 3, 7);
    let src = dir.join("big.src");
    std::fs::write(&src, &bytes).unwrap();
    let b = engine.batch();
    let added = b.add_file(&src, &Op::default()).unwrap();
    b.flush().unwrap();

    let manifest = engine.read_manifest(&added.hash).unwrap();
    assert!(manifest.chunks.len() > 1);
    let mut joined = Vec::new();
    for (i, chunk) in manifest.chunks.iter().enumerate() {
        let target = dir.join("chunks").join(i.to_string());
        let len = engine.read_chunk_to(chunk, &target, &Op::default()).unwrap();
        assert_eq!(len, std::fs::metadata(&target).unwrap().len());
        assert!(!PathBuf::from(format!("{}.part", target.display())).exists());
        // Asking again answers from the file that is there.
        assert_eq!(engine.read_chunk_to(chunk, &target, &Op::default()).unwrap(), len);
        joined.extend(std::fs::read(&target).unwrap());
    }
    assert_eq!(joined, bytes);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_file_already_uploaded_uploads_nothing_the_second_time() {
    let dir = temp_dir("dedup");
    let mem = MemoryBlobs::new();
    let engine = Engine::new(vault(&mem, 128));
    let src = dir.join("f.bin");
    std::fs::write(&src, data(5 * 1_048_576, 4)).unwrap();

    let b = engine.batch();
    b.add_file(&src, &Op::default()).unwrap();
    assert!(b.flush().unwrap().uploaded > 0);

    mem.puts.store(0, Ordering::Relaxed);
    let b = engine.batch();
    b.add_file(&src, &Op::default()).unwrap();
    let stats = b.flush().unwrap();
    assert_eq!((stats.uploaded, mem.puts.load(Ordering::Relaxed)), (0, 0));
    assert!(stats.deduped > 0);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn hashing_a_file_gives_the_stored_hash_and_stages_nothing() {
    let dir = temp_dir("hash_only");
    let mem = MemoryBlobs::new();
    let engine = Engine::new(vault(&mem, 128));
    let src = dir.join("f.bin");
    std::fs::write(&src, data(5 * 1_048_576 + 7, 9)).unwrap();

    let dry = engine.batch();
    let hashed = dry.hash_file(&src, &Op::default()).unwrap();
    assert_eq!(dry.upload_progress().1, 0);
    dry.flush().unwrap();
    assert!(mem.is_empty());

    let real = engine.batch();
    let added = real.add_file(&src, &Op::default()).unwrap();
    assert_eq!((hashed.hash, hashed.size), (added.hash, added.size));
}

#[test]
fn cancelling_stops_a_download_and_leaves_nothing_at_the_target() {
    let dir = temp_dir("cancel");
    let mem = MemoryBlobs::new();
    let engine = Engine::new(vault(&mem, 128));
    let src = dir.join("f.bin");
    std::fs::write(&src, data(24 * 1_048_576, 6)).unwrap();
    let b = engine.batch();
    let added = b.add_file(&src, &Op::default()).unwrap();
    b.flush().unwrap();

    let target = dir.join("out.bin");
    let op = Op::default();
    op.cancel();
    assert!(matches!(engine.read_file_to(&added.hash, &target, &op), Err(Error::Cancelled)));
    assert!(!target.exists());
    assert!(!PathBuf::from(format!("{}.part", target.display())).exists());

    engine.read_file_to(&added.hash, &target, &Op::default()).unwrap();
    assert_eq!(std::fs::read(&target).unwrap().len(), 24 * 1_048_576);

    // An upload can be cancelled too.
    let op = Op::default();
    op.cancel();
    assert!(matches!(engine.batch().add_file(&src, &op), Err(Error::Cancelled)));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn local_blobs_are_read_before_the_network() {
    let dir = temp_dir("local");
    let mem = MemoryBlobs::new();
    let hash = "ab".repeat(32);
    let shard = dir.join("ab");
    std::fs::create_dir_all(&shard).unwrap();
    std::fs::write(shard.join(&hash), b"local bytes").unwrap();

    let blobs = LocalFirst { dir: dir.clone(), inner: mem.clone() };
    assert_eq!(blobs.get(&hash).unwrap(), b"local bytes");
    assert_eq!(mem.gets.load(Ordering::Relaxed), 0, "never touched the network");
    assert!(matches!(blobs.get(&"cd".repeat(32)), Err(Error::NotFound(_))));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn the_http_backend_speaks_the_blob_api() {
    let store = Arc::new(Mutex::new(BTreeMap::new()));
    let url = serve(store.clone());
    let http = HttpBlobs::new(&url, "vault-one");

    http.put("aa11", b"payload").unwrap();
    assert_eq!(http.get("aa11").unwrap(), b"payload");
    assert!(matches!(http.get("missing"), Err(Error::NotFound(_))));
    let existing: HashSet<String> = http.existing(&["aa11".into(), "zz".into()]).unwrap();
    assert_eq!(existing, HashSet::from(["aa11".to_string()]));
    assert!(http.existing(&[]).unwrap().is_empty());

    // Another vault on the same server cannot see it, read it or probe for it.
    let other = HttpBlobs::new(&url, "vault-two");
    assert!(matches!(other.get("aa11"), Err(Error::NotFound(_))));
    assert!(other.existing(&["aa11".into()]).unwrap().is_empty());
}

#[test]
fn conserving_energy_runs_one_thing_at_a_time_and_changes_nothing_else() {
    use bunkerli_core::power;
    power::set_conserve(false);
    assert_eq!(power::parallelism(8), 8);
    assert_eq!(power::parallelism(0), 1);
    power::set_conserve(true);
    assert_eq!(power::parallelism(8), 1);
    assert!(power::conserving());
    power::set_conserve(false);
    assert!(!power::conserving());
}

#[test]
fn vault_ids_are_checked_before_they_reach_a_url() {
    use bunkerli_core::blobs::is_valid_vault_id;
    assert!(is_valid_vault_id("photos"));
    assert!(is_valid_vault_id("a-b_C9"));
    assert!(!is_valid_vault_id(""));
    assert!(!is_valid_vault_id(".."));
    assert!(!is_valid_vault_id("a/b"));
    assert!(!is_valid_vault_id("a b"));
    assert!(!is_valid_vault_id(&"x".repeat(129)));
}

#[test]
fn an_unreachable_server_is_a_network_error_the_host_can_retry() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    assert!(matches!(HttpBlobs::new(&url, "v").get("x"), Err(Error::Network(_))));
}

#[test]
fn a_whole_batch_works_over_http() {
    let store = Arc::new(Mutex::new(BTreeMap::new()));
    let blobs: Arc<dyn Blobs> = Arc::new(HttpBlobs::new(&serve(store.clone()), "vault-one"));
    let v = Vault::new(KEY, blobs);
    let engine = Engine::new(v);

    let dir = temp_dir("http");
    let src = dir.join("f.bin");
    std::fs::write(&src, data(3 * 1_048_576 + 9, 8)).unwrap();
    let b = engine.batch();
    let added = b.add_file(&src, &Op::default()).unwrap();
    let root = b.set_entries(None, vec![PathEntry { path: strs(&["f.bin"]), entry: TreeEntry { hash: added.hash.clone(), size: Some(added.size), ..file("f.bin", "") } }], true).unwrap();
    b.flush().unwrap();

    let out = dir.join("out.bin");
    let listing = engine.read_dir(&root).unwrap();
    engine.read_file_to(&listing[0].hash, &out, &Op::default()).unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), std::fs::read(&src).unwrap());
    std::fs::remove_dir_all(dir).ok();
}

fn dir(name: &str, hash: &str) -> TreeEntry {
    TreeEntry { kind: EntryKind::Dir, size: None, count: Some(0), ..file(name, hash) }
}

#[test]
fn a_listing_is_folders_first_then_names_ignoring_case() {
    let mem = MemoryBlobs::new();
    let engine = Engine::new(vault(&mem, 2));
    let b = engine.batch();
    let r = b.add_directory(vec![file("b.txt", "1"), file("B.txt", "2"), dir("zeta", "3"), file("a.txt", "4"), dir("Alpha", "5")]).unwrap();
    b.flush().unwrap();
    let names: Vec<String> = engine.read_dir(&r.hash).unwrap().into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["Alpha", "zeta", "a.txt", "B.txt", "b.txt"]);
}

#[test]
fn a_name_is_one_entry_whether_file_or_folder() {
    for one_in in [2, 128] {
        let mem = MemoryBlobs::new();
        let engine = Engine::new(vault(&mem, one_in));
        let others: Vec<TreeEntry> = (0..40).map(|i| file(&format!("n{i:02}"), &format!("o{i}"))).collect();
        let b = engine.batch();
        let start = b.add_directory([others.clone(), vec![file("x", "f")]].concat()).unwrap();
        let swapped = b.apply_edits(Some(&start.hash), vec![DirEdit { name: "x".into(), entry: Some(dir("x", "d")) }], true).unwrap();
        b.flush().unwrap();

        assert_eq!(swapped.count, 41);
        assert_eq!(engine.dir_lookup(&swapped.hash, "x").unwrap().unwrap().kind, EntryKind::Dir);
        let (want, _) = scratch(one_in, [others.clone(), vec![dir("x", "d")]].concat());
        assert_eq!(swapped.hash, want);

        let diff = engine.diff(Some(&start.hash), Some(&swapped.hash)).unwrap();
        assert_eq!(diff.len(), 1, "one change, not a removal and an addition");
        assert_eq!(diff[0].old.as_ref().unwrap().kind, EntryKind::File);
        assert_eq!(diff[0].new.as_ref().unwrap().kind, EntryKind::Dir);

        let b = engine.batch();
        let removed = b.apply_edits(Some(&swapped.hash), vec![DirEdit { name: "x".into(), entry: None }], true).unwrap();
        b.flush().unwrap();
        assert_eq!(removed.hash, scratch(one_in, others).0);
    }
}

#[test]
fn decomposed_names_are_the_same_entry_as_composed_ones() {
    let mem = MemoryBlobs::new();
    let engine = Engine::new(vault(&mem, 128));
    let b = engine.batch();
    let r = b.add_directory(vec![file("Cafe\u{301}.txt", "1")]).unwrap();
    let r = b.apply_edits(Some(&r.hash), vec![DirEdit { name: "Caf\u{e9}.txt".into(), entry: Some(file("Caf\u{e9}.txt", "2")) }], true).unwrap();
    b.flush().unwrap();
    assert_eq!(r.count, 1);
    let found = engine.dir_lookup(&r.hash, "Cafe\u{301}.txt").unwrap().unwrap();
    assert_eq!((found.name.as_str(), found.hash.as_str()), ("Caf\u{e9}.txt", "2"));
}

#[test]
fn with_a_pack_size_small_blobs_go_up_in_pack_sized_batches_and_big_ones_alone() {
    let pack = 16 * 1024;
    let mem = MemoryBlobs::with_pack_size(pack);
    let v = vault(&mem, 16);
    let entries: Vec<TreeEntry> = (0..5_000).map(|i| file(&format!("file_{i:06}.jpg"), &format!("h{i}"))).collect();
    let b = Engine::new(v.clone()).batch();
    let dir = b.add_directory(entries).unwrap();
    b.flush().unwrap();

    assert_eq!(mem.puts.load(Ordering::Relaxed), 0, "every tree node is smaller than a pack");
    assert_eq!(mem.batched.load(Ordering::Relaxed), mem.len());
    let sizes = mem.batch_sizes.lock().unwrap().clone();
    assert!(sizes.len() > 1);
    let full = sizes.iter().filter(|&&size| size >= pack).count();
    assert!(full >= sizes.len() - 2, "all but the last batch of each flush fill a pack: {sizes:?}");
    assert_eq!(Engine::new(vault(&mem, 16)).dir_count(&dir.hash).unwrap(), 5_000);

    let dir = std::env::temp_dir().join(format!("bunkerli-pack-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let big = dir.join("big.bin");
    let mut lcg = Lcg(7);
    std::fs::write(&big, (0..3 * 1024 * 1024).map(|_| lcg.next(256) as u8).collect::<Vec<u8>>()).unwrap();
    let before = mem.puts.load(Ordering::Relaxed);
    let b = Engine::new(v).batch();
    b.add_file(&big, &Op::default()).unwrap();
    b.flush().unwrap();
    assert!(mem.puts.load(Ordering::Relaxed) > before, "chunks bigger than a pack are sent on their own");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_blob_that_is_not_the_one_asked_for_is_refused() {
    let mem = MemoryBlobs::new();
    let v = vault(&mem, 128);
    let b = Engine::new(v.clone()).batch();
    let one = b.add_directory(vec![file("a", "x")]).unwrap();
    let two = b.add_directory(vec![file("b", "y")]).unwrap();
    b.flush().unwrap();
    let other = mem.get(&two.hash).unwrap();
    mem.put(&one.hash, &other).unwrap();

    let engine = Engine::new(vault(&mem, 128));
    assert!(matches!(engine.read_dir(&one.hash), Err(Error::Format(_))));
}

#[test]
fn duplicates_are_files_with_the_same_hash_anywhere_under_the_base() {
    let mem = MemoryBlobs::new();
    let engine = Engine::new(vault(&mem, 4));
    let b = engine.batch();
    let at = |path: &[&str], entry: TreeEntry| PathEntry { path: strs(path), entry };
    let empty = TreeEntry { size: Some(0), ..file("empty", "E") };
    let root = b
        .set_entries(
            None,
            vec![
                at(&["Files", "a", "one.jpg"], file("one.jpg", "SAME")),
                at(&["Files", "b", "deep", "copy.jpg"], file("copy.jpg", "SAME")),
                at(&["Files", "b", "unique.txt"], file("unique.txt", "U")),
                at(&["Files", "a", ".thumbs", "one.jpg"], file("one.jpg", "SAME")),
                at(&["Files", "e1"], empty.clone()),
                at(&["Files", "e2"], empty),
                at(&["Photos", "elsewhere.jpg"], file("elsewhere.jpg", "SAME")),
            ],
            false,
        )
        .unwrap();
    b.flush().unwrap();

    let groups = engine.find_duplicates(&root, &strs(&["Files"]), &strs(&[".thumbs"]), &Op::default()).unwrap();

    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].hash, "SAME");
    assert_eq!(groups[0].paths, vec![strs(&["a", "one.jpg"]), strs(&["b", "deep", "copy.jpg"])]);
    let everywhere = engine.find_duplicates(&root, &[], &[], &Op::default()).unwrap();
    assert_eq!(everywhere[0].paths.len(), 4);
    assert!(engine.find_duplicates(&root, &strs(&["nope"]), &[], &Op::default()).unwrap().is_empty());
}

#[test]
fn blob_existence_checks_split_at_one_thousand_hashes() {
    for count in [0, 1, 999, 1_000, 1_001, 12_756] {
        let hashes: Vec<String> = (0..count).map(|n| format!("{n:064x}")).collect();
        let expected: HashSet<String> = hashes.iter().step_by(2).cloned().collect();
        let store = Arc::new(Mutex::new(expected.iter().map(|h| (format!("v/{h}"), vec![1])).collect()));
        let checks = Arc::new(Mutex::new(Vec::new()));
        let url = common::serve_recording_exists(store, checks.clone());
        let http = HttpBlobs::new(&url, "v");
        assert_eq!(http.existing(&hashes).unwrap(), expected);
        let sizes: Vec<usize> = hashes.chunks(1_000).map(|chunk| chunk.len()).collect();
        assert_eq!(*checks.lock().unwrap(), sizes);
    }
}

#[test]
fn files_encrypted_at_once_into_one_blob_directory_all_land() {
    let dir = temp_dir("local-at-once");
    let blobs = dir.join("blobs");
    let engine = Engine::new(vault(&MemoryBlobs::new(), 128));
    for round in 0..20u64 {
        let src = dir.join(format!("{round}.src"));
        std::fs::write(&src, data(4096, round + 1)).unwrap();
        let results: Vec<_> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..8).map(|_| s.spawn(|| engine.local_batch().encrypt_file_local(&src, &blobs, &Op::default()))).collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        for result in results {
            result.unwrap();
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
