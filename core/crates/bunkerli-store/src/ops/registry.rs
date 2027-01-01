use std::future::Future;
use std::pin::Pin;

use rusqlite::Connection;
use serde_json::Value;

use crate::edits::{DraftResult, PendingDraft};
use crate::local_head::LocalHead;
use crate::ops::context::StepContext;
use crate::ops::model::{Outcome, StepInfo};
use crate::Result;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What the app registers: how each kind of step is scheduled and run. Steps are plain JSON in
/// the store; this gives them behaviour.
pub trait StepRegistry: Send + Sync + 'static {
    /// How `spec` is scheduled. May read the store (a step that touches where an item's status
    /// says it is). Errors if the spec is unreadable, which fails the step.
    fn describe(&self, spec: &Value, db: &Connection, head: &LocalHead) -> Result<StepInfo>;

    /// Runs one step. Nothing it does to the head, variables or statuses through `ctx` is stored
    /// until it answers `Done`; then all of it is stored in one transaction.
    fn run<'a>(&'a self, spec: &'a Value, ctx: &'a mut StepContext) -> BoxFuture<'a, Result<Outcome>>;

    /// Runs steps that made up a batch together. The default runs them one by one.
    fn run_batch<'a>(&'a self, steps: Vec<(Value, &'a mut StepContext)>) -> BoxFuture<'a, Result<Vec<Outcome>>> {
        Box::pin(async move {
            let mut out = Vec::new();
            for (spec, ctx) in steps {
                out.push(self.run(&spec, ctx).await?);
            }
            Ok(out)
        })
    }
}

/// The engine calls the store needs: making edits to a head, and reading an entry of it.
pub trait Drafter: Send + Sync + 'static {
    /// Applies `requests` to the head `base` as operation `op` and answers what changed.
    /// Nothing is stored by this call; the store records it in the step's transaction.
    fn draft_apply<'a>(
        &'a self,
        base: Option<&'a str>,
        op: &'a str,
        requests: &'a [Value],
        root: &'a str,
        batch: bool,
    ) -> BoxFuture<'a, Result<DraftResult>>;

    fn lookup<'a>(&'a self, root: &'a str, path: &'a [String]) -> BoxFuture<'a, Result<Option<Value>>>;

    /// The entries of the folder node `root`, as JSON (`name`, `hash`, `type`, `size`, `count`,
    /// `id`, `modified`, `created`, `x`).
    fn read_dir<'a>(&'a self, root: &'a str) -> BoxFuture<'a, Result<Vec<Value>>>;

    /// The entries and photo-index records under `under` that differ between the heads `old`
    /// and `now`, as the engine's `item_changes` answers them.
    fn item_changes<'a>(&'a self, old: Option<&'a str>, now: Option<&'a str>, under: &'a [String]) -> BoxFuture<'a, Result<Vec<Value>>>;

    /// Any other engine primitive by name (`push_prepare`, `push_upload`, `rebase`,
    /// `local_blobs_missing`, ...), with its JSON arguments.
    fn call<'a>(&'a self, method: &'a str, args: Value) -> BoxFuture<'a, Result<Value>>;

    /// Removes the local blobs that belong to `ops`.
    fn local_blobs_delete<'a>(&'a self, ops: &'a [String]) -> BoxFuture<'a, Result<()>>;

    /// Sends the local blobs `hashes` (`send_blobs`), telling `on_sent` the hashes of each as the
    /// server takes it. Without a way to follow them one by one, all are told at the end.
    fn send_blobs<'a>(&'a self, hashes: Vec<String>, on_sent: std::sync::Arc<dyn Fn(&[String]) + Send + Sync>) -> BoxFuture<'a, Result<Value>> {
        Box::pin(async move {
            let answer = self.call("send_blobs", serde_json::json!({ "hashes": hashes })).await?;
            on_sent(&hashes);
            Ok(answer)
        })
    }
}

/// Which head of a root a projection follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadKind {
    Local,
    Confirmed,
}

/// What `Projections::prepare` worked out before the transaction that applies it.
pub type Prepared = Option<std::sync::Arc<dyn std::any::Any + Send + Sync>>;

/// The derived tables kept in step with a root's heads. Work that reads the engine is done in
/// `prepare`, outside any transaction; `apply` writes it inside the transaction that moves the
/// head.
pub trait Projections: Send + Sync + 'static {
    fn prepare<'a>(&'a self, root: &'a str, kind: HeadKind, base: Option<&'a str>, new: Option<&'a str>) -> BoxFuture<'a, Result<Prepared>>;

    fn apply(&self, tx: &mut crate::Tx, prepared: &Prepared) -> Result<()>;

    /// The folders of `root` that some projection follows (an empty path is the whole root):
    /// where moving a head reads the tree.
    fn followed(&self, _root: &str) -> Vec<Vec<String>> {
        Vec::new()
    }
}

pub fn pending(base: Option<String>, op: &str, step: i64, result: DraftResult) -> PendingDraft {
    PendingDraft { base, op: op.into(), step, result }
}
