use std::path::PathBuf;
use std::sync::Arc;

use bunkerli_core::primitives::{self, Ctx};
use bunkerli_core::store::Store as CoreStore;
use bunkerli_core::vault::{Engine, Op, Vault};
use bunkerli_store::ops::{BoxFuture, Drafter};
use bunkerli_store::{DraftResult, Error, Result};
use serde_json::{Value, json};

/// The engine's primitives, as the store calls them. They read and write the node store
/// (`core.sqlite3`) and the local blob directory; they never touch the host's own tables.
pub struct CoreDrafter {
    vault: Arc<Vault>,
    store: Arc<CoreStore>,
    blob_dir: Option<PathBuf>,
}

impl CoreDrafter {
    pub fn new(vault: Arc<Vault>, store: Arc<CoreStore>, blob_dir: Option<PathBuf>) -> CoreDrafter {
        CoreDrafter { vault, store, blob_dir }
    }

    fn call<T: Send + 'static>(&self, work: impl FnOnce(&Ctx) -> bunkerli_core::Result<T> + Send + 'static) -> BoxFuture<'static, Result<T>> {
        let vault = self.vault.clone();
        let store = self.store.clone();
        let blob_dir = self.blob_dir.clone();
        // The engine blocks on its own runtime inside, which tokio refuses on any of its own
        // threads (the blocking pool's included), so each call runs on a plain OS thread.
        Box::pin(async move {
            let (tx, rx) = tokio::sync::oneshot::channel();
            std::thread::Builder::new()
                .name("engine-call".into())
                .spawn(move || {
                    let engine = Engine::new(vault);
                    let result = work(&Ctx { engine: &engine, store: &store, blob_dir: blob_dir.as_deref() });
                    let _ = tx.send(result);
                })
                .map_err(|e| Error::Io(format!("could not start a thread: {e}")))?;
            rx.await.map_err(|_| Error::Io("the engine call ended without an answer".into()))?
        })
    }
}

impl Drafter for CoreDrafter {
    fn draft_apply<'a>(
        &'a self,
        base: Option<&'a str>,
        op: &'a str,
        requests: &'a [Value],
        root: &'a str,
        batch: bool,
    ) -> BoxFuture<'a, Result<DraftResult>> {
        let args = json!({ "root": root, "base": base, "op": op, "requests": requests, "batch": batch });
        let call = self.call(move |ctx| primitives::draft_apply(ctx, &args));
        Box::pin(async move {
            let answer = call.await?;
            Ok(serde_json::from_value(answer)?)
        })
    }

    fn lookup<'a>(&'a self, root: &'a str, path: &'a [String]) -> BoxFuture<'a, Result<Option<Value>>> {
        let (root, path) = (root.to_string(), path.to_vec());
        let call = self.call(move |ctx| {
            let entry = ctx.engine.lookup_path(&root, &path)?;
            Ok(entry.map(|e| serde_json::to_value(e).unwrap_or(Value::Null)))
        });
        Box::pin(async move { call.await })
    }

    fn read_dir<'a>(&'a self, root: &'a str) -> BoxFuture<'a, Result<Vec<Value>>> {
        let root = root.to_string();
        let call = self.call(move |ctx| {
            let entries = ctx.engine.read_dir(&root)?;
            entries.iter().map(|e| serde_json::to_value(e).map_err(bunkerli_core::Error::from)).collect::<bunkerli_core::Result<Vec<_>>>()
        });
        Box::pin(async move { call.await })
    }

    fn call<'a>(&'a self, method: &'a str, args: Value) -> BoxFuture<'a, Result<Value>> {
        let method = method.to_string();
        let call = self.call(move |ctx| match method.as_str() {
            "push_prepare" => primitives::push_prepare(ctx, &args),
            "apply_edits" => primitives::apply_edits(ctx, &args),
            "push_upload" => primitives::push_upload(ctx, &args),
            "rebase" => primitives::rebase(ctx, &args),
            "prefetch_steps" => primitives::prefetch_steps(ctx, &args),
            "local_blobs_missing" => primitives::local_blobs_missing(ctx, &args),
            "local_gc" => primitives::local_gc(ctx, &args),
            "encrypt_file_local" => primitives::encrypt_file_local(ctx, &args),
            "local_blobs_pending" => primitives::local_blobs_pending(ctx, &args),
            "local_blobs_adopt" => primitives::local_blobs_adopt(ctx, &args),
            "send_blobs" => primitives::send_blobs(ctx, &args),
            other => Err(bunkerli_core::Error::Format(format!("no engine call {other}"))),
        });
        Box::pin(async move { call.await })
    }

    /// Dropping the future abandons the requests in flight, so a step stopped for a suspension
    /// leaves no upload running behind it.
    fn send_blobs<'a>(&'a self, hashes: Vec<String>, on_sent: Arc<dyn Fn(&[String]) + Send + Sync>) -> BoxFuture<'a, Result<Value>> {
        let op = Arc::new(Op::default());
        let cancel = CancelOnDrop(op.clone());
        let call = self.call(move |ctx| primitives::send_blobs_reporting(ctx, &hashes, &*on_sent, &op));
        Box::pin(async move {
            let _cancel = cancel;
            call.await
        })
    }

    fn item_changes<'a>(&'a self, old: Option<&'a str>, now: Option<&'a str>, under: &'a [String]) -> BoxFuture<'a, Result<Vec<Value>>> {
        let args = json!({ "old": old, "new": now, "under": under });
        let call = self.call(move |ctx| primitives::item_changes(ctx, &args));
        Box::pin(async move {
            let mut answer = call.await?;
            Ok(match answer["changes"].take() {
                Value::Array(changes) => changes,
                _ => Vec::new(),
            })
        })
    }

    fn local_blobs_delete<'a>(&'a self, ops: &'a [String]) -> BoxFuture<'a, Result<()>> {
        let args = json!({ "ops": ops, "hashes": [] });
        let call = self.call(move |ctx| primitives::local_blobs_delete(ctx, &args));
        Box::pin(async move {
            call.await?;
            Ok(())
        })
    }
}

struct CancelOnDrop(Arc<Op>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.cancel();
    }
}
