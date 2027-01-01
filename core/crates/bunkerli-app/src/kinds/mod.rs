//! The operation and step kinds every store knows, ported one for one from the Flutter app's
//! `store/ops` (`kinds.dart`, `steps/builtin.dart`, `steps/specs.dart`, `push.dart`).

pub mod operations;
pub mod specs;
pub mod steps;

use std::sync::Arc;

use bunkerli_store::ops::*;
use bunkerli_store::{Error, LocalHead, Result};
use rusqlite::Connection;
use serde_json::Value;

pub use operations::*;
pub use specs::*;
pub use steps::Step;

use crate::lost_found::DeletedItem;
use crate::purge::Purger;

/// Gives every step its scheduling and behaviour.
#[derive(Default)]
pub struct AppSteps {
    /// None in a store without a server session: a permanent deletion fails there.
    pub purger: Option<Arc<Purger>>,
}

impl AppSteps {
    /// Runs a permanent deletion on a thread of its own (the engine blocks on its own runtime).
    /// Items stay hidden from Lost & found while it waits for the network, and come back if it fails.
    async fn purge(&self, items: &[Value]) -> Result<Outcome> {
        let items: Vec<DeletedItem> = items.iter().map(|i| serde_json::from_value(i.clone())).collect::<std::result::Result<_, _>>()?;
        let keys: Vec<String> = items.iter().map(DeletedItem::key).collect();
        let Some(purger) = self.purger.clone() else { return Ok(Outcome::Fail("permanent deletion needs a signed-in vault".into())) };
        let purged = purger.purged.clone();
        let (tx, rx) = tokio::sync::oneshot::channel();
        std::thread::Builder::new()
            .name("purge".into())
            .spawn(move || {
                let _ = tx.send(purger.purge(&items));
            })
            .map_err(|e| Error::Io(format!("could not start a thread: {e}")))?;
        let result = rx.await.map_err(|_| Error::Io("the permanent deletion ended without an answer".into()))?;
        match result {
            Ok(_) => {
                purged.clear_pending(&keys);
                Ok(Outcome::Done)
            }
            Err(bunkerli_crypto::Error::Network(m)) => Err(Error::Network(m)),
            Err(e) => {
                purged.clear_pending(&keys);
                Ok(Outcome::Fail(e.to_string()))
            }
        }
    }
}

impl StepRegistry for AppSteps {
    fn describe(&self, spec: &Value, db: &Connection, head: &LocalHead) -> Result<StepInfo> {
        let step: Step = serde_json::from_value(spec.clone()).map_err(|e| Error::Format(format!("no step called {}: {e}", spec["type"])))?;
        let deps: Option<Vec<i64>> = spec.get("deps").and_then(|d| serde_json::from_value(d.clone()).ok());
        step.info(deps, db, head)
    }

    fn run<'a>(&'a self, spec: &'a Value, ctx: &'a mut StepContext) -> BoxFuture<'a, Result<Outcome>> {
        Box::pin(async move {
            let step: Step = serde_json::from_value(spec.clone()).map_err(|e| Error::Format(format!("unreadable step: {e}")))?;
            if let Step::Purge { items } = &step {
                return self.purge(items).await;
            }
            steps::run(&step, ctx).await
        })
    }
}
