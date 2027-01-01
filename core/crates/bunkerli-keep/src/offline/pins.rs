//! The pins as rows of the vault's shared store. Keep, Photos and the Finder/Files extension each
//! run their own core over it, and every change is a read-modify-write in one write transaction,
//! so SQLite's write lock keeps one process from undoing another's. Each change takes the next
//! `seq`, the list's version; an unpinned path stays as a tombstone (the latest [REMOVED_KEPT]) so
//! the extension can tell the system its download policy changed. Other processes hear of a change
//! through the store's change log ([`Dep::Table`] on [PINS_TABLE]).

use bunkerli_core::tree::node::EntryKind;
use bunkerli_crypto::Result;
use bunkerli_store::{Dep, KeyRange, Store, Tx};

use super::OfflinePin;

pub const PINS_TABLE: &str = "offline_pins";
const REMOVED_KEPT: usize = 500;

/// The pinned paths, the version of that list, and the paths unpinned lately.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PinList {
    pub version: u64,
    pub paths: Vec<Vec<String>>,
    pub removed: Vec<Vec<String>>,
}

pub fn ensure(store: &Store) -> Result<()> {
    store.write(|tx| {
        tx.execute_batch(&format!(
            "CREATE TABLE IF NOT EXISTS {PINS_TABLE} (path TEXT PRIMARY KEY, kind TEXT NOT NULL, id TEXT, ord INTEGER NOT NULL, seq INTEGER NOT NULL, removed INTEGER NOT NULL)"
        ))?;
        Ok(())
    })
}

pub fn dep() -> Dep {
    Dep::Table { table: PINS_TABLE.into(), range: KeyRange::all() }
}

fn kind_name(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::File => "file",
        EntryKind::Dir => "dir",
        EntryKind::Index => "index",
    }
}

fn kind_of(name: &str) -> EntryKind {
    match name {
        "dir" => EntryKind::Dir,
        "index" => EntryKind::Index,
        _ => EntryKind::File,
    }
}

fn encode(path: &[String]) -> String {
    serde_json::to_string(path).unwrap_or_default()
}

fn decode(path: &str) -> Vec<String> {
    serde_json::from_str(path).unwrap_or_default()
}

fn live(db: &rusqlite::Connection) -> Result<Vec<OfflinePin>> {
    let mut stmt = db.prepare(&format!("SELECT path, kind, id FROM {PINS_TABLE} WHERE removed = 0 ORDER BY ord"))?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?)))?;
    let mut pins = Vec::new();
    for row in rows {
        let (path, kind, id) = row?;
        pins.push(OfflinePin { path: decode(&path), kind: kind_of(&kind), id });
    }
    Ok(pins)
}

/// The pins, in the order they were made.
pub fn list(store: &Store) -> Result<Vec<OfflinePin>> {
    store.read(|db| live(db))
}

pub fn snapshot(store: &Store) -> Result<PinList> {
    store.read(|db| {
        let version: i64 = db.query_row(&format!("SELECT COALESCE(MAX(seq), 0) FROM {PINS_TABLE}"), [], |r| r.get(0))?;
        let mut stmt = db.prepare(&format!("SELECT path FROM {PINS_TABLE} WHERE removed = 1 ORDER BY seq"))?;
        let removed = stmt.query_map([], |r| r.get::<_, String>(0))?.map(|p| p.map(|p| decode(&p))).collect::<std::result::Result<_, _>>()?;
        Ok(PinList { version: version as u64, paths: live(db)?.into_iter().map(|p| p.path).collect(), removed })
    })
}

/// Changes the pins with `f`, in one transaction; true when they changed.
pub fn change(store: &Store, f: impl FnOnce(&mut Vec<OfflinePin>)) -> Result<bool> {
    store.write(|tx| {
        let before = live(tx)?;
        let mut after = before.clone();
        f(&mut after);
        let mut seen = std::collections::HashSet::new();
        after.retain(|p| seen.insert(p.path.clone()));
        if after == before {
            return Ok(false);
        }
        write(tx, &before, &after)?;
        Ok(true)
    })
}

/// Takes `pins` (an older index's) as the pins when the table has never held any.
pub fn import(store: &Store, pins: &[OfflinePin]) -> Result<bool> {
    if pins.is_empty() {
        return Ok(false);
    }
    store.write(|tx| {
        let rows: i64 = tx.query_row(&format!("SELECT COUNT(*) FROM {PINS_TABLE}"), [], |r| r.get(0))?;
        if rows > 0 {
            return Ok(false);
        }
        write(tx, &[], pins)?;
        Ok(true)
    })
}

fn write(tx: &mut Tx, before: &[OfflinePin], after: &[OfflinePin]) -> Result<()> {
    let seq: i64 = tx.query_row(&format!("SELECT COALESCE(MAX(seq), 0) + 1 FROM {PINS_TABLE}"), [], |r| r.get(0))?;
    for gone in before.iter().filter(|b| !after.iter().any(|a| a.path == b.path)) {
        tx.execute(&format!("UPDATE {PINS_TABLE} SET removed = 1, seq = ?2 WHERE path = ?1"), (encode(&gone.path), seq))?;
    }
    for (ord, pin) in after.iter().enumerate() {
        tx.execute(
            &format!(
                "INSERT INTO {PINS_TABLE} (path, kind, id, ord, seq, removed) VALUES (?1, ?2, ?3, ?4, ?5, 0)
                 ON CONFLICT(path) DO UPDATE SET kind = excluded.kind, id = excluded.id, ord = excluded.ord, seq = excluded.seq, removed = 0"
            ),
            (encode(&pin.path), kind_name(pin.kind), &pin.id, ord as i64, seq),
        )?;
    }
    tx.execute(
        &format!("DELETE FROM {PINS_TABLE} WHERE removed = 1 AND path NOT IN (SELECT path FROM {PINS_TABLE} WHERE removed = 1 ORDER BY seq DESC LIMIT ?1)"),
        [REMOVED_KEPT as i64],
    )?;
    tx.table(PINS_TABLE, KeyRange::all());
    Ok(())
}
