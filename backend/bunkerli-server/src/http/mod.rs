//! The HTTP API: the .NET server's routes, status codes and JSON, so clients cannot tell them apart.

pub mod api;
pub mod limits;
pub mod web;

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Instant;

use anyhow::Result;
use axum::Router;
use axum::body::Body;
use axum::extract::{ConnectInfo, FromRequest, RawPathParams, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use futures_util::FutureExt;
use http_body::{Frame, SizeHint};
use http_body_util::BodyExt;
use ipnet::IpNet;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::accounts::{Accounts, InviteGate, UserRecord};
use crate::blobs::BlobStore;
use crate::commits::CommitLog;
use crate::config::{AccountOptions, Config, HostingOptions, StorageOptions};
use crate::deletions::Deletions;
use crate::egress::DailyBudget;
use crate::leases::Leases;
use crate::pointers::Pointers;
use crate::shares::Shares;
use crate::storage::Stores;
use crate::usage::Usage;
use limits::{Limit, RateLimits};

pub const JSON_BODY_LIMIT: u64 = 2 * 1024 * 1024;
pub const HEALTH_PATH: &str = "/healthz";

pub struct App {
    pub storage: StorageOptions,
    pub account_options: AccountOptions,
    pub hosting: HostingOptions,
    pub trusted: Vec<IpNet>,
    pub allowed_hosts: Vec<String>,
    pub web_root: Option<PathBuf>,
    pub blobs: Arc<BlobStore>,
    pub commits: Arc<CommitLog>,
    pub pointers: Arc<dyn Pointers>,
    pub deletions: Arc<dyn Deletions>,
    pub accounts: Arc<Accounts>,
    pub invites: InviteGate,
    pub usage: Arc<Usage>,
    pub budget: Arc<DailyBudget>,
    pub shares: Arc<Shares>,
    pub leases: Arc<Leases>,
    pub limits: RateLimits,
}

pub type AppState = Arc<App>;

impl App {
    pub fn new(config: &Config, clock: crate::time::Clock) -> Result<Self> {
        let storage = config.storage();
        let account_options = config.accounts();
        let hosting = config.hosting();
        std::fs::create_dir_all(&storage.blob_root)?;
        let stores = Stores::open(&storage, clock.clone())?;
        let db = stores.db.clone();
        let trusted = hosting
            .trusted_proxies
            .split(',')
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .map(|e| -> Result<IpNet> { Ok(if e.contains('/') { e.parse()? } else { IpNet::from(e.parse::<IpAddr>()?) }) })
            .collect::<Result<Vec<IpNet>>>()?;
        let allowed_hosts = hosting
            .allowed_hosts
            .split(';')
            .map(|h| h.trim().to_ascii_lowercase())
            .filter(|h| !h.is_empty())
            .collect();
        let web_root = config.get("Web:Root").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("wwwroot"));
        let web_root = web_root.is_dir().then(|| std::fs::canonicalize(&web_root).unwrap_or(web_root));
        let usage = Arc::new(Usage::new(db.clone(), clock.clone()));
        Ok(Self {
            blobs: BlobStore::new(&storage, clock.clone(), stores.pack_indexes.clone()),
            commits: Arc::new(CommitLog::new(stores.commits.clone(), clock.clone())),
            pointers: stores.pointers.clone(),
            deletions: stores.deletions.clone(),
            accounts: Arc::new(Accounts::new(db.clone(), account_options.clone(), stores.local_root.as_deref(), clock.clone())?),
            invites: InviteGate::new(&account_options)?,
            usage: usage.clone(),
            budget: Arc::new(DailyBudget::new(db.clone(), clock.clone(), config.daily_traffic())),
            shares: Arc::new(Shares::new(db.clone(), storage.blob_root.clone(), clock.clone(), usage)),
            leases: Arc::new(Leases::new(db.clone(), clock)),
            limits: RateLimits::new(config.rate_limits()),
            storage,
            account_options,
            hosting,
            trusted,
            allowed_hosts,
            web_root,
        })
    }
}

/// Error responses carrying a machine-readable `code` beside the message, as RFC 9457 problems.
pub fn problem(status: StatusCode, code: Option<&str>, detail: &str) -> Response {
    let (kind, title) = match status.as_u16() {
        400 => ("https://tools.ietf.org/html/rfc9110#section-15.5.1", "Bad Request"),
        401 => ("https://tools.ietf.org/html/rfc9110#section-15.5.2", "Unauthorized"),
        403 => ("https://tools.ietf.org/html/rfc9110#section-15.5.4", "Forbidden"),
        404 => ("https://tools.ietf.org/html/rfc9110#section-15.5.5", "Not Found"),
        405 => ("https://tools.ietf.org/html/rfc9110#section-15.5.6", "Method Not Allowed"),
        409 => ("https://tools.ietf.org/html/rfc9110#section-15.5.10", "Conflict"),
        415 => ("https://tools.ietf.org/html/rfc9110#section-15.5.16", "Unsupported Media Type"),
        500 => ("https://tools.ietf.org/html/rfc9110#section-15.6.1", "An error occurred while processing your request."),
        _ => ("", ""),
    };
    let mut body = serde_json::Map::new();
    if !kind.is_empty() {
        body.insert("type".into(), kind.into());
        body.insert("title".into(), title.into());
    }
    body.insert("status".into(), status.as_u16().into());
    body.insert("detail".into(), detail.into());
    if let Some(code) = code {
        body.insert("code".into(), code.into());
    }
    let mut response = (status, serde_json::to_vec(&body).unwrap_or_default()).into_response();
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/problem+json"));
    response
}

pub fn coded(status: u16, code: &str, detail: &str) -> Response {
    problem(StatusCode::from_u16(status).unwrap(), Some(code), detail)
}

pub fn plain(status: u16, detail: &str) -> Response {
    problem(StatusCode::from_u16(status).unwrap(), None, detail)
}

pub fn json(status: u16, value: &impl Serialize) -> Response {
    let mut response = (StatusCode::from_u16(status).unwrap(), serde_json::to_vec(value).unwrap_or_default()).into_response();
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json; charset=utf-8"));
    response
}

pub fn empty(status: u16) -> Response {
    StatusCode::from_u16(status).unwrap().into_response()
}

pub fn created(location: &str, body: Option<&impl Serialize>) -> Response {
    let mut response = match body {
        Some(body) => json(201, body),
        None => empty(201),
    };
    if let Ok(value) = HeaderValue::from_str(location) {
        response.headers_mut().insert(header::LOCATION, value);
    }
    response
}

pub fn bad_request() -> Response {
    coded(400, "bad_request", "The request could not be read.")
}

pub fn too_large() -> Response {
    coded(413, "payload_too_large", "The request body is too large.")
}

pub fn storage_limit() -> Response {
    coded(507, "storage_limit_exceeded", "This account has used all of its storage.")
}

pub fn server_full() -> Response {
    coded(507, "server_storage_full", "The server is out of storage space.")
}

/// The disk (or the database's disk) under the server is full: ENOSPC, EDQUOT or SQLite's FULL.
fn disk_full(e: &anyhow::Error) -> bool {
    e.chain().any(|cause| {
        if let Some(io) = cause.downcast_ref::<std::io::Error>() {
            return matches!(io.kind(), std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded);
        }
        if let Some(sql) = cause.downcast_ref::<rusqlite::Error>() {
            return sql.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull);
        }
        false
    })
}

pub fn traffic_limit() -> Response {
    coded(429, "traffic_limit_exceeded", "This account has used all of its traffic for this month.")
}

/// A handler's early return: a response to send as it is, or an internal error.
pub struct ApiError(Response);

impl From<Response> for ApiError {
    fn from(response: Response) -> Self {
        Self(response)
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        if disk_full(&e) {
            tracing::error!(error = %format!("{e:#}"), "server out of storage space");
            return Self(server_full());
        }
        tracing::error!(error = %format!("{e:#}"), "request failed");
        Self(coded(500, "internal_error", "Something went wrong on the server."))
    }
}

impl From<tokio::task::JoinError> for ApiError {
    fn from(e: tokio::task::JoinError) -> Self {
        anyhow::Error::from(e).into()
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        self.0
    }
}

pub type Res = Result<Response, ApiError>;

/// Runs blocking store work on the blocking pool.
pub async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T, ApiError> {
    Ok(tokio::task::spawn_blocking(work).await??)
}

/// The body limit a route raised the default to.
#[derive(Clone, Copy)]
pub struct BodyLimit(pub u64);

fn body_limit(request: &Request) -> u64 {
    request.extensions().get::<BodyLimit>().map_or(JSON_BODY_LIMIT, |l| l.0)
}

/// The request body, whole, within the route's limit.
pub async fn read_body(request: Request) -> Result<Bytes, ApiError> {
    let limit = body_limit(&request);
    if content_length(request.headers()).is_some_and(|l| l > limit) {
        drain(request.into_body()).await;
        return Err(too_large().into());
    }
    let mut body = request.into_body();
    let mut out = Vec::new();
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|_| bad_request())?;
        if let Ok(data) = frame.into_data() {
            if out.len() as u64 + data.len() as u64 > limit {
                return Err(too_large().into());
            }
            out.extend_from_slice(&data);
        }
    }
    Ok(Bytes::from(out))
}

pub fn content_length(headers: &HeaderMap) -> Option<u64> {
    headers.get(header::CONTENT_LENGTH)?.to_str().ok()?.parse().ok()
}

/// A JSON body, read as ASP.NET binds one: 415 without a JSON content type, 400 when unreadable.
pub struct Json<T>(pub T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequest<S> for Json<T> {
    type Rejection = ApiError;

    async fn from_request(request: Request, _: &S) -> Result<Self, ApiError> {
        let is_json = request
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| {
                let mime = v.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
                mime == "application/json" || mime.ends_with("+json")
            });
        if !is_json {
            return Err(empty(415).into());
        }
        let bytes = read_body(request).await?;
        match serde_json::from_slice::<Option<T>>(&bytes) {
            Ok(Some(value)) => Ok(Json(value)),
            _ => Err(bad_request().into()),
        }
    }
}

/// The signed-in account and the token it used.
#[derive(Clone)]
pub struct AuthUser {
    pub user: Arc<UserRecord>,
    pub token: String,
}

/// Where a request came from, after believing only trusted proxies' forwarding headers.
#[derive(Clone)]
pub struct Client {
    pub key: String,
    pub https: bool,
}

/// Requires a live session and, on a route with a `{vault_id}`, that it is the account's own vault.
pub async fn require_account(State(app): State<AppState>, params: RawPathParams, mut request: Request, next: Next) -> Res {
    let header = request.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).unwrap_or("");
    let token = (header.len() >= 7 && header[..7].eq_ignore_ascii_case("Bearer ")).then(|| header[7..].trim().to_string());
    let user = match token.as_deref().filter(|t| !t.is_empty()) {
        Some(token) => match app.accounts.authenticate_cached(token) {
            Some(user) => Some(user),
            None => {
                let (accounts, token) = (app.accounts.clone(), token.to_string());
                blocking(move || accounts.authenticate(&token)).await?
            }
        },
        None => None,
    };
    let Some(user) = user else {
        let mut response = coded(401, "unauthorized", "Sign in required.");
        response.headers_mut().insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        return Ok(response);
    };
    if let Some((_, vault)) = params.iter().find(|(k, _)| *k == "vault_id")
        && vault != user.id
    {
        return Ok(coded(403, "forbidden", "This vault belongs to another account."));
    }
    request.extensions_mut().insert(AuthUser { user, token: token.unwrap_or_default() });
    Ok(next.run(request).await)
}

/// Puts a route under one of the per-client limits.
pub async fn limit_as(State((app, limit)): State<(AppState, Limit)>, request: Request, next: Next) -> Res {
    let client = request.extensions().get::<Client>().map(|c| c.key.clone()).unwrap_or_else(|| "unknown".into());
    match app.limits.acquire(limit, &client).await {
        Ok(_permits) => Ok(next.run(request).await),
        Err(refusal) => Ok(rate_limited(&request, &client, refusal.0)),
    }
}

fn rate_limited(request: &Request, client: &str, retry: std::time::Duration) -> Response {
    tracing::warn!(method = %request.method(), path = %request.uri().path(), client = %client, "rate limited");
    let mut response = coded(429, "rate_limited", "Too many requests. Wait a moment and try again.");
    let seconds = (retry.as_secs_f64().ceil() as u64).max(1);
    response.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from(seconds));
    response
}

/// Raises the body limit for a route (blob uploads).
pub async fn body_up_to(State(bytes): State<u64>, mut request: Request, next: Next) -> Response {
    request.extensions_mut().insert(BodyLimit(bytes));
    next.run(request).await
}

/// The address a request is limited by; an IPv6 client counts by its /64.
fn client_key(address: IpAddr) -> String {
    match address {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => v4.to_string(),
            None => {
                let mut octets = v6.octets();
                octets[8..].fill(0);
                std::net::Ipv6Addr::from(octets).to_string()
            }
        },
    }
}

fn host_allowed(allowed_hosts: &[String], headers: &HeaderMap) -> bool {
    if allowed_hosts.iter().any(|h| h == "*") {
        return true;
    }
    let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else { return true };
    let host = host.trim().to_ascii_lowercase();
    if host.is_empty() {
        return true;
    }
    let name = if host.starts_with('[') {
        host.split(']').next().map(|h| format!("{h}]")).unwrap_or(host.clone())
    } else {
        host.rsplit_once(':').map_or(host.clone(), |(h, _)| h.to_string())
    };
    allowed_hosts.iter().any(|allowed| match allowed.strip_prefix("*.") {
        Some(suffix) => name.ends_with(&format!(".{suffix}")),
        None => *allowed == name,
    })
}

/// The client address and scheme, taking `X-Forwarded-For`/`-Proto` only from trusted proxies.
fn forwarded(trusted: &[IpNet], forward_limit: usize, remote: IpAddr, headers: &HeaderMap) -> (IpAddr, bool) {
    let list = |name: &str| -> Vec<String> {
        headers
            .get_all(name)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(','))
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .collect()
    };
    let mut fors = list("x-forwarded-for");
    let mut protos = list("x-forwarded-proto");
    let mut address = remote;
    let mut https = false;
    let entries = fors.len().max(protos.len()).min(forward_limit);
    for _ in 0..entries {
        if !trusted.iter().any(|net| net.contains(&normalize(address))) {
            break;
        }
        if let Some(next) = fors.pop() {
            let Ok(parsed) = next.parse::<IpAddr>().or_else(|_| next.parse::<SocketAddr>().map(|s| s.ip())) else { break };
            address = parsed;
        }
        if let Some(proto) = protos.pop() {
            https = proto.eq_ignore_ascii_case("https");
        }
    }
    (address, https)
}

fn normalize(address: IpAddr) -> IpAddr {
    match address {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(address),
        v4 => v4,
    }
}

fn is_local_host(headers: &HeaderMap) -> bool {
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
    let name = host.rsplit_once(':').map_or(host.as_str(), |(h, p)| if p.contains(']') { host.as_str() } else { h });
    matches!(name, "localhost" | "127.0.0.1" | "[::1]")
}

/// Everything in front of the routes, in the .NET server's order: host filter, security headers on
/// every response, panics as 500 problems, the daily egress budget, forwarded headers, the JSON size
/// check, HTTPS-only with HSTS (plain HTTP is fine when the client addresses the server as
/// localhost), the request log, and the global token bucket.
pub async fn front(State(app): State<AppState>, mut request: Request, next: Next) -> Response {
    if !host_allowed(&app.allowed_hosts, request.headers()) {
        return (StatusCode::BAD_REQUEST, "Invalid Hostname").into_response();
    }
    let path = request.uri().path().to_string();
    let method = request.method().clone();
    let started = Instant::now();
    let budgeted = path != HEALTH_PATH && path != "/health";

    let remote = request.extensions().get::<ConnectInfo<SocketAddr>>().map_or(IpAddr::from([127, 0, 0, 1]), |c| c.0.ip());
    let (address, https) = forwarded(&app.trusted, app.hosting.forward_limit, remote, request.headers());
    let client = Client { key: client_key(normalize(address)), https };
    request.extensions_mut().insert(client.clone());
    let local = is_local_host(request.headers());

    let response = std::panic::AssertUnwindSafe(inner(app.clone(), request, next, client.clone(), &path, local))
        .catch_unwind()
        .await
        .unwrap_or_else(|_| coded(500, "internal_error", "Something went wrong on the server."));

    let mut response = with_security_headers(response);
    if https && app.hosting.require_https && !local {
        response
            .headers_mut()
            .insert(header::STRICT_TRANSPORT_SECURITY, HeaderValue::from_static("max-age=31536000; includeSubDomains"));
    }
    tracing::info!(target: "bunkerli::request", "{} {} {} {}ms", method, path, response.status().as_u16(), started.elapsed().as_millis());
    if budgeted { budget_response(&app, &method, response) } else { response }
}

async fn inner(app: AppState, request: Request, next: Next, client: Client, path: &str, local: bool) -> Response {
    let json = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.to_ascii_lowercase().contains("json"));
    if json && content_length(request.headers()).is_some_and(|l| l > JSON_BODY_LIMIT) {
        drain(request.into_body()).await;
        return too_large();
    }
    if app.hosting.require_https && !client.https && !local && path != HEALTH_PATH && !path.starts_with("/healthz/") {
        return coded(403, "https_required", "Use HTTPS.");
    }
    if path != HEALTH_PATH
        && let Err(refusal) = app.limits.take_token(&client.key)
    {
        return rate_limited(&request, &client.key, refusal.0);
    }
    next.run(request).await
}

fn with_security_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    headers.insert("x-frame-options", HeaderValue::from_static("DENY"));
    headers.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    if !headers.contains_key(header::CONTENT_SECURITY_POLICY) {
        headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; frame-ancestors 'none'"));
    }
    headers.insert("cross-origin-resource-policy", HeaderValue::from_static("same-origin"));
    if !headers.contains_key(header::CACHE_CONTROL) {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}

/// Charges a response to the daily budget: all of a declared length up front (refused with 429
/// before anything is sent), otherwise frame by frame (the connection is cut when it runs out).
fn budget_response(app: &AppState, method: &Method, response: Response) -> Response {
    let length = if method == Method::HEAD { Some(0) } else { content_length(response.headers()) };
    let budget = app.budget.clone();
    match length {
        Some(length) => {
            if budget.reserve(length as i64, true) {
                response
            } else {
                drop(response);
                let mut refused = (StatusCode::TOO_MANY_REQUESTS, "Daily outgoing traffic limit reached. Try again after midnight UTC.")
                    .into_response();
                refused.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from(budget.retry_after()));
                with_security_headers(refused)
            }
        }
        None => {
            if !budget.reserve(0, true) {
                let mut refused = (StatusCode::TOO_MANY_REQUESTS, "Daily outgoing traffic limit reached. Try again after midnight UTC.")
                    .into_response();
                refused.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from(budget.retry_after()));
                return with_security_headers(refused);
            }
            let (parts, body) = response.into_parts();
            Response::from_parts(parts, Body::new(BudgetBody { inner: body, budget }))
        }
    }
}

struct BudgetBody {
    inner: Body,
    budget: Arc<DailyBudget>,
}

impl http_body::Body for BudgetBody {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, axum::Error>>> {
        match Pin::new(&mut self.inner).poll_frame(cx) {
            Poll::Ready(Some(Ok(frame))) => {
                if let Some(data) = frame.data_ref()
                    && !self.budget.reserve(data.len() as i64, false)
                {
                    return Poll::Ready(Some(Err(axum::Error::new(std::io::Error::other("daily traffic limit reached")))));
                }
                Poll::Ready(Some(Ok(frame)))
            }
            other => other,
        }
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
}

/// Route templates, so a request reaches its route the way ASP.NET matches it: literal segments
/// without case, and one trailing slash ignored. Parameter values are kept as sent.
const TEMPLATES: &[&str] = &[
    "/healthz", "/auth/salt", "/auth/register", "/auth/login", "/auth/recover", "/auth/recover/password", "/auth/logout",
    "/account", "/account/keys", "/account/password", "/account/recovery", "/account/mirrors", "/account/mirrors/{}", "/share/{}", "/share/{}/blob/{}",
    "/share/{}/contribute/{}", "/vault/{}/blob/exists", "/vault/{}/blob/headers", "/vault/{}/blob/read",
    "/vault/{}/blob/batch", "/vault/{}/blob/config", "/vault/{}/blob/delete", "/vault/{}/blob/{}",
    "/vault/{}/tree/{}", "/vault/{}/commit", "/vault/{}/head", "/vault/{}/heads", "/vault/{}/history",
    "/vault/{}/commits", "/vault/{}/rollback", "/vault/{}/index/{}", "/vault/{}/mirror/{}/lease",
    "/vault/{}/mirror/{}/release", "/vault/{}/leases/claim", "/vault/{}/leases/renew", "/vault/{}/leases/complete",
    "/vault/{}/leases/release", "/vault/{}/shares", "/vault/{}/shares/{}", "/vault/{}/shares/{}/inbox",
    "/vault/{}/shares/{}/inbox/ack",
];

pub fn canonical_path(path: &str) -> Option<String> {
    let trimmed = if path.len() > 1 { path.strip_suffix('/').unwrap_or(path) } else { path };
    let segments: Vec<&str> = trimmed.split('/').collect();
    for template in TEMPLATES {
        let parts: Vec<&str> = template.split('/').collect();
        if parts.len() != segments.len() {
            continue;
        }
        let matches = parts.iter().zip(&segments).all(|(t, s)| *t == "{}" && !s.is_empty() || t.eq_ignore_ascii_case(s));
        if matches {
            let rebuilt: Vec<&str> = parts.iter().zip(&segments).map(|(t, s)| if *t == "{}" { *s } else { *t }).collect();
            let rebuilt = rebuilt.join("/");
            return (rebuilt != path).then_some(rebuilt);
        }
    }
    None
}

/// Rewrites the request's path to its route's spelling (see [`TEMPLATES`]).
pub fn normalize_request<B>(request: &mut axum::http::Request<B>) {
    let Some(path) = canonical_path(request.uri().path()) else { return };
    let mut target = path;
    if let Some(query) = request.uri().query() {
        target.push('?');
        target.push_str(query);
    }
    if let Ok(uri) = target.parse() {
        *request.uri_mut() = uri;
    }
}

/// Reads and drops up to 8 MiB of a body being refused, so the client gets to read the answer.
pub async fn drain(body: Body) {
    let mut body = body;
    let mut read = 0usize;
    let drained = async {
        while let Some(Ok(frame)) = body.frame().await {
            if let Ok(data) = frame.into_data() {
                read += data.len();
                if read > 8 * 1024 * 1024 {
                    break;
                }
            }
        }
    };
    let _ = tokio::time::timeout(std::time::Duration::from_secs(5), drained).await;
}

pub fn router(app: AppState) -> Router {
    api::routes(app.clone())
        .fallback(web::fallback)
        .layer(axum::middleware::from_fn_with_state(app.clone(), front))
        .with_state(app)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (k, v) in pairs {
            map.append(axum::http::HeaderName::from_bytes(k.as_bytes()).unwrap(), HeaderValue::from_str(v).unwrap());
        }
        map
    }

    fn nets(list: &str) -> Vec<IpNet> {
        list.split(',').map(|n| n.parse().unwrap()).collect()
    }

    #[test]
    fn routes_match_without_case_and_with_one_trailing_slash() {
        assert_eq!(canonical_path("/Auth/Login/").as_deref(), Some("/auth/login"));
        assert_eq!(canonical_path("/auth/login"), None);
        assert_eq!(canonical_path("/VAULT/AbC/Blob/EXISTS").as_deref(), Some("/vault/AbC/blob/exists"));
        assert_eq!(canonical_path("/vault/AbC/blob/DeadBeef"), None);
        assert_eq!(canonical_path("/Vault/AbC/head/").as_deref(), Some("/vault/AbC/head"));
        assert_eq!(canonical_path("/photos/Deep-Link"), None);
        assert_eq!(canonical_path("/vault//head"), None);
    }

    #[test]
    fn hosts_are_filtered_like_aspnet() {
        let allowed = vec!["app.bunkerli.test".to_string(), "*.example.com".to_string()];
        assert!(host_allowed(&allowed, &headers(&[("host", "APP.bunkerli.test:443")])));
        assert!(host_allowed(&allowed, &headers(&[("host", "a.example.com")])));
        assert!(!host_allowed(&allowed, &headers(&[("host", "example.com")])));
        assert!(!host_allowed(&allowed, &headers(&[("host", "evil.test")])));
        assert!(host_allowed(&allowed, &headers(&[])));
        assert!(host_allowed(&["*".to_string()], &headers(&[("host", "anything")])));
    }

    #[test]
    fn forwarding_headers_are_believed_only_from_trusted_proxies() {
        let trusted = nets("127.0.0.0/8,10.0.0.0/8");
        let h = headers(&[("x-forwarded-for", "203.0.113.9"), ("x-forwarded-proto", "https")]);
        assert_eq!(forwarded(&trusted, 1, "10.1.2.3".parse().unwrap(), &h), ("203.0.113.9".parse().unwrap(), true));
        assert_eq!(forwarded(&trusted, 1, "198.51.100.1".parse().unwrap(), &h), ("198.51.100.1".parse().unwrap(), false));
        let spoofed = headers(&[("x-forwarded-for", "1.1.1.1, 203.0.113.9")]);
        assert_eq!(forwarded(&trusted, 1, "127.0.0.1".parse().unwrap(), &spoofed).0, "203.0.113.9".parse::<IpAddr>().unwrap());
        let proto_only = headers(&[("x-forwarded-proto", "https")]);
        assert_eq!(forwarded(&trusted, 1, "127.0.0.1".parse().unwrap(), &proto_only), ("127.0.0.1".parse().unwrap(), true));
        let mapped: IpAddr = "::ffff:10.0.0.5".parse().unwrap();
        assert!(forwarded(&trusted, 1, mapped, &h).1);
    }

    #[test]
    fn ipv6_clients_count_by_their_64() {
        assert_eq!(client_key("2001:db8:1:2:aaaa::1".parse().unwrap()), "2001:db8:1:2::");
        assert_eq!(client_key("::ffff:192.0.2.7".parse().unwrap()), "192.0.2.7");
        assert_eq!(client_key("192.0.2.7".parse().unwrap()), "192.0.2.7");
    }

    #[test]
    fn problems_carry_rfc_fields_and_a_code() {
        let response = coded(404, "missing", "Not here.");
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/problem+json");
        let response = coded(429, "rate_limited", "Slow down.");
        assert_eq!(response.status(), 429);
    }

    #[test]
    fn a_full_disk_is_507_server_storage_full() {
        let full = anyhow::Error::from(std::io::Error::from(std::io::ErrorKind::StorageFull)).context("writing a pack");
        assert_eq!(ApiError::from(full).0.status(), 507);
        let sqlite = rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_FULL), None);
        assert_eq!(ApiError::from(anyhow::Error::from(sqlite)).0.status(), 507);
        let other = anyhow::Error::from(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        assert_eq!(ApiError::from(other).0.status(), 500);
    }
}
