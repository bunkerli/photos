use std::fmt;

use crate::models::{CommitRecord, IndexPointer, MirrorConfigRecord};

pub type ApiResult<T> = std::result::Result<T, ApiError>;

#[derive(Debug, Clone)]
pub enum ApiError {
    /// The server answered with a failure. `code` is its machine-readable reason
    /// (`storage_limit_exceeded`, `invalid_credentials`, ...) when it gave one.
    Api { message: String, status: Option<u16>, code: Option<String> },
    /// The commit was refused because a parent did not match the vault's current history.
    CommitConflict { current_head: Option<CommitRecord> },
    /// The vault had blobs permanently deleted since the epoch the change was validated against:
    /// check what it relies on still exists, then commit again with `epoch`.
    DeleteEpochChanged { epoch: u64, current_head: Option<CommitRecord> },
    /// A permanent deletion was refused because commits were made since it was worked out.
    HeadMoved { head_n: u64 },
    /// The index pointer moved under the caller, or the caller tried to move it backwards.
    IndexPointerConflict { current: Option<IndexPointer> },
    /// The mirror settings changed under the caller: another device saved first.
    MirrorConfigConflict { current: Option<MirrorConfigRecord> },
    /// The server's commit log is not what this device already saw.
    Tampered(String),
    /// The share changed on the server (it has another version).
    ShareVersionConflict { current_version: u64 },
    /// The server could not be reached.
    Network(String),
    Format(String),
    Auth,
}

impl ApiError {
    pub fn status(&self) -> Option<u16> {
        match self {
            ApiError::Api { status, .. } => *status,
            ApiError::CommitConflict { .. }
            | ApiError::DeleteEpochChanged { .. }
            | ApiError::HeadMoved { .. }
            | ApiError::IndexPointerConflict { .. }
            | ApiError::MirrorConfigConflict { .. }
            | ApiError::ShareVersionConflict { .. } => Some(409),
            ApiError::Auth => Some(401),
            _ => None,
        }
    }

    pub fn code(&self) -> Option<&str> {
        match self {
            ApiError::Api { code, .. } => code.as_deref(),
            _ => None,
        }
    }

    /// The account's storage is full: writes are refused until its limit is raised.
    pub fn is_storage_limit(&self) -> bool {
        self.code() == Some("storage_limit_exceeded")
    }

    /// The account's traffic for the month is used up: blob transfers are refused until it resets.
    pub fn is_traffic_limit(&self) -> bool {
        self.code() == Some("traffic_limit_exceeded")
    }

    /// The session is no longer valid: sign in again.
    pub fn is_unauthorized(&self) -> bool {
        matches!(self, ApiError::Auth) || (self.status() == Some(401) && self.code() != Some("invalid_credentials"))
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApiError::Api { message, status, .. } => match status {
                Some(s) => write!(f, "server error {s}: {message}"),
                None => write!(f, "{message}"),
            },
            ApiError::CommitConflict { .. } => write!(f, "commit rejected: a parent did not match the vault's current history"),
            ApiError::DeleteEpochChanged { epoch, .. } => write!(f, "blobs were permanently deleted since this change was checked (deletion {epoch})"),
            ApiError::HeadMoved { head_n } => write!(f, "deletion refused: the vault has moved on (commit {head_n})"),
            ApiError::IndexPointerConflict { .. } => write!(f, "index pointer moved"),
            ApiError::MirrorConfigConflict { .. } => write!(f, "mirror settings changed"),
            ApiError::ShareVersionConflict { current_version } => write!(f, "the share changed on the server (version {current_version})"),
            ApiError::Tampered(m) => write!(f, "commit log tampered: {m}"),
            ApiError::Network(m) => write!(f, "network error: {m}"),
            ApiError::Format(m) => write!(f, "format error: {m}"),
            ApiError::Auth => write!(f, "authentication failed"),
        }
    }
}

impl std::error::Error for ApiError {}

impl From<serde_json::Error> for ApiError {
    fn from(e: serde_json::Error) -> Self {
        ApiError::Format(e.to_string())
    }
}

impl From<bunkerli_crypto::Error> for ApiError {
    fn from(e: bunkerli_crypto::Error) -> Self {
        match e {
            bunkerli_crypto::Error::Auth => ApiError::Auth,
            bunkerli_crypto::Error::Tampered(m) => ApiError::Tampered(m),
            other => ApiError::Format(other.to_string()),
        }
    }
}

/// The engine's own error kinds, so a failed call surfaces to the operations scheduler as the
/// kind it already retries or fails on.
impl From<ApiError> for bunkerli_crypto::Error {
    fn from(e: ApiError) -> Self {
        match e {
            ApiError::Auth => bunkerli_crypto::Error::Auth,
            ApiError::Network(m) => bunkerli_crypto::Error::Network(m),
            ApiError::Tampered(m) => bunkerli_crypto::Error::Tampered(m),
            ApiError::Format(m) => bunkerli_crypto::Error::Format(m),
            other => match other.status() {
                Some(status) => bunkerli_crypto::Error::Http { status, message: other.to_string() },
                None => bunkerli_crypto::Error::Format(other.to_string()),
            },
        }
    }
}
