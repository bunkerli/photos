//! A photo's record in a library's photo index and the edits that change it (`photo_record.dart`,
//! `dupe_record.dart`, `faces.dart`, `semantic_vector.dart`).

use serde_json::{Value, json};

use super::flag;
use super::{MAX_TIME, captured_ms_of_key, record_id_of_key};

pub const SEMANTIC_INDEX_NAME: &str = ".search.v1";
pub const FACES_INDEX_NAME: &str = ".faces.v1";
pub const PEOPLE_INDEX_NAME: &str = ".people.v1";

#[derive(Clone, Debug, PartialEq)]
pub struct PhotoRecord {
    pub key: String,
    pub flags: i64,
    /// The thumbnail file's content hash; none while it is still uploading.
    pub thumb: Option<String>,
    pub lat_e4: Option<i64>,
    pub lon_e4: Option<i64>,
    /// The stack it belongs to: photos sharing it are shown as one.
    pub stack: Option<String>,
}

impl PhotoRecord {
    pub fn new(key: &str) -> PhotoRecord {
        PhotoRecord { key: key.into(), flags: 0, thumb: None, lat_e4: None, lon_e4: None, stack: None }
    }

    pub fn id(&self) -> &str {
        record_id_of_key(&self.key)
    }

    pub fn captured_ms(&self) -> i64 {
        captured_ms_of_key(&self.key)
    }

    pub fn has(&self, flag: i64) -> bool {
        self.flags & flag != 0
    }

    pub fn quarter_turns(&self) -> i64 {
        (if self.has(flag::ROTATE1) { 1 } else { 0 }) + (if self.has(flag::ROTATE2) { 2 } else { 0 })
    }

    pub fn latitude(&self) -> Option<f64> {
        self.lat_e4.map(|v| v as f64 / 10000.0)
    }

    pub fn longitude(&self) -> Option<f64> {
        self.lon_e4.map(|v| v as f64 / 10000.0)
    }

    pub fn thumb_name(&self) -> String {
        thumb_file_name_for(self.id())
    }

    pub fn location(&self) -> Option<[i64; 2]> {
        Some([self.lat_e4?, self.lon_e4?])
    }

    pub fn from_json(json: &Value) -> Option<PhotoRecord> {
        let loc = json["loc"].as_array();
        Some(PhotoRecord {
            key: json["key"].as_str()?.to_string(),
            flags: json["flags"].as_i64().unwrap_or(0),
            thumb: json["thumb"].as_str().map(String::from),
            lat_e4: loc.and_then(|l| l.first()).and_then(Value::as_i64),
            lon_e4: loc.and_then(|l| l.get(1)).and_then(Value::as_i64),
            stack: json["stack"].as_str().map(String::from),
        })
    }
}

/// `<13-digit (9999999999999 - capture ms)>/<item id>`: key order is newest first.
pub fn photo_record_key(captured_ms: i64, id: &str) -> String {
    format!("{:013}/{id}", MAX_TIME - captured_ms.clamp(0, MAX_TIME))
}

/// Degrees as the record keeps them: 1e-4 degrees, about 11 m.
pub fn to_e4(degrees: f64) -> i64 {
    (degrees * 10000.0).round() as i64
}

/// The name of a thumbnail made since the index, in `<library>/.thumbs`.
pub fn thumb_file_name_for(id: &str) -> String {
    format!("{id}.thumb")
}

/// Adds `record` unless the index already has its key. `thumb_path` names the thumbnail file
/// queued with it, whose hash is filled in when the edit is committed.
pub fn create_record_op(record: &PhotoRecord, thumb_path: Option<&[String]>) -> Value {
    let mut r = serde_json::Map::new();
    r.insert("key".into(), json!(record.key));
    if record.flags != 0 {
        r.insert("flags".into(), json!(record.flags));
    }
    if let Some(path) = thumb_path {
        r.insert("thumb".into(), json!({"path": path}));
    } else if let Some(t) = &record.thumb {
        r.insert("thumb".into(), json!(t));
    }
    if let Some(loc) = record.location() {
        r.insert("loc".into(), json!(loc));
    }
    if let Some(stack) = &record.stack {
        r.insert("stack".into(), json!(stack));
    }
    json!({"op": "create", "record": r})
}

pub fn flag_op(key: &str, bits: i64, on: bool) -> Value {
    json!({"op": "flag", "key": key, "bits": bits, "on": on})
}

/// The edits that make `key`'s record show `turns` quarter turns clockwise.
pub fn rotate_ops(key: &str, turns: i64) -> Vec<Value> {
    vec![flag_op(key, flag::ROTATE1, turns & 1 != 0), flag_op(key, flag::ROTATE2, turns & 2 != 0)]
}

/// Changes one field from `from`, the value this device saw, to `to`. If another device changed
/// it meanwhile, `to` still wins and the clash is reported.
/// A `set` edit, timed now: the time decides which value is shown when another device set the
/// field too.
pub fn set_field_op(key: &str, field: &str, from: Value, to: Value) -> Value {
    json!({"op": "set", "key": key, "field": field, "from": from, "to": to, "at": bunkerli_core::tree::photo_index::now_ms()})
}

/// A `resolve` edit: `keep` becomes the field's value and its unresolved values are cleared.
pub fn resolve_field_op(key: &str, field: &str, keep: Value) -> Value {
    json!({"op": "resolve", "key": key, "field": field, "keep": keep, "at": bunkerli_core::tree::photo_index::now_ms()})
}

/// The edits that give `existing` what `incoming`, a record of the same photo from elsewhere, has
/// and it lacks: the favourite, a location and a stack. Nothing it already has is changed.
pub fn fill_record_ops(existing: &PhotoRecord, incoming: &PhotoRecord) -> Vec<Value> {
    let key = &existing.key;
    let mut ops = Vec::new();
    if incoming.has(flag::FAVOURITE) && !existing.has(flag::FAVOURITE) {
        ops.push(flag_op(key, flag::FAVOURITE, true));
    }
    if let (None, Some(loc)) = (existing.location(), incoming.location()) {
        ops.push(set_field_op(key, "loc", Value::Null, json!(loc)));
    }
    if let (None, Some(stack)) = (&existing.stack, &incoming.stack) {
        ops.push(set_field_op(key, "stack", Value::Null, json!(stack)));
        if incoming.has(flag::STACK_PRIMARY) {
            ops.push(flag_op(key, flag::STACK_PRIMARY, true));
        }
    }
    ops
}

pub fn delete_record_op(key: &str) -> Value {
    json!({"op": "delete", "key": key})
}

pub fn delete_dupe_op(id: &str) -> Value {
    json!({"op": "delete", "key": id})
}

pub fn delete_semantic_op(key: &str) -> Value {
    json!({"op": "delete", "key": key})
}

pub fn delete_faces_op(key: &str) -> Value {
    json!({"op": "delete", "key": key})
}

pub fn create_faces_op(key: &str, payload: &[u8]) -> Value {
    json!({"op": "create", "record": {"key": key, "faces": hex::encode(payload)}})
}

/// `op` applied to `current` on this device, for showing a queued edit before it syncs. Mirrors
/// `apply_ops` in the core, which is what counts.
pub fn apply_record_op(current: Option<PhotoRecord>, op: &Value) -> Option<PhotoRecord> {
    match op["op"].as_str() {
        Some("create") => current.or_else(|| PhotoRecord::from_json(&op["record"])),
        Some("delete") => None,
        Some("flag") => {
            let mut c = current?;
            let bits = op["bits"].as_i64().unwrap_or(0);
            c.flags = if op["on"].as_bool() == Some(true) { c.flags | bits } else { c.flags & !bits };
            Some(c)
        }
        Some(kind @ ("set" | "resolve")) => {
            let mut c = current?;
            let to = if kind == "set" { &op["to"] } else { &op["keep"] };
            match op["field"].as_str() {
                Some("thumb") => c.thumb = to.as_str().map(String::from),
                Some("loc") => {
                    let loc = to.as_array();
                    c.lat_e4 = loc.and_then(|l| l.first()).and_then(Value::as_i64);
                    c.lon_e4 = loc.and_then(|l| l.get(1)).and_then(Value::as_i64);
                }
                Some("stack") => c.stack = to.as_str().map(String::from),
                _ => {}
            }
            Some(c)
        }
        _ => current,
    }
}

pub fn create_dupe_op(id: &str, hash: Option<&str>, width: Option<i64>, height: Option<i64>) -> Value {
    let mut r = serde_json::Map::new();
    r.insert("key".into(), json!(id));
    if let Some(h) = hash {
        r.insert("phash".into(), json!(h));
    }
    if let Some(w) = width {
        r.insert("w".into(), json!(w));
    }
    if let Some(h) = height {
        r.insert("h".into(), json!(h));
    }
    json!({"op": "create", "record": r})
}
