use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use bunkerli_core::blobs::{Blobs, MemoryBlobs};
use bunkerli_core::mirror::lease::{Acquired, Clock, Coordinator, Grant, ManualClock, Renewal};
use bunkerli_core::mirror::packs::{MirrorReader, PACK_BELOW, decode_index, decode_open_index, scan_pack, verify_pack};
use bunkerli_core::mirror::retry::Retry;
use bunkerli_core::mirror::run::{CommitPage, Outcome, Params, Source, read_account_docs, read_frontier, run};
use bunkerli_core::mirror::target::{MemoryTarget, MirrorTarget};
use bunkerli_core::mirror::{Layout, S3Config, open_config, seal_config};
use bunkerli_core::tree::dir_tree::{DirEdit, IndexRecord};
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_core::vault::{Engine, Op, PathEntry, Vault};
use bunkerli_core::{Error, Result};

const KEY: [u8; 32] = [9; 32];
const VAULT: &str = "vault-1";
const TTL: Duration = Duration::from_secs(300);

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u8 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as u8
    }
}

fn data(len: usize, seed: u64) -> Vec<u8> {
    let mut r = Lcg(seed);
    (0..len).map(|_| r.next()).collect()
}

struct FakeSource {
    commits: Mutex<Vec<Value>>,
    indexes: Mutex<BTreeMap<String, String>>,
}

impl Source for FakeSource {
    fn commits_after(&self, n: u64, limit: usize) -> Result<CommitPage> {
        let all = self.commits.lock().unwrap();
        let rest = all.iter().filter(|c| c["n"].as_u64().unwrap() > n).take(limit).cloned().collect();
        Ok(CommitPage { commits: rest, total: all.len() as u64 })
    }

    fn index_root(&self, name: &str) -> Result<Option<String>> {
        Ok(self.indexes.lock().unwrap().get(name).cloned())
    }
}

/// The server's lease rules on a clock the test moves.
struct Server {
    clock: Arc<ManualClock>,
    state: Mutex<Option<(String, u64, Duration)>>,
    acquires: AtomicUsize,
    released: AtomicUsize,
}

impl Server {
    fn new(clock: &Arc<ManualClock>) -> Arc<Server> {
        Arc::new(Server { clock: clock.clone(), state: Mutex::new(None), acquires: AtomicUsize::new(0), released: AtomicUsize::new(0) })
    }

    fn expires_at(&self) -> Option<Duration> {
        self.state.lock().unwrap().as_ref().map(|s| s.2)
    }

    /// Another device takes the lease, as it would once ours had run out.
    fn steal(&self, holder: &str) {
        let mut state = self.state.lock().unwrap();
        let epoch = state.as_ref().map_or(1, |s| s.1 + 1);
        *state = Some((holder.to_string(), epoch, self.clock.now() + TTL));
    }
}

impl Coordinator for Server {
    fn acquire(&self, holder: &str) -> Result<Acquired> {
        self.acquires.fetch_add(1, Ordering::Relaxed);
        let now = self.clock.now();
        let mut state = self.state.lock().unwrap();
        let epoch = match state.as_ref() {
            Some((h, _, until)) if *until > now && h != holder => return Ok(Acquired::Held { retry_after: *until - now }),
            Some((h, e, until)) if h == holder && *until > now => *e,
            Some((_, e, _)) => e + 1,
            None => 1,
        };
        *state = Some((holder.to_string(), epoch, now + TTL));
        Ok(Acquired::Granted(Grant { epoch, ttl: TTL }))
    }

    fn renew(&self, holder: &str, epoch: u64) -> Result<Renewal> {
        let mut state = self.state.lock().unwrap();
        match state.as_mut() {
            Some((h, e, until)) if h == holder && *e == epoch => {
                *until = self.clock.now() + TTL;
                Ok(Renewal::Renewed(Grant { epoch, ttl: TTL }))
            }
            _ => Ok(Renewal::Lost),
        }
    }

    fn release(&self, holder: &str, epoch: u64) -> Result<()> {
        self.released.fetch_add(1, Ordering::Relaxed);
        let mut state = self.state.lock().unwrap();
        if let Some((h, e, until)) = state.as_mut() {
            if h == holder && *e == epoch {
                *until = self.clock.now();
            }
        }
        Ok(())
    }
}

/// Two devices that both think they hold the lease: split brain.
struct Anyone(AtomicUsize);

impl Coordinator for Anyone {
    fn acquire(&self, _holder: &str) -> Result<Acquired> {
        Ok(Acquired::Granted(Grant { epoch: self.0.fetch_add(1, Ordering::Relaxed) as u64 + 1, ttl: TTL }))
    }

    fn renew(&self, _holder: &str, epoch: u64) -> Result<Renewal> {
        Ok(Renewal::Renewed(Grant { epoch, ttl: TTL }))
    }

    fn release(&self, _holder: &str, _epoch: u64) -> Result<()> {
        Ok(())
    }
}

/// Wraps a target to check the rule the lease exists for: no write starts unless the lease, as
/// the server counts it, outlasts the write's timeout. Moves the test clock on each write, to
/// stand for a slow link.
struct Checked {
    inner: Arc<MemoryTarget>,
    server: Arc<Server>,
    clock: Arc<ManualClock>,
    per_put: Duration,
    violations: AtomicUsize,
}

impl MirrorTarget for Checked {
    fn exists(&self, key: &str, timeout: Duration) -> Result<bool> {
        self.inner.exists(key, timeout)
    }

    fn get(&self, key: &str, timeout: Duration) -> Result<Option<Vec<u8>>> {
        self.inner.get(key, timeout)
    }

    fn put(&self, key: &str, bytes: &[u8], timeout: Duration) -> Result<()> {
        if self.server.expires_at().is_some_and(|until| self.clock.now() + timeout > until) {
            self.violations.fetch_add(1, Ordering::Relaxed);
        }
        self.inner.put(key, bytes, timeout)?;
        self.clock.advance(self.per_put);
        Ok(())
    }

    fn list(&self, prefix: &str, timeout: Duration) -> Result<Vec<String>> {
        self.inner.list(prefix, timeout)
    }
}

/// Reads blobs back out of the mirror, as a restore would: packed or loose, checked against
/// their hashes.
struct MirrorBlobs {
    reader: MirrorReader,
}

impl MirrorBlobs {
    fn new(target: Arc<dyn MirrorTarget>, layout: Layout) -> MirrorBlobs {
        MirrorBlobs { reader: MirrorReader::open(target, layout).unwrap() }
    }
}

impl Blobs for MirrorBlobs {
    fn get(&self, hash: &str) -> Result<Vec<u8>> {
        self.reader.read(hash)
    }

    fn put(&self, _hash: &str, _bytes: &[u8]) -> Result<()> {
        Err(Error::Io("a mirror is read-only here".into()))
    }

    fn existing(&self, hashes: &[String]) -> Result<HashSet<String>> {
        Ok(hashes.iter().filter(|h| self.reader.contains(h).unwrap_or(false)).cloned().collect())
    }
}

struct Snapshot {
    root: String,
    files: BTreeMap<String, Vec<u8>>,
}

struct Fixture {
    vault: Arc<Vault>,
    dir: PathBuf,
    source: Arc<FakeSource>,
    files: BTreeMap<String, Vec<u8>>,
    snapshots: Vec<Snapshot>,
    prev: Option<String>,
    restores: AtomicUsize,
    mem: Arc<MemoryBlobs>,
}

fn temp_dir(name: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!("bunkerli_mirror_{name}_{}_{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&d).unwrap();
    d
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let mem = MemoryBlobs::new();
        let counter = AtomicUsize::new(0);
        let vault = Vault::with_options(KEY, mem.clone(), 4, Box::new(move || format!("id-{}", counter.fetch_add(1, Ordering::Relaxed))));
        Fixture {
            vault,
            dir: temp_dir(name),
            source: Arc::new(FakeSource { commits: Mutex::new(Vec::new()), indexes: Mutex::new(BTreeMap::new()) }),
            files: BTreeMap::new(),
            snapshots: Vec::new(),
            prev: None,
            restores: AtomicUsize::new(0),
            mem,
        }
    }

    /// One commit: `changes` are `(path, content)`, folders made as needed.
    fn commit(&mut self, changes: &[(&str, Vec<u8>)]) {
        let batch = Engine::new(self.vault.clone()).batch();
        let mut entries = Vec::new();
        for (path, bytes) in changes {
            let src = self.dir.join(format!("src-{}", self.snapshots.len() * 1000 + entries.len()));
            std::fs::write(&src, bytes).unwrap();
            let added = batch.add_file(&src, &Op::default()).unwrap();
            let parts: Vec<String> = path.split('/').map(String::from).collect();
            let name = parts.last().unwrap().clone();
            entries.push(PathEntry {
                path: parts,
                entry: TreeEntry {
                    name,
                    hash: added.hash,
                    kind: EntryKind::File,
                    size: Some(added.size),
                    count: None,
                    id: None,
                    modified: None,
                    created: None,
                    conflicts: Vec::new(),
                    extra: Default::default(),
                },
            });
            self.files.insert(path.to_string(), bytes.clone());
        }
        let root = batch.set_entries(self.prev.as_deref(), entries, true).unwrap();
        batch.flush().unwrap();
        let n = self.snapshots.len() as u64 + 1;
        self.source.commits.lock().unwrap().push(json!({ "n": n, "root_hash": root, "parents": [], "seq": n }));
        self.snapshots.push(Snapshot { root: root.clone(), files: self.files.clone() });
        self.prev = Some(root);
    }

    fn index(&self, name: &str, records: usize) -> String {
        let batch = Engine::new(self.vault.clone()).batch();
        let edits = (0..records)
            .map(|i| DirEdit { name: format!("k{i:05}"), entry: Some(IndexRecord { k: format!("k{i:05}"), v: json!({ "i": i, "of": name }) }) })
            .collect();
        let root = batch.index_apply(None, edits).unwrap().hash;
        batch.flush().unwrap();
        self.source.indexes.lock().unwrap().insert(name.to_string(), root.clone());
        root
    }

    fn layout(&self) -> Layout {
        Layout::new("", VAULT)
    }

    /// What the server holds, sorted; for damaging one of them.
    fn mem_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.mem.keys().into_iter().collect();
        keys.sort();
        keys
    }

    fn mem_replace(&self, hash: &str, bytes: Vec<u8>) {
        self.mem.put(hash, &bytes).unwrap();
    }

    /// Reads every file of every mirrored commit back out of `target` and compares it with what
    /// was committed. A commit whose root is not on the mirror is skipped: the invariant is
    /// that a root that is there is complete. Returns how many commits were checked.
    fn restored_from(&self, target: &Arc<dyn MirrorTarget>) -> usize {
        let reader = MirrorReader::open(target.clone(), self.layout()).unwrap();
        let engine = Engine::new(Vault::new(KEY, Arc::new(MirrorBlobs::new(target.clone(), self.layout()))));
        let out = self.dir.join(format!("restored-{}", self.restores.fetch_add(1, Ordering::Relaxed)));
        let mut checked = 0;
        for snapshot in &self.snapshots {
            if !reader.contains(&snapshot.root).unwrap() {
                continue;
            }
            for (path, bytes) in &snapshot.files {
                let parts: Vec<String> = path.split('/').map(String::from).collect();
                let entry = engine.lookup_path(&snapshot.root, &parts).unwrap().unwrap_or_else(|| panic!("{path} is in a mirrored commit but not in its tree"));
                let file = out.join(format!("{checked}-{}", path.replace('/', "_")));
                engine.read_file_to(&entry.hash, &file, &Op::default()).unwrap_or_else(|e| panic!("{path} cannot be read from the mirror: {e}"));
                assert_eq!(&std::fs::read(&file).unwrap(), bytes, "{path}");
            }
            checked += 1;
        }
        checked
    }

    fn run(&self, target: &Arc<MemoryTarget>, coordinator: Arc<dyn Coordinator>, params: &Params) -> Result<Outcome> {
        run(&*self.source, coordinator, target.clone(), &self.layout(), self.vault.clone(), Arc::new(Op::default()), params)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn params(clock: &Arc<ManualClock>, holder: &str) -> Params {
    Params { clock: clock.clone(), retry: Retry::none(), ..Params::new(holder) }
}

const QUICK_RETRY: Retry = Retry { attempts: 4, base: Duration::from_millis(1), max: Duration::from_millis(2) };

fn populated(name: &str) -> Fixture {
    let mut f = Fixture::new(name);
    let big = data(9 * 1_048_576 + 5, 1);
    f.commit(&[
        ("a.txt", b"first".to_vec()),
        ("docs/empty", Vec::new()),
        ("docs/big.bin", big.clone()),
        ("docs/deep/er/x.txt", data(3000, 2)),
    ]);
    let many: Vec<(String, Vec<u8>)> = (0..30).map(|i| (format!("many/f{i:02}.txt"), data(200 + i, 100 + i as u64))).collect();
    let many_ref: Vec<(&str, Vec<u8>)> = many.iter().map(|(p, b)| (p.as_str(), b.clone())).collect();
    f.commit(&many_ref);
    f.commit(&[("a.txt", b"second".to_vec()), ("docs/copy-of-big.bin", big)]);
    f
}

#[test]
fn an_empty_mirror_is_filled_and_every_commit_reads_back_from_it() {
    let f = populated("fill");
    let clock = ManualClock::new();
    let target = MemoryTarget::new();

    let outcome = f.run(&target, Server::new(&clock), &params(&clock, "phone")).unwrap();

    let Outcome::Copied(summary) = outcome else { panic!("expected a copy, got {outcome:?}") };
    assert_eq!(summary.head, 3);
    assert_eq!(summary.commits, 3);
    assert!(summary.blobs > 30, "{summary:?}");
    let as_target: Arc<dyn MirrorTarget> = target.clone();
    assert_eq!(f.restored_from(&as_target), 3);
    let head = read_frontier(&*target, &f.layout()).unwrap().unwrap();
    assert_eq!((head.n, head.root.as_str()), (3, f.snapshots[2].root.as_str()));
    assert_eq!(target.keys_with("/ctl/log/").len(), 1);
    for key in target.keys_with("/blobs/") {
        let bytes = target.read(&key).unwrap();
        assert!(key.ends_with(&bunkerli_core::crypto::hash_hex(&bytes)), "{key} does not hold the bytes it is named for");
    }
}

#[test]
fn a_dropped_connection_now_and_then_does_not_end_the_run() {
    let f = populated("blips");
    let clock = ManualClock::new();
    let target = MemoryTarget::new();
    target.fail_puts_when(|_, so_far| so_far % 4 == 1);
    let params = Params { retry: QUICK_RETRY, ..params(&clock, "phone") };

    let outcome = f.run(&target, Server::new(&clock), &params).unwrap();

    let Outcome::Copied(summary) = outcome else { panic!("{outcome:?}") };
    assert_eq!(summary.head, 3);
    let as_target: Arc<dyn MirrorTarget> = target.clone();
    assert_eq!(f.restored_from(&as_target), 3, "every commit reads back although writes were dropped along the way");
}

#[test]
fn a_store_that_keeps_dropping_writes_ends_the_run_after_the_attempts() {
    let f = populated("dead-store");
    let clock = ManualClock::new();
    let target = MemoryTarget::new();
    target.fail_puts_when(|_, _| true);
    let params = Params { retry: QUICK_RETRY, ..params(&clock, "phone") };

    let result = f.run(&target, Server::new(&clock), &params);

    assert!(matches!(result, Err(Error::Network(_))), "{result:?}");
    assert!(target.puts.load(Ordering::Relaxed) >= 4, "the first write was tried more than once");
}

#[test]
fn a_mirror_that_is_complete_asks_for_no_lease_and_writes_nothing() {
    let f = populated("uptodate");
    let clock = ManualClock::new();
    let server = Server::new(&clock);
    let target = MemoryTarget::new();
    f.run(&target, server.clone(), &params(&clock, "phone")).unwrap();
    let (puts, acquires) = (target.puts.load(Ordering::Relaxed), server.acquires.load(Ordering::Relaxed));

    let again = f.run(&target, server.clone(), &params(&clock, "phone")).unwrap();

    assert_eq!(again, Outcome::UpToDate);
    assert_eq!(target.puts.load(Ordering::Relaxed), puts);
    assert_eq!(server.acquires.load(Ordering::Relaxed), acquires);
}

#[test]
fn a_new_commit_copies_only_what_it_added() {
    let mut f = populated("incremental");
    let clock = ManualClock::new();
    let server = Server::new(&clock);
    let target = MemoryTarget::new();
    f.run(&target, server.clone(), &params(&clock, "phone")).unwrap();
    let before = target.keys().len();
    f.commit(&[("docs/new.txt", b"hello".to_vec())]);

    let outcome = f.run(&target, server.clone(), &params(&clock, "phone")).unwrap();

    let Outcome::Copied(summary) = outcome else { panic!("{outcome:?}") };
    assert_eq!((summary.commits, summary.head), (1, 4));
    assert!(summary.blobs <= 12, "one small file wrote {} blobs", summary.blobs);
    assert!(summary.found >= 1, "the unchanged parts were found on the mirror, not rewritten");
    assert!(target.keys().len() > before);
    let as_target: Arc<dyn MirrorTarget> = target.clone();
    assert_eq!(f.restored_from(&as_target), 4);
}

#[test]
fn a_file_removed_by_a_later_commit_is_still_mirrored_with_the_commit_that_had_it() {
    let mut f = Fixture::new("transient");
    f.commit(&[("keep.txt", b"k".to_vec())]);
    f.commit(&[("gone.bin", data(1_500_000, 7))]);
    let batch = Engine::new(f.vault.clone()).batch();
    let removed = batch.remove_entries(Some(&f.snapshots[1].root), vec![vec!["gone.bin".to_string()]]).unwrap();
    batch.flush().unwrap();
    f.source.commits.lock().unwrap().push(json!({ "n": 3, "root_hash": removed }));
    let clock = ManualClock::new();
    let target = MemoryTarget::new();

    f.run(&target, Server::new(&clock), &params(&clock, "phone")).unwrap();

    let as_target: Arc<dyn MirrorTarget> = target.clone();
    assert_eq!(f.restored_from(&as_target), 2, "history keeps every version, so the commit that had the file must be complete");
}

#[test]
fn stopping_a_run_at_every_write_never_leaves_a_mirrored_root_incomplete_and_a_rerun_finishes() {
    let f = populated("interrupted");
    let clock = ManualClock::new();
    let total = {
        let target = MemoryTarget::new();
        f.run(&target, Server::new(&clock), &params(&clock, "phone")).unwrap();
        target.puts.load(Ordering::Relaxed) as u64
    };
    for stop_at in 0..total {
        let target = MemoryTarget::new();
        target.fail_puts_when(move |_, so_far| so_far >= stop_at);
        let server = Server::new(&clock);

        let failed = f.run(&target, server.clone(), &params(&clock, "phone"));

        assert!(failed.is_err(), "stop_at {stop_at} of {total}");
        let as_target: Arc<dyn MirrorTarget> = target.clone();
        f.restored_from(&as_target);

        target.stop_failing();
        clock.advance(TTL);
        f.run(&target, server, &params(&clock, "phone")).unwrap();
        assert_eq!(f.restored_from(&as_target), 3, "after a rerun, stop_at {stop_at}");
    }
}

#[test]
fn a_device_finding_the_lease_held_is_told_when_to_come_back_and_writes_nothing() {
    let f = populated("busy");
    let clock = ManualClock::new();
    let server = Server::new(&clock);
    server.steal("mac");
    let target = MemoryTarget::new();

    let outcome = f.run(&target, server.clone(), &params(&clock, "phone")).unwrap();

    assert_eq!(outcome, Outcome::Busy { retry_after: TTL });
    assert!(target.keys().is_empty());

    clock.advance(TTL + Duration::from_secs(1));
    assert!(matches!(f.run(&target, server, &params(&clock, "phone")).unwrap(), Outcome::Copied(_)));
}

/// Writes one at a time (the test clock stands for one link, and moves on each write), so
/// this is the only test that turns energy saving on, and it does both scenarios in turn.
#[test]
fn on_a_slow_link_the_lease_is_renewed_between_writes_and_when_it_is_taken_the_run_stops_within_it() {
    bunkerli_core::power::set_conserve(true);
    let f = populated("slow");

    // A long run: every write takes 40 s of a 300 s lease.
    let clock = ManualClock::new();
    let server = Server::new(&clock);
    let memory = MemoryTarget::new();
    let checked = Arc::new(Checked {
        inner: memory.clone(),
        server: server.clone(),
        clock: clock.clone(),
        per_put: Duration::from_secs(40),
        violations: AtomicUsize::new(0),
    });
    let small_packs = Params { pack_size: 4096, ..params(&clock, "phone") };
    let result = run(&*f.source, server.clone(), checked.clone(), &f.layout(), f.vault.clone(), Arc::new(Op::default()), &small_packs);
    assert!(matches!(result, Ok(Outcome::Copied(_))), "{result:?}");
    assert_eq!(checked.violations.load(Ordering::Relaxed), 0, "a write started with less lease left than it was allowed to take");
    assert_eq!(server.released.load(Ordering::Relaxed), 1);
    let full_run_writes = memory.puts.load(Ordering::Relaxed);
    let as_target: Arc<dyn MirrorTarget> = memory.clone();
    assert_eq!(f.restored_from(&as_target), 3);

    // The same run, with another device taking the lease at the fifth write.
    let clock = ManualClock::new();
    let server = Server::new(&clock);
    let memory = MemoryTarget::new();
    let checked = Arc::new(Checked {
        inner: memory.clone(),
        server: server.clone(),
        clock: clock.clone(),
        per_put: Duration::from_secs(100),
        violations: AtomicUsize::new(0),
    });
    let writes = Arc::new(AtomicUsize::new(0));
    {
        let (server, writes) = (server.clone(), writes.clone());
        memory.after_put(move |_| {
            if writes.fetch_add(1, Ordering::Relaxed) == 4 {
                server.steal("mac");
            }
        });
    }
    let small_packs = Params { pack_size: 4096, ..params(&clock, "phone") };
    let result = run(&*f.source, server.clone(), checked.clone(), &f.layout(), f.vault.clone(), Arc::new(Op::default()), &small_packs);
    bunkerli_core::power::set_conserve(false);

    assert!(matches!(result, Err(Error::Lease(_))), "{result:?}");
    assert_eq!(checked.violations.load(Ordering::Relaxed), 0);
    let after_taken = memory.puts.load(Ordering::Relaxed);
    assert!(after_taken < full_run_writes / 2, "{after_taken} writes of a run that takes {full_run_writes}: it did not stop when the lease was taken");
    let as_target: Arc<dyn MirrorTarget> = memory.clone();
    f.restored_from(&as_target);
}

#[test]
fn two_devices_that_both_believe_they_hold_the_lease_still_leave_a_complete_mirror_when_nothing_is_packed() {
    let f = Arc::new(populated("splitbrain"));
    let clock = ManualClock::new();
    let target = MemoryTarget::new();
    let coordinator: Arc<dyn Coordinator> = Arc::new(Anyone(AtomicUsize::new(0)));

    let devices: Vec<_> = ["phone", "mac"]
        .into_iter()
        .map(|holder| {
            let (f, target, coordinator, clock) = (f.clone(), target.clone(), coordinator.clone(), clock.clone());
            std::thread::spawn(move || f.run(&target, coordinator, &Params { pack_size: 0, ..params(&clock, holder) }))
        })
        .collect();
    for device in devices {
        assert!(matches!(device.join().unwrap().unwrap(), Outcome::Copied(_) | Outcome::UpToDate));
    }

    let as_target: Arc<dyn MirrorTarget> = target.clone();
    assert_eq!(f.restored_from(&as_target), 3);
    let head = read_frontier(&*target, &f.layout()).unwrap().unwrap();
    assert_eq!(head.n, 3);
    for key in target.keys_with("/blobs/") {
        let bytes = target.read(&key).unwrap();
        assert!(key.ends_with(&bunkerli_core::crypto::hash_hex(&bytes)));
    }
}

#[test]
fn index_trees_are_mirrored_with_their_nodes_and_a_moved_index_makes_the_mirror_behind_again() {
    let mut f = Fixture::new("index");
    f.commit(&[("a.txt", b"a".to_vec())]);
    let first = f.index("deleted.v1", 300);
    let clock = ManualClock::new();
    let server = Server::new(&clock);
    let target = MemoryTarget::new();
    let mut p = params(&clock, "phone");
    p.index_names = vec!["deleted.v1".into(), "absent.v1".into()];

    assert!(matches!(f.run(&target, server.clone(), &p).unwrap(), Outcome::Copied(_)));
    let head = read_frontier(&*target, &f.layout()).unwrap().unwrap();
    assert_eq!(head.indexes.get("deleted.v1"), Some(&first));
    assert!(!head.indexes.contains_key("absent.v1"));
    let as_target: Arc<dyn MirrorTarget> = target.clone();
    let mirrored = Engine::new(Vault::new(KEY, Arc::new(MirrorBlobs::new(as_target.clone(), f.layout()))));
    let records = mirrored.index_scan(&first, None, 1000).unwrap();
    assert_eq!(records.len(), 300);
    assert_eq!(records[299].k, "k00299");

    assert_eq!(f.run(&target, server.clone(), &p).unwrap(), Outcome::UpToDate);

    let second = f.index("deleted.v1", 301);
    assert!(matches!(f.run(&target, server, &p).unwrap(), Outcome::Copied(_)));
    let head = read_frontier(&*target, &f.layout()).unwrap().unwrap();
    assert_eq!((head.n, head.indexes.get("deleted.v1")), (1, Some(&second)));
    let mirrored = Engine::new(Vault::new(KEY, Arc::new(MirrorBlobs::new(as_target, f.layout()))));
    assert_eq!(mirrored.index_scan(&second, None, 1000).unwrap().len(), 301);
}

#[test]
fn the_account_document_is_stored_once_by_its_hash() {
    let mut f = Fixture::new("account");
    f.commit(&[("a.txt", b"a".to_vec())]);
    let clock = ManualClock::new();
    let target = MemoryTarget::new();
    let mut p = params(&clock, "phone");
    p.account_doc = Some(br#"{"kdf_salt_hex":"00"}"#.to_vec());

    f.run(&target, Server::new(&clock), &p).unwrap();
    f.commit(&[("b.txt", b"b".to_vec())]);
    f.run(&target, Server::new(&clock), &p).unwrap();

    assert_eq!(target.keys_with("/ctl/account/").len(), 1);

    let changed = br#"{"kdf_salt_hex":"01"}"#.to_vec();
    p.account_doc = Some(changed.clone());
    assert_eq!(f.run(&target, Server::new(&clock), &p).unwrap(), Outcome::UpToDate);
    assert_eq!(target.keys_with("/ctl/account/").len(), 2, "a changed document reaches a mirror that lacks nothing else");

    target.insert(&f.layout().account(&"0".repeat(64)), b"damaged");
    let docs = read_account_docs(&*target, &f.layout()).unwrap();
    assert_eq!(docs.len(), 2);
    assert!(docs.contains(&changed));
}

#[test]
fn checkpoints_write_a_head_and_a_log_segment_every_so_many_commits_and_the_newest_head_wins() {
    let mut f = Fixture::new("checkpoints");
    for i in 0..5 {
        f.commit(&[(&format!("f{i}.txt"), vec![i as u8; 10])]);
    }
    let clock = ManualClock::new();
    let target = MemoryTarget::new();
    let mut p = params(&clock, "phone");
    p.checkpoint_commits = 2;
    p.pack_size = 0;

    f.run(&target, Server::new(&clock), &p).unwrap();

    assert_eq!(target.keys_with("/ctl/head/").len(), 3);
    assert_eq!(target.keys_with("/ctl/log/").len(), 3);
    assert_eq!(read_frontier(&*target, &f.layout()).unwrap().unwrap().n, 5);
    let segments: Vec<Value> = target
        .keys_with("/ctl/log/")
        .iter()
        .flat_map(|k| serde_json::from_slice::<Vec<Value>>(&target.read(k).unwrap()).unwrap())
        .collect();
    assert_eq!(segments.iter().map(|c| c["n"].as_u64().unwrap()).collect::<Vec<_>>(), [1, 2, 3, 4, 5]);
}

#[test]
fn a_run_resumes_from_the_head_an_interrupted_run_left() {
    let mut f = Fixture::new("resume");
    for i in 0..6 {
        f.commit(&[(&format!("f{i}.txt"), data(500, i))]);
    }
    let clock = ManualClock::new();
    let server = Server::new(&clock);
    let target = MemoryTarget::new();
    let mut p = params(&clock, "phone");
    p.checkpoint_commits = 2;
    p.pack_size = 0;
    target.fail_puts_when(|key, _| key.contains("/ctl/log/") && key.contains("000000000005"));

    assert!(f.run(&target, server.clone(), &p).is_err());
    assert_eq!(read_frontier(&*target, &f.layout()).unwrap().unwrap().n, 4);

    target.stop_failing();
    clock.advance(TTL);
    let Outcome::Copied(summary) = f.run(&target, server, &p).unwrap() else { panic!() };
    assert_eq!((summary.commits, summary.head), (2, 6));
}

#[test]
fn the_sealed_config_opens_only_with_the_vault_key_and_the_mirror_id_hides_the_credentials() {
    let config = S3Config {
        endpoint: "https://s3.example.com/".into(),
        region: "eu".into(),
        bucket: "b".into(),
        prefix: "/bunkerli/".into(),
        access_key: "AK".into(),
        secret_key: "very-secret".into(),
    };
    let plain = serde_json::to_vec(&config).unwrap();

    let sealed = seal_config(&KEY, &plain);

    assert!(!String::from_utf8_lossy(&sealed).contains("very-secret"));
    assert_eq!(open_config(&KEY, &sealed).unwrap(), plain);
    assert!(matches!(open_config(&[1; 32], &sealed), Err(Error::Auth)));
    assert_ne!(seal_config(&KEY, &plain), sealed, "a fresh nonce each time");
    let same_store_other_keys = S3Config { access_key: "other".into(), secret_key: "x".into(), endpoint: "https://s3.example.com".into(), prefix: "bunkerli".into(), ..config.clone() };
    assert_eq!(config.mirror_id(), same_store_other_keys.mirror_id());
    assert_eq!(config.mirror_id().len(), 64);
}

#[test]
fn a_folder_is_counted_by_its_files_and_their_bytes_indexes_and_empty_folders_add_nothing() {
    let f = populated("stats");
    let engine = Engine::new(f.vault.clone());
    let head = &f.snapshots[2].root;
    let big = (9 * 1_048_576 + 5) as u64;

    let (files, bytes) = engine.subtree_stats(head, &Op::default()).unwrap();

    assert_eq!(files, 1 + 4 + 30, "a.txt, docs (empty, big, copy, deep/er/x) and the 30 in many");
    assert_eq!(bytes, 6 + 2 * big + 3000 + (0..30u64).map(|i| 200 + i).sum::<u64>());
    let first = engine.subtree_stats(&f.snapshots[0].root, &Op::default()).unwrap();
    assert_eq!(first, (4, 5 + big + 3000));
}

/// The sealed packs (name, bytes); the open pack is `<vault>/packs/open`.
fn all_packs(target: &Arc<MemoryTarget>) -> Vec<(String, Vec<u8>)> {
    target
        .keys_with("/packs/")
        .into_iter()
        .filter(|k| !k.ends_with("/packs/open"))
        .map(|k| (k.rsplit('/').next().unwrap().to_string(), target.read(&k).unwrap()))
        .collect()
}

#[test]
fn small_blobs_go_into_sealed_packs_and_an_open_pack_each_with_an_index_object_on_the_mirror() {
    let f = populated("packed");
    let clock = ManualClock::new();
    let target = MemoryTarget::new();
    let mut p = params(&clock, "phone");
    p.pack_size = 8 * 1024;

    f.run(&target, Server::new(&clock), &p).unwrap();

    let packs = all_packs(&target);
    assert!(packs.len() > 1, "a few tens of kilobytes make several sealed packs, not {}", packs.len());
    for (name, bytes) in &packs {
        assert_eq!(&bunkerli_core::crypto::hash_hex(bytes), name, "a sealed pack is named by the hash of its bytes");
        let records = scan_pack(bytes).unwrap();
        verify_pack(bytes, &records).unwrap();
        assert!(records.iter().all(|r| (r.len as usize) < PACK_BELOW));
        let index = decode_index(&target.read(&format!("{VAULT}/ctl/pack/{name}")).unwrap()).unwrap();
        assert_eq!(index, records, "the index on the mirror says what the pack holds");
    }
    assert_eq!(target.keys_with("/ctl/pack/").len(), packs.len());
    let open_pack = target.read(&format!("{VAULT}/packs/open")).unwrap();
    let open = decode_open_index(&target.read(&format!("{VAULT}/ctl/open")).unwrap()).unwrap();
    assert_eq!(open.len as usize, open_pack.len());
    verify_pack(&open_pack, &open.entries).unwrap();
    assert!((open.len as usize) < 8 * 1024 + PACK_BELOW, "what is left over waits in the open pack");
    for key in target.keys_with("/blobs/") {
        assert!(target.read(&key).unwrap().len() >= PACK_BELOW, "{key} is small enough to have been packed");
    }
    let as_target: Arc<dyn MirrorTarget> = target.clone();
    assert_eq!(f.restored_from(&as_target), 3);
}

#[test]
fn small_changes_run_after_run_grow_the_open_pack_instead_of_making_a_small_pack_each_time() {
    let mut f = Fixture::new("openpack");
    f.commit(&[("a.txt", b"one".to_vec())]);
    let clock = ManualClock::new();
    let server = Server::new(&clock);
    let target = MemoryTarget::new();
    let mut sizes = Vec::new();
    let mut previous: Option<Vec<u8>> = None;
    for i in 0..6u8 {
        if i > 0 {
            f.commit(&[(&format!("f{i}.txt"), vec![i; 300])]);
            clock.advance(TTL);
        }
        f.run(&target, server.clone(), &params(&clock, "phone")).unwrap();
        let open = target.read(&format!("{VAULT}/packs/open")).unwrap();
        if let Some(before) = &previous {
            assert!(open.starts_with(before), "run {i} only added to the end of the open pack");
        }
        sizes.push(open.len());
        previous = Some(open);
    }

    assert!(sizes.windows(2).all(|w| w[1] > w[0]), "it grew every run: {sizes:?}");
    assert!(all_packs(&target).is_empty(), "nothing was sealed, and no small pack was left behind");
    assert_eq!(target.keys_with("/packs/").len(), 1);
    let as_target: Arc<dyn MirrorTarget> = target.clone();
    assert_eq!(f.restored_from(&as_target), 6);
}

#[test]
fn a_blob_that_no_longer_matches_its_hash_is_never_written_to_the_mirror() {
    let mut f = Fixture::new("corrupt");
    f.commit(&[("a.txt", b"one".to_vec()), ("big.bin", data(2_500_000, 5))]);
    let clock = ManualClock::new();
    let target = MemoryTarget::new();
    let victim = f.mem_keys().into_iter().next().unwrap();
    f.mem_replace(&victim, b"not what was uploaded".to_vec());

    let result = f.run(&target, Server::new(&clock), &params(&clock, "phone"));

    assert!(matches!(result, Err(Error::Format(_))), "{result:?}");
    for key in target.keys_with("/blobs/").into_iter().chain(target.keys_with("/packs/")) {
        let bytes = target.read(&key).unwrap();
        if key.ends_with("/packs/open") {
            let open = decode_open_index(&target.read(&format!("{VAULT}/ctl/open")).unwrap()).unwrap();
            verify_pack(&bytes[..open.len as usize], &open.entries).unwrap();
        } else if key.contains("/blobs/") {
            assert!(key.ends_with(&bunkerli_core::crypto::hash_hex(&bytes)), "{key} holds other bytes than it is named for");
        }
    }
    assert!(target.keys_with("/ctl/head/").is_empty());
}

#[test]
fn the_pack_size_is_how_big_a_pack_gets_before_it_is_written() {
    let f = populated("packsize");
    let clock = ManualClock::new();
    let target = MemoryTarget::new();
    let mut p = params(&clock, "phone");
    p.pack_size = 4096;

    f.run(&target, Server::new(&clock), &p).unwrap();

    let packs = all_packs(&target);
    assert!(packs.len() > 3, "{} pack(s) of about 4 KB", packs.len());
    let last = packs.iter().map(|(_, b)| b.len()).max().unwrap();
    assert!(last < 4096 + PACK_BELOW, "a pack stops growing once it reaches the size");
    assert_eq!(target.keys_with("/ctl/pack/").len(), packs.len());
    let as_target: Arc<dyn MirrorTarget> = target.clone();
    assert_eq!(f.restored_from(&as_target), 3);
}

#[test]
fn packing_can_be_off_and_a_mirror_can_change_its_mind_without_writing_anything_twice() {
    let mut f = Fixture::new("mixed");
    f.commit(&[("a.txt", b"first".to_vec()), ("b/c.txt", data(5000, 3))]);
    let clock = ManualClock::new();
    let server = Server::new(&clock);
    let target = MemoryTarget::new();
    let mut loose = params(&clock, "phone");
    loose.pack_size = 0;
    f.run(&target, server.clone(), &loose).unwrap();
    assert!(target.keys_with("/packs/").is_empty() && target.keys_with("/ctl/pack/").is_empty());
    let loose_blobs = target.keys_with("/blobs/").len();

    f.commit(&[("d.txt", b"later".to_vec())]);
    f.run(&target, server, &params(&clock, "phone")).unwrap();

    assert_eq!(target.keys_with("/blobs/").len(), loose_blobs, "what was written loose is found, not written again in a pack");
    assert!(!target.keys_with("/packs/").is_empty(), "the new small blobs were packed");
    let as_target: Arc<dyn MirrorTarget> = target.clone();
    assert_eq!(f.restored_from(&as_target), 2);
}

#[test]
fn what_a_device_remembers_of_the_packs_is_only_a_shortcut() {
    let mut f = populated("cache");
    let clock = ManualClock::new();
    let server = Server::new(&clock);
    let target = MemoryTarget::new();
    let cache = f.dir.join("packs.cache");
    let mut p = params(&clock, "phone");
    p.pack_cache = Some(cache.clone());
    f.run(&target, server.clone(), &p).unwrap();
    assert!(cache.exists(), "the run remembered the mirror's packs");
    let open_before = target.read(&format!("{VAULT}/packs/open")).unwrap().len();

    // Lost, and the mirror answers for itself: nothing is written twice.
    std::fs::remove_file(&cache).unwrap();
    f.commit(&[("new.txt", b"new".to_vec())]);
    clock.advance(TTL);
    let Outcome::Copied(summary) = f.run(&target, server.clone(), &p).unwrap() else { panic!() };
    assert!(summary.blobs <= 12, "the mirror's own indexes said what it had: {} blobs written", summary.blobs);
    assert!(target.read(&format!("{VAULT}/packs/open")).unwrap().len() > open_before, "the open pack grew by what was new");
    assert!(all_packs(&target).is_empty());

    // A mirror that was emptied is not believed from memory.
    let empty = MemoryTarget::new();
    f.commit(&[("newer.txt", b"newer".to_vec())]);
    clock.advance(TTL);
    let server = Server::new(&clock);
    let Outcome::Copied(second) = f.run(&empty, server, &p).unwrap() else { panic!() };
    assert!(second.blobs > 30, "an emptied mirror is filled again, not skipped ({} blobs)", second.blobs);
    let as_target: Arc<dyn MirrorTarget> = empty.clone();
    assert_eq!(f.restored_from(&as_target), 5);
}

#[test]
fn a_pack_whose_index_never_arrived_is_not_trusted_and_its_blobs_are_written_again() {
    let mut f = populated("noindex");
    let clock = ManualClock::new();
    let server = Server::new(&clock);
    let target = MemoryTarget::new();
    f.run(&target, server.clone(), &params(&clock, "phone")).unwrap();
    for key in target.keys_with("/ctl/pack/").into_iter().chain(target.keys_with("/ctl/open")) {
        target.remove(&key);
    }
    f.commit(&[("x.txt", b"x".to_vec())]);
    clock.advance(TTL);

    let outcome = f.run(&target, server, &params(&clock, "phone")).unwrap();

    assert!(matches!(outcome, Outcome::Copied(_)));
    let as_target: Arc<dyn MirrorTarget> = target.clone();
    assert!(f.restored_from(&as_target) >= 1, "the newest commit reads back from what was written again");
    assert!(target.keys_with("/ctl/open").len() == 1, "a new open pack was indexed");
}

#[test]
fn a_pack_that_cannot_be_written_stops_the_run_and_no_head_claims_what_was_in_it() {
    let f = populated("packfails");
    let clock = ManualClock::new();
    let target = MemoryTarget::new();
    target.fail_puts_when(|key, _| key.contains("/packs/"));

    let result = f.run(&target, Server::new(&clock), &params(&clock, "phone"));

    assert!(result.is_err());
    assert!(target.keys_with("/ctl/head/").is_empty(), "no head: nothing the commits needed is complete");
    assert!(target.keys_with("/ctl/pack/").is_empty() && target.keys_with("/ctl/open").is_empty(), "an index is written only after its pack");
    let as_target: Arc<dyn MirrorTarget> = target.clone();
    f.restored_from(&as_target);
    target.stop_failing();
    clock.advance(TTL);
    assert!(matches!(f.run(&target, Server::new(&clock), &params(&clock, "phone")).unwrap(), Outcome::Copied(_)));
    assert_eq!(f.restored_from(&as_target), 3);
}

/// A store that says, for every write, whether it confirmed the bytes it took.
struct Confirming {
    inner: Arc<MemoryTarget>,
    confirms: bool,
}

impl MirrorTarget for Confirming {
    fn exists(&self, key: &str, timeout: Duration) -> Result<bool> {
        self.inner.exists(key, timeout)
    }

    fn get(&self, key: &str, timeout: Duration) -> Result<Option<Vec<u8>>> {
        self.inner.get(key, timeout)
    }

    fn put(&self, key: &str, bytes: &[u8], timeout: Duration) -> Result<()> {
        self.inner.put(key, bytes, timeout)
    }

    fn list(&self, prefix: &str, timeout: Duration) -> Result<Vec<String>> {
        self.inner.list(prefix, timeout)
    }

    fn write_checks(&self) -> (u64, u64) {
        let puts = self.inner.puts.load(Ordering::Relaxed);
        if self.confirms { (puts, 0) } else { (0, puts) }
    }
}

#[test]
fn a_run_says_how_many_writes_the_store_confirmed_and_how_many_it_could_not() {
    for confirms in [true, false] {
        let f = populated("confirm");
        let clock = ManualClock::new();
        let memory = MemoryTarget::new();
        let store = Arc::new(Confirming { inner: memory.clone(), confirms });

        let outcome = run(&*f.source, Server::new(&clock), store, &f.layout(), f.vault.clone(), Arc::new(Op::default()), &params(&clock, "phone")).unwrap();

        let Outcome::Copied(summary) = outcome else { panic!("{outcome:?}") };
        let puts = memory.puts.load(Ordering::Relaxed);
        assert!(puts > 5);
        assert_eq!((summary.verified, summary.unverified), if confirms { (puts, 0) } else { (0, puts) });
    }
}

/// Reads the files of `folder` in every commit back out of `target` as a restore of that scope
/// would, and returns how many commits were checked. Files of other folders are not read.
fn restored_folder(f: &Fixture, target: &Arc<dyn MirrorTarget>, layout: &Layout, folder: &str) -> usize {
    let engine = Engine::new(Vault::new(KEY, Arc::new(MirrorBlobs::new(target.clone(), layout.clone()))));
    let out = f.dir.join(format!("scoped-{folder}"));
    let mut checked = 0;
    for snapshot in &f.snapshots {
        for (path, bytes) in snapshot.files.iter().filter(|(p, _)| p.starts_with(&format!("{folder}/"))) {
            let parts: Vec<String> = path.split('/').map(String::from).collect();
            let entry = engine.lookup_path(&snapshot.root, &parts).unwrap().unwrap_or_else(|| panic!("{path} is not in the mirrored tree"));
            let file = out.join(format!("{checked}-{}", path.replace('/', "_")));
            engine.read_file_to(&entry.hash, &file, &Op::default()).unwrap_or_else(|e| panic!("{path} cannot be read from the mirror: {e}"));
            assert_eq!(&std::fs::read(&file).unwrap(), bytes, "{path}");
        }
        checked += 1;
    }
    checked
}

#[test]
fn each_folder_is_mirrored_on_its_own_and_the_other_is_not_touched() {
    let mut f = Fixture::new("scopes");
    f.commit(&[("Files/a.txt", data(5000, 1)), ("Files/deep/b.bin", data(2 * 1_048_576 + 7, 2)), ("Photos/p1.jpg", data(70_000, 3))]);
    f.commit(&[("Files/a.txt", data(5100, 4)), ("Photos/p2.jpg", data(90_000, 5)), ("Photos/album/p3.jpg", data(3000, 6))]);
    let clock = ManualClock::new();
    let target = MemoryTarget::new();
    let as_target: Arc<dyn MirrorTarget> = target.clone();
    let files = f.layout().scoped("Files").unwrap();
    let photos = f.layout().scoped("Photos").unwrap();
    let run_scope = |layout: &Layout, holder: &str| {
        run(&*f.source, Server::new(&clock), target.clone(), layout, f.vault.clone(), Arc::new(Op::default()), &params(&clock, holder))
    };

    let outcome = run_scope(&files, "mac").unwrap();

    let Outcome::Copied(summary) = outcome else { panic!("{outcome:?}") };
    assert_eq!(summary.head, 2);
    assert_eq!(restored_folder(&f, &as_target, &files, "Files"), 2);
    let photo_manifest = |path: &str| f.snapshots[1].files.get(path).map(|_| {
        let engine = Engine::new(f.vault.clone());
        engine.lookup_path(&f.snapshots[1].root, &path.split('/').map(String::from).collect::<Vec<_>>()).unwrap().unwrap().hash
    });
    let reader = MirrorReader::open(as_target.clone(), files.clone()).unwrap();
    assert!(!reader.contains(&photo_manifest("Photos/p2.jpg").unwrap()).unwrap(), "the Files scope copied a photo");
    assert!(read_frontier(&*target, &photos).unwrap().is_none(), "the Photos scope has no head yet");
    assert_eq!(read_frontier(&*target, &files).unwrap().unwrap().n, 2);

    // The root node is on the mirror now, but that does not make the photos there.
    let outcome = run_scope(&photos, "mac-photos").unwrap();

    let Outcome::Copied(summary) = outcome else { panic!("{outcome:?}") };
    assert_eq!(summary.head, 2);
    assert!(summary.blobs > 0);
    assert_eq!(restored_folder(&f, &as_target, &photos, "Photos"), 2);
    assert_eq!(restored_folder(&f, &as_target, &files, "Files"), 2, "Files still reads back after the Photos run");
    assert_eq!(read_frontier(&*target, &photos).unwrap().unwrap().n, 2);
    assert_eq!(read_frontier(&*target, &files).unwrap().unwrap().n, 2);
    assert!(target.keys_with("/ctl/s/Files/head/").len() > 0 && target.keys_with("/ctl/s/Photos/head/").len() > 0);
    assert!(target.keys_with("/ctl/head/").is_empty(), "nothing was written as a whole-vault head");

    // A commit that changes only Photos leaves Files nothing to copy but a new head.
    f.commit(&[("Photos/p4.jpg", data(4000, 7))]);
    let outcome = run(&*f.source, Server::new(&clock), target.clone(), &files, f.vault.clone(), Arc::new(Op::default()), &params(&clock, "mac")).unwrap();
    let Outcome::Copied(summary) = outcome else { panic!("{outcome:?}") };
    assert_eq!((summary.head, summary.blobs), (3, 1), "only the new root node");
}

#[test]
fn scopes_have_leases_of_their_own_and_open_packs_that_do_not_meet() {
    let config = S3Config {
        endpoint: "https://s3.example.com".into(),
        region: "eu".into(),
        bucket: "b".into(),
        prefix: "p".into(),
        access_key: "a".into(),
        secret_key: "s".into(),
    };
    assert_ne!(config.scoped_id(Some("Files")), config.scoped_id(Some("Photos")));
    assert_ne!(config.scoped_id(Some("Files")), config.mirror_id());
    assert_eq!(config.scoped_id(None), config.mirror_id());
    let (files, photos) = (Layout::new("", VAULT).scoped("Files").unwrap(), Layout::new("", VAULT).scoped("Photos").unwrap());
    assert_ne!(files.open_pack(), photos.open_pack());
    assert_ne!(files.open_index(), photos.open_index());
    assert_ne!(files.heads_dir(), photos.heads_dir());
    assert_eq!(files.pack_index_dir(), photos.pack_index_dir(), "sealed packs are shared");
    assert!(Layout::new("", VAULT).scoped("../x").is_err());
    assert!(Layout::new("", VAULT).scoped("").is_err());
}

impl Fixture {
    /// Deletes `path` as of `snapshot` for good on the server, as the deletion that made the
    /// vault's epoch `epoch` when the log had `after_n` commits, and records it in `purged.v1`.
    fn purge(&self, snapshot: usize, path: &str, after_n: u64, epoch: u64) -> Vec<String> {
        let engine = Engine::new(self.vault.clone());
        let entry = engine.lookup_path(&self.snapshots[snapshot].root, &[path.to_string()]).unwrap().unwrap();
        let mut blobs = engine.read_manifest(&entry.hash).unwrap().chunks;
        blobs.push(entry.hash);
        let edits = blobs
            .iter()
            .map(|b| {
                let k = format!("x/{after_n:012}/{epoch:012}/{b}");
                DirEdit { name: k.clone(), entry: Some(IndexRecord { k, v: json!(1) }) }
            })
            .collect();
        let batch = engine.batch();
        let root = batch.index_apply(None, edits).unwrap().hash;
        batch.flush().unwrap();
        self.source.indexes.lock().unwrap().insert("purged.v1".into(), root);
        for b in &blobs {
            self.mem.remove(b);
        }
        blobs
    }
}

fn deleting(clock: &Arc<ManualClock>) -> Params {
    let mut p = params(clock, "phone");
    p.index_names = vec!["purged.v1".into()];
    p.deletions_index = Some("purged.v1".into());
    p
}

#[test]
fn a_mirror_behind_a_permanent_deletion_copies_the_older_commits_without_what_is_gone() {
    let mut f = Fixture::new("behind-purge");
    f.commit(&[("keep.txt", b"k".to_vec()), ("big.bin", data(1_500_000, 7))]);
    let batch = Engine::new(f.vault.clone()).batch();
    let removed = batch.remove_entries(Some(&f.snapshots[0].root), vec![vec!["big.bin".to_string()]]).unwrap();
    batch.flush().unwrap();
    f.source.commits.lock().unwrap().push(json!({ "n": 2, "root_hash": removed }));
    f.purge(0, "big.bin", 2, 1);
    let clock = ManualClock::new();
    let target = MemoryTarget::new();

    let outcome = f.run(&target, Server::new(&clock), &deleting(&clock)).unwrap();

    assert!(matches!(outcome, Outcome::Copied(_)), "{outcome:?}");
    let head = read_frontier(&*target, &f.layout()).unwrap().unwrap();
    assert_eq!((head.n, head.deletes), (2, 1));
    assert_eq!(f.run(&target, Server::new(&clock), &deleting(&clock)).unwrap(), Outcome::UpToDate);
}

#[test]
fn a_replayed_deletion_removes_the_loose_objects_and_a_store_that_refuses_keeps_them_and_goes_on() {
    for refuse in [false, true] {
        let mut f = Fixture::new("replay-purge");
        f.commit(&[("keep.txt", b"k".to_vec()), ("big.bin", data(1_500_000, 7))]);
        let clock = ManualClock::new();
        let server = Server::new(&clock);
        let target = MemoryTarget::new();
        target.refuse_deletes.store(refuse, Ordering::Relaxed);
        f.run(&target, server.clone(), &deleting(&clock)).unwrap();
        let blobs = f.purge(0, "big.bin", 1, 1);
        let loose: Vec<String> = blobs.iter().map(|b| f.layout().blob(b)).filter(|k| target.read(k).is_some()).collect();
        assert!(!loose.is_empty(), "the file's chunks are loose objects on the mirror");
        f.commit(&[("later.txt", b"l".to_vec())]);

        let outcome = f.run(&target, server.clone(), &deleting(&clock)).unwrap();

        let Outcome::Copied(summary) = outcome else { panic!("{outcome:?}") };
        let head = read_frontier(&*target, &f.layout()).unwrap().unwrap();
        assert_eq!((head.n, head.deletes), (2, 1));
        let left = loose.iter().filter(|k| target.read(k).is_some()).count();
        if refuse {
            assert_eq!((summary.deleted, left), (0, loose.len()), "a store that refuses keeps its copies");
        } else {
            assert_eq!((summary.deleted as usize, left), (loose.len(), 0));
        }
        assert_eq!(f.run(&target, server, &deleting(&clock)).unwrap(), Outcome::UpToDate, "the deletion is not tried again");
    }
}
