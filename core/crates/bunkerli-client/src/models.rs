use serde::{Deserialize, Deserializer, Serialize};

/// Mirrors `Bunkerli.Storage.CommitRecord` on the backend. A normal commit has one parent; a merge
/// commit has two; the vault's very first commit has none.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommitRecord {
    #[serde(default)]
    pub ts: String,
    #[serde(default)]
    pub parents: Vec<String>,
    pub root_hash: String,
    #[serde(default)]
    pub seq: u64,
    #[serde(default)]
    pub prev: Option<String>,
    #[serde(default)]
    pub seal: Option<String>,
    /// Why the commit was made, sealed with the vault key (`bunkerli_crypto::seals::seal_commit_note`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl CommitRecord {
    /// This commit's first parent, or `None` for the vault's first commit.
    pub fn parent_hash(&self) -> Option<&str> {
        self.parents.first().map(String::as_str)
    }

    pub fn is_merge(&self) -> bool {
        self.parents.len() > 1
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct HistoryPage {
    pub commits: Vec<CommitRecord>,
    #[serde(default)]
    pub next_cursor: Option<u64>,
}

fn present<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<CommitRecord>>, D::Error> {
    Ok(Some(Option::<CommitRecord>::deserialize(d)?))
}

/// `GET /vault/{id}/heads`: every leaf commit. More than one means the vault has an unmerged fork.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct HeadsResponse {
    pub heads: Vec<CommitRecord>,
    /// The vault's physical head: `None` when an older server did not report it, `Some(None)`
    /// when the vault has no commits.
    #[serde(default, deserialize_with = "present")]
    pub head: Option<Option<CommitRecord>>,
    /// How many permanent deletions the vault has had (0 from a server without them).
    #[serde(default)]
    pub delete_epoch: u64,
}

impl HeadsResponse {
    pub fn has_head(&self) -> bool {
        self.head.is_some()
    }
}

/// One commit as `GET /vault/{id}/commits` lists it: `n` is its 1-based position in the log,
/// which is what an index's coverage is counted in.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct OrderedCommit {
    pub n: u64,
    #[serde(flatten)]
    pub record: CommitRecord,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CommitsPage {
    pub commits: Vec<OrderedCommit>,
    pub total: u64,
}

/// `GET /vault/{id}/blob/config`: how to upload, and whether this server allows permanent deletion.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct BlobConfig {
    #[serde(default)]
    pub pack_size: i64,
    #[serde(default)]
    pub allow_delete: bool,
    #[serde(default)]
    pub delete_epoch: u64,
}

/// What a permanent deletion removed, and the vault's deletion epoch after it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct BlobDeleteResult {
    pub deleted: u64,
    pub bytes: u64,
    pub delete_epoch: u64,
}

/// Where an index tree currently starts and how much of the commit log it covers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IndexPointer {
    pub version: u64,
    pub covers_n: u64,
    pub covers_root: String,
    pub root_hash: String,
    pub seal: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LeaseOutcome {
    Granted,
    Held,
    Complete,
    Lost,
}

/// The server's answer when a device asks for an opaque, client-defined lease.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LeaseClaim {
    pub outcome: LeaseOutcome,
    #[serde(default)]
    pub epoch: u64,
    #[serde(default, rename = "ttl_ms")]
    pub ttl_ms: u64,
    #[serde(default, rename = "retry_after_ms")]
    pub retry_after_ms: u64,
}

/// One of the account's sealed mirror settings, kept under a `slot` the device that added it
/// chose. The server stores and returns it without being able to read it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MirrorConfigRecord {
    pub slot: String,
    pub version: u64,
    pub sealed_hex: String,
    pub updated_at: String,
}

impl MirrorConfigRecord {
    pub fn sealed(&self) -> Option<Vec<u8>> {
        hex::decode(&self.sealed_hex).ok()
    }
}

/// What the server holds for an account and hands back at login: the KDF salt, the public key,
/// and the private key and vault content key wrapped under a key only the password can derive.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AccountKeysResponse {
    pub id: String,
    pub username: String,
    pub kdf_salt_hex: String,
    pub public_key_hex: String,
    pub wrapped_private_key_hex: String,
    pub wrapped_vault_key_hex: String,
    /// The same two keys wrapped under the recovery phrase's key. Only in `GET /account/keys`, and
    /// only when the account has a phrase.
    #[serde(default)]
    pub recovery: Option<RecoveryWrappedKeys>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RecoveryWrappedKeys {
    pub wrapped_private_key_hex: String,
    pub wrapped_vault_key_hex: String,
}

/// A signed-in session: `token` goes in every later request; the account's id is its vault's id.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AccountSession {
    pub token: String,
    pub expires_at: String,
    pub user: AccountKeysResponse,
}

/// One account's storage and this month's traffic against its limits.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AccountUsage {
    pub storage_used_bytes: u64,
    pub storage_limit_bytes: u64,
    pub traffic_in_bytes: u64,
    pub traffic_out_bytes: u64,
    pub traffic_limit_bytes: u64,
    pub traffic_period_start: String,
    pub traffic_period_end: String,
}

impl AccountUsage {
    pub fn traffic_used_bytes(&self) -> u64 {
        self.traffic_in_bytes + self.traffic_out_bytes
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AccountInfo {
    pub id: String,
    pub username: String,
    pub public_key_hex: String,
    /// When the account's recovery phrase was made (Unix seconds); none without one.
    #[serde(default)]
    pub recovery_created_at: Option<i64>,
    pub usage: AccountUsage,
}
