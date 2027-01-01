//! Operations and steps as rows: starting, finishing, retrying and listing. Everything here is a
//! transaction on the store; running steps is `runner`'s.

use std::collections::BTreeMap;

use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use serde_json::{Value, json};

use crate::local_head::LocalHead;
use crate::ops::model::{NewOperation, OpInfo, StepInfo};
use crate::ops::registry::StepRegistry;
use crate::store::Tx;
use crate::{Error, Result};

pub fn random_id() -> String {
    let mut bytes = [0u8; 16];
    bunkerli_crypto::rng::fill(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn marks(n: usize) -> String {
    vec!["?"; n].join(",")
}

fn not_found(what: &str) -> Error {
    Error::NotFound(what.into())
}

/// A failed operation the user is told about: their own, or a direct child of one (a file of an
/// upload batch), which holds back the changes that depend on it until it is retried or
/// discarded.
pub(crate) const FAILED_SHOWN: &str =
    "state = 'failed' AND (user_level = 1 OR parent IN (SELECT id FROM operations WHERE user_level = 1))";

/// Writes the operation and its steps. Returns nothing; the caller notes the change.
pub fn insert_operation(
    tx: &mut Tx,
    registry: &dyn StepRegistry,
    head: &LocalHead,
    id: &str,
    op: &NewOperation,
    parent: Option<&str>,
    scope: Option<&str>,
    now: i64,
) -> Result<()> {
    let steps: Vec<&Value> = op.steps.iter().filter(|s| parent.is_none() || s["type"] != "push").collect();
    if let Some(parent) = parent {
        let row: Option<(String, i64)> = tx
            .query_row("SELECT state, closed FROM operations WHERE id = ?1", [parent], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let Some((state, closed)) = row else { return Err(not_found(&format!("operation {parent}"))) };
        if state != "open" || closed == 1 {
            return Err(Error::Format(format!("operation {parent} is not taking children")));
        }
    }
    let mut spec = op.spec.clone();
    if let Value::Object(map) = &mut spec {
        map.entry("type").or_insert(json!("generic"));
    }
    tx.execute(
        "INSERT INTO operations (id, kind, spec, parent, user_level, priority, state, closed, created_at, scope)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'open', ?7, ?8,
                 CASE WHEN ?4 IS NULL THEN ?9 ELSE (SELECT scope FROM operations WHERE id = ?4) END)",
        params![
            id,
            op.kind,
            serde_json::to_string(&spec)?,
            parent,
            (op.user_level && parent.is_none()) as i64,
            op.priority.rank(),
            (!op.open_for_children) as i64,
            now,
            scope,
        ],
    )?;
    for (i, step) in steps.iter().enumerate() {
        let info = registry.describe(step, tx, head)?;
        let deps = info.dependencies.clone();
        let remaining = deps.clone().unwrap_or_else(|| if i == 0 { vec![] } else { vec![i as i64 - 1] });
        let unique: std::collections::BTreeSet<_> = remaining.iter().collect();
        tx.execute(
            "INSERT INTO steps (op, idx, spec, state, attempts, ordered, deps, remaining) VALUES (?1, ?2, ?3, 'pending', 0, ?4, ?5, ?6)",
            params![
                id,
                i as i64,
                serde_json::to_string(step)?,
                info.ordered as i64,
                deps.as_ref().map(serde_json::to_string).transpose()?,
                unique.len() as i64,
            ],
        )?;
        scheduler_metadata(tx, id, i as i64, &info)?;
    }
    for (name, value) in &op.vars {
        tx.execute("INSERT INTO vars (op, name, value) VALUES (?1, ?2, ?3)", params![id, name, value])?;
    }
    try_finish(tx, id)
}

/// The scheduler's columns of a step and its dependency and touch rows.
pub(crate) fn scheduler_metadata(tx: &Tx, op: &str, idx: i64, info: &StepInfo) -> Result<()> {
    let rowid: i64 = tx.query_row("SELECT rowid FROM operations WHERE id = ?1", [op], |r| r.get(0))?;
    tx.execute(
        "UPDATE steps SET kind = ?1, lane = ?2, op_rowid = ?3, priority = (SELECT priority FROM operations WHERE id = ?4),
                after_children = ?5, has_touches = ?6 WHERE op = ?4 AND idx = ?7",
        params![info.kind, info.lane(), rowid, op, info.after_children as i64, (!info.touches.is_empty()) as i64, idx],
    )?;
    let dependencies = info.dependencies.clone().unwrap_or_else(|| if idx == 0 { vec![] } else { vec![idx - 1] });
    for dependency in dependencies.iter().collect::<std::collections::BTreeSet<_>>() {
        if *dependency < 0 || *dependency >= idx {
            return Err(Error::Format(format!("invalid dependency {dependency} for step {idx}")));
        }
        tx.execute("INSERT INTO step_deps VALUES (?1, ?2, ?3)", params![op, idx, dependency])?;
    }
    let done: String = tx.query_row("SELECT state FROM steps WHERE op = ?1 AND idx = ?2", params![op, idx], |r| r.get(0))?;
    if done == "done" {
        return Ok(());
    }
    let mut keys: BTreeMap<String, bool> = BTreeMap::new();
    for path in &info.touches {
        for n in 0..=path.len() {
            let key = serde_json::to_string(&path[..n])?;
            let exact = keys.entry(key).or_insert(false);
            *exact = *exact || n == path.len();
        }
    }
    for (key, exact) in keys {
        tx.execute("INSERT INTO step_touches VALUES (?1, ?2, ?3, ?4, ?5)", params![op, idx, key, exact as i64, rowid])?;
    }
    Ok(())
}

/// Marks `op` finished if its steps are done, it is closed and its children are finished, and
/// then does the same for its parent.
pub fn try_finish(tx: &Tx, op: &str) -> Result<()> {
    let mut op = op.to_string();
    loop {
        let row: Option<(String, i64, Option<String>)> = tx
            .query_row("SELECT state, closed, parent FROM operations WHERE id = ?1", [&op], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?;
        let Some((state, closed, parent)) = row else { return Ok(()) };
        if state != "open" || closed != 1 {
            return Ok(());
        }
        let unfinished: i64 = tx.query_row("SELECT count(*) FROM steps WHERE op = ?1 AND state != 'done'", [&op], |r| r.get(0))?;
        let children: i64 = tx.query_row(
            "SELECT count(*) FROM operations WHERE parent = ?1 AND state NOT IN ('finished', 'pushed', 'discarded', 'failed')",
            [&op],
            |r| r.get(0),
        )?;
        if unfinished > 0 || children > 0 {
            return Ok(());
        }
        let seq: i64 = tx.query_row("SELECT COALESCE(MAX(finished_seq), 0) + 1 FROM operations", [], |r| r.get(0))?;
        let last: Option<String> =
            tx.query_row("SELECT spec FROM steps WHERE op = ?1 ORDER BY idx DESC LIMIT 1", [&op], |r| r.get(0)).optional()?;
        let pushes = last
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .is_some_and(|v| v["type"] == "push");
        tx.execute(
            "UPDATE operations SET state = ?1, finished_seq = ?2 WHERE id = ?3",
            params![if pushes { "pushed" } else { "finished" }, seq, op],
        )?;
        if pushes {
            tx.execute("UPDATE operations SET state = 'pushed' WHERE parent = ?1 AND state = 'finished'", [&op])?;
        }
        match parent {
            Some(p) => op = p,
            None => return Ok(()),
        }
    }
}

/// Says a parent will get no more children, so it can finish once the ones it has do.
pub fn close(tx: &Tx, op: &str) -> Result<()> {
    tx.execute("UPDATE operations SET closed = 1 WHERE id = ?1", [op])?;
    try_finish(tx, op)
}

/// Puts an operation's failed steps (and those of its failed children) back to work.
pub fn retry(tx: &Tx, registry: &dyn StepRegistry, head: &LocalHead, op: &str) -> Result<()> {
    let mut todo = vec![op.to_string()];
    while let Some(id) = todo.pop() {
        tx.execute(
            "UPDATE steps SET state = 'pending', attempts = 0, error = NULL, not_before = NULL, wait = NULL WHERE op = ?1 AND state = 'failed'",
            [&id],
        )?;
        tx.execute("UPDATE operations SET state = 'open', error = NULL WHERE id = ?1 AND state = 'failed'", [&id])?;
        tx.execute("UPDATE item_status SET state = 'waiting', error = NULL WHERE op = ?1 AND state = 'failed'", [&id])?;
        let mut stmt = tx.prepare("SELECT id FROM operations WHERE parent = ?1 AND state = 'failed'")?;
        let children: Vec<String> = stmt.query_map([&id], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
        todo.extend(children);
        let parent: Option<String> = tx.query_row("SELECT parent FROM operations WHERE id = ?1", [&id], |r| r.get(0)).optional()?.flatten();
        let Some(parent) = parent else { continue };
        let state: String = tx.query_row("SELECT state FROM operations WHERE id = ?1", [&parent], |r| r.get(0))?;
        if state != "pushed" {
            continue;
        }
        let next: i64 = tx.query_row("SELECT COALESCE(MAX(idx), -1) + 1 FROM steps WHERE op = ?1", [&parent], |r| r.get(0))?;
        tx.execute("UPDATE operations SET state = 'open', finished_seq = NULL WHERE id = ?1", [&parent])?;
        for (offset, kind) in [(0, "upload_blobs"), (1, "push")] {
            let idx = next + offset;
            let spec = json!({"type": kind});
            tx.execute(
                "INSERT INTO steps (op, idx, spec, state, attempts, ordered) VALUES (?1, ?2, ?3, 'pending', 0, 0)",
                params![parent, idx, serde_json::to_string(&spec)?],
            )?;
            let info = registry.describe(&spec, tx, head)?;
            scheduler_metadata(tx, &parent, idx, &info)?;
            tx.execute(
                "UPDATE steps SET remaining = (SELECT COUNT(*) FROM steps p WHERE p.op = ?1 AND p.idx = ?2 AND p.state != 'done') WHERE op = ?1 AND idx = ?3",
                params![parent, idx - 1, idx],
            )?;
        }
    }
    Ok(())
}

/// The ids of `op` and everything beneath it.
pub fn op_tree(db: &Connection, op: &str) -> Result<Vec<String>> {
    let mut stmt = db.prepare_cached(
        "WITH RECURSIVE tree(id, depth) AS (
           SELECT ?1, 0
           UNION ALL
           SELECT o.id, t.depth + 1 FROM operations o JOIN tree t ON o.parent = t.id
         )
         SELECT id FROM tree ORDER BY depth",
    )?;
    Ok(stmt.query_map([op], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?)
}

/// Where `op`'s children stand: whether it is closed, how many have ended and how many of their
/// steps are done. Any change among them changes it. `+s.state` keeps SQLite on the parent index:
/// on `steps_by_state` it read every finished step in the store (128k rows, 72 ms) per call.
pub fn children_seen(db: &Connection, op: &str) -> Result<String> {
    let (closed, ended, done): (i64, i64, i64) = db.query_row(
        "SELECT (SELECT closed FROM operations WHERE id = ?1),
                (SELECT count(*) FROM operations WHERE parent = ?1 AND state != 'open'),
                (SELECT count(*) FROM operations o JOIN steps s ON s.op = o.id WHERE o.parent = ?1 AND +s.state = 'done')",
        [op],
        |r| Ok((r.get::<_, Option<i64>>(0)?.unwrap_or(1), r.get(1)?, r.get(2)?)),
    )?;
    Ok(format!("{closed}/{ended}/{done}"))
}

/// Whether every one of `ops` has a step waiting on an operation's push, or has ended.
pub fn group_at_push(db: &Connection, ops: &[String]) -> Result<bool> {
    let mut stmt = db.prepare_cached(
        "SELECT o.state = 'open' AND NOT EXISTS (
           SELECT 1 FROM steps s WHERE s.op = o.id AND s.state = 'waiting' AND s.wait LIKE '%operation_pushed%')
         FROM operations o WHERE o.id = ?1",
    )?;
    for op in ops {
        let behind: Option<bool> = stmt.query_row([op], |r| r.get(0)).optional()?;
        if behind == Some(true) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The upload batch that sends the blobs `op` makes: the nearest of it and its parents that is
/// an `upload_batch`.
pub fn upload_batch_of(db: &Connection, op: &str) -> Result<Option<String>> {
    let mut stmt = db.prepare_cached(
        "WITH RECURSIVE up(id, depth) AS (
           SELECT ?1, 0
           UNION ALL
           SELECT o.parent, u.depth + 1 FROM operations o JOIN up u ON o.id = u.id WHERE o.parent IS NOT NULL
         )
         SELECT u.id FROM up u JOIN operations o ON o.id = u.id WHERE o.kind = 'upload_batch' ORDER BY u.depth LIMIT 1",
    )?;
    Ok(stmt.query_row([op], |r| r.get(0)).optional()?)
}

pub fn vars_of(db: &Connection, op: &str) -> Result<BTreeMap<String, String>> {
    let mut stmt = db.prepare_cached("SELECT name, value FROM vars WHERE op = ?1")?;
    Ok(stmt.query_map([op], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?)
}

fn infos(db: &Connection, clause: &str, args: Vec<String>) -> Result<Vec<OpInfo>> {
    let mut stmt = db.prepare(&format!(
        "SELECT o.id, o.kind, o.state, o.parent, o.user_level, o.closed, o.error,
                (SELECT count(*) FROM steps s WHERE s.op = o.id AND s.state = 'done') AS done,
                (SELECT count(*) FROM steps s WHERE s.op = o.id) AS total
         FROM operations o WHERE {clause} ORDER BY o.created_at, o.rowid"
    ))?;
    let rows = stmt.query_map(params_from_iter(args), |r| {
        Ok(OpInfo {
            id: r.get(0)?,
            kind: r.get(1)?,
            state: r.get(2)?,
            parent: r.get(3)?,
            user_level: r.get::<_, i64>(4)? == 1,
            closed: r.get::<_, i64>(5)? == 1,
            error: r.get(6)?,
            steps_done: r.get(7)?,
            steps_total: r.get(8)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

pub fn info(db: &Connection, op: &str) -> Result<OpInfo> {
    infos(db, "o.id = ?", vec![op.into()])?.into_iter().next().ok_or_else(|| not_found(&format!("operation {op}")))
}

pub fn infos_of(db: &Connection, ids: &[String]) -> Result<Vec<OpInfo>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    infos(db, &format!("o.id IN ({})", marks(ids.len())), ids.to_vec())
}

pub fn list(db: &Connection) -> Result<Vec<OpInfo>> {
    infos(db, "1 = 1", vec![])
}

/// The open upload batch made with `batch_id`, if there is one.
pub fn find_batch(db: &Connection, batch_id: &str) -> Result<Option<OpInfo>> {
    Ok(infos(
        db,
        "o.kind = 'upload_batch' AND o.state = 'open' AND json_extract(o.spec, '$.batch_id') = ?",
        vec![batch_id.into()],
    )?
    .into_iter()
    .next())
}

/// The newest upload batch made with `batch_id`, whatever became of it.
pub fn last_batch(db: &Connection, batch_id: &str) -> Result<Option<OpInfo>> {
    Ok(infos(db, "o.kind = 'upload_batch' AND json_extract(o.spec, '$.batch_id') = ?", vec![batch_id.into()])?.into_iter().next_back())
}

/// The ids of the upload batches still taking files that `owner` holds, or that nobody holds when
/// `owner` is `None`.
pub fn open_batches(db: &Connection, owner: Option<&str>) -> Result<Vec<String>> {
    let mut stmt = db.prepare(
        "SELECT id FROM operations WHERE kind = 'upload_batch' AND state = 'open' AND closed = 0 AND json_extract(spec, '$.owner') IS ?1",
    )?;
    Ok(stmt.query_map([owner], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?)
}

/// Operations that cannot go on: failed ones, upload batches still taking files, and anything
/// inside either; then every operation whose push waits, directly or through other waiting work,
/// for one of those. `held` is only worked out for what is waited on, walking up from each target
/// to its parents, not for everything inside a held batch (an import's has thousands of files).
const STUCK_AND_BLOCKED: &str = "WITH RECURSIVE waits(op, target) AS (
    SELECT op, json_extract(wait, '$.op') FROM steps
    WHERE state = 'waiting' AND json_extract(wait, '$.c') = 'operation_pushed'
  ),
  up(target, id) AS (
    SELECT target, target FROM waits
    UNION
    SELECT u.target, o.parent FROM up u JOIN operations o ON o.id = u.id WHERE o.parent IS NOT NULL
  ),
  held(id) AS (
    SELECT u.target FROM up u JOIN operations a ON a.id = u.id
    WHERE a.state = 'failed' OR (a.kind = 'upload_batch' AND a.state = 'open' AND a.closed = 0)
  ),
  blocked(id) AS (
    SELECT op FROM waits WHERE target IN (SELECT id FROM held)
    UNION
    SELECT w.op FROM blocked b
    JOIN operations t ON t.id = b.id OR t.parent = b.id
    JOIN waits w ON w.target = t.id
  )";

/// How many of the user's closed operations are still open: sent, or on their way. Work that
/// waits for an upload batch still taking files, for a failed operation or for anything inside
/// one is left out: it cannot go until the batch closes or the failure is retried or discarded.
pub fn sending_count(db: &Connection) -> Result<i64> {
    Ok(db.query_row(
        &format!(
            "{STUCK_AND_BLOCKED} SELECT count(*) FROM operations
             WHERE state = 'open' AND user_level = 1 AND closed = 1 AND id NOT IN (SELECT id FROM blocked)"
        ),
        [],
        |r| r.get(0),
    )?)
}

/// The var of an `add_file` that the batch counts leave out.
pub const UNCOUNTED: &str = "uncounted";

/// Where each file of the upload batch `parent` stands: `committed` (in a commit on the server),
/// `uploaded` (its data is on the server, its commit still to come), `failed` (it failed, or
/// cannot be committed because its batch failed or waits for something that did), or `pending`
/// (still being sent). An `add_file` with the var `UNCOUNTED` (one that only rewrites a file
/// already counted elsewhere) is not one of its files.
pub fn batch_file_status(db: &Connection, parent: &str) -> Result<BTreeMap<String, i64>> {
    let row: [i64; 4] = db.query_row(
        &format!(
            "{STUCK_AND_BLOCKED} SELECT
               coalesce(sum(state = 'pushed'), 0),
               coalesce(sum(state = 'finished' AND NOT stuck), 0),
               coalesce(sum(state = 'failed' OR (state NOT IN ('pushed', 'discarded') AND stuck)), 0),
               coalesce(sum(state = 'open' AND NOT stuck), 0)
             FROM (
               SELECT state,
                 (parent IN (SELECT id FROM operations WHERE state = 'failed') OR parent IN (SELECT id FROM blocked)) AS stuck
               FROM operations WHERE parent = ?1 AND kind = 'add_file'
                 AND NOT EXISTS (SELECT 1 FROM vars WHERE vars.op = operations.id AND vars.name = '{UNCOUNTED}')
             )"
        ),
        [parent],
        |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?]),
    )?;
    Ok(["committed", "uploaded", "failed", "pending"].into_iter().map(String::from).zip(row).collect())
}

/// The `add_file` operations of `parent` that `batch_file_status` counts as uploaded.
pub fn batch_finished_files(db: &Connection, parent: &str) -> Result<Vec<String>> {
    let mut stmt = db.prepare(&format!(
        "{STUCK_AND_BLOCKED} SELECT id FROM operations
         WHERE parent = ?1 AND kind = 'add_file' AND state = 'finished'
           AND NOT EXISTS (SELECT 1 FROM vars WHERE vars.op = operations.id AND vars.name = '{UNCOUNTED}')
           AND parent NOT IN (SELECT id FROM operations WHERE state = 'failed') AND parent NOT IN (SELECT id FROM blocked)"
    ))?;
    let ids = stmt.query_map([parent], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ids)
}

/// What the store is doing, as fixed read-only queries for the debug panel.
pub fn diagnostics(db: &Connection) -> Result<BTreeMap<String, Vec<Value>>> {
    fn rows(db: &Connection, sql: &str) -> Result<Vec<Value>> {
        let mut stmt = db.prepare(sql)?;
        let names: Vec<String> = stmt.column_names().map(|s| s.to_string()).collect();
        let rows = stmt.query_map([], |r| {
            let mut map = serde_json::Map::new();
            for (i, name) in names.iter().enumerate() {
                let v: rusqlite::types::Value = r.get(i)?;
                map.insert(
                    name.clone(),
                    match v {
                        rusqlite::types::Value::Null => Value::Null,
                        rusqlite::types::Value::Integer(n) => json!(n),
                        rusqlite::types::Value::Real(f) => json!(f),
                        rusqlite::types::Value::Text(t) => json!(t),
                        rusqlite::types::Value::Blob(_) => Value::Null,
                    },
                );
            }
            Ok(Value::Object(map))
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
    let mut out = BTreeMap::new();
    out.insert("operations".into(), rows(db, "SELECT kind, state, priority, user_level, count(*) AS n, min(created_at) AS oldest, max(created_at) AS newest
           FROM operations WHERE state IN ('open', 'failed') GROUP BY 1, 2, 3, 4 ORDER BY n DESC LIMIT 20")?);
    out.insert("steps".into(), rows(db, "SELECT s.kind AS step, s.state, count(*) AS n FROM steps s JOIN operations o ON o.id = s.op
           WHERE o.state = 'open' AND s.state != 'done' GROUP BY 1, 2 ORDER BY n DESC LIMIT 20")?);
    out.insert("waiting".into(), rows(db, "SELECT s.kind AS step, json_extract(s.wait, '$.c') AS waits,
                  (SELECT state FROM operations WHERE id = json_extract(s.wait, '$.op')) AS target_state, count(*) AS n
           FROM steps s WHERE s.state = 'waiting' GROUP BY 1, 2, 3 ORDER BY n DESC LIMIT 20")?);
    out.insert("failed".into(), rows(db, "SELECT substr(id, 1, 8) AS op, kind, user_level, substr(parent, 1, 8) AS parent, error
           FROM operations WHERE state = 'failed' ORDER BY created_at LIMIT 20")?);
    out.insert("batches".into(), rows(db, "SELECT substr(o.id, 1, 8) AS op, o.closed, json_extract(o.spec, '$.owner') AS owner,
                  (SELECT count(*) FROM operations c WHERE c.parent = o.id AND c.state NOT IN ('pushed', 'discarded')) AS unpushed
           FROM operations o WHERE o.kind = 'upload_batch' AND o.state = 'open' LIMIT 20")?);
    Ok(out)
}

/// What the screens read about the whole queue.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Summary {
    pub open: i64,
    pub sending: i64,
    pub waiting: i64,
    pub uploading: i64,
    pub failed: i64,
    pub phase: String,
    pub steps: BTreeMap<String, i64>,
    pub running_steps: BTreeMap<String, i64>,
    pub failed_operations: Vec<FailedOperation>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FailedOperation {
    pub id: String,
    pub kind: String,
    pub error: Option<String>,
}

/// Everything here is read from the database, so any process shows the same summary: a step
/// the runner has started is `running` there.
pub fn summary(db: &Connection, now: i64) -> Result<Summary> {
    summary_in(db, now, None)
}

/// The summary of one scope's operations (every operation's without one), so each app shows its
/// own folder's work.
pub fn summary_in(db: &Connection, now: i64, scope: Option<&str>) -> Result<Summary> {
    const MINE: &str = "(?9 IS NULL OR o.scope = ?9)";
    let sql = |text: &str| text.replace("{mine}", MINE);
    let count = |text: &str| -> Result<i64> { Ok(db.query_row(&sql(text), params![now, 0, 0, 0, 0, 0, 0, 0, scope], |r| r.get(0))?) };
    let open = count("SELECT count(*) FROM operations o WHERE o.state = 'open' AND o.user_level = 1 AND {mine}")?;
    let sending = count(&format!(
        "{STUCK_AND_BLOCKED} SELECT count(*) FROM operations o
         WHERE o.state = 'open' AND o.user_level = 1 AND o.closed = 1 AND o.id NOT IN (SELECT id FROM blocked) AND {{mine}}"
    ))?;
    let failed = count(&format!("SELECT count(*) FROM operations o WHERE o.{} AND {{mine}}", FAILED_SHOWN))?;
    let waiting = count(
        "SELECT count(*) FROM (
           SELECT s.op FROM steps s JOIN operations o ON o.id = s.op WHERE o.state = 'open' AND s.state = 'waiting' AND {mine}
           UNION
           SELECT s.op FROM steps s INDEXED BY steps_retry_time JOIN operations o ON o.id = s.op
           WHERE o.state = 'open' AND s.state = 'pending' AND s.not_before > ?1 AND {mine})",
    )?;
    let by_kind = |text: &str| -> Result<BTreeMap<String, i64>> {
        let mut stmt = db.prepare(&sql(text))?;
        Ok(stmt.query_map(params![now, 0, 0, 0, 0, 0, 0, 0, scope], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?)
    };
    let steps = by_kind(
        "SELECT s.kind, count(*) FROM steps s JOIN operations o ON o.id = s.op
         WHERE o.state = 'open' AND s.state IN ('pending', 'running', 'waiting') AND s.kind IS NOT NULL AND {mine} GROUP BY s.kind",
    )?;
    let running_steps = by_kind(
        "SELECT s.kind, count(*) FROM steps s JOIN operations o ON o.id = s.op
         WHERE o.state = 'open' AND s.state = 'running' AND s.kind IS NOT NULL AND {mine} GROUP BY s.kind",
    )?;
    let mut stmt = db.prepare(&sql(&format!("SELECT o.id, o.kind, o.error FROM operations o WHERE o.{FAILED_SHOWN} AND {{mine}} ORDER BY o.created_at, o.rowid")))?;
    let failed_operations = stmt
        .query_map(params![now, 0, 0, 0, 0, 0, 0, 0, scope], |r| Ok(FailedOperation { id: r.get(0)?, kind: r.get(1)?, error: r.get(2)? }))?
        .collect::<std::result::Result<_, _>>()?;
    let uploading = count("SELECT count(*) FROM steps s JOIN operations o ON o.id = s.op WHERE s.state = 'running' AND s.lane = 'network' AND {mine}")?;
    let running = count("SELECT count(*) FROM steps s JOIN operations o ON o.id = s.op WHERE s.state = 'running' AND s.lane != 'host' AND {mine}")?;
    // A step the runner may start now is still sending, so the phase does not read "waiting" in
    // the moment between one step finishing and the next starting.
    let ready = count(
        "SELECT EXISTS (SELECT 1 FROM steps s JOIN operations o ON o.id = s.op
           WHERE o.state = 'open' AND s.state = 'pending' AND s.remaining = 0 AND s.lane != 'host' AND {mine}
             AND (s.not_before IS NULL OR s.not_before <= ?1)
             AND (s.after_children = 0 OR (o.closed = 1 AND NOT EXISTS (
               SELECT 1 FROM operations child WHERE child.parent = s.op
                 AND child.state NOT IN ('finished', 'pushed', 'discarded', 'failed')))))",
    )?;
    let phase = if running > 0 || ready > 0 {
        "working"
    } else if waiting > 0 {
        "waiting"
    } else if failed > 0 {
        "failed"
    } else if open > 0 {
        "working"
    } else {
        "idle"
    };
    Ok(Summary { open, sending, waiting, uploading, failed, phase: phase.into(), steps, running_steps, failed_operations })
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Progress {
    pub op: String,
    pub steps_done: i64,
    pub steps_total: i64,
    pub bytes_done: i64,
    pub bytes_total: i64,
    pub children_done: i64,
    pub children_failed: i64,
    pub children_total: i64,
}

pub fn progress(db: &Connection, op: &str, bytes: (i64, i64)) -> Result<Progress> {
    let (steps_total, steps_done): (i64, i64) = db.query_row(
        "SELECT count(*), COALESCE(sum(state = 'done'), 0) FROM steps WHERE op = ?1",
        [op],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let (children_total, children_done, children_failed): (i64, i64, i64) = db.query_row(
        "SELECT count(*), COALESCE(sum(state IN ('finished', 'pushed')), 0), COALESCE(sum(state = 'failed'), 0)
         FROM operations WHERE parent = ?1",
        [op],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    Ok(Progress {
        op: op.into(),
        steps_done,
        steps_total,
        bytes_done: bytes.0,
        bytes_total: bytes.1,
        children_done,
        children_failed,
        children_total,
    })
}
