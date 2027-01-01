//! The signed-in user's Nextcloud files over WebDAV, and signing in with Login Flow v2
//! (`nextcloud_client.dart`).

use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use quick_xml::events::Event;
use quick_xml::name::ResolveResult;
use serde_json::Value;
use sha1::{Digest, Sha1};

use super::md5::Md5;
use bunkerli_app::jobs::CancelToken;

/// What Nextcloud names the app in the user's list of devices and sessions.
const USER_AGENT: &str = "Bunkerli Drive";

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(60);
/// How long Nextcloud keeps a login flow open.
pub const LOGIN_FLOW_LIFETIME: Duration = if cfg!(test) { Duration::from_secs(1) } else { Duration::from_secs(20 * 60) };

const DAV: &[u8] = b"DAV:";
const OC: &[u8] = b"http://owncloud.org/ns";
const NC: &[u8] = b"http://nextcloud.org/ns";

#[derive(Clone, Debug, PartialEq)]
pub struct NextcloudError {
    pub message: String,
    pub status: Option<u16>,
    /// Could not reach the server, or the transfer broke off: worth trying again.
    pub network: bool,
    pub cancelled: bool,
}

impl NextcloudError {
    pub fn new(message: impl Into<String>) -> NextcloudError {
        NextcloudError { message: message.into(), status: None, network: false, cancelled: false }
    }

    pub fn network(message: impl Into<String>) -> NextcloudError {
        NextcloudError { network: true, ..NextcloudError::new(message) }
    }

    pub fn status(message: impl Into<String>, status: u16) -> NextcloudError {
        NextcloudError { status: Some(status), ..NextcloudError::new(message) }
    }

    pub fn cancelled() -> NextcloudError {
        NextcloudError { cancelled: true, ..NextcloudError::new("Stopped.") }
    }

    /// The app password was refused (revoked in Nextcloud, or the account is gone).
    pub fn unauthorized(&self) -> bool {
        self.status == Some(401)
    }

    /// Likely to work if tried again later: no connection, or the server busy or failing.
    pub fn transient(&self) -> bool {
        self.network || matches!(self.status, Some(408 | 429)) || self.status.is_some_and(|s| s >= 500)
    }
}

impl std::fmt::Display for NextcloudError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// An app password Nextcloud issued for Bunkerli Drive (Login Flow v2). The user's own password never
/// passes through Bunkerli Drive.
#[derive(Clone, Debug, PartialEq)]
pub struct NextcloudLogin {
    pub server: String,
    pub login_name: String,
    pub app_password: String,
}

/// `https://` added when no scheme is given, no trailing slash.
pub fn normalize_server(input: &str) -> String {
    let mut server = input.trim().to_string();
    if !server.contains("://") {
        server = format!("https://{server}");
    }
    while server.ends_with('/') {
        server.pop();
    }
    server
}

fn host_of(url: &str) -> String {
    reqwest::Url::parse(url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_else(|| url.to_string())
}

fn http() -> reqwest::Client {
    reqwest::Client::builder().connect_timeout(CONNECT_TIMEOUT).user_agent(USER_AGENT).build().unwrap_or_default()
}

fn broken(host: &str, e: &reqwest::Error) -> NextcloudError {
    if e.is_connect() {
        NextcloudError::network(format!("Couldn’t reach {host}: {e}"))
    } else {
        NextcloudError::network(format!("The connection to {host} broke off: {e}"))
    }
}

async fn send(request: reqwest::RequestBuilder, url: &str, expect: u16, describe: &str) -> Result<String, NextcloudError> {
    let host = host_of(url);
    let response = tokio::time::timeout(IDLE_TIMEOUT, request.send()).await.map_err(|_| NextcloudError::network(format!("{host} stopped answering.")))?.map_err(|e| broken(&host, &e))?;
    let status = response.status().as_u16();
    let text = tokio::time::timeout(IDLE_TIMEOUT, response.text()).await.map_err(|_| NextcloudError::network(format!("{host} stopped answering.")))?.map_err(|e| broken(&host, &e))?;
    if status != expect {
        let message = if status == 401 { "Nextcloud no longer accepts Bunkerli Drive’s access. Connect again.".to_string() } else { format!("Couldn’t {describe}: Nextcloud answered {status}.") };
        return Err(NextcloudError::status(message, status));
    }
    Ok(text)
}

fn parse_json(text: &str) -> Result<Value, NextcloudError> {
    serde_json::from_str(text).map_err(|e| NextcloudError::new(format!("Nextcloud sent something unexpected: {e}")))
}

/// Nextcloud's Login Flow v2: `login_url` is opened in a browser by the host, where the user signs
/// in and grants access; [wait](Self::wait) polls until Nextcloud hands over an app password.
#[derive(Clone, Debug)]
pub struct NextcloudLoginFlow {
    pub login_url: String,
    endpoint: String,
    token: String,
}

#[bunkerli_wire::exempt("Nextcloud import: the user's own Nextcloud server, not the Bunkerli server; sent only its login flow")]
impl NextcloudLoginFlow {
    pub async fn start(server: &str) -> Result<NextcloudLoginFlow, NextcloudError> {
        let url = format!("{}/index.php/login/v2", normalize_server(server));
        let body = send(http().post(&url), &url, 200, "start signing in").await?;
        let map = parse_json(&body)?;
        let text = |v: &Value| v.as_str().map(String::from).ok_or_else(|| NextcloudError::new("Nextcloud sent something unexpected."));
        Ok(NextcloudLoginFlow { login_url: text(&map["login"])?, endpoint: text(&map["poll"]["endpoint"])?, token: text(&map["poll"]["token"])? })
    }

    /// The app password once the user has granted access in the browser; none while they haven't.
    pub async fn poll(&self) -> Result<Option<NextcloudLogin>, NextcloudError> {
        let host = host_of(&self.endpoint);
        let request = http().post(&self.endpoint).header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded").body(format!("token={}", encode_query(&self.token)));
        let response = tokio::time::timeout(IDLE_TIMEOUT, request.send()).await.map_err(|_| NextcloudError::network(format!("{host} stopped answering.")))?.map_err(|e| broken(&host, &e))?;
        let status = response.status().as_u16();
        let body = response.text().await.map_err(|e| broken(&host, &e))?;
        if status == 404 {
            return Ok(None);
        }
        if status != 200 {
            return Err(NextcloudError::status(format!("Nextcloud answered {status} while waiting for access."), status));
        }
        let map = parse_json(&body)?;
        let text = |k: &str| map[k].as_str().map(String::from).ok_or_else(|| NextcloudError::new("Nextcloud sent something unexpected."));
        Ok(Some(NextcloudLogin { server: normalize_server(&text("server")?), login_name: text("loginName")?, app_password: text("appPassword")? }))
    }

    /// Polls every `every` until access is granted, `cancel` is cancelled, or Nextcloud's 20-minute
    /// limit for a login flow has passed.
    pub async fn wait(&self, cancel: &CancelToken, every: Duration) -> Result<NextcloudLogin, NextcloudError> {
        let until = Instant::now() + LOGIN_FLOW_LIFETIME;
        while Instant::now() < until {
            if cancel.is_cancelled() {
                return Err(NextcloudError::cancelled());
            }
            if let Some(login) = self.poll().await? {
                return Ok(login);
            }
            tokio::select! {
                _ = tokio::time::sleep(every) => {}
                _ = cancel.cancelled() => return Err(NextcloudError::cancelled()),
            }
        }
        Err(NextcloudError::new("Signing in to Nextcloud took too long. Try again."))
    }
}

/// A file or folder in the user's Nextcloud files, `path` relative to their root.
#[derive(Clone, Debug, PartialEq)]
pub struct NextcloudEntry {
    pub path: Vec<String>,
    pub is_dir: bool,
    pub size: u64,
    pub etag: String,
    pub file_id: String,
    /// Shared with this user by someone else: not theirs, so not imported.
    pub shared_with_me: bool,
    /// A checksum Nextcloud keeps for the file, as `SHA1:<hex>` or `MD5:<hex>`; only there when
    /// the client that uploaded it sent one.
    pub checksum: Option<String>,
    /// Unix ms.
    pub modified: Option<i64>,
    /// When the file was created, if the client that uploaded it told Nextcloud. Unix ms.
    pub created: Option<i64>,
}

impl NextcloudEntry {
    pub fn name(&self) -> &str {
        self.path.last().map_or("", String::as_str)
    }
}

/// The signed-in user's files over WebDAV (`/remote.php/dav/files/<user id>/…`).
pub struct NextcloudClient {
    pub server: String,
    pub login_name: String,
    app_password: String,
    pub user_id: String,
    http: reqwest::Client,
}

const PROPFIND: &str = r#"<?xml version="1.0"?>
<d:propfind xmlns:d="DAV:" xmlns:oc="http://owncloud.org/ns" xmlns:nc="http://nextcloud.org/ns">
  <d:prop>
    <d:resourcetype/>
    <d:getcontentlength/>
    <d:getetag/>
    <oc:fileid/>
    <oc:size/>
    <oc:checksums/>
    <d:getlastmodified/>
    <nc:creation_time/>
    <nc:mount-type/>
  </d:prop>
</d:propfind>"#;

#[bunkerli_wire::exempt("Nextcloud import: the user's own Nextcloud server, not the Bunkerli server; sent its app password and WebDAV reads of the user's files there")]
impl NextcloudClient {
    pub fn new(server: &str, login_name: &str, app_password: &str, user_id: &str) -> Arc<NextcloudClient> {
        Arc::new(NextcloudClient { server: server.into(), login_name: login_name.into(), app_password: app_password.into(), user_id: user_id.into(), http: http() })
    }

    pub fn app_password(&self) -> &str {
        &self.app_password
    }

    fn auth(&self) -> String {
        basic(&self.login_name, &self.app_password)
    }

    /// The user id WebDAV paths use, which can differ from the name signed in with (an email).
    pub async fn fetch_user_id(login: &NextcloudLogin) -> Result<String, NextcloudError> {
        let url = format!("{}/ocs/v2.php/cloud/user?format=json", login.server);
        let request = http().get(&url).header(reqwest::header::AUTHORIZATION, basic(&login.login_name, &login.app_password)).header("OCS-APIRequest", "true");
        let body = send(request, &url, 200, "read the account").await?;
        parse_json(&body)?["ocs"]["data"]["id"].as_str().map(String::from).ok_or_else(|| NextcloudError::new("Nextcloud sent something unexpected."))
    }

    fn dav_url(&self, path: &[String], folder: bool) -> String {
        let joined: Vec<String> = path.iter().map(|s| encode_component(s)).collect();
        format!("{}/remote.php/dav/files/{}/{}{}", self.server, encode_component(&self.user_id), joined.join("/"), if folder && !path.is_empty() { "/" } else { "" })
    }

    fn propfind(&self, url: &str, depth: &str) -> reqwest::RequestBuilder {
        self.http
            .request(reqwest::Method::from_bytes(b"PROPFIND").unwrap(), url)
            .header(reqwest::header::AUTHORIZATION, self.auth())
            .header("Depth", depth)
            .header(reqwest::header::CONTENT_TYPE, "application/xml; charset=utf-8")
            .body(PROPFIND)
    }

    /// What is directly inside `folder`, folders first, then by name.
    pub async fn list(&self, folder: &[String]) -> Result<Vec<NextcloudEntry>, NextcloudError> {
        let url = self.dav_url(folder, true);
        let label = if folder.is_empty() { "Files".to_string() } else { folder.join("/") };
        let body = send(self.propfind(&url, "1"), &url, 207, &format!("list “{label}”")).await?;
        let mut entries: Vec<NextcloudEntry> = self.entries(&body).into_iter().filter(|e| e.path.len() > folder.len()).collect();
        entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name().to_lowercase().cmp(&b.name().to_lowercase())));
        Ok(entries)
    }

    /// The file at `path` as Nextcloud has it now, or none if it is gone.
    pub async fn stat(&self, path: &[String]) -> Result<Option<NextcloudEntry>, NextcloudError> {
        let url = self.dav_url(path, false);
        match send(self.propfind(&url, "0"), &url, 207, &format!("look at “{}”", path.join("/"))).await {
            Ok(body) => Ok(self.entries(&body).into_iter().find(|e| e.path == path)),
            Err(e) if e.status == Some(404) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn entries(&self, body: &str) -> Vec<NextcloudEntry> {
        parse_multistatus(body)
            .into_iter()
            .filter_map(|r| {
                let path = self.path_of(&r.href)?;
                let prop = r.propstats.into_iter().find(|s| s.status.contains(" 200 "))?;
                let text = |ns: &[u8], name: &str| prop.props.iter().find(|(n, l, _)| n == ns && l == name).map(|(_, _, v)| v.trim().to_string()).unwrap_or_default();
                let mount_type = text(NC, "mount-type");
                Some(NextcloudEntry {
                    path,
                    is_dir: prop.collection,
                    size: (if prop.collection { text(OC, "size") } else { text(DAV, "getcontentlength") }).parse().unwrap_or(0),
                    etag: text(DAV, "getetag").replace('"', ""),
                    file_id: text(OC, "fileid"),
                    shared_with_me: mount_type == "shared" || mount_type == "federated",
                    checksum: strongest_checksum(&text(OC, "checksums")),
                    modified: http_date(&text(DAV, "getlastmodified")),
                    created: text(NC, "creation_time").parse::<i64>().ok().filter(|s| *s > 0).map(|s| s * 1000),
                })
            })
            .collect()
    }

    /// The path below the user's root that a WebDAV href names, or none if it isn't under it.
    fn path_of(&self, href: &str) -> Option<Vec<String>> {
        let path = href.split_once("://").map_or(href, |(_, rest)| rest.find('/').map_or("", |i| &rest[i..]));
        let path = path.split(['?', '#']).next().unwrap_or("");
        let segments: Vec<String> = path.split('/').filter(|s| !s.is_empty()).map(decode_component).collect();
        (0..segments.len().saturating_sub(3))
            .find(|&i| segments[i] == "remote.php" && segments[i + 1] == "dav" && segments[i + 2] == "files" && segments[i + 3] == self.user_id)
            .map(|i| segments[i + 4..].to_vec())
    }

    /// Downloads `path` to `target` through a `.part` neighbour renamed into place when complete,
    /// and returns the etag of the version that came. When that is `expected`'s version, the file
    /// is checked against its size and checksum. `on_bytes` hears the bytes received a few times
    /// a second. Cancelling drops the connection at once.
    pub async fn download(&self, path: &[String], target: &Path, expected: &NextcloudEntry, cancel: &CancelToken, on_bytes: &(dyn Fn(u64) + Send + Sync)) -> Result<String, NextcloudError> {
        if cancel.is_cancelled() {
            return Err(NextcloudError::cancelled());
        }
        let part = part_of(target);
        let result = tokio::select! {
            r = self.fetch(path, target, &part, expected, on_bytes) => r,
            _ = cancel.cancelled() => Err(NextcloudError::cancelled()),
        };
        if result.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        if cancel.is_cancelled() {
            return Err(NextcloudError::cancelled());
        }
        result
    }

    async fn fetch(&self, path: &[String], target: &Path, part: &Path, expected: &NextcloudEntry, on_bytes: &(dyn Fn(u64) + Send + Sync)) -> Result<String, NextcloudError> {
        let (host, where_) = (host_of(&self.server), path.join("/"));
        let stalled = || NextcloudError::network(format!("{host} stopped sending “{where_}”."));
        let request = self.http.get(self.dav_url(path, false)).header(reqwest::header::AUTHORIZATION, self.auth());
        let mut response = tokio::time::timeout(IDLE_TIMEOUT, request.send()).await.map_err(|_| stalled())?.map_err(|e| broken(&host, &e))?;
        let status = response.status().as_u16();
        if status != 200 {
            return Err(NextcloudError::status(format!("Nextcloud answered {status} for “{where_}”."), status));
        }
        let etag = response.headers().get(reqwest::header::ETAG).and_then(|v| v.to_str().ok()).map(|v| v.replace('"', "")).unwrap_or_else(|| expected.etag.clone());
        let same = etag == expected.etag;
        let mut hasher = if same { Hasher::for_checksum(expected.checksum.as_deref()) } else { None };
        let io = |e: std::io::Error| NextcloudError::new(format!("Couldn’t save “{where_}”: {e}"));
        let mut file = std::io::BufWriter::new(std::fs::File::create(part).map_err(io)?);
        let (mut received, mut unreported, mut last_report) = (0u64, 0u64, Instant::now());
        // A connection that died while the app was suspended or the device slept can stay silent
        // instead of failing; after this long with no data it is given up and retried.
        while let Some(piece) = tokio::time::timeout(IDLE_TIMEOUT, response.chunk()).await.map_err(|_| stalled())?.map_err(|e| broken(&host, &e))? {
            file.write_all(&piece).map_err(io)?;
            if let Some(h) = hasher.as_mut() {
                h.update(&piece);
            }
            received += piece.len() as u64;
            unreported += piece.len() as u64;
            if last_report.elapsed() >= Duration::from_millis(200) {
                on_bytes(std::mem::take(&mut unreported));
                last_report = Instant::now();
            }
        }
        if unreported > 0 {
            on_bytes(unreported);
        }
        file.into_inner().map_err(|e| io(e.into_error()))?.sync_all().map_err(io)?;
        if same && received != expected.size {
            return Err(NextcloudError::network(format!("“{where_}” came with {received} bytes instead of {}.", expected.size)));
        }
        if let (Some(h), Some(checksum)) = (hasher, expected.checksum.as_deref()) {
            if h.hex() != checksum[checksum.find(':').unwrap() + 1..] {
                return Err(NextcloudError::new(format!("“{where_}” did not match its checksum.")));
            }
        }
        std::fs::rename(part, target).map_err(io)?;
        Ok(etag)
    }

    /// Revokes this app password in Nextcloud (disconnecting).
    pub async fn revoke(&self) -> Result<(), NextcloudError> {
        let url = format!("{}/ocs/v2.php/core/apppassword", self.server);
        let request = self.http.delete(&url).header(reqwest::header::AUTHORIZATION, self.auth()).header("OCS-APIRequest", "true");
        send(request, &url, 200, "revoke Bunkerli Drive’s access").await.map(|_| ())
    }
}

pub fn part_of(target: &Path) -> std::path::PathBuf {
    let mut name = target.as_os_str().to_owned();
    name.push(".part");
    name.into()
}

fn basic(user: &str, password: &str) -> String {
    format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{user}:{password}")))
}

/// The strongest of Nextcloud's `ALGO:hex` checksums that can be checked here.
pub fn strongest_checksum(all: &str) -> Option<String> {
    let parts: Vec<&str> = all.split_whitespace().collect();
    ["SHA1", "MD5"].iter().find_map(|algorithm| {
        parts.iter().find_map(|part| {
            let colon = part.find(':').filter(|&c| c > 0 && c + 1 < part.len())?;
            (part[..colon].to_uppercase() == *algorithm).then(|| format!("{algorithm}:{}", part[colon + 1..].to_lowercase()))
        })
    })
}

enum Hasher {
    Sha1(Sha1),
    Md5(Md5),
}

impl Hasher {
    fn for_checksum(checksum: Option<&str>) -> Option<Hasher> {
        match checksum?.split(':').next()? {
            "SHA1" => Some(Hasher::Sha1(Sha1::new())),
            "MD5" => Some(Hasher::Md5(Md5::new())),
            _ => None,
        }
    }

    fn update(&mut self, bytes: &[u8]) {
        match self {
            Hasher::Sha1(h) => h.update(bytes),
            Hasher::Md5(h) => h.update(bytes),
        }
    }

    fn hex(self) -> String {
        match self {
            Hasher::Sha1(h) => hex::encode(h.finalize()),
            Hasher::Md5(h) => hex::encode(h.finalize()),
        }
    }
}

/// Whether `file` has the content `checksum` (`SHA1:<hex>` or `MD5:<hex>`) describes; true when
/// there is no checksum to go by.
pub fn matches_checksum(file: &Path, checksum: Option<&str>) -> std::io::Result<bool> {
    let Some(mut hasher) = Hasher::for_checksum(checksum) else { return Ok(true) };
    let mut f = std::fs::File::open(file)?;
    let mut buffer = vec![0u8; 1 << 16];
    loop {
        let n = std::io::Read::read(&mut f, &mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    let checksum = checksum.unwrap();
    Ok(hasher.hex() == checksum[checksum.find(':').unwrap() + 1..])
}

fn http_date(value: &str) -> Option<i64> {
    (!value.is_empty()).then(|| chrono::DateTime::parse_from_rfc2822(value).ok().map(|t| t.timestamp_millis())).flatten()
}

/// Dart's `Uri.encodeComponent`.
pub fn encode_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn encode_query(s: &str) -> String {
    encode_component(s).replace("%20", "+")
}

pub(crate) fn decode_component(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Some(b) = std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

struct PropStat {
    status: String,
    collection: bool,
    /// (namespace, local name, text)
    props: Vec<(Vec<u8>, String, String)>,
}

struct DavResponse {
    href: String,
    propstats: Vec<PropStat>,
}

/// The responses of a WebDAV multistatus body.
fn parse_multistatus(body: &str) -> Vec<DavResponse> {
    let mut reader = quick_xml::NsReader::from_str(body);
    let mut stack: Vec<(Vec<u8>, String)> = Vec::new();
    let mut out = Vec::new();
    let mut current: Option<DavResponse> = None;
    let is = |e: &(Vec<u8>, String), ns: &[u8], name: &str| e.0 == ns && e.1 == name;
    // Text arrives in pieces split at every entity reference; a run is unescaped as one piece.
    let mut run = String::new();
    loop {
        let (ns, event) = match reader.read_resolved_event() {
            Ok(r) => r,
            Err(e) => {
                log::warn!("could not read a Nextcloud listing: {e}");
                break;
            }
        };
        match &event {
            Event::Text(t) => {
                run.push_str(t);
                continue;
            }
            Event::GeneralRef(r) => {
                run.push('&');
                run.push_str(r);
                run.push(';');
                continue;
            }
            _ if !run.is_empty() => {
                let text = quick_xml::escape::unescape(&run).map(|c| c.into_owned()).unwrap_or_default();
                run.clear();
                if let (Some(top), Some(r)) = (stack.last(), current.as_mut()) {
                    let parent = stack.len().checked_sub(2).map(|i| &stack[i]);
                    if is(top, DAV, "href") && parent.is_some_and(|p| is(p, DAV, "response")) {
                        r.href.push_str(&text);
                    } else if let Some(ps) = r.propstats.last_mut() {
                        if is(top, DAV, "status") && parent.is_some_and(|p| is(p, DAV, "propstat")) {
                            ps.status.push_str(&text);
                        } else if stack.iter().rposition(|e| is(e, DAV, "prop")).is_some_and(|i| i + 1 < stack.len()) {
                            if let Some(prop) = ps.props.last_mut() {
                                if !prop.2.trim().is_empty() && !text.trim().is_empty() {
                                    prop.2.push(' ');
                                }
                                prop.2.push_str(&text);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        let namespace = |ns: &ResolveResult| match ns {
            ResolveResult::Bound(n) => n.as_ref().as_bytes().to_vec(),
            _ => Vec::new(),
        };
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let element = (namespace(&ns), e.local_name().as_ref().to_owned());
                let empty = matches!(event, Event::Empty(_));
                if is(&element, DAV, "response") {
                    current = Some(DavResponse { href: String::new(), propstats: Vec::new() });
                } else if let Some(r) = current.as_mut() {
                    if is(&element, DAV, "propstat") {
                        r.propstats.push(PropStat { status: String::new(), collection: false, props: Vec::new() });
                    } else if let (Some(parent), Some(ps)) = (stack.last(), r.propstats.last_mut()) {
                        if is(parent, DAV, "prop") {
                            ps.props.push((element.0.clone(), element.1.clone(), String::new()));
                        } else if is(parent, DAV, "resourcetype") && is(&element, DAV, "collection") {
                            ps.collection = true;
                        }
                    }
                }
                if !empty {
                    stack.push(element);
                } else if is(&element, DAV, "response") {
                    out.extend(current.take());
                }
            }
            Event::End(_) => {
                if let Some(element) = stack.pop() {
                    if is(&element, DAV, "response") {
                        out.extend(current.take());
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servers_and_names_are_written_as_nextcloud_expects() {
        assert_eq!(normalize_server(" cloud.example.com/// "), "https://cloud.example.com");
        assert_eq!(normalize_server("http://h:8080/"), "http://h:8080");
        assert_eq!(encode_component("a b/ü&"), "a%20b%2F%C3%BC%26");
        assert_eq!(decode_component("a%20b%2F%C3%BC%26"), "a b/ü&");
        assert_eq!(strongest_checksum("MD5:ABC SHA1:DEF ADLER32:1"), Some("SHA1:def".into()));
        assert_eq!(strongest_checksum("md5:abc"), Some("MD5:abc".into()));
        assert_eq!(strongest_checksum(""), None);
        assert_eq!(http_date("Tue, 15 Nov 1994 08:12:31 GMT"), Some(784_887_151_000));
    }

    #[test]
    fn a_listing_is_read_with_its_namespaces() {
        let client = NextcloudClient::new("https://h", "me@example.com", "pw", "me");
        let body = r#"<?xml version="1.0"?>
<d:multistatus xmlns:d="DAV:" xmlns:s="http://sabredav.org/ns" xmlns:oc="http://owncloud.org/ns" xmlns:nc="http://nextcloud.org/ns">
 <d:response><d:href>/remote.php/dav/files/me/Photos/</d:href>
  <d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype><d:getetag>"e0"</d:getetag><oc:fileid>1</oc:fileid><oc:size>30</oc:size></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat>
  <d:propstat><d:prop><d:getcontentlength/></d:prop><d:status>HTTP/1.1 404 Not Found</d:status></d:propstat>
 </d:response>
 <d:response><d:href>/remote.php/dav/files/me/Photos/a%20b.jpg</d:href>
  <d:propstat><d:prop><d:resourcetype/><d:getcontentlength>30</d:getcontentlength><d:getetag>&quot;e1&quot;</d:getetag><oc:fileid>2</oc:fileid>
   <oc:checksums><oc:checksum>SHA1:AA MD5:BB</oc:checksum></oc:checksums><d:getlastmodified>Tue, 15 Nov 1994 08:12:31 GMT</d:getlastmodified><nc:creation_time>100</nc:creation_time></d:prop>
   <d:status>HTTP/1.1 200 OK</d:status></d:propstat>
 </d:response>
 <d:response><d:href>/remote.php/dav/files/me/Photos/From%20Ann/</d:href>
  <d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype><nc:mount-type>shared</nc:mount-type></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat>
 </d:response>
</d:multistatus>"#;
        let entries = client.entries(body);
        assert_eq!(entries.len(), 3);
        assert_eq!((entries[0].path.clone(), entries[0].is_dir, entries[0].size, entries[0].etag.as_str()), (vec!["Photos".to_string()], true, 30, "e0"));
        let file = &entries[1];
        assert_eq!(file.path, ["Photos", "a b.jpg"]);
        assert_eq!((file.is_dir, file.size, file.etag.as_str(), file.file_id.as_str()), (false, 30, "e1", "2"));
        assert_eq!(file.checksum.as_deref(), Some("SHA1:aa"));
        assert_eq!((file.modified, file.created), (Some(784_887_151_000), Some(100_000)));
        assert!(entries[2].shared_with_me && entries[2].is_dir);
    }
}
