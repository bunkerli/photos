//! Every request a Bunkerli server is sent, and what class of data each part of it is
//! (`bunkerli_wire`). The client, the blob store and the mirror all send these and nothing else.

use crate::{Error, Wire};
use serde_json::json;

// ---- the commit log

#[derive(Wire)]
#[wire(method = "GET", route = "/vault/{vault_id}/head")]
pub struct GetHead<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
}

#[derive(Wire)]
#[wire(method = "GET", route = "/vault/{vault_id}/heads")]
pub struct GetHeads<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
}

#[derive(Wire)]
#[wire(method = "POST", route = "/vault/{vault_id}/commit")]
pub struct Commit<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(hash)]
    pub parents: &'a [String],
    #[wire(hash)]
    pub root_hash: &'a str,
    #[wire(protocol)]
    pub seq: u64,
    #[wire(ciphertext, reason = "the commit chain's MAC under the vault key")]
    pub seal: &'a str,
    #[wire(ciphertext)]
    pub note: Option<&'a str>,
    #[wire(protocol)]
    pub delete_epoch: Option<u64>,
}

#[derive(Wire)]
#[wire(method = "POST", route = "/vault/{vault_id}/rollback")]
pub struct Rollback<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(hash)]
    pub root_hash: &'a str,
    #[wire(protocol)]
    pub seq: u64,
    #[wire(ciphertext, reason = "the commit chain's MAC under the vault key")]
    pub seal: &'a str,
}

#[derive(Wire)]
#[wire(method = "GET", route = "/vault/{vault_id}/history")]
pub struct History<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(protocol, query)]
    pub cursor: u64,
    #[wire(protocol, query)]
    pub limit: u64,
}

#[derive(Wire)]
#[wire(method = "GET", route = "/vault/{vault_id}/commits")]
pub struct CommitsAfter<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(protocol, query)]
    pub after: u64,
    #[wire(protocol, query)]
    pub limit: u64,
}

// ---- index pointers

#[derive(Wire)]
#[wire(method = "GET", route = "/vault/{vault_id}/index/{name}")]
pub struct GetIndexPointer<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(protocol, reason = "which index: a fixed name per app")]
    pub name: &'a str,
}

#[derive(Wire)]
#[wire(method = "PUT", route = "/vault/{vault_id}/index/{name}")]
pub struct PutIndexPointer<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(protocol, reason = "which index: a fixed name per app")]
    pub name: &'a str,
    #[wire(protocol)]
    pub expected_version: u64,
    #[wire(protocol)]
    pub covers_n: u64,
    #[wire(hash)]
    pub covers_root: &'a str,
    #[wire(hash)]
    pub root_hash: &'a str,
    #[wire(ciphertext, reason = "the pointer's MAC under the vault key")]
    pub seal: &'a str,
}

// ---- blobs

#[derive(Wire)]
#[wire(method = "GET", route = "/vault/{vault_id}/blob/config")]
pub struct BlobConfig<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
}

#[derive(Wire)]
#[wire(method = "GET", route = "/vault/{vault_id}/blob/{hash}")]
pub struct GetBlob<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(hash)]
    pub hash: &'a str,
}

#[derive(Wire)]
#[wire(method = "POST", route = "/vault/{vault_id}/blob/read")]
pub struct ReadBlobs<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(hash)]
    pub hashes: &'a [String],
}

#[derive(Wire)]
#[wire(method = "POST", route = "/vault/{vault_id}/blob/headers")]
pub struct BlobHeaders<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(hash)]
    pub hashes: &'a [String],
}

#[derive(Wire)]
#[wire(method = "POST", route = "/vault/{vault_id}/blob/exists")]
pub struct BlobsExist<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(hash)]
    pub hashes: &'a [String],
}

#[derive(Wire)]
#[wire(method = "PUT", route = "/vault/{vault_id}/blob/{hash}")]
pub struct PutBlob<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(hash)]
    pub hash: &'a str,
    #[wire(ciphertext, body)]
    pub bytes: Vec<u8>,
}

/// Blobs framed as the server's pack records: `hash (32 bytes) ‖ length (u32, little-endian) ‖
/// ciphertext`, back to back.
#[derive(Wire)]
#[wire(method = "POST", route = "/vault/{vault_id}/blob/batch", encode = "pack")]
pub struct PutBlobBatch<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(ciphertext, reason = "each blob's hash, length and ciphertext")]
    pub items: &'a [&'a (String, Vec<u8>)],
}

fn pack(batch: &PutBlobBatch<'_>) -> Result<Vec<u8>, Error> {
    let mut body = Vec::with_capacity(batch.items.iter().map(|item| 36 + item.1.len()).sum());
    for (hash, bytes) in batch.items.iter().map(|item| (&item.0, &item.1)) {
        let raw = hex::decode(hash).ok().filter(|raw| raw.len() == 32).ok_or_else(|| Error(format!("not a blob hash: {hash}")))?;
        body.extend_from_slice(&raw);
        body.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        body.extend_from_slice(bytes);
    }
    Ok(body)
}

#[derive(Wire)]
#[wire(method = "POST", route = "/vault/{vault_id}/blob/delete")]
pub struct DeleteBlobs<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(hash)]
    pub hashes: &'a [String],
    #[wire(protocol)]
    pub head_n: u64,
    #[wire(protocol)]
    pub delete_epoch: u64,
}

// ---- leases

#[derive(Wire)]
#[wire(method = "POST", route = "/vault/{vault_id}/leases/claim")]
pub struct ClaimLease<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(hash, reason = "keyed with the vault key (seals::lease)")]
    pub lease: &'a str,
    #[wire(hash, reason = "keyed with the vault key (seals::holder)")]
    pub holder: &'a str,
    #[wire(hash, reason = "keyed with the vault key (seals::revision)")]
    pub revision: &'a str,
}

#[derive(Wire)]
#[wire(method = "POST", route = "/vault/{vault_id}/leases/renew")]
pub struct RenewLease<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(hash, reason = "keyed with the vault key (seals::lease)")]
    pub lease: &'a str,
    #[wire(hash, reason = "keyed with the vault key (seals::holder)")]
    pub holder: &'a str,
    #[wire(protocol)]
    pub epoch: u64,
    #[wire(hash, reason = "keyed with the vault key (seals::revision)")]
    pub revision: &'a str,
}

#[derive(Wire)]
#[wire(method = "POST", route = "/vault/{vault_id}/leases/complete")]
pub struct CompleteLease<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(hash, reason = "keyed with the vault key (seals::lease)")]
    pub lease: &'a str,
    #[wire(hash, reason = "keyed with the vault key (seals::holder)")]
    pub holder: &'a str,
    #[wire(protocol)]
    pub epoch: u64,
    #[wire(hash, reason = "keyed with the vault key (seals::revision)")]
    pub revision: &'a str,
}

#[derive(Wire)]
#[wire(method = "POST", route = "/vault/{vault_id}/leases/release")]
pub struct ReleaseLease<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(hash, reason = "keyed with the vault key (seals::lease)")]
    pub lease: &'a str,
    #[wire(hash, reason = "keyed with the vault key (seals::holder)")]
    pub holder: &'a str,
    #[wire(protocol)]
    pub epoch: u64,
}

/// A mirror's run lease (`mirror::lease`): `epoch` only when renewing.
#[derive(Wire)]
#[wire(method = "POST", route = "/vault/{vault_id}/mirror/{mirror_id}/lease")]
pub struct MirrorLease<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(protocol, reason = "a random id the device chose for the mirror")]
    pub mirror_id: &'a str,
    #[wire(protocol, reason = "a random id for the running device")]
    pub holder: &'a str,
    #[wire(protocol)]
    pub epoch: Option<u64>,
}

#[derive(Wire)]
#[wire(method = "POST", route = "/vault/{vault_id}/mirror/{mirror_id}/release")]
pub struct MirrorRelease<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(protocol, reason = "a random id the device chose for the mirror")]
    pub mirror_id: &'a str,
    #[wire(protocol, reason = "a random id for the running device")]
    pub holder: &'a str,
    #[wire(protocol)]
    pub epoch: u64,
}

// ---- account

#[derive(Wire)]
#[wire(method = "GET", route = "/account")]
pub struct Account {}

#[derive(Wire)]
#[wire(method = "GET", route = "/account/keys")]
pub struct AccountKeys {}

#[derive(Wire)]
#[wire(method = "GET", route = "/account/mirrors")]
pub struct MirrorConfigs {}

#[derive(Wire)]
#[wire(method = "PUT", route = "/account/mirrors/{slot}")]
pub struct PutMirrorConfig<'a> {
    #[wire(protocol, reason = "a random id the device chose for the mirror")]
    pub slot: &'a str,
    #[wire(protocol)]
    pub expected_version: u64,
    #[wire(ciphertext)]
    pub sealed_hex: &'a str,
}

#[derive(Wire)]
#[wire(method = "DELETE", route = "/account/mirrors/{slot}")]
pub struct DeleteMirrorConfig<'a> {
    #[wire(protocol, reason = "a random id the device chose for the mirror")]
    pub slot: &'a str,
    #[wire(protocol, query, rename = "expectedVersion")]
    pub expected_version: u64,
}

#[derive(Wire)]
#[wire(method = "POST", route = "/auth/salt")]
pub struct KdfSalt<'a> {
    #[wire(plaintext, reason = "the account's name: the server finds the account by it")]
    pub username: &'a str,
}

#[derive(Wire)]
#[wire(method = "POST", route = "/auth/register")]
pub struct Register<'a> {
    #[wire(plaintext, reason = "the account's name: the server finds the account by it")]
    pub username: &'a str,
    #[wire(protocol)]
    pub kdf_salt_hex: &'a str,
    #[wire(credential)]
    pub login_key_hex: &'a str,
    #[wire(protocol)]
    pub public_key_hex: &'a str,
    #[wire(ciphertext)]
    pub wrapped_private_key_hex: &'a str,
    #[wire(ciphertext)]
    pub wrapped_vault_key_hex: &'a str,
    #[wire(credential)]
    pub invite_code: Option<&'a str>,
}

#[derive(Wire)]
#[wire(method = "POST", route = "/auth/login")]
pub struct Login<'a> {
    #[wire(plaintext, reason = "the account's name: the server finds the account by it")]
    pub username: &'a str,
    #[wire(credential)]
    pub login_key_hex: &'a str,
}

#[derive(Wire)]
#[wire(method = "POST", route = "/auth/logout")]
pub struct Logout {}

#[derive(Wire)]
#[wire(method = "POST", route = "/account/password")]
pub struct ChangePassword<'a> {
    #[wire(credential)]
    pub current_login_key_hex: &'a str,
    #[wire(credential)]
    pub new_login_key_hex: &'a str,
    #[wire(protocol)]
    pub kdf_salt_hex: &'a str,
    #[wire(ciphertext)]
    pub wrapped_private_key_hex: &'a str,
    #[wire(ciphertext)]
    pub wrapped_vault_key_hex: &'a str,
}

#[derive(Wire)]
#[wire(method = "PUT", route = "/account/recovery")]
pub struct SetRecovery<'a> {
    #[wire(credential)]
    pub current_login_key_hex: &'a str,
    #[wire(credential)]
    pub recovery_login_key_hex: &'a str,
    #[wire(ciphertext)]
    pub wrapped_private_key_hex: &'a str,
    #[wire(ciphertext)]
    pub wrapped_vault_key_hex: &'a str,
}

#[derive(Wire)]
#[wire(method = "POST", route = "/auth/recover")]
pub struct RecoveryKeys<'a> {
    #[wire(plaintext, reason = "the account's name: the server finds the account by it")]
    pub username: &'a str,
    #[wire(credential)]
    pub recovery_login_key_hex: &'a str,
}

#[derive(Wire)]
#[wire(method = "POST", route = "/auth/recover/password")]
pub struct ResetPassword<'a> {
    #[wire(plaintext, reason = "the account's name: the server finds the account by it")]
    pub username: &'a str,
    #[wire(credential)]
    pub recovery_login_key_hex: &'a str,
    #[wire(credential)]
    pub new_login_key_hex: &'a str,
    #[wire(protocol)]
    pub kdf_salt_hex: &'a str,
    #[wire(ciphertext)]
    pub wrapped_private_key_hex: &'a str,
    #[wire(ciphertext)]
    pub wrapped_vault_key_hex: &'a str,
}

// ---- shares

/// A share's bundle, framed as `meta length (u32, big-endian) ‖ meta JSON ‖ sealed bundle ‖
/// owner's sealed copy ‖ readable hashes (32 bytes each)`.
#[derive(Wire)]
#[wire(method = "PUT", route = "/vault/{vault_id}/shares/{share_id}", encode = "share_bundle")]
pub struct PublishShare<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(protocol, reason = "a random id for the share")]
    pub share_id: &'a str,
    #[wire(protocol)]
    pub expected_version: u64,
    #[wire(ciphertext)]
    pub sealed_bundle: &'a [u8],
    #[wire(ciphertext)]
    pub owner_sealed: &'a [u8],
    #[wire(hash)]
    pub readable: &'a [String],
    #[wire(credential, reason = "SHA-256 of the contribution token, which only link holders have")]
    pub contribute_token_hash: Option<String>,
    #[wire(protocol)]
    pub max_files: u64,
    #[wire(protocol)]
    pub max_bytes: u64,
    #[wire(protocol)]
    pub expires_at: Option<i64>,
}

fn share_bundle(p: &PublishShare<'_>) -> Result<Vec<u8>, Error> {
    let meta = json!({
        "expected_version": p.expected_version,
        "bundle_length": p.sealed_bundle.len(),
        "owner_length": p.owner_sealed.len(),
        "hash_count": p.readable.len(),
        "contribute_token_hash": p.contribute_token_hash,
        "max_files": p.max_files,
        "max_bytes": p.max_bytes,
        "expires_at": p.expires_at,
    })
    .to_string()
    .into_bytes();
    let mut body = Vec::with_capacity(4 + meta.len() + p.sealed_bundle.len() + p.owner_sealed.len() + p.readable.len() * 32);
    body.extend_from_slice(&(meta.len() as u32).to_be_bytes());
    body.extend_from_slice(&meta);
    body.extend_from_slice(p.sealed_bundle);
    body.extend_from_slice(p.owner_sealed);
    for hash in p.readable {
        body.extend(hex::decode(hash).map_err(|_| Error(format!("not a hash: {hash}")))?);
    }
    Ok(body)
}

#[derive(Wire)]
#[wire(method = "GET", route = "/vault/{vault_id}/shares")]
pub struct ListShares<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
}

#[derive(Wire)]
#[wire(method = "DELETE", route = "/vault/{vault_id}/shares/{share_id}")]
pub struct DeleteShare<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(protocol, reason = "a random id for the share")]
    pub share_id: &'a str,
}

#[derive(Wire)]
#[wire(method = "GET", route = "/vault/{vault_id}/shares/{share_id}/inbox")]
pub struct ShareInbox<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(protocol, reason = "a random id for the share")]
    pub share_id: &'a str,
}

#[derive(Wire)]
#[wire(method = "POST", route = "/vault/{vault_id}/shares/{share_id}/inbox/ack")]
pub struct AckInbox<'a> {
    #[wire(protocol)]
    pub vault_id: &'a str,
    #[wire(protocol, reason = "a random id for the share")]
    pub share_id: &'a str,
    #[wire(hash)]
    pub hashes: &'a [String],
}

#[derive(Wire)]
#[wire(method = "GET", route = "/share/{share_id}")]
pub struct OpenShare<'a> {
    #[wire(protocol, reason = "a random id for the share")]
    pub share_id: &'a str,
}

#[derive(Wire)]
#[wire(method = "GET", route = "/share/{share_id}/blob/{hash}")]
pub struct ReadShareBlob<'a> {
    #[wire(protocol, reason = "a random id for the share")]
    pub share_id: &'a str,
    #[wire(hash)]
    pub hash: &'a str,
}

#[derive(Wire)]
#[wire(method = "PUT", route = "/share/{share_id}/contribute/{hash}")]
pub struct Contribute<'a> {
    #[wire(protocol, reason = "a random id for the share")]
    pub share_id: &'a str,
    #[wire(hash)]
    pub hash: &'a str,
    #[wire(credential, header = "x-share-token")]
    pub token_hex: String,
    #[wire(ciphertext, header = "x-share-meta", reason = "seals::seal_contribution_note, base64")]
    pub note_base64: String,
    #[wire(ciphertext, body)]
    pub sealed_file: Vec<u8>,
}

// ---- the server itself

/// The server's root, asked only to see whether plain HTTP redirects to HTTPS.
#[derive(Wire)]
#[wire(method = "GET", route = "/")]
pub struct Root {}
