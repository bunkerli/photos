use std::sync::{Arc, Mutex};

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use bunkerli_wire::Wire;

use crate::chain::CommitChain;
use bunkerli_wire::endpoints as e;
use crate::error::{ApiError, ApiResult};
use crate::http::{Http, Request, Response};
use crate::models::*;

/// Account and commit HTTP API. Every request carries the session token once there is one; a 401
/// to a request that carried a token means the session is gone, and `on_unauthorized` says so.
pub struct Client {
    base: String,
    http: Arc<dyn Http>,
    token: Mutex<Option<String>>,
    on_unauthorized: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// Seals every commit and checks every head it reads. Committing or rolling back without one
    /// is an error; reading a head without one just skips verification.
    chain: Option<CommitChain>,
    /// The deletion epoch this device's changes were last checked against; sent with every
    /// commit. None until it is first learned from a refusal, which costs one check of what
    /// is pending but can never be wrong.
    delete_epoch: Mutex<Option<u64>>,
}

fn path_name(name: &str) -> ApiResult<&str> {
    // Names go into URLs; the server only has names of this shape.
    if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')) {
        Ok(name)
    } else {
        Err(ApiError::Format(format!("not a valid name: {name}")))
    }
}

impl Client {
    pub fn new(base_url: &str, http: Arc<dyn Http>) -> Client {
        Client { base: base_url.trim_end_matches('/').into(), http, token: Mutex::new(None), on_unauthorized: Mutex::new(None), chain: None, delete_epoch: Mutex::new(None) }
    }

    pub fn with_token(self, token: &str) -> Client {
        *self.token.lock().unwrap() = Some(token.into());
        self
    }

    pub fn with_chain(mut self, chain: CommitChain) -> Client {
        self.chain = Some(chain);
        self
    }

    pub fn on_unauthorized(&self, callback: impl Fn() + Send + Sync + 'static) {
        *self.on_unauthorized.lock().unwrap() = Some(Arc::new(callback));
    }

    pub fn base_url(&self) -> &str {
        &self.base
    }

    pub fn token(&self) -> Option<String> {
        self.token.lock().unwrap().clone()
    }

    pub fn set_token(&self, token: Option<String>) {
        *self.token.lock().unwrap() = token;
    }

    pub fn chain(&self) -> Option<&CommitChain> {
        self.chain.as_ref()
    }

    pub fn delete_epoch(&self) -> Option<u64> {
        *self.delete_epoch.lock().unwrap()
    }

    /// Only once what this device relies on was checked against `epoch` (or it relies on
    /// nothing older): commits then carry it.
    pub fn set_delete_epoch(&self, epoch: u64) {
        *self.delete_epoch.lock().unwrap() = Some(epoch);
    }

    /// Any call: the session token is added when there is one, and a refused one is reported.
    pub(crate) async fn send<W: Wire>(&self, wire: W) -> ApiResult<Response> {
        let parts = wire.into_request().map_err(|e| ApiError::Format(e.0))?.into_parts();
        let token = self.token();
        let mut headers = Vec::new();
        if let Some((content_type, _)) = &parts.body {
            headers.push(("content-type".to_string(), content_type.to_string()));
        }
        for (name, value) in parts.headers {
            headers.push((name.to_string(), value));
        }
        if let Some(token) = &token {
            headers.push(("authorization".to_string(), format!("Bearer {token}")));
        }
        let body = parts.body.map(|(_, bytes)| bytes);
        let request = Request { method: parts.method, url: format!("{}{}", self.base, parts.path_and_query), headers, body, _wire: () };
        let response = self.http.send(request).await?;
        if response.status == 401 && token.is_some() {
            let callback = self.on_unauthorized.lock().unwrap().clone();
            if let Some(callback) = callback {
                callback();
            }
        }
        Ok(response)
    }

    /// An error for a failed call, carrying the server's `code` and `detail` when it sent them.
    pub(crate) fn failure(call: &str, response: &Response) -> ApiError {
        let mut code = None;
        let mut detail = response.text();
        if let Ok(Value::Object(map)) = serde_json::from_slice::<Value>(&response.body) {
            code = map.get("code").and_then(|c| c.as_str()).map(String::from);
            if let Some(d) = map.get("detail").and_then(|d| d.as_str()) {
                detail = d.to_string();
            }
        }
        ApiError::Api { message: format!("{call} failed: {detail}"), status: Some(response.status), code }
    }

    pub(crate) fn parse<T: DeserializeOwned>(response: &Response) -> ApiResult<T> {
        Ok(serde_json::from_slice(&response.body)?)
    }

    /// A call that answers JSON on one of the `ok` statuses; an empty body is `{}`.
    async fn json<W: Wire>(&self, wire: W, ok: &[u16]) -> ApiResult<Value> {
        let response = self.send(wire).await?;
        if !ok.contains(&response.status) {
            return Err(Self::failure(&format!("{} {}", W::METHOD.as_str(), W::ROUTE), &response));
        }
        if response.body.is_empty() { Ok(json!({})) } else { Ok(serde_json::from_slice(&response.body)?) }
    }

    // ---- the commit log

    pub async fn get_head(&self, vault_id: &str) -> ApiResult<Option<CommitRecord>> {
        let epoch = self.chain.as_ref().map(|c| c.pin_epoch());
        let path = format!("/vault/{vault_id}/head");
        let response = self.send(e::GetHead { vault_id }).await?;
        let head = match response.status {
            404 => None,
            200 => Some(Self::parse::<CommitRecord>(&response)?),
            _ => return Err(Self::failure(&format!("GET {path}"), &response)),
        };
        if let Some(chain) = &self.chain {
            chain.check_head(self, vault_id, head.as_ref(), epoch).await?;
        }
        Ok(head)
    }

    /// `parents` is the commit's parent root hashes: empty only for a vault's very first commit,
    /// one for an ordinary commit, two for a merge commit. With `known_head`, that head is used
    /// instead of reading it again.
    pub async fn commit(&self, vault_id: &str, parents: &[String], root_hash: &str, known_head: Option<Option<CommitRecord>>) -> ApiResult<CommitRecord> {
        self.commit_with_note(vault_id, parents, root_hash, known_head, None).await
    }

    /// [`Self::commit`] carrying `note`, already sealed (`bunkerli_crypto::seals::seal_commit_note`).
    pub async fn commit_with_note(&self, vault_id: &str, parents: &[String], root_hash: &str, known_head: Option<Option<CommitRecord>>, note: Option<&str>) -> ApiResult<CommitRecord> {
        let chain = self.chain.as_ref().ok_or_else(|| ApiError::Format("commits are sealed with the vault key: give the client a chain first".into()))?;
        let head = match known_head {
            Some(head) => head,
            None => self.get_head(vault_id).await?,
        };
        let seq = head.as_ref().map(|h| h.seq).unwrap_or(0) + 1;
        let seal = chain.seal(seq, head.as_ref().and_then(|h| h.seal.as_deref()), parents, root_hash, note)?;
        let path = format!("/vault/{vault_id}/commit");
        let response = self.send(e::Commit { vault_id, parents, root_hash, seq, seal: &seal, note, delete_epoch: self.delete_epoch() }).await?;
        if response.status == 409 {
            let body: Value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
            let current_head = body.get("current_head").filter(|v| !v.is_null()).map(|v| serde_json::from_value(v.clone())).transpose()?;
            if body["error"] == "delete_epoch_changed" {
                return Err(ApiError::DeleteEpochChanged { epoch: body["delete_epoch"].as_u64().unwrap_or(0), current_head });
            }
            return Err(ApiError::CommitConflict { current_head });
        }
        if response.status != 201 {
            return Err(Self::failure(&format!("POST {path}"), &response));
        }
        let record: CommitRecord = Self::parse(&response)?;
        chain.pin(vault_id, &record).await?;
        Ok(record)
    }

    /// Every leaf commit for the vault. Exactly one when there's no pending offline fork.
    pub async fn get_heads(&self, vault_id: &str) -> ApiResult<HeadsResponse> {
        let epoch = self.chain.as_ref().map(|c| c.pin_epoch());
        let path = format!("/vault/{vault_id}/heads");
        let response = self.send(e::GetHeads { vault_id }).await?;
        if response.status != 200 {
            return Err(Self::failure(&format!("GET {path}"), &response));
        }
        let heads: HeadsResponse = Self::parse(&response)?;
        if let (Some(head), Some(chain)) = (&heads.head, &self.chain) {
            chain.check_head(self, vault_id, head.as_ref(), epoch).await?;
        }
        Ok(heads)
    }

    pub async fn history(&self, vault_id: &str, cursor: u64, limit: u64) -> ApiResult<HistoryPage> {
        let response = self.send(e::History { vault_id, cursor, limit }).await?;
        if response.status != 200 {
            return Err(Self::failure(&format!("GET /vault/{vault_id}/history"), &response));
        }
        Self::parse(&response)
    }

    /// Commits oldest first, numbered from 1, starting after the `after`th.
    pub async fn commits_after(&self, vault_id: &str, after: u64, limit: u64) -> ApiResult<CommitsPage> {
        let response = self.send(e::CommitsAfter { vault_id, after, limit }).await?;
        if response.status != 200 {
            return Err(Self::failure(&format!("GET /vault/{vault_id}/commits"), &response));
        }
        Self::parse(&response)
    }

    pub async fn rollback(&self, vault_id: &str, target_root_hash: &str) -> ApiResult<CommitRecord> {
        let chain = self.chain.as_ref().ok_or_else(|| ApiError::Format("commits are sealed with the vault key: give the client a chain first".into()))?;
        let Some(head) = self.get_head(vault_id).await? else {
            return Err(ApiError::Api { message: format!("POST /vault/{vault_id}/rollback failed: vault has no commits"), status: Some(404), code: None });
        };
        let seq = head.seq + 1;
        let seal = chain.seal(seq, head.seal.as_deref(), std::slice::from_ref(&head.root_hash), target_root_hash, None)?;
        let path = format!("/vault/{vault_id}/rollback");
        let response = self.send(e::Rollback { vault_id, root_hash: target_root_hash, seq, seal: &seal }).await?;
        if response.status != 201 {
            return Err(Self::failure(&format!("POST {path}"), &response));
        }
        let record: CommitRecord = Self::parse(&response)?;
        chain.pin(vault_id, &record).await?;
        Ok(record)
    }

    // ---- permanent deletion

    pub async fn blob_config(&self, vault_id: &str) -> ApiResult<BlobConfig> {
        let path = format!("/vault/{vault_id}/blob/config");
        let response = self.send(e::BlobConfig { vault_id }).await?;
        match response.status {
            200 => Self::parse(&response),
            400 | 404 => Ok(BlobConfig { pack_size: -1, ..Default::default() }),
            _ => Err(Self::failure(&format!("GET {path}"), &response)),
        }
    }

    /// Permanently removes `hashes` from the vault, only while it still has `head_n` commits and
    /// its deletion epoch is `epoch`. At most 10,000 at a time.
    pub async fn delete_blobs(&self, vault_id: &str, hashes: &[String], head_n: u64, epoch: u64) -> ApiResult<BlobDeleteResult> {
        let path = format!("/vault/{vault_id}/blob/delete");
        let response = self.send(e::DeleteBlobs { vault_id, hashes, head_n, delete_epoch: epoch }).await?;
        if response.status == 409 {
            let body: Value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
            return Err(match body["error"].as_str() {
                Some("head_moved") => ApiError::HeadMoved { head_n: body["head_n"].as_u64().unwrap_or(0) },
                _ => ApiError::DeleteEpochChanged { epoch: body["delete_epoch"].as_u64().unwrap_or(0), current_head: None },
            });
        }
        if response.status != 200 {
            return Err(Self::failure(&format!("POST {path}"), &response));
        }
        Self::parse(&response)
    }

    // ---- index pointers

    pub async fn get_index_pointer(&self, vault_id: &str, name: &str) -> ApiResult<Option<IndexPointer>> {
        let path = format!("/vault/{vault_id}/index/{}", path_name(name)?);
        let response = self.send(e::GetIndexPointer { vault_id, name }).await?;
        match response.status {
            404 => Ok(None),
            200 => Ok(Some(Self::parse(&response)?)),
            _ => Err(Self::failure(&format!("GET {path}"), &response)),
        }
    }

    /// Moves an index's pointer to `root_hash` (covering commits up to `covers_n`) if it is still
    /// at `expected_version` (0 when there is none yet).
    #[allow(clippy::too_many_arguments)]
    pub async fn put_index_pointer(
        &self,
        vault_id: &str,
        name: &str,
        expected_version: u64,
        covers_n: u64,
        covers_root: &str,
        root_hash: &str,
        seal: &str,
    ) -> ApiResult<IndexPointer> {
        let path = format!("/vault/{vault_id}/index/{}", path_name(name)?);
        let response = self.send(e::PutIndexPointer { vault_id, name, expected_version, covers_n, covers_root, root_hash, seal }).await?;
        if response.status == 409 {
            let current = serde_json::from_slice::<Value>(&response.body)
                .ok()
                .and_then(|v| v.get("current").cloned())
                .filter(|v| !v.is_null())
                .map(serde_json::from_value)
                .transpose()?;
            return Err(ApiError::IndexPointerConflict { current });
        }
        if response.status != 200 {
            return Err(Self::failure(&format!("PUT {path}"), &response));
        }
        Self::parse(&response)
    }

    // ---- leases

    async fn lease_call<W: Wire>(&self, vault_id: &str, action: &str, wire: W) -> ApiResult<LeaseClaim> {
        let path = format!("/vault/{vault_id}/leases/{action}");
        let response = self.send(wire).await?;
        if response.status == 409 {
            let json: Value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
            let held = json["code"] == "lease_held";
            return Ok(LeaseClaim {
                outcome: if held { LeaseOutcome::Held } else { LeaseOutcome::Lost },
                epoch: 0,
                ttl_ms: 0,
                retry_after_ms: json["retry_after_ms"].as_u64().unwrap_or(0),
            });
        }
        if response.status != 200 {
            return Err(Self::failure(&format!("POST {path}"), &response));
        }
        Self::parse(&response)
    }

    pub async fn claim_lease(&self, vault_id: &str, lease: &str, holder: &str, revision: &str) -> ApiResult<LeaseClaim> {
        self.lease_call(vault_id, "claim", e::ClaimLease { vault_id, lease, holder, revision }).await
    }

    pub async fn renew_lease(&self, vault_id: &str, lease: &str, holder: &str, epoch: u64, revision: &str) -> ApiResult<LeaseClaim> {
        self.lease_call(vault_id, "renew", e::RenewLease { vault_id, lease, holder, epoch, revision }).await
    }

    pub async fn complete_lease(&self, vault_id: &str, lease: &str, holder: &str, epoch: u64, revision: &str) -> ApiResult<()> {
        let path = format!("/vault/{vault_id}/leases/complete");
        let response = self.send(e::CompleteLease { vault_id, lease, holder, epoch, revision }).await?;
        if response.status != 204 {
            return Err(Self::failure(&format!("POST {path}"), &response));
        }
        Ok(())
    }

    pub async fn release_lease(&self, vault_id: &str, lease: &str, holder: &str, epoch: u64) -> ApiResult<()> {
        let path = format!("/vault/{vault_id}/leases/release");
        let response = self.send(e::ReleaseLease { vault_id, lease, holder, epoch }).await?;
        if response.status != 204 {
            return Err(Self::failure(&format!("POST {path}"), &response));
        }
        Ok(())
    }

    // ---- account

    /// The account's salt, public key and wrapped keys as the server sends them (JSON text), for
    /// a copy kept beside a mirror of the vault.
    pub async fn account_keys_json(&self) -> ApiResult<String> {
        let response = self.send(e::AccountKeys {}).await?;
        if response.status != 200 {
            return Err(Self::failure("GET /account/keys", &response));
        }
        Ok(response.text())
    }

    /// The account's sealed mirror settings, one per mirror.
    pub async fn get_mirror_configs(&self) -> ApiResult<Vec<MirrorConfigRecord>> {
        let response = self.send(e::MirrorConfigs {}).await?;
        if response.status != 200 {
            return Err(Self::failure("GET /account/mirrors", &response));
        }
        let body: Value = serde_json::from_slice(&response.body)?;
        Ok(serde_json::from_value(body["mirrors"].clone())?)
    }

    /// Saves `sealed_hex` as mirror `slot`'s settings if they are still at `expected_version` (0
    /// for a new mirror).
    pub async fn put_mirror_config(&self, slot: &str, expected_version: u64, sealed_hex: &str) -> ApiResult<MirrorConfigRecord> {
        let path = format!("/account/mirrors/{}", path_name(slot)?);
        let response = self.send(e::PutMirrorConfig { slot, expected_version, sealed_hex }).await?;
        if response.status == 409 {
            let current = serde_json::from_slice::<Value>(&response.body)
                .ok()
                .and_then(|v| v.get("current").cloned())
                .filter(|v| !v.is_null())
                .map(serde_json::from_value)
                .transpose()?;
            return Err(ApiError::MirrorConfigConflict { current });
        }
        if response.status != 200 {
            return Err(Self::failure(&format!("PUT {path}"), &response));
        }
        Self::parse(&response)
    }

    /// Forgets mirror `slot`'s settings if they are still at `expected_version`.
    pub async fn delete_mirror_config(&self, slot: &str, expected_version: u64) -> ApiResult<()> {
        let path = format!("/account/mirrors/{}?expectedVersion={expected_version}", path_name(slot)?);
        let response = self.send(e::DeleteMirrorConfig { slot, expected_version }).await?;
        if response.status == 409 {
            return Err(ApiError::MirrorConfigConflict { current: None });
        }
        if response.status != 204 {
            return Err(Self::failure(&format!("DELETE {path}"), &response));
        }
        Ok(())
    }

    /// The salt `username`'s password is stretched with. Unknown usernames get a stable decoy, so
    /// this does not reveal which accounts exist.
    pub async fn kdf_salt(&self, username: &str) -> ApiResult<String> {
        let body = self.json(e::KdfSalt { username }, &[200]).await?;
        body["kdf_salt_hex"].as_str().map(String::from).ok_or_else(|| ApiError::Format("no salt in the answer".into()))
    }

    /// Creates an account and signs in as it. A 409 means the username is taken.
    #[allow(clippy::too_many_arguments)]
    pub async fn register(
        &self,
        username: &str,
        kdf_salt_hex: &str,
        login_key_hex: &str,
        public_key_hex: &str,
        wrapped_private_key_hex: &str,
        wrapped_vault_key_hex: &str,
        invite_code: Option<&str>,
    ) -> ApiResult<AccountSession> {
        let body = e::Register { username, kdf_salt_hex, login_key_hex, public_key_hex, wrapped_private_key_hex, wrapped_vault_key_hex, invite_code };
        let session: AccountSession = serde_json::from_value(self.json(body, &[201]).await?)?;
        self.set_token(Some(session.token.clone()));
        Ok(session)
    }

    /// Signs in. A wrong username or password is an error with `code` `invalid_credentials`.
    pub async fn login(&self, username: &str, login_key_hex: &str) -> ApiResult<AccountSession> {
        let session: AccountSession = serde_json::from_value(self.json(e::Login { username, login_key_hex }, &[200]).await?)?;
        self.set_token(Some(session.token.clone()));
        Ok(session)
    }

    pub async fn logout(&self) -> ApiResult<()> {
        let result = self.json(e::Logout {}, &[204]).await;
        self.set_token(None);
        result.map(|_| ())
    }

    /// The signed-in account and its usage against its limits.
    pub async fn account(&self) -> ApiResult<AccountInfo> {
        Ok(serde_json::from_value(self.json(e::Account {}, &[200]).await?)?)
    }

    /// Replaces the login key and re-wraps both keys under the new password's key. The keys
    /// themselves do not change, so no content is touched. Ends the account's other sessions.
    pub async fn change_password(
        &self,
        current_login_key_hex: &str,
        new_login_key_hex: &str,
        kdf_salt_hex: &str,
        wrapped_private_key_hex: &str,
        wrapped_vault_key_hex: &str,
    ) -> ApiResult<()> {
        let body = e::ChangePassword { current_login_key_hex, new_login_key_hex, kdf_salt_hex, wrapped_private_key_hex, wrapped_vault_key_hex };
        self.json(body, &[204]).await.map(|_| ())
    }

    /// Sets the account's recovery phrase, replacing any before: the recovery login key and both
    /// keys wrapped under the recovery key. A wrong current login key is an error with `code`
    /// `invalid_credentials`.
    pub async fn set_recovery(
        &self,
        current_login_key_hex: &str,
        recovery_login_key_hex: &str,
        wrapped_private_key_hex: &str,
        wrapped_vault_key_hex: &str,
    ) -> ApiResult<()> {
        let body = e::SetRecovery { current_login_key_hex, recovery_login_key_hex, wrapped_private_key_hex, wrapped_vault_key_hex };
        self.json(body, &[204]).await.map(|_| ())
    }

    /// The account's keys wrapped under the recovery key: (private key, vault key), hex. A wrong
    /// username or recovery phrase is an error with `code` `invalid_credentials`.
    pub async fn recovery_keys(&self, username: &str, recovery_login_key_hex: &str) -> ApiResult<(String, String)> {
        let answer = self.json(e::RecoveryKeys { username, recovery_login_key_hex }, &[200]).await?;
        let field = |name: &str| answer[name].as_str().map(String::from).ok_or_else(|| ApiError::Format(format!("no {name} in the answer")));
        Ok((field("wrapped_private_key_hex")?, field("wrapped_vault_key_hex")?))
    }

    /// Sets a new password with the recovery phrase and signs in; the account's other sessions end.
    pub async fn reset_password(
        &self,
        username: &str,
        recovery_login_key_hex: &str,
        new_login_key_hex: &str,
        kdf_salt_hex: &str,
        wrapped_private_key_hex: &str,
        wrapped_vault_key_hex: &str,
    ) -> ApiResult<AccountSession> {
        let body = e::ResetPassword { username, recovery_login_key_hex, new_login_key_hex, kdf_salt_hex, wrapped_private_key_hex, wrapped_vault_key_hex };
        let session: AccountSession = serde_json::from_value(self.json(body, &[200]).await?)?;
        self.set_token(Some(session.token.clone()));
        Ok(session)
    }
}
