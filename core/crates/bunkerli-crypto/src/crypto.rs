use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::error::{Error, Result};

pub type Key = [u8; 32];

const NONCE: usize = 24;
const MAC: usize = 16;
const HEADER: usize = NONCE + 32 + MAC;

pub fn digest(bytes: &[u8]) -> [u8; 32] {
    *blake3::hash(bytes).as_bytes()
}

pub fn hash_hex(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

pub fn hkdf_sha256(ikm: &[u8], info: &[u8]) -> Key {
    let mut out = [0u8; 32];
    Hkdf::<Sha256>::new(None, ikm).expand(info, &mut out).expect("32 bytes is a valid HKDF length");
    out
}

pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC accepts any key length");
    mac.update(message);
    mac.finalize().into_bytes().into()
}

/// `nonce || ciphertext || tag`.
pub fn seal(key: &Key, nonce: &[u8], plaintext: &[u8]) -> Vec<u8> {
    let ct = XChaCha20Poly1305::new(key.into())
        .encrypt(XNonce::from_slice(nonce), plaintext)
        .expect("encryption of an in-memory buffer cannot fail");
    let mut out = Vec::with_capacity(NONCE + ct.len());
    out.extend_from_slice(nonce);
    out.extend_from_slice(&ct);
    out
}

/// Inverse of [`seal`].
pub fn open(key: &Key, sealed: &[u8]) -> Result<Vec<u8>> {
    if sealed.len() < NONCE + MAC {
        return Err(Error::Auth);
    }
    XChaCha20Poly1305::new(key.into())
        .decrypt(XNonce::from_slice(&sealed[..NONCE]), &sealed[NONCE..])
        .map_err(|_| Error::Auth)
}

pub struct Encrypted {
    pub bytes: Vec<u8>,
    pub hash: String,
}

fn finish(bytes: Vec<u8>) -> Encrypted {
    let hash = hash_hex(&bytes);
    Encrypted { bytes, hash }
}

/// The primitive that seals a blob's header (and wraps keys); blobs
/// themselves use [`content_encrypt`]. Deterministic per key.
pub fn chunk_encrypt(plaintext: &[u8], key: &Key) -> Encrypted {
    let content_hash = digest(plaintext);
    let nonce = &hmac_sha256(key, &content_hash)[..NONCE];
    finish(seal(key, nonce, plaintext))
}

pub fn chunk_decrypt(bytes: &[u8], key: &Key) -> Result<Vec<u8>> {
    open(key, bytes)
}

fn pepper(vault_key: &Key) -> Key {
    // Fixed deployed protocol namespace; product renames must preserve these bytes.
    hkdf_sha256(vault_key, b"\x74\x72\x75\x68\x65-dedup-pepper-v1")
}

/// The first byte of every stored blob: `format ‖ header ‖ body`, the body's plaintext being
/// `codec ‖ payload`.
pub const BLOB_FORMAT: u8 = 1;
const STORED: u8 = 0;
const ZSTD: u8 = 1;

/// zstd's own default: on a phone it still compresses text several times faster than an upload
/// can send it, and levels above it cost much more CPU for a few percent.
const ZSTD_LEVEL: i32 = 3;
const PROBE_BYTES: usize = 64 << 10;

/// Encrypts a tree node or manifest: never compressed, so any reader can open it.
pub fn content_encrypt(plaintext: &[u8], vault_key: &Key) -> Encrypted {
    seal_content(plaintext, STORED, plaintext, vault_key)
}

/// Encrypts a file chunk, zstd-compressed when that saves at least 1/32. Photos and videos are
/// already compressed, so a cheap probe of the chunk's start decides before the whole chunk is
/// tried. Everything here depends only on the chunk, so the same chunk always gives the same
/// blob; the zstd version is pinned in Cargo.lock for the same reason.
pub fn content_encrypt_chunk(plaintext: &[u8], vault_key: &Key) -> Encrypted {
    match compress(plaintext) {
        Some(packed) => seal_content(plaintext, ZSTD, &packed, vault_key),
        None => content_encrypt(plaintext, vault_key),
    }
}

fn worth_it(original: usize, packed: usize) -> bool {
    packed + original / 32 <= original
}

#[cfg(target_arch = "wasm32")]
fn compress(_plaintext: &[u8]) -> Option<Vec<u8>> {
    None
}

#[cfg(target_arch = "wasm32")]
fn decompress(packed: &[u8]) -> std::result::Result<Vec<u8>, String> {
    use std::io::Read;
    let mut out = Vec::new();
    let mut decoder = ruzstd::decoding::StreamingDecoder::new(packed).map_err(|e| e.to_string())?;
    decoder.by_ref().take(crate::chunker::MAX_CHUNK as u64 + 1).read_to_end(&mut out).map_err(|e| e.to_string())?;
    if out.len() > crate::chunker::MAX_CHUNK {
        return Err("it is larger than a chunk can be".into());
    }
    Ok(out)
}

#[cfg(not(target_arch = "wasm32"))]
fn decompress(packed: &[u8]) -> std::result::Result<Vec<u8>, String> {
    zstd::bulk::decompress(packed, crate::chunker::MAX_CHUNK).map_err(|e| e.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn compress(plaintext: &[u8]) -> Option<Vec<u8>> {
    if plaintext.len() < 128 {
        return None;
    }
    let probe = &plaintext[..plaintext.len().min(PROBE_BYTES)];
    if probe.len() < plaintext.len() {
        let sample = zstd::bulk::compress(probe, 1).ok()?;
        if !worth_it(probe.len(), sample.len()) {
            return None;
        }
    }
    let packed = zstd::bulk::compress(plaintext, ZSTD_LEVEL).ok()?;
    worth_it(plaintext.len(), packed.len()).then_some(packed)
}

fn seal_content(plaintext: &[u8], codec: u8, payload: &[u8], vault_key: &Key) -> Encrypted {
    let pepper = pepper(vault_key);
    let content_hash = digest(plaintext);
    let chunk_key = hkdf_sha256(&pepper, &content_hash);
    let header = chunk_encrypt(&content_hash, &pepper).bytes;
    let mut body = Vec::with_capacity(1 + payload.len());
    body.push(codec);
    body.extend_from_slice(payload);
    let nonce = &hmac_sha256(&chunk_key, &body)[..NONCE];
    let mut bytes = Vec::with_capacity(1 + HEADER + NONCE + body.len() + MAC);
    bytes.push(BLOB_FORMAT);
    bytes.extend_from_slice(&header);
    bytes.extend_from_slice(&seal(&chunk_key, nonce, &body));
    finish(bytes)
}

/// Decrypts a stored blob. Errors with [`Error::Auth`] if it wasn't written
/// under this vault's key or has been damaged.
pub fn content_decrypt(bytes: &[u8], vault_key: &Key) -> Result<Vec<u8>> {
    open_with_chunk_key(bytes, &blob_chunk_key(bytes, vault_key)?)
}

/// The key that opens only this blob's body: it reveals neither the vault key nor any other blob.
pub fn blob_chunk_key(bytes: &[u8], vault_key: &Key) -> Result<Key> {
    check_format(bytes)?;
    let pepper = pepper(vault_key);
    let content_hash = chunk_decrypt(&bytes[1..1 + HEADER], &pepper)?;
    Ok(hkdf_sha256(&pepper, &content_hash))
}

/// Decrypts a blob with a key from [`blob_chunk_key`], for readers that hold no vault key.
pub fn open_with_chunk_key(bytes: &[u8], chunk_key: &Key) -> Result<Vec<u8>> {
    check_format(bytes)?;
    let mut body = open(chunk_key, &bytes[1 + HEADER..])?;
    match body.first().copied() {
        Some(STORED) => {
            body.remove(0);
            Ok(body)
        }
        Some(ZSTD) => decompress(&body[1..]).map_err(|e| Error::Format(format!("a compressed chunk does not decompress: {e}"))),
        Some(codec) => Err(Error::Format(format!("unknown blob codec {codec}"))),
        None => Err(Error::Format("a blob has no codec".into())),
    }
}

fn check_format(bytes: &[u8]) -> Result<()> {
    if bytes.len() < 1 + HEADER {
        return Err(Error::Auth);
    }
    if bytes[0] != BLOB_FORMAT {
        return Err(Error::Format(format!("blob format {} is not this version's; the vault must be recreated", bytes[0])));
    }
    Ok(())
}

/// Reads both deployed schemes. A legacy nonce may start with the current format byte,
/// so the content-key header must authenticate before selecting its decoder.
pub fn decrypt_blob(bytes: &[u8], vault_key: &Key) -> Result<Vec<u8>> {
    if bytes.len() >= 1 + HEADER && bytes[0] == BLOB_FORMAT {
        if chunk_decrypt(&bytes[1..1 + HEADER], &pepper(vault_key)).is_ok() {
            return content_decrypt(bytes, vault_key);
        }
    }
    chunk_decrypt(bytes, vault_key)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: Key = [7; 32];

    fn text(len: usize) -> Vec<u8> {
        b"the quick brown fox jumps over the lazy dog. ".iter().cycle().take(len).copied().collect()
    }

    fn noise(len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len);
        let mut block = digest(b"seed");
        while out.len() < len {
            block = digest(&block);
            out.extend_from_slice(&block);
        }
        out.truncate(len);
        out
    }

    #[test]
    fn deployed_dedup_key_derivation_survives_product_renames() {
        let key = std::array::from_fn(|i| i as u8);
        assert_eq!(hex::encode(pepper(&key)), "57ea2920dd033b8ceadac9deef0550f3f03e84b72a8cde8f1a596d3072baf76f");
    }

    #[test]
    fn mixed_formats_and_legacy_nonce_prefixes_use_authenticated_dispatch() {
        for first in [0, BLOB_FORMAT, 9, 255] {
            let mut nonce = [3; NONCE];
            nonce[0] = first;
            let plain = vec![4; 256];
            let legacy = seal(&KEY, &nonce, &plain);
            assert_eq!(decrypt_blob(&legacy, &KEY).unwrap(), plain);
            assert!(matches!(decrypt_blob(&legacy, &[8; 32]), Err(Error::Auth)));
        }
        let plain = text(4096);
        for current in [content_encrypt(&plain, &KEY), content_encrypt_chunk(&plain, &KEY)] {
            assert_eq!(decrypt_blob(&current.bytes, &KEY).unwrap(), plain);
            let mut damaged = current.bytes;
            *damaged.last_mut().unwrap() ^= 1;
            assert!(matches!(decrypt_blob(&damaged, &KEY), Err(Error::Auth)));
        }
    }

    #[test]
    fn text_chunks_are_compressed_and_read_back() {
        let plain = text(1 << 20);
        let enc = content_encrypt_chunk(&plain, &KEY);
        assert!(enc.bytes.len() < plain.len() / 4, "{} bytes", enc.bytes.len());
        assert_eq!(content_decrypt(&enc.bytes, &KEY).unwrap(), plain);
    }

    #[test]
    fn the_same_chunk_always_gives_the_same_blob() {
        let plain = text(300_000);
        assert_eq!(content_encrypt_chunk(&plain, &KEY).hash, content_encrypt_chunk(&plain, &KEY).hash);
    }

    #[test]
    fn a_chunk_sealed_two_ways_never_shares_a_nonce() {
        let plain = text(300_000);
        let stored = content_encrypt(&plain, &KEY).bytes;
        let packed = content_encrypt_chunk(&plain, &KEY).bytes;
        let nonce = |blob: &[u8]| blob[1 + HEADER..1 + HEADER + NONCE].to_vec();
        assert_ne!(nonce(&stored), nonce(&packed));
        assert_eq!(content_decrypt(&stored, &KEY).unwrap(), plain);
        assert_eq!(content_decrypt(&packed, &KEY).unwrap(), plain);
    }

    #[test]
    fn incompressible_chunks_are_stored_as_they_are() {
        let plain = noise(2 << 20);
        assert_eq!(content_encrypt_chunk(&plain, &KEY).hash, content_encrypt(&plain, &KEY).hash);
        assert_eq!(content_decrypt(&content_encrypt_chunk(&plain, &KEY).bytes, &KEY).unwrap(), plain);
    }

    #[test]
    fn a_chunk_key_opens_only_its_own_blob() {
        let plain = text(300_000);
        let blob = content_encrypt_chunk(&plain, &KEY).bytes;
        let other = content_encrypt(b"other", &KEY).bytes;
        let key = blob_chunk_key(&blob, &KEY).unwrap();
        assert_eq!(open_with_chunk_key(&blob, &key).unwrap(), plain);
        assert!(matches!(open_with_chunk_key(&other, &key), Err(Error::Auth)));
        assert!(matches!(blob_chunk_key(&blob, &[8; 32]), Err(Error::Auth)));
    }

    #[test]
    fn a_blob_of_another_format_is_a_format_error() {
        let mut bytes = content_encrypt(b"node", &KEY).bytes;
        bytes[0] = 9;
        assert!(matches!(content_decrypt(&bytes, &KEY), Err(Error::Format(_))));
    }
}
