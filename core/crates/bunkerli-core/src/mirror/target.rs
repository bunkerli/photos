use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::error::{Error, Result};

/// Where the mirror is kept: an object store with whole-object reads and writes. Blocking, like
/// [crate::blobs::Blobs]; every call takes the time it is allowed, so the caller can promise
/// that nothing is still in flight when its lease could run out.
pub trait MirrorTarget: Send + Sync {
    fn exists(&self, key: &str, timeout: Duration) -> Result<bool>;
    fn get(&self, key: &str, timeout: Duration) -> Result<Option<Vec<u8>>>;
    fn put(&self, key: &str, bytes: &[u8], timeout: Duration) -> Result<()>;
    /// `len` bytes of the object from `offset`, or None when there is no such object. A store
    /// that cannot do ranges answers with the whole object cut down here.
    fn get_range(&self, key: &str, offset: u64, len: u64, timeout: Duration) -> Result<Option<Vec<u8>>> {
        Ok(self.get(key, timeout)?.map(|all| {
            let from = (offset as usize).min(all.len());
            all[from..(from + len as usize).min(all.len())].to_vec()
        }))
    }
    /// Every key that starts with `prefix`, in order, all pages.
    fn list(&self, prefix: &str, timeout: Duration) -> Result<Vec<String>>;
    /// The names of the folders directly under `prefix` (empty or ending in a slash), in order.
    fn folders(&self, prefix: &str, timeout: Duration) -> Result<Vec<String>> {
        let mut out: Vec<String> = self.list(prefix, timeout)?.iter().filter_map(|key| Some(key.strip_prefix(prefix)?.split_once('/')?.0.to_string())).collect();
        out.dedup();
        Ok(out)
    }
    /// Removes the object (gone already is fine). A store, or keys, that may not delete refuse it.
    fn delete(&self, key: &str, _timeout: Duration) -> Result<()> {
        Err(Error::Http { status: 501, message: format!("this store cannot delete {key}") })
    }
    /// Writes so far that the store confirmed by checksum, and writes it accepted without saying
    /// (a store that cannot check what it was sent).
    fn write_checks(&self) -> (u64, u64) {
        (0, 0)
    }
}

/// A [MirrorTarget] in memory, for tests: counts what is done to it, and can be told to fail.
#[derive(Default)]
pub struct MemoryTarget {
    objects: Mutex<BTreeMap<String, Vec<u8>>>,
    pub puts: AtomicU64,
    pub heads: AtomicU64,
    pub gets: AtomicU64,
    pub deletes: AtomicU64,
    /// Refuses deletes, as a store does for keys that may only write.
    pub refuse_deletes: std::sync::atomic::AtomicBool,
    fail_puts: Mutex<Option<Box<dyn Fn(&str, u64) -> bool + Send + Sync>>>,
    on_put: Mutex<Option<Box<dyn Fn(&str) + Send + Sync>>>,
}

impl MemoryTarget {
    pub fn new() -> Arc<MemoryTarget> {
        Arc::new(MemoryTarget::default())
    }

    /// Makes `put` fail (as if the network dropped) while `fail(key, puts so far)` is true.
    pub fn fail_puts_when(&self, fail: impl Fn(&str, u64) -> bool + Send + Sync + 'static) {
        *self.fail_puts.lock().unwrap() = Some(Box::new(fail));
    }

    pub fn stop_failing(&self) {
        *self.fail_puts.lock().unwrap() = None;
    }

    /// Runs `hook(key)` after every successful put.
    pub fn after_put(&self, hook: impl Fn(&str) + Send + Sync + 'static) {
        *self.on_put.lock().unwrap() = Some(Box::new(hook));
    }

    pub fn keys(&self) -> Vec<String> {
        self.objects.lock().unwrap().keys().cloned().collect()
    }

    pub fn keys_with(&self, part: &str) -> Vec<String> {
        self.keys().into_iter().filter(|k| k.contains(part)).collect()
    }

    pub fn read(&self, key: &str) -> Option<Vec<u8>> {
        self.objects.lock().unwrap().get(key).cloned()
    }

    pub fn insert(&self, key: &str, bytes: &[u8]) {
        self.objects.lock().unwrap().insert(key.to_string(), bytes.to_vec());
    }

    pub fn remove(&self, key: &str) {
        self.objects.lock().unwrap().remove(key);
    }
}

impl MirrorTarget for MemoryTarget {
    fn exists(&self, key: &str, _timeout: Duration) -> Result<bool> {
        self.heads.fetch_add(1, Ordering::Relaxed);
        Ok(self.objects.lock().unwrap().contains_key(key))
    }

    fn get(&self, key: &str, _timeout: Duration) -> Result<Option<Vec<u8>>> {
        self.gets.fetch_add(1, Ordering::Relaxed);
        Ok(self.objects.lock().unwrap().get(key).cloned())
    }

    fn put(&self, key: &str, bytes: &[u8], _timeout: Duration) -> Result<()> {
        let so_far = self.puts.fetch_add(1, Ordering::Relaxed);
        if let Some(fail) = self.fail_puts.lock().unwrap().as_ref() {
            if fail(key, so_far) {
                return Err(Error::Network("the mirror dropped the connection".into()));
            }
        }
        self.objects.lock().unwrap().insert(key.to_string(), bytes.to_vec());
        if let Some(hook) = self.on_put.lock().unwrap().as_ref() {
            hook(key);
        }
        Ok(())
    }

    fn list(&self, prefix: &str, _timeout: Duration) -> Result<Vec<String>> {
        Ok(self.objects.lock().unwrap().keys().filter(|k| k.starts_with(prefix)).cloned().collect())
    }

    fn delete(&self, key: &str, _timeout: Duration) -> Result<()> {
        if self.refuse_deletes.load(Ordering::Relaxed) {
            return Err(Error::Http { status: 403, message: "AccessDenied".into() });
        }
        self.deletes.fetch_add(1, Ordering::Relaxed);
        self.objects.lock().unwrap().remove(key);
        Ok(())
    }
}
