//! A library's search vectors (`.search.v1`), one row per photo with the decoded vector and its
//! norm, and the vector search over them (`semantic_projection.dart`).

use bunkerli_store::Result;
use bunkerli_store::projections::{Changed, Projection, ProjectionSource, SourceChange, SourceItem};
use rusqlite::{Connection, params};
use serde_json::Value;

use super::record::SEMANTIC_INDEX_NAME;
use super::semantic::SemanticVectorFile;
use super::{KEY_SEPARATOR, PHOTOS_FOLDER};

pub struct PhotoEmbeddings;

fn search_record(item: &Option<SourceItem>) -> Option<(&Vec<String>, &Value)> {
    match item {
        Some(SourceItem::Record { index, record }) if index.last().map(String::as_str) == Some(SEMANTIC_INDEX_NAME) => Some((index, record)),
        _ => None,
    }
}

fn lib_of(index: &[String]) -> String {
    index[..index.len() - 1].join("/")
}

fn photo_of(key: &str) -> &str {
    key.rsplit('/').next().unwrap_or(key)
}

/// Stores `payload` as the vector of `photo`; false when it is not a valid vector, or the
/// library's vectors were cleared because search is off.
fn put(db: &Connection, lib: &str, photo: &str, rkey: &str, payload: &[u8]) -> Result<bool> {
    let Some(file) = SemanticVectorFile::try_decode(payload) else { return Ok(false) };
    if db.query_row("SELECT 1 FROM p_photo_embeddings_state WHERE lib = ?1 AND model = ''", [lib], |_| Ok(())).is_ok() {
        return Ok(false);
    }
    let squared: f64 = file.values.iter().map(|b| (*b as i8 as f64).powi(2)).sum();
    let norm = squared.sqrt() * file.scale as f64;
    if !norm.is_finite() || norm == 0.0 {
        return Ok(false);
    }
    db.execute(
        "INSERT OR REPLACE INTO p_photo_embeddings_vectors VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![lib, photo, rkey, file.model, file.content_hash, file.dimensions() as i64, file.scale as f64, file.values, norm],
    )?;
    Ok(true)
}

impl Projection for PhotoEmbeddings {
    fn name(&self) -> &str {
        "photo_embeddings"
    }
    fn version(&self) -> i64 {
        2
    }
    fn source(&self) -> ProjectionSource {
        ProjectionSource::local(&[PHOTOS_FOLDER])
    }
    fn create(&self, db: &Connection) -> Result<()> {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS p_photo_embeddings_state (lib TEXT PRIMARY KEY, model TEXT NOT NULL, dimensions INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS p_photo_embeddings_vectors (lib TEXT NOT NULL, photo TEXT NOT NULL, rkey TEXT NOT NULL, model TEXT NOT NULL, content_hash TEXT NOT NULL, dimensions INTEGER NOT NULL, scale REAL NOT NULL, vector BLOB NOT NULL, norm REAL NOT NULL, PRIMARY KEY(lib, photo));
             CREATE INDEX IF NOT EXISTS p_photo_embeddings_by_model ON p_photo_embeddings_vectors(lib, model, dimensions);",
        )?;
        Ok(())
    }
    fn apply(&self, db: &Connection, change: &SourceChange, out: &mut Changed) -> Result<()> {
        let mut touched = false;
        if let Some((index, record)) = search_record(&change.old) {
            let key = record["key"].as_str().unwrap_or("");
            db.execute("DELETE FROM p_photo_embeddings_vectors WHERE lib = ?1 AND photo = ?2 AND rkey = ?3", params![lib_of(index), photo_of(key), key])?;
            touched = true;
        }
        if let Some((index, record)) = search_record(&change.now) {
            let key = record["key"].as_str().unwrap_or("");
            if let Some(payload) = record["vec"].as_str().and_then(|h| hex::decode(h).ok()) {
                put(db, &lib_of(index), photo_of(key), key, &payload)?;
            }
            touched = true;
        }
        if touched {
            out.all("p_photo_embeddings_vectors");
        }
        Ok(())
    }
    fn clear(&self, db: &Connection) -> Result<()> {
        db.execute_batch("DELETE FROM p_photo_embeddings_state; DELETE FROM p_photo_embeddings_vectors;")?;
        Ok(())
    }
    fn drop_tables(&self, db: &Connection) -> Result<()> {
        db.execute_batch("DROP TABLE IF EXISTS p_photo_embeddings_state; DROP TABLE IF EXISTS p_photo_embeddings_files; DROP TABLE IF EXISTS p_photo_embeddings_vectors;")?;
        Ok(())
    }
}

/// One photo's entry in the index: its record key, model and the thumbnail it was made from.
#[derive(Clone, Debug, PartialEq)]
pub struct EmbeddingEntry {
    pub photo: String,
    pub rkey: String,
    pub model: String,
    pub content_hash: String,
}

pub fn embeddings_index(db: &Connection, lib: &str) -> Result<Vec<EmbeddingEntry>> {
    let mut stmt = db.prepare("SELECT photo, rkey, model, content_hash FROM p_photo_embeddings_vectors WHERE lib = ?1")?;
    Ok(stmt.query_map([lib], |r| Ok(EmbeddingEntry { photo: r.get(0)?, rkey: r.get(1)?, model: r.get(2)?, content_hash: r.get(3)? }))?.collect::<std::result::Result<_, _>>()?)
}

/// The stored vectors of `photos`, re-encoded, by photo id.
pub fn embedding_vectors(db: &Connection, lib: &str, photos: &[String]) -> Result<std::collections::HashMap<String, Vec<u8>>> {
    let mut out = std::collections::HashMap::new();
    let mut stmt = db.prepare("SELECT model, content_hash, scale, vector FROM p_photo_embeddings_vectors WHERE lib = ?1 AND photo = ?2")?;
    for photo in photos {
        let mut rows = stmt.query(params![lib, photo])?;
        if let Some(row) = rows.next()? {
            let file = SemanticVectorFile { model: row.get(0)?, content_hash: row.get(1)?, scale: row.get::<_, f64>(2)? as f32, values: row.get(3)? };
            out.insert(photo.clone(), file.encode());
        }
    }
    Ok(out)
}

pub fn set_embeddings_model(db: &Connection, lib: &str, model: &str, dimensions: usize) -> Result<()> {
    db.execute("INSERT OR REPLACE INTO p_photo_embeddings_state VALUES (?1, ?2, ?3)", params![lib, model, dimensions as i64])?;
    Ok(())
}

/// Clears the library's vectors and keeps it clear, also of vectors still on their way, until
/// `set_embeddings_model` names a model again.
pub fn clear_embeddings(db: &Connection, lib: &str) -> Result<()> {
    db.execute("INSERT OR REPLACE INTO p_photo_embeddings_state VALUES (?1, '', 0)", [lib])?;
    db.execute("DELETE FROM p_photo_embeddings_vectors WHERE lib = ?1", [lib])?;
    Ok(())
}

/// Stores vectors just made, before the commit that carries them is applied: `(photo, rkey,
/// payload)`. Returns the photos accepted.
pub fn put_embeddings(db: &Connection, lib: &str, files: &[(String, String, Vec<u8>)]) -> Result<Vec<String>> {
    let mut accepted = Vec::new();
    for (photo, rkey, payload) in files {
        if put(db, lib, photo, rkey, payload)? {
            accepted.push(photo.clone());
        }
    }
    Ok(accepted)
}

/// The photos of `lib` whose current thumbnail's vector is closest to `query`, best first, at
/// least `minimum_score` and at most `limit`.
pub fn search_embeddings(db: &Connection, lib: &str, model: &str, query: &[f32], limit: usize, minimum_score: f64) -> Result<Vec<(String, f64)>> {
    if query.is_empty() || query.iter().any(|v| !v.is_finite()) {
        return Ok(Vec::new());
    }
    let squared: f64 = query.iter().map(|v| (*v as f64).powi(2)).sum();
    if !squared.is_finite() || squared == 0.0 {
        return Ok(Vec::new());
    }
    let inverse = 1.0 / squared.sqrt();
    let sql = format!(
        "SELECT e.photo, e.scale, e.vector, e.norm
         FROM p_photo_embeddings_vectors e JOIN p_photo_files_items f
         ON f.lib = e.lib AND f.key = e.lib || char({sep}) || e.photo
         LEFT JOIN p_photo_records_items r ON r.key = f.key
         WHERE e.lib = ?1 AND e.model = ?2 AND e.dimensions = ?3
         AND (json_extract(f.entry, '$.hash') = e.content_hash OR json_extract(r.record, '$.thumb') = e.content_hash)",
        sep = KEY_SEPARATOR as u32
    );
    let mut stmt = db.prepare(&sql)?;
    let mut matches = Vec::new();
    let mut rows = stmt.query(params![lib, model, query.len() as i64])?;
    while let Some(row) = rows.next()? {
        let photo: String = row.get(0)?;
        let scale: f64 = row.get(1)?;
        let values: Vec<u8> = row.get(2)?;
        let norm: f64 = row.get(3)?;
        if values.len() != query.len() || !scale.is_finite() || !norm.is_finite() || norm <= 0.0 {
            continue;
        }
        let dot: f64 = values.iter().zip(query).map(|(b, q)| *b as i8 as f64 * scale * *q as f64).sum();
        let score = dot * inverse / norm;
        if score.is_finite() && score >= minimum_score {
            matches.push((photo, score));
        }
    }
    matches.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.0.cmp(&b.0)));
    matches.truncate(limit.clamp(1, 1000));
    Ok(matches)
}
