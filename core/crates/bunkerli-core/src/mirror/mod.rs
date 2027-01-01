//! Mirroring a vault's ciphertext to a second, S3-compatible store, from the devices.
//!
//! Everything copied is what the server already holds: blobs named by the hash of their bytes,
//! and the commit log. Nothing here decrypts more than the tree nodes it must read to find what
//! a commit refers to, and nothing needs the mirror's help beyond `HEAD`, `GET`, `PUT` and
//! `LIST`.
//!
//! **Bottom-up writes.** A blob is written only after everything it refers to has been
//! confirmed stored (chunks, then a file's manifest, then the directory nodes above it), so a
//! blob that exists on the mirror means all of its subtree does. That makes a walk of a commit's
//! tree prune itself against the mirror: it stops at the first node already there, on any device,
//! with no state kept on the device.
//!
//! **Small blobs are packed** ([packs]): the ones under 1 MiB are appended to an open pack that grows
//! across runs and is sealed at a size the user chooses, with an index object on the mirror beside
//! each; bigger ones stay objects of their own.
//!
//! **Append-only control objects.** Progress is recorded as write-once objects under
//! `<vault>/ctl/` that are never overwritten or deleted (versioned buckets keep every overwrite,
//! and the keys may not be allowed to delete): a head object per checkpoint ("every blob of
//! commits up to `n` is here") and the commit log in segments. Blobs are never removed, so each
//! of these is a fact that stays true, and the newest head is simply the greatest key.
//!
//! **Scopes.** A run may be limited to one folder of the vault root (a *scope*: `Files` for the
//! Files app, `Photos` for the Photos app). It copies that folder's whole subtree and only the
//! nodes of the vault root that lead to it, and its control objects (heads, log, open pack) live
//! under the scope's own names, so scopes never wait for each other or overwrite each other. Blobs
//! and sealed packs are shared: they are named by their content.
//!
//! **What the lease is for.** [lease] keeps devices from copying the same thing at once; for loose
//! blobs two that do anyway write identical bytes to identical keys. The open pack in [packs] is
//! overwritten in place, so with packing on the lease (and its rule that no write starts unless it
//! outlasts the write) is also what keeps two devices from losing each other's blobs.

pub mod lease;
pub mod packs;
#[cfg(not(target_arch = "wasm32"))]
pub mod read;
pub mod retry;
pub mod run;
pub mod s3;
pub mod server;
pub mod target;
pub mod walk;

use serde::{Deserialize, Serialize};

use crate::crypto::{self, Key};
use crate::error::{Error, Result};

/// Where things go in the mirror: the server's own layout under `<prefix>/<vault_id>/`.
#[derive(Clone, Debug)]
pub struct Layout {
    root: String,
    scope: Option<String>,
}

pub const HEAD_WIDTH_N: usize = 12;
pub const HEAD_WIDTH_EPOCH: usize = 12;
pub const HEAD_WIDTH_COUNTER: usize = 6;

impl Layout {
    pub fn new(prefix: &str, vault_id: &str) -> Layout {
        let prefix = prefix.trim_matches('/');
        Layout { root: if prefix.is_empty() { vault_id.to_string() } else { format!("{prefix}/{vault_id}") }, scope: None }
    }

    /// The same mirror, limited to the vault root's folder `scope` (letters, digits, `-`, `_`,
    /// `.` and spaces): its heads, log and open pack are named after it.
    pub fn scoped(mut self, scope: &str) -> Result<Layout> {
        if scope.is_empty() || !scope.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ' ')) {
            return Err(Error::Format(format!("not a valid mirror scope: {scope}")));
        }
        self.scope = Some(scope.to_string());
        Ok(self)
    }

    pub fn scope(&self) -> Option<&str> {
        self.scope.as_deref()
    }

    /// Where the control objects of this scope go: `<root>/ctl` for a whole-vault mirror,
    /// `<root>/ctl/s/<scope>` for a scoped one.
    fn control(&self) -> String {
        match &self.scope {
            Some(scope) => format!("{}/ctl/s/{scope}", self.root),
            None => format!("{}/ctl", self.root),
        }
    }

    pub fn blob(&self, hash: &str) -> String {
        format!("{}/blobs/{}/{}/{hash}", self.root, &hash[..2], &hash[2..4])
    }

    /// A pack of small blobs (see [packs]), named by the hash of its bytes.
    pub fn pack(&self, name: &str) -> String {
        format!("{}/packs/{}/{name}", self.root, &name[..2])
    }

    /// The index of a pack, written after it: which blobs it holds and where.
    pub fn pack_index(&self, name: &str) -> String {
        format!("{}{name}", self.pack_index_dir())
    }

    /// The open pack: small blobs are appended to it across runs until it is full (see [packs]).
    pub fn open_pack(&self) -> String {
        match &self.scope {
            Some(scope) => format!("{}/packs/open-{scope}", self.root),
            None => format!("{}/packs/open", self.root),
        }
    }

    /// What the open pack held when it was last written; see [packs::OpenIndex].
    pub fn open_index(&self) -> String {
        format!("{}/open", self.control())
    }

    pub fn pack_index_dir(&self) -> String {
        format!("{}/ctl/pack/", self.root)
    }

    /// Where the pack sets are: many pack indexes in one object (see [packs]).
    pub fn pack_set_dir(&self) -> String {
        format!("{}/ctl/packset/", self.root)
    }

    pub fn pack_set(&self, name: &str) -> String {
        format!("{}{name}", self.pack_set_dir())
    }

    pub fn heads_dir(&self) -> String {
        format!("{}/head/", self.control())
    }

    /// Sorts by commit number, then by the lease epoch it was written under, then by how many
    /// checkpoints the writer had made: the greatest key is the newest fact.
    pub fn head(&self, n: u64, epoch: u64, counter: u64) -> String {
        format!(
            "{}{n:0nw$}-{epoch:0ew$}-{counter:0cw$}",
            self.heads_dir(),
            nw = HEAD_WIDTH_N,
            ew = HEAD_WIDTH_EPOCH,
            cw = HEAD_WIDTH_COUNTER
        )
    }

    /// Written to by a connection test, to prove the credentials can write.
    pub fn probe(&self) -> String {
        format!("{}/ctl/probe", self.root)
    }

    pub fn log(&self, from: u64, to: u64) -> String {
        format!("{}/log/{from:0w$}-{to:0w$}", self.control(), w = HEAD_WIDTH_N)
    }

    /// The account's salt and wrapped keys, named by the hash of the document so a changed
    /// one is a new object beside the old.
    pub fn account(&self, digest_hex: &str) -> String {
        format!("{}{digest_hex}", self.account_dir())
    }

    pub fn account_dir(&self) -> String {
        format!("{}/ctl/account/", self.root)
    }
}

/// What a head object says: every blob of commits `1..=n` (root of the last one is `root`) is on
/// the mirror, and so is everything under these index roots.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Head {
    pub n: u64,
    pub root: String,
    #[serde(default)]
    pub indexes: std::collections::BTreeMap<String, String>,
    /// The newest permanent deletion (its epoch) replayed on the mirror, tried or refused.
    #[serde(default)]
    pub deletes: u64,
}

/// An S3-compatible store: any endpoint that speaks SigV4 with path-style addressing (Backblaze
/// B2, Hetzner, Wasabi, R2, MinIO, AWS).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct S3Config {
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    #[serde(default)]
    pub prefix: String,
    pub access_key: String,
    pub secret_key: String,
}

impl S3Config {
    /// Names this destination in the server's lease table: the same store gives the same id on
    /// every device, and the id says nothing about where it is.
    pub fn mirror_id(&self) -> String {
        self.scoped_id(None)
    }

    /// [mirror_id](Self::mirror_id) for the copy limited to `scope`: each scope has a lease of its
    /// own, since they write different objects.
    pub fn scoped_id(&self, scope: Option<&str>) -> String {
        let mut text = format!("{}|{}|{}", self.endpoint.trim_end_matches('/'), self.bucket, self.prefix.trim_matches('/'));
        if let Some(scope) = scope {
            text.push_str("|scope:");
            text.push_str(scope);
        }
        crypto::hash_hex(text.as_bytes())
    }
}

// Fixed deployed protocol namespace; product renames must preserve these bytes.
const CONFIG_KEY_INFO: &[u8] = b"\x74\x72\x75\x68\x65-mirror-config-v1";

/// Seals the account's mirror settings (credentials included) for the server to keep: only a
/// device that can open the vault can read them.
pub fn seal_config(vault_key: &Key, plaintext: &[u8]) -> Vec<u8> {
    let mut nonce = [0u8; 24];
    crate::rng::fill(&mut nonce);
    crypto::seal(&crypto::hkdf_sha256(vault_key, CONFIG_KEY_INFO), &nonce, plaintext)
}

pub fn open_config(vault_key: &Key, sealed: &[u8]) -> Result<Vec<u8>> {
    crypto::open(&crypto::hkdf_sha256(vault_key, CONFIG_KEY_INFO), sealed)
}

/// Where `config`'s mirror of `vault_id` lives, limited to the folder `scope` when one is given.
pub fn layout_for(config: &S3Config, vault_id: &str, scope: Option<&str>) -> Result<Layout> {
    if !crate::blobs::is_valid_vault_id(vault_id) {
        return Err(Error::Format("not a valid vault id".into()));
    }
    let layout = Layout::new(&config.prefix, vault_id);
    match scope.filter(|scope| !scope.is_empty()) {
        Some(scope) => layout.scoped(scope),
        None => Ok(layout),
    }
}

/// The newest head the mirror holds (how far it is complete and the root of that commit's tree),
/// none for an empty mirror.
#[cfg(not(target_arch = "wasm32"))]
pub fn frontier(target: &dyn target::MirrorTarget, config: &S3Config, vault_id: &str, scope: Option<&str>) -> Result<Option<Head>> {
    run::read_frontier(target, &layout_for(config, vault_id, scope)?)
}

/// Proves the endpoint, bucket and keys work by reading the newest head and writing a small probe
/// object. Returns the commit number the mirror is complete up to, none for a new mirror.
#[cfg(not(target_arch = "wasm32"))]
pub fn test_connection(target: &dyn target::MirrorTarget, config: &S3Config, vault_id: &str, scope: Option<&str>) -> Result<Option<u64>> {
    let layout = layout_for(config, vault_id, scope)?;
    let head = run::read_frontier(target, &layout)?;
    target.put(&layout.probe(), b"bunkerli", lease::SMALL_TIMEOUT)?;
    Ok(head.map(|h| h.n))
}

pub(crate) fn is_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(crate) fn require_hash(text: &str) -> Result<()> {
    if is_hash(text) { Ok(()) } else { Err(Error::Format(format!("not a blob hash: {text}"))) }
}

#[cfg(test)]
mod protocol_compatibility {
    use super::*;

    #[test]
    fn deployed_mirror_config_key_survives_product_renames() {
        let key: Key = std::array::from_fn(|i| i as u8);
        assert_eq!(hex::encode(crypto::hkdf_sha256(&key, CONFIG_KEY_INFO)), "3814c429e15cc69d93597af60801aa127edf88d15fa81c8bc05e81a8b2137561");
    }
}
