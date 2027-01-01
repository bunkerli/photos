use std::collections::HashSet;
use std::io::Read;
use std::sync::Arc;
use std::time::Instant;

use axum::Router;
use axum::body::Body;
use axum::extract::{Extension, Path, Query, Request, State};
use axum::http::{HeaderValue, header};
use axum::middleware::from_fn_with_state;
use axum::response::Response;
use axum::routing::{MethodRouter, get, post, put};
use base64::Engine;
use bytes::Bytes;
use http_body_util::BodyExt;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::limits::Limit;
use super::*;
use crate::accounts::{LoginResult, NewAccount, PasswordReset, RecoveryKeys, RecoveryResult, UserRecord};
use crate::blobs::{BatchResult, Blob, HEADER_BYTES, Quota, WriteResult, WriteStart};
use crate::commits::{CommitRecord, Outcome};
use crate::formats::{self, hash_bytes, hex_field};
use crate::leases::{ClaimOutcome, ConfigOutcome, LeaseOutcome, MirrorConfig};
use crate::pointers::{IndexPointer, SwapOutcome};
use crate::shares::{self, ContributeOutcome, PutOutcome, SharePut};

const MAX_EXISTS_BATCH: usize = 10_000;
const MAX_BATCH_BYTES: u64 = 64 * 1024 * 1024;
const MAX_BLOB_BYTES: u64 = 128 * 1024 * 1024;
const DEFAULT_HISTORY_LIMIT: i64 = 50;
const MAX_HISTORY_LIMIT: i64 = 500;

pub fn routes(app: AppState) -> Router<AppState> {
    let limited = |route: MethodRouter<AppState>, limit: Limit| route.layer(from_fn_with_state((app.clone(), limit), limit_as));
    let sized = |route: MethodRouter<AppState>, bytes: u64| route.layer(from_fn_with_state(bytes, body_up_to));
    let auth = from_fn_with_state(app.clone(), require_account);

    let public = Router::new()
        .route(HEALTH_PATH, get(|| async { ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], "ok") }))
        .route("/auth/salt", limited(post(post_salt), Limit::Salt))
        .route("/auth/register", limited(post(post_register), Limit::Register))
        .route("/auth/login", limited(post(post_login), Limit::Login))
        .route("/auth/recover", limited(post(post_recover), Limit::Login))
        .route("/auth/recover/password", limited(post(post_recover_password), Limit::Login))
        .route("/share/{share_id}", get(open_share))
        .route("/share/{share_id}/blob/{hash}", get(read_share_blob))
        .route(
            "/share/{share_id}/contribute/{hash}",
            limited(sized(put(contribute), shares::MAX_CONTRIBUTION_BYTES as u64 + 1024), Limit::BlobWrite),
        );

    let signed_in = Router::new()
        .route("/auth/logout", post(post_logout))
        .route("/account", get(get_account))
        .route("/account/keys", get(get_keys))
        .route("/account/password", limited(post(post_password), Limit::Login))
        .route("/account/recovery", limited(put(put_recovery), Limit::Login))
        .route("/account/mirrors", get(list_mirrors))
        .route("/account/mirrors/{slot}", put(put_mirror).delete(delete_mirror))
        .route(
            "/vault/{vault_id}/blob/{hash}",
            limited(sized(put(put_blob), MAX_BLOB_BYTES), Limit::BlobWrite).get(get_blob).head(head_blob),
        )
        .route("/vault/{vault_id}/blob/exists", post(post_exists))
        .route("/vault/{vault_id}/blob/headers", sized(post(post_headers), 128 * 1024))
        .route("/vault/{vault_id}/blob/read", limited(sized(post(post_read), 128 * 1024), Limit::Batch))
        .route("/vault/{vault_id}/blob/batch", limited(sized(post(post_batch), MAX_BATCH_BYTES + 1024 * 1024), Limit::Batch))
        .route("/vault/{vault_id}/blob/config", get(get_config))
        .route("/vault/{vault_id}/blob/delete", sized(post(post_delete), 1024 * 1024))
        .route("/vault/{vault_id}/tree/{hash}", get(get_blob))
        .route("/vault/{vault_id}/commit", post(post_commit))
        .route("/vault/{vault_id}/head", get(get_head))
        .route("/vault/{vault_id}/heads", get(get_heads))
        .route("/vault/{vault_id}/history", get(get_history))
        .route("/vault/{vault_id}/commits", get(get_commits))
        .route("/vault/{vault_id}/rollback", post(post_rollback))
        .route("/vault/{vault_id}/index/{name}", get(get_index).put(put_index))
        .route("/vault/{vault_id}/mirror/{mirror_id}/lease", post(mirror_lease))
        .route("/vault/{vault_id}/mirror/{mirror_id}/release", post(mirror_release))
        .route("/vault/{vault_id}/leases/claim", post(lease_claim))
        .route("/vault/{vault_id}/leases/renew", post(lease_renew))
        .route("/vault/{vault_id}/leases/complete", post(lease_complete))
        .route("/vault/{vault_id}/leases/release", post(lease_release))
        .route("/vault/{vault_id}/shares", get(list_shares))
        .route("/vault/{vault_id}/shares/{share_id}", limited(sized(put(publish_share), 64 * 1024 * 1024), Limit::Batch).delete(delete_share))
        .route("/vault/{vault_id}/shares/{share_id}/inbox", get(share_inbox))
        .route("/vault/{vault_id}/shares/{share_id}/inbox/ack", sized(post(ack_inbox), 256 * 1024))
        .route_layer(auth);

    public.merge(signed_in)
}

fn invalid_vault() -> Response {
    plain(400, "Vault id may only contain letters, digits, '-' and '_' (1-128 characters).")
}

fn invalid_hash() -> Response {
    plain(400, "Hash must be a 64-character lowercase hex BLAKE3 digest.")
}

fn check_vault_hash(vault: &str, hash: &str) -> Result<[u8; 32], ApiError> {
    if !formats::is_vault_id(vault) {
        return Err(invalid_vault().into());
    }
    if !formats::is_hash(hash) {
        return Err(invalid_hash().into());
    }
    Ok(hash_bytes(hash))
}

fn hex(bytes: &[u8]) -> String {
    hex::encode(bytes)
}

// ---------------------------------------------------------------- accounts

#[derive(Deserialize, Default)]
#[serde(default)]
struct SaltRequest {
    username: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RegisterRequest {
    username: Option<String>,
    kdf_salt_hex: Option<String>,
    login_key_hex: Option<String>,
    public_key_hex: Option<String>,
    wrapped_private_key_hex: Option<String>,
    wrapped_vault_key_hex: Option<String>,
    invite_code: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct LoginRequest {
    username: Option<String>,
    login_key_hex: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ChangePasswordRequest {
    current_login_key_hex: Option<String>,
    new_login_key_hex: Option<String>,
    kdf_salt_hex: Option<String>,
    wrapped_private_key_hex: Option<String>,
    wrapped_vault_key_hex: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct SetRecoveryRequest {
    current_login_key_hex: Option<String>,
    recovery_login_key_hex: Option<String>,
    wrapped_private_key_hex: Option<String>,
    wrapped_vault_key_hex: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RecoverRequest {
    username: Option<String>,
    recovery_login_key_hex: Option<String>,
    new_login_key_hex: Option<String>,
    kdf_salt_hex: Option<String>,
    wrapped_private_key_hex: Option<String>,
    wrapped_vault_key_hex: Option<String>,
}

#[derive(Serialize)]
struct AccountKeys {
    id: String,
    username: String,
    kdf_salt_hex: String,
    public_key_hex: String,
    wrapped_private_key_hex: String,
    wrapped_vault_key_hex: String,
}

impl From<&UserRecord> for AccountKeys {
    fn from(u: &UserRecord) -> Self {
        Self {
            id: u.id.clone(),
            username: u.username.clone(),
            kdf_salt_hex: hex(&u.kdf_salt),
            public_key_hex: hex(&u.public_key),
            wrapped_private_key_hex: hex(&u.wrapped_private_key),
            wrapped_vault_key_hex: hex(&u.wrapped_vault_key),
        }
    }
}

#[derive(Serialize)]
struct WrappedKeys {
    wrapped_private_key_hex: String,
    wrapped_vault_key_hex: String,
}

#[derive(Serialize)]
struct AccountKeysWithRecovery {
    #[serde(flatten)]
    keys: AccountKeys,
    #[serde(skip_serializing_if = "Option::is_none")]
    recovery: Option<WrappedKeys>,
}

#[derive(Serialize)]
struct SessionResponse {
    token: String,
    expires_at: String,
    user: AccountKeys,
}

fn invalid_keys() -> Response {
    coded(400, "invalid_request", "A key or salt is not well-formed hex of the right length.")
}

async fn session(app: &AppState, user: UserRecord) -> Result<SessionResponse, ApiError> {
    let accounts = app.accounts.clone();
    let id = user.id.clone();
    let grant = blocking(move || accounts.create_session(&id)).await?;
    Ok(SessionResponse { token: grant.token, expires_at: crate::time::format_utc(grant.expires_at), user: AccountKeys::from(&user) })
}

async fn post_salt(State(app): State<AppState>, Json(request): Json<SaltRequest>) -> Res {
    let accounts = app.accounts.clone();
    let salt = blocking(move || accounts.kdf_salt(&request.username.unwrap_or_default())).await?;
    Ok(json(200, &json!({ "kdf_salt_hex": hex(&salt) })))
}

async fn post_register(State(app): State<AppState>, Json(request): Json<RegisterRequest>) -> Res {
    if !app.account_options.allow_registration {
        return Ok(coded(403, "registration_closed", "This server is not accepting new accounts."));
    }
    if !app.invites.accepts(request.invite_code.as_deref()) {
        return Ok(coded(403, "invalid_invite_code", "That invite code is not valid."));
    }
    let username = request.username.clone().unwrap_or_default();
    if !formats::is_username(&username) {
        return Ok(coded(400, "invalid_username", "Username must be 3-64 characters: letters, digits and . _ @ + -"));
    }
    let (Some(kdf_salt), Some(login_key), Some(public_key), Some(wrapped_private_key), Some(wrapped_vault_key)) = (
        hex_field(request.kdf_salt_hex.as_deref(), 16),
        hex_field(request.login_key_hex.as_deref(), 32),
        hex_field(request.public_key_hex.as_deref(), 32),
        hex_field(request.wrapped_private_key_hex.as_deref(), 72),
        hex_field(request.wrapped_vault_key_hex.as_deref(), 72),
    ) else {
        return Ok(invalid_keys());
    };
    let accounts = app.accounts.clone();
    let account = NewAccount { username, kdf_salt, login_key, public_key, wrapped_private_key, wrapped_vault_key };
    let Some(user) = blocking(move || accounts.register(account)).await? else {
        return Ok(coded(409, "username_taken", "That username is already taken."));
    };
    Ok(created("/account", Some(&session(&app, user).await?)))
}

async fn post_login(State(app): State<AppState>, Extension(client): Extension<Client>, Json(request): Json<LoginRequest>) -> Res {
    let username = request.username.unwrap_or_default();
    let Some(login_key) = hex_field(request.login_key_hex.as_deref(), 32).filter(|_| !username.is_empty()) else {
        return Ok(coded(400, "invalid_request", "username and login_key_hex are required."));
    };
    let accounts = app.accounts.clone();
    match blocking(move || accounts.login(&username, &login_key, &client.key)).await? {
        LoginResult::Success(user) => Ok(json(200, &session(&app, user).await?)),
        LoginResult::LockedOut => Ok(coded(429, "login_locked", "Too many failed attempts. Try again later.")),
        LoginResult::InvalidCredentials => Ok(coded(401, "invalid_credentials", "Wrong username or password.")),
    }
}

fn recovery_refused<T>(result: RecoveryResult<T>) -> Result<T, Response> {
    match result {
        RecoveryResult::Success(value) => Ok(value),
        RecoveryResult::LockedOut => Err(coded(429, "login_locked", "Too many failed attempts. Try again later.")),
        RecoveryResult::InvalidCredentials => Err(coded(401, "invalid_credentials", "Wrong username or recovery phrase.")),
    }
}

fn recovery_login(request: &RecoverRequest) -> Option<(String, Vec<u8>)> {
    let username = request.username.clone().unwrap_or_default();
    let key = hex_field(request.recovery_login_key_hex.as_deref(), 32)?;
    (!username.is_empty()).then_some((username, key))
}

/// The keys the recovery phrase wraps, for a client that proves it has the phrase.
async fn post_recover(State(app): State<AppState>, Extension(client): Extension<Client>, Json(request): Json<RecoverRequest>) -> Res {
    let Some((username, key)) = recovery_login(&request) else {
        return Ok(coded(400, "invalid_request", "username and recovery_login_key_hex are required."));
    };
    let accounts = app.accounts.clone();
    Ok(match recovery_refused(blocking(move || accounts.recovery_keys(&username, &key, &client.key)).await?) {
        Ok(keys) => json(
            200,
            &json!({ "wrapped_private_key_hex": hex(&keys.wrapped_private_key), "wrapped_vault_key_hex": hex(&keys.wrapped_vault_key) }),
        ),
        Err(refused) => refused,
    })
}

/// A new password set with the recovery phrase; signs in, and ends every other session.
async fn post_recover_password(State(app): State<AppState>, Extension(client): Extension<Client>, Json(request): Json<RecoverRequest>) -> Res {
    let Some((username, key)) = recovery_login(&request) else {
        return Ok(coded(400, "invalid_request", "username and recovery_login_key_hex are required."));
    };
    let (Some(login_key), Some(kdf_salt), Some(wrapped_private_key), Some(wrapped_vault_key)) = (
        hex_field(request.new_login_key_hex.as_deref(), 32),
        hex_field(request.kdf_salt_hex.as_deref(), 16),
        hex_field(request.wrapped_private_key_hex.as_deref(), 72),
        hex_field(request.wrapped_vault_key_hex.as_deref(), 72),
    ) else {
        return Ok(invalid_keys());
    };
    let accounts = app.accounts.clone();
    let reset = PasswordReset { login_key, kdf_salt, wrapped_private_key, wrapped_vault_key };
    match recovery_refused(blocking(move || accounts.reset_password(&username, &key, reset, &client.key)).await?) {
        Ok(user) => Ok(json(200, &session(&app, user).await?)),
        Err(refused) => Ok(refused),
    }
}

async fn post_logout(State(app): State<AppState>, Extension(auth): Extension<AuthUser>) -> Res {
    let accounts = app.accounts.clone();
    blocking(move || accounts.revoke_session(&auth.token)).await?;
    Ok(empty(204))
}

async fn get_account(State(app): State<AppState>, Extension(auth): Extension<AuthUser>) -> Res {
    let (usage, id) = (app.usage.clone(), auth.user.id.clone());
    let Some(u) = blocking(move || usage.get(&id)).await? else { return Ok(empty(404)) };
    let (accounts, id) = (app.accounts.clone(), auth.user.id.clone());
    let recovery_created_at = blocking(move || accounts.recovery_created_at(&id)).await?;
    Ok(json(
        200,
        &json!({
            "id": auth.user.id,
            "username": auth.user.username,
            "public_key_hex": hex(&auth.user.public_key),
            "recovery_created_at": recovery_created_at,
            "usage": {
                "storage_used_bytes": u.storage_used,
                "storage_limit_bytes": u.storage_limit,
                "traffic_in_bytes": u.traffic_in,
                "traffic_out_bytes": u.traffic_out,
                "traffic_limit_bytes": u.traffic_limit,
                "traffic_period_start": crate::time::format_utc(u.period_start),
                "traffic_period_end": crate::time::format_utc(u.period_end),
            }
        }),
    ))
}

/// The account's keys as the password wraps them and, when there is a recovery phrase, as that
/// wraps them. Devices keep this answer beside each mirror, where either then opens the vault.
async fn get_keys(State(app): State<AppState>, Extension(auth): Extension<AuthUser>) -> Res {
    let (accounts, id) = (app.accounts.clone(), auth.user.id.clone());
    let recovery = blocking(move || accounts.recovery_wrapped_keys(&id)).await?.map(|keys| WrappedKeys {
        wrapped_private_key_hex: hex(&keys.wrapped_private_key),
        wrapped_vault_key_hex: hex(&keys.wrapped_vault_key),
    });
    Ok(json(200, &AccountKeysWithRecovery { keys: AccountKeys::from(&*auth.user), recovery }))
}

async fn post_password(State(app): State<AppState>, Extension(auth): Extension<AuthUser>, Json(r): Json<ChangePasswordRequest>) -> Res {
    let (Some(current), Some(next), Some(salt), Some(private), Some(vault)) = (
        hex_field(r.current_login_key_hex.as_deref(), 32),
        hex_field(r.new_login_key_hex.as_deref(), 32),
        hex_field(r.kdf_salt_hex.as_deref(), 16),
        hex_field(r.wrapped_private_key_hex.as_deref(), 72),
        hex_field(r.wrapped_vault_key_hex.as_deref(), 72),
    ) else {
        return Ok(invalid_keys());
    };
    let accounts = app.accounts.clone();
    let changed =
        blocking(move || accounts.change_password(&auth.user.id, &current, &next, salt, private, vault, &auth.token)).await?;
    Ok(if changed { empty(204) } else { coded(403, "invalid_credentials", "The current password is wrong.") })
}

async fn put_recovery(State(app): State<AppState>, Extension(auth): Extension<AuthUser>, Json(r): Json<SetRecoveryRequest>) -> Res {
    let (Some(current), Some(recovery), Some(wrapped_private_key), Some(wrapped_vault_key)) = (
        hex_field(r.current_login_key_hex.as_deref(), 32),
        hex_field(r.recovery_login_key_hex.as_deref(), 32),
        hex_field(r.wrapped_private_key_hex.as_deref(), 72),
        hex_field(r.wrapped_vault_key_hex.as_deref(), 72),
    ) else {
        return Ok(invalid_keys());
    };
    let accounts = app.accounts.clone();
    let keys = RecoveryKeys { wrapped_private_key, wrapped_vault_key };
    let set = blocking(move || accounts.set_recovery(&auth.user.id, &current, &recovery, keys)).await?;
    Ok(if set { empty(204) } else { coded(403, "invalid_credentials", "The current password is wrong.") })
}

// ---------------------------------------------------------------- blobs

#[derive(Deserialize, Default)]
#[serde(default)]
struct HashesRequest {
    hashes: Option<Vec<String>>,
}

/// Streams a stored blob, charging its length to the account's traffic.
fn blob_response(blob: Blob) -> Response {
    let length = blob.len();
    let body = match blob {
        Blob::Bytes(bytes) => Body::from(bytes),
        Blob::File { file, .. } => Body::from_stream(tokio_util::io::ReaderStream::with_capacity(tokio::fs::File::from_std(file), 256 * 1024)),
    };
    let mut response = Response::new(body);
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    response.headers_mut().insert(header::CONTENT_LENGTH, HeaderValue::from(length));
    response
}

/// A loose blob of at most 1 MiB, read whole on the blocking thread that opened it, so sending it
/// takes no further trips to the blocking pool.
fn in_memory_if_small(blob: Option<Blob>) -> anyhow::Result<Option<Blob>> {
    Ok(match blob {
        Some(Blob::File { mut file, length }) if length <= 1024 * 1024 => {
            let mut bytes = Vec::with_capacity(length as usize);
            file.read_to_end(&mut bytes)?;
            Some(Blob::Bytes(bytes))
        }
        other => other,
    })
}

async fn traffic_exceeded(app: &AppState, user: &str) -> Result<Option<crate::usage::UsageSnapshot>, ApiError> {
    let (usage, id) = (app.usage.clone(), user.to_string());
    blocking(move || usage.get(&id)).await
}

async fn get_blob(State(app): State<AppState>, Path((vault, hash)): Path<(String, String)>) -> Res {
    let key = check_vault_hash(&vault, &hash)?;
    if traffic_exceeded(&app, &vault).await?.is_some_and(|s| s.traffic_exceeded()) {
        return Ok(traffic_limit());
    }
    let (blobs, v) = (app.blobs.clone(), vault.clone());
    let Some(blob) = blocking(move || in_memory_if_small(blobs.open(&v, &key)?)).await? else { return Ok(empty(404)) };
    app.usage.add_traffic(&vault, 0, blob.len() as i64);
    Ok(blob_response(blob))
}

async fn head_blob(State(app): State<AppState>, Path((vault, hash)): Path<(String, String)>) -> Res {
    if !formats::is_vault_id(&vault) || !formats::is_hash(&hash) {
        return Ok(empty(400));
    }
    let (blobs, key) = (app.blobs.clone(), hash_bytes(&hash));
    Ok(if blocking(move || blobs.exists(&vault, &key)).await? { empty(200) } else { empty(404) })
}

/// Streams an upload into a temp file (counting it as incoming traffic), then makes it durable and
/// visible once it matches its hash and fits the quota.
async fn receive_blob(app: &AppState, owner: &str, key: [u8; 32], request: Request, quota: bool) -> Result<WriteResult, ApiError> {
    let limit = request.extensions().get::<BodyLimit>().map_or(JSON_BODY_LIMIT, |l| l.0);
    if content_length(request.headers()).is_some_and(|l| l > limit) {
        drain(request.into_body()).await;
        return Err(too_large().into());
    }
    let (blobs, v) = (app.blobs.clone(), owner.to_string());
    let start = blocking(move || blobs.begin_write(&v, &key)).await?;
    let mut body = request.into_body();
    let mut received = 0u64;
    let result = async {
        let mut pending = match start {
            WriteStart::Exists => {
                while let Some(frame) = body.frame().await {
                    if let Ok(data) = frame.map_err(|_| bad_request())?.into_data() {
                        received += data.len() as u64;
                        if received > limit {
                            return Err(too_large().into());
                        }
                    }
                }
                return Ok(WriteResult::AlreadyExists);
            }
            WriteStart::New(pending) => pending,
        };
        let mut buffer = Vec::with_capacity(1024 * 1024);
        loop {
            let frame = body.frame().await;
            let done = frame.is_none();
            if let Some(frame) = frame
                && let Ok(data) = frame.map_err(|_| bad_request())?.into_data()
            {
                received += data.len() as u64;
                if received > limit {
                    return Err(too_large().into());
                }
                buffer.extend_from_slice(&data);
            }
            if buffer.len() >= 1024 * 1024 || (done && !buffer.is_empty()) {
                let chunk = std::mem::replace(&mut buffer, Vec::with_capacity(1024 * 1024));
                pending = blocking(move || {
                    pending.append(&chunk)?;
                    Ok(pending)
                })
                .await?;
            }
            if done {
                break;
            }
        }
        let (blobs, v, usage) = (app.blobs.clone(), owner.to_string(), app.usage.clone());
        blocking(move || blobs.finish_write(&v, &key, pending, if quota { Some(&*usage as &dyn Quota) } else { None })).await
    }
    .await;
    app.usage.add_traffic(owner, received as i64, 0);
    result
}

async fn put_blob(State(app): State<AppState>, Path((vault, hash)): Path<(String, String)>, request: Request) -> Res {
    let key = check_vault_hash(&vault, &hash)?;
    let snapshot = traffic_exceeded(&app, &vault).await?;
    if snapshot.as_ref().is_some_and(|s| s.traffic_exceeded()) {
        return Ok(traffic_limit());
    }
    if let Some(s) = &snapshot {
        let declared = content_length(request.headers()).unwrap_or(0) as i64;
        if s.storage_full() || s.storage_used + declared > s.storage_limit {
            let (blobs, v) = (app.blobs.clone(), vault.clone());
            if !blocking(move || blobs.exists(&v, &key)).await? {
                return Ok(storage_limit());
            }
        }
    }
    Ok(match receive_blob(&app, &vault, key, request, true).await? {
        WriteResult::Created => created(&format!("/vault/{vault}/blob/{hash}"), None::<&()>),
        WriteResult::AlreadyExists => empty(200),
        WriteResult::HashMismatch => plain(400, "BLAKE3(ciphertext) did not match the hash in the request path."),
        WriteResult::QuotaExceeded => storage_limit(),
    })
}

fn checked_hashes(hashes: &[String], max: usize) -> Option<Vec<[u8; 32]>> {
    (!hashes.is_empty() && hashes.len() <= max && hashes.iter().all(|h| formats::is_hash(h)))
        .then(|| hashes.iter().map(|h| hash_bytes(h)).collect())
}

async fn post_exists(State(app): State<AppState>, Path(vault): Path<String>, Json(request): Json<HashesRequest>) -> Res {
    if !formats::is_vault_id(&vault) {
        return Ok(invalid_vault());
    }
    let Some(hashes) = request.hashes else { return Ok(plain(400, "hashes is required.")) };
    if hashes.len() > MAX_EXISTS_BATCH {
        return Ok(plain(400, &format!("A single batch may contain at most {MAX_EXISTS_BATCH} hashes.")));
    }
    if hashes.iter().any(|h| !formats::is_hash(h)) {
        return Ok(plain(400, "One or more hashes are not well-formed BLAKE3 hex digests."));
    }
    let keys: Vec<[u8; 32]> = hashes.iter().map(|h| hash_bytes(h)).collect();
    let blobs = app.blobs.clone();
    let found = blocking(move || blobs.existing(&vault, &keys)).await?;
    let existing: Vec<&String> = hashes.iter().filter(|h| found.contains(&hash_bytes(h))).collect();
    Ok(json(200, &json!({ "existing": existing })))
}

async fn post_headers(State(app): State<AppState>, Path(vault): Path<String>, Json(request): Json<HashesRequest>) -> Res {
    if !formats::is_vault_id(&vault) {
        return Ok(invalid_vault());
    }
    let Some(keys) = request.hashes.as_deref().and_then(|h| checked_hashes(h, 1024)) else {
        return Ok(plain(400, "hashes must contain 1-1024 lowercase BLAKE3 digests."));
    };
    if traffic_exceeded(&app, &vault).await?.is_some_and(|s| s.traffic_exceeded()) {
        return Ok(traffic_limit());
    }
    let (blobs, v) = (app.blobs.clone(), vault.clone());
    let output = blocking(move || {
        let mut output = Vec::with_capacity(keys.len() * (HEADER_BYTES + 1));
        for header in blobs.headers(&v, &keys)? {
            match header {
                Some(header) => {
                    output.push(1);
                    output.extend_from_slice(&header);
                }
                None => output.push(0),
            }
        }
        Ok(output)
    })
    .await?;
    app.usage.add_traffic(&vault, 0, output.len() as i64);
    let mut response = Response::new(Body::from(output));
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    Ok(response)
}

/// Many blobs in one response: per hash, the 32-byte hash, a u32 length (`u32::MAX` when missing)
/// and the bytes, streamed as they are read.
async fn post_read(State(app): State<AppState>, Path(vault): Path<String>, Json(request): Json<HashesRequest>) -> Res {
    if !formats::is_vault_id(&vault) {
        return Ok(invalid_vault());
    }
    let keys = request
        .hashes
        .as_deref()
        .and_then(|h| checked_hashes(h, 1024))
        .filter(|keys| keys.iter().collect::<HashSet<_>>().len() == keys.len());
    let Some(keys) = keys else { return Ok(plain(400, "hashes must contain 1-1024 unique lowercase BLAKE3 digests.")) };
    if traffic_exceeded(&app, &vault).await?.is_some_and(|s| s.traffic_exceeded()) {
        return Ok(traffic_limit());
    }
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(8);
    let (blobs, usage) = (app.blobs.clone(), app.usage.clone());
    tokio::task::spawn_blocking(move || {
        let started = Instant::now();
        let (mut loose, mut packed, mut missing, mut traffic) = (0, 0, 0, 0i64);
        let requested = keys.len();
        let finished = blobs.open_each(&vault, &keys, |key, blob| {
            let mut header = Vec::with_capacity(36);
            header.extend_from_slice(key);
            header.extend_from_slice(&blob.as_ref().map_or(u32::MAX, |b| b.len() as u32).to_le_bytes());
            if tx.blocking_send(Ok(Bytes::from(header))).is_err() {
                return Ok(false);
            }
            match blob {
                None => missing += 1,
                Some(Blob::Bytes(bytes)) => {
                    packed += 1;
                    traffic += bytes.len() as i64;
                    if tx.blocking_send(Ok(Bytes::from(bytes))).is_err() {
                        return Ok(false);
                    }
                }
                Some(Blob::File { mut file, .. }) => {
                    loose += 1;
                    let mut buffer = vec![0u8; 256 * 1024];
                    loop {
                        let n = file.read(&mut buffer)?;
                        if n == 0 {
                            break;
                        }
                        traffic += n as i64;
                        if tx.blocking_send(Ok(Bytes::copy_from_slice(&buffer[..n]))).is_err() {
                            return Ok(false);
                        }
                    }
                }
            }
            Ok(true)
        });
        let ok = matches!(finished, Ok(true));
        if let Err(e) = &finished {
            let _ = tx.blocking_send(Err(std::io::Error::other(e.to_string())));
        }
        usage.add_traffic(&vault, 0, traffic);
        let outcome = if ok { "finished" } else { "aborted" };
        tracing::info!(vault = %vault, requested, loose, packed, missing, bytes = traffic, ms = started.elapsed().as_millis() as u64, "blob read {outcome}");
    });
    let stream = futures_util::stream::unfold(rx, |mut rx| async move { rx.recv().await.map(|item| (item, rx)) });
    let mut response = Response::new(Body::from_stream(stream));
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    Ok(response)
}

fn batch_too_large() -> Response {
    plain(413, &format!("A batch may be at most {MAX_BATCH_BYTES} bytes."))
}

/// Many blobs in one request, framed as pack records. The body is read once into one buffer
/// (sized from Content-Length) and the parsed blobs are slices of it.
async fn post_batch(State(app): State<AppState>, Path(vault): Path<String>, request: Request) -> Res {
    if !formats::is_vault_id(&vault) {
        return Ok(invalid_vault());
    }
    let declared = content_length(request.headers());
    if declared.is_some_and(|l| l > MAX_BATCH_BYTES) {
        drain(request.into_body()).await;
        return Ok(batch_too_large());
    }
    let snapshot = traffic_exceeded(&app, &vault).await?;
    if snapshot.as_ref().is_some_and(|s| s.traffic_exceeded()) {
        return Ok(traffic_limit());
    }
    if snapshot.as_ref().is_some_and(|s| s.storage_full()) {
        return Ok(storage_limit());
    }
    let mut buffer = Vec::with_capacity(declared.unwrap_or(1024 * 1024) as usize);
    let mut body = request.into_body();
    let mut over = false;
    while let Some(frame) = body.frame().await {
        let Ok(frame) = frame else {
            app.usage.add_traffic(&vault, buffer.len() as i64, 0);
            return Ok(bad_request());
        };
        if let Ok(data) = frame.into_data() {
            if buffer.len() as u64 + data.len() as u64 > MAX_BATCH_BYTES {
                over = true;
                break;
            }
            buffer.extend_from_slice(&data);
        }
    }
    app.usage.add_traffic(&vault, buffer.len() as i64, 0);
    if over {
        return Ok(batch_too_large());
    }
    let Some(blobs) = crate::pack::parse_records(&Bytes::from(buffer)) else {
        return Ok(plain(400, "The body is not a sequence of hash, length and ciphertext records."));
    };
    if blobs.len() > MAX_EXISTS_BATCH {
        return Ok(plain(400, &format!("A single batch may contain at most {MAX_EXISTS_BATCH} blobs.")));
    }
    let (store, usage) = (app.blobs.clone(), app.usage.clone());
    Ok(match blocking(move || store.write_batch(&vault, blobs, Some(&*usage))).await? {
        BatchResult::Stored { stored, deduped } => json(200, &json!({ "stored": stored, "deduped": deduped })),
        BatchResult::QuotaExceeded => storage_limit(),
        BatchResult::HashMismatch => plain(400, "BLAKE3(ciphertext) did not match the hash of one of the records; nothing was stored."),
    })
}

async fn get_config(State(app): State<AppState>, Path(vault): Path<String>) -> Res {
    if !formats::is_vault_id(&vault) {
        return Ok(invalid_vault());
    }
    let deletions = app.deletions.clone();
    let epoch = blocking(move || deletions.epoch(&vault)).await?;
    Ok(json(200, &json!({ "pack_size": app.blobs.pack_size(), "allow_delete": app.storage.allow_permanent_delete, "delete_epoch": epoch })))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct DeleteRequest {
    hashes: Option<Vec<String>>,
    head_n: i64,
    delete_epoch: i64,
}

async fn post_delete(State(app): State<AppState>, Path(vault): Path<String>, Json(request): Json<DeleteRequest>) -> Res {
    if !formats::is_vault_id(&vault) {
        return Ok(invalid_vault());
    }
    if !app.storage.allow_permanent_delete {
        return Ok(coded(403, "deletion_disabled", "This server does not allow permanent deletion."));
    }
    let Some(keys) = request.hashes.as_deref().and_then(|h| checked_hashes(h, MAX_EXISTS_BATCH)) else {
        return Ok(plain(400, &format!("hashes must contain 1-{MAX_EXISTS_BATCH} lowercase BLAKE3 digests.")));
    };
    let (commits, deletions, blobs, usage) = (app.commits.clone(), app.deletions.clone(), app.blobs.clone(), app.usage.clone());
    blocking(move || {
        commits.with_head_locked(&vault, |head_n| {
            if head_n != request.head_n {
                return Ok(json(409, &json!({ "error": "head_moved", "head_n": head_n })));
            }
            let mut epoch = deletions.epoch(&vault)?;
            if epoch != request.delete_epoch {
                return Ok(json(409, &json!({ "error": "delete_epoch_changed", "delete_epoch": epoch })));
            }
            let (count, bytes) = blobs.delete(&vault, &keys, Some(&*usage))?;
            if count > 0 {
                epoch = deletions.append(&vault, count, bytes)?;
            }
            Ok(json(200, &json!({ "deleted": count, "bytes": bytes, "delete_epoch": epoch })))
        })
    })
    .await
}

// ---------------------------------------------------------------- vault

fn invalid_vault_id() -> Response {
    plain(400, "Invalid vault id.")
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CommitRequest {
    root_hash: Option<String>,
    seq: i64,
    seal: Option<String>,
    parents: Option<Vec<String>>,
    delete_epoch: Option<i64>,
    note: Option<String>,
}

async fn post_commit(State(app): State<AppState>, Path(vault): Path<String>, Json(r): Json<CommitRequest>) -> Res {
    if !formats::is_vault_id(&vault) {
        return Ok(invalid_vault_id());
    }
    let (commits, deletions, v) = (app.commits.clone(), app.deletions.clone(), vault.clone());
    let result = blocking(move || {
        commits.append(
            &v,
            r.parents.unwrap_or_default(),
            r.root_hash.unwrap_or_default(),
            r.seq,
            r.seal.unwrap_or_default(),
            Some(&*deletions),
            r.delete_epoch,
            r.note,
        )
    })
    .await?;
    Ok(match result.outcome {
        Outcome::Success => created(&format!("/vault/{vault}/head"), result.head.as_deref()),
        Outcome::InvalidHash => plain(400, "parents, root_hash and seal must be 64-character lowercase hex digests."),
        Outcome::InvalidNote => plain(400, "note must be lowercase hex of at most 2048 characters."),
        Outcome::InvalidParents => plain(400, "parents must be distinct, at most 64."),
        Outcome::UnknownParent => {
            json(409, &json!({ "error": "a parent hash was not found in this vault's history.", "current_head": result.head }))
        }
        Outcome::ParentMismatch => json(409, &json!({ "error": "seq does not match the vault's current head.", "current_head": result.head })),
        Outcome::DeleteEpochChanged => {
            let deletions = app.deletions.clone();
            let epoch = blocking(move || deletions.epoch(&vault)).await?;
            json(409, &json!({ "error": "delete_epoch_changed", "delete_epoch": epoch, "current_head": result.head }))
        }
        _ => plain(500, "Unexpected commit outcome."),
    })
}

async fn get_head(State(app): State<AppState>, Path(vault): Path<String>) -> Res {
    if !formats::is_vault_id(&vault) {
        return Ok(invalid_vault_id());
    }
    let commits = app.commits.clone();
    Ok(match blocking(move || commits.head(&vault)).await? {
        Some(head) => json(200, &*head),
        None => plain(404, "Vault has no commits yet."),
    })
}

async fn get_heads(State(app): State<AppState>, Path(vault): Path<String>) -> Res {
    if !formats::is_vault_id(&vault) {
        return Ok(invalid_vault_id());
    }
    let (commits, deletions) = (app.commits.clone(), app.deletions.clone());
    let (heads, head, epoch) =
        blocking(move || Ok((commits.heads(&vault)?, commits.head(&vault)?, deletions.epoch(&vault)?))).await?;
    Ok(json(200, &json!({ "heads": heads, "head": head, "delete_epoch": epoch })))
}

fn query_int(query: &std::collections::HashMap<String, String>, name: &str) -> Result<Option<i64>, ApiError> {
    match query.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)) {
        None => Ok(None),
        Some((_, v)) if v.is_empty() => Ok(None),
        Some((_, v)) => v.parse::<i32>().map(|n| Some(i64::from(n))).map_err(|_| bad_request().into()),
    }
}

type QueryMap = Query<std::collections::HashMap<String, String>>;

async fn get_history(State(app): State<AppState>, Path(vault): Path<String>, Query(q): QueryMap) -> Res {
    if !formats::is_vault_id(&vault) {
        return Ok(invalid_vault_id());
    }
    let limit = query_int(&q, "limit")?.unwrap_or(DEFAULT_HISTORY_LIMIT).clamp(1, MAX_HISTORY_LIMIT);
    let cursor = query_int(&q, "cursor")?.unwrap_or(0).max(0);
    let commits = app.commits.clone();
    let (page, next) = blocking(move || commits.history_page(&vault, cursor, limit)).await?;
    Ok(json(200, &json!({ "commits": page, "next_cursor": next })))
}

#[derive(Serialize)]
struct OrderedCommit<'a> {
    n: i64,
    ts: &'a str,
    parents: &'a [String],
    root_hash: &'a str,
    seq: i64,
    prev: &'a Option<String>,
    seal: &'a Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: &'a Option<String>,
}

async fn get_commits(State(app): State<AppState>, Path(vault): Path<String>, Query(q): QueryMap) -> Res {
    if !formats::is_vault_id(&vault) {
        return Ok(invalid_vault_id());
    }
    let start = query_int(&q, "after")?.unwrap_or(0).max(0);
    let limit = query_int(&q, "limit")?.unwrap_or(DEFAULT_HISTORY_LIMIT).clamp(1, MAX_HISTORY_LIMIT);
    let commits = app.commits.clone();
    let (page, total) = blocking(move || commits.after(&vault, start, limit)).await?;
    let ordered: Vec<OrderedCommit> = page
        .iter()
        .enumerate()
        .map(|(i, c)| OrderedCommit {
            n: start + i as i64 + 1,
            ts: &c.ts,
            parents: c.effective_parents(),
            root_hash: &c.root_hash,
            seq: c.seq,
            prev: &c.prev,
            seal: &c.seal,
            note: &c.note,
        })
        .collect();
    Ok(json(200, &json!({ "commits": ordered, "total": total })))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RollbackRequest {
    root_hash: Option<String>,
    seq: i64,
    seal: Option<String>,
}

async fn post_rollback(State(app): State<AppState>, Path(vault): Path<String>, Json(r): Json<RollbackRequest>) -> Res {
    if !formats::is_vault_id(&vault) {
        return Ok(invalid_vault_id());
    }
    let (commits, v) = (app.commits.clone(), vault.clone());
    let result = blocking(move || commits.rollback(&v, r.root_hash.unwrap_or_default(), r.seq, r.seal.unwrap_or_default())).await?;
    Ok(match result.outcome {
        Outcome::Success => created(&format!("/vault/{vault}/head"), result.head.as_deref()),
        Outcome::InvalidHash => plain(400, "root_hash and seal must be 64-character lowercase hex digests."),
        Outcome::VaultNotFound => plain(404, "Vault has no commits yet."),
        Outcome::UnknownRootHash => plain(404, "root_hash was not found in this vault's history."),
        Outcome::ParentMismatch => json(409, &json!({ "error": "seq does not follow the vault's current head.", "current_head": result.head })),
        _ => plain(500, "Unexpected rollback outcome."),
    })
}

async fn get_index(State(app): State<AppState>, Path((vault, name)): Path<(String, String)>) -> Res {
    if !formats::is_vault_id(&vault) || !formats::is_index_name(&name) {
        return Ok(plain(400, "Invalid vault id or index name."));
    }
    let pointers = app.pointers.clone();
    Ok(match blocking(move || pointers.get(&vault, &name)).await? {
        Some(pointer) => json(200, &pointer),
        None => plain(404, "Index has no pointer yet."),
    })
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PutIndexRequest {
    expected_version: i64,
    covers_n: i32,
    covers_root: Option<String>,
    root_hash: Option<String>,
    seal: Option<String>,
}

async fn put_index(State(app): State<AppState>, Path((vault, name)): Path<(String, String)>, Json(r): Json<PutIndexRequest>) -> Res {
    if !formats::is_vault_id(&vault) || !formats::is_index_name(&name) {
        return Ok(plain(400, "Invalid vault id or index name."));
    }
    let (covers_root, root_hash, seal) = (r.covers_root.unwrap_or_default(), r.root_hash.unwrap_or_default(), r.seal.unwrap_or_default());
    if !formats::is_hash(&covers_root) || !formats::is_hash(&root_hash) || !formats::is_hash(&seal) {
        return Ok(plain(400, "covers_root, root_hash and seal must be 64-character lowercase hex digests."));
    }
    let (blobs, v, key) = (app.blobs.clone(), vault.clone(), hash_bytes(&root_hash));
    if !blocking(move || blobs.exists(&v, &key)).await? {
        return Ok(plain(400, "root_hash is not in this vault's blob store."));
    }
    let (commits, v, covers_n) = (app.commits.clone(), vault.clone(), r.covers_n);
    let covered = blocking(move || commits.by_ordinal(&v, i64::from(covers_n))).await?;
    if covered.is_none_or(|c| c.root_hash != covers_root) {
        return Ok(plain(400, "covers_root is not the root of the commit at covers_n."));
    }
    let pointers = app.pointers.clone();
    let next = IndexPointer { version: 0, covers_n: r.covers_n, covers_root, root_hash, seal };
    Ok(match blocking(move || pointers.swap(&vault, &name, r.expected_version, next)).await? {
        SwapOutcome::Success(p) => json(200, &p),
        SwapOutcome::VersionMismatch(c) => {
            json(409, &json!({ "error": "expected_version is not the pointer's current version.", "current": c }))
        }
        SwapOutcome::Regressed(c) => json(409, &json!({ "error": "covers_n is below what the pointer already covers.", "current": c })),
    })
}

// ---------------------------------------------------------------- mirrors and leases

#[derive(Deserialize, Default)]
#[serde(default)]
struct MirrorLeaseRequest {
    holder: Option<String>,
    epoch: Option<i64>,
}

fn invalid_mirror() -> Response {
    coded(400, "invalid_request", "Invalid vault, mirror or holder id.")
}

async fn mirror_lease(
    State(app): State<AppState>,
    Path((vault, mirror)): Path<(String, String)>,
    Json(r): Json<MirrorLeaseRequest>,
) -> Res {
    let holder = r.holder.unwrap_or_default();
    if !formats::is_vault_id(&vault) || !formats::is_mirror_id(&mirror) || !formats::is_mirror_id(&holder) {
        return Ok(invalid_mirror());
    }
    let leases = app.leases.clone();
    let outcome = blocking(move || match r.epoch {
        Some(epoch) => leases.mirror_renew(&vault, &mirror, &holder, epoch),
        None => leases.mirror_acquire(&vault, &mirror, &holder),
    })
    .await?;
    Ok(match outcome {
        LeaseOutcome::Granted(epoch) => json(200, &json!({ "epoch": epoch, "ttl_ms": crate::leases::LEASE_TTL_MS })),
        LeaseOutcome::Held { retry_after_ms } => json(409, &json!({ "code": "lease_held", "retry_after_ms": retry_after_ms })),
        LeaseOutcome::Lost => json(409, &json!({ "code": "lease_lost", "retry_after_ms": 0 })),
    })
}

async fn mirror_release(
    State(app): State<AppState>,
    Path((vault, mirror)): Path<(String, String)>,
    Json(r): Json<MirrorLeaseRequest>,
) -> Res {
    let holder = r.holder.unwrap_or_default();
    if !formats::is_vault_id(&vault) || !formats::is_mirror_id(&mirror) || !formats::is_mirror_id(&holder) {
        return Ok(invalid_mirror());
    }
    let (leases, epoch) = (app.leases.clone(), r.epoch.unwrap_or(0));
    blocking(move || leases.mirror_release(&vault, &mirror, &holder, epoch)).await?;
    Ok(empty(204))
}

fn mirror_json(c: &MirrorConfig) -> serde_json::Value {
    json!({ "slot": c.slot, "version": c.version, "sealed_hex": hex(&c.sealed), "updated_at": crate::time::format_unix_ms(c.updated_at) })
}

async fn list_mirrors(State(app): State<AppState>, Extension(auth): Extension<AuthUser>) -> Res {
    let leases = app.leases.clone();
    let configs = blocking(move || leases.list_configs(&auth.user.id)).await?;
    Ok(json(200, &json!({ "mirrors": configs.iter().map(mirror_json).collect::<Vec<_>>() })))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct MirrorConfigRequest {
    expected_version: i64,
    sealed_hex: Option<String>,
}

async fn put_mirror(
    State(app): State<AppState>,
    Extension(auth): Extension<AuthUser>,
    Path(slot): Path<String>,
    Json(r): Json<MirrorConfigRequest>,
) -> Res {
    let sealed_hex = r.sealed_hex.unwrap_or_default();
    let sealed = (!sealed_hex.is_empty() && sealed_hex.len() <= crate::leases::MAX_SEALED_BYTES * 2)
        .then(|| hex_field(Some(&sealed_hex), sealed_hex.len() / 2))
        .flatten();
    let (true, true, Some(sealed)) = (formats::is_mirror_id(&slot), r.expected_version >= 0, sealed) else {
        return Ok(coded(
            400,
            "invalid_request",
            &format!("slot must be a short id and sealed_hex non-empty hex of at most {} bytes.", crate::leases::MAX_SEALED_BYTES),
        ));
    };
    let leases = app.leases.clone();
    Ok(match blocking(move || leases.put_config(&auth.user.id, &slot, r.expected_version, sealed)).await? {
        ConfigOutcome::Success(c) => json(200, &mirror_json(&c)),
        ConfigOutcome::TooMany => {
            coded(400, "too_many_mirrors", &format!("An account can have at most {} mirrors.", crate::leases::MAX_MIRRORS))
        }
        ConfigOutcome::VersionMismatch(c) => json(
            409,
            &json!({ "error": "expected_version is not the config's current version.", "current": c.as_ref().map(mirror_json) }),
        ),
    })
}

async fn delete_mirror(State(app): State<AppState>, Extension(auth): Extension<AuthUser>, Path(slot): Path<String>, Query(q): QueryMap) -> Res {
    let expected = match q.iter().find(|(k, _)| k.eq_ignore_ascii_case("expectedVersion")).map(|(_, v)| v.parse::<i64>()) {
        Some(Ok(v)) => v,
        _ => return Ok(bad_request()),
    };
    let leases = app.leases.clone();
    Ok(if blocking(move || leases.delete_config(&auth.user.id, &slot, expected)).await? {
        empty(204)
    } else {
        json(409, &json!({ "error": "expected_version is not the config's current version." }))
    })
}

fn is_token(s: &Option<String>) -> bool {
    s.as_deref().is_some_and(formats::is_hash)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct LeaseRequest {
    lease: Option<String>,
    holder: Option<String>,
    epoch: i64,
    revision: Option<String>,
}

fn invalid_lease() -> Response {
    coded(400, "invalid_request", "Lease fields must be opaque 32-byte tokens.")
}

fn claim_response(outcome: ClaimOutcome) -> Response {
    match outcome {
        ClaimOutcome::Granted(epoch) => {
            json(200, &json!({ "outcome": "granted", "epoch": epoch, "ttl_ms": crate::leases::LEASE_TTL_MS, "retry_after_ms": 0 }))
        }
        ClaimOutcome::Complete => json(200, &json!({ "outcome": "complete", "epoch": 0, "ttl_ms": 0, "retry_after_ms": 0 })),
        ClaimOutcome::Held { retry_after_ms } => json(409, &json!({ "code": "lease_held", "retry_after_ms": retry_after_ms })),
        ClaimOutcome::Lost => json(409, &json!({ "code": "lease_lost", "retry_after_ms": 0 })),
    }
}

async fn lease_claim(State(app): State<AppState>, Path(vault): Path<String>, Json(r): Json<LeaseRequest>) -> Res {
    if !is_token(&r.lease) || !is_token(&r.holder) || !is_token(&r.revision) {
        return Ok(invalid_lease());
    }
    let leases = app.leases.clone();
    let outcome = blocking(move || leases.claim(&vault, &r.lease.unwrap(), &r.holder.unwrap(), &r.revision.unwrap())).await?;
    Ok(claim_response(outcome))
}

async fn lease_renew(State(app): State<AppState>, Path(vault): Path<String>, Json(r): Json<LeaseRequest>) -> Res {
    if !is_token(&r.lease) || !is_token(&r.holder) || !is_token(&r.revision) {
        return Ok(invalid_lease());
    }
    let leases = app.leases.clone();
    let outcome =
        blocking(move || leases.renew(&vault, &r.lease.unwrap(), &r.holder.unwrap(), r.epoch, &r.revision.unwrap())).await?;
    Ok(claim_response(outcome))
}

async fn lease_complete(State(app): State<AppState>, Path(vault): Path<String>, Json(r): Json<LeaseRequest>) -> Res {
    if !is_token(&r.lease) || !is_token(&r.holder) || !is_token(&r.revision) {
        return Ok(invalid_lease());
    }
    let leases = app.leases.clone();
    let done =
        blocking(move || leases.complete(&vault, &r.lease.unwrap(), &r.holder.unwrap(), r.epoch, &r.revision.unwrap())).await?;
    Ok(if done { empty(204) } else { json(409, &json!({ "code": "lease_lost", "retry_after_ms": 0 })) })
}

async fn lease_release(State(app): State<AppState>, Path(vault): Path<String>, Json(r): Json<LeaseRequest>) -> Res {
    if !is_token(&r.lease) || !is_token(&r.holder) {
        return Ok(invalid_lease());
    }
    let leases = app.leases.clone();
    blocking(move || leases.release(&vault, &r.lease.unwrap(), &r.holder.unwrap(), r.epoch)).await?;
    Ok(empty(204))
}

// ---------------------------------------------------------------- shares

fn bad_share() -> Response {
    coded(400, "invalid_request", "Not a valid share id.")
}

fn invalid_share() -> Response {
    coded(400, "invalid_request", "The share request is malformed or too large.")
}

fn base64_std(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

async fn list_shares(State(app): State<AppState>, Path(vault): Path<String>) -> Res {
    let shares = app.shares.clone();
    let list = blocking(move || shares.list(&vault)).await?;
    let shares: Vec<_> = list
        .iter()
        .map(|s| {
            json!({
                "id": s.id, "version": s.version, "owner_sealed": base64_std(&s.owner_sealed), "contributions": s.contributions,
                "max_files": s.max_files, "max_bytes": s.max_bytes, "files_used": s.files_used, "bytes_used": s.bytes_used,
                "expires_at": s.expires_at, "created_at": s.created_at, "updated_at": s.updated_at, "inbox_count": s.inbox_count,
            })
        })
        .collect();
    Ok(json(200, &json!({ "shares": shares })))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ShareMeta {
    expected_version: i64,
    bundle_length: i32,
    owner_length: i32,
    hash_count: i32,
    contribute_token_hash: Option<String>,
    max_files: i64,
    max_bytes: i64,
    expires_at: Option<i64>,
}

/// Body: u32 length (big-endian), the metadata JSON, the bundle, the owner's sealed notes, then 32
/// bytes per readable blob hash.
async fn publish_share(State(app): State<AppState>, Path((vault, share_id)): Path<(String, String)>, request: Request) -> Res {
    if !formats::is_share_id(&share_id) {
        return Ok(bad_share());
    }
    if traffic_exceeded(&app, &vault).await?.is_some_and(|s| s.traffic_exceeded()) {
        return Ok(traffic_limit());
    }
    let bytes = read_body(request).await?;
    app.usage.add_traffic(&vault, bytes.len() as i64, 0);
    if bytes.len() < 4 {
        return Ok(invalid_share());
    }
    let meta_length = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
    if meta_length > 4096 || 4 + meta_length > bytes.len() {
        return Ok(invalid_share());
    }
    let Ok(Some(meta)) = serde_json::from_slice::<Option<ShareMeta>>(&bytes[4..4 + meta_length]) else { return Ok(invalid_share()) };
    let total = 4 + meta_length as i64 + i64::from(meta.bundle_length) + i64::from(meta.owner_length) + 32 * i64::from(meta.hash_count);
    if meta.expected_version < 0
        || !(1..=shares::MAX_BUNDLE_BYTES).contains(&i64::from(meta.bundle_length))
        || !(1..=shares::MAX_OWNER_SEALED_BYTES).contains(&i64::from(meta.owner_length))
        || !(0..=shares::MAX_HASHES_PER_SHARE).contains(&i64::from(meta.hash_count))
        || meta.max_files < 0
        || meta.max_bytes < 0
        || total != bytes.len() as i64
    {
        return Ok(invalid_share());
    }
    let token_hash = match &meta.contribute_token_hash {
        Some(t) => match hex_field(Some(t), 32) {
            Some(h) => Some(h),
            None => return Ok(invalid_share()),
        },
        None => None,
    };
    let mut at = 4 + meta_length;
    let bundle = bytes.slice(at..at + meta.bundle_length as usize);
    at += meta.bundle_length as usize;
    let owner_sealed = bytes[at..at + meta.owner_length as usize].to_vec();
    at += meta.owner_length as usize;
    let mut seen = HashSet::new();
    let hashes: Vec<String> = (0..meta.hash_count as usize)
        .map(|i| hex(&bytes[at + 32 * i..at + 32 * (i + 1)]))
        .filter(|h| seen.insert(h.clone()))
        .collect();
    let contributions = token_hash.is_some();
    let put = SharePut {
        expected_version: meta.expected_version,
        bundle,
        owner_sealed,
        hashes,
        token_hash,
        max_files: if contributions { meta.max_files } else { 0 },
        max_bytes: if contributions { meta.max_bytes } else { 0 },
        expires_at: meta.expires_at,
    };
    let shares = app.shares.clone();
    Ok(match blocking(move || shares.put(&vault, &share_id, put)).await? {
        PutOutcome::Saved(version) => json(200, &json!({ "version": version })),
        PutOutcome::Conflict(version) => json(409, &json!({ "version": version })),
        PutOutcome::TooMany => coded(409, "too_many_shares", "This account has too many shares."),
        PutOutcome::NotYours => coded(403, "forbidden", "This share belongs to another account."),
        PutOutcome::StorageFull => storage_limit(),
    })
}

async fn delete_share(State(app): State<AppState>, Path((vault, share_id)): Path<(String, String)>) -> Res {
    if !formats::is_share_id(&share_id) {
        return Ok(empty(404));
    }
    let shares = app.shares.clone();
    Ok(if blocking(move || shares.delete(&vault, &share_id)).await? { empty(204) } else { empty(404) })
}

async fn share_inbox(State(app): State<AppState>, Path((vault, share_id)): Path<(String, String)>) -> Res {
    if !formats::is_share_id(&share_id) {
        return Ok(bad_share());
    }
    let shares = app.shares.clone();
    let items = blocking(move || shares.inbox(&vault, &share_id, 500)).await?;
    let items: Vec<_> = items
        .iter()
        .map(|i| json!({ "hash": i.hash, "size": i.size, "meta": base64_std(&i.meta), "created_at": i.created_at }))
        .collect();
    Ok(json(200, &json!({ "items": items })))
}

async fn ack_inbox(State(app): State<AppState>, Path((vault, share_id)): Path<(String, String)>, Json(r): Json<HashesRequest>) -> Res {
    let valid = r.hashes.as_ref().is_some_and(|h| h.len() <= 1000 && h.iter().all(|h| formats::is_hash(h)));
    if !formats::is_share_id(&share_id) || !valid {
        return Ok(bad_share());
    }
    let shares = app.shares.clone();
    blocking(move || shares.ack_inbox(&vault, &share_id, r.hashes.unwrap_or_default())).await?;
    Ok(empty(204))
}

async fn open_share(State(app): State<AppState>, Path(share_id): Path<String>) -> Res {
    if !formats::is_share_id(&share_id) {
        return Ok(empty(404));
    }
    let shares = app.shares.clone();
    let found = blocking(move || {
        for _ in 0..2 {
            let Some(share) = shares.find(&share_id)? else { return Ok(None) };
            if let Some(file) = shares.open_bundle(&share) {
                return Ok(Some((share, file)));
            }
        }
        Ok(None)
    })
    .await?;
    let Some((share, file)) = found else { return Ok(empty(404)) };
    if traffic_exceeded(&app, &share.user_id).await?.is_some_and(|s| s.traffic_exceeded()) {
        return Ok(traffic_limit());
    }
    app.usage.add_traffic(&share.user_id, 0, share.bundle_length);
    let length = file.metadata().map(|m| m.len()).unwrap_or(share.bundle_length as u64);
    let mut response = blob_response(Blob::File { file, length });
    let headers = response.headers_mut();
    headers.insert("x-share-version", HeaderValue::from(share.version));
    headers.insert("x-share-contribute", HeaderValue::from_static(if share.contributions { "1" } else { "0" }));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

async fn read_share_blob(State(app): State<AppState>, Path((share_id, hash)): Path<(String, String)>) -> Res {
    if !formats::is_share_id(&share_id) || !formats::is_hash(&hash) {
        return Ok(empty(404));
    }
    let (shares, id, h) = (app.shares.clone(), share_id.clone(), hash.clone());
    let share = blocking(move || {
        let Some(share) = shares.find(&id)? else { return Ok(None) };
        Ok(shares.may_read(&id, &h)?.then_some(share))
    })
    .await?;
    let Some(share) = share else { return Ok(empty(404)) };
    if traffic_exceeded(&app, &share.user_id).await?.is_some_and(|s| s.traffic_exceeded()) {
        return Ok(traffic_limit());
    }
    let (blobs, owner, key) = (app.blobs.clone(), share.user_id.clone(), hash_bytes(&hash));
    let Some(blob) = blocking(move || in_memory_if_small(blobs.open(&owner, &key)?)).await? else { return Ok(empty(404)) };
    app.usage.add_traffic(&share.user_id, 0, blob.len() as i64);
    Ok(blob_response(blob))
}

/// A contributed file, already encrypted by the contributor's browser, filed in the owner's blob
/// namespace: it counts against the owner's storage and against the share's own limits.
async fn contribute(State(app): State<AppState>, Path((share_id, hash)): Path<(String, String)>, request: Request) -> Res {
    if !formats::is_share_id(&share_id) || !formats::is_hash(&hash) {
        return Ok(empty(404));
    }
    let (token_text, meta_text, size) = {
        let headers = request.headers();
        let text = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        (text("x-share-token"), text("x-share-meta"), content_length(headers).map_or(-1, |l| l as i64))
    };
    let (shares, id) = (app.shares.clone(), share_id.clone());
    let Some(share) = blocking(move || shares.find(&id)).await?.filter(|s| s.contributions) else { return Ok(empty(404)) };
    if !(1..=shares::MAX_CONTRIBUTION_BYTES).contains(&size) {
        return Ok(invalid_share());
    }
    let Some(token) = hex_field(Some(&token_text), 32) else { return Ok(empty(404)) };
    let meta_text = meta_text.replace('-', "+").replace('_', "/");
    let padded = format!("{meta_text}{}", "=".repeat((4 - meta_text.len() % 4) % 4));
    let Ok(meta) = base64::engine::general_purpose::STANDARD.decode(padded.as_bytes()) else { return Ok(invalid_share()) };
    if meta.is_empty() || meta.len() > shares::MAX_META_BYTES {
        return Ok(invalid_share());
    }
    let owner = share.user_id.clone();
    let snapshot = traffic_exceeded(&app, &owner).await?;
    if snapshot.as_ref().is_some_and(|s| s.traffic_exceeded()) {
        return Ok(traffic_limit());
    }
    let key = hash_bytes(&hash);
    if let Some(s) = &snapshot
        && (s.storage_full() || s.storage_used + size > s.storage_limit)
    {
        let (blobs, o) = (app.blobs.clone(), owner.clone());
        if !blocking(move || blobs.exists(&o, &key)).await? {
            return Ok(storage_limit());
        }
    }
    let (shares, id, h) = (app.shares.clone(), share_id.clone(), hash.clone());
    match blocking(move || shares.contribute(&id, &token, &h, size, meta)).await? {
        ContributeOutcome::Duplicate => return Ok(empty(200)),
        ContributeOutcome::NotFound => return Ok(empty(404)),
        ContributeOutcome::Forbidden => return Ok(coded(403, "forbidden", "This link does not allow contributions.")),
        ContributeOutcome::FileLimit | ContributeOutcome::ByteLimit => {
            return Ok(coded(409, "share_full", "This share cannot take more files."));
        }
        ContributeOutcome::Accepted => {}
    }
    let undo = |app: &AppState| {
        let (shares, id, h) = (app.shares.clone(), share_id.clone(), hash.clone());
        blocking(move || shares.uncontribute(&id, &h, size))
    };
    let result = match receive_blob(&app, &owner, key, request, true).await {
        Ok(result) => result,
        Err(e) => {
            undo(&app).await?;
            return Err(e);
        }
    };
    Ok(match result {
        WriteResult::Created | WriteResult::AlreadyExists => empty(200),
        WriteResult::QuotaExceeded => {
            undo(&app).await?;
            storage_limit()
        }
        WriteResult::HashMismatch => {
            undo(&app).await?;
            coded(400, "invalid_request", "The blob did not match its hash.")
        }
    })
}

#[allow(dead_code)]
fn _assert_send(_: Arc<CommitRecord>) {}
