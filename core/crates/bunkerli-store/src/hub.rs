use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, Weak};

use crate::change::{ChangeSet, Dep};

pub type Callback = Arc<dyn Fn() + Send + Sync>;

struct Sub {
    /// `None` hears every change set, with its content.
    deps: Option<Vec<Dep>>,
    callback: Arc<dyn Fn(&ChangeSet) + Send + Sync>,
}

/// The live queries this process holds. A change that meets what a query depends on calls its
/// callback at once, on the thread that committed (or polled) the change; the callback fetches the
/// result again. There is no timer and no gathering: a burst of commits is a burst of calls, and a
/// UI that wants fewer coalesces them itself.
#[derive(Default)]
pub struct Hub {
    next: Mutex<u64>,
    subs: Mutex<BTreeMap<u64, Sub>>,
}

impl Hub {
    pub fn new() -> Arc<Hub> {
        Arc::new(Hub::default())
    }

    pub fn subscribe(self: &Arc<Self>, deps: Vec<Dep>, callback: Callback) -> Subscription {
        self.add(Some(deps), Arc::new(move |_| callback()))
    }

    /// [`Self::subscribe`], with the change set that met `deps`.
    pub fn subscribe_changes(self: &Arc<Self>, deps: Vec<Dep>, callback: impl Fn(&ChangeSet) + Send + Sync + 'static) -> Subscription {
        self.add(Some(deps), Arc::new(callback))
    }

    /// Hears every change set as it is published, for tests and tools.
    pub fn tap(self: &Arc<Self>, callback: impl Fn(&ChangeSet) + Send + Sync + 'static) -> Subscription {
        self.add(None, Arc::new(callback))
    }

    fn add(self: &Arc<Self>, deps: Option<Vec<Dep>>, callback: Arc<dyn Fn(&ChangeSet) + Send + Sync>) -> Subscription {
        let id = {
            let mut next = self.next.lock().unwrap();
            *next += 1;
            *next
        };
        self.subs.lock().unwrap().insert(id, Sub { deps, callback });
        Subscription { id, hub: Arc::downgrade(self) }
    }

    pub fn dispatch(&self, changes: &ChangeSet) {
        let hit: Vec<Arc<dyn Fn(&ChangeSet) + Send + Sync>> = self
            .subs
            .lock()
            .unwrap()
            .values()
            .filter(|s| s.deps.as_ref().is_none_or(|deps| deps.iter().any(|d| d.hit(changes))))
            .map(|s| s.callback.clone())
            .collect();
        for callback in hit {
            callback(changes);
        }
    }

    pub fn count(&self) -> usize {
        self.subs.lock().unwrap().len()
    }
}

/// Dropping a subscription (or calling [`Subscription::cancel`]) ends it.
pub struct Subscription {
    id: u64,
    hub: Weak<Hub>,
}

impl Subscription {
    pub fn cancel(self) {}
}

impl Drop for Subscription {
    fn drop(&mut self) {
        if let Some(hub) = self.hub.upgrade() {
            hub.subs.lock().unwrap().remove(&self.id);
        }
    }
}
