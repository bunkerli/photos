//! The real `bunkerli-server`, built once in release and run on a storage folder of the caller's.

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().expect("the repository is there")
}

pub fn bench_dir() -> PathBuf {
    let dir = repo_root().join("core/target/bench");
    std::fs::create_dir_all(&dir).expect("the bench folder is made");
    dir
}

fn server_binary() -> &'static PathBuf {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let crate_dir = repo_root().join("backend/bunkerli-server");
        let status = Command::new("cargo").args(["build", "-q", "--release"]).current_dir(&crate_dir).stdout(Stdio::null()).status().expect("cargo runs");
        assert!(status.success(), "the server builds");
        crate_dir.join("target/release/bunkerli-server")
    })
}

pub struct Server {
    child: Child,
    pub url: String,
    pub log: PathBuf,
}

impl Server {
    /// Starts the server on `storage` (blobs, commit logs and accounts all in it) and waits until
    /// it answers.
    pub fn start(storage: &Path) -> Server {
        let binary = server_binary();
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let url = format!("http://127.0.0.1:{port}");
        let log = storage.with_extension("server.log");
        let child = Command::new(binary)
            .env("ASPNETCORE_URLS", &url)
            .env("Storage__Root", storage)
            .env("Storage__BlobRoot", storage)
            .env("ASPNETCORE_ENVIRONMENT", "Development")
            .env("RateLimits__Enabled", "false")
            .env("Accounts__AcceptAnyInviteCode", "true")
            .env("RUST_LOG", "warn")
            .stdout(std::fs::File::create(&log).unwrap())
            .stderr(Stdio::null())
            .spawn()
            .expect("bunkerli-server starts");
        let server = Server { child, url, log };
        let deadline = Instant::now() + Duration::from_secs(60);
        let health = format!("{}/healthz", server.url);
        loop {
            if probe::get_ok(&health) {
                return server;
            }
            assert!(Instant::now() < deadline, "the server did not start; see {}", server.log.display());
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

mod probe {
    /// A plain GET over a bare socket, so waiting for the server needs no runtime.
    pub fn get_ok(url: &str) -> bool {
        use std::io::{Read, Write};
        let rest = url.trim_start_matches("http://");
        let (host, path) = rest.split_once('/').map(|(h, p)| (h, format!("/{p}"))).unwrap_or((rest, "/".into()));
        let Ok(mut stream) = std::net::TcpStream::connect(host) else { return false };
        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
        if stream.write_all(format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").as_bytes()).is_err() {
            return false;
        }
        let mut head = [0u8; 12];
        stream.read_exact(&mut head).is_ok() && &head[9..12] == b"200"
    }
}
