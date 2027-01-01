//! `photos.v1`: one record per photo of a library, kept in a prolly tree written in canonical
//! CBOR (see `cbor.rs`) and stored in the vault tree as an entry of kind `index` named
//! [`INDEX_NAME`] in the library's folder, so it is committed, versioned and merged with
//! everything else. Spec: features.md, "Photo index".
//!
//! A record's key is `<13-digit (9999999999999 - capture ms)>/<item id of the original>`, so key
//! order is newest first. Its value is a map of numbered fields; numbers are never reused and
//! fields a reader does not know are kept as they are.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

use serde_json::{Value as Json, json};

use super::dir_tree::{DecodedNode, DiffEntry, Leaf, PointerRef, cbor_decode_node, cbor_decode_pointers, cbor_node, cbor_pointers};
use crate::cbor::Value;
use crate::error::{Error, Result};

pub const INDEX_NAME: &str = ".photos.v1";
/// The duplicates index: same record format and key, fields [`field::PHASH`] to [`field::APART`]
/// and [`field::FORMAT`] to [`field::HEADER`].
pub const DUPES_INDEX_NAME: &str = ".dupes.v1";
/// The semantic search index: same record format and key as the photo index, fields
/// [`field::THUMB`] (the thumbnail the vector was made from) and [`field::VECTOR`]. The model is
/// part of the name, so a different model is a new index.
pub const SEARCH_INDEX_NAME: &str = ".search.v1";
/// The faces index: same record format and key as the photo index, field [`field::FACES`]. The
/// payload is the app's face file for the photo (every face found in it and who it was matched to).
pub const FACES_INDEX_NAME: &str = ".faces.v1";
/// The people index: one record per person, keyed by the person's id, fields
/// [`field::PERSON_NAME`] to [`field::PERSON_CLUSTER`]. Each field is set on its own with its
/// time, so two devices changing different things about one person never undo each other.
pub const PEOPLE_INDEX_NAME: &str = ".people.v1";

const MAX_TIME: u64 = 9_999_999_999_999;
const MAX_VECTOR_BYTES: usize = 4096;
const MAX_FACES_BYTES: usize = 262_144;
const MAX_PERSON_BYTES: usize = 65_536;

pub mod field {
    /// Bit flags, see [`super::flag`].
    pub const FLAGS: u64 = 1;
    /// The thumbnail file's content hash (32 bytes).
    pub const THUMB: u64 = 2;
    /// Where it was taken: `[latitude, longitude]` in 1e-4 degrees.
    pub const LOCATION: u64 = 3;
    // 4 is retired (a thumbnail name of the removed pre-index layout); records may still carry it and it is kept untouched.
    /// The stack it belongs to (text, opaque): photos sharing it are shown as one.
    pub const STACK: u64 = 5;
    /// Only in the duplicates index: the perceptual hash (see `phash.rs`) of the thumbnail.
    pub const PHASH: u64 = 6;
    /// Only in the duplicates index: the original's size in pixels, when known.
    pub const WIDTH: u64 = 7;
    pub const HEIGHT: u64 = 8;
    /// Only in the duplicates index: the photos kept apart by a person share this id (text), so
    /// they are never offered as duplicates of one another.
    pub const APART: u64 = 9;
    /// Only in the duplicates index: what the start of the original says about how it was stored,
    /// read together with its size. The format, as a stable key ("jpeg", "heic", "raw", ...).
    pub const FORMAT: u64 = 14;
    /// Only in the duplicates index: the JPEG quality its quantisation tables correspond to.
    pub const JPEG_QUALITY: u64 = 15;
    /// Only in the duplicates index: 1 when its metadata names the camera, 0 when not.
    pub const CAMERA: u64 = 16;
    /// Only in the duplicates index: the software tag of its metadata (text, as written).
    pub const SOFTWARE: u64 = 17;
    /// Only in the duplicates index: which reading of the start of the original the fields above
    /// come from, so a record read by an older one is read again.
    pub const HEADER: u64 = 18;
    /// Only in the search index: the photo's semantic vector, as the app encodes it (bytes).
    pub const VECTOR: u64 = 10;
    /// Only in the faces index: the photo's face file as the app encodes it (bytes).
    pub const FACES: u64 = 11;
    /// When each field was last set: a map field number → Unix ms.
    pub const TIMES: u64 = 12;
    /// Values that lost to the shown one and are not resolved: a map field number → list of
    /// `[value or null, ms]` (features.md "Conflicting edits of a photo's details").
    pub const CONFLICTS: u64 = 13;
    /// Only in the people index: the person's name (text).
    pub const PERSON_NAME: u64 = 20;
    /// Only in the people index: 1 hidden, 2 shown on purpose; absent, the appearance threshold decides.
    pub const PERSON_VISIBILITY: u64 = 21;
    /// Only in the people index: the id of the person this one was merged into (text).
    pub const PERSON_INTO: u64 = 22;
    /// Only in the people index: the cover someone chose, as the app encodes it (bytes).
    pub const PERSON_COVER: u64 = 23;
    /// Only in the people index: the embedder the person's faces came from (text).
    pub const PERSON_MODEL: u64 = 24;
    /// Only in the people index: what matching keeps (centroid, face count, best face), as the
    /// app encodes it (bytes).
    pub const PERSON_CLUSTER: u64 = 25;
    /// The fields a person sets, whose losing values are kept as conflicts; any other field is
    /// derived from the photo and the loser is dropped.
    pub const USER: [u64; 2] = [LOCATION, STACK];
    /// Sidecar properties whose clashes are kept here, under these numbers, as the losing
    /// property's XML (`Text`). They never hold a value in the record: the sidecar has it.
    pub const DESCRIPTION: u64 = 100;
    pub const RATING: u64 = 101;
    pub const TAGS: u64 = 102;
    pub const ROTATION: u64 = 103;
    pub const SIDECAR: [(u64, &str); 4] = [(DESCRIPTION, "dc:description"), (RATING, "xmp:Rating"), (TAGS, "dc:subject"), (ROTATION, "bunkerli:Rotation")];

    pub fn is_sidecar(number: u64) -> bool {
        SIDECAR.iter().any(|(n, _)| *n == number)
    }
}

pub mod flag {
    pub const FAVOURITE: u64 = 1;
    pub const LIVE: u64 = 2;
    pub const XMP: u64 = 4;
    /// The capture time is the local wall clock read as UTC, not an instant.
    pub const WALL_CLOCK: u64 = 8;
    /// The location has been looked for, whether or not one was found.
    pub const GEO_CHECKED: u64 = 16;
    /// The stack has been looked for in the sidecar, whether or not it has one.
    pub const STACK_CHECKED: u64 = 32;
    /// The photo its stack shows.
    pub const STACK_PRIMARY: u64 = 64;
    /// Quarter turns clockwise the photo is shown rotated, as a two-bit number (0 to 3).
    pub const ROTATE1: u64 = 128;
    pub const ROTATE2: u64 = 256;
    pub const ROTATION: u64 = ROTATE1 | ROTATE2;
    /// The original has a gain map or an HDR transfer curve. Only meaningful with `HDR_CHECKED`.
    pub const HDR: u64 = 512;
    /// The original has been looked at for HDR, whether or not it is.
    pub const HDR_CHECKED: u64 = 1024;
}

#[derive(Clone, Debug, PartialEq)]
pub struct PhotoRecord {
    pub key: String,
    pub fields: BTreeMap<u64, Value>,
}

pub fn record_key(captured_ms: u64, id: &str) -> String {
    format!("{:013}/{id}", MAX_TIME - captured_ms.min(MAX_TIME))
}

fn id_of(key: &str) -> &str {
    key.split_once('/').map_or(key, |(_, id)| id)
}

impl PhotoRecord {
    pub fn id(&self) -> &str {
        id_of(&self.key)
    }

    pub fn flags(&self) -> u64 {
        self.fields.get(&field::FLAGS).and_then(Value::as_u64).unwrap_or(0)
    }

    fn set(&mut self, number: u64, value: Option<Value>) {
        match value {
            Some(v) => self.fields.insert(number, v),
            None => self.fields.remove(&number),
        };
    }

    pub fn set_flags(&mut self, flags: u64) {
        self.set(field::FLAGS, (flags != 0).then_some(Value::Uint(flags)));
    }

    /// When each field was last set.
    pub fn times(&self) -> BTreeMap<u64, u64> {
        let Some(Value::Map(entries)) = self.fields.get(&field::TIMES) else { return BTreeMap::new() };
        entries.iter().filter_map(|(k, v)| Some((k.as_u64()?, v.as_u64()?))).collect()
    }

    pub fn set_times(&mut self, times: &BTreeMap<u64, u64>) {
        let map = (!times.is_empty()).then(|| Value::map(times.iter().map(|(k, v)| (Value::Uint(*k), Value::Uint(*v)))));
        self.set(field::TIMES, map);
    }

    /// The unresolved values of each field, as `(value, ms)`.
    pub fn conflicts(&self) -> BTreeMap<u64, Vec<(Option<Value>, u64)>> {
        let Some(Value::Map(entries)) = self.fields.get(&field::CONFLICTS) else { return BTreeMap::new() };
        let version = |v: &Value| match v {
            Value::Array(pair) if pair.len() == 2 => Some(((pair[0] != Value::Null).then(|| pair[0].clone()), pair[1].as_u64()?)),
            _ => None,
        };
        entries
            .iter()
            .filter_map(|(k, v)| match v {
                Value::Array(list) => Some((k.as_u64()?, list.iter().filter_map(version).collect())),
                _ => None,
            })
            .collect()
    }

    /// Stores `conflicts` canonically: each list sorted by the value's bytes, empty lists left out.
    pub fn set_conflicts(&mut self, conflicts: &BTreeMap<u64, Vec<(Option<Value>, u64)>>) {
        let entries: Vec<(Value, Value)> = conflicts
            .iter()
            .filter(|(_, list)| !list.is_empty())
            .map(|(k, list)| {
                let mut list = list.clone();
                list.sort_by_key(|(v, _)| value_bytes(v.as_ref()));
                let list = list.into_iter().map(|(v, t)| Value::Array(vec![v.unwrap_or(Value::Null), Value::Uint(t)])).collect();
                (Value::Uint(*k), Value::Array(list))
            })
            .collect();
        self.set(field::CONFLICTS, (!entries.is_empty()).then(|| Value::map(entries)));
    }

    fn to_cbor(&self) -> Value {
        Value::Map(self.fields.iter().map(|(k, v)| (Value::Uint(*k), v.clone())).collect())
    }

    fn from_cbor(key: String, value: Value) -> Result<PhotoRecord> {
        let Value::Map(entries) = value else { return Err(bad("a record is not a map")) };
        let mut fields = BTreeMap::new();
        for (k, v) in entries {
            let Value::Uint(number) = k else { return Err(bad("a field number is not an unsigned integer")) };
            fields.insert(number, v);
        }
        Ok(PhotoRecord { key, fields })
    }
}

fn bad(what: &str) -> Error {
    Error::Format(format!("photo index node: {what}"))
}

/// A field value's canonical bytes (none for no value), how values are ordered and compared.
pub fn value_bytes(v: Option<&Value>) -> Vec<u8> {
    v.map(crate::cbor::encode).unwrap_or_default()
}

fn hash_bytes(hash: &str) -> Result<Vec<u8>> {
    hex::decode(hash).ok().filter(|b| b.len() == 32).ok_or_else(|| bad("a child hash is not 32 bytes"))
}

impl Leaf for PhotoRecord {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.key)
    }

    fn name(&self) -> &str {
        &self.key
    }

    fn differs(&self, old: &Self) -> bool {
        self.fields != old.fields
    }

    fn encode_leaves(entries: &[&Self]) -> Result<Vec<u8>> {
        Ok(cbor_node(0, entries.iter().map(|r| Value::Array(vec![Value::Text(r.key.clone()), r.to_cbor()])).collect()))
    }

    fn encode_pointers(level: u32, pointers: &[PointerRef<'_>]) -> Result<Vec<u8>> {
        Ok(cbor_node(level, cbor_pointers(pointers)))
    }

    fn decode_node(hash: &str, bytes: &[u8]) -> Result<DecodedNode<Self>> {
        let (level, items) = cbor_decode_node(hash, bytes, "photo index")?;
        if level > 0 {
            return Ok(DecodedNode::Pointers(level, cbor_decode_pointers(items)?));
        }
        let records = items
            .into_iter()
            .map(|item| match item {
                Value::Array(pair) => match <[Value; 2]>::try_from(pair) {
                    Ok([Value::Text(key), value]) => PhotoRecord::from_cbor(key, value),
                    _ => Err(bad("a record is not [key, fields]")),
                },
                _ => Err(bad("a record is not [key, fields]")),
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(DecodedNode::Leaves(records))
    }
}

// ---- edits

/// One queued change to a record. [`PhotoOp::Set`] carries the value the device saw when the
/// change was made, which is how a change made elsewhere in the meantime is noticed.
#[derive(Clone, Debug)]
pub enum PhotoOp {
    /// Adds the record unless one with this key is already there.
    Create(PhotoRecord),
    /// `at`: when the change was made (Unix ms), kept as the field's time.
    Set { key: String, field: u64, from: Option<Value>, to: Option<Value>, at: Option<u64> },
    /// Turns flag bits on or off. Two devices can never disagree about a bit's change.
    Flag { key: String, bits: u64, on: bool },
    Delete { key: String },
    /// Settles a field's unresolved values: `keep` becomes the value and the list is cleared.
    Resolve { key: String, field: u64, keep: Option<Value>, at: Option<u64> },
}

impl PhotoOp {
    fn key(&self) -> &str {
        match self {
            PhotoOp::Create(r) => &r.key,
            PhotoOp::Set { key, .. } | PhotoOp::Flag { key, .. } | PhotoOp::Delete { key } | PhotoOp::Resolve { key, .. } => key,
        }
    }
}

/// A field that had been changed on the server since the device read it. The device's value
/// was applied anyway (the later sync wins); `theirs` is what it replaced.
#[derive(Clone, Debug, PartialEq)]
pub struct OpConflict {
    pub key: String,
    pub field: u64,
    pub theirs: Option<Value>,
    pub ours: Option<Value>,
}

#[derive(Default, Debug)]
pub struct EditOutcome {
    /// Changes to records that are not there any more (deleted elsewhere): a deletion wins over
    /// an edit of the photo's details.
    pub skipped: usize,
    pub conflicts: Vec<OpConflict>,
}

/// Applies `ops` in order. `load` reads a record as the server has it. Returns the records that
/// changed (`None`: removed), in key order.
pub fn apply_ops(
    ops: Vec<PhotoOp>,
    mut load: impl FnMut(&str) -> Result<Option<PhotoRecord>>,
) -> Result<(Vec<(String, Option<PhotoRecord>)>, EditOutcome)> {
    let mut original: HashMap<String, Option<PhotoRecord>> = HashMap::new();
    let mut current: HashMap<String, Option<PhotoRecord>> = HashMap::new();
    let mut outcome = EditOutcome::default();
    for op in ops {
        let key = op.key().to_string();
        if !current.contains_key(&key) {
            let loaded = load(&key)?;
            original.insert(key.clone(), loaded.clone());
            current.insert(key.clone(), loaded);
        }
        let slot = current.get_mut(&key).expect("loaded above");
        match op {
            PhotoOp::Create(record) => match slot {
                Some(_) => outcome.skipped += 1,
                None => *slot = Some(record),
            },
            PhotoOp::Delete { .. } => *slot = None,
            PhotoOp::Flag { bits, on, .. } => match slot {
                Some(r) => {
                    let flags = r.flags();
                    r.set_flags(if on { flags | bits } else { flags & !bits });
                }
                None => outcome.skipped += 1,
            },
            PhotoOp::Set { field, from, to, at, .. } => match slot {
                Some(r) => {
                    let now = r.fields.get(&field).cloned();
                    if now != to {
                        if now != from {
                            outcome.conflicts.push(OpConflict { key: key.clone(), field, theirs: now, ours: to.clone() });
                        }
                        r.set(field, to);
                        stamp(r, field, at);
                    }
                }
                None => outcome.skipped += 1,
            },
            PhotoOp::Resolve { field, keep, at, .. } => match slot {
                Some(r) if field::is_sidecar(field) => {
                    let mut conflicts = r.conflicts();
                    if conflicts.remove(&field).is_some() {
                        r.set_conflicts(&conflicts);
                        stamp(r, field, None);
                    }
                }
                Some(r) => {
                    let mut conflicts = r.conflicts();
                    if conflicts.remove(&field).is_some() || r.fields.get(&field) != keep.as_ref() {
                        r.set(field, keep);
                        r.set_conflicts(&conflicts);
                        stamp(r, field, at);
                    }
                }
                None => outcome.skipped += 1,
            },
        }
    }
    let mut changed: Vec<(String, Option<PhotoRecord>)> =
        current.into_iter().filter(|(k, v)| original.get(k) != Some(v)).collect();
    changed.sort_by(|a, b| a.0.cmp(&b.0));
    Ok((changed, outcome))
}

/// The field's time becomes `at`; a change without one leaves the field untimed.
fn stamp(r: &mut PhotoRecord, field: u64, at: Option<u64>) {
    let mut times = r.times();
    match at {
        Some(at) => times.insert(field, at),
        None => times.remove(&field),
    };
    r.set_times(&times);
}

// ---- merging

/// Each id's change on one side of a merge: the record as the common ancestor had it, and as
/// this side has it now. A capture-time edit moves a record to a new key, which a diff shows as
/// a removal and an addition; grouping by id joins them back into one change.
fn changes_by_id(diff: Vec<DiffEntry<PhotoRecord>>) -> HashMap<String, (Option<PhotoRecord>, Option<PhotoRecord>)> {
    let mut out: HashMap<String, (Option<PhotoRecord>, Option<PhotoRecord>)> = HashMap::new();
    for d in diff {
        let id = d.old.as_ref().or(d.new.as_ref()).expect("a diff entry has a side").id().to_string();
        let slot = out.entry(id).or_insert((None, None));
        if d.old.is_some() {
            slot.0 = d.old;
        }
        if d.new.is_some() {
            slot.1 = d.new;
        }
    }
    out
}

/// Three-way merge of one record both sides changed (`conflict::record`); a field both changed
/// keeps `base`'s value (the head that reached the server later) and counts as a conflict.
fn merge_record(ancestor: Option<&PhotoRecord>, base: &PhotoRecord, other: &PhotoRecord, conflicts: &mut usize) -> PhotoRecord {
    let a_key = ancestor.map(|a| a.key.as_str());
    let key = if Some(base.key.as_str()) == a_key { other.key.clone() } else { base.key.clone() };
    let (fields, clashes) = crate::conflict::record::merge_fields(ancestor, base, other);
    *conflicts += clashes.len();
    PhotoRecord { key, fields }
}

/// The edits that turn `base` into the merge of `base` and `other` since `ancestor`, and how
/// many fields conflicted. A record either side deleted stays deleted: a photo's record goes
/// only when the photo does, and an edit to its details does not bring the photo back.
pub fn merge_edits(
    base_diff: Vec<DiffEntry<PhotoRecord>>,
    other_diff: Vec<DiffEntry<PhotoRecord>>,
) -> (Vec<(String, Option<PhotoRecord>)>, usize) {
    let base_changes = changes_by_id(base_diff);
    let other_changes = changes_by_id(other_diff);
    let mut edits: BTreeMap<String, Option<PhotoRecord>> = BTreeMap::new();
    let mut conflicts = 0;
    for (id, (ancestor, other)) in other_changes {
        let (base_touched, base) = match base_changes.get(&id) {
            Some((_, b)) => (true, b.clone()),
            None => (false, ancestor.clone()),
        };
        if base == other {
            continue;
        }
        let merged = if !base_touched {
            other
        } else {
            match (&base, &other) {
                (Some(b), Some(o)) => Some(merge_record(ancestor.as_ref(), b, o, &mut conflicts)),
                _ => None,
            }
        };
        if base == merged {
            continue;
        }
        if let Some(b) = &base {
            if merged.as_ref().is_none_or(|m| m.key != b.key) {
                edits.entry(b.key.clone()).or_insert(None);
            }
        }
        if let Some(m) = merged {
            edits.insert(m.key.clone(), Some(m));
        }
    }
    (edits.into_iter().collect(), conflicts)
}

// ---- JSON at the FFI boundary

pub const FIELD_NAMES: [(&str, u64); 21] = [
    ("flags", field::FLAGS),
    ("thumb", field::THUMB),
    ("loc", field::LOCATION),
    ("stack", field::STACK),
    ("phash", field::PHASH),
    ("w", field::WIDTH),
    ("h", field::HEIGHT),
    ("apart", field::APART),
    ("fmt", field::FORMAT),
    ("q", field::JPEG_QUALITY),
    ("cam", field::CAMERA),
    ("sw", field::SOFTWARE),
    ("hv", field::HEADER),
    ("vec", field::VECTOR),
    ("faces", field::FACES),
    ("name", field::PERSON_NAME),
    ("vis", field::PERSON_VISIBILITY),
    ("into", field::PERSON_INTO),
    ("cover", field::PERSON_COVER),
    ("model", field::PERSON_MODEL),
    ("cluster", field::PERSON_CLUSTER),
];

fn field_number(name: &str) -> Result<u64> {
    FIELD_NAMES.iter().chain(SIDECAR_FIELD_NAMES.iter()).find(|(n, _)| *n == name).map(|(_, v)| *v).ok_or_else(|| Error::Format(format!("unknown field {name}")))
}

/// The names sidecar properties go by in a record's conflicts.
pub const SIDECAR_FIELD_NAMES: [(&str, u64); 4] = [("description", field::DESCRIPTION), ("rating", field::RATING), ("tags", field::TAGS), ("rotation", field::ROTATION)];

fn field_name(number: u64) -> String {
    FIELD_NAMES.iter().chain(SIDECAR_FIELD_NAMES.iter()).find(|(_, v)| *v == number).map_or_else(|| number.to_string(), |(n, _)| n.to_string())
}

pub fn value_to_json(number: u64, value: &Value) -> Json {
    match (number, value) {
        (field::THUMB | field::VECTOR | field::FACES | field::PERSON_COVER | field::PERSON_CLUSTER, Value::Bytes(b)) => json!(hex::encode(b)),
        (field::PHASH, Value::Uint(n)) => json!(format!("{n:016x}")),
        (field::LOCATION, Value::Array(pair)) => json!(pair.iter().filter_map(Value::as_i64).collect::<Vec<_>>()),
        (_, Value::Uint(n)) => json!(n),
        (_, Value::Text(s)) => json!(s),
        (_, v) => v.as_i64().map_or(Json::Null, |n| json!(n)),
    }
}

pub fn value_from_json(number: u64, v: &Json) -> Result<Option<Value>> {
    if v.is_null() {
        return Ok(None);
    }
    let wrong = || Error::Format(format!("wrong value for field {}", field_name(number)));
    Ok(Some(match number {
        field::FLAGS => Value::Uint(v.as_u64().ok_or_else(wrong)?),
        field::THUMB => Value::Bytes(v.as_str().and_then(|s| hash_bytes(s).ok()).ok_or_else(wrong)?),
        field::VECTOR => Value::Bytes(v.as_str().and_then(|s| hex::decode(s).ok()).filter(|b| !b.is_empty() && b.len() <= MAX_VECTOR_BYTES).ok_or_else(wrong)?),
        field::FACES => Value::Bytes(v.as_str().and_then(|s| hex::decode(s).ok()).filter(|b| !b.is_empty() && b.len() <= MAX_FACES_BYTES).ok_or_else(wrong)?),
        field::LOCATION => {
            let pair = v.as_array().filter(|a| a.len() == 2).ok_or_else(wrong)?;
            Value::Array(pair.iter().map(|n| n.as_i64().map(Value::int).ok_or_else(wrong)).collect::<Result<_>>()?)
        }
        field::PHASH => Value::Uint(v.as_str().and_then(|s| u64::from_str_radix(s, 16).ok()).ok_or_else(wrong)?),
        field::WIDTH | field::HEIGHT | field::JPEG_QUALITY | field::CAMERA | field::HEADER => Value::Uint(v.as_u64().ok_or_else(wrong)?),
        field::PERSON_VISIBILITY => Value::Uint(v.as_u64().filter(|n| (1..=2).contains(n)).ok_or_else(wrong)?),
        field::PERSON_COVER | field::PERSON_CLUSTER => Value::Bytes(v.as_str().and_then(|s| hex::decode(s).ok()).filter(|b| !b.is_empty() && b.len() <= MAX_PERSON_BYTES).ok_or_else(wrong)?),
        field::STACK | field::APART | field::FORMAT | field::SOFTWARE | field::DESCRIPTION | field::RATING | field::TAGS | field::ROTATION | field::PERSON_NAME | field::PERSON_INTO | field::PERSON_MODEL => {
            Value::Text(v.as_str().ok_or_else(wrong)?.to_string())
        }
        _ => return Err(wrong()),
    }))
}

pub fn record_to_json(r: &PhotoRecord) -> Json {
    let mut out = serde_json::Map::new();
    out.insert("key".into(), json!(r.key));
    for (number, value) in &r.fields {
        if FIELD_NAMES.iter().any(|(_, n)| n == number) {
            out.insert(field_name(*number), value_to_json(*number, value));
        }
    }
    let conflicts = r.conflicts();
    if !conflicts.is_empty() {
        let times = r.times();
        let shown = |n: u64| json!({ "value": r.fields.get(&n).map(|v| value_to_json(n, v)), "at": times.get(&n) });
        let fields: serde_json::Map<String, Json> = conflicts
            .iter()
            .map(|(n, list)| {
                let others = list.iter().map(|(v, t)| json!({ "value": v.as_ref().map(|v| value_to_json(*n, v)), "at": t }));
                (field_name(*n), json!({ "shown": shown(*n), "others": others.collect::<Vec<_>>() }))
            })
            .collect();
        out.insert("conflicts".into(), Json::Object(fields));
    }
    Json::Object(out)
}

fn record_from_json(v: &Json) -> Result<PhotoRecord> {
    let key = v["key"].as_str().ok_or_else(|| Error::Format("a record needs a key".into()))?.to_string();
    let mut record = PhotoRecord { key, fields: BTreeMap::new() };
    for (name, number) in FIELD_NAMES {
        record.set(number, value_from_json(number, &v[name])?);
    }
    let flags = record.flags();
    record.set_flags(flags);
    Ok(record)
}

/// The time to put on an edit made now.
pub fn now_ms() -> u64 {
    crate::time::SystemTime::now().duration_since(crate::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// `{"op": "create", "record": {...}}`, `{"op": "set", "key", "field", "from", "to", "at"}`,
/// `{"op": "flag", "key", "bits", "on"}`, `{"op": "delete", "key"}` or
/// `{"op": "resolve", "key", "field", "keep", "at"}` (`at`: when it was asked for, Unix ms).
pub fn op_from_json(v: &Json) -> Result<PhotoOp> {
    let key = || v["key"].as_str().map(str::to_string).ok_or_else(|| Error::Format("an edit needs a key".into()));
    Ok(match v["op"].as_str().unwrap_or_default() {
        "create" => PhotoOp::Create(record_from_json(&v["record"])?),
        "set" => {
            let number = field_number(v["field"].as_str().unwrap_or_default())?;
            if number == field::FLAGS {
                return Err(Error::Format("flags are changed with a flag edit".into()));
            }
            PhotoOp::Set { key: key()?, field: number, from: value_from_json(number, &v["from"])?, to: value_from_json(number, &v["to"])?, at: v["at"].as_u64() }
        }
        "flag" => PhotoOp::Flag {
            key: key()?,
            bits: v["bits"].as_u64().ok_or_else(|| Error::Format("a flag edit needs bits".into()))?,
            on: v["on"].as_bool().unwrap_or(true),
        },
        "delete" => PhotoOp::Delete { key: key()? },
        "resolve" => {
            let number = field_number(v["field"].as_str().unwrap_or_default())?;
            PhotoOp::Resolve { key: key()?, field: number, keep: value_from_json(number, &v["keep"])?, at: v["at"].as_u64() }
        }
        other => return Err(Error::Format(format!("unknown photo index edit {other}"))),
    })
}

/// A record as an edit keeps it: its key and every field, unknown ones included, as hex of the
/// canonical CBOR map.
pub fn record_to_edit_value(r: &PhotoRecord) -> Json {
    json!({ "key": r.key, "cbor": hex::encode(crate::cbor::encode(&r.to_cbor())) })
}

pub fn record_from_edit_value(v: &Json) -> Result<PhotoRecord> {
    let key = v["key"].as_str().ok_or_else(|| bad("an edit's record has no key"))?.to_string();
    let bytes = v["cbor"].as_str().and_then(|h| hex::decode(h).ok()).ok_or_else(|| bad("an edit's record has no fields"))?;
    PhotoRecord::from_cbor(key, crate::cbor::decode(&bytes)?)
}

pub fn conflict_to_json(c: &OpConflict) -> Json {
    json!({
        "key": c.key,
        "field": field_name(c.field),
        "theirs": c.theirs.as_ref().map(|v| value_to_json(c.field, v)),
        "ours": c.ours.as_ref().map(|v| value_to_json(c.field, v)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(ms: u64, id: &str, fields: &[(u64, Value)]) -> PhotoRecord {
        PhotoRecord { key: record_key(ms, id), fields: fields.iter().cloned().collect() }
    }

    fn loc(lat: i64, lon: i64) -> Value {
        Value::Array(vec![Value::int(lat), Value::int(lon)])
    }

    #[test]
    fn newer_photos_sort_first() {
        assert!(record_key(2_000, "b") < record_key(1_000, "a"));
        assert_eq!(record_key(0, "x"), "9999999999999/x");
    }

    #[test]
    fn a_node_reads_back_to_the_same_records_and_bytes() {
        let a = record(5, "a", &[(field::FLAGS, Value::Uint(flag::FAVOURITE)), (field::LOCATION, loc(-337_000, 1_512_000))]);
        let b = record(4, "b", &[(field::THUMB, Value::Bytes(vec![9; 32])), (99, Value::Text("future".into()))]);
        let bytes = PhotoRecord::encode_leaves(&[&a, &b]).unwrap();
        let DecodedNode::Leaves(back) = PhotoRecord::decode_node("h", &bytes).unwrap() else { panic!("a leaf") };
        assert_eq!(back, vec![a.clone(), b.clone()]);
        let refs: Vec<&PhotoRecord> = back.iter().collect();
        assert_eq!(PhotoRecord::encode_leaves(&refs).unwrap(), bytes);
    }

    #[test]
    fn a_set_over_a_value_changed_elsewhere_applies_and_reports_the_conflict() {
        let stored = record(1, "x", &[(field::LOCATION, loc(1, 1))]);
        let ops = vec![PhotoOp::Set { key: stored.key.clone(), field: field::LOCATION, from: None, to: Some(loc(2, 2)), at: Some(7) }];
        let (changed, outcome) = apply_ops(ops, |_| Ok(Some(stored.clone()))).unwrap();
        assert_eq!(changed[0].1.as_ref().unwrap().fields[&field::LOCATION], loc(2, 2));
        assert_eq!(outcome.conflicts.len(), 1);
        assert_eq!(outcome.conflicts[0].theirs, Some(loc(1, 1)));
    }

    #[test]
    fn an_edit_of_a_deleted_record_is_skipped() {
        let ops = vec![PhotoOp::Flag { key: record_key(1, "x"), bits: flag::FAVOURITE, on: true }];
        let (changed, outcome) = apply_ops(ops, |_| Ok(None)).unwrap();
        assert!(changed.is_empty());
        assert_eq!(outcome.skipped, 1);
    }

    #[test]
    fn flags_and_separate_fields_merge_without_conflict() {
        let a = record(1, "x", &[(field::FLAGS, Value::Uint(flag::XMP))]);
        let base = record(1, "x", &[(field::FLAGS, Value::Uint(flag::XMP | flag::FAVOURITE))]);
        let other = record(1, "x", &[(field::FLAGS, Value::Uint(flag::XMP | flag::GEO_CHECKED)), (field::LOCATION, loc(3, 4))]);
        let mut conflicts = 0;
        let merged = merge_record(Some(&a), &base, &other, &mut conflicts);
        assert_eq!(conflicts, 0);
        assert_eq!(merged.flags(), flag::XMP | flag::FAVOURITE | flag::GEO_CHECKED);
        assert_eq!(merged.fields[&field::LOCATION], loc(3, 4));
    }

    #[test]
    fn a_field_both_sides_changed_shows_the_later_value_and_keeps_the_other() {
        let a = record(1, "x", &[]);
        let mut base = record(1, "x", &[(field::LOCATION, loc(1, 1))]);
        base.set_times(&BTreeMap::from([(field::LOCATION, 30)]));
        let other = record(1, "x", &[(field::LOCATION, loc(2, 2))]);
        let mut conflicts = 0;
        let merged = merge_record(Some(&a), &base, &other, &mut conflicts);
        assert_eq!(conflicts, 1);
        assert_eq!(merged.fields[&field::LOCATION], loc(1, 1));
        assert_eq!(merged.conflicts()[&field::LOCATION], vec![(Some(loc(2, 2)), 0)]);
    }

    #[test]
    fn resolving_sets_the_value_and_clears_the_list_and_a_later_set_keeps_it() {
        let mut r = record(1, "x", &[(field::STACK, Value::Text("a".into()))]);
        r.set_conflicts(&BTreeMap::from([(field::STACK, vec![(Some(Value::Text("b".into())), 5)])]));
        let set = PhotoOp::Set { key: r.key.clone(), field: field::STACK, from: Some(Value::Text("a".into())), to: Some(Value::Text("c".into())), at: Some(9) };
        let (changed, _) = apply_ops(vec![set], |_| Ok(Some(r.clone()))).unwrap();
        let saved = changed[0].1.clone().unwrap();
        assert_eq!((saved.conflicts().len(), saved.times()[&field::STACK]), (1, 9));
        let resolve = PhotoOp::Resolve { key: r.key.clone(), field: field::STACK, keep: Some(Value::Text("b".into())), at: Some(10) };
        let (changed, _) = apply_ops(vec![resolve], |_| Ok(Some(saved.clone()))).unwrap();
        let resolved = changed[0].1.clone().unwrap();
        assert_eq!(resolved.fields[&field::STACK], Value::Text("b".into()));
        assert!(resolved.conflicts().is_empty());
        assert_eq!(resolved.times()[&field::STACK], 10);
    }

    #[test]
    fn a_deletion_wins_over_an_edit_on_the_other_side() {
        let a = record(1, "x", &[]);
        let edited = record(1, "x", &[(field::FLAGS, Value::Uint(flag::FAVOURITE))]);
        let base_diff = vec![DiffEntry { old: Some(a.clone()), new: None }];
        let other_diff = vec![DiffEntry { old: Some(a.clone()), new: Some(edited) }];
        let (edits, _) = merge_edits(base_diff, other_diff);
        assert!(edits.is_empty(), "base already deleted it");

        let base_diff = vec![DiffEntry { old: Some(a.clone()), new: Some(record(1, "x", &[(field::THUMB, Value::Bytes(vec![1; 32]))])) }];
        let other_diff = vec![DiffEntry { old: Some(a.clone()), new: None }];
        let (edits, _) = merge_edits(base_diff, other_diff);
        assert_eq!(edits, vec![(a.key.clone(), None)]);
    }

    #[test]
    fn duplicate_fields_round_trip_through_json_and_large_hashes_stay_exact() {
        let op = json!({"op": "create", "record": {"key": "abc", "phash": "ffffffffffffffff", "w": 4032, "h": 3024}});
        let PhotoOp::Create(record) = op_from_json(&op).unwrap() else { panic!("not a create") };
        assert_eq!(record.fields.get(&field::PHASH), Some(&Value::Uint(u64::MAX)));
        let out = record_to_json(&record);
        assert_eq!((out["phash"].as_str(), out["w"].as_u64(), out["h"].as_u64()), (Some("ffffffffffffffff"), Some(4032), Some(3024)));
        assert_eq!(record.id(), "abc");
    }

    #[test]
    fn a_vector_round_trips_through_json_as_hex_bytes() {
        let op = json!({"op": "create", "record": {"key": "0000000000001/abc", "thumb": "11".repeat(32), "vec": "0102ff"}});
        let PhotoOp::Create(record) = op_from_json(&op).unwrap() else { panic!("not a create") };
        assert_eq!(record.fields.get(&field::VECTOR), Some(&Value::Bytes(vec![1, 2, 255])));
        let out = record_to_json(&record);
        assert_eq!(out["vec"].as_str(), Some("0102ff"));
        assert!(op_from_json(&json!({"op": "create", "record": {"key": "k", "vec": "zz"}})).is_err());
        assert!(op_from_json(&json!({"op": "create", "record": {"key": "k", "vec": "00".repeat(5000)}})).is_err());
    }

    #[test]
    fn a_face_file_round_trips_through_json_as_hex_bytes() {
        let op = json!({"op": "create", "record": {"key": "0000000000001/abc", "faces": "7b7d"}});
        let PhotoOp::Create(record) = op_from_json(&op).unwrap() else { panic!("not a create") };
        assert_eq!(record.fields.get(&field::FACES), Some(&Value::Bytes(vec![0x7b, 0x7d])));
        assert_eq!(record_to_json(&record)["faces"].as_str(), Some("7b7d"));
        assert!(op_from_json(&json!({"op": "create", "record": {"key": "k", "faces": ""}})).is_err());
    }
}
