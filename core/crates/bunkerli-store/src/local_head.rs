use rusqlite::{Connection, OptionalExtension, params, params_from_iter};

use crate::edits::{Edit, ItemStatus, OpEdit, PendingDraft, StatusChange, StoredEdit, Substitution, Target};
use crate::store::Tx;
use crate::{Error, Result};

fn joined(path: &[String]) -> String {
    path.join("/")
}

fn split(path: &str) -> Vec<String> {
    if path.is_empty() { Vec::new() } else { path.split('/').map(str::to_string).collect() }
}

const UNDER: &str = "(path = ?2 OR substr(path, 1, length(?2) + 1) = ?2 || '/')";
const EDIT_COLUMNS: &str = "seq, op, step, root, target, before, after";

fn marks(n: usize) -> String {
    vec!["?"; n].join(",")
}

/// One root's confirmed head (what the server has) and local head (that plus this device's
/// changes), with the edits that make the difference and the state of the items they touch.
/// Reads take any connection; every write is made inside a [`crate::Store::write`].
#[derive(Clone, Debug)]
pub struct LocalHead {
    pub root: String,
}

impl LocalHead {
    pub fn new(root: &str) -> LocalHead {
        LocalHead { root: root.into() }
    }

    /// Makes the root's row if it is not there yet.
    pub fn ensure(&self, tx: &Tx, kind: &str) -> Result<()> {
        tx.execute("INSERT OR IGNORE INTO roots (name, kind) VALUES (?1, ?2)", (&self.root, kind))?;
        Ok(())
    }

    fn column(&self, db: &Connection, column: &str) -> Result<Option<String>> {
        let found: Option<Option<String>> =
            db.query_row(&format!("SELECT {column} FROM roots WHERE name = ?1"), [&self.root], |r| r.get(0)).optional()?;
        Ok(found.flatten())
    }

    pub fn confirmed(&self, db: &Connection) -> Result<Option<String>> {
        self.column(db, "confirmed")
    }

    pub fn local(&self, db: &Connection) -> Result<Option<String>> {
        self.column(db, "local")
    }

    pub fn set_confirmed(&self, tx: &mut Tx, hash: Option<&str>) -> Result<()> {
        if self.confirmed(tx)?.as_deref() == hash {
            return Ok(());
        }
        tx.execute("UPDATE roots SET confirmed = ?1 WHERE name = ?2", (hash, &self.root))?;
        tx.head(&self.root);
        Ok(())
    }

    pub fn set_local(&self, tx: &mut Tx, hash: Option<&str>) -> Result<()> {
        if self.local(tx)?.as_deref() == hash {
            return Ok(());
        }
        tx.execute("UPDATE roots SET local = ?1 WHERE name = ?2", (hash, &self.root))?;
        tx.head(&self.root);
        Ok(())
    }

    /// Keeps what a draft made: the new local root, its edits, and its item status changes.
    /// Fails with `Error::Busy` if the local head is no longer the one the draft started from.
    pub fn record(&self, tx: &mut Tx, draft: &PendingDraft) -> Result<()> {
        if self.local(tx)? != draft.base {
            return Err(Error::Busy(format!("the local head of {} moved", self.root)));
        }
        self.set_local(tx, draft.result.root.as_deref())?;
        let edits: Vec<OpEdit> =
            draft.result.edits.iter().map(|e| OpEdit { op: draft.op.clone(), step: draft.step, edit: e.clone() }).collect();
        self.insert_edits(tx, &edits)?;
        self.apply_status_changes(tx, &draft.result.status_changes)?;
        self.note_edits(tx, &draft.result.edits);
        Ok(())
    }

    /// Tells the live queries which listings these edits change: the folder each is in, and the
    /// one above it, whose listing shows the count of what is in the first.
    pub fn note_edits(&self, tx: &mut Tx, edits: &[Edit]) {
        for e in edits {
            let path: &[String] = match &e.target {
                Target::Path(p) => p,
                Target::Record { index, .. } => index,
                Target::Substitute(_) => continue,
            };
            let parent = &path[..path.len().saturating_sub(1)];
            tx.tree(&self.root, Some(parent));
            if !parent.is_empty() {
                tx.tree(&self.root, Some(&parent[..parent.len() - 1]));
            }
        }
        if edits.is_empty() {
            tx.tree(&self.root, None);
        }
    }

    /// Every listing and status of this root may have changed (a rebase, a discard).
    pub fn note_everything(&self, tx: &mut Tx) {
        tx.tree(&self.root, None);
        tx.status(&self.root, None);
    }

    pub fn insert_edits(&self, tx: &Tx, edits: &[OpEdit]) -> Result<()> {
        if edits.is_empty() {
            return Ok(());
        }
        let mut insert =
            tx.prepare_cached("INSERT INTO edits (op, step, root, target, before, after) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
        for e in edits {
            insert.execute(params![
                e.op,
                e.step,
                e.edit.root,
                serde_json::to_string(&e.edit.target)?,
                e.edit.before.as_ref().map(serde_json::to_string).transpose()?,
                e.edit.after.as_ref().map(serde_json::to_string).transpose()?,
            ])?;
        }
        Ok(())
    }

    fn stored(row: &rusqlite::Row) -> Result<StoredEdit> {
        let text = |i: usize| -> Result<Option<String>> { Ok(row.get(i)?) };
        let parse = |s: Option<String>| -> Result<Option<crate::edits::Json>> {
            s.map(|s| serde_json::from_str(&s)).transpose().map_err(Error::from)
        };
        Ok(StoredEdit {
            seq: row.get(0)?,
            edit: OpEdit {
                op: row.get(1)?,
                step: row.get(2)?,
                edit: Edit {
                    root: row.get(3)?,
                    target: serde_json::from_str(&text(4)?.unwrap_or_default())?,
                    before: parse(text(5)?)?,
                    after: parse(text(6)?)?,
                },
            },
        })
    }

    fn query_edits(db: &Connection, sql: &str, args: Vec<String>) -> Result<Vec<StoredEdit>> {
        let mut stmt = db.prepare_cached(sql)?;
        let mut rows = stmt.query(params_from_iter(args))?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(Self::stored(row)?);
        }
        Ok(out)
    }

    /// Every edit of this root not yet pushed or discarded, oldest first; only those of `ops` if
    /// given.
    pub fn unpushed_edits(&self, db: &Connection, ops: Option<&[String]>) -> Result<Vec<StoredEdit>> {
        if ops.is_some_and(|o| o.is_empty()) {
            return Ok(Vec::new());
        }
        let filter = ops.map(|o| format!("AND op IN ({})", marks(o.len()))).unwrap_or_default();
        let mut args = vec![self.root.clone()];
        args.extend(ops.unwrap_or_default().iter().cloned());
        Self::query_edits(
            db,
            &format!("SELECT {EDIT_COLUMNS} FROM edits WHERE pushed = 0 AND root = ? {filter} ORDER BY seq"),
            args,
        )
    }

    /// The edits made by operation `op`, pushed or not, oldest first.
    pub fn edits_of(&self, db: &Connection, op: &str) -> Result<Vec<StoredEdit>> {
        Self::query_edits(db, &format!("SELECT {EDIT_COLUMNS} FROM edits WHERE op = ? ORDER BY seq"), vec![op.into()])
    }

    /// The real hash each placeholder that has been resolved stands for, pushed or not.
    pub fn substitutions(&self, db: &Connection) -> Result<Vec<Substitution>> {
        let rows = Self::query_edits(
            db,
            &format!(
                "SELECT {EDIT_COLUMNS} FROM edits WHERE root = ? AND pushed != 2 AND json_extract(target, '$.t') = 'substitute' ORDER BY seq"
            ),
            vec![self.root.clone()],
        )?;
        let mut out = Vec::new();
        for row in rows {
            let (Target::Substitute(placeholder), Some(after)) = (row.edit.edit.target, row.edit.edit.after) else { continue };
            let Some(hash) = after.get("hash").and_then(|h| h.as_str()) else { continue };
            out.push(Substitution { placeholder, hash: hash.into(), size: after.get("size").and_then(|s| s.as_i64()) });
        }
        Ok(out)
    }

    /// Marks the unpushed edits of `ops` as on the server.
    pub fn mark_pushed(&self, tx: &Tx, ops: &[String]) -> Result<()> {
        self.mark_edits(tx, ops, 1)
    }

    /// Marks the unpushed edits of `ops` as given up.
    pub fn mark_discarded(&self, tx: &Tx, ops: &[String]) -> Result<()> {
        self.mark_edits(tx, ops, 2)
    }

    fn mark_edits(&self, tx: &Tx, ops: &[String], state: i64) -> Result<()> {
        if ops.is_empty() {
            return Ok(());
        }
        let args = std::iter::once(state.to_string()).chain(ops.iter().cloned());
        tx.execute(
            &format!("UPDATE edits SET pushed = ? WHERE pushed = 0 AND op IN ({})", marks(ops.len())),
            params_from_iter(args),
        )?;
        Ok(())
    }

    /// Replaces the unpushed edits with `edits` (as a rebase rewrote them), oldest first.
    pub fn replace_unpushed_edits(&self, tx: &Tx, edits: &[OpEdit]) -> Result<()> {
        tx.execute("DELETE FROM edits WHERE root = ?1 AND pushed = 0", [&self.root])?;
        self.insert_edits(tx, edits)
    }

    // ---- item statuses

    fn status(row: &rusqlite::Row) -> rusqlite::Result<ItemStatus> {
        Ok(ItemStatus {
            item: row.get(0)?,
            path: split(&row.get::<_, String>(1)?),
            state: row.get(2)?,
            op: row.get(3)?,
            error: row.get(4)?,
        })
    }

    /// The statuses of the items at `prefix` or anywhere under it.
    pub fn statuses_under(&self, db: &Connection, prefix: &[String]) -> Result<Vec<ItemStatus>> {
        let mut stmt = db.prepare_cached(&format!(
            "SELECT item, path, state, op, error FROM item_status WHERE root = ?1 AND (?2 = '' OR {UNDER}) ORDER BY path, item"
        ))?;
        let rows = stmt.query_map(params![self.root, joined(prefix)], Self::status)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn status_of(&self, db: &Connection, item: &str) -> Result<Option<ItemStatus>> {
        Ok(db
            .query_row(
                "SELECT item, path, state, op, error FROM item_status WHERE root = ?1 AND item = ?2",
                params![self.root, item],
                Self::status,
            )
            .optional()?)
    }

    pub fn set_status(&self, tx: &mut Tx, item: &str, path: &[String], state: &str, op: &str, error: Option<&str>) -> Result<()> {
        tx.execute(
            "INSERT OR REPLACE INTO item_status (root, item, path, state, op, error) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![self.root, item, joined(path), state, op, error],
        )?;
        tx.status(&self.root, Some(path));
        Ok(())
    }

    pub fn clear_status(&self, tx: &mut Tx, item: &str) -> Result<()> {
        tx.execute("DELETE FROM item_status WHERE root = ?1 AND item = ?2", params![self.root, item])?;
        tx.status(&self.root, None);
        Ok(())
    }

    /// Removes the statuses at or under `prefix`: whatever was there is gone.
    pub fn drop_statuses(&self, tx: &mut Tx, prefix: &[String]) -> Result<()> {
        tx.execute(&format!("DELETE FROM item_status WHERE root = ?1 AND {UNDER}"), params![self.root, joined(prefix)])?;
        tx.status(&self.root, None);
        Ok(())
    }

    /// The items of `ops` that were waiting are being sent now.
    pub fn mark_uploading(&self, tx: &mut Tx, ops: &[String]) -> Result<()> {
        if ops.is_empty() {
            return Ok(());
        }
        let args = std::iter::once(self.root.clone()).chain(ops.iter().cloned());
        let changed = tx.execute(
            &format!("UPDATE item_status SET state = 'uploading' WHERE root = ? AND state = 'waiting' AND op IN ({})", marks(ops.len())),
            params_from_iter(args),
        )?;
        if changed > 0 {
            tx.status(&self.root, None);
        }
        Ok(())
    }

    /// How many item statuses there are, by their state and the state of the operation behind
    /// each, as `waiting/finished: 12, …`: for the log.
    pub fn status_census(&self, db: &Connection) -> Result<String> {
        let mut stmt = db.prepare(
            "SELECT s.state, COALESCE(o.state, 'missing'), count(*) AS n
             FROM item_status s LEFT JOIN operations o ON o.id = s.op
             WHERE s.root = ?1 GROUP BY 1, 2 ORDER BY 3 DESC",
        )?;
        let parts: Vec<String> = stmt
            .query_map([&self.root], |r| Ok(format!("{}/{}: {}", r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?
            .collect::<std::result::Result<_, _>>()?;
        Ok(if parts.is_empty() { "none".into() } else { parts.join(", ") })
    }

    /// Removes the statuses (other than conflicts) that no operation stands behind: its operation
    /// is gone or over, or has finished with no edit left to send. Returns how many.
    pub fn sweep_statuses(&self, tx: &mut Tx) -> Result<usize> {
        let removed = tx.execute(
            "DELETE FROM item_status WHERE root = ?1 AND state != 'conflicted' AND (
               NOT EXISTS (SELECT 1 FROM operations o WHERE o.id = item_status.op)
               OR op IN (SELECT id FROM operations WHERE state IN ('pushed', 'discarded'))
               OR (op IN (SELECT id FROM operations WHERE state = 'finished')
                   AND NOT EXISTS (SELECT 1 FROM edits e WHERE e.op = item_status.op AND e.pushed = 0)))",
            [&self.root],
        )?;
        if removed > 0 {
            tx.status(&self.root, None);
        }
        Ok(removed)
    }

    /// Removes the statuses of `ops` that are not in conflict (the operations are on the server).
    /// Returns how many.
    pub fn clear_statuses_of(&self, tx: &mut Tx, ops: &[String]) -> Result<usize> {
        if ops.is_empty() {
            return Ok(0);
        }
        tx.status(&self.root, None);
        let args = std::iter::once(self.root.clone()).chain(ops.iter().cloned());
        Ok(tx.execute(
            &format!("DELETE FROM item_status WHERE root = ? AND state != 'conflicted' AND op IN ({})", marks(ops.len())),
            params_from_iter(args),
        )?)
    }

    /// Re-paths the statuses under each `from` to be under its `to`, all at once, so that two
    /// items swapping places do not end up in each other's.
    pub fn move_statuses(&self, tx: &mut Tx, moves: &[(Vec<String>, Vec<String>)]) -> Result<()> {
        tx.status(&self.root, None);
        let marker = |k: usize| format!("\u{1}{k}\u{2}");
        for (k, (from, _)) in moves.iter().enumerate() {
            tx.execute(
                &format!("UPDATE item_status SET path = ?3 || substr(path, length(?2) + 1) WHERE root = ?1 AND {UNDER}"),
                params![self.root, joined(from), marker(k)],
            )?;
        }
        for (k, (_, to)) in moves.iter().enumerate() {
            tx.execute(
                "UPDATE item_status SET path = ?3 || substr(path, length(?2) + 1) WHERE root = ?1 AND substr(path, 1, length(?2)) = ?2",
                params![self.root, marker(k), joined(to)],
            )?;
        }
        Ok(())
    }

    /// Marks the item now at `path` as in conflict (making an item named for the path if none
    /// is there), with `message`.
    pub fn mark_conflicted(&self, tx: &mut Tx, path: &[String], op: &str, message: &str) -> Result<()> {
        let found: Option<String> = tx
            .query_row("SELECT item FROM item_status WHERE root = ?1 AND path = ?2", params![self.root, joined(path)], |r| r.get(0))
            .optional()?;
        let item = found.unwrap_or_else(|| format!("path:{}", joined(path)));
        self.clear_status(tx, &item)?;
        self.set_status(tx, &item, path, "conflicted", op, Some(message))
    }

    /// Applies status changes in the order the engine means: sets, clears and drops as listed;
    /// then every move at once; then the conflict marks.
    pub fn apply_status_changes(&self, tx: &mut Tx, changes: &[StatusChange]) -> Result<()> {
        let mut moves = Vec::new();
        let mut conflicts = Vec::new();
        for change in changes {
            match change {
                StatusChange::Set { item, path, state, op, error } => self.set_status(tx, item, path, state, op, error.as_deref())?,
                StatusChange::Clear { item } => self.clear_status(tx, item)?,
                StatusChange::Drop { prefix } => self.drop_statuses(tx, prefix)?,
                StatusChange::Move { from, to } => moves.push((from.clone(), to.clone())),
                StatusChange::Conflicted { path, op, message } => conflicts.push((path, op, message)),
            }
        }
        if !moves.is_empty() {
            self.move_statuses(tx, &moves)?;
        }
        for (path, op, message) in conflicts {
            self.mark_conflicted(tx, path, op, message)?;
        }
        Ok(())
    }
}
