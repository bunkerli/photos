//! Work a row asks for only once it has stayed in view for a moment (`ThumbnailLoader.loadDelay`
//! and the size lookup of `browser_list_row.dart`): dragging a scrollbar thumb across a big folder
//! brings thousands of rows into view a second, and each would otherwise queue a fetch nobody
//! looks at. The clock is passed in so the rule is tested without waiting.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::time::{Duration, Instant};

/// How long a row stays in view before it asks for its missing size or thumbnail.
pub const DWELL: Duration = Duration::from_millis(150);

pub struct Dwell<K> {
    entered: HashMap<K, Instant>,
    started: HashSet<K>,
    wait: Duration,
}

impl<K: Clone + Eq + Hash> Dwell<K> {
    pub fn new(wait: Duration) -> Dwell<K> {
        Dwell { entered: HashMap::new(), started: HashSet::new(), wait }
    }

    /// The keys of the rows in view now that want work. Returns those that have left view since
    /// the last call and had started: their work is to be cancelled.
    pub fn show(&mut self, keys: impl IntoIterator<Item = K>, now: Instant) -> Vec<K> {
        let keys: HashSet<K> = keys.into_iter().collect();
        self.entered.retain(|k, _| keys.contains(k));
        let mut left = Vec::new();
        self.started.retain(|k| {
            let stays = keys.contains(k);
            if !stays {
                left.push(k.clone());
            }
            stays
        });
        for k in keys {
            if !self.started.contains(&k) {
                self.entered.entry(k).or_insert(now);
            }
        }
        left
    }

    /// The keys that have been in view for the whole wait and have not started; they are marked
    /// started.
    pub fn due(&mut self, now: Instant) -> Vec<K> {
        let due: Vec<K> = self.entered.iter().filter(|(_, t)| now.duration_since(**t) >= self.wait).map(|(k, _)| k.clone()).collect();
        for k in &due {
            self.entered.remove(k);
            self.started.insert(k.clone());
        }
        due
    }

    /// When the next key falls due, if one is waiting.
    pub fn next_due(&self) -> Option<Instant> {
        self.entered.values().min().map(|t| *t + self.wait)
    }

    /// The work for `key` ended: it is no longer started, so it is asked for again only after
    /// it leaves view and comes back (and only if it still wants work then).
    pub fn finished(&mut self, key: &K) {
        self.started.remove(key);
    }

}
