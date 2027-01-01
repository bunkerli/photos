//! Where and when a library's located photos were taken, kept as one row per day and grid cell
//! (a count and a position sum), updated by the records that change and never by a rescan: a new
//! photo adds to one row, a deleted one takes away from one (`trip_cells_projection.dart`). Trips
//! are worked out from these rows (`TripAggregate`), not from photos.

use bunkerli_store::projections::{Changed, Projection, ProjectionSource, SourceChange, SourceItem};
use bunkerli_store::Result;
use rusqlite::{params, Connection};

use super::record::PhotoRecord;
use super::trips::trip_cell_of;
use super::{flag, is_valid_coordinate, wall_ms_of, INDEX_NAME, KEY_SEPARATOR, PHOTOS_FOLDER};

pub const TRIP_CELLS_TABLE: &str = "p_trip_cells_days";

pub struct TripCells;

#[derive(PartialEq)]
struct Point {
    lib: String,
    day: i64,
    cell: i64,
    lat: i64,
    lon: i64,
}

impl TripCells {
    pub fn key_for(lib: &str, day: i64, cell: i64) -> String {
        format!("{lib}{KEY_SEPARATOR}{:08}{KEY_SEPARATOR}{cell}", day + 1_000_000)
    }

    fn point(item: &Option<SourceItem>) -> Option<Point> {
        let Some(SourceItem::Record { index, record }) = item else { return None };
        if index.last().map(String::as_str) != Some(INDEX_NAME) {
            return None;
        }
        let record = PhotoRecord::from_json(record)?;
        let (latitude, longitude) = (record.latitude(), record.longitude());
        if !is_valid_coordinate(latitude, longitude) {
            return None;
        }
        let wall = wall_ms_of(record.captured_ms(), record.has(flag::WALL_CLOCK));
        Some(Point {
            lib: index[..index.len() - 1].join("/"),
            day: wall.div_euclid(86_400_000),
            cell: trip_cell_of(latitude?, longitude?),
            lat: record.lat_e4?,
            lon: record.lon_e4?,
        })
    }
}

impl Projection for TripCells {
    fn name(&self) -> &str {
        "trip_cells"
    }
    fn version(&self) -> i64 {
        1
    }
    fn source(&self) -> ProjectionSource {
        ProjectionSource::local(&[PHOTOS_FOLDER])
    }
    fn create(&self, db: &Connection) -> Result<()> {
        db.execute_batch(&format!(
            "CREATE TABLE IF NOT EXISTS {TRIP_CELLS_TABLE} (key TEXT PRIMARY KEY, lib TEXT NOT NULL, day INTEGER NOT NULL, cell INTEGER NOT NULL, n INTEGER NOT NULL, lat_e4 INTEGER NOT NULL, lon_e4 INTEGER NOT NULL)"
        ))?;
        Ok(())
    }
    fn apply(&self, db: &Connection, change: &SourceChange, out: &mut Changed) -> Result<()> {
        let old = Self::point(&change.old);
        let now = Self::point(&change.now);
        if old == now {
            return Ok(());
        }
        if let Some(old) = old {
            let key = Self::key_for(&old.lib, old.day, old.cell);
            db.execute(&format!("UPDATE {TRIP_CELLS_TABLE} SET n = n - 1, lat_e4 = lat_e4 - ?1, lon_e4 = lon_e4 - ?2 WHERE key = ?3"), params![old.lat, old.lon, key])?;
            db.execute(&format!("DELETE FROM {TRIP_CELLS_TABLE} WHERE key = ?1 AND n <= 0"), [&key])?;
            out.key(TRIP_CELLS_TABLE, &key);
        }
        if let Some(now) = now {
            let key = Self::key_for(&now.lib, now.day, now.cell);
            db.execute(
                &format!("INSERT INTO {TRIP_CELLS_TABLE} (key, lib, day, cell, n, lat_e4, lon_e4) VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6) ON CONFLICT(key) DO UPDATE SET n = n + 1, lat_e4 = lat_e4 + ?5, lon_e4 = lon_e4 + ?6"),
                params![key, now.lib, now.day, now.cell, now.lat, now.lon],
            )?;
            out.key(TRIP_CELLS_TABLE, &key);
        }
        Ok(())
    }
    fn clear(&self, db: &Connection) -> Result<()> {
        db.execute_batch(&format!("DELETE FROM {TRIP_CELLS_TABLE}"))?;
        Ok(())
    }
    fn drop_tables(&self, db: &Connection) -> Result<()> {
        db.execute_batch(&format!("DROP TABLE IF EXISTS {TRIP_CELLS_TABLE}"))?;
        Ok(())
    }
}

/// A library's rows as `[day, cell, count, latitude sum e4, longitude sum e4]`.
pub fn trip_rows(db: &Connection, lib: &str) -> Result<Vec<[i64; 5]>> {
    let mut stmt = db.prepare(&format!("SELECT day, cell, n, lat_e4, lon_e4 FROM {TRIP_CELLS_TABLE} WHERE lib = ?1 ORDER BY day"))?;
    let rows = stmt.query_map([lib], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?]))?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}
