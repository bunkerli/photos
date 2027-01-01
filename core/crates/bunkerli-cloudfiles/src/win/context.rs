use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bunkerli_api::Credentials;
use bunkerli_keep_api::{FinderError, FinderVault};
use windows::Win32::Foundation::{
    NTSTATUS, STATUS_CLOUD_FILE_AUTHENTICATION_FAILED, STATUS_CLOUD_FILE_INSUFFICIENT_RESOURCES, STATUS_CLOUD_FILE_NETWORK_UNAVAILABLE,
    STATUS_CLOUD_FILE_REQUEST_CANCELED, STATUS_CLOUD_FILE_UNSUCCESSFUL, STATUS_OBJECT_NAME_NOT_FOUND,
};

use super::storage;

/// Why a request could not be served.
#[derive(Debug)]
pub enum Failure {
    /// Signed out, or the session could not be read.
    NotAuthenticated,
    Vault(FinderError),
    Io(String),
}

impl From<FinderError> for Failure {
    fn from(e: FinderError) -> Self {
        Failure::Vault(e)
    }
}

impl From<std::io::Error> for Failure {
    fn from(e: std::io::Error) -> Self {
        Failure::Io(e.to_string())
    }
}

impl From<windows::core::Error> for Failure {
    fn from(e: windows::core::Error) -> Self {
        Failure::Io(e.to_string())
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::NotAuthenticated => write!(f, "not signed in"),
            Failure::Vault(e) => write!(f, "{e}"),
            Failure::Io(e) => write!(f, "{e}"),
        }
    }
}

impl Failure {
    pub fn is_not_found(&self) -> bool {
        matches!(self, Failure::Vault(FinderError::Failed { kind, .. }) if kind == "not_found")
    }

    /// What Explorer is told: sign in again, the server is out of reach, it is full.
    pub fn status(&self) -> NTSTATUS {
        match self {
            Failure::NotAuthenticated => STATUS_CLOUD_FILE_AUTHENTICATION_FAILED,
            Failure::Vault(FinderError::Cancelled) => STATUS_CLOUD_FILE_REQUEST_CANCELED,
            Failure::Vault(FinderError::Failed { kind, status, .. }) => match kind.as_str() {
                "not_found" => STATUS_OBJECT_NAME_NOT_FOUND,
                "auth" | "tampered" => STATUS_CLOUD_FILE_AUTHENTICATION_FAILED,
                "http" if *status == 507 || *status == 413 => STATUS_CLOUD_FILE_INSUFFICIENT_RESOURCES,
                "http" if *status == 401 || *status == 403 => STATUS_CLOUD_FILE_AUTHENTICATION_FAILED,
                "format" | "io" => STATUS_CLOUD_FILE_UNSUCCESSFUL,
                _ => STATUS_CLOUD_FILE_NETWORK_UNAVAILABLE,
            },
            Failure::Io(_) => STATUS_CLOUD_FILE_UNSUCCESSFUL,
        }
    }
}

struct State {
    vault: Option<Arc<FinderVault>>,
    credentials: Option<Credentials>,
    checked: Option<Instant>,
}

/// The vault of the root's account as the provider sees it, opened again when the account's
/// session changes (checked at most every 2 s), as Finder's `FinderContext`. Every call blocks.
pub struct VaultContext {
    vault_id: String,
    state: Mutex<State>,
    opened: Box<dyn Fn(&Arc<FinderVault>) + Send + Sync>,
}

fn same(a: &Credentials, b: &Credentials) -> bool {
    a.server_url == b.server_url && a.username == b.username && a.vault_id == b.vault_id && a.vault_key_hex == b.vault_key_hex && a.token == b.token
}

impl VaultContext {
    pub fn new(vault_id: &str, opened: impl Fn(&Arc<FinderVault>) + Send + Sync + 'static) -> VaultContext {
        VaultContext { vault_id: vault_id.to_string(), state: Mutex::new(State { vault: None, credentials: None, checked: None }), opened: Box::new(opened) }
    }

    pub fn get(&self) -> Result<Arc<FinderVault>, Failure> {
        let mut state = self.state.lock().unwrap();
        if let (Some(vault), Some(at)) = (&state.vault, state.checked) {
            if at.elapsed() < Duration::from_secs(2) {
                return Ok(vault.clone());
            }
        }
        state.checked = Some(Instant::now());
        let Some(saved) = storage::credentials(&self.vault_id) else {
            if let Some(v) = state.vault.take() {
                v.close();
            }
            state.credentials = None;
            return Err(Failure::NotAuthenticated);
        };
        if let (Some(vault), Some(c)) = (&state.vault, &state.credentials) {
            if same(c, &saved) {
                return Ok(vault.clone());
            }
        }
        if let Some(v) = state.vault.take() {
            v.close();
        }
        match FinderVault::open(saved.clone(), storage::data_dir().to_string_lossy().into_owned()) {
            Ok(vault) => {
                log::info!("opened the vault");
                state.vault = Some(vault.clone());
                state.credentials = Some(saved);
                (self.opened)(&vault);
                Ok(vault)
            }
            Err(e) => {
                log::error!("could not open the vault: {e}");
                Err(e.into())
            }
        }
    }

    pub fn close(&self) {
        let mut state = self.state.lock().unwrap();
        if let Some(v) = state.vault.take() {
            v.close();
        }
        state.credentials = None;
    }
}
