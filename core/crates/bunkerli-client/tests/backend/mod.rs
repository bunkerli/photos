#![allow(dead_code)]

//! Runs a real `bunkerli-server` (the Rust backend, built in release once per test binary) as a
//! subprocess against an isolated temp storage root, so the client is tested against the actual
//! wire format instead of a fake.

use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use bunkerli_client::*;

pub struct Backend {
    child: Child,
    storage: tempfile::TempDir,
    pub url: String,
}

fn hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    bunkerli_crypto::rng::fill(&mut buf);
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

fn server_binary() -> &'static PathBuf {
    static BINARY: OnceLock<PathBuf> = OnceLock::new();
    BINARY.get_or_init(|| {
        let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../backend/bunkerli-server");
        let built = Command::new("cargo").args(["build", "-q", "--release"]).current_dir(&crate_dir).status().expect("cargo runs");
        assert!(built.success(), "bunkerli-server did not build");
        crate_dir.join("target/release/bunkerli-server")
    })
}

/// Takes every record of this project's crates and formats it, so the code that builds records
/// runs in these tests as it does in an app with logging on.
struct Everything;

impl log::Log for Everything {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.target().starts_with("bunkerli")
    }
    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            let _ = record.args().to_string();
        }
    }
    fn flush(&self) {}
}

pub fn log_everything() {
    static LOGGER: Everything = Everything;
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(log::LevelFilter::Trace);
    }
}

impl Backend {
    pub async fn start() -> Backend {
        log_everything();
        let storage = tempfile::tempdir().unwrap();
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let url = format!("http://127.0.0.1:{port}");
        let child = Command::new(server_binary())
            .env("ASPNETCORE_URLS", &url)
            .env("ASPNETCORE_ENVIRONMENT", "Development")
            .env("Storage__Root", storage.path())
            .env("Storage__BlobRoot", storage.path())
            .env("RateLimits__Enabled", "false")
            .env("Accounts__AcceptAnyInviteCode", "true")
            .env("Storage__AllowPermanentDelete", "true")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("bunkerli-server starts");
        let backend = Backend { child, storage, url };
        let anonymous = backend.client_anonymous();
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let ready = matches!(anonymous.account().await, Err(e) if e.status() == Some(401));
            if ready {
                return backend;
            }
            assert!(Instant::now() < deadline, "the backend did not become ready in time");
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    /// The server's whole storage root: its databases, logs and blob files.
    pub fn storage(&self) -> &std::path::Path {
        self.storage.path()
    }

    pub fn client_anonymous(&self) -> Client {
        Client::new(&self.url, Arc::new(ReqwestHttp::new().unwrap()))
    }

    /// A client signed in as a brand-new account; its vault is the account's id. The account's
    /// keys are random: the server only stores them.
    pub async fn new_client(&self, vault_key: &[u8; 32]) -> (Client, AccountSession) {
        let client = self.client_anonymous().with_chain(CommitChain::new(vault_key, Box::new(MemoryPinStore::default())));
        let session = client
            .register(&format!("user-{}", hex(6)), &hex(16), &hex(32), &hex(32), &hex(72), &hex(72), None)
            .await
            .unwrap();
        (client, session)
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
