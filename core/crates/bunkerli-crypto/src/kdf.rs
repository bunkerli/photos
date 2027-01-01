use argon2::{Algorithm, Argon2, Params, Version};

use crate::crypto::{self, Key};
use crate::error::{Error, Result};

#[derive(Clone, Copy, Debug)]
pub enum DeviceClass {
    Mobile,
    Desktop,
}

impl DeviceClass {
    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "mobile" => Ok(Self::Mobile),
            "desktop" => Ok(Self::Desktop),
            other => Err(Error::Format(format!("unknown device class {other}"))),
        }
    }

    fn params(self) -> (u32, u32, u32) {
        match self {
            Self::Mobile => (64 * 1024, 3, 1),
            Self::Desktop => (256 * 1024, 3, 4),
        }
    }
}

pub fn derive_kek(passphrase: &str, salt: &[u8], class: DeviceClass) -> Result<Key> {
    let (memory, iterations, parallelism) = class.params();
    let params = Params::new(memory, iterations, parallelism, Some(32)).map_err(|e| Error::Format(e.to_string()))?;
    let mut out = [0u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(passphrase.as_bytes(), salt, &mut out)
        .map_err(|e| Error::Format(e.to_string()))?;
    Ok(out)
}

pub fn generate_key() -> Key {
    let mut key = [0u8; 32];
    crate::rng::fill(&mut key);
    key
}

/// `nonce || ciphertext || tag`, with a random nonce (this one is not meant to
/// be deterministic).
pub fn wrap(content_key: &Key, kek: &Key) -> Vec<u8> {
    let mut nonce = [0u8; 24];
    crate::rng::fill(&mut nonce);
    crypto::seal(kek, &nonce, content_key)
}

pub fn unwrap(wrapped: &[u8], kek: &Key) -> Result<Key> {
    let bytes = crypto::open(kek, wrapped)?;
    bytes.try_into().map_err(|_| Error::Format("wrapped key has the wrong length".into()))
}
