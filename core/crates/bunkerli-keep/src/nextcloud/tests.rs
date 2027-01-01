//! The Nextcloud import against a fake WebDAV server in this process.

use std::collections::{BTreeMap, VecDeque};
use std::time::Instant;

use sha1::{Digest, Sha1};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::*;
use crate::nextcloud::client::{NextcloudLogin, decode_component};
use bunkerli_app::imports::secrets::MemorySecrets;
use bunkerli_app::imports::{ImportEnd, ImportStage};
use bunkerli_app::jobs::activity::ActivityRegistry;

const MODIFIED: &str = "Tue, 15 Nov 1994 08:12:31 GMT";
const MODIFIED_MS: i64 = 784_887_151_000;

#[derive(Clone)]
enum Fault {
    Status(u16),
    Stall,
    /// Closes the connection without answering.
    Hangup,
    /// Answers this status and body instead.
    Body(u16, String),
    /// Waits, then answers this status (0: the usual answer).
    Late(Duration, u16),
    /// Answers with these bytes in place of the file's, under its etag.
    Short(Vec<u8>),
    /// Sends the file in two halves a quarter of a second apart.
    Trickle,
}

enum Wire {
    Normal,
    Stall,
    Hangup,
    Late(Duration),
    Trickle,
}

static HOOKS: Mutex<Vec<(String, Arc<dyn Fn() + Send + Sync>)>> = Mutex::new(Vec::new());

/// Hears the import's log, so the log calls run, and calls a hook when a line mentions its text.
struct Logs;

impl log::Log for Logs {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.target().starts_with("bunkerli")
    }
    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = record.args().to_string();
        let hooks: Vec<_> = HOOKS.lock().unwrap().iter().filter(|(text, _)| line.contains(text.as_str())).map(|(_, hook)| hook.clone()).collect();
        for hook in hooks {
            hook();
        }
    }
    fn flush(&self) {}
}

fn logs() {
    static LOGS: Logs = Logs;
    if log::set_logger(&LOGS).is_ok() {
        log::set_max_level(log::LevelFilter::Trace);
    }
}

fn on_log(text: &str, hook: impl Fn() + Send + Sync + 'static) {
    logs();
    HOOKS.lock().unwrap().push((text.into(), Arc::new(hook)));
}

#[derive(Clone)]
struct Node {
    dir: bool,
    bytes: Vec<u8>,
    etag: String,
    id: String,
    checksum: Option<String>,
    mount: Option<&'static str>,
}

#[derive(Default)]
struct Fake {
    base: Mutex<String>,
    nodes: Mutex<BTreeMap<String, Node>>,
    faults: Mutex<HashMap<String, VecDeque<Fault>>>,
    log: Mutex<Vec<(String, String, String)>>,
    pending_polls: Mutex<usize>,
    poll_status: Mutex<Option<u16>>,
    revoked: Mutex<bool>,
    revoke_fails: Mutex<bool>,
}

fn sha1_hex(bytes: &[u8]) -> String {
    hex::encode(Sha1::digest(bytes))
}

fn md5_hex(bytes: &[u8]) -> String {
    let mut h = super::super::md5::Md5::new();
    h.update(bytes);
    hex::encode(h.finalize())
}

impl Fake {
    fn dir(&self, path: &str, mount: Option<&'static str>) {
        let id = format!("d{}", self.nodes.lock().unwrap().len());
        self.nodes.lock().unwrap().insert(path.into(), Node { dir: true, bytes: Vec::new(), etag: format!("{id}e"), id, checksum: None, mount });
    }

    fn file(&self, path: &str, id: &str, etag: &str, bytes: &[u8], checksum: Option<String>) {
        self.nodes.lock().unwrap().insert(path.into(), Node { dir: false, bytes: bytes.to_vec(), etag: etag.into(), id: id.into(), checksum, mount: None });
    }

    fn fault(&self, path: &str, faults: Vec<Fault>) {
        self.faults.lock().unwrap().insert(path.into(), faults.into());
    }

    fn requests(&self, method: &str, path: &str) -> usize {
        self.log.lock().unwrap().iter().filter(|(m, p, _)| m == method && p == path).count()
    }

    fn listed(&self, depth: &str) -> Vec<String> {
        self.log.lock().unwrap().iter().filter(|(m, _, d)| m == "PROPFIND" && d == depth).map(|(_, p, _)| p.clone()).collect()
    }

    fn propstat(&self, path: &str, node: &Node) -> String {
        let href = format!("/remote.php/dav/files/me/{}{}", path.split('/').map(super::super::client::encode_component).collect::<Vec<_>>().join("/"), if node.dir { "/" } else { "" });
        let size: usize = if node.dir { self.nodes.lock().unwrap().iter().filter(|(p, n)| p.starts_with(&format!("{path}/")) && !n.dir).map(|(_, n)| n.bytes.len()).sum() } else { node.bytes.len() };
        let kind = if node.dir { "<d:resourcetype><d:collection/></d:resourcetype>".to_string() } else { format!("<d:resourcetype/><d:getcontentlength>{size}</d:getcontentlength>") };
        let checksum = node.checksum.as_ref().map(|c| format!("<oc:checksums>{}</oc:checksums>", c.split(' ').map(|c| format!("<oc:checksum>{c}</oc:checksum>")).collect::<String>())).unwrap_or_default();
        let mount = node.mount.map(|m| format!("<nc:mount-type>{m}</nc:mount-type>")).unwrap_or_default();
        format!(
            "<d:response><d:href>{href}</d:href><d:propstat><d:prop>{kind}<d:getetag>&quot;{}&quot;</d:getetag><oc:fileid>{}</oc:fileid><oc:size>{size}</oc:size>{checksum}<d:getlastmodified>{MODIFIED}</d:getlastmodified><nc:creation_time>0</nc:creation_time>{mount}</d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>",
            node.etag, node.id
        )
    }

    fn propfind(&self, path: &str, depth: &str) -> Option<String> {
        let nodes = self.nodes.lock().unwrap().clone();
        let mut out = String::from(r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:" xmlns:oc="http://owncloud.org/ns" xmlns:nc="http://nextcloud.org/ns">"#);
        if path.is_empty() {
            out.push_str(&self.propstat("", &Node { dir: true, bytes: Vec::new(), etag: "root".into(), id: "0".into(), checksum: None, mount: None }).replace("/me//", "/me/"));
        } else {
            out.push_str(&self.propstat(path, nodes.get(path)?));
        }
        if depth == "1" {
            let prefix = if path.is_empty() { String::new() } else { format!("{path}/") };
            for (p, node) in &nodes {
                if p.starts_with(&prefix) && !p[prefix.len()..].contains('/') {
                    out.push_str(&self.propstat(p, node));
                }
            }
        }
        out.push_str("</d:multistatus>");
        Some(out)
    }

    fn route(&self, method: &str, target: &str, headers: &str, body: &str) -> (u16, Vec<(String, String)>, Vec<u8>, Wire) {
        let base = self.base.lock().unwrap().clone();
        let json = |v: Value| (200, vec![("Content-Type".to_string(), "application/json".to_string())], v.to_string().into_bytes(), Wire::Normal);
        let authorized = headers.to_ascii_lowercase().contains(&format!("authorization: {}", "Basic bWVAZXhhbXBsZS5jb206QVBQ".to_ascii_lowercase()));
        match (method, target) {
            ("POST", "/index.php/login/v2") => return json(json!({"login": format!("{base}/login/flow"), "poll": {"token": "tok", "endpoint": format!("{base}/login/v2/poll")}})),
            ("POST", "/login/v2/poll") => {
                assert_eq!(body, "token=tok");
                let mut pending = self.pending_polls.lock().unwrap();
                if let Some(status) = *self.poll_status.lock().unwrap() {
                    return (status, Vec::new(), Vec::new(), Wire::Normal);
                }
                if *pending > 0 {
                    *pending -= 1;
                    return (404, Vec::new(), Vec::new(), Wire::Normal);
                }
                return json(json!({"server": base, "loginName": "me@example.com", "appPassword": "APP"}));
            }
            _ => {}
        }
        if !authorized {
            return (401, Vec::new(), Vec::new(), Wire::Normal);
        }
        if target == "/ocs/v2.php/cloud/user?format=json" {
            return json(json!({"ocs": {"data": {"id": "me"}}}));
        }
        if (method, target) == ("DELETE", "/ocs/v2.php/core/apppassword") {
            if *self.revoke_fails.lock().unwrap() {
                return (500, Vec::new(), Vec::new(), Wire::Normal);
            }
            *self.revoked.lock().unwrap() = true;
            return json(json!({}));
        }
        let Some(rest) = target.strip_prefix("/remote.php/dav/files/me/") else { return (404, Vec::new(), Vec::new(), Wire::Normal) };
        let path = rest.trim_end_matches('/').split('/').map(decode_component).collect::<Vec<_>>().join("/");
        let depth = headers.lines().find_map(|l| l.strip_prefix("Depth: ").or_else(|| l.strip_prefix("depth: "))).unwrap_or("").trim().to_string();
        self.log.lock().unwrap().push((method.into(), path.clone(), depth.clone()));
        let mut wire = Wire::Normal;
        let fault = self.faults.lock().unwrap().get_mut(&path).and_then(|f| f.pop_front());
        match fault {
            Some(Fault::Status(s)) => return (s, Vec::new(), Vec::new(), Wire::Normal),
            Some(Fault::Stall) => return (200, Vec::new(), Vec::new(), Wire::Stall),
            Some(Fault::Hangup) => return (0, Vec::new(), Vec::new(), Wire::Hangup),
            Some(Fault::Body(s, body)) => return (s, Vec::new(), body.into_bytes(), Wire::Normal),
            Some(Fault::Late(d, s)) if s != 0 => return (s, Vec::new(), Vec::new(), Wire::Late(d)),
            Some(Fault::Late(d, _)) => wire = Wire::Late(d),
            Some(Fault::Short(bytes)) => {
                let etag = self.nodes.lock().unwrap()[&path].etag.clone();
                return (200, vec![("ETag".into(), format!("\"{etag}\""))], bytes, Wire::Normal);
            }
            Some(Fault::Trickle) => wire = Wire::Trickle,
            None => {}
        }
        let (status, headers, payload) = match method {
            "PROPFIND" => match self.propfind(&path, &depth) {
                Some(xml) => (207, vec![("Content-Type".into(), "application/xml".into())], xml.into_bytes()),
                None => (404, Vec::new(), Vec::new()),
            },
            "GET" => match self.nodes.lock().unwrap().get(&path).filter(|n| !n.dir) {
                Some(n) => (200, vec![("ETag".into(), format!("\"{}\"", n.etag))], n.bytes.clone()),
                None => (404, Vec::new(), Vec::new()),
            },
            _ => (405, Vec::new(), Vec::new()),
        };
        (status, headers, payload, wire)
    }
}

async fn serve(fake: Arc<Fake>) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    *fake.base.lock().unwrap() = base.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else { return };
            let fake = fake.clone();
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
                let head = String::from_utf8_lossy(&buffer[..head_end]).to_string();
                let mut first = head.lines().next().unwrap_or("").split(' ');
                let (method, target) = (first.next().unwrap_or("").to_string(), first.next().unwrap_or("").to_string());
                let length = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0))).unwrap_or(0);
                while buffer.len() < head_end + length {
                    let n = stream.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buffer.extend_from_slice(&chunk[..n]);
                }
                let body = String::from_utf8_lossy(&buffer[head_end..]).to_string();
                let (status, headers, payload, wire) = fake.route(&method, &target, &head, &body);
                match wire {
                    Wire::Stall => {
                        tokio::time::sleep(Duration::from_secs(30)).await;
                        return;
                    }
                    Wire::Hangup => return,
                    Wire::Late(d) => tokio::time::sleep(d).await,
                    Wire::Normal | Wire::Trickle => {}
                }
                let trickle = matches!(wire, Wire::Trickle);
                let mut response = format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n", payload.len());
                for (k, v) in headers {
                    response.push_str(&format!("{k}: {v}\r\n"));
                }
                response.push_str("\r\n");
                let _ = stream.write_all(response.as_bytes()).await;
                if trickle {
                    let half = payload.len() / 2;
                    let _ = stream.write_all(&payload[..half]).await;
                    let _ = stream.flush().await;
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    let _ = stream.write_all(&payload[half..]).await;
                } else {
                    let _ = stream.write_all(&payload).await;
                }
                let _ = stream.shutdown().await;
            });
        }
    });
    base
}

struct Host {
    dir: tempfile::TempDir,
    activities: Arc<ActivityRegistry>,
    opened: Mutex<Vec<String>>,
    closed: Mutex<Vec<String>>,
    close_fails: Mutex<bool>,
}

impl ImportHost for Host {
    fn dir(&self) -> PathBuf {
        self.dir.path().to_path_buf()
    }
    fn activities(&self) -> Arc<ActivityRegistry> {
        self.activities.clone()
    }
    fn open_batch(&self, id: &str, owner: &str) -> Result<UploadBatch, String> {
        self.opened.lock().unwrap().push(id.into());
        Ok(UploadBatch { id: id.into(), owner: Some(owner.into()), op: format!("op-{id}") })
    }
    fn close_batch(&self, batch: &UploadBatch) -> Result<(), String> {
        self.closed.lock().unwrap().push(batch.id.clone());
        if *self.close_fails.lock().unwrap() {
            return Err("the vault is closed".into());
        }
        Ok(())
    }
    fn release_held(&self, _owner: &str) -> Result<(), String> {
        Ok(())
    }
    fn batch_files(&self, _batch_id: &str) -> Option<std::collections::BTreeMap<String, i64>> {
        None
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Added {
    batch: String,
    path: String,
    bytes: Vec<u8>,
    times: (Option<i64>, Option<i64>),
}

/// What adding a file to the vault does instead of succeeding, by the file's name.
enum Outcome {
    Fail(bunkerli_store::Error),
    Unreadable,
    UntilStopped,
}

struct Vault {
    dir: tempfile::TempDir,
    added: Mutex<Vec<Added>>,
    outcomes: Mutex<HashMap<String, VecDeque<Outcome>>>,
    waiting: Mutex<bool>,
}

impl Vault {
    fn outcome(&self, name: &str, outcomes: Vec<Outcome>) {
        self.outcomes.lock().unwrap().insert(name.into(), outcomes.into());
    }
}

impl NextcloudVault for Vault {
    fn vault_id(&self) -> String {
        "vault".into()
    }
    fn vault_dir(&self) -> PathBuf {
        self.dir.path().to_path_buf()
    }
    /// What the held batch holds shows in the listing as it would in the local head.
    fn names_in(&self, path: Vec<String>) -> BoxFuture<'static, HashSet<String>> {
        let prefix = format!("{}/", path.join("/"));
        let names = self.added.lock().unwrap().iter().filter_map(|a| a.path.strip_prefix(&prefix).filter(|n| !n.contains('/')).map(String::from)).collect();
        Box::pin(async move { names })
    }
    fn add_uploaded(&self, batch: UploadBatch, file: UploadRequest, times: (Option<i64>, Option<i64>), cancel: Cancel, on_progress: Arc<dyn Fn(FileUploadProgress) + Send + Sync>) -> BoxFuture<'static, bunkerli_store::Result<Vec<String>>> {
        match self.outcomes.lock().unwrap().get_mut(&file.name).and_then(|o| o.pop_front()) {
            Some(Outcome::Fail(e)) => return Box::pin(async move { Err(e) }),
            Some(Outcome::Unreadable) => return Box::pin(async { Ok(vec!["could not read it".to_string()]) }),
            Some(Outcome::UntilStopped) => {
                *self.waiting.lock().unwrap() = true;
                return Box::pin(async move {
                    cancel.cancelled().await;
                    Err(bunkerli_store::Error::Cancelled)
                });
            }
            None => {}
        }
        let bytes = std::fs::read(&file.local_source_path).unwrap();
        on_progress(FileUploadProgress { step: UploadStep::Uploading, chunked: 1, chunk_total: 1, sent: 1, to_send: 1 });
        self.added.lock().unwrap().push(Added { batch: batch.id, path: [file.parent_path, vec![file.name]].concat().join("/"), bytes, times });
        Box::pin(async { Ok(Vec::new()) })
    }
}

struct Rig {
    host: Arc<Host>,
    vault: Arc<Vault>,
    root: tempfile::TempDir,
    nc: Arc<NextcloudImport>,
}

impl Rig {
    async fn new(fake: Arc<Fake>, connected: bool) -> Rig {
        let server = serve(fake.clone()).await;
        let root = tempfile::tempdir().unwrap();
        let secrets = Secrets(Arc::new(MemorySecrets::default()));
        if connected {
            NextcloudConnection::new(root.path(), secrets.clone()).save(&NextcloudLogin { server, login_name: "me@example.com".into(), app_password: "APP".into() }, "me");
        }
        logs();
        let host = Arc::new(Host { dir: tempfile::tempdir().unwrap(), activities: ActivityRegistry::new(), opened: Mutex::default(), closed: Mutex::default(), close_fails: Mutex::default() });
        let vault = Arc::new(Vault { dir: tempfile::tempdir().unwrap(), added: Mutex::default(), outcomes: Mutex::default(), waiting: Mutex::default() });
        let nc = NextcloudImport::with(host.clone(), vault.clone(), root.path(), secrets);
        Rig { host, vault, root, nc }
    }

    async fn finish(&self) {
        let deadline = Instant::now() + Duration::from_secs(20);
        tokio::time::sleep(Duration::from_millis(20)).await;
        while self.nc.controller.stage() != ImportStage::Done {
            assert!(Instant::now() < deadline, "the import never ended: {:?}", self.nc.controller.figures());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn added(&self) -> Vec<String> {
        let mut paths: Vec<String> = self.vault.added.lock().unwrap().iter().map(|a| a.path.clone()).collect();
        paths.sort();
        paths
    }

    fn job_file(&self) -> PathBuf {
        self.root.path().join("nextcloud_job.json")
    }
}

fn p(s: &str) -> Vec<String> {
    s.split('/').filter(|s| !s.is_empty()).map(String::from).collect()
}

#[tokio::test]
async fn a_scan_leaves_out_shared_and_unticked_folders_and_lands_as_one_batch() {
    let fake = Arc::new(Fake::default());
    fake.dir("Photos", None);
    fake.file("Photos/a b.jpg", "101", "e1", b"photo a", Some(format!("SHA1:{}", sha1_hex(b"photo a"))));
    fake.dir("Photos/Old", None);
    fake.file("Photos/Old/b.jpg", "102", "e2", b"old photo", None);
    fake.dir("Photos/From Ann", Some("shared"));
    fake.file("Photos/From Ann/x.jpg", "103", "e3", b"not mine", None);
    fake.dir("Photos/.Trashes", None);
    fake.file("Photos/.Trashes/t.jpg", "104", "e4", b"trash", None);
    fake.dir("Docs", None);
    fake.file("Docs/c.txt", "105", "e5", b"some text", Some(format!("MD5:{} ADLER32:1", md5_hex(b"some text"))));
    fake.file(".DS_Store", "106", "e6", b"clutter", None);
    let rig = Rig::new(fake.clone(), true).await;
    let mut choice = FolderChoice::default();
    choice.toggle(&p("Photos/Old"));
    rig.nc.begin(Vec::new(), &choice).unwrap();
    let batch_id = rig.nc.work.state.lock().unwrap().job.clone().unwrap().batch_id;
    assert!(rig.job_file().exists());
    rig.finish().await;
    let c = &rig.nc.controller;
    assert_eq!(c.error(), None);
    assert_eq!(c.outcome(), ImportEnd::Finished, "{:?}", c.problems());
    assert_eq!(rig.added(), ["Files/Nextcloud/Docs/c.txt", "Files/Nextcloud/Photos/a b.jpg"]);
    let added = rig.vault.added.lock().unwrap().clone();
    assert!(added.iter().all(|a| a.batch == batch_id && a.times == (Some(MODIFIED_MS), None)), "every file goes into the job's batch with Nextcloud's dates");
    assert_eq!(added.iter().find(|a| a.path.ends_with("a b.jpg")).unwrap().bytes, b"photo a");
    assert_eq!((rig.host.opened.lock().unwrap().clone(), rig.host.closed.lock().unwrap().clone()), (vec![batch_id.clone()], vec![batch_id.clone()]), "one batch, closed once: one commit");
    assert_eq!(rig.nc.shared_skipped(), ["Photos/From Ann"]);
    let listed: HashSet<String> = fake.listed("1").into_iter().collect();
    assert_eq!(listed, HashSet::from(["".to_string(), "Photos".into(), "Docs".into()]), "neither the left-out, the shared nor the system folder is entered");
    assert_eq!(fake.requests("GET", "Photos/Old/b.jpg") + fake.requests("GET", "Photos/From Ann/x.jpg") + fake.requests("GET", ".DS_Store"), 0);
    let f = c.figures();
    assert_eq!((f.files_total, f.imported, f.already_there, f.bytes_total, f.bytes_done, f.bytes_uploaded), (2, 2, 0, 16, 16, 16));
    assert!(!rig.job_file().exists() && !rig.vault.dir.path().join("nextcloud_downloads").exists(), "the job and the downloads go when it finishes");
    assert_eq!(c.extra_stats(), [("Into".to_string(), "Files/Nextcloud".to_string())]);

    rig.nc.controller.dismiss();
    rig.nc.begin(Vec::new(), &choice).unwrap();
    rig.finish().await;
    let f = rig.nc.controller.figures();
    assert_eq!((f.imported, f.already_there), (0, 2), "unchanged and still in place: not fetched again");
    assert_eq!(fake.requests("GET", "Docs/c.txt"), 1);
    assert_eq!(rig.host.closed.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_resumed_run_reuses_whole_downloads_and_takes_a_changed_file_as_it_is_now() {
    let fake = Arc::new(Fake::default());
    fake.dir("Photos", None);
    fake.file("Photos/1.jpg", "101", "e1", b"one", Some(format!("SHA1:{}", sha1_hex(b"one"))));
    fake.file("Photos/2.jpg", "102", "e2b", b"two, edited", None);
    fake.file("Photos/3.jpg", "103", "e3", b"three", None);
    fake.file("Photos/4.jpg", "104", "e4", b"four", None);
    let rig = Rig::new(fake.clone(), true).await;
    let job = NextcloudJob { vault_id: "vault".into(), source: p("Photos"), excluded: Vec::new(), workers: 2, batch_id: "held".into() };
    NextcloudJobStore::new(rig.root.path()).save(&job);
    let entry = |name: &str, id: &str, etag: &str, size: usize| json!({"p": ["Photos", name], "s": size, "e": etag, "i": id, "m": MODIFIED_MS});
    rig.nc.controller.save_listing("held", &json!({"folders": 1, "shared": ["Photos/Shared"], "files": [entry("1.jpg", "101", "e1", 3), entry("2.jpg", "102", "e2", 3), entry("3.jpg", "103", "e3", 5), entry("4.jpg", "104", "e4", 4)]}));
    let downloads = rig.vault.dir.path().join("nextcloud_downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    std::fs::write(downloads.join("101@e1"), b"one").unwrap();
    std::fs::write(downloads.join("103@old"), b"thr").unwrap();
    std::fs::write(downloads.join("102.part"), b"tw").unwrap();
    rig.vault.added.lock().unwrap().push(Added { batch: "held".into(), path: "Files/Nextcloud/Photos/4.jpg".into(), bytes: b"four".to_vec(), times: (None, None) });
    NextcloudLedger::open(rig.vault.dir.path()).record("104", NextcloudLedgerEntry { etag: "e4".into(), listed_etag: None, path: p("Files/Nextcloud/Photos/4.jpg"), batch: Some("held".into()) });
    std::fs::write(rig.host.dir.path().join("nextcloud_progress.json"), json!({"filesDone": 1, "filesTotal": 4, "imported": 1, "bytesDone": 4, "bytesUploaded": 4}).to_string()).unwrap();

    rig.nc.resume();
    rig.finish().await;
    let c = &rig.nc.controller;
    assert_eq!((c.error(), c.outcome()), (None, ImportEnd::Finished), "{:?}", c.problems());
    assert!(fake.listed("1").is_empty(), "the saved scan is used, not a new one");
    assert_eq!(rig.host.opened.lock().unwrap().clone(), ["held"], "the same held batch is carried on");
    assert_eq!((fake.requests("GET", "Photos/1.jpg"), fake.requests("PROPFIND", "Photos/1.jpg")), (0, 1), "a whole download of the same version is used");
    assert_eq!(fake.requests("GET", "Photos/3.jpg"), 1, "a download of another version is fetched again");
    assert_eq!(fake.requests("GET", "Photos/4.jpg") + fake.requests("PROPFIND", "Photos/4.jpg"), 0, "noted in the journal and queued: already there");
    let added = rig.vault.added.lock().unwrap().clone();
    let bytes = |name: &str| added.iter().find(|a| a.path.ends_with(name)).unwrap().bytes.clone();
    assert_eq!((bytes("1.jpg"), bytes("2.jpg"), bytes("3.jpg")), (b"one".to_vec(), b"two, edited".to_vec(), b"three".to_vec()));
    let ledger = NextcloudLedger::open(rig.vault.dir.path());
    assert_eq!(ledger.get("102").unwrap(), NextcloudLedgerEntry { etag: "e2b".into(), listed_etag: Some("e2".into()), path: p("Files/Nextcloud/Photos/2.jpg"), batch: Some("held".into()) });
    assert_eq!(rig.nc.shared_skipped(), ["Photos/Shared"]);
    let f = c.figures();
    assert_eq!((f.imported, f.already_there, f.failed), (3, 0, 0), "imported by the job before the restart: not already there");
    assert_eq!((f.files_done, f.files_total, f.bytes_done, f.bytes_total), (4, 4, 15 + 8, 15), "the rescan counts the earlier run's files once, not on top of its saved figures (2.jpg grew by 8 bytes)");
    assert!(!downloads.exists());
}

#[tokio::test]
async fn server_errors_are_retried_a_few_times_and_bad_files_fail() {
    let fake = Arc::new(Fake::default());
    fake.file("busy.txt", "1", "e1", b"busy", None);
    fake.file("broken.txt", "2", "e2", b"broken", None);
    fake.file("gone.txt", "3", "e3", b"gone", None);
    fake.file("sum.txt", "4", "e4", b"sum", Some(format!("SHA1:{}", sha1_hex(b"other"))));
    fake.fault("busy.txt", vec![Fault::Status(503), Fault::Status(429)]);
    fake.fault("broken.txt", vec![Fault::Status(500); 10]);
    fake.fault("gone.txt", vec![Fault::Status(404)]);
    let rig = Rig::new(fake.clone(), true).await;
    rig.nc.begin(Vec::new(), &FolderChoice::default()).unwrap();
    rig.finish().await;
    let c = &rig.nc.controller;
    assert_eq!(c.outcome(), ImportEnd::Failed);
    assert_eq!(rig.added(), ["Files/Nextcloud/busy.txt"]);
    assert_eq!((fake.requests("GET", "busy.txt"), fake.requests("GET", "broken.txt"), fake.requests("GET", "gone.txt"), fake.requests("GET", "sum.txt")), (3, 5, 1, 1));
    let mut problems = c.problems();
    problems.sort();
    assert_eq!(problems, ["broken.txt: Nextcloud answered 500 for “broken.txt”.", "gone.txt: Nextcloud answered 404 for “gone.txt”.", "sum.txt: “sum.txt” did not match its checksum."]);
    assert_eq!(rig.host.closed.lock().unwrap().len(), 1);
    let f = c.figures();
    assert_eq!((f.files_done, f.bytes_done, f.bytes_uploaded), (4, 17, 17), "failed files count as done");
}

#[tokio::test]
async fn a_refused_password_ends_the_run_and_keeps_the_job() {
    let fake = Arc::new(Fake::default());
    fake.file("a.txt", "1", "e1", b"a", None);
    fake.fault("a.txt", vec![Fault::Status(401)]);
    let rig = Rig::new(fake.clone(), true).await;
    rig.nc.begin(Vec::new(), &FolderChoice::default()).unwrap();
    rig.finish().await;
    assert_eq!(rig.nc.controller.error().as_deref(), Some("Nextcloud answered 401 for “a.txt”."));
    assert!(rig.job_file().exists(), "kept, so it carries on once connected again");
    assert_eq!(rig.host.closed.lock().unwrap().len(), 1, "what was queued is committed");
}

#[tokio::test]
async fn stopping_drops_a_download_in_flight_and_commits_what_was_queued() {
    let fake = Arc::new(Fake::default());
    fake.file("slow.bin", "1", "e1", b"slow", None);
    fake.fault("slow.bin", vec![Fault::Stall]);
    let rig = Rig::new(fake.clone(), true).await;
    rig.nc.begin(Vec::new(), &FolderChoice::default()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while fake.requests("GET", "slow.bin") == 0 {
        assert!(Instant::now() < deadline);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let stopped_at = Instant::now();
    rig.nc.controller.stop();
    rig.finish().await;
    assert!(stopped_at.elapsed() < Duration::from_secs(5), "the stalled download is dropped at once");
    assert!(rig.nc.controller.stopped());
    assert_eq!(rig.nc.controller.outcome(), ImportEnd::Stopped);
    assert_eq!(rig.host.closed.lock().unwrap().len(), 1);
    assert!(!rig.job_file().exists());
    assert!(rig.added().is_empty());
}

#[tokio::test]
async fn signing_in_polls_until_access_is_granted_and_disconnecting_revokes_it() {
    let fake = Arc::new(Fake::default());
    fake.dir("Shared", Some("federated"));
    fake.dir("Mine", None);
    *fake.pending_polls.lock().unwrap() = 2;
    let rig = Rig::new(fake.clone(), false).await;
    let server = fake.base.lock().unwrap().clone();
    assert!(!rig.nc.has_connection() && rig.nc.client().is_none());
    let flow = rig.nc.start_login(&server).await.unwrap();
    assert_eq!(flow.login_url, format!("{server}/login/flow"));
    let login = flow.wait(&CancelToken::new(), Duration::from_millis(10)).await.unwrap();
    assert_eq!(login, NextcloudLogin { server: server.clone(), login_name: "me@example.com".into(), app_password: "APP".into() });
    let cancel = CancelToken::new();
    cancel.cancel();
    *fake.pending_polls.lock().unwrap() = 1;
    assert!(flow.wait(&cancel, Duration::from_millis(10)).await.unwrap_err().cancelled);
    *fake.pending_polls.lock().unwrap() = 0;
    assert_eq!(rig.nc.finish_login(&flow, &CancelToken::new()).await.unwrap(), "me@example.com");
    assert!(rig.nc.has_connection());
    let entries = rig.nc.list(&[]).await.unwrap();
    assert_eq!(entries.iter().map(|e| (e.name().to_string(), e.shared_with_me)).collect::<Vec<_>>(), [("Mine".to_string(), false), ("Shared".to_string(), true)]);
    rig.nc.disconnect().await;
    assert!(*fake.revoked.lock().unwrap());
    assert!(!rig.nc.has_connection() && rig.nc.client().is_none());
}

#[tokio::test]
async fn failed_uploads_are_retried_or_given_up_and_earlier_downloads_are_checked_again() {
    let fake = Arc::new(Fake::default());
    for (name, id) in [("net.txt", "1"), ("io.txt", "2"), ("unread.txt", "3"), ("gone.txt", "6"), ("odd.txt", "7"), ("moved.txt", "9"), ("hangup.txt", "11")] {
        fake.file(name, id, &format!("e{id}"), name.as_bytes(), None);
    }
    fake.file("stale.txt", "4", "e4", b"stale", Some(format!("SHA1:{}", sha1_hex(b"stale"))));
    fake.file("busy.txt", "5", "e5", b"busy", None);
    fake.file("kept.txt", "8", "e8", b"kept", None);
    fake.file("adler.txt", "10", "e10", b"adler", Some("ADLER32:1".into()));
    fake.file("short.txt", "12", "e12", b"short!", None);
    let slow = b"twenty bytes, slowly";
    fake.file("slow.txt", "13", "e13", slow, Some(format!("MD5:{}", md5_hex(slow))));
    fake.fault("busy.txt", vec![Fault::Status(503)]);
    fake.fault("odd.txt", vec![Fault::Status(403)]);
    fake.fault("gone.txt", vec![Fault::Status(404)]);
    fake.fault("hangup.txt", vec![Fault::Hangup]);
    fake.fault("short.txt", vec![Fault::Short(b"sho".to_vec())]);
    fake.fault("slow.txt", vec![Fault::Trickle]);
    let rig = Rig::new(fake.clone(), true).await;
    rig.vault.outcome("net.txt", vec![Outcome::Fail(bunkerli_store::Error::Network("the vault's server is away".into()))]);
    rig.vault.outcome("io.txt", vec![Outcome::Fail(bunkerli_store::Error::Io("disk full".into()))]);
    rig.vault.outcome("unread.txt", vec![Outcome::Unreadable]);
    *rig.host.close_fails.lock().unwrap() = true;
    let downloads = rig.vault.dir.path().join("nextcloud_downloads");
    std::fs::create_dir_all(downloads.join("a folder")).unwrap();
    for (name, bytes) in [("4@e4", b"STALE".as_slice()), ("5@e5", b"busy"), ("6@e6", b"gone.txt"), ("7@e7", b"odd.txt"), ("8@e8", b"kept"), ("junk", b"x")] {
        std::fs::write(downloads.join(name), bytes).unwrap();
    }
    let ledger = NextcloudLedger::open(rig.vault.dir.path());
    ledger.record("8", NextcloudLedgerEntry { etag: "e8".into(), listed_etag: None, path: p("Files/Nextcloud/kept.txt"), batch: Some("earlier".into()) });
    ledger.record("9", NextcloudLedgerEntry { etag: "old".into(), listed_etag: None, path: p("Files/Nextcloud/moved.txt"), batch: Some("earlier".into()) });
    ledger.save();
    rig.vault.added.lock().unwrap().push(Added { batch: "earlier".into(), path: "Files/Nextcloud/kept.txt".into(), bytes: b"kept".to_vec(), times: (None, None) });

    rig.nc.begin(Vec::new(), &FolderChoice::default()).unwrap();
    assert_eq!((rig.nc.source(), rig.nc.destination(), rig.nc.excluded_count()), (Vec::<String>::new(), p("Files/Nextcloud"), 0));
    rig.finish().await;
    let c = &rig.nc.controller;
    let mut problems = c.problems();
    problems.sort();
    assert_eq!(problems, ["io.txt: io error: disk full", "unread.txt: could not read it"]);
    let added = rig.added();
    for name in ["net.txt", "stale.txt", "busy.txt", "gone.txt", "odd.txt", "moved.txt", "adler.txt", "short.txt", "slow.txt", "hangup.txt"] {
        assert!(added.contains(&format!("Files/Nextcloud/{name}")), "{name} is in {added:?}");
    }
    assert_eq!(fake.requests("GET", "busy.txt") + fake.requests("GET", "kept.txt"), 0, "a whole earlier download is used once the server answers");
    assert_eq!((fake.requests("GET", "stale.txt"), fake.requests("GET", "short.txt")), (1, 2));
    assert_eq!(rig.vault.added.lock().unwrap().iter().find(|a| a.path.ends_with("stale.txt")).unwrap().bytes, b"stale", "a download that fails its checksum is fetched again");
    assert_eq!(c.figures().already_there, 1);
    assert!(!downloads.exists());
}

#[tokio::test]
async fn a_network_wake_cuts_a_wait_short() {
    let fake = Arc::new(Fake::default());
    fake.file("w.txt", "1", "e1", b"w", None);
    let rig = Rig::new(fake.clone(), true).await;
    rig.vault.outcome("w.txt", (0..6).map(|_| Outcome::Fail(bunkerli_store::Error::Network("the vault's server blinked".into()))).collect());
    on_log("the vault's server blinked", || {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(5));
            NetworkPolicy::instance().wake();
        });
    });
    rig.nc.begin(Vec::new(), &FolderChoice::default()).unwrap();
    rig.finish().await;
    assert_eq!(rig.added(), ["Files/Nextcloud/w.txt"]);
}

async fn stopped(rig: &Rig, when: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !when() {
        assert!(Instant::now() < deadline, "never got there");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    rig.nc.controller.stop();
    rig.finish().await;
    assert_eq!(rig.nc.controller.outcome(), ImportEnd::Stopped);
}

#[tokio::test]
async fn stopping_at_each_step_ends_the_run_there() {
    let fake = Arc::new(Fake::default());
    fake.dir("A", None);
    fake.file("A/a.txt", "1", "e1", b"a", None);
    fake.fault("", vec![Fault::Late(Duration::from_millis(400), 0)]);
    let rig = Rig::new(fake.clone(), true).await;
    rig.nc.begin(Vec::new(), &FolderChoice::default()).unwrap();
    stopped(&rig, || fake.requests("PROPFIND", "") > 0).await;
    assert_eq!(fake.listed("1"), [""], "the folder found is not entered once stopped");

    let fake = Arc::new(Fake::default());
    fake.file("a.txt", "1", "e1", b"a", None);
    fake.fault("", vec![Fault::Status(502)]);
    let rig = Rig::new(fake.clone(), true).await;
    let nc = rig.nc.clone();
    on_log("answered 502", move || nc.controller.stop());
    rig.nc.begin(Vec::new(), &FolderChoice::default()).unwrap();
    rig.finish().await;
    assert_eq!(rig.nc.controller.outcome(), ImportEnd::Stopped);
    assert_eq!(fake.listed("1").len(), 1, "stopped while waiting to list again");

    for (leftover, gets) in [("1@e1", 0), ("1@old", 0)] {
        let fake = Arc::new(Fake::default());
        fake.file("a.txt", "1", "e1", b"a", None);
        fake.fault("a.txt", vec![Fault::Late(Duration::from_millis(400), 0)]);
        let rig = Rig::new(fake.clone(), true).await;
        let downloads = rig.vault.dir.path().join("nextcloud_downloads");
        std::fs::create_dir_all(&downloads).unwrap();
        std::fs::write(downloads.join(leftover), b"a").unwrap();
        rig.nc.begin(Vec::new(), &FolderChoice::default()).unwrap();
        stopped(&rig, || fake.requests("PROPFIND", "a.txt") > 0).await;
        assert_eq!((fake.requests("GET", "a.txt"), rig.added().len()), (gets, 0), "stopped while {leftover} was looked at");
    }

    let fake = Arc::new(Fake::default());
    fake.file("a.txt", "1", "e1", b"a", None);
    let rig = Rig::new(fake.clone(), true).await;
    rig.vault.outcome("a.txt", vec![Outcome::UntilStopped]);
    rig.nc.begin(Vec::new(), &FolderChoice::default()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !*rig.vault.waiting.lock().unwrap() {
        assert!(Instant::now() < deadline);
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    rig.nc.begin(Vec::new(), &FolderChoice::default()).unwrap();
    rig.nc.resume();
    assert_eq!(rig.host.opened.lock().unwrap().len(), 1, "a run under way is not started twice");
    stopped(&rig, || true).await;
    assert!(rig.added().is_empty(), "the upload under way is dropped");

    let fake = Arc::new(Fake::default());
    fake.file("a.txt", "1", "e1", b"a", None);
    let rig = Rig::new(fake.clone(), true).await;
    rig.vault.outcome("a.txt", vec![Outcome::Fail(bunkerli_store::Error::Network("the vault's server left for good".into()))]);
    let nc = rig.nc.clone();
    on_log("the vault's server left for good", move || nc.controller.stop());
    rig.nc.begin(Vec::new(), &FolderChoice::default()).unwrap();
    rig.finish().await;
    assert_eq!(rig.nc.controller.outcome(), ImportEnd::Stopped);
    assert!(rig.added().is_empty(), "stopped while waiting to try again");
}

#[tokio::test]
async fn what_goes_wrong_outside_a_file_is_reported() {
    let fake = Arc::new(Fake::default());
    fake.dir("Broken", None);
    fake.fault("Broken", vec![Fault::Body(207, r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:"><plain/><d:response/><d:response><d:href>x</d:href></d:wrong></d:multistatus>"#.into())]);
    fake.fault("", vec![Fault::Status(403)]);
    let rig = Rig::new(fake.clone(), true).await;
    assert!(rig.nc.list(&p("Broken")).await.unwrap().is_empty(), "a listing that can't be read shows nothing");
    rig.nc.begin(Vec::new(), &FolderChoice::default()).unwrap();
    rig.finish().await;
    assert!(rig.nc.controller.error().unwrap().contains("403"), "{:?}", rig.nc.controller.error());

    let server = fake.base.lock().unwrap().clone();
    let flow = rig.nc.start_login(&server).await.unwrap();
    *fake.poll_status.lock().unwrap() = Some(500);
    assert_eq!(flow.poll().await.unwrap_err().status, Some(500));
    *fake.poll_status.lock().unwrap() = None;
    *fake.pending_polls.lock().unwrap() = usize::MAX;
    assert!(flow.wait(&CancelToken::new(), Duration::from_millis(100)).await.unwrap_err().message.contains("too long"));

    *fake.revoke_fails.lock().unwrap() = true;
    rig.nc.disconnect().await;
    assert!(!rig.nc.has_connection() && !*fake.revoked.lock().unwrap(), "forgotten here even when Nextcloud can't be told");

    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let dead = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    rig.nc.connection.save(&NextcloudLogin { server: dead, login_name: "me@example.com".into(), app_password: "APP".into() }, "me");
    let e = rig.nc.list(&[]).await.unwrap_err();
    assert!(e.network && e.message.starts_with("Couldn’t reach"), "{e:?}");
    assert_eq!(decode_component("100%zz%4"), "100%zz%4");
}

#[test]
fn the_ledger_survives_a_broken_file_and_folds_its_journal_in_when_it_can() {
    logs();
    let dir = tempfile::tempdir().unwrap();
    let file = NextcloudLedger::path_in(dir.path());
    std::fs::write(&file, "not json").unwrap();
    std::fs::create_dir_all(file.with_extension("json.journal")).unwrap();
    std::fs::create_dir_all(file.with_extension("json.tmp")).unwrap();
    let ledger = NextcloudLedger::open(dir.path());
    assert!(ledger.get("1").is_none());
    let entry = NextcloudLedgerEntry { etag: "e".into(), listed_etag: None, path: p("Files/a"), batch: None };
    for i in 0..crate::nextcloud::store::LEDGER_FOLD_EVERY {
        ledger.record(&i.to_string(), entry.clone());
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "not json", "neither the journal nor the ledger could be written");
    std::fs::remove_dir(file.with_extension("json.tmp")).unwrap();
    ledger.record("last", entry.clone());
    assert_eq!(NextcloudLedger::open(dir.path()).get("last"), Some(entry));
}
