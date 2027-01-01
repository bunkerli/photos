use std::collections::{BTreeMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::path::PathBuf;

use bunkerli_core::blobs::{Blobs, HttpBlobs, LocalFirst, MemoryBlobs};
use bunkerli_core::crypto;
use bunkerli_core::roots::changes::{OwnedItem, changes_between, prefetch_steps};
use bunkerli_core::tree::dir_tree::{DirEdit, IndexRecord};
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_core::tree::photo_index::{PhotoOp, PhotoRecord, record_key};
use bunkerli_core::vault::{Engine, Op, Vault};
use bunkerli_core::{Error, Result};

const KEY: [u8; 32] = [9; 32];

struct Server {
    url: String,
    requests: Arc<Mutex<Vec<(String, Vec<String>)>>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Server {
    fn start(blobs: Arc<MemoryBlobs>, mode: &'static str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        listener.set_nonblocking(true).unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (record, stopping) = (requests.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            while !stopping.load(Ordering::Relaxed) {
                let Ok((mut stream, _)) = listener.accept() else { std::thread::sleep(Duration::from_millis(2)); continue };
                stream.set_nonblocking(false).unwrap();
                let (blobs, record) = (blobs.clone(), record.clone());
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 { return; }
                    let parts = line.split_whitespace().collect::<Vec<_>>();
                    let (method, path) = (parts[0].to_string(), parts[1].to_string());
                    let mut length = 0;
                    loop {
                        let mut line = String::new();
                        reader.read_line(&mut line).unwrap();
                        if line.trim().is_empty() { break; }
                        if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") { length = value.trim().parse().unwrap(); }
                    }
                    let mut body = vec![0; length];
                    reader.read_exact(&mut body).unwrap();
                    let hashes: Vec<String> = if method == "POST" {
                        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["hashes"].as_array().unwrap().iter().map(|h| h.as_str().unwrap().to_string()).collect()
                    } else { vec![path.rsplit('/').next().unwrap().to_string()] };
                    let ordinal = {
                        let mut requests = record.lock().unwrap();
                        requests.push((method.clone(), hashes.clone()));
                        requests.len()
                    };
                    std::thread::sleep(Duration::from_millis(15));
                    let mut status = 200;
                    let mut bytes = Vec::new();
                    if method == "POST" {
                        if let Ok(code) = mode.parse::<u16>() { status = code; }
                        else {
                            for (i, hash) in hashes.iter().enumerate() {
                                if (mode == "truncated" || (mode == "truncated_once" && ordinal == 2)) && i > 0 { break; }
                                let actual = if mode == "unexpected" { "ff".repeat(32) } else { hash.clone() };
                                bytes.extend_from_slice(&hex::decode(actual).unwrap());
                                match blobs.get(hash) {
                                    Ok(mut cipher) => {
                                        if mode == "corrupt" { cipher[0] ^= 1; }
                                        let length = if mode == "oversized" { 128 * 1024 * 1024 + 1 } else { cipher.len() as u32 };
                                        bytes.extend_from_slice(&length.to_le_bytes());
                                        bytes.extend_from_slice(&cipher);
                                    }
                                    Err(_) => bytes.extend_from_slice(&u32::MAX.to_le_bytes()),
                                }
                            }
                            if mode == "extra" { bytes.push(1); }
                        }
                    } else {
                        match blobs.get(&hashes[0]) { Ok(cipher) => bytes = cipher, Err(_) => status = 404 }
                    }
                    let declared = if mode == "stall" { bytes.len() + 1 } else { bytes.len() };
                    if write!(stream, "HTTP/1.1 {status} Status\r\nContent-Length: {declared}\r\nConnection: close\r\n\r\n").is_err() { return; }
                    // Deliberately split headers and ciphertext at unrelated boundaries.
                    for piece in bytes.chunks(17) { if stream.write_all(piece).is_err() { return; } }
                    let _ = stream.flush();
                    if mode == "stall" { std::thread::sleep(Duration::from_secs(1)); }
                });
            }
        });
        Server { url, requests, stop, thread: Some(thread) }
    }
    fn client(&self) -> Arc<HttpBlobs> { Arc::new(HttpBlobs::new(&self.url, "v")) }
    fn count(&self) -> usize { self.requests.lock().unwrap().len() }
}
impl Drop for Server {
    fn drop(&mut self) { self.stop.store(true, Ordering::Relaxed); self.thread.take().unwrap().join().unwrap(); }
}
fn vault(blobs: Arc<dyn Blobs>) -> Arc<Vault> { Vault::with_options(KEY, blobs, 4, Box::new(|| "id".into())) }
fn file(name: &str) -> TreeEntry {
    TreeEntry { name: name.into(), hash: "ab".repeat(32), kind: EntryKind::File, size: Some(1), count: None, id: None, modified: None, created: None, conflicts: Vec::new(), extra: Default::default() }
}
fn encrypted(mem: &MemoryBlobs, text: &[u8]) -> String {
    let cipher = crypto::content_encrypt(text, &KEY);
    mem.put(&cipher.hash, &cipher.bytes).unwrap();
    cipher.hash
}
fn fetched(client: &dyn Blobs, hashes: &[String]) -> Result<Vec<String>> {
    let mut seen = Vec::new();
    client.get_many(hashes, &Op::default(), &mut |hash, _| { seen.push(hash.to_string()); Ok(()) })?;
    Ok(seen)
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bunkerli_batch_{name}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn small_files_fetch_manifests_and_contents_in_batches() {
    let dir = temp_dir("small_files");
    let mem = MemoryBlobs::new();
    let writer = Engine::new(vault(mem.clone()));
    let batch = writer.batch();
    let mut files = Vec::new();
    for i in 0..40 {
        let source = dir.join(format!("source-{i}"));
        std::fs::write(&source, format!("metadata payload {i}" )).unwrap();
        let added = batch.add_file(&source, &Op::default()).unwrap();
        files.push((added.hash, dir.join(format!("target-{i}"))));
    }
    batch.flush().unwrap();

    let server = Server::start(mem, "ok");
    let reader = Engine::new(vault(server.client()));
    reader.read_small_files_to(&files, &Op::default()).unwrap();

    for (i, (_, target)) in files.iter().enumerate() {
        assert_eq!(std::fs::read_to_string(target).unwrap(), format!("metadata payload {i}"));
    }
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 2, "one manifest batch and one content batch");
    assert!(requests.iter().all(|(method, hashes)| method == "POST" && hashes.len() == 40));
}

#[test]
fn small_files_come_back_in_memory_in_request_order_with_the_same_batching() {
    let dir = temp_dir("small_bytes");
    let mem = MemoryBlobs::new();
    let writer = Engine::new(vault(mem.clone()));
    let batch = writer.batch();
    let mut hashes = Vec::new();
    for i in 0..40 {
        let source = dir.join(format!("bytes-source-{i}"));
        std::fs::write(&source, format!("in memory payload {i}")).unwrap();
        hashes.push(batch.add_file(&source, &Op::default()).unwrap().hash);
    }
    batch.flush().unwrap();
    hashes.reverse();

    let server = Server::start(mem, "ok");
    let reader = Engine::new(vault(server.client()));
    let files = reader.read_small_files_bytes(&hashes, &Op::default()).unwrap();

    for (n, bytes) in files.iter().enumerate() {
        assert_eq!(bytes, format!("in memory payload {}", 39 - n).as_bytes());
    }
    assert_eq!(server.requests.lock().unwrap().len(), 2, "one manifest batch and one content batch");
}

#[test]
fn small_files_in_memory_are_refused_past_the_total_cap() {
    let dir = temp_dir("small_bytes_cap");
    let mem = MemoryBlobs::new();
    let writer = Engine::new(vault(mem.clone()));
    let batch = writer.batch();
    let source = dir.join("big");
    std::fs::write(&source, vec![7u8; 3 * 1024 * 1024]).unwrap();
    let hash = batch.add_file(&source, &Op::default()).unwrap().hash;
    batch.flush().unwrap();

    let server = Server::start(mem, "ok");
    let reader = Engine::new(vault(server.client()));
    assert_eq!(reader.read_small_files_bytes(&vec![hash.clone(); 5], &Op::default()).unwrap().len(), 5);
    assert!(reader.read_small_files_bytes(&vec![hash; 6], &Op::default()).is_err());
}

#[test]
fn pictures_are_hashed_compared_and_measured_by_vault_hash_without_a_file() {
    let dir = temp_dir("fused_pictures");
    let mem = MemoryBlobs::new();
    let batch = Engine::new(vault(mem.clone())).batch();
    let png = |name: &str, w: u32, h: u32| {
        let image = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 7 % 256) as u8, (y * 5 % 256) as u8, ((x + y) % 256) as u8]));
        let path = dir.join(name);
        image.save(&path).unwrap();
        (batch.add_file(&path, &Op::default()).unwrap().hash, std::fs::read(&path).unwrap())
    };
    let (a, a_bytes) = png("a.png", 48, 32);
    let (b, b_bytes) = png("b.png", 96, 64);
    batch.flush().unwrap();

    let reader = Engine::new(vault(mem));
    let op = Op::default();
    let hashed = reader.phash_vault_file(&a, &op).unwrap();
    let direct = bunkerli_core::phash::hash_bytes(&a_bytes).unwrap();
    assert_eq!((hashed.hash, hashed.width, hashed.height), (direct.hash, 48, 32));
    assert_eq!(reader.image_size_vault_file(&b, &op).unwrap(), Some((96, 64)));
    let fused = reader.compare_vault_files(&a, &b, &op).unwrap();
    let direct = bunkerli_core::phash::compare_bytes(&a_bytes, &b_bytes).unwrap();
    assert_eq!(fused.correlation, direct.correlation);
}

#[test]
fn shared_frontiers_cover_sibling_directories_and_photo_indexes_even_on_battery() {
    let mem = MemoryBlobs::new();
    let builder = Engine::new(vault(mem.clone()));
    let b = builder.batch();
    let mut entries = Vec::new();
    for d in 0..24 {
        let dir = b.add_directory((0..120).map(|i| file(&format!("f-{d}-{i:04}"))).collect()).unwrap();
        entries.push(TreeEntry { name: format!("folder-{d}"), hash: dir.hash, kind: EntryKind::Dir, count: Some(dir.count), ..file("") });
    }
    let root = b.add_directory(entries).unwrap().hash;
    let root = b.photo_index_edit(Some(&root), &["photos".into()], (0..300).map(|i| PhotoOp::Create(PhotoRecord { key: record_key(i, &i.to_string()), fields: BTreeMap::new() })).collect()).unwrap().root.unwrap();
    b.flush().unwrap();
    assert!(mem.len() > 430);
    for conserving in [false, true] {
        bunkerli_core::power::set_conserve(conserving);
        let server = Server::start(mem.clone(), "ok");
        let engine = Engine::new(vault(server.client()));
        let changes = changes_between(&engine, None, Some(&root), &[]).unwrap();
        assert_eq!(changes.iter().filter(|c| matches!(&c.new, Some(OwnedItem::Entry { entry, .. }) if entry.kind == EntryKind::File)).count(), 24 * 120);
        assert_eq!(changes.iter().filter(|c| matches!(&c.new, Some(OwnedItem::Record { .. }))).count(), 300);
        let count = server.count();
        eprintln!("FRONTIER nodes={} requests={count} conserve={conserving}", mem.len());
        assert!(count < 30, "{count} requests for {} metadata nodes", mem.len());
        let requests = server.requests.lock().unwrap();
        assert!(requests.iter().all(|(method, hashes)| method == "POST" && hashes.len() <= 1024));
        assert!(requests.iter().any(|(_, hashes)| hashes.len() > 24));
        let all = requests.iter().flat_map(|(_, h)| h).collect::<Vec<_>>();
        assert_eq!(all.len(), all.iter().collect::<HashSet<_>>().len(), "no duplicate downloads");
        drop(requests);
        changes_between(&engine, None, Some(&root), &[]).unwrap();
        assert_eq!(server.count(), count, "cached walk must not download");
    }
    bunkerli_core::power::set_conserve(false);
}

#[test]
fn general_index_uses_the_same_batched_reader_and_equal_diff_fetches_nothing() {
    let mem = MemoryBlobs::new();
    let writer = Engine::new(vault(mem.clone()));
    let b = writer.batch();
    let index = b.index_apply(None, (0..300).map(|i| DirEdit { name: format!("k{i:04}"), entry: Some(IndexRecord { k: format!("k{i:04}"), v: serde_json::json!(i) }) }).collect()).unwrap();
    b.flush().unwrap();
    let server = Server::start(mem, "ok");
    let engine = Engine::new(vault(server.client()));
    assert!(engine.diff(Some(&index.hash), Some(&index.hash)).unwrap().is_empty());
    assert_eq!(server.count(), 0);
    assert_eq!(engine.index_scan(&index.hash, None, 400).unwrap().len(), 300);
    assert!(server.requests.lock().unwrap().iter().any(|(_, hashes)| hashes.len() > 1));
}

#[test]
fn framing_integrity_and_missing_errors_never_fall_back() {
    let mem = MemoryBlobs::new();
    let a = encrypted(&mem, b"first");
    let b = encrypted(&mem, b"second");
    for mode in ["truncated", "unexpected", "corrupt", "oversized", "extra"] {
        let server = Server::start(mem.clone(), mode);
        let mut complete = Vec::new();
        let result = server.client().get_many(&[a.clone(), b.clone()], &Op::default(), &mut |h, _| { complete.push(h.to_string()); Ok(()) });
        assert!(matches!(result, Err(Error::Format(_))), "{mode}: {result:?}");
        if mode == "truncated" { assert_eq!(complete, vec![a.clone()]); }
        assert_eq!(server.count(), 1);
    }
    let server = Server::start(mem, "ok");
    assert!(matches!(fetched(server.client().as_ref(), &["ff".repeat(32)]), Err(Error::NotFound(_))));
    assert_eq!(server.count(), 1);
}

#[test]
fn unsupported_endpoint_is_remembered_but_auth_quota_and_server_failures_are_errors() {
    let mem = MemoryBlobs::new();
    let hashes = vec![encrypted(&mem, b"first"), encrypted(&mem, b"second")];
    for mode in ["404", "405", "501"] {
        let server = Server::start(mem.clone(), mode);
        let client = server.client();
        assert_eq!(fetched(client.as_ref(), &hashes).unwrap(), hashes);
        assert_eq!(fetched(client.as_ref(), &hashes).unwrap(), hashes);
        let requests = server.requests.lock().unwrap();
        assert_eq!(requests.iter().filter(|(m, _)| m == "POST").count(), 1);
        assert_eq!(requests.iter().filter(|(m, _)| m == "GET").count(), 4);
    }
    for mode in ["401", "403", "429", "500"] {
        let server = Server::start(mem.clone(), mode);
        assert!(matches!(fetched(server.client().as_ref(), &hashes), Err(Error::Http { .. })));
        assert_eq!(server.count(), 1);
    }
}

#[test]
fn more_than_1024_hashes_are_split_and_local_first_only_sends_missing_hashes() {
    let mem = MemoryBlobs::new();
    let hashes = (0u32..1030).map(|i| encrypted(&mem, &i.to_le_bytes())).collect::<Vec<_>>();
    let server = Server::start(mem.clone(), "ok");
    assert_eq!(fetched(server.client().as_ref(), &hashes).unwrap(), hashes);
    assert_eq!(server.requests.lock().unwrap().iter().map(|(_, h)| h.len()).collect::<Vec<_>>(), vec![1024, 6]);
    let dir = std::env::temp_dir().join(format!("bunkerli_batch_local_{}", bunkerli_core::vault::random_id()));
    std::fs::create_dir_all(dir.join(&hashes[0][..2])).unwrap();
    std::fs::write(dir.join(&hashes[0][..2]).join(&hashes[0]), mem.get(&hashes[0]).unwrap()).unwrap();
    let local = LocalFirst { dir: dir.clone(), inner: server.client() };
    let results = fetched(&local, &hashes[..2]).unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(server.requests.lock().unwrap().last().unwrap().1, vec![hashes[1].clone()]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cancellation_interrupts_a_stalled_body_and_keeps_completed_records() {
    let mem = MemoryBlobs::new();
    let hash = encrypted(&mem, b"first");
    let server = Server::start(mem, "stall");
    let op = Arc::new(Op::default());
    let signal = op.clone();
    let cancel = std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(150)); signal.cancel(); });
    let start = Instant::now();
    let mut complete = Vec::new();
    assert!(matches!(server.client().get_many(&[hash.clone()], &op, &mut |h, _| { complete.push(h.to_string()); Ok(()) }), Err(Error::Cancelled)));
    assert_eq!(complete, vec![hash]);
    assert!(start.elapsed() < Duration::from_millis(800));
    cancel.join().unwrap();
}

#[test]
fn a_targeted_diff_never_downloads_unchanged_sibling_subtrees() {
    let mem = MemoryBlobs::new();
    let writer = Engine::new(vault(mem.clone()));
    let b = writer.batch();
    let untouched = b.add_directory((0..200).map(|i| file(&format!("u{i:04}"))).collect()).unwrap();
    let changed = b.add_directory(vec![file("before")]).unwrap();
    let entries = vec![
        TreeEntry { name: "unchanged".into(), hash: untouched.hash.clone(), kind: EntryKind::Dir, count: Some(untouched.count), ..file("") },
        TreeEntry { name: "changed".into(), hash: changed.hash.clone(), kind: EntryKind::Dir, count: Some(changed.count), ..file("") },
    ];
    let old = b.add_directory(entries.clone()).unwrap().hash;
    let changed = b.add_directory(vec![file("after")]).unwrap();
    let mut entries = entries;
    entries[1].hash = changed.hash;
    let new = b.add_directory(entries).unwrap().hash;
    b.flush().unwrap();
    let server = Server::start(mem, "ok");
    let engine = Engine::new(vault(server.client()));
    assert_eq!(changes_between(&engine, Some(&old), Some(&new), &[]).unwrap().len(), 2);
    assert!(!server.requests.lock().unwrap().iter().flat_map(|(_, h)| h).any(|h| h == &untouched.hash));
    assert!(server.count() <= 4);
}

#[test]
fn reading_ahead_a_page_of_commits_takes_a_request_per_level_and_skips_unfollowed_folders() {
    let mem = MemoryBlobs::new();
    let writer = Engine::new(vault(mem.clone()));
    let b = writer.batch();
    let dir_entry = |name: &str, hash: &str, count: u64| TreeEntry { name: name.into(), hash: hash.into(), kind: EntryKind::Dir, count: Some(count), ..file("") };
    let mut followed = b.add_directory((0..300).map(|i| file(&format!("f{i:04}"))).collect()).unwrap().hash;
    followed = b.photo_index_edit(Some(&followed), &["photos".into()], (0..200).map(|i| PhotoOp::Create(PhotoRecord { key: record_key(i, &i.to_string()), fields: BTreeMap::new() })).collect()).unwrap().root.unwrap();
    let mut other = b.add_directory((0..300).map(|i| file(&format!("o{i:04}"))).collect()).unwrap();
    let mut root = b.add_directory(vec![dir_entry("followed", &followed, 301), dir_entry("other", &other.hash, other.count)]).unwrap().hash;
    let mut roots = vec![Some(root.clone())];
    let mut others = Vec::new();
    for i in 0..30 {
        followed = b.apply_edits(Some(&followed), vec![DirEdit { name: format!("new{i:02}"), entry: Some(file(&format!("new{i:02}"))) }], false).unwrap().hash;
        followed = b.photo_index_edit(Some(&followed), &["photos".into()], vec![PhotoOp::Create(PhotoRecord { key: record_key(1000 + i, "new"), fields: BTreeMap::new() })]).unwrap().root.unwrap();
        other = b.apply_edits(Some(&other.hash), vec![DirEdit { name: format!("other{i:02}"), entry: Some(file(&format!("other{i:02}"))) }], false).unwrap();
        others.push(other.hash.clone());
        let edits = vec![
            DirEdit { name: "followed".into(), entry: Some(dir_entry("followed", &followed, 302 + i as u64)) },
            DirEdit { name: "other".into(), entry: Some(dir_entry("other", &other.hash, other.count)) },
        ];
        root = b.apply_edits(Some(&root), edits, false).unwrap().hash;
        roots.push(Some(root.clone()));
    }
    b.flush().unwrap();
    let server = Server::start(mem, "ok");
    let engine = Engine::new(vault(server.client()));
    let under = vec![vec!["followed".to_string()]];
    changes_between(&engine, None, roots[0].as_deref(), &under[0]).unwrap();
    let warm = server.count();
    let rounds = prefetch_steps(&engine, &roots, &under).unwrap();
    let ahead = server.count() - warm;
    assert!(ahead <= rounds && ahead < 30 / 2, "{ahead} requests in {rounds} levels for 30 commits");
    for pair in roots.windows(2) {
        let changes = changes_between(&engine, pair[0].as_deref(), pair[1].as_deref(), &under[0]).unwrap();
        assert!(changes.iter().any(|c| matches!(&c.new, Some(OwnedItem::Record { .. }))));
        assert!(changes.iter().any(|c| matches!(&c.new, Some(OwnedItem::Entry { entry, .. }) if entry.name.starts_with("new"))));
    }
    assert_eq!(server.count(), warm + ahead, "every step reads from what was read ahead");
    let requested: HashSet<String> = server.requests.lock().unwrap().iter().flat_map(|(_, h)| h.clone()).collect();
    assert!(others.iter().all(|h| !requested.contains(h)), "an unfollowed folder is not read");
}

#[test]
fn interrupted_metadata_batch_retains_verified_nodes_in_memory_and_on_disk() {
    use bunkerli_core::roots::nodes::{NodeTable, DEFAULT_BUDGET};
    use bunkerli_core::store::Store;
    let mem = MemoryBlobs::new();
    let b = Engine::new(vault(mem.clone())).batch();
    let root = b.add_directory((0..120).map(|i| file(&format!("f{i:04}"))).collect()).unwrap().hash;
    b.flush().unwrap();
    let server = Server::start(mem, "truncated_once");
    let dir = std::env::temp_dir().join(format!("bunkerli_partial_nodes_{}", bunkerli_core::vault::random_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = Arc::new(Store::open(&dir.join("core.sqlite3")).unwrap());
    let table = Arc::new(NodeTable::new(store.clone(), DEFAULT_BUDGET).unwrap());
    let v = vault(server.client());
    v.attach_nodes(table.clone());
    let engine = Engine::new(v.clone());
    assert!(matches!(engine.read_dir(&root), Err(Error::Format(_))));
    let verified = server.requests.lock().unwrap()[1].1[0].clone();
    assert!(table.get(&verified).unwrap().is_some());
    assert_eq!(engine.read_dir(&root).unwrap().len(), 120);
    assert!(!server.requests.lock().unwrap()[2..].iter().flat_map(|(_, h)| h).any(|h| h == &verified));
    let count = server.count();
    drop((engine, v));
    let v = vault(server.client());
    v.attach_nodes(table.clone());
    let engine = Engine::new(v);
    assert_eq!(engine.read_dir(&root).unwrap().len(), 120);
    assert_eq!(server.count(), count);
    drop((engine, table, store));
    std::fs::remove_dir_all(dir).unwrap();
}
