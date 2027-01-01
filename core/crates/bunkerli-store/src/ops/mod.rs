//! Durable operations and the scheduler that runs their steps. Any process may enqueue and manage
//! operations through a [`Queue`]; the steps are run by the one [`Ops`] runner, which a process
//! can only make while it holds the `ops` lock.

pub mod context;
pub mod db;
pub mod model;
pub mod push;
pub mod registry;
pub mod runner;

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::Value;

pub use context::StepContext;
pub use db::{FailedOperation, Progress, Summary, random_id};
pub use model::*;
pub use registry::{BoxFuture, Drafter, HeadKind, Prepared, Projections, StepRegistry};
pub use push::{COMMIT_NOTE_VAR, PushRequest, RebaseReport, cycle_group, dependencies, finalize_push};
pub use runner::{CommitGuard, CrashPoint, HostSteps, Lane, Limits, Ops, OpsConfig, TestHooks, resolve_placeholders, resolve_vars, substitutions_of};

use crate::local_head::LocalHead;
use crate::store::{Store, Tx};
use crate::{Error, Result};

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Notes that `op` (and its parent) changed, for the summary and progress live queries.
pub(crate) fn note_changed(tx: &mut Tx, op: &str) -> Result<()> {
    tx.summary();
    tx.progress(op);
    let parent: Option<Option<String>> = {
        use rusqlite::OptionalExtension;
        tx.query_row("SELECT parent FROM operations WHERE id = ?1", [op], |r| r.get(0)).optional()?
    };
    if let Some(Some(parent)) = parent {
        tx.progress(&parent);
    }
    Ok(())
}

/// What a read-only queue answers to a new operation.
pub const READ_ONLY: &str = "read-only: this window shows a mirror";

/// The operations of a vault, for any process: enqueue, close, retry, list. Nothing here runs a
/// step; the process that holds the `ops` lock does, and hears of new work through the store's
/// change events.
#[derive(Clone)]
pub struct Queue {
    pub store: Store,
    pub head: LocalHead,
    pub registry: Arc<dyn StepRegistry>,
    clock: Arc<dyn Fn() -> i64 + Send + Sync>,
    read_only: bool,
    scope: Option<String>,
}

impl Queue {
    pub fn new(store: Store, head: LocalHead, registry: Arc<dyn StepRegistry>) -> Queue {
        Queue { store, head, registry, clock: Arc::new(now_ms), read_only: false, scope: None }
    }

    /// A queue for one app's folder (`Photos`, `Files`): what it starts belongs to that folder,
    /// and its runner runs only that folder's operations. Without a scope it runs them all.
    pub fn scoped(mut self, scope: &str) -> Queue {
        self.scope = Some(scope.to_string());
        self
    }

    pub fn scope(&self) -> Option<&str> {
        self.scope.as_deref()
    }

    /// A queue that refuses every new operation (a window that only shows a mirror).
    pub fn read_only(mut self) -> Queue {
        self.read_only = true;
        self
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    pub fn with_clock(mut self, clock: impl Fn() -> i64 + Send + Sync + 'static) -> Queue {
        self.clock = Arc::new(clock);
        self
    }

    pub fn now(&self) -> i64 {
        (self.clock)()
    }

    /// Writes the operation and its steps. Returns its id. Appears in the summary at once.
    pub fn start(&self, operation: &NewOperation, parent: Option<&str>) -> Result<String> {
        if self.read_only {
            return Err(Error::Io(READ_ONLY.into()));
        }
        let id = random_id();
        let now = self.now();
        self.store.write(|tx| {
            db::insert_operation(tx, &*self.registry, &self.head, &id, operation, parent, self.scope.as_deref(), now)?;
            note_changed(tx, &id)
        })?;
        Ok(id)
    }

    /// Says a parent will get no more children, so it can finish once the ones it has do.
    pub fn close(&self, op: &str) -> Result<()> {
        self.store.write(|tx| {
            db::close(tx, op)?;
            note_changed(tx, op)
        })
    }

    /// Puts an operation's failed steps (and those of its failed children) back to work.
    pub fn retry(&self, op: &str) -> Result<()> {
        self.store.write(|tx| {
            db::retry(tx, &*self.registry, &self.head, op)?;
            note_changed(tx, op)
        })
    }

    /// Points the files of a failed `add_file` at new local copies and puts it back to work.
    /// `sources` maps a file's path (joined with `/`) to the replacement copy.
    pub fn repair_upload_sources(&self, op: &str, sources: &std::collections::HashMap<String, String>) -> Result<()> {
        self.store.write(|tx| {
            use rusqlite::OptionalExtension;
            let row: Option<(String, String, String, Option<String>)> = tx
                .query_row("SELECT kind, state, spec, parent FROM operations WHERE id = ?1", [op], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .optional()?;
            let Some((kind, state, spec, parent)) = row else { return Err(Error::Format("only failed file uploads can be repaired".into())) };
            if kind != "add_file" || state != "failed" {
                return Err(Error::Format("only failed file uploads can be repaired".into()));
            }
            if let Some(parent) = parent {
                let parent_state: String = tx.query_row("SELECT state FROM operations WHERE id = ?1", [&parent], |r| r.get(0))?;
                if parent_state != "pushed" {
                    return Err(Error::Format("wait for the original upload batch to finish before repairing its files".into()));
                }
            }
            let mut spec: Value = serde_json::from_str(&spec)?;
            let mut replacements: std::collections::HashMap<String, String> = Default::default();
            if let Some(files) = spec["files"].as_array_mut() {
                for file in files {
                    let mut path: Vec<String> = file["parent_path"].as_array().map(|a| a.iter().filter_map(|p| p.as_str().map(String::from)).collect()).unwrap_or_default();
                    path.push(file["name"].as_str().unwrap_or("").to_string());
                    if let Some(replacement) = sources.get(&path.join("/")) {
                        if let Some(old) = file["source"].as_str() {
                            replacements.insert(old.to_string(), replacement.clone());
                        }
                        file["source"] = Value::String(replacement.clone());
                    }
                }
            }
            if replacements.is_empty() {
                return Err(Error::Format("no upload sources matched".into()));
            }
            tx.execute("UPDATE operations SET spec = ?1 WHERE id = ?2", rusqlite::params![serde_json::to_string(&spec)?, op])?;
            let steps: Vec<(i64, String)> = {
                let mut stmt = tx.prepare("SELECT idx, spec FROM steps WHERE op = ?1 AND state != 'done'")?;
                stmt.query_map([op], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?
            };
            for (idx, step_spec) in steps {
                let mut step: Value = serde_json::from_str(&step_spec)?;
                if step["type"] == "stage_file" {
                    if let Some(new) = step["source"].as_str().and_then(|old| replacements.get(old)).cloned() {
                        step["source"] = Value::String(new);
                        tx.execute("UPDATE steps SET spec = ?1 WHERE op = ?2 AND idx = ?3", rusqlite::params![serde_json::to_string(&step)?, op, idx])?;
                    }
                }
            }
            db::retry(tx, &*self.registry, &self.head, op)?;
            note_changed(tx, op)
        })
    }

    /// Tries again every operation whose commit failed: unlike a file that is gone, a commit can
    /// work the next time. Returns how many were tried.
    pub fn retry_failed_pushes(&self) -> Result<usize> {
        let failed: Vec<String> = self.store.read(|db| {
            let mut stmt = db.prepare(
                "SELECT DISTINCT s.op FROM steps s JOIN operations o ON o.id = s.op
                 WHERE o.state = 'failed' AND s.state = 'failed' AND s.kind = 'push'",
            )?;
            Ok(stmt.query_map([], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?)
        })?;
        for op in &failed {
            self.retry(op)?;
        }
        Ok(failed.len())
    }

    pub fn info(&self, op: &str) -> Result<OpInfo> {
        self.store.read(|db| db::info(db, op))
    }

    pub fn infos(&self, ids: &[String]) -> Result<Vec<OpInfo>> {
        self.store.read(|db| db::infos_of(db, ids))
    }

    pub fn list(&self) -> Result<Vec<OpInfo>> {
        self.store.read(db::list)
    }

    pub fn find_batch(&self, batch_id: &str) -> Result<Option<OpInfo>> {
        self.store.read(|db| db::find_batch(db, batch_id))
    }

    pub fn last_batch(&self, batch_id: &str) -> Result<Option<OpInfo>> {
        self.store.read(|db| db::last_batch(db, batch_id))
    }

    pub fn open_batches(&self, owner: Option<&str>) -> Result<Vec<String>> {
        self.store.read(|db| db::open_batches(db, owner))
    }

    pub fn batch_file_status(&self, parent: &str) -> Result<BTreeMap<String, i64>> {
        self.store.read(|db| db::batch_file_status(db, parent))
    }

    pub fn batch_finished_files(&self, parent: &str) -> Result<Vec<String>> {
        self.store.read(|db| db::batch_finished_files(db, parent))
    }

    pub fn vars(&self, op: &str) -> Result<BTreeMap<String, String>> {
        self.store.read(|db| db::vars_of(db, op))
    }

    pub fn diagnostics(&self) -> Result<BTreeMap<String, Vec<Value>>> {
        self.store.read(db::diagnostics)
    }

    pub fn sending_count(&self) -> Result<i64> {
        self.store.read(db::sending_count)
    }

    /// The summary the screens show.
    pub fn summary(&self) -> Result<Summary> {
        let now = self.now();
        self.store.read(|db| db::summary_in(db, now, self.scope.as_deref()))
    }
}

