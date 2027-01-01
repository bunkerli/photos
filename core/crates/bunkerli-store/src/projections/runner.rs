use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use rusqlite::{Connection, OptionalExtension};

use super::{Changed, HeadKind, Projection, ProjectionSource, SourceChange};
use crate::change::{Dep, KeyRange};
use crate::hub::Subscription;
use crate::ops::registry::{BoxFuture, Drafter, Prepared, Projections};
use crate::store::{Store, Tx};
use crate::{Error, Result};

struct Work {
    projection: Arc<dyn Projection>,
    changes: Arc<Vec<SourceChange>>,
    from: Option<String>,
    to: Option<String>,
}

/// The changes one head move makes to the projections that follow it, worked out ahead (reading
/// the tree is the engine's, and slow) and applied in the transaction that moves the head.
pub struct PreparedProjections(Vec<Work>);

/// The registered projections and the code that keeps them up to date: each follows a part of a
/// root's local or confirmed head, and is brought from the old head to the new in the same
/// transaction as the move. Each projection records the head it has reached (`position`), so a
/// process that was not running when another moved the head catches up from there instead of
/// building again.
pub struct ProjectionRunner {
    store: Store,
    engine: Arc<dyn Drafter>,
    projections: Mutex<Vec<Arc<dyn Projection>>>,
    catching_up: AtomicBool,
    again: AtomicBool,
}

fn head_column(kind: HeadKind) -> &'static str {
    match kind {
        HeadKind::Local => "local",
        HeadKind::Confirmed => "confirmed",
    }
}

fn current(db: &Connection, source: &ProjectionSource) -> Result<Option<String>> {
    let found: Option<Option<String>> = db
        .query_row(&format!("SELECT {} FROM roots WHERE name = ?1", head_column(source.head)), [&source.root], |r| r.get(0))
        .optional()?;
    Ok(found.flatten())
}

fn stored(db: &Connection, name: &str) -> Result<Option<(i64, Option<String>)>> {
    Ok(db.query_row("SELECT version, position FROM projections WHERE name = ?1", [name], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
}

fn note(tx: &mut Tx, out: Changed) {
    for (table, range) in out.ranges {
        tx.table(&table, range);
    }
}

impl ProjectionRunner {
    pub fn new(store: Store, engine: Arc<dyn Drafter>) -> Arc<ProjectionRunner> {
        Arc::new(ProjectionRunner { store, engine, projections: Mutex::new(Vec::new()), catching_up: AtomicBool::new(false), again: AtomicBool::new(false) })
    }

    pub fn names(&self) -> Vec<String> {
        self.projections.lock().unwrap().iter().map(|p| p.name().to_string()).collect()
    }

    pub fn named(&self, name: &str) -> Option<Arc<dyn Projection>> {
        self.projections.lock().unwrap().iter().find(|p| p.name() == name).cloned()
    }

    async fn changes(&self, source: &ProjectionSource, old: Option<&str>, now: Option<&str>) -> Result<Vec<SourceChange>> {
        let raw = self.engine.item_changes(old, now, &source.under).await?;
        raw.into_iter().map(|v| serde_json::from_value(v).map_err(Error::from)).collect()
    }

    /// [changes](Self::changes), read once for every projection that follows the same folder
    /// between the same heads: reading the tree is the slow part, and most projections share one.
    async fn shared_changes(&self, seen: &mut Vec<(Vec<String>, Option<String>, Arc<Vec<SourceChange>>)>, source: &ProjectionSource, old: Option<&str>, now: Option<&str>) -> Result<Arc<Vec<SourceChange>>> {
        if let Some((.., changes)) = seen.iter().find(|(under, from, _)| *under == source.under && from.as_deref() == old) {
            return Ok(changes.clone());
        }
        let changes = Arc::new(self.changes(source, old, now).await?);
        seen.push((source.under.clone(), old.map(String::from), changes.clone()));
        Ok(changes)
    }

    /// Adds a projection: its tables are made and built from the head as it is now if they are new
    /// or the version changed, and brought up from where they were if the head has moved since.
    /// A head that moves while it is being built (a move that did not know it yet) is caught up
    /// with once it is in the list, which every later move then includes.
    pub async fn register(&self, projection: Arc<dyn Projection>) -> Result<()> {
        let source = projection.source();
        for _ in 0..4 {
            let (head, was) = self.store.read(|db| Ok((current(db, &source)?, stored(db, projection.name())?)))?;
            enum Plan {
                Create,
                CatchUp(Vec<SourceChange>),
                Build(Vec<SourceChange>, bool),
            }
            let plan = match &was {
                Some((version, position)) if *version == projection.version() => {
                    if *position == head {
                        Plan::Create
                    } else {
                        match self.changes(&source, position.as_deref(), head.as_deref()).await {
                            Err(Error::NotFound(missing)) => {
                                log::warn!("projection {} rebuilds: its position's tree is gone ({missing})", projection.name());
                                Plan::Build(self.changes(&source, None, head.as_deref()).await?, false)
                            }
                            changes => Plan::CatchUp(changes?),
                        }
                    }
                }
                other => Plan::Build(self.changes(&source, None, head.as_deref()).await?, other.is_some()),
            };
            let outcome = self.store.write(|tx| {
                if stored(tx, projection.name())? != was {
                    return Ok(false);
                }
                let mut out = Changed::default();
                match &plan {
                    Plan::Create => projection.create(tx)?,
                    Plan::CatchUp(changes) => {
                        projection.create(tx)?;
                        for c in changes {
                            projection.apply(tx, c, &mut out)?;
                        }
                    }
                    Plan::Build(changes, drop_first) => {
                        if *drop_first {
                            projection.drop_tables(tx)?;
                        }
                        projection.create(tx)?;
                        projection.clear(tx)?;
                        for c in changes {
                            projection.apply(tx, c, &mut out)?;
                        }
                    }
                }
                tx.execute(
                    "INSERT OR REPLACE INTO projections (name, version, root, head, position) VALUES (?1, ?2, ?3, ?4, ?5)",
                    rusqlite::params![projection.name(), projection.version(), source.root, head_column(source.head), head],
                )?;
                if !matches!(plan, Plan::Create) {
                    out.all(&format!("p_{}", projection.name()));
                }
                note(tx, out);
                Ok(true)
            })?;
            if outcome {
                {
                    let mut list = self.projections.lock().unwrap();
                    if !list.iter().any(|p| p.name() == projection.name()) {
                        list.push(projection);
                    }
                }
                if self.store.read(|db| current(db, &source))? != head {
                    self.catch_up().await?;
                }
                return Ok(());
            }
        }
        Err(Error::Busy(format!("projection {} kept moving while it was registered", projection.name())))
    }

    /// Brings every registered projection up to its head, from wherever it stopped: for a
    /// process that finds another has moved the head.
    pub async fn catch_up(&self) -> Result<()> {
        let all: Vec<Arc<dyn Projection>> = self.projections.lock().unwrap().clone();
        let mut seen = Vec::new();
        let mut seen_head = None;
        for projection in all {
            let source = projection.source();
            let (head, was) = self.store.read(|db| Ok((current(db, &source)?, stored(db, projection.name())?)))?;
            let Some((_, position)) = was else { continue };
            if position == head {
                continue;
            }
            if seen_head.as_ref() != Some(&(source.root.clone(), source.head, head.clone())) {
                seen.clear();
                seen_head = Some((source.root.clone(), source.head, head.clone()));
            }
            let changes = match self.shared_changes(&mut seen, &source, position.as_deref(), head.as_deref()).await {
                Err(Error::NotFound(missing)) => {
                    log::warn!("projection {} rebuilds: its position's tree is gone ({missing})", projection.name());
                    self.rebuild(projection.name()).await?;
                    continue;
                }
                changes => changes?,
            };
            self.store.write(|tx| {
                if stored(tx, projection.name())?.map(|s| s.1) != Some(position.clone()) {
                    return Ok(());
                }
                let mut out = Changed::default();
                for c in changes.iter() {
                    projection.apply(tx, c, &mut out)?;
                }
                tx.execute("UPDATE projections SET position = ?1 WHERE name = ?2", rusqlite::params![head, projection.name()])?;
                note(tx, out);
                Ok(())
            })?;
        }
        Ok(())
    }

    /// Catches up whenever `root`'s head moves, on `handle`. A process that moves the head brings
    /// its own projections along in the same transaction, so this only does work for the ones a
    /// process registered and another moved the head under (Keep's file projections while the
    /// Finder extension runs the operations, Photos' while Keep does).
    pub fn follow(self: &Arc<Self>, root: &str, handle: tokio::runtime::Handle) -> Subscription {
        let me = Arc::downgrade(self);
        self.store.subscribe(vec![Dep::Head { root: root.into() }], move || {
            if let Some(me) = me.upgrade() {
                me.catch_up_soon(&handle);
            }
        })
    }

    /// [catch_up](Self::catch_up) in the background; calls made while one runs become one more.
    fn catch_up_soon(self: &Arc<Self>, handle: &tokio::runtime::Handle) {
        self.again.store(true, Ordering::Release);
        if self.catching_up.swap(true, Ordering::AcqRel) {
            return;
        }
        let me = self.clone();
        handle.spawn(async move {
            loop {
                while me.again.swap(false, Ordering::AcqRel) {
                    if let Err(e) = me.catch_up().await {
                        log::warn!("catching the projections up failed: {e}");
                    }
                }
                me.catching_up.store(false, Ordering::Release);
                if !me.again.load(Ordering::Acquire) || me.catching_up.swap(true, Ordering::AcqRel) {
                    return;
                }
            }
        });
    }

    /// Throws away one projection's tables' contents and builds them again from the head.
    pub async fn rebuild(&self, name: &str) -> Result<()> {
        let Some(projection) = self.named(name) else { return Ok(()) };
        let source = projection.source();
        let head = self.store.read(|db| current(db, &source))?;
        let changes = self.changes(&source, None, head.as_deref()).await?;
        self.store.write(|tx| {
            projection.clear(tx)?;
            let mut out = Changed::default();
            for c in &changes {
                projection.apply(tx, c, &mut out)?;
            }
            tx.execute("UPDATE projections SET position = ?1 WHERE name = ?2", rusqlite::params![head, name])?;
            tx.table(&format!("p_{name}"), KeyRange::all());
            note(tx, out);
            Ok(())
        })
    }
}

impl Projections for ProjectionRunner {
    /// What the move of `root`'s `kind` head from `base` to `new` does to the projections that
    /// follow it. Nothing is written.
    fn prepare<'a>(&'a self, root: &'a str, kind: HeadKind, base: Option<&'a str>, new: Option<&'a str>) -> BoxFuture<'a, Result<Prepared>> {
        Box::pin(async move {
            let all: Vec<Arc<dyn Projection>> = self.projections.lock().unwrap().clone();
            let mut work = Vec::new();
            let mut seen = Vec::new();
            for projection in all {
                let source = projection.source();
                if source.root != root || source.head != kind {
                    continue;
                }
                let changes = self.shared_changes(&mut seen, &source, base, new).await?;
                work.push(Work { projection, changes, from: base.map(String::from), to: new.map(String::from) });
            }
            Ok(if work.is_empty() { None } else { Some(Arc::new(PreparedProjections(work)) as Arc<dyn std::any::Any + Send + Sync>) })
        })
    }

    /// Applies `prepared` to the tables. Call inside the transaction that moves the head. A
    /// projection another process has already brought past `from` is left as it is.
    fn apply(&self, tx: &mut Tx, prepared: &Prepared) -> Result<()> {
        let Some(prepared) = prepared else { return Ok(()) };
        let Some(PreparedProjections(work)) = prepared.downcast_ref::<PreparedProjections>() else { return Ok(()) };
        for w in work {
            let position = stored(tx, w.projection.name())?.map(|s| s.1);
            if position.as_ref() != Some(&w.from) {
                continue;
            }
            let mut out = Changed::default();
            for c in w.changes.iter() {
                w.projection.apply(tx, c, &mut out)?;
            }
            tx.execute("UPDATE projections SET position = ?1 WHERE name = ?2", rusqlite::params![w.to, w.projection.name()])?;
            note(tx, out);
        }
        Ok(())
    }

    fn followed(&self, root: &str) -> Vec<Vec<String>> {
        let mut under: Vec<Vec<String>> = self.projections.lock().unwrap().iter().map(|p| p.source()).filter(|s| s.root == root).map(|s| s.under).collect();
        under.sort();
        under.dedup();
        under
    }
}
