//! The photo library as the grid reads it: the projections of the library's photo index and
//! original files, joined as the Dart library view worker does (`library_view_worker.dart`),
//! and the thumbnails the records name.

use std::sync::{Arc, Mutex};

use bunkerli_crypto::Result;
use bunkerli_store::Store;
use serde_json::Value;

use crate::projections::photo_projection_prefix;
use crate::flag;

pub use crate::{INDEX_NAME, PHOTOS_FOLDER, THUMBS_FOLDER};

/// The main library: the vault's `Photos` folder itself.
pub fn library_path() -> Vec<String> {
    vec![PHOTOS_FOLDER.into()]
}

pub fn index_path() -> Vec<String> {
    vec![PHOTOS_FOLDER.into(), INDEX_NAME.into()]
}

/// One photo or video as the grid shows it: the original's listing row, plus what its record in
/// the library's photo index says (`Photo` in `photo.dart`).
#[derive(Clone, Debug, PartialEq)]
pub struct PhotoItem {
    /// What tells this photo from every other: the original's item id (its name for a file from
    /// before ids).
    pub key: String,
    /// The record's key, when the photo has a record.
    pub record_key: Option<String>,
    pub name: String,
    pub original_hash: String,
    pub size: Option<i64>,
    /// When it was taken, in Unix milliseconds; none for a file with no record.
    pub captured_ms: Option<i64>,
    /// The clock and calendar it was taken by, as UTC-labelled milliseconds.
    pub wall_ms: Option<i64>,
    /// The thumbnail file's content hash (hex), while it is known.
    pub thumb: Option<String>,
    pub flags: i64,
    pub favourite: bool,
    pub is_live: bool,
    pub stack: Option<String>,
}

fn item_of(key: &str, payload: &str, record: Option<&str>) -> Option<PhotoItem> {
    let entry: Value = serde_json::from_str(payload).ok()?;
    let record: Option<Value> = record.and_then(|r| serde_json::from_str(r).ok());
    let flags = record.as_ref().and_then(|r| r["flags"].as_i64()).unwrap_or(0);
    let record_key = record.as_ref().and_then(|r| r["key"].as_str()).map(String::from);
    let captured_ms = record_key.as_deref().map(crate::captured_ms_of_key);
    let wall_ms = captured_ms.map(|ms| crate::wall_ms_of(ms, flags & flag::WALL_CLOCK != 0));
    Some(PhotoItem {
        key: key.to_string(),
        record_key,
        name: entry["name"].as_str()?.to_string(),
        original_hash: entry["hash"].as_str()?.to_string(),
        size: entry["size"].as_i64(),
        captured_ms,
        wall_ms,
        thumb: record.as_ref().and_then(|r| r["thumb"].as_str()).map(String::from),
        flags,
        favourite: flags & flag::FAVOURITE != 0,
        is_live: flags & flag::LIVE != 0,
        stack: record.as_ref().and_then(|r| r["stack"].as_str()).filter(|s| !s.is_empty()).map(String::from),
    })
}

/// A library read through the store's projections.
pub struct Library {
    store: Store,
    root: Vec<String>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// Every photo of the timeline, newest first, a stack as its primary.
    timeline: Arc<Vec<PhotoItem>>,
    favourites: Arc<Vec<PhotoItem>>,
    favourites_only: bool,
}

impl Library {
    pub fn new(store: Store) -> Library {
        Library { store, root: library_path(), state: Mutex::new(State::default()) }
    }

    fn read(&self, table: &str, join: &str) -> Result<Vec<PhotoItem>> {
        let prefix = photo_projection_prefix(&self.root);
        let lib = self.root.join("/");
        let sql = format!(
            "SELECT o.item_key, o.payload, r.record FROM {table} o {join} JOIN p_photo_records_items r ON r.key = o.item_key WHERE o.lib = ?1 ORDER BY o.sort_key, o.item_key"
        );
        self.store.read(|db| {
            let mut stmt = db.prepare(&sql)?;
            let rows = stmt.query_map([&lib], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?)))?;
            let mut out = Vec::new();
            for row in rows {
                let (key, payload, record) = row?;
                if let Some(item) = item_of(key.strip_prefix(&prefix).unwrap_or(&key), &payload, record.as_deref()) {
                    out.push(item);
                }
            }
            Ok(out)
        })
    }

    /// Reads the library again from the projections. Returns whether the photos changed.
    pub fn reload(&self) -> Result<bool> {
        let timeline = self.read("p_photo_timeline_order", "LEFT")?;
        let favourites = self.read("p_photo_timeline_favorites", "")?;
        let mut state = self.state.lock().unwrap();
        let changed = *state.timeline != timeline || *state.favourites != favourites;
        if changed {
            state.timeline = Arc::new(timeline);
            state.favourites = Arc::new(favourites);
        }
        Ok(changed)
    }

    /// Shows only the favourites (or everything again). Returns whether what is shown changed.
    pub fn set_favourites_only(&self, only: bool) -> bool {
        let mut state = self.state.lock().unwrap();
        let changed = state.favourites_only != only;
        state.favourites_only = only;
        changed
    }

    fn shown(&self) -> Arc<Vec<PhotoItem>> {
        let state = self.state.lock().unwrap();
        if state.favourites_only { state.favourites.clone() } else { state.timeline.clone() }
    }

    pub fn count(&self) -> usize {
        self.shown().len()
    }

    pub fn window(&self, start: usize, len: usize) -> Vec<PhotoItem> {
        self.shown().iter().skip(start).take(len).cloned().collect()
    }

    pub fn item(&self, index: usize) -> Option<PhotoItem> {
        self.shown().get(index).cloned()
    }
}

pub use bunkerli_app::loader::ThumbnailStore;

/// Sets or clears flag bits of photo records. The change is in the local head, and in the photos
/// shown, as soon as this returns; it reaches the server in the background.
pub fn flag_photos(app: &bunkerli_app::vault::VaultApp, keys: &[String], bits: u64, on: bool) -> Result<()> {
    let ops: Vec<Value> = keys.iter().map(|k| serde_json::json!({"op": "flag", "key": k, "bits": bits, "on": on})).collect();
    app.edit_index(&index_path(), ops)
}
