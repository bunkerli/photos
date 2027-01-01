//! The projections the Photos app reads its library through (`photo_projections.dart`): the
//! records of every library's photo index, its original files, the duplicates index, the album
//! copies, and the stack-aware timeline views over the first two.

use std::collections::HashMap;

use chrono::Datelike;
use bunkerli_store::projections::kinds::{Keyed, KeyedProjection};
use bunkerli_store::projections::{Changed, Projection, ProjectionSource, SourceChange, SourceItem};
use bunkerli_store::Result;
use rusqlite::types::Value as Sql;
use rusqlite::Connection;
use serde_json::Value;

use super::*;

/// The separator keeps a library's rows together for a bounded table query.
pub fn photo_projection_prefix(root: &[String]) -> String {
    format!("{}{}", root.join("/"), KEY_SEPARATOR)
}

fn index_dir(index: &[String]) -> String {
    index[..index.len().saturating_sub(1)].join("/")
}

fn record_key(item: &SourceItem) -> Option<String> {
    let SourceItem::Record { index, record } = item else { return None };
    if index.last().map(String::as_str) != Some(INDEX_NAME) {
        return None;
    }
    let key = record["key"].as_str()?;
    Some(format!("{}{}{}", index_dir(index), KEY_SEPARATOR, key.rsplit('/').next().unwrap_or(key)))
}

fn entry_name_or_id(entry: &Value) -> String {
    entry["id"].as_str().map(String::from).unwrap_or_else(|| format!("name:{}", entry["name"].as_str().unwrap_or("")))
}

fn file_key(item: &SourceItem) -> Option<String> {
    let SourceItem::Entry { path, entry } = item else { return None };
    if entry["type"] != "file" || !is_mirror_photo_path(path) {
        return None;
    }
    Some(format!("{}{}{}", path[..path.len() - 1].join("/"), KEY_SEPARATOR, entry_name_or_id(entry)))
}

fn text(v: &Value) -> Sql {
    v.as_str().map(|s| Sql::Text(s.into())).unwrap_or(Sql::Null)
}

fn invalidate_photo_views(out: &mut Changed) {
    out.all("p_photo_timeline_order");
    out.all("p_photo_timeline_favorites");
    out.all("p_photo_timeline_months");
}

/// A keyed projection that, besides its own rows, invalidates the timeline views.
struct Invalidating<T: KeyedProjection>(Keyed<T>);

impl<T: KeyedProjection> Projection for Invalidating<T> {
    fn name(&self) -> &str {
        self.0.name()
    }
    fn version(&self) -> i64 {
        self.0.version()
    }
    fn source(&self) -> ProjectionSource {
        self.0.source()
    }
    fn create(&self, db: &Connection) -> Result<()> {
        self.0.create(db)
    }
    fn apply(&self, db: &Connection, change: &SourceChange, out: &mut Changed) -> Result<()> {
        self.0.apply(db, change, out)?;
        let touches = |item: &Option<SourceItem>| item.as_ref().is_some_and(|i| self.0 .0.key(i).is_some());
        if touches(&change.old) || touches(&change.now) {
            invalidate_photo_views(out);
        }
        Ok(())
    }
    fn clear(&self, db: &Connection) -> Result<()> {
        self.0.clear(db)
    }
    fn drop_tables(&self, db: &Connection) -> Result<()> {
        self.0.drop_tables(db)
    }
}

/// Record rows follow the local head, including edits that have yet to upload.
pub struct PhotoRecords;

impl KeyedProjection for PhotoRecords {
    fn name(&self) -> &str {
        "photo_records"
    }
    fn version(&self) -> i64 {
        2
    }
    fn source(&self) -> ProjectionSource {
        ProjectionSource::local(&[PHOTOS_FOLDER])
    }
    fn table(&self) -> &str {
        "items"
    }
    fn columns(&self) -> Vec<(&str, &str)> {
        vec![("lib", "TEXT NOT NULL"), ("record", "TEXT NOT NULL"), ("sort_key", "TEXT NOT NULL"), ("month", "TEXT NOT NULL"), ("flags", "INTEGER NOT NULL"), ("stack", "TEXT")]
    }
    fn reads_hash(&self) -> bool {
        false
    }
    fn key(&self, item: &SourceItem) -> Option<String> {
        record_key(item)
    }
    fn row(&self, item: &SourceItem) -> Option<Vec<Sql>> {
        let SourceItem::Record { index, record } = item else { return None };
        let key = record["key"].as_str()?;
        let flags = record["flags"].as_i64().unwrap_or(0);
        let ms = wall_ms_of(captured_ms_of_key(key), flags & flag::WALL_CLOCK != 0);
        let wall = chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default();
        let sort = format!("{:013}/{}", MAX_TIME - ms.clamp(0, MAX_TIME), record_id_of_key(key));
        let month = format!("{:04}-{:02}", wall.year(), wall.month());
        Some(vec![
            Sql::Text(index_dir(index)),
            Sql::Text(serde_json::to_string(record).ok()?),
            Sql::Text(sort),
            Sql::Text(month),
            Sql::Integer(flags),
            text(&record["stack"]),
        ])
    }
}

/// The duplicates index (`.dupes.v1`): a perceptual hash, the original's size and what its header
/// says per photo.
pub struct DupeRecords;

impl KeyedProjection for DupeRecords {
    fn name(&self) -> &str {
        "dupe_records"
    }
    fn version(&self) -> i64 {
        6
    }
    fn source(&self) -> ProjectionSource {
        ProjectionSource::local(&[PHOTOS_FOLDER])
    }
    fn table(&self) -> &str {
        "items"
    }
    fn columns(&self) -> Vec<(&str, &str)> {
        vec![("lib", "TEXT NOT NULL"), ("hash", "TEXT"), ("w", "INTEGER"), ("h", "INTEGER"), ("apart", "TEXT"), ("fmt", "TEXT"), ("q", "INTEGER"), ("cam", "INTEGER"), ("sw", "TEXT"), ("hv", "INTEGER")]
    }
    fn reads_hash(&self) -> bool {
        false
    }
    fn key(&self, item: &SourceItem) -> Option<String> {
        let SourceItem::Record { index, record } = item else { return None };
        if index.last().map(String::as_str) != Some(DUPES_INDEX_NAME) {
            return None;
        }
        let key = record["key"].as_str()?;
        Some(format!("{}{}{}", index_dir(index), KEY_SEPARATOR, key.rsplit('/').next().unwrap_or(key)))
    }
    fn row(&self, item: &SourceItem) -> Option<Vec<Sql>> {
        let SourceItem::Record { index, record } = item else { return None };
        let int = |v: &Value| v.as_i64().map(Sql::Integer).unwrap_or(Sql::Null);
        Some(vec![
            Sql::Text(index_dir(index)),
            text(&record["phash"]),
            int(&record["w"]),
            int(&record["h"]),
            text(&record["apart"]),
            text(&record["fmt"]),
            int(&record["q"]),
            int(&record["cam"]),
            text(&record["sw"]),
            int(&record["hv"]),
        ])
    }
}

/// Original file rows have stable item keys and let the UI join visible files with records.
pub struct PhotoFiles;

impl KeyedProjection for PhotoFiles {
    fn name(&self) -> &str {
        "photo_files"
    }
    fn version(&self) -> i64 {
        2
    }
    fn source(&self) -> ProjectionSource {
        ProjectionSource::local(&[PHOTOS_FOLDER])
    }
    fn table(&self) -> &str {
        "items"
    }
    fn columns(&self) -> Vec<(&str, &str)> {
        vec![("lib", "TEXT NOT NULL"), ("name", "TEXT NOT NULL"), ("entry", "TEXT NOT NULL")]
    }
    fn key(&self, item: &SourceItem) -> Option<String> {
        file_key(item)
    }
    fn row(&self, item: &SourceItem) -> Option<Vec<Sql>> {
        let SourceItem::Entry { path, entry } = item else { return None };
        Some(vec![Sql::Text(path[..path.len() - 1].join("/")), Sql::Text(entry["name"].as_str().unwrap_or("").into()), Sql::Text(serde_json::to_string(entry).ok()?)])
    }
}

/// Copies in albums are keyed independently from originals.
pub struct AlbumPhotos;

impl KeyedProjection for AlbumPhotos {
    fn name(&self) -> &str {
        "album_photos"
    }
    fn version(&self) -> i64 {
        1
    }
    fn source(&self) -> ProjectionSource {
        ProjectionSource::local(&[PHOTOS_FOLDER])
    }
    fn table(&self) -> &str {
        "items"
    }
    fn columns(&self) -> Vec<(&str, &str)> {
        vec![("entry", "TEXT NOT NULL")]
    }
    fn key(&self, item: &SourceItem) -> Option<String> {
        let SourceItem::Entry { path, entry } = item else { return None };
        if entry["type"] != "file" || !is_media_file(entry["name"].as_str().unwrap_or("")) {
            return None;
        }
        let album = path.iter().rposition(|p| p == ALBUMS_FOLDER)?;
        if album < 1 || album != path.len() - 3 {
            return None;
        }
        Some(format!("{}{}{}", path[..path.len() - 1].join("/"), KEY_SEPARATOR, entry_name_or_id(entry)))
    }
    fn row(&self, item: &SourceItem) -> Option<Vec<Sql>> {
        let SourceItem::Entry { entry, .. } = item else { return None };
        Some(vec![Sql::Text(serde_json::to_string(entry).ok()?)])
    }
}

/// The album folders of every library, so the album list is read from the store and not the tree.
pub struct PhotoAlbums;

fn album_folder(item: &SourceItem) -> Option<(&[String], &Value)> {
    let SourceItem::Entry { path, entry } = item else { return None };
    if entry["type"] != "dir" {
        return None;
    }
    let album = path.iter().rposition(|p| p == ALBUMS_FOLDER)?;
    (album >= 1 && album == path.len() - 2).then_some((path.as_slice(), entry))
}

impl KeyedProjection for PhotoAlbums {
    fn name(&self) -> &str {
        "photo_albums"
    }
    fn version(&self) -> i64 {
        1
    }
    fn source(&self) -> ProjectionSource {
        ProjectionSource::local(&[PHOTOS_FOLDER])
    }
    fn table(&self) -> &str {
        "items"
    }
    fn columns(&self) -> Vec<(&str, &str)> {
        vec![("name", "TEXT NOT NULL"), ("entry", "TEXT NOT NULL")]
    }
    fn key(&self, item: &SourceItem) -> Option<String> {
        let (path, _) = album_folder(item)?;
        Some(format!("{}{}{}", path[..path.len() - 1].join("/"), KEY_SEPARATOR, path[path.len() - 1]))
    }
    fn row(&self, item: &SourceItem) -> Option<Vec<Sql>> {
        let (path, entry) = album_folder(item)?;
        Some(vec![Sql::Text(path[path.len() - 1].clone()), Sql::Text(serde_json::to_string(entry).ok()?)])
    }
}

/// The keys of a library's photos, without the library's prefix, in the order they are shown: one
/// per stack.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PhotoOrder {
    pub timeline: Vec<String>,
    pub favorites: Vec<String>,
}

struct OrderRow {
    sort: String,
    key: String,
    flags: i64,
    stack: Option<String>,
}

/// What `p_photo_timeline_order` and `p_photo_timeline_favorites` say, sorted here: SQLite ranks
/// every photo in a stack of its own, which over 15,000 photos was most of a library's load.
pub fn photo_order(db: &Connection, root: &[String]) -> Result<PhotoOrder> {
    let prefix = photo_projection_prefix(root);
    let mut stmt = db.prepare_cached(
        "SELECT f.key, f.name, substr(r.sort_key, 1, 14), COALESCE(r.flags, 0), r.stack
         FROM p_photo_files_items f LEFT JOIN p_photo_records_items r ON r.key = f.key
         WHERE f.key >= ?1 AND f.key < ?2",
    )?;
    let mut rows = stmt
        .query_map([&prefix, &format!("{prefix}\u{ffff}")], |r| {
            let key = r.get_ref(0)?.as_str()?;
            let time = r.get_ref(2)?.as_str_or_null()?.unwrap_or("9999999999999/");
            Ok(OrderRow {
                sort: [time, r.get_ref(1)?.as_str()?, KEY_SEPARATOR.encode_utf8(&mut [0; 4]), key].concat(),
                key: key[prefix.len()..].to_string(),
                flags: r.get(3)?,
                stack: r.get::<_, Option<String>>(4)?.filter(|s| !s.is_empty()),
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    rows.sort_unstable_by(|a, b| a.sort.cmp(&b.sort));
    let order = |shown: &dyn Fn(&OrderRow) -> bool| -> Vec<String> {
        // A stack is shown by its primary photo, else by its newest.
        let mut fronts: HashMap<&str, usize> = HashMap::new();
        for (i, row) in rows.iter().enumerate().filter(|(_, r)| shown(r)) {
            let Some(stack) = &row.stack else { continue };
            let front = fronts.entry(stack).or_insert(i);
            if row.flags & flag::STACK_PRIMARY != 0 && rows[*front].flags & flag::STACK_PRIMARY == 0 {
                *front = i;
            }
        }
        let front = |i: usize, row: &OrderRow| row.stack.as_deref().is_none_or(|s| fronts[s] == i);
        rows.iter().enumerate().filter(|(i, r)| shown(r) && front(*i, r)).map(|(_, r)| r.key.clone()).collect()
    };
    Ok(PhotoOrder { timeline: order(&|_| true), favorites: order(&|r| r.flags & flag::FAVOURITE != 0) })
}

/// A stack-aware ordered view over the current file and record rows. The two base projections
/// invalidate its live queries when either side of the join changes.
pub struct PhotoTimeline;

impl Projection for PhotoTimeline {
    fn name(&self) -> &str {
        "photo_timeline"
    }
    fn version(&self) -> i64 {
        3
    }
    fn source(&self) -> ProjectionSource {
        ProjectionSource::local(&[PHOTOS_FOLDER])
    }
    fn create(&self, db: &Connection) -> Result<()> {
        let sep = KEY_SEPARATOR as u32;
        db.execute_batch(&format!(
            "CREATE VIEW IF NOT EXISTS p_photo_timeline_order AS
      WITH candidates AS (
        SELECT f.key AS item_key, f.lib AS lib,
          COALESCE(substr(r.sort_key, 1, 14) || f.name || char({sep}) || f.key, '9999999999999/' || f.name || char({sep}) || f.key) AS sort_key,
          f.entry AS payload, COALESCE(r.month, 'Undated') AS month,
          COALESCE(r.flags, 0) AS flags,
          row_number() OVER (
            PARTITION BY CASE WHEN r.stack IS NULL OR r.stack = '' THEN f.key ELSE f.lib || char({sep}) || r.stack END
            ORDER BY (COALESCE(r.flags, 0) & 64) DESC,
              COALESCE(substr(r.sort_key, 1, 14) || f.name || char({sep}) || f.key, '9999999999999/' || f.name || char({sep}) || f.key), f.key
          ) AS stack_rank
        FROM p_photo_files_items f LEFT JOIN p_photo_records_items r ON r.key = f.key
      )
      SELECT sort_key, item_key, payload, month, flags, lib FROM candidates WHERE stack_rank = 1;
      CREATE VIEW IF NOT EXISTS p_photo_timeline_favorites AS
      WITH favourites AS (
        SELECT substr(r.sort_key, 1, 14) || f.name || char({sep}) || f.key AS sort_key, f.key AS item_key, f.entry AS payload, f.lib,
          row_number() OVER (
            PARTITION BY CASE WHEN r.stack IS NULL OR r.stack = '' THEN f.key ELSE f.lib || char({sep}) || r.stack END
            ORDER BY (r.flags & 64) DESC, substr(r.sort_key, 1, 14) || f.name || char({sep}) || f.key, f.key
          ) AS stack_rank
        FROM p_photo_files_items f JOIN p_photo_records_items r ON r.key = f.key
        WHERE (r.flags & 1) != 0
      )
      SELECT sort_key, item_key, payload, lib FROM favourites WHERE stack_rank = 1;
      CREATE VIEW IF NOT EXISTS p_photo_timeline_months AS
      SELECT lib || char({sep}) || month AS grp, count(*) AS n, 0 AS sum
      FROM p_photo_timeline_order GROUP BY lib, month;"
        ))?;
        Ok(())
    }
    fn apply(&self, _db: &Connection, _change: &SourceChange, _out: &mut Changed) -> Result<()> {
        Ok(())
    }
    fn clear(&self, _db: &Connection) -> Result<()> {
        Ok(())
    }
    fn drop_tables(&self, db: &Connection) -> Result<()> {
        db.execute_batch(
            "DROP VIEW IF EXISTS p_photo_timeline_months; DROP VIEW IF EXISTS p_photo_timeline_favorites; DROP VIEW IF EXISTS p_photo_timeline_order;",
        )?;
        Ok(())
    }
}

/// Every content hash in the Hidden library as the projections have it: its originals, their
/// thumbnails and its album copies. Only what is stored, never the tree's nodes.
pub fn hidden_hashes(db: &Connection) -> Result<std::collections::HashSet<String>> {
    let hidden = super::model::LibraryRef::named(super::model::DEFAULT_HIDDEN_LIBRARY_NAME);
    let files = photo_projection_prefix(&hidden.root);
    let albums = format!("{}/", hidden.albums().join("/"));
    let mut out = std::collections::HashSet::new();
    for (sql, from) in [
        ("SELECT json_extract(entry, '$.hash') FROM p_photo_files_items WHERE key >= ?1 AND key < ?2", &files),
        ("SELECT json_extract(record, '$.thumb') FROM p_photo_records_items WHERE key >= ?1 AND key < ?2", &files),
        ("SELECT json_extract(entry, '$.hash') FROM p_album_photos_items WHERE key >= ?1 AND key < ?2", &albums),
    ] {
        let mut stmt = db.prepare_cached(sql)?;
        for hash in stmt.query_map([from.clone(), format!("{from}\u{ffff}")], |r| r.get::<_, Option<String>>(0))? {
            out.extend(hash?);
        }
    }
    Ok(out)
}

/// Where the projections [hidden_hashes] reads have got to: it changes whenever they do.
pub fn hidden_hashes_position(db: &Connection) -> Result<Vec<(String, Option<String>)>> {
    let mut stmt = db.prepare_cached("SELECT name, position FROM projections WHERE name IN ('photo_files', 'photo_records', 'album_photos') ORDER BY name")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// The photo projections in the order the store registers them.
pub fn photo_projections() -> Vec<std::sync::Arc<dyn Projection>> {
    vec![
        std::sync::Arc::new(Invalidating(Keyed(PhotoRecords))),
        std::sync::Arc::new(Invalidating(Keyed(PhotoFiles))),
        std::sync::Arc::new(Keyed(DupeRecords)),
        std::sync::Arc::new(PhotoTimeline),
        std::sync::Arc::new(Keyed(AlbumPhotos)),
        std::sync::Arc::new(Keyed(PhotoAlbums)),
        std::sync::Arc::new(super::faces_projection::PhotoFaces),
        std::sync::Arc::new(super::faces_projection::PhotoPeople),
        std::sync::Arc::new(super::trip_cells_projection::TripCells),
        std::sync::Arc::new(super::semantic_projection::PhotoEmbeddings),
        std::sync::Arc::new(Keyed(super::photo_conflicts::PhotoConflicts)),
    ]
}

/// Adds the projections Photos reads to `app`, built from the local head the first time and kept
/// up to date with it after. Only Photos registers them: Keep and the Finder extension never build them.
pub async fn register_photo_projections(app: &bunkerli_app::vault::VaultApp) -> Result<()> {
    for p in photo_projections() {
        if app.projections.named(p.name()).is_none() {
            let (t, name) = (std::time::Instant::now(), p.name().to_string()); // LAUNCHDBG
            app.projections.register(p).await?;
            log::debug!("LAUNCHDBG projection {name} registered {}ms", t.elapsed().as_millis()); // LAUNCHDBG
        }
    }
    Ok(())
}

/// Opens the vault as Photos does: scoped to the `Photos` folder, with the photo projections
/// registered.
pub fn open_photos(session: bunkerli_app::session::VaultSession) -> bunkerli_crypto::Result<std::sync::Arc<bunkerli_app::vault::VaultApp>> {
    let app = bunkerli_app::vault::VaultApp::open_scoped(session, "jobs.json", crate::PHOTOS_FOLDER)?;
    bunkerli_core::blobs::runtime().block_on(register_photo_projections(&app))?;
    Ok(app)
}
