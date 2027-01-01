//! Against a throwaway local `bunkerli-server` (opt-in, it builds the server):
//! `cargo test -p bunkerli-core --test live_server -- --ignored`.

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
#[allow(dead_code)]
mod backend;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bunkerli_core::blobs::{Blobs, HttpBlobs};
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_core::vault::{Engine, Op, Vault};

const KEY: [u8; 32] = [7; 32];

struct Live {
    _backend: backend::Backend,
    url: String,
    vault: String,
    token: String,
}

impl Live {
    fn start() -> Live {
        let runtime = bunkerli_core::blobs::runtime();
        let backend = runtime.block_on(backend::Backend::start());
        let (_, session) = runtime.block_on(backend.new_client(&KEY));
        Live { url: backend.url.clone(), vault: session.user.id, token: session.token, _backend: backend }
    }

    fn blobs(&self) -> Arc<HttpBlobs> {
        Arc::new(HttpBlobs::with_token(&self.url, &self.vault, Some(&self.token)))
    }
}

fn vault(blobs: Arc<HttpBlobs>) -> Arc<Vault> {
    let counter = AtomicUsize::new(0);
    Vault::with_options(KEY, blobs, 16, Box::new(move || format!("live-{}", counter.fetch_add(1, Ordering::Relaxed))))
}

fn file(name: &str) -> TreeEntry {
    TreeEntry { name: name.into(), hash: format!("h-{name}"), kind: EntryKind::File, size: Some(1), count: None, id: None, modified: None, created: None, conflicts: Vec::new(), extra: Default::default() }
}

#[test]
#[ignore]
fn trees_and_files_round_trip_through_a_live_server() {
    let live = Live::start();
    let blobs = live.blobs();
    println!("pack size: {:?}", blobs.pack_size());
    let salt = std::process::id();

    let entries: Vec<TreeEntry> = (0..5_000).map(|i| file(&format!("{salt}-file-{i:06}"))).collect();
    let b = Engine::new(vault(blobs.clone())).batch();
    let dir = b.add_directory(entries.clone()).unwrap();
    b.flush().unwrap();

    let scratch = std::env::temp_dir().join(format!("bunkerli-live-{salt}"));
    std::fs::create_dir_all(&scratch).unwrap();
    let big: Vec<u8> = (0..3 * 1024 * 1024u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8 ^ salt as u8).collect();
    let small = format!("small file {salt}").into_bytes();
    std::fs::write(scratch.join("big"), &big).unwrap();
    std::fs::write(scratch.join("small"), &small).unwrap();
    let b = Engine::new(vault(blobs.clone())).batch();
    let big_hash = b.add_file(&scratch.join("big"), &Op::default()).unwrap().hash;
    let small_hash = b.add_file(&scratch.join("small"), &Op::default()).unwrap().hash;
    b.flush().unwrap();

    let reader = Engine::new(vault(live.blobs()));
    assert_eq!(reader.dir_count(&dir.hash).unwrap(), 5_000);
    let listed = reader.read_dir(&dir.hash).unwrap();
    assert_eq!(listed.len(), 5_000);
    assert_eq!(listed[1234].name, entries[1234].name);
    for (hash, expected, name) in [(&big_hash, &big, "big.out"), (&small_hash, &small, "small.out")] {
        reader.read_file_to(hash, &scratch.join(name), &Op::default()).unwrap();
        assert_eq!(&std::fs::read(scratch.join(name)).unwrap(), expected);
    }

    let b = Engine::new(vault(live.blobs())).batch();
    let again = b.add_directory(entries).unwrap();
    let stats = b.flush().unwrap();
    assert_eq!(again.hash, dir.hash);
    assert_eq!(stats.uploaded, 0, "everything is already on the server");
    std::fs::remove_dir_all(&scratch).unwrap();
}
