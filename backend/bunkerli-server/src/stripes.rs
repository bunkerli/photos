use std::hash::{BuildHasher, Hash};
use std::sync::{Mutex, MutexGuard, TryLockError};

/// A fixed set of locks shared out by key (a vault, a vault's index), so locking per key costs the
/// same memory however many keys the server has seen. Two keys can share a lock, so code holding one
/// must never wait for another from the same set.
pub struct Stripes {
    locks: Vec<Mutex<()>>,
    hasher: std::collections::hash_map::RandomState,
}

impl Stripes {
    pub fn new(count: usize) -> Self {
        Self { locks: (0..count).map(|_| Mutex::new(())).collect(), hasher: Default::default() }
    }

    fn slot(&self, key: &(impl Hash + ?Sized)) -> usize {
        (self.hasher.hash_one(key) % self.locks.len() as u64) as usize
    }

    pub fn lock(&self, key: &(impl Hash + ?Sized)) -> MutexGuard<'_, ()> {
        self.locks[self.slot(key)].lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The key's lock if nobody holds it, without waiting.
    pub fn try_lock(&self, key: &(impl Hash + ?Sized)) -> Option<MutexGuard<'_, ()>> {
        match self.locks[self.slot(key)].try_lock() {
            Ok(guard) => Some(guard),
            Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        }
    }
}
