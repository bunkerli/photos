//! Load-time benchmarks against the real server with a generated account of many commits
//! (features.md "Load benchmarks"). The account is made once per machine and kept in
//! `core/target/bench/`; each run serves a copy of it, so runs never change it.

pub mod backend;
pub mod history;
pub mod proxy;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use bunkerli_app::session::VaultSession;
use serde_json::{Value, json};

pub use backend::{Server, bench_dir};
pub use proxy::{Proxy, Traffic};

/// Bumped whenever the generator's output changes, so an old fixture is not reused.
const FIXTURE_VERSION: u32 = 2;
pub const SEED: u64 = 0x5eed_2026;
pub const USERNAME: &str = "bench";
pub const PASSWORD: &str = "bench-password-2026";

/// How many commits the account has: `BUNKERLI_BENCH_COMMITS`, 10 000 unless set.
pub fn commits() -> usize {
    std::env::var("BUNKERLI_BENCH_COMMITS").ok().and_then(|v| v.parse().ok()).unwrap_or(10_000)
}

/// A delay added to each request: `BUNKERLI_BENCH_RTT_MS`, none unless set.
pub fn rtt() -> Duration {
    Duration::from_millis(std::env::var("BUNKERLI_BENCH_RTT_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(0))
}

pub struct Fixture {
    pub storage: PathBuf,
    pub info: Value,
}

impl Fixture {
    /// When the newest generated photo was taken: a writer adding to the account starts after it.
    pub fn clock_ms(&self) -> u64 {
        self.info["clock_ms"].as_u64().unwrap_or(0)
    }
}

/// The generated account's server storage, made on first use (minutes for 10 000 commits).
pub fn fixture() -> Fixture {
    let commits = commits();
    let dir = bench_dir().join(format!("fixture-v{FIXTURE_VERSION}-{commits}"));
    let info_path = dir.join("account.json");
    static GENERATING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let generating = GENERATING.lock().unwrap_or_else(|e| e.into_inner());
    if !info_path.exists() {
        generate(&dir, commits);
    }
    drop(generating);
    let info: Value = serde_json::from_slice(&std::fs::read(&info_path).unwrap()).unwrap();
    Fixture { storage: dir.join("storage"), info }
}

fn generate(dir: &Path, commits: usize) {
    let building = dir.with_extension("building");
    let _ = std::fs::remove_dir_all(&building);
    std::fs::create_dir_all(building.join("storage")).unwrap();
    let server = Server::start(&building.join("storage"));
    let proxy = Proxy::start(&server.url, Duration::ZERO);
    let session = VaultSession::register(&proxy.url, USERNAME, PASSWORD, None, &building.join("device")).expect("the account is made");
    let mut writer = history::Writer::new(&session, SEED, None).unwrap();
    let started = Instant::now();
    while writer.totals.commits < commits {
        writer.random_step().expect("a step commits");
        if writer.totals.commits % 500 == 0 {
            eprintln!("generated {} of {commits} commits ({:.0}s)", writer.totals.commits, started.elapsed().as_secs_f64());
        }
    }
    let t = writer.totals;
    let mut report = Report::new("generate");
    report.phase(&format!("{commits} commits"), started.elapsed(), Some(proxy.take()));
    report.finish();
    let info = json!({
        "commits": t.commits, "photos": t.photos, "files": t.files, "folders": t.folders,
        "clock_ms": writer.clock_ms(), "seed": SEED, "version": FIXTURE_VERSION,
        "generated_s": started.elapsed().as_secs_f64(),
    });
    drop(writer);
    drop(session);
    drop(server);
    std::fs::remove_dir_all(building.join("device")).ok();
    std::fs::write(building.join("account.json"), serde_json::to_vec_pretty(&info).unwrap()).unwrap();
    let _ = std::fs::remove_dir_all(dir);
    std::fs::rename(&building, dir).unwrap();
}

/// A copy of the fixture served by a fresh server, behind a counting proxy. Dropped, it stops the
/// server and deletes the copy.
pub struct Running {
    pub proxy: Proxy,
    pub server: Server,
    pub fixture: Fixture,
    pub scratch: tempfile::TempDir,
}

impl Running {
    pub fn start() -> Running {
        let fixture = fixture();
        let scratch = tempfile::tempdir_in(bench_dir()).unwrap();
        let storage = scratch.path().join("storage");
        let mut copy = std::process::Command::new("cp");
        if cfg!(target_os = "macos") {
            copy.arg("-c");
        }
        assert!(copy.arg("-R").arg(&fixture.storage).arg(&storage).status().unwrap().success(), "the fixture is copied");
        let server = Server::start(&storage);
        let proxy = Proxy::start(&server.url, rtt());
        Running { proxy, server, fixture, scratch }
    }

    pub fn url(&self) -> String {
        self.proxy.url.clone()
    }

    /// A folder for one device's data.
    pub fn device_dir(&self, name: &str) -> String {
        let dir = self.scratch.path().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        dir.to_string_lossy().into_owned()
    }
}

/// A fixed piece of work like the client's (hashing and SQLite writes), timed on this machine.
/// Times divided by it compare across machines far better than raw milliseconds.
pub fn calibration_ms() -> f64 {
    static CALIBRATION: OnceLock<f64> = OnceLock::new();
    *CALIBRATION.get_or_init(|| {
        use sha2::Digest;
        let data: Vec<u8> = (0..16 * 1024 * 1024u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
        let mut best = f64::MAX;
        for _ in 0..3 {
            let started = Instant::now();
            for chunk in data.chunks(64 * 1024) {
                std::hint::black_box(sha2::Sha256::digest(chunk));
            }
            let db = rusqlite::Connection::open_in_memory().unwrap();
            db.execute_batch("CREATE TABLE t (k TEXT PRIMARY KEY, v BLOB); BEGIN").unwrap();
            {
                let mut insert = db.prepare("INSERT INTO t VALUES (?1, ?2)").unwrap();
                for i in 0..50_000u32 {
                    insert.execute((format!("{:08x}", i.wrapping_mul(2_654_435_761)), &data[i as usize..i as usize + 64])).unwrap();
                }
            }
            db.execute_batch("COMMIT").unwrap();
            best = best.min(started.elapsed().as_secs_f64() * 1000.0);
        }
        best
    })
}

/// The calibration on the machine the numbers in features.md were measured on (an Apple silicon
/// Mac): a time × this ÷ [calibration_ms] is roughly what it would have taken there.
pub const REFERENCE_CALIBRATION_MS: f64 = 56.0;

pub fn normalized_ms(ms: f64) -> f64 {
    ms * REFERENCE_CALIBRATION_MS / calibration_ms()
}

/// One benchmark's numbers: timed phases and the traffic of each.
pub struct Report {
    name: String,
    phases: Vec<(String, f64, Option<Traffic>)>,
    notes: Vec<(String, Value)>,
}

impl Report {
    pub fn new(name: &str) -> Report {
        Report { name: name.into(), phases: Vec::new(), notes: Vec::new() }
    }

    pub fn phase(&mut self, name: &str, took: Duration, traffic: Option<Traffic>) {
        self.phases.push((name.into(), took.as_secs_f64() * 1000.0, traffic));
    }

    pub fn note(&mut self, name: &str, value: impl Into<Value>) {
        self.notes.push((name.into(), value.into()));
    }

    pub fn total_ms(&self) -> f64 {
        self.phases.iter().map(|p| p.1).sum()
    }

    /// Prints the table and writes `target/bench/<name>.json`, and a line in `history.jsonl`.
    pub fn finish(&self) {
        let calibration = calibration_ms();
        println!("\n== {} (calibration {calibration:.1} ms, reference {REFERENCE_CALIBRATION_MS} ms, rtt {} ms)", self.name, rtt().as_millis());
        println!("{:<34} {:>10} {:>10} {:>6} {:>12} {:>12} {:>10}", "phase", "ms", "norm ms", "reqs", "down B", "up B", "server ms");
        let mut phases = Vec::new();
        for (name, ms, traffic) in &self.phases {
            let t = traffic.clone().unwrap_or_default();
            println!("{name:<34} {ms:>10.1} {:>10.1} {:>6} {:>12} {:>12} {:>10.1}", normalized_ms(*ms), t.requests(), t.received(), t.sent(), t.server_ms());
            let routes: serde_json::Map<String, Value> = t
                .0
                .iter()
                .map(|(k, r)| (k.clone(), json!({"count": r.count, "down": r.received, "up": r.sent, "server_ms": r.server_us as f64 / 1000.0, "max_ms": r.max_us as f64 / 1000.0})))
                .collect();
            phases.push(json!({"phase": name, "ms": ms, "normalized_ms": normalized_ms(*ms), "requests": t.requests(), "down": t.received(), "up": t.sent(), "server_ms": t.server_ms(), "routes": routes}));
            for (route, r) in &t.0 {
                println!("    {route:<50} {:>5} × {:>8.2} ms avg {:>8.2} max {:>10} B", r.count, r.server_us as f64 / 1000.0 / r.count.max(1) as f64, r.max_us as f64 / 1000.0, r.received);
            }
        }
        for (name, value) in &self.notes {
            println!("{name:<34} {value}");
        }
        let notes: serde_json::Map<String, Value> = self.notes.iter().cloned().collect();
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let out = json!({"name": self.name, "at": stamp, "calibration_ms": calibration, "rtt_ms": rtt().as_millis() as u64, "commits": commits(), "total_ms": self.total_ms(), "normalized_total_ms": normalized_ms(self.total_ms()), "phases": phases, "notes": notes});
        std::fs::write(bench_dir().join(format!("{}.json", self.name)), serde_json::to_vec_pretty(&out).unwrap()).unwrap();
        use std::io::Write;
        let mut history = std::fs::OpenOptions::new().create(true).append(true).open(bench_dir().join("history.jsonl")).unwrap();
        writeln!(history, "{out}").unwrap();
    }
}

/// Times `f`, and takes the proxy's traffic during it.
pub fn timed<T>(proxy: &Proxy, f: impl FnOnce() -> T) -> (T, Duration, Traffic) {
    proxy.take();
    let started = Instant::now();
    let value = f();
    let took = started.elapsed();
    (value, took, proxy.take())
}

/// Waits (polling every millisecond) until `done`, at most `limit`.
pub fn until(limit: Duration, what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + limit;
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}
