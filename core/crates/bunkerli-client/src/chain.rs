use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use bunkerli_crypto::crypto::Key;
use bunkerli_crypto::seals;
use serde::{Deserialize, Serialize};

use crate::client::Client;
use crate::error::{ApiError, ApiResult};
use crate::models::CommitRecord;

/// The newest commit this device has verified for a vault.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChainPin {
    pub seq: u64,
    pub seal: String,
}

pub trait PinStore: Send + Sync + 'static {
    fn read(&self, vault_id: &str) -> ApiResult<Option<ChainPin>>;
    fn write(&self, vault_id: &str, pin: &ChainPin) -> ApiResult<()>;
}

#[derive(Default)]
pub struct MemoryPinStore(Mutex<HashMap<String, ChainPin>>);

impl PinStore for MemoryPinStore {
    fn read(&self, vault_id: &str) -> ApiResult<Option<ChainPin>> {
        Ok(self.0.lock().unwrap().get(vault_id).cloned())
    }

    fn write(&self, vault_id: &str, pin: &ChainPin) -> ApiResult<()> {
        self.0.lock().unwrap().insert(vault_id.into(), pin.clone());
        Ok(())
    }
}

/// Pins kept in a JSON file, `{vault id: {seq, seal}}`: the format the Dart apps wrote.
pub struct FilePinStore {
    path: PathBuf,
    lock: Mutex<()>,
}

impl FilePinStore {
    pub fn new(path: impl Into<PathBuf>) -> FilePinStore {
        FilePinStore { path: path.into(), lock: Mutex::new(()) }
    }

    fn load(&self) -> HashMap<String, ChainPin> {
        std::fs::read(&self.path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
}

impl PinStore for FilePinStore {
    fn read(&self, vault_id: &str) -> ApiResult<Option<ChainPin>> {
        let _guard = self.lock.lock().unwrap();
        Ok(self.load().get(vault_id).cloned())
    }

    fn write(&self, vault_id: &str, pin: &ChainPin) -> ApiResult<()> {
        let _guard = self.lock.lock().unwrap();
        let mut all = self.load();
        all.insert(vault_id.into(), pin.clone());
        std::fs::create_dir_all(self.path.parent().unwrap_or(Path::new("."))).map_err(|e| ApiError::Format(e.to_string()))?;
        let tmp = self.path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec(&all)?).map_err(|e| ApiError::Format(e.to_string()))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| ApiError::Format(e.to_string()))
    }
}

/// Keyed hash chain over a vault's commit log. Each commit carries a seal (see
/// `bunkerli_crypto::seals::commit_seal`). The server stores seals and enforces `seq` but never
/// holds the key, so it can neither forge nor splice records. This device also pins the newest
/// seal it has seen, which is what exposes a log that was rewritten, truncated or rolled back
/// behind its back.
pub struct CommitChain {
    key: Key,
    pins: Box<dyn PinStore>,
    tail: tokio::sync::Mutex<()>,
    /// Bumped every time this device records a commit of its own, so a head fetched before that
    /// moment can be recognised as merely stale rather than as a log that went backwards.
    epoch: AtomicU64,
}

impl CommitChain {
    pub fn new(vault_key: &Key, pins: Box<dyn PinStore>) -> CommitChain {
        CommitChain { key: seals::chain_key(vault_key), pins, tail: tokio::sync::Mutex::new(()), epoch: AtomicU64::new(0) }
    }

    pub fn pin_epoch(&self) -> u64 {
        self.epoch.load(Ordering::SeqCst)
    }

    pub fn seal(&self, seq: u64, prev: Option<&str>, parents: &[String], root: &str, note: Option<&str>) -> ApiResult<String> {
        Ok(seals::commit_seal(&self.key, seq, prev, parents, root, note)?)
    }

    fn sealed(&self, r: &CommitRecord) -> ApiResult<bool> {
        match &r.seal {
            None => Ok(false),
            Some(have) => Ok(*have == self.seal(r.seq, r.prev.as_deref(), &r.parents, &r.root_hash, r.note.as_deref())?),
        }
    }

    /// Checks that `next` is the sealed commit right after `from`, which this device verified.
    pub fn follows(&self, from: &CommitRecord, next: &CommitRecord) -> ApiResult<()> {
        if next.seq != from.seq + 1 || from.seal.is_none() || next.prev != from.seal || !self.sealed(next)? {
            return Err(ApiError::Tampered(format!("history is broken between commits {} and {}", from.seq, next.seq)));
        }
        Ok(())
    }

    /// Checks `head` (`None`: the vault has no commits) against what this device has seen,
    /// walking back through history when other devices committed in between.
    pub async fn check_head(&self, client: &Client, vault_id: &str, head: Option<&CommitRecord>, epoch: Option<u64>) -> ApiResult<()> {
        let _serialized = self.tail.lock().await;
        let pin = self.pins.read(vault_id)?;
        let Some(head) = head else {
            if pin.is_some() {
                return Err(ApiError::Tampered("the commit log is empty but this device has seen commits".into()));
            }
            return Ok(());
        };
        if head.seq == 0 {
            if pin.is_some() {
                return Err(ApiError::Tampered("the commit log lost its sealed records".into()));
            }
            return Ok(());
        }
        if !self.sealed(head)? {
            return Err(ApiError::Tampered(format!("commit {} does not verify", head.seq)));
        }
        if let Some(pin) = &pin {
            if head.seq < pin.seq {
                if epoch.is_some_and(|e| e != self.pin_epoch()) {
                    return Ok(());
                }
                return Err(ApiError::Tampered(format!("the commit log was cut back from {} to {}", pin.seq, head.seq)));
            }
            if head.seq == pin.seq {
                if head.seal.as_deref() != Some(pin.seal.as_str()) {
                    return Err(ApiError::Tampered(format!("commit {} differs from the one this device saw", head.seq)));
                }
                return Ok(());
            }
            if head.seq == pin.seq + 1 {
                if head.prev.as_deref() != Some(pin.seal.as_str()) {
                    return Err(ApiError::Tampered(format!("commit {} does not follow the one this device saw", head.seq)));
                }
            } else {
                self.walk_back(client, vault_id, head, pin).await?;
            }
        }
        self.pins.write(vault_id, &ChainPin { seq: head.seq, seal: head.seal.clone().unwrap_or_default() })
    }

    async fn walk_back(&self, client: &Client, vault_id: &str, head: &CommitRecord, pin: &ChainPin) -> ApiResult<()> {
        let ended = || ApiError::Tampered("history ends before reaching a commit this device saw".into());
        let mut current = head.clone();
        let mut cursor = 1;
        loop {
            let page = client.history(vault_id, cursor, 100).await?;
            if page.commits.is_empty() {
                return Err(ended());
            }
            for older in page.commits {
                if older.seq >= current.seq {
                    continue;
                }
                if older.seq != current.seq - 1 || older.seal.is_none() || current.prev != older.seal || !self.sealed(&older)? {
                    return Err(ApiError::Tampered(format!("history is broken between commits {} and {}", older.seq, current.seq)));
                }
                if older.seq == pin.seq {
                    if older.seal.as_deref() != Some(pin.seal.as_str()) {
                        return Err(ApiError::Tampered(format!("commit {} differs from the one this device saw", pin.seq)));
                    }
                    return Ok(());
                }
                current = older;
            }
            cursor = page.next_cursor.ok_or_else(ended)?;
        }
    }

    /// Records a commit this device made itself.
    pub async fn pin(&self, vault_id: &str, record: &CommitRecord) -> ApiResult<()> {
        let _serialized = self.tail.lock().await;
        let Some(seal) = &record.seal else { return Ok(()) };
        if record.seq == 0 {
            return Ok(());
        }
        self.epoch.fetch_add(1, Ordering::SeqCst);
        let current = self.pins.read(vault_id)?;
        if current.is_none_or(|c| record.seq > c.seq) {
            self.pins.write(vault_id, &ChainPin { seq: record.seq, seal: seal.clone() })?;
        }
        Ok(())
    }
}
