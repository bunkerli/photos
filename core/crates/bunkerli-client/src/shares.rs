//! Share links: the owner's routes (`/vault/<id>/shares`, with a session token) and the public
//! ones a link opens (`/share/<id>`, no account). Bodies are ciphertext and hashes only.

use std::collections::BTreeMap;

use base64::Engine;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD, URL_SAFE, URL_SAFE_NO_PAD};
use bunkerli_crypto::crypto::Key;
use bunkerli_crypto::seals;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::client::Client;
use bunkerli_wire::endpoints as e;
use crate::error::{ApiError, ApiResult};

/// Decodes base64 with or without padding, as the Dart `base64Url.normalize` did.
pub fn url_decode(text: &str) -> ApiResult<Vec<u8>> {
    const ANY: GeneralPurpose = GeneralPurpose::new(
        &base64::alphabet::URL_SAFE,
        GeneralPurposeConfig::new().with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent),
    );
    ANY.decode(text.trim()).map_err(|e| ApiError::Format(format!("not base64: {e}")))
}

// ---- the link

/// `https://<web host>/s/<shareId>#<key>`: the id names the share on the server; the key, in the
/// fragment a browser never sends, opens it. With a passcode, the fragment is `p.<wrapped key>`
/// and the passcode must be given to unwrap it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShareLink {
    pub share_id: String,
    pub fragment: String,
}

impl ShareLink {
    pub const PATH_PREFIX: &'static str = "/s/";
    pub const PASSCODE_MARKER: &'static str = "p.";

    pub fn needs_passcode(&self) -> bool {
        self.fragment.starts_with(Self::PASSCODE_MARKER)
    }

    pub fn key_bytes(&self) -> ApiResult<Vec<u8>> {
        if self.needs_passcode() {
            return Err(ApiError::Format("this link needs its passcode".into()));
        }
        url_decode(&self.fragment)
    }

    pub fn encode_key(key: &[u8]) -> String {
        URL_SAFE_NO_PAD.encode(key)
    }

    /// `web_host` is the origin, like `https://app.example`.
    pub fn to_url(&self, web_host: &str) -> String {
        format!("{}{}{}#{}", web_host.trim_end_matches('/'), Self::PATH_PREFIX, self.share_id, self.fragment)
    }

    /// `None` when `url` is not a share link.
    pub fn parse(url: &str) -> Option<ShareLink> {
        let (before, fragment) = url.split_once('#')?;
        let path = before.split_once("://").map(|(_, rest)| rest.find('/').map(|i| &rest[i..]).unwrap_or("")).unwrap_or(before);
        let path = path.split('?').next().unwrap_or("");
        let id = path.strip_prefix(Self::PATH_PREFIX)?.split('/').next()?;
        let valid = id.len() == 32 && id.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'));
        (valid && !fragment.is_empty()).then(|| ShareLink { share_id: id.into(), fragment: fragment.into() })
    }
}

// ---- the bundle

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShareMode {
    Frozen,
    Live,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShareMember {
    #[serde(rename = "id")]
    pub entry_id: String,
    pub kind: String,
    pub name: String,
    pub hash: String,
    pub size: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chunks: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified: Option<i64>,
}

/// What a share link opens: the shared items and, for every blob a reader needs, the key that
/// opens that one blob (never the vault key). Sealed under the random key carried in the link.
#[derive(Clone, Debug, PartialEq)]
pub struct ShareBundle {
    pub title: String,
    pub mode: ShareMode,
    pub members: Vec<ShareMember>,
    pub blob_keys: BTreeMap<String, Vec<u8>>,
    pub version: u64,
    pub allow_contributions: bool,
}

pub const BUNDLE_FORMAT: &str = "bunkerli-share/1";

impl ShareBundle {
    pub fn new_share_id() -> String {
        let mut bytes = [0u8; 16];
        bunkerli_crypto::rng::fill(&mut bytes);
        hex::encode(bytes)
    }

    pub fn generate_key() -> Key {
        let mut key = [0u8; 32];
        bunkerli_crypto::rng::fill(&mut key);
        key
    }

    pub fn to_json(&self) -> Value {
        json!({
            "format": BUNDLE_FORMAT,
            "title": self.title,
            "mode": self.mode,
            "version": self.version,
            "contribute": self.allow_contributions,
            "members": self.members,
            "keys": self.blob_keys.iter().map(|(h, k)| (h.clone(), URL_SAFE.encode(k))).collect::<BTreeMap<_, _>>(),
        })
    }

    pub fn from_json(json: &Value) -> ApiResult<ShareBundle> {
        if json["format"] != BUNDLE_FORMAT {
            return Err(ApiError::Format(format!("unsupported share format {}", json["format"])));
        }
        let bad = |what: &str| ApiError::Format(format!("a share bundle has no {what}"));
        let keys: BTreeMap<String, String> = serde_json::from_value(json["keys"].clone())?;
        Ok(ShareBundle {
            title: json["title"].as_str().ok_or_else(|| bad("title"))?.into(),
            mode: serde_json::from_value(json["mode"].clone())?,
            version: json["version"].as_u64().ok_or_else(|| bad("version"))?,
            allow_contributions: json["contribute"].as_bool().unwrap_or(false),
            members: serde_json::from_value(json["members"].clone())?,
            blob_keys: keys.into_iter().map(|(h, k)| Ok((h, url_decode(&k)?))).collect::<ApiResult<_>>()?,
        })
    }

    pub fn seal(&self, share_key: &Key) -> Vec<u8> {
        seals::seal_share_bundle(share_key, &self.to_json().to_string())
    }

    pub fn open(sealed: &[u8], share_key: &Key) -> ApiResult<ShareBundle> {
        let text = seals::open_share_bundle(share_key, sealed)?;
        ShareBundle::from_json(&serde_json::from_str(&text)?)
    }
}

// ---- the routes

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShareSummary {
    pub id: String,
    pub version: u64,
    pub owner_sealed: Vec<u8>,
    pub contributions: bool,
    pub max_files: u64,
    pub max_bytes: u64,
    pub files_used: u64,
    pub bytes_used: u64,
    pub expires_at: Option<i64>,
    pub inbox_count: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InboxEntry {
    pub hash: String,
    pub size: u64,
    pub note: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OpenedShare {
    pub version: u64,
    pub contributions: bool,
    pub sealed_bundle: Vec<u8>,
}

/// What a share is published with.
pub struct Publish<'a> {
    pub share_id: &'a str,
    pub expected_version: u64,
    pub sealed_bundle: &'a [u8],
    pub owner_sealed: &'a [u8],
    /// Every blob hash (hex) the link may read.
    pub readable: &'a [String],
    pub contribute_token: Option<&'a [u8]>,
    pub max_files: u64,
    pub max_bytes: u64,
    pub expires_at: Option<i64>,
}

pub fn token_hash(token: &[u8]) -> String {
    hex::encode(Sha256::digest(token))
}

const BLOB_HEADER_BYTES: usize = 73;

impl Client {
    fn owner_shares(vault_id: &str) -> String {
        format!("/vault/{vault_id}/shares")
    }

    /// Creates a share (`expected_version` 0) or replaces its bundle. Returns the new version;
    /// `ApiError::ShareVersionConflict` if the server has a different one.
    pub async fn publish_share(&self, vault_id: &str, p: &Publish<'_>) -> ApiResult<u64> {
        let path = format!("{}/{}", Self::owner_shares(vault_id), p.share_id);
        let response = self
            .send(e::PublishShare {
                vault_id,
                share_id: p.share_id,
                expected_version: p.expected_version,
                sealed_bundle: p.sealed_bundle,
                owner_sealed: p.owner_sealed,
                readable: p.readable,
                contribute_token_hash: p.contribute_token.map(token_hash),
                max_files: p.max_files,
                max_bytes: p.max_bytes,
                expires_at: p.expires_at,
            })
            .await?;
        if response.status == 409 && response.text().contains("\"version\"") {
            let current: Value = serde_json::from_slice(&response.body)?;
            return Err(ApiError::ShareVersionConflict { current_version: current["version"].as_u64().unwrap_or(0) });
        }
        if response.status != 200 {
            return Err(Self::failure(&format!("PUT {path}"), &response));
        }
        let ok: Value = serde_json::from_slice(&response.body)?;
        ok["version"].as_u64().ok_or_else(|| ApiError::Format("no version in the answer".into()))
    }

    pub async fn list_shares(&self, vault_id: &str) -> ApiResult<Vec<ShareSummary>> {
        let path = Self::owner_shares(vault_id);
        let response = self.send(e::ListShares { vault_id }).await?;
        if response.status != 200 {
            return Err(Self::failure(&format!("GET {path}"), &response));
        }
        let body: Value = serde_json::from_slice(&response.body)?;
        let mut out = Vec::new();
        for s in body["shares"].as_array().into_iter().flatten() {
            let u = |k: &str| s[k].as_u64().ok_or_else(|| ApiError::Format(format!("a share has no {k}")));
            out.push(ShareSummary {
                id: s["id"].as_str().unwrap_or("").into(),
                version: u("version")?,
                owner_sealed: STANDARD.decode(s["owner_sealed"].as_str().unwrap_or("")).map_err(|e| ApiError::Format(e.to_string()))?,
                contributions: s["contributions"].as_bool().unwrap_or(false),
                max_files: u("max_files")?,
                max_bytes: u("max_bytes")?,
                files_used: u("files_used")?,
                bytes_used: u("bytes_used")?,
                expires_at: s["expires_at"].as_i64(),
                inbox_count: u("inbox_count")?,
            });
        }
        Ok(out)
    }

    pub async fn delete_share(&self, vault_id: &str, share_id: &str) -> ApiResult<()> {
        let path = format!("{}/{share_id}", Self::owner_shares(vault_id));
        let response = self.send(e::DeleteShare { vault_id, share_id }).await?;
        if response.status != 204 && response.status != 404 {
            return Err(Self::failure(&format!("DELETE {path}"), &response));
        }
        Ok(())
    }

    pub async fn share_inbox(&self, vault_id: &str, share_id: &str) -> ApiResult<Vec<InboxEntry>> {
        let response = self.send(e::ShareInbox { vault_id, share_id }).await?;
        if response.status != 200 {
            return Err(Self::failure("GET inbox", &response));
        }
        let body: Value = serde_json::from_slice(&response.body)?;
        body["items"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|i| {
                Ok(InboxEntry {
                    hash: i["hash"].as_str().unwrap_or("").into(),
                    size: i["size"].as_u64().unwrap_or(0),
                    note: STANDARD.decode(i["meta"].as_str().unwrap_or("")).map_err(|e| ApiError::Format(e.to_string()))?,
                })
            })
            .collect()
    }

    pub async fn ack_inbox(&self, vault_id: &str, share_id: &str, hashes: &[String]) -> ApiResult<()> {
        if hashes.is_empty() {
            return Ok(());
        }
        let response = self.send(e::AckInbox { vault_id, share_id, hashes }).await?;
        if response.status != 204 {
            return Err(Self::failure("POST inbox/ack", &response));
        }
        Ok(())
    }

    /// The first 73 bytes of each of the owner's blobs (`None` when the vault has none), in the
    /// order asked; what a chunk key is derived from.
    pub async fn blob_headers(&self, vault_id: &str, hashes: &[String]) -> ApiResult<Vec<Option<Vec<u8>>>> {
        let mut out = Vec::new();
        for part in hashes.chunks(1024) {
            let response = self.send(e::BlobHeaders { vault_id, hashes: part }).await?;
            if response.status != 200 {
                return Err(Self::failure("POST blob/headers", &response));
            }
            let bytes = &response.body;
            let mut offset = 0;
            for _ in part {
                let present = *bytes.get(offset).ok_or_else(|| ApiError::Format("blob headers end early".into()))? == 1;
                offset += 1;
                if present {
                    let end = offset + BLOB_HEADER_BYTES;
                    out.push(Some(bytes.get(offset..end).ok_or_else(|| ApiError::Format("blob headers end early".into()))?.to_vec()));
                    offset = end;
                } else {
                    out.push(None);
                }
            }
        }
        Ok(out)
    }

    pub async fn owner_blob(&self, vault_id: &str, hash: &str) -> ApiResult<Vec<u8>> {
        let response = self.send(e::GetBlob { vault_id, hash }).await?;
        if response.status != 200 {
            return Err(Self::failure("GET blob", &response));
        }
        Ok(response.body)
    }

    /// `None` when the share is gone, expired or revoked.
    pub async fn open_share(&self, share_id: &str) -> ApiResult<Option<OpenedShare>> {
        let response = self.send(e::OpenShare { share_id }).await?;
        if response.status == 404 {
            return Ok(None);
        }
        if response.status != 200 {
            return Err(Self::failure(&format!("GET /share/{share_id}"), &response));
        }
        Ok(Some(OpenedShare {
            version: response.header("x-share-version").and_then(|v| v.parse().ok()).unwrap_or(0),
            contributions: response.header("x-share-contribute") == Some("1"),
            sealed_bundle: response.body,
        }))
    }

    pub async fn read_share_blob(&self, share_id: &str, hash: &str) -> ApiResult<Vec<u8>> {
        let response = self.send(e::ReadShareBlob { share_id, hash }).await?;
        if response.status != 200 {
            return Err(Self::failure(&format!("GET /share/{share_id}/blob"), &response));
        }
        Ok(response.body)
    }

    pub async fn contribute(&self, share_id: &str, hash: &str, sealed_file: Vec<u8>, note: &[u8], contribute_token: &[u8]) -> ApiResult<()> {
        let contribution = e::Contribute { share_id, hash, token_hex: hex::encode(contribute_token), note_base64: URL_SAFE_NO_PAD.encode(note), sealed_file };
        let response = self.send(contribution).await?;
        if response.status != 200 {
            return Err(Self::failure(&format!("PUT /share/{share_id}/contribute"), &response));
        }
        Ok(())
    }
}
