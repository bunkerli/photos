use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;

use crate::edits::DraftResult;
use crate::local_head::LocalHead;
use crate::ops::model::Condition;
use crate::ops::runner::{HeadGuard, Inner};
use crate::ops::db;
use crate::store::Store;
use crate::{Error, Result};

pub struct StatusSet {
    pub item: String,
    pub path: Vec<String>,
    pub state: String,
    pub error: Option<String>,
}

/// What a running step can see and change. Nothing it does to the head, the variables or the
/// item statuses is stored until the step answers `Done`; then all of it is stored in one
/// transaction.
pub struct StepContext {
    pub op: String,
    pub index: i64,
    pub(crate) env: Arc<Inner>,
    vars: BTreeMap<String, String>,
    pub(crate) new_vars: Vec<(String, String)>,
    pub(crate) drafts: Vec<DraftResult>,
    pub(crate) statuses: Vec<StatusSet>,
    pub(crate) cleared: Vec<String>,
    pub(crate) after_commit: Vec<PathBuf>,
    pub preview_cache_written: bool,
    pub(crate) base: Option<String>,
    pub(crate) root: Option<String>,
    pub(crate) guard: Option<HeadGuard>,
    /// In a core batch the steps only collect their requests; the runner makes them together.
    pub(crate) batch: bool,
    pub(crate) batch_requests: Vec<Value>,
}

impl StepContext {
    pub(crate) fn new(env: Arc<Inner>, op: &str, index: i64, vars: BTreeMap<String, String>) -> StepContext {
        StepContext {
            op: op.into(),
            index,
            env,
            vars,
            new_vars: Vec::new(),
            drafts: Vec::new(),
            statuses: Vec::new(),
            cleared: Vec::new(),
            after_commit: Vec::new(),
            preview_cache_written: false,
            base: None,
            root: None,
            guard: None,
            batch: false,
            batch_requests: Vec::new(),
        }
    }

    pub fn store(&self) -> &Store {
        &self.env.queue.store
    }

    pub fn head(&self) -> &LocalHead {
        &self.env.queue.head
    }

    pub fn variable(&self, name: &str) -> Option<&str> {
        self.vars.get(name).map(String::as_str)
    }

    pub fn require_var(&self, name: &str) -> Result<&str> {
        self.variable(name).ok_or_else(|| Error::Format(format!("variable {name} is not set")))
    }

    pub fn set_var(&mut self, name: &str, value: &str) {
        self.vars.insert(name.into(), value.into());
        self.new_vars.push((name.into(), value.into()));
    }

    /// Stores variables at once, whatever the step's answer turns out to be. For a step that
    /// waits for something outside and must find them when it is woken.
    pub fn save_vars(&mut self, values: &BTreeMap<String, String>) -> Result<()> {
        self.store().write(|tx| {
            for (name, value) in values {
                tx.execute("INSERT OR REPLACE INTO vars (op, name, value) VALUES (?1, ?2, ?3)", (&self.op, name, value))?;
            }
            Ok(())
        })?;
        self.vars.extend(values.clone());
        Ok(())
    }

    /// Holds the local head until the step answers. Ask late: after the slow work is done.
    pub async fn lock_head(&mut self) -> Result<()> {
        if self.batch || self.guard.is_some() {
            return Ok(());
        }
        self.guard = Some(self.env.head_lock.clone().lock_owned().await);
        self.base = self.store().read(|db| self.head().local(db))?;
        self.root = self.base.clone();
        Ok(())
    }

    pub fn release_head(&mut self) {
        self.guard = None;
    }

    /// The local head the step started from.
    pub fn base_root(&self) -> Option<&str> {
        self.base.as_deref()
    }

    /// Makes `requests` to the local head, which is held for this step until it answers.
    pub async fn draft(&mut self, requests: Vec<Value>) -> Result<DraftResult> {
        self.lock_head().await?;
        if self.batch {
            let results = vec![Value::Null; requests.len()];
            self.batch_requests.extend(requests);
            return Ok(DraftResult { root: self.root.clone(), results, ..Default::default() });
        }
        let result = self.env.drafter.draft_apply(self.root.as_deref(), &self.op, &requests, &self.head().root, false).await?;
        self.root = result.root.clone();
        self.drafts.push(result.clone());
        Ok(result)
    }

    /// The entry at `path` in the local head as this step has it, or `None`.
    pub async fn lookup(&mut self, path: &[String]) -> Result<Option<Value>> {
        self.lock_head().await?;
        match self.root.clone() {
            None => Ok(None),
            Some(root) => self.env.drafter.lookup(&root, path).await,
        }
    }

    /// An engine primitive by name.
    pub async fn engine_call(&self, method: &str, args: Value) -> Result<Value> {
        self.env.drafter.call(method, args).await
    }

    /// Sends the local blobs `hashes`, telling `on_sent` the hashes of each as the server takes it.
    /// [Error::Cancelled] as soon as the app starts going to the background: an upload can outlast
    /// the time iOS gives, and the operations' file locks can only be let go once it has stopped.
    pub async fn send_blobs(&self, hashes: Vec<String>, on_sent: std::sync::Arc<dyn Fn(&[String]) + Send + Sync>) -> Result<Value> {
        tokio::select! {
            answer = self.env.drafter.send_blobs(hashes, on_sent) => answer,
            _ = self.env.suspension() => Err(Error::Cancelled),
        }
    }

    pub fn set_status(&mut self, item: &str, path: &[String], state: &str, error: Option<&str>) {
        self.statuses.push(StatusSet { item: item.into(), path: path.to_vec(), state: state.into(), error: error.map(String::from) });
    }

    pub fn clear_status(&mut self, item: &str) {
        self.cleared.push(item.into());
    }

    pub fn progress(&self, done: i64, total: i64) {
        self.env.progress(&self.op, done, total);
    }

    pub fn condition(&self, condition: &Condition) -> bool {
        self.env.condition(condition)
    }

    /// The operations are closing, or the app is going to the background: a long step stops
    /// between items with [Error::Cancelled] and runs again later.
    pub fn cancelled(&self) -> bool {
        self.env.cancelled() || self.env.suspending()
    }

    pub fn staging_dir(&self) -> Result<&std::path::Path> {
        self.env.config.staging_dir.as_deref().ok_or_else(|| Error::Format("no staging directory is set up".into()))
    }

    pub fn preview_dir(&self) -> Result<&std::path::Path> {
        self.env.config.preview_dir.as_deref().ok_or_else(|| Error::Format("no preview directory is set up".into()))
    }

    pub fn device_id(&self) -> &str {
        &self.env.config.device_id
    }

    /// Deletes `path` once the step's answer is stored.
    pub fn remove_after_commit(&mut self, path: impl Into<PathBuf>) {
        self.after_commit.push(path.into());
    }

    /// The operation and everything beneath it.
    pub fn tree(&self) -> Result<Vec<String>> {
        self.store().read(|db| db::op_tree(db, &self.op))
    }

    /// The operation `op` and the descendants that go in its commit.
    pub fn pushable_tree_of(&self, op: &str) -> Result<Vec<String>> {
        self.env.pushable_tree(op)
    }

    pub fn children_settled(&self) -> Result<bool> {
        self.env.children_settled(&self.op)
    }

    /// Whether another of this runner's commits waits on the driver.
    pub fn other_commit_in_flight(&self) -> Result<bool> {
        Ok(self.env.waiting_on_except(&Condition::Driver, Some(&self.op))? > 0)
    }

    /// Where this operation's children stand, for waiting on [Condition::ChildrenChanged].
    pub fn children_seen(&self) -> Result<String> {
        self.store().read(|db| db::children_seen(db, &self.op))
    }

    /// Whether the commit of this step may start now. Only one commit starts at a time and the
    /// others queue in order (`DriverTurn`).
    pub fn takes_turn(&self) -> Result<bool> {
        self.env.takes_turn(&self.op, self.index)
    }
}
