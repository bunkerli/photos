//! Two devices committed from the same ancestor while unable to see each other's writes, so the
//! vault has more than one head. This finds the heads' common ancestor and has
//! [`bunkerli_core::conflict::fork`] three-way merge them.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bunkerli_client::{Client, CommitsPage};
pub use bunkerli_core::conflict::fork::MergeResult;
use bunkerli_core::conflict::fork::merge_trees;
use bunkerli_core::vault::{Engine, Vault};
use bunkerli_store::ops::registry::BoxFuture;
use bunkerli_store::{Error, Result};
use tokio::sync::Mutex;

const COMMIT_PAGE: u64 = 200;
const PARALLEL_PAGES: u64 = 6;

/// The vault's commit log, oldest first and numbered from 1.
pub trait CommitLog: Send + Sync {
    fn commits_after(&self, after: u64, limit: u64) -> BoxFuture<'static, Result<CommitsPage>>;
}

pub struct ServerLog {
    pub client: Arc<Client>,
    pub vault_id: String,
}

impl CommitLog for ServerLog {
    fn commits_after(&self, after: u64, limit: u64) -> BoxFuture<'static, Result<CommitsPage>> {
        let (client, vault_id) = (self.client.clone(), self.vault_id.clone());
        Box::pin(async move { client.commits_after(&vault_id, after, limit).await.map_err(Error::from) })
    }
}

#[derive(Default)]
struct CommitDag {
    parents_of: HashMap<String, Vec<String>>,
    ordinal_of: HashMap<String, u64>,
    loaded: u64,
}

impl CommitDag {
    fn add(&mut self, page: CommitsPage) {
        for commit in page.commits {
            if commit.n != self.loaded + 1 {
                continue;
            }
            self.ordinal_of.insert(commit.record.root_hash.clone(), commit.n);
            self.parents_of.insert(commit.record.root_hash, commit.record.parents);
            self.loaded = commit.n;
        }
    }
}

pub struct MergeEngine {
    vault: Arc<Vault>,
    log: Arc<dyn CommitLog>,
    device_id: String,
    dag: Mutex<CommitDag>,
}

impl MergeEngine {
    pub fn new(vault: Arc<Vault>, log: Arc<dyn CommitLog>, device_id: &str) -> MergeEngine {
        MergeEngine { vault, log, device_id: device_id.into(), dag: Mutex::new(CommitDag::default()) }
    }

    /// Finds the last common ancestor of the two heads, then three-way merges: the head with
    /// the higher commit-log position is the merge base (its result wins at any path only it
    /// changed, or where both sides agree); the other head's conflicting entries are kept as
    /// conflicted copies.
    pub async fn merge(&self, head_a: &str, head_b: &str) -> Result<MergeResult> {
        let (ancestor, base_head, other_head) = {
            let dag = self.load_commit_dag().await?;
            let Some(ancestor) = last_common_ancestor(&dag.parents_of, &dag.ordinal_of, head_a, head_b) else {
                return Err(Error::Format(format!("no common ancestor between {head_a} and {head_b} — vault history is inconsistent")));
            };
            let ordinal = |r: &str| dag.ordinal_of.get(r).copied().unwrap_or(0);
            let base = if ordinal(head_a) >= ordinal(head_b) { head_a } else { head_b };
            let other = if base == head_a { head_b } else { head_a };
            (ancestor, base.to_string(), other.to_string())
        };
        log::info!("merging: base={base_head} other={other_head} ancestor={ancestor}");
        let engine = Engine::new(self.vault.clone());
        let device_id = self.device_id.clone();
        tokio::task::spawn_blocking(move || merge_trees(&engine, &device_id, &ancestor, &base_head, &other_head))
            .await
            .map_err(|e| Error::Format(e.to_string()))?
    }

    /// Every commit this vault has had: `root -> parents` and `root -> its position in the
    /// log`. The log only grows, so what an earlier merge read is kept and only the commits
    /// after it are fetched, several pages at a time.
    async fn load_commit_dag(&self) -> Result<tokio::sync::MutexGuard<'_, CommitDag>> {
        let mut dag = self.dag.lock().await;
        let mut first = self.log.commits_after(dag.loaded, COMMIT_PAGE).await?;
        if first.total < dag.loaded {
            *dag = CommitDag::default();
            first = self.log.commits_after(0, COMMIT_PAGE).await?;
        }
        let total = first.total;
        dag.add(first);
        while dag.loaded < total {
            let mut starts = Vec::new();
            let mut start = dag.loaded;
            while start < total && start < dag.loaded + COMMIT_PAGE * PARALLEL_PAGES {
                starts.push(start);
                start += COMMIT_PAGE;
            }
            let fetches: Vec<_> = starts.into_iter().map(|s| tokio::spawn(self.log.commits_after(s, COMMIT_PAGE))).collect();
            let mut pages = Vec::new();
            for fetch in fetches {
                pages.push(fetch.await.map_err(|e| Error::Format(e.to_string()))??);
            }
            let before = dag.loaded;
            for page in pages {
                dag.add(page);
            }
            if dag.loaded == before {
                break;
            }
        }
        Ok(dag)
    }
}

/// The closest common ancestor: the intersection's member with the highest position in the
/// log. Any older shared one would make paths neither side touched after the fork look changed.
fn last_common_ancestor(parents_of: &HashMap<String, Vec<String>>, ordinal_of: &HashMap<String, u64>, a: &str, b: &str) -> Option<String> {
    let ancestors_of = |root: &str| {
        let mut seen: Vec<String> = Vec::new();
        let mut seen_set = HashSet::new();
        let mut stack = vec![root.to_string()];
        while let Some(r) = stack.pop() {
            if !seen_set.insert(r.clone()) {
                continue;
            }
            if let Some(parents) = parents_of.get(&r) {
                stack.extend(parents.iter().cloned());
            }
            seen.push(r);
        }
        (seen, seen_set)
    };
    let (of_a, _) = ancestors_of(a);
    let (_, of_b) = ancestors_of(b);
    let ordinal = |r: &str| ordinal_of.get(r).copied().unwrap_or(0);
    of_a.into_iter().filter(|r| of_b.contains(r)).reduce(|x, y| if ordinal(&x) >= ordinal(&y) { x } else { y })
}
