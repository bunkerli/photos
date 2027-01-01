//! Keeping two devices from doing the same catch-up pass (`job_coordination.dart`): a job names
//! what it is about to do (a resource and the exact input revision), and the server grants one
//! device a lease on it, tells the others it is held, or that it is already complete.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bunkerli_client::{ApiError, Client, LeaseOutcome};
use bunkerli_crypto::crypto::Key;

use super::{BoxFuture, Callback, Listeners, Listening};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobCoordination {
    pub resource: String,
    pub revision: String,
}

impl JobCoordination {
    pub fn new(resource: impl Into<String>, revision: impl Into<String>) -> JobCoordination {
        JobCoordination { resource: resource.into(), revision: revision.into() }
    }
}

pub enum CoordinatedClaim {
    Granted(Arc<dyn CoordinatedLease>),
    Held(Duration),
    Complete,
    Unavailable(Duration),
}

pub trait JobCoordinator: Send + Sync {
    fn claim<'a>(&'a self, work: &'a JobCoordination) -> BoxFuture<'a, Result<CoordinatedClaim, String>>;
}

pub trait CoordinatedLease: Send + Sync {
    fn valid(&self) -> bool;
    /// Hears when the lease is lost.
    fn listen(&self, f: Callback) -> Listening;
    fn complete(&self) -> BoxFuture<'_, Result<(), String>>;
    fn release(&self) -> BoxFuture<'_, ()>;
}

/// Leases from the vault's server. The names it sends are keyed hashes, so the server learns
/// nothing about what the work is.
pub struct ServerJobCoordinator {
    client: Arc<Client>,
    vault_id: String,
    holder: String,
    key: Key,
}

impl ServerJobCoordinator {
    /// `key` is the vault key; `holder` this device's id.
    pub fn new(client: Arc<Client>, vault_id: &str, holder: &str, vault_key: &Key) -> ServerJobCoordinator {
        ServerJobCoordinator { client, vault_id: vault_id.into(), holder: holder.into(), key: bunkerli_crypto::seals::lease_token_key(vault_key) }
    }
}

impl JobCoordinator for ServerJobCoordinator {
    fn claim<'a>(&'a self, work: &'a JobCoordination) -> BoxFuture<'a, Result<CoordinatedClaim, String>> {
        Box::pin(async move {
            let lease = bunkerli_crypto::seals::lease(&self.key, &work.resource);
            let holder = bunkerli_crypto::seals::holder(&self.key, &self.holder);
            let revision = bunkerli_crypto::seals::revision(&self.key, &work.resource, &work.revision);
            let result = match self.client.claim_lease(&self.vault_id, &lease, &holder, &revision).await {
                Ok(result) => result,
                Err(ApiError::Api { status: Some(404), .. }) => return Ok(CoordinatedClaim::Unavailable(Duration::from_secs(30))),
                Err(e) => return Err(e.to_string()),
            };
            let retry = Duration::from_millis(result.retry_after_ms);
            Ok(match result.outcome {
                LeaseOutcome::Complete => CoordinatedClaim::Complete,
                LeaseOutcome::Held | LeaseOutcome::Lost => CoordinatedClaim::Held(retry),
                LeaseOutcome::Granted => CoordinatedClaim::Granted(ServerLease::start(
                    self.client.clone(),
                    self.vault_id.clone(),
                    holder,
                    lease,
                    revision,
                    result.epoch,
                    Duration::from_millis(result.ttl_ms.max(1)),
                )),
            })
        })
    }
}

/// A granted lease, renewed every minute (or half its lifetime, if shorter) until it ends, and
/// lost if a renewal is refused or does not come back in time.
struct ServerLease {
    client: Arc<Client>,
    vault_id: String,
    holder: String,
    lease: String,
    revision: String,
    epoch: u64,
    valid: AtomicBool,
    ended: AtomicBool,
    listeners: Arc<Listeners>,
    renewer: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl ServerLease {
    fn start(client: Arc<Client>, vault_id: String, holder: String, lease: String, revision: String, epoch: u64, ttl: Duration) -> Arc<ServerLease> {
        let me = Arc::new(ServerLease {
            client,
            vault_id,
            holder,
            lease,
            revision,
            epoch,
            valid: AtomicBool::new(true),
            ended: AtomicBool::new(false),
            listeners: Listeners::new(),
            renewer: Mutex::new(None),
        });
        let weak = Arc::downgrade(&me);
        let every = Duration::from_secs(60).min(ttl / 2);
        let task = bunkerli_core::blobs::runtime().spawn(async move {
            loop {
                tokio::time::sleep(every).await;
                let Some(me) = weak.upgrade() else { return };
                if !me.valid() {
                    return;
                }
                let renewed = tokio::time::timeout(ttl.saturating_sub(every), me.client.renew_lease(&me.vault_id, &me.lease, &me.holder, me.epoch, &me.revision)).await;
                match renewed {
                    Ok(Ok(result)) if result.outcome == LeaseOutcome::Granted => {}
                    _ => {
                        me.lose();
                        return;
                    }
                }
            }
        });
        *me.renewer.lock().unwrap() = Some(task);
        me
    }

    fn lose(&self) {
        if self.ended.load(Ordering::Acquire) || !self.valid.swap(false, Ordering::AcqRel) {
            return;
        }
        self.listeners.notify();
    }

    fn end(&self) {
        self.ended.store(true, Ordering::Release);
        if let Some(task) = self.renewer.lock().unwrap().take() {
            task.abort();
        }
    }
}

impl CoordinatedLease for ServerLease {
    fn valid(&self) -> bool {
        self.valid.load(Ordering::Acquire) && !self.ended.load(Ordering::Acquire)
    }

    fn listen(&self, f: Callback) -> Listening {
        self.listeners.add(f)
    }

    fn complete(&self) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async move {
            if !self.valid() {
                return Err("the job lease was lost".into());
            }
            self.client.complete_lease(&self.vault_id, &self.lease, &self.holder, self.epoch, &self.revision).await.map_err(|e| e.to_string())?;
            self.end();
            Ok(())
        })
    }

    fn release(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            if self.ended.load(Ordering::Acquire) {
                return;
            }
            let was_valid = self.valid();
            self.end();
            if was_valid {
                let _ = self.client.release_lease(&self.vault_id, &self.lease, &self.holder, self.epoch).await;
            }
        })
    }
}

impl Drop for ServerLease {
    fn drop(&mut self) {
        self.end();
    }
}
