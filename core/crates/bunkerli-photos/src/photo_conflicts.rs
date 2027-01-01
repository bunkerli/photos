//! Photos two devices changed apart that still have unresolved values (features.md "Conflicting
//! edits of a photo's details"). A photo is one unit: its record, its original and its sidecar.
//! A projection keeps a row per part that has something unresolved; the Sync screen reads them
//! joined into one entry per photo, and each detail is resolved on its own.

use std::collections::BTreeMap;

use bunkerli_app::files::IndexEdits;
use bunkerli_app::kinds::{edit_records, resolve_conflict};
use bunkerli_app::layout::is_mirror_photo_path;
use bunkerli_app::uploads::{UploadOptions, UploadRequest};
use bunkerli_app::vault::VaultApp;
use bunkerli_core::conflict::sidecar::{property, quarter_turns, sidecar_of, with_property};
use bunkerli_core::tree::node::TreeEntry;
use bunkerli_core::tree::photo_index::field;
use bunkerli_core::xml::{Document, Node};
use bunkerli_store::projections::kinds::KeyedProjection;
use bunkerli_store::projections::{ProjectionSource, SourceItem};
use bunkerli_store::{Dep, Error, KeyRange, Result, Store, Subscription};
use rusqlite::types::Value as Sql;
use serde_json::Value;

use crate::library::futures_block;
use crate::model::{LibraryRef, meta_name_for};
use crate::record::{resolve_field_op, rotate_ops};
use crate::sidecars::read_sidecar_xml;
use crate::{INDEX_NAME, PHOTOS_FOLDER};

pub const PHOTO_CONFLICTS_TABLE: &str = "p_photo_conflicts_items";

/// What part of a photo a row is about.
const RECORD: &str = "record";
const IMAGE: &str = "image";
const SIDECAR: &str = "sidecar";

/// A row per part of a photo with unresolved values: its record, its original, or a sidecar
/// that could not be merged per property.
pub struct PhotoConflicts;

fn part(item: &SourceItem) -> Option<(String, String, &'static str)> {
    match item {
        SourceItem::Record { index, record } => {
            let has = index.last().map(String::as_str) == Some(INDEX_NAME) && record["conflicts"].as_object().is_some_and(|c| !c.is_empty());
            let key = record["key"].as_str()?;
            has.then(|| (index[..index.len() - 1].join("/"), key.rsplit('/').next().unwrap_or(key).to_string(), RECORD))
        }
        SourceItem::Entry { path, entry } => {
            if entry["type"] != "file" || entry["conflicts"].as_array().is_none_or(|c| c.is_empty()) {
                return None;
            }
            if is_mirror_photo_path(path) {
                return Some((path[..path.len() - 1].join("/"), entry["id"].as_str()?.to_string(), IMAGE));
            }
            let (library, id) = sidecar_of(path)?;
            Some((library.join("/"), id, SIDECAR))
        }
    }
}

impl KeyedProjection for PhotoConflicts {
    fn name(&self) -> &str {
        "photo_conflicts"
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
        vec![("lib", "TEXT NOT NULL"), ("id", "TEXT NOT NULL"), ("part", "TEXT NOT NULL"), ("item", "TEXT NOT NULL")]
    }
    fn key(&self, item: &SourceItem) -> Option<String> {
        part(item).map(|(lib, id, kind)| format!("{lib}\0{id}\0{kind}"))
    }
    fn row(&self, item: &SourceItem) -> Option<Vec<Sql>> {
        let (lib, id, kind) = part(item)?;
        Some(vec![Sql::Text(lib), Sql::Text(id), Sql::Text(kind.into()), Sql::Text(serde_json::to_string(item).ok()?)])
    }
}

/// One photo with something unresolved: its library folder, its id, and the parts concerned.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PhotoConflict {
    pub library: Vec<String>,
    pub id: String,
    /// The record as `record_to_json` writes it (`conflicts`: per field, the shown value and the others).
    pub record: Option<Value>,
    pub image: Option<(Vec<String>, TreeEntry)>,
    pub sidecar: Option<(Vec<String>, TreeEntry)>,
}

/// Every photo with something unresolved, by library and id.
pub fn photo_conflicts(store: &Store) -> Result<Vec<PhotoConflict>> {
    let rows: Vec<(String, String, String, String)> = store.read(|db| {
        let mut q = db.prepare(&format!("SELECT lib, id, part, item FROM {PHOTO_CONFLICTS_TABLE} ORDER BY key"))?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    })?;
    let mut photos: BTreeMap<(String, String), PhotoConflict> = BTreeMap::new();
    for (lib, id, kind, item) in rows {
        let Ok(item) = serde_json::from_str::<SourceItem>(&item) else { continue };
        let photo = photos.entry((lib.clone(), id.clone())).or_insert_with(|| PhotoConflict {
            library: lib.split('/').map(String::from).collect(),
            id,
            ..Default::default()
        });
        match item {
            SourceItem::Record { record, .. } => photo.record = Some(record),
            SourceItem::Entry { path, entry } => {
                let Ok(entry) = serde_json::from_value::<TreeEntry>(entry) else { continue };
                if kind == IMAGE { photo.image = Some((path, entry)) } else { photo.sidecar = Some((path, entry)) }
            }
        }
    }
    Ok(photos.into_values().collect())
}

pub fn watch_photo_conflicts(store: &Store, changed: impl Fn() + Send + Sync + 'static) -> Subscription {
    store.subscribe(vec![Dep::Table { table: PHOTO_CONFLICTS_TABLE.into(), range: KeyRange::all() }], changed)
}

/// One value of a detail two devices set apart.
#[derive(Clone, Debug, PartialEq)]
pub struct ConflictValue {
    /// What [resolve] takes to keep it: the value as JSON for a record field, the property as
    /// written (JSON text, `null` for none) for a sidecar property, a content hash for a file.
    pub value: String,
    /// Words for it where there are any (a description, tags, a rating, a rotation).
    pub label: Option<String>,
    /// For a location: where, in degrees.
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    /// For a file version: its size.
    pub size: Option<u64>,
    /// When it was set or saved, Unix ms.
    pub at: Option<i64>,
    pub shown: bool,
}

/// One detail of a photo with unresolved values: `loc`, `stack`, `description`, `rating`, `tags`,
/// `rotation`, `image` or `sidecar` (a sidecar that could not be merged per property), the shown
/// value first, then the others newest first.
#[derive(Clone, Debug, PartialEq)]
pub struct DetailConflict {
    pub field: String,
    pub values: Vec<ConflictValue>,
}

/// A photo as the Sync screen lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct PhotoConflictView {
    pub library: Vec<String>,
    pub id: String,
    pub captured_ms: Option<i64>,
    /// The original's name, when its entry is listed.
    pub name: Option<String>,
    pub details: Vec<DetailConflict>,
}

fn library_ref(library: &[String]) -> LibraryRef {
    LibraryRef { id: library.join("/"), name: library.last().cloned().unwrap_or_default(), root: library.to_vec() }
}

/// Words for a sidecar property as written: the text of its list items (the first one for a
/// description), else its own text.
fn property_label(number: u64, xml: &str) -> Option<String> {
    let doc = Document::parse(xml)?;
    let Some(Node::Element(e)) = doc.nodes.first() else { return None };
    let mut inner = Vec::new();
    e.descendants(&mut inner);
    let items: Vec<String> = inner.iter().filter(|c| c.name == "rdf:li").map(|c| c.text().trim().to_string()).filter(|t| !t.is_empty()).collect();
    let text = match number {
        field::DESCRIPTION => items.into_iter().next(),
        _ if !items.is_empty() => Some(items.join(", ")),
        _ => Some(e.text().trim().to_string()).filter(|t| !t.is_empty()),
    }?;
    Some(if number == field::ROTATION { format!("{text}°") } else { text })
}

fn sidecar_name(number: u64) -> Option<&'static str> {
    field::SIDECAR.iter().find(|(n, _)| *n == number).map(|(_, name)| *name)
}

fn number_of(field_name: &str) -> Option<u64> {
    bunkerli_core::tree::photo_index::SIDECAR_FIELD_NAMES.iter().find(|(n, _)| *n == field_name).map(|(_, v)| *v)
}

fn newest_first(values: &mut [ConflictValue]) {
    values.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.value.cmp(&a.value)));
}

fn file_detail(field: &str, entry: &TreeEntry) -> DetailConflict {
    let version = |hash: &str, size, modified: Option<u64>, shown| ConflictValue {
        value: hash.to_string(),
        label: None,
        latitude: None,
        longitude: None,
        size,
        at: modified.map(|m| m as i64),
        shown,
    };
    let mut others: Vec<ConflictValue> = entry.conflicts.iter().map(|v| version(&v.hash, v.size, v.modified, false)).collect();
    newest_first(&mut others);
    DetailConflict { field: field.into(), values: std::iter::once(version(&entry.hash, entry.size, entry.modified, true)).chain(others).collect() }
}

impl PhotoConflict {
    /// What the Sync screen shows of this photo. A sidecar property's shown value is read from
    /// the sidecar, so this may read a file.
    pub fn view(&self, app: &VaultApp) -> PhotoConflictView {
        let mut details = Vec::new();
        let mut captured_ms = None;
        if let Some(record) = &self.record {
            let key = record["key"].as_str().unwrap_or_default();
            let wall = record["flags"].as_i64().unwrap_or(0) & crate::flag::WALL_CLOCK != 0;
            captured_ms = Some(crate::wall_ms_of(crate::captured_ms_of_key(key), wall));
            let sidecar = std::cell::OnceCell::new();
            let read_sidecar = || sidecar.get_or_init(|| read_sidecar_xml(app, &library_ref(&self.library), &self.id).ok().flatten()).clone();
            for (name, f) in record["conflicts"].as_object().into_iter().flatten() {
                let value = |v: &Value, shown: bool| {
                    let raw = &v["value"];
                    let degrees = |i: usize| raw.as_array().and_then(|a| a.get(i)).and_then(Value::as_i64).map(|n| n as f64 / 1e4);
                    let label = number_of(name).and_then(|n| raw.as_str().and_then(|x| property_label(n, x)));
                    ConflictValue { value: raw.to_string(), label, latitude: degrees(0), longitude: degrees(1), size: None, at: v["at"].as_i64(), shown }
                };
                let shown = match number_of(name).and_then(sidecar_name) {
                    Some(property_name) => {
                        let xml = read_sidecar().and_then(|x| property(&x, property_name));
                        value(&serde_json::json!({ "value": xml }), true)
                    }
                    None => value(&f["shown"], true),
                };
                let mut others: Vec<ConflictValue> = f["others"].as_array().into_iter().flatten().map(|v| value(v, false)).collect();
                newest_first(&mut others);
                others.retain(|o| o.value != shown.value);
                details.push(DetailConflict { field: name.clone(), values: std::iter::once(shown).chain(others).collect() });
            }
        }
        if let Some((_, entry)) = &self.image {
            details.push(file_detail(IMAGE, entry));
        }
        if let Some((_, entry)) = &self.sidecar {
            details.push(file_detail(SIDECAR, entry));
        }
        PhotoConflictView { library: self.library.clone(), id: self.id.clone(), captured_ms, name: self.image.as_ref().map(|(_, e)| e.name.clone()), details }
    }
}

/// Every photo with something unresolved, as the Sync screen shows it.
pub fn photo_conflict_views(app: &VaultApp) -> Result<Vec<PhotoConflictView>> {
    Ok(photo_conflicts(&app.store)?.iter().map(|c| c.view(app)).collect())
}

fn stale() -> Error {
    Error::Format("the photo's values changed since they were shown".into())
}

/// Keeps `value` (one of the listed values, as listed) for detail `field` of photo `id` in
/// `library`, as one operation. `seen` is the detail's values as shown: if it has others now,
/// nothing is done.
pub fn resolve(app: &VaultApp, library: &[String], id: &str, field: &str, value: &str, seen: &[String]) -> Result<()> {
    let photo = photo_conflicts(&app.store)?.into_iter().find(|c| c.library == library && c.id == id).ok_or_else(stale)?;
    let detail = photo.view(app).details.into_iter().find(|d| d.field == field).ok_or_else(stale)?;
    let mut now: Vec<&str> = detail.values.iter().map(|v| v.value.as_str()).collect();
    let mut seen: Vec<&str> = seen.iter().map(String::as_str).collect();
    now.sort_unstable();
    seen.sort_unstable();
    if now != seen || !now.contains(&value) {
        return Err(stale());
    }
    log::info!("resolving {field} of photo {id}");
    let index: Vec<String> = library.iter().cloned().chain([INDEX_NAME.to_string()]).collect();
    let key = || photo.record.as_ref().and_then(|r| r["key"].as_str()).map(String::from).ok_or_else(stale);
    let json = || serde_json::from_str::<Value>(value).map_err(|e| Error::Format(e.to_string()));
    match field {
        IMAGE | SIDECAR => {
            let (path, entry) = if field == IMAGE { photo.image } else { photo.sidecar }.ok_or_else(stale)?;
            let expected = serde_json::to_value(&entry).map_err(|e| Error::Format(e.to_string()))?;
            app.queue.start(&resolve_conflict(path, Some(value.to_string()), expected), None)?;
        }
        _ => match number_of(field).and_then(sidecar_name) {
            None => {
                app.queue.start(&edit_records(index, vec![resolve_field_op(&key()?, field, json()?)]), None)?;
            }
            Some(property_name) => {
                let xml = read_sidecar_xml(app, &library_ref(library), id)?.ok_or_else(stale)?;
                let keep = json()?;
                let patched = with_property(&xml, property_name, keep.as_str()).ok_or_else(stale)?;
                let name = meta_name_for(id);
                let temp = std::env::temp_dir().join(format!("bunkerli-resolve-{}-{name}", bunkerli_core::vault::random_id()));
                std::fs::write(&temp, patched)?;
                let upload = UploadRequest { parent_path: library_ref(library).meta(), name, local_source_path: temp.to_string_lossy().into_owned() };
                let mut ops = vec![resolve_field_op(&key()?, field, keep.clone())];
                if number_of(field) == Some(field::ROTATION) {
                    let turns = quarter_turns(keep.as_str()).ok_or_else(stale)?;
                    ops.extend(rotate_ops(&key()?, turns as i64));
                }
                let edits = IndexEdits { index_path: index, ops };
                let done = futures_block(app.add_uploads(&[upload], UploadOptions { index_edits: vec![edits], ..Default::default() }, None));
                let _ = std::fs::remove_file(&temp);
                done?;
            }
        },
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidecar_properties_read_as_words() {
        let description = r#"<dc:description><rdf:Alt><rdf:li xml:lang="x-default">Beach</rdf:li></rdf:Alt></dc:description>"#;
        let tags = "<dc:subject><rdf:Bag><rdf:li>sea</rdf:li><rdf:li>sun</rdf:li></rdf:Bag></dc:subject>";
        assert_eq!(property_label(field::DESCRIPTION, description).as_deref(), Some("Beach"));
        assert_eq!(property_label(field::TAGS, tags).as_deref(), Some("sea, sun"));
        assert_eq!(property_label(field::RATING, "<xmp:Rating>4</xmp:Rating>").as_deref(), Some("4"));
        assert_eq!(property_label(field::ROTATION, "<bunkerli:Rotation>90</bunkerli:Rotation>").as_deref(), Some("90°"));
    }
}
