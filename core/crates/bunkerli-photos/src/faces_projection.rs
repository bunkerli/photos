//! A library's face records (`.faces.v1`), one row per photo with the face file and a fingerprint of
//! it, so a device reads only the files that changed since it last looked (`faces_projection.dart`),
//! and its people (`.people.v1`), one row per person.

use bunkerli_store::projections::{Changed, Projection, ProjectionSource, SourceChange, SourceItem};
use bunkerli_store::Result;
use rusqlite::{Connection, params};
use serde_json::Value;
use sha1::{Digest, Sha1};

use super::record::{FACES_INDEX_NAME, PEOPLE_INDEX_NAME};
use super::PHOTOS_FOLDER;

pub struct PhotoFaces;

fn lib_of(index: &[String]) -> String {
    index[..index.len() - 1].join("/")
}

fn photo_of(key: &str) -> &str {
    key.rsplit('/').next().unwrap_or(key)
}

fn record_of<'a>(item: &'a Option<SourceItem>, name: &str) -> Option<(&'a Vec<String>, &'a Value)> {
    match item {
        Some(SourceItem::Record { index, record }) if index.last().map(String::as_str) == Some(name) => Some((index, record)),
        _ => None,
    }
}

fn faces_record(item: &Option<SourceItem>) -> Option<(&Vec<String>, &Value)> {
    record_of(item, FACES_INDEX_NAME)
}

impl Projection for PhotoFaces {
    fn name(&self) -> &str {
        "photo_faces"
    }
    fn version(&self) -> i64 {
        1
    }
    fn source(&self) -> ProjectionSource {
        ProjectionSource::local(&[PHOTOS_FOLDER])
    }
    fn create(&self, db: &Connection) -> Result<()> {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS p_photo_faces_rows (lib TEXT NOT NULL, photo TEXT NOT NULL, rkey TEXT NOT NULL, fp TEXT NOT NULL, payload BLOB NOT NULL, PRIMARY KEY(lib, photo));
             CREATE TABLE IF NOT EXISTS p_photo_faces_version (key TEXT PRIMARY KEY, n INTEGER NOT NULL);",
        )?;
        Ok(())
    }
    fn apply(&self, db: &Connection, change: &SourceChange, out: &mut Changed) -> Result<()> {
        let mut touched: Option<String> = None;
        if let Some((index, record)) = faces_record(&change.old) {
            let key = record["key"].as_str().unwrap_or("");
            db.execute("DELETE FROM p_photo_faces_rows WHERE lib = ?1 AND photo = ?2 AND rkey = ?3", params![lib_of(index), photo_of(key), key])?;
            touched = Some(lib_of(index));
        }
        if let Some((index, record)) = faces_record(&change.now) {
            let key = record["key"].as_str().unwrap_or("");
            if let Some(payload) = record["faces"].as_str().and_then(|h| hex::decode(h).ok()) {
                let fp = hex::encode(Sha1::digest(&payload));
                db.execute("INSERT OR REPLACE INTO p_photo_faces_rows VALUES (?1, ?2, ?3, ?4, ?5)", params![lib_of(index), photo_of(key), key, fp, payload])?;
            }
            touched = Some(lib_of(index));
        }
        if let Some(lib) = touched {
            db.execute("INSERT INTO p_photo_faces_version(key, n) VALUES (?1, 1) ON CONFLICT(key) DO UPDATE SET n = n + 1", [&lib])?;
            out.key("p_photo_faces_version", &lib);
        }
        Ok(())
    }
    fn clear(&self, db: &Connection) -> Result<()> {
        db.execute_batch("DELETE FROM p_photo_faces_rows; DELETE FROM p_photo_faces_version;")?;
        Ok(())
    }
    fn drop_tables(&self, db: &Connection) -> Result<()> {
        db.execute_batch("DROP TABLE IF EXISTS p_photo_faces_rows; DROP TABLE IF EXISTS p_photo_faces_version;")?;
        Ok(())
    }
}

pub struct PhotoPeople;

impl Projection for PhotoPeople {
    fn name(&self) -> &str {
        "photo_people"
    }
    fn version(&self) -> i64 {
        1
    }
    fn source(&self) -> ProjectionSource {
        ProjectionSource::local(&[PHOTOS_FOLDER])
    }
    fn create(&self, db: &Connection) -> Result<()> {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS p_photo_people_rows (lib TEXT NOT NULL, id TEXT NOT NULL, record TEXT NOT NULL, PRIMARY KEY(lib, id));
             CREATE TABLE IF NOT EXISTS p_photo_people_version (key TEXT PRIMARY KEY, n INTEGER NOT NULL);",
        )?;
        Ok(())
    }
    fn apply(&self, db: &Connection, change: &SourceChange, out: &mut Changed) -> Result<()> {
        let mut touched: Option<String> = None;
        if let Some((index, record)) = record_of(&change.old, PEOPLE_INDEX_NAME) {
            db.execute("DELETE FROM p_photo_people_rows WHERE lib = ?1 AND id = ?2", params![lib_of(index), record["key"].as_str().unwrap_or("")])?;
            touched = Some(lib_of(index));
        }
        if let Some((index, record)) = record_of(&change.now, PEOPLE_INDEX_NAME) {
            db.execute("INSERT OR REPLACE INTO p_photo_people_rows VALUES (?1, ?2, ?3)", params![lib_of(index), record["key"].as_str().unwrap_or(""), record.to_string()])?;
            touched = Some(lib_of(index));
        }
        if let Some(lib) = touched {
            db.execute("INSERT INTO p_photo_people_version(key, n) VALUES (?1, 1) ON CONFLICT(key) DO UPDATE SET n = n + 1", [&lib])?;
            out.key("p_photo_people_version", &lib);
        }
        Ok(())
    }
    fn clear(&self, db: &Connection) -> Result<()> {
        db.execute_batch("DELETE FROM p_photo_people_rows; DELETE FROM p_photo_people_version;")?;
        Ok(())
    }
    fn drop_tables(&self, db: &Connection) -> Result<()> {
        db.execute_batch("DROP TABLE IF EXISTS p_photo_people_rows; DROP TABLE IF EXISTS p_photo_people_version;")?;
        Ok(())
    }
}

/// Every person record of `lib`, as `record_to_json` writes it.
pub fn people_records(db: &Connection, lib: &str) -> Result<Vec<Value>> {
    let mut stmt = db.prepare("SELECT record FROM p_photo_people_rows WHERE lib = ?1")?;
    let rows = stmt.query_map([lib], |r| r.get::<_, String>(0))?;
    let mut out = Vec::new();
    for row in rows {
        if let Ok(record) = serde_json::from_str(&row?) {
            out.push(record);
        }
    }
    Ok(out)
}

/// `(photo, rkey, fp)` for each face file of `lib`.
pub fn faces_index(db: &Connection, lib: &str) -> Result<Vec<(String, String, String)>> {
    let mut stmt = db.prepare("SELECT photo, rkey, fp FROM p_photo_faces_rows WHERE lib = ?1")?;
    Ok(stmt.query_map([lib], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<std::result::Result<_, _>>()?)
}

/// The face files of `photos` in `lib`, by photo id.
pub fn face_payloads(db: &Connection, lib: &str, photos: &[String]) -> Result<std::collections::HashMap<String, Vec<u8>>> {
    let mut out = std::collections::HashMap::new();
    for photo in photos {
        let mut stmt = db.prepare("SELECT photo, payload FROM p_photo_faces_rows WHERE lib = ?1 AND photo = ?2")?;
        let rows = stmt.query_map(params![lib, photo], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?)))?;
        for row in rows {
            let (p, payload) = row?;
            out.insert(p, payload);
        }
    }
    Ok(out)
}

/// The face records of `photos` in `lib`: by photo id, its record key, fingerprint and payload.
pub fn face_payload_rows(db: &Connection, lib: &str, photos: &[String]) -> Result<std::collections::HashMap<String, (String, String, Vec<u8>)>> {
    let mut out = std::collections::HashMap::new();
    let mut stmt = db.prepare("SELECT rkey, fp, payload FROM p_photo_faces_rows WHERE lib = ?1 AND photo = ?2")?;
    for photo in photos {
        let mut rows = stmt.query(params![lib, photo])?;
        if let Some(row) = rows.next()? {
            out.insert(photo.clone(), (row.get(0)?, row.get(1)?, row.get(2)?));
        }
    }
    Ok(out)
}
