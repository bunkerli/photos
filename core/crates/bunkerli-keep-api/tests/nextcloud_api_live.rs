//! Importing from Nextcloud through the Files app's surface, against a throwaway local
//! `bunkerli-server` and a tiny fake Nextcloud in this process: signing in, browsing, ticking
//! folders off, the run, and disconnecting. Opt-in (it builds the server):
//! `cargo test -p bunkerli-keep-api --test nextcloud_api_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
#[allow(dead_code)]
mod backend;

use bunkerli_api::Wait;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bunkerli_api::{ApiError, SecretVault};
use bunkerli_keep_api::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Default)]
struct Keychain(Mutex<Option<String>>);

impl SecretVault for Keychain {
    fn read(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }
    fn write(&self, value: Option<String>) {
        *self.0.lock().unwrap() = value;
    }
}

const FILES: [(&str, &[u8]); 3] = [("notes.txt", b"hello"), ("Photos/a.txt", b"photo a"), ("Old/b.txt", b"old b")];

fn propfind(path: &str, depth: &str) -> Option<String> {
    let entry = |href: &str, prop: String| format!("<d:response><d:href>/remote.php/dav/files/me/{href}</d:href><d:propstat><d:prop>{prop}<d:getlastmodified>Tue, 15 Nov 1994 08:12:31 GMT</d:getlastmodified></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>");
    let folder = |name: &str, mount: &str| entry(&format!("{name}/"), format!("<d:resourcetype><d:collection/></d:resourcetype><oc:fileid>{name}</oc:fileid>{mount}"));
    let file = |i: usize, (name, bytes): (&str, &[u8])| entry(name, format!("<d:resourcetype/><d:getcontentlength>{}</d:getcontentlength><d:getetag>\"e{i}\"</d:getetag><oc:fileid>{i}</oc:fileid>", bytes.len()));
    let folders = ["Photos", "Old", "Shared"];
    let mut out = String::from(r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:" xmlns:oc="http://owncloud.org/ns" xmlns:nc="http://nextcloud.org/ns">"#);
    if path.is_empty() {
        out.push_str(&entry("", "<d:resourcetype><d:collection/></d:resourcetype>".into()));
    } else if folders.contains(&path) {
        out.push_str(&folder(path, ""));
    } else {
        let (i, f) = FILES.iter().enumerate().find(|(_, (name, _))| *name == path)?;
        out.push_str(&file(i, *f));
    }
    if depth == "1" {
        if path.is_empty() {
            out.push_str(&folder("Photos", ""));
            out.push_str(&folder("Old", ""));
            out.push_str(&folder("Shared", "<nc:mount-type>shared</nc:mount-type>"));
        }
        let prefix = if path.is_empty() { String::new() } else { format!("{path}/") };
        for (i, f) in FILES.iter().enumerate() {
            if f.0.strip_prefix(prefix.as_str()).is_some_and(|rest| !rest.contains('/')) {
                out.push_str(&file(i, *f));
            }
        }
    }
    Some(out + "</d:multistatus>")
}

async fn serve(waiting: Arc<AtomicBool>) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = base.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else { return };
            let (base, waiting) = (server.clone(), waiting.clone());
            tokio::spawn(async move {
                let mut buffer = Vec::new();
                let mut chunk = [0u8; 8192];
                let head_end = loop {
                    let n = stream.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buffer.extend_from_slice(&chunk[..n]);
                    if let Some(i) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
                        break i + 4;
                    }
                };
                let head = String::from_utf8_lossy(&buffer[..head_end]).to_lowercase();
                let length = head.lines().find_map(|l| l.strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0))).unwrap_or(0);
                while buffer.len() < head_end + length {
                    let n = stream.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buffer.extend_from_slice(&chunk[..n]);
                }
                let head = String::from_utf8_lossy(&buffer[..head_end]).to_string();
                let mut first = head.lines().next().unwrap_or("").split(' ');
                let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
                let depth = if head.to_lowercase().contains("depth: 1") { "1" } else { "0" };
                let json = |v: serde_json::Value| (200, String::new(), v.to_string().into_bytes());
                let path = target.strip_prefix("/remote.php/dav/files/me/").map(|p| p.trim_end_matches('/').to_string());
                let (status, extra, body): (u16, String, Vec<u8>) = match (method, target, path) {
                    ("POST", "/index.php/login/v2", _) => json(serde_json::json!({"login": format!("{base}/login/flow"), "poll": {"token": "tok", "endpoint": format!("{base}/login/v2/poll")}})),
                    ("POST", "/login/v2/poll", _) if waiting.load(Ordering::SeqCst) => (404, String::new(), Vec::new()),
                    ("POST", "/login/v2/poll", _) => json(serde_json::json!({"server": base, "loginName": "me", "appPassword": "APP"})),
                    ("GET", "/ocs/v2.php/cloud/user?format=json", _) => json(serde_json::json!({"ocs": {"data": {"id": "me"}}})),
                    ("DELETE", "/ocs/v2.php/core/apppassword", _) => json(serde_json::json!({})),
                    ("PROPFIND", _, Some(path)) => match propfind(&path, depth) {
                        Some(xml) => (207, String::new(), xml.into_bytes()),
                        None => (404, String::new(), Vec::new()),
                    },
                    ("GET", _, Some(path)) => match FILES.iter().enumerate().find(|(_, (name, _))| *name == path) {
                        Some((i, (_, bytes))) => (200, format!("ETag: \"e{i}\"\r\n"), bytes.to_vec()),
                        None => (404, String::new(), Vec::new()),
                    },
                    _ => (404, String::new(), Vec::new()),
                };
                let _ = stream.write_all(format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n", body.len()).as_bytes()).await;
                let _ = stream.write_all(&body).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    base
}

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(90);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
#[ignore]
fn signing_in_browsing_and_importing_from_nextcloud() {
    let backend = tokio::runtime::Runtime::new().unwrap().block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let app = KeepApp::register(backend.url.clone(), "nextcloud".into(), "a good password".into(), None, dir.path().join("a").to_string_lossy().into_owned()).wait().unwrap();
    let waiting = Arc::new(AtomicBool::new(false));
    let server = bunkerli_core::blobs::runtime().block_on(serve(waiting.clone()));

    assert!(!app.clone().nextcloud_connected().wait() && app.clone().nextcloud_account().wait().is_none());
    assert!(matches!(app.clone().nextcloud_start_login(server.clone()).wait(), Err(ApiError::Failed { .. })), "not set up before the keychain is handed over");
    assert!(app.nextcloud_destination().is_empty() && app.nextcloud_shared_skipped().is_empty() && app.nextcloud_excluded_count() == 0);

    app.set_secret_vault(Arc::new(Keychain::default()));
    assert!(app.core().clone().import_sources().wait().iter().any(|s| s.label == "Nextcloud"));
    assert!(matches!(app.clone().nextcloud_finish_login(WorkTicket::new()).wait(), Err(ApiError::Failed { .. })), "start signing in first");
    assert!(matches!(app.clone().nextcloud_begin(Vec::new(), Vec::new()).wait(), Err(ApiError::Failed { .. })), "connect first");

    waiting.store(true, Ordering::SeqCst);
    assert_eq!(app.clone().nextcloud_start_login(server.clone()).wait().unwrap(), format!("{server}/login/flow"));
    let ticket = WorkTicket::new();
    ticket.cancel();
    assert!(matches!(app.clone().nextcloud_finish_login(ticket).wait(), Err(ApiError::Cancelled)));
    waiting.store(false, Ordering::SeqCst);
    app.clone().nextcloud_start_login(server.clone()).wait().unwrap();
    assert_eq!(app.clone().nextcloud_finish_login(WorkTicket::new()).wait().unwrap(), "me");
    assert!(app.clone().nextcloud_connected().wait());
    assert_eq!(app.clone().nextcloud_account().wait().unwrap(), format!("me@{}", server.trim_start_matches("http://")));

    let root = app.clone().nextcloud_list(Vec::new()).wait().unwrap();
    let shown: Vec<(String, bool, bool)> = root.iter().map(|e| (e.name.clone(), e.is_dir, e.shared_with_me)).collect();
    assert_eq!(shown, [("Old".to_string(), true, false), ("Photos".into(), true, false), ("Shared".into(), true, true), ("notes.txt".into(), false, false)]);
    assert!(matches!(app.clone().nextcloud_list(vec!["Missing".into()]).wait(), Err(ApiError::Failed { .. })));

    app.clone().nextcloud_begin(Vec::new(), vec![vec!["Old".into(), "Deeper".into()], vec!["Old".into()]]).wait().unwrap();
    wait("the import ends", || app.core().clone().import_state("nextcloud".into()).wait().is_ok_and(|s| s.stage == "done"));
    let state = app.core().clone().import_state("nextcloud".into()).wait().unwrap();
    assert_eq!((state.imported, state.failed), (2, 0), "{state:?}");
    assert_eq!(app.nextcloud_destination(), ["Files", "Nextcloud"]);
    assert_eq!(app.nextcloud_shared_skipped(), ["Shared"]);
    assert_eq!(app.nextcloud_excluded_count(), 1, "a folder inside one left out is not counted again");

    app.clone().nextcloud_disconnect().wait().unwrap();
    assert!(!app.clone().nextcloud_connected().wait());
}
