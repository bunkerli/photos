use rusqlite::{Connection, OptionalExtension, params};

use crate::Result;

/// `limit` rows from position `offset`, as `(item key, payload)`.
pub fn ordered_window(db: &Connection, table: &str, offset: i64, limit: i64) -> Result<Vec<(String, String)>> {
    let mut stmt = db.prepare_cached(&format!("SELECT item_key, payload FROM {table} ORDER BY sort_key, item_key LIMIT ?1 OFFSET ?2"))?;
    Ok(stmt.query_map(params![limit, offset], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?)
}

/// Where the row with this item key is, if it is there.
pub fn ordered_position(db: &Connection, table: &str, item_key: &str) -> Result<Option<i64>> {
    let sort: Option<String> =
        db.query_row(&format!("SELECT sort_key FROM {table} WHERE item_key = ?1"), [item_key], |r| r.get(0)).optional()?;
    let Some(sort) = sort else { return Ok(None) };
    Ok(Some(db.query_row(
        &format!("SELECT count(*) FROM {table} WHERE sort_key < ?1 OR (sort_key = ?1 AND item_key < ?2)"),
        params![sort, item_key],
        |r| r.get(0),
    )?))
}

pub fn ordered_count(db: &Connection, table: &str) -> Result<i64> {
    Ok(db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?)
}
