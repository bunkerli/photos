//! The keyed seals and small sealed documents of the protocol: the commit log's hash chain, index
//! pointers, lease tokens, shares, and the keys an account password becomes. Each is fixed byte
//! for byte, and the vectors in `tests/fixtures/seal_vectors.json` hold them to it.
//!
//! The labels are immutable protocol bytes, independent of the product name; the historical
//! namespace is spelled out as bytes to keep branding out of the protocol.

use serde_json::{Value, json};
use x25519_dalek::{PublicKey, StaticSecret};

use crate::crypto::{Key, hkdf_sha256, hmac_sha256, open, seal};
use crate::error::{Error, Result};

pub mod labels {
    pub const ACCOUNT_LOGIN_KEY: &[u8] = b"truhe/account/login-key/v1";
    pub const ACCOUNT_KEK: &[u8] = b"truhe/account/kek/v1";
    pub const RECOVERY_LOGIN_KEY: &[u8] = b"truhe/account/recovery-login-key/v1";
    pub const RECOVERY_KEY: &[u8] = b"truhe/account/recovery-key/v1";
    pub const COMMIT_CHAIN_KEY: &[u8] = b"truhe-commit-chain-key-v1";
    pub const COMMIT_SEAL: &[u8] = b"truhe-commit-v2";
    pub const COMMIT_NOTE_KEY: &[u8] = b"truhe/commit-note-key/v1";
    pub const INDEX_POINTER_KEY: &[u8] = b"truhe-index-pointer-key-v1";
    pub const INDEX_POINTER_SEAL: &[u8] = b"truhe-index-v1";
    pub const LEASE_TOKEN_KEY: &[u8] = b"truhe/lease-token-key/v1";
    pub const LEASE_TOKEN: &str = "truhe/lease-token/v1";
    pub const SHARE_BUNDLE: &[u8] = b"truhe/share-bundle/v1";
    pub const SHARE_OWNER_KEY: &[u8] = b"truhe/share-owner-key/v1";
    pub const SHARE_CONTRIBUTE_TOKEN: &[u8] = b"truhe/share-contribute-token/v1";
    pub const SHARE_CONTRIBUTION_KEY: &[u8] = b"truhe/share-contribution-key/v1";
}

fn unhex(hash: &str) -> Result<Vec<u8>> {
    let bytes = hex::decode(hash).map_err(|_| Error::Format(format!("not a hash: {hash}")))?;
    if bytes.len() != 32 {
        return Err(Error::Format(format!("not a 32-byte hash: {hash}")));
    }
    Ok(bytes)
}

// ---- commit log hash chain

pub fn chain_key(vault_key: &Key) -> Key {
    hkdf_sha256(vault_key, labels::COMMIT_CHAIN_KEY)
}

/// `HMAC-SHA256(chain key, label 0x00 seq(u64 BE) prev parents-count parents... root)`, where
/// `prev` and `root` are each a presence byte followed by 32 raw bytes when present, and
/// `parents` is one byte for the count followed by each parent's 32 raw bytes in order. A commit
/// with a note appends `0x01 len(u32 BE) note bytes`; one without appends nothing, so seals
/// made before notes existed still match.
pub fn commit_seal(key: &Key, seq: u64, prev: Option<&str>, parents: &[String], root: &str, note: Option<&str>) -> Result<String> {
    let mut message = Vec::with_capacity(labels::COMMIT_SEAL.len() + 1 + 8 + 33 + 1 + parents.len() * 32 + 33);
    message.extend_from_slice(labels::COMMIT_SEAL);
    message.push(0);
    message.extend_from_slice(&seq.to_be_bytes());
    match prev {
        Some(prev) => {
            message.push(1);
            message.extend(unhex(prev)?);
        }
        None => message.push(0),
    }
    message.push(u8::try_from(parents.len()).map_err(|_| Error::Format("too many parents".into()))?);
    for parent in parents {
        message.extend(unhex(parent)?);
    }
    message.push(1);
    message.extend(unhex(root)?);
    if let Some(note) = note {
        let note = hex::decode(note).map_err(|_| Error::Format("a commit note is not hex".into()))?;
        message.push(1);
        message.extend_from_slice(&u32::try_from(note.len()).map_err(|_| Error::Format("a commit note is too long".into()))?.to_be_bytes());
        message.extend(note);
    }
    Ok(hex::encode(hmac_sha256(key, &message)))
}

/// Why a commit was made (`{op, …}`), sealed under a key derived from the vault key; hex.
pub fn seal_commit_note(vault_key: &Key, note: &Value) -> Result<String> {
    let key = hkdf_sha256(vault_key, labels::COMMIT_NOTE_KEY);
    Ok(hex::encode(seal_with_aad(&key, serde_json::to_string(note)?.as_bytes(), labels::COMMIT_NOTE_KEY)))
}

pub fn open_commit_note(vault_key: &Key, sealed: &str) -> Result<Value> {
    let key = hkdf_sha256(vault_key, labels::COMMIT_NOTE_KEY);
    let bytes = hex::decode(sealed).map_err(|_| Error::Format("a commit note is not hex".into()))?;
    Ok(serde_json::from_slice(&open_with_aad(&key, &bytes, labels::COMMIT_NOTE_KEY)?)?)
}

// ---- index pointers

pub fn index_pointer_key(vault_key: &Key) -> Key {
    hkdf_sha256(vault_key, labels::INDEX_POINTER_KEY)
}

/// Seals an index pointer so the server can't substitute a root of its own:
/// `HMAC-SHA256(key, label 0x00 name 0x00 covers_n(u64 BE) covers_root root_hash)`, both hashes
/// as their 32 raw bytes.
pub fn index_pointer_seal(key: &Key, name: &str, covers_n: u64, covers_root: &str, root_hash: &str) -> Result<String> {
    let mut message = Vec::new();
    message.extend_from_slice(labels::INDEX_POINTER_SEAL);
    message.push(0);
    message.extend_from_slice(name.as_bytes());
    message.push(0);
    message.extend_from_slice(&covers_n.to_be_bytes());
    message.extend(unhex(covers_root)?);
    message.extend(unhex(root_hash)?);
    Ok(hex::encode(hmac_sha256(key, &message)))
}

// ---- lease tokens

pub fn lease_token_key(vault_key: &Key) -> Key {
    hkdf_sha256(vault_key, labels::LEASE_TOKEN_KEY)
}

fn lease_token(key: &Key, kind: &str, values: &[&str]) -> String {
    let mut parts = vec![json!(labels::LEASE_TOKEN), json!(kind)];
    parts.extend(values.iter().map(|v| json!(v)));
    let message = serde_json::to_string(&Value::Array(parts)).expect("strings are JSON");
    hex::encode(hmac_sha256(key, message.as_bytes()))
}

pub fn lease(key: &Key, value: &str) -> String {
    lease_token(key, "lease", &[value])
}

pub fn holder(key: &Key, value: &str) -> String {
    lease_token(key, "holder", &[value])
}

pub fn revision(key: &Key, lease: &str, revision: &str) -> String {
    lease_token(key, "revision", &[lease, revision])
}

// ---- accounts

/// What one password is turned into: the master key (Argon2id of the password and the account's
/// KDF salt) is split, with HKDF and two different labels, into a login key that is sent to the
/// server to prove the password and a key-encrypting-key that never leaves the device.
pub struct AccountKeys {
    pub login_key: Key,
    pub kek: Key,
}

pub fn account_keys(master_key: &Key) -> AccountKeys {
    AccountKeys { login_key: hkdf_sha256(master_key, labels::ACCOUNT_LOGIN_KEY), kek: hkdf_sha256(master_key, labels::ACCOUNT_KEK) }
}

/// An account's X25519 key pair, made once at registration.
pub struct AccountKeyPair {
    pub public_key: [u8; 32],
    pub private_key: [u8; 32],
}

pub fn account_key_pair() -> AccountKeyPair {
    let mut private_key = [0u8; 32];
    crate::rng::fill(&mut private_key);
    AccountKeyPair { public_key: public_key_of(&private_key), private_key }
}

/// The public key that goes with `private_key`.
pub fn public_key_of(private_key: &[u8; 32]) -> [u8; 32] {
    PublicKey::from(&StaticSecret::from(*private_key)).to_bytes()
}

// ---- shares

/// `nonce ‖ ciphertext ‖ tag`, with `aad` bound to it, under a random nonce.
pub fn seal_with_aad(key: &Key, plain: &[u8], aad: &[u8]) -> Vec<u8> {
    use chacha20poly1305::aead::{Aead, KeyInit, Payload};
    use chacha20poly1305::{XChaCha20Poly1305, XNonce};
    let mut nonce = [0u8; 24];
    crate::rng::fill(&mut nonce);
    let ct = XChaCha20Poly1305::new(key.into())
        .encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad })
        .expect("encryption of an in-memory buffer cannot fail");
    let mut out = nonce.to_vec();
    out.extend_from_slice(&ct);
    out
}

pub fn open_with_aad(key: &Key, sealed: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
    use chacha20poly1305::aead::{Aead, KeyInit, Payload};
    use chacha20poly1305::{XChaCha20Poly1305, XNonce};
    if sealed.len() < 24 + 16 {
        return Err(Error::Auth);
    }
    XChaCha20Poly1305::new(key.into())
        .decrypt(XNonce::from_slice(&sealed[..24]), Payload { msg: &sealed[24..], aad })
        .map_err(|_| Error::Auth)
}

/// What a share link opens, sealed under the random key carried in the link.
pub fn seal_share_bundle(share_key: &Key, bundle_json: &str) -> Vec<u8> {
    seal_with_aad(share_key, bundle_json.as_bytes(), labels::SHARE_BUNDLE)
}

pub fn open_share_bundle(share_key: &Key, sealed: &[u8]) -> Result<String> {
    String::from_utf8(open_with_aad(share_key, sealed, labels::SHARE_BUNDLE)?).map_err(|_| Error::Format("a share bundle is not text".into()))
}

fn seal_random(key: &Key, plain: &[u8]) -> Vec<u8> {
    let mut nonce = [0u8; 24];
    crate::rng::fill(&mut nonce);
    seal(key, &nonce, plain)
}

pub fn seal_owner_notes(vault_key: &Key, notes: &Value) -> Result<Vec<u8>> {
    let key = hkdf_sha256(vault_key, labels::SHARE_OWNER_KEY);
    Ok(seal_random(&key, serde_json::to_string(notes)?.as_bytes()))
}

pub fn open_owner_notes(vault_key: &Key, sealed: &[u8]) -> Result<Value> {
    let key = hkdf_sha256(vault_key, labels::SHARE_OWNER_KEY);
    Ok(serde_json::from_slice(&open(&key, sealed)?)?)
}

/// A contributed file: `u32 name length ‖ name ‖ file bytes`, sealed under a key derived from
/// the link's key, so the owner's device can read it.
pub fn seal_contribution(share_key: &Key, name: &str, bytes: &[u8]) -> Vec<u8> {
    let key = hkdf_sha256(share_key, labels::SHARE_CONTRIBUTION_KEY);
    let mut plain = Vec::with_capacity(4 + name.len() + bytes.len());
    plain.extend_from_slice(&(name.len() as u32).to_be_bytes());
    plain.extend_from_slice(name.as_bytes());
    plain.extend_from_slice(bytes);
    seal_random(&key, &plain)
}

pub fn open_contribution(share_key: &Key, sealed: &[u8]) -> Result<(String, Vec<u8>)> {
    let key = hkdf_sha256(share_key, labels::SHARE_CONTRIBUTION_KEY);
    let plain = open(&key, sealed)?;
    let damaged = || Error::Format("a contribution is damaged".into());
    let length = u32::from_be_bytes(plain.get(..4).ok_or_else(damaged)?.try_into().unwrap()) as usize;
    if length > plain.len() - 4 {
        return Err(damaged());
    }
    let name = String::from_utf8(plain[4..4 + length].to_vec()).map_err(|_| damaged())?;
    Ok((name, plain[4 + length..].to_vec()))
}

/// The small note the server keeps with a contribution so the owner can tell what it is before
/// downloading it.
pub fn seal_contribution_note(share_key: &Key, name: &str, size: u64) -> Vec<u8> {
    let key = hkdf_sha256(share_key, labels::SHARE_CONTRIBUTION_KEY);
    seal_random(&key, json!({"name": name, "size": size}).to_string().as_bytes())
}

pub fn open_contribution_note(share_key: &Key, sealed: &[u8]) -> Result<Value> {
    let key = hkdf_sha256(share_key, labels::SHARE_CONTRIBUTION_KEY);
    Ok(serde_json::from_slice(&open(&key, sealed)?)?)
}

/// What a link's holder shows the server to add files: derived from the link's key, so the link
/// is all a visitor needs and the server holds only its hash.
pub fn contribute_token(share_key: &Key) -> Key {
    hkdf_sha256(share_key, labels::SHARE_CONTRIBUTE_TOKEN)
}
