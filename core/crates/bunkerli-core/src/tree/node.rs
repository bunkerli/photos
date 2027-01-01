use std::borrow::Cow;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::cbor::{self, Value};
use crate::error::{Error, Result};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum EntryKind {
    File,
    Dir,
    /// A structured index kept in the tree, such as a library's photo index: its hash is the
    /// root of a tree in the index's own node format, not a manifest or a directory.
    Index,
}

/// Field order is the wire order: it must match the Dart engine byte for
/// byte, since node bytes are hashed.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TreeEntry {
    pub name: String,
    pub hash: String,
    #[serde(rename = "type")]
    pub kind: EntryKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// When the file's content was last changed where it came from, in Unix milliseconds; kept
    /// through renames, moves and restores. Files only, and absent from entries written before
    /// this existed. Not part of how a listing is ordered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified: Option<u64>,
    /// When the file was created where it came from, in Unix milliseconds. Same rules as
    /// [`TreeEntry::modified`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<u64>,
    /// Versions another device made that lost to this one and are not resolved yet, sorted by
    /// hash. Files only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<ConflictVersion>,
    #[serde(default, rename = "x", skip_serializing_if = "Extra::is_empty")]
    pub extra: Extra,
}

/// One version of a file that two devices changed apart (features.md "Conflicting edits of one
/// file").
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ConflictVersion {
    pub hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<u64>,
}

impl ConflictVersion {
    pub fn of(entry: &TreeEntry) -> ConflictVersion {
        ConflictVersion { hash: entry.hash.clone(), size: entry.size, modified: entry.modified, created: entry.created }
    }

    fn to_cbor(&self) -> Value {
        let mut fields = vec![(Value::Uint(conflict_field::HASH), hex_or_text(&self.hash))];
        for (n, v) in [(conflict_field::SIZE, self.size), (conflict_field::MODIFIED, self.modified), (conflict_field::CREATED, self.created)] {
            if let Some(v) = v {
                fields.push((Value::Uint(n), Value::Uint(v)));
            }
        }
        Value::Map(fields)
    }

    fn from_cbor(value: Value) -> Result<ConflictVersion> {
        let Value::Map(fields) = value else { return Err(bad("a conflict version is not a map")) };
        let mut version = ConflictVersion { hash: String::new(), size: None, modified: None, created: None };
        for (k, v) in fields {
            match (k, v) {
                (Value::Uint(conflict_field::HASH), v) => version.hash = text_of(v)?,
                (Value::Uint(conflict_field::SIZE), Value::Uint(n)) => version.size = Some(n),
                (Value::Uint(conflict_field::MODIFIED), Value::Uint(t)) => version.modified = Some(t),
                (Value::Uint(conflict_field::CREATED), Value::Uint(t)) => version.created = Some(t),
                _ => return Err(bad("a conflict version has an unknown field")),
            }
        }
        if version.hash.is_empty() {
            return Err(bad("a conflict version has no hash"));
        }
        Ok(version)
    }
}

/// Entry fields this version does not know, kept exactly as read so that rewriting a node (an
/// edit to a neighbour, say) never drops what a newer client wrote. Crosses the FFI as `x`: the
/// hex of their CBOR map.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extra(pub Vec<(Value, Value)>);

impl Extra {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn from_map(value: Value) -> Result<Extra> {
        let Value::Map(fields) = value else { return Err(bad("unknown fields are not a map")) };
        if fields.iter().any(|(k, _)| matches!(k, Value::Uint(n) if *n <= LAST_KNOWN_FIELD)) {
            return Err(bad("unknown fields include a known one"));
        }
        Ok(Extra(fields))
    }
}

impl Serialize for Extra {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&hex::encode(cbor::encode(&Value::Map(self.0.clone()))))
    }
}

impl<'de> Deserialize<'de> for Extra {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Extra, D::Error> {
        let text = String::deserialize(d)?;
        let bytes = hex::decode(&text).map_err(serde::de::Error::custom)?;
        let value = cbor::decode(&bytes).map_err(serde::de::Error::custom)?;
        Extra::from_map(value).map_err(serde::de::Error::custom)
    }
}

/// The numbered fields of an entry in a directory node (docs/formats.md, made from
/// `crate::schema`).
pub mod entry_field {
    pub const NAME: u64 = 0;
    pub const HASH: u64 = 1;
    pub const KIND: u64 = 2;
    pub const SIZE: u64 = 3;
    pub const COUNT: u64 = 4;
    pub const ID: u64 = 5;
    pub const MODIFIED: u64 = 6;
    pub const CREATED: u64 = 7;
    pub const CONFLICTS: u64 = 8;
}

/// The numbered fields of a conflict version, one of an entry's [`entry_field::CONFLICTS`].
pub mod conflict_field {
    pub const HASH: u64 = 0;
    pub const SIZE: u64 = 1;
    pub const MODIFIED: u64 = 2;
    pub const CREATED: u64 = 3;
}

const LAST_KNOWN_FIELD: u64 = entry_field::CONFLICTS;

/// Names are stored in Unicode NFC, so the same name typed on macOS (which hands out NFD) and
/// anywhere else is one entry.
pub fn normalize_name(name: &str) -> Cow<'_, str> {
    use unicode_normalization::UnicodeNormalization;
    if unicode_normalization::is_nfc(name) { Cow::Borrowed(name) } else { Cow::Owned(name.nfc().collect()) }
}

/// Where an entry sits in its directory: folders before everything else, then by name ignoring
/// case, then by the exact name. So the tree's own order is the order a listing shows, and a
/// page of it can be read without loading the rest. `rank ‖ folded name ‖ NUL ‖ name`, compared
/// by UTF-16 code unit like every key.
pub fn entry_key(kind: EntryKind, name: &str) -> String {
    let mut key = String::with_capacity(2 * name.len() + 2);
    key.push(if kind == EntryKind::Dir { '\u{1}' } else { '\u{2}' });
    key.extend(name.chars().map(fold));
    key.push('\u{0}');
    key.push_str(name);
    key
}

/// Lower case where Unicode maps a character to exactly one other (the Dart engine does the
/// same per character, so both agree); a character whose lower case is longer stays as it is.
fn fold(c: char) -> char {
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

impl TreeEntry {
    pub fn with_id(&self, id: Option<String>) -> TreeEntry {
        TreeEntry { id, ..self.clone() }
    }

    /// How an entry is written in a directory node: a map of the numbered fields in
    /// [`entry_field`]. A hash or id is a byte string when it is lowercase hex (as every real one
    /// is), so it takes half the room, and text otherwise.
    pub fn to_cbor(&self) -> Value {
        let mut fields = vec![
            (Value::Uint(entry_field::NAME), Value::Text(self.name.clone())),
            (Value::Uint(entry_field::HASH), hex_or_text(&self.hash)),
            (Value::Uint(entry_field::KIND), Value::Uint(self.kind.code())),
        ];
        if let Some(size) = self.size {
            fields.push((Value::Uint(entry_field::SIZE), Value::Uint(size)));
        }
        if let Some(count) = self.count {
            fields.push((Value::Uint(entry_field::COUNT), Value::Uint(count)));
        }
        if let Some(id) = &self.id {
            fields.push((Value::Uint(entry_field::ID), hex_or_text(id)));
        }
        if let Some(modified) = self.modified {
            fields.push((Value::Uint(entry_field::MODIFIED), Value::Uint(modified)));
        }
        if let Some(created) = self.created {
            fields.push((Value::Uint(entry_field::CREATED), Value::Uint(created)));
        }
        if !self.conflicts.is_empty() {
            fields.push((Value::Uint(entry_field::CONFLICTS), Value::Array(self.conflicts.iter().map(ConflictVersion::to_cbor).collect())));
        }
        fields.extend(self.extra.0.iter().cloned());
        Value::Map(fields)
    }

    /// Fields a reader does not know go to [`TreeEntry::extra`] and are written back after the
    /// known ones (which keeps the map canonical: every other key encodes above `8`).
    pub fn from_cbor(value: Value) -> Result<TreeEntry> {
        let Value::Map(fields) = value else { return Err(bad("an entry is not a map")) };
        let (mut name, mut hash, mut kind, mut size, mut count, mut id) = (None, None, None, None, None, None);
        let (mut modified, mut created, mut conflicts) = (None, None, Vec::new());
        let mut extra = Vec::new();
        for (k, v) in fields {
            match (k, v) {
                (Value::Uint(entry_field::NAME), Value::Text(s)) => name = Some(s),
                (Value::Uint(entry_field::HASH), v) => hash = Some(text_of(v)?),
                (Value::Uint(entry_field::KIND), Value::Uint(c)) => kind = Some(EntryKind::from_code(c)?),
                (Value::Uint(entry_field::SIZE), Value::Uint(n)) => size = Some(n),
                (Value::Uint(entry_field::COUNT), Value::Uint(n)) => count = Some(n),
                (Value::Uint(entry_field::ID), v) => id = Some(text_of(v)?),
                (Value::Uint(entry_field::MODIFIED), Value::Uint(t)) => modified = Some(t),
                (Value::Uint(entry_field::CREATED), Value::Uint(t)) => created = Some(t),
                (Value::Uint(entry_field::CONFLICTS), Value::Array(list)) => conflicts = list.into_iter().map(ConflictVersion::from_cbor).collect::<Result<_>>()?,
                (Value::Uint(n), _) if n <= LAST_KNOWN_FIELD => return Err(bad("an entry field has the wrong type")),
                field => extra.push(field),
            }
        }
        Ok(TreeEntry {
            name: name.ok_or_else(|| bad("an entry has no name"))?,
            hash: hash.ok_or_else(|| bad("an entry has no hash"))?,
            kind: kind.ok_or_else(|| bad("an entry has no kind"))?,
            size,
            count,
            id,
            modified,
            created,
            conflicts,
            extra: Extra(extra),
        })
    }
}

impl EntryKind {
    pub fn code(self) -> u64 {
        match self {
            EntryKind::File => 0,
            EntryKind::Dir => 1,
            EntryKind::Index => 2,
        }
    }

    pub fn from_code(code: u64) -> Result<EntryKind> {
        match code {
            0 => Ok(EntryKind::File),
            1 => Ok(EntryKind::Dir),
            2 => Ok(EntryKind::Index),
            _ => Err(bad("unknown entry kind")),
        }
    }
}

fn bad(what: &str) -> Error {
    Error::Format(format!("directory node: {what}"))
}

/// Lowercase hex of even length as its bytes, anything else as text, so either reads back as
/// the same string.
pub fn hex_or_text(s: &str) -> Value {
    let is_hex = !s.is_empty() && s.len() % 2 == 0 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if is_hex { Value::Bytes(hex::decode(s).expect("checked hex")) } else { Value::Text(s.to_string()) }
}

pub fn text_of(v: Value) -> Result<String> {
    match v {
        Value::Bytes(b) if !b.is_empty() => Ok(hex::encode(b)),
        Value::Text(s) if matches!(hex_or_text(&s), Value::Bytes(_)) => Err(bad("hex written as text")),
        Value::Text(s) => Ok(s),
        _ => Err(bad("expected a hash or text")),
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FileManifest {
    pub chunks: Vec<String>,
    pub size: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cbor;

    fn entry(hash: &str, id: Option<&str>) -> TreeEntry {
        TreeEntry {
            name: "IMG_1.HEIC".into(),
            hash: hash.into(),
            kind: EntryKind::File,
            size: Some(3_000_000),
            count: None,
            id: id.map(str::to_string),
            modified: Some(1_700_000_000_000),
            created: None,
            conflicts: Vec::new(),
            extra: Extra::default(),
        }
    }

    #[test]
    fn entries_read_back_exactly_whatever_their_hashes_and_ids_look_like() {
        for e in [
            entry(&"ab".repeat(32), Some(&"0f".repeat(16))),
            entry("h1", Some("Immich-ID")),
            entry(&"ab".repeat(32), None),
        ] {
            let bytes = cbor::encode(&e.to_cbor());
            assert_eq!(TreeEntry::from_cbor(cbor::decode(&bytes).unwrap()).unwrap(), e);
        }
    }

    #[test]
    fn fields_from_a_newer_version_survive_a_rewrite_and_the_ffi() {
        let mut e = entry(&"ab".repeat(32), None);
        e.extra = Extra(vec![(Value::Uint(9), Value::Uint(1_700_000_000_000)), (Value::Text("z".into()), Value::Bool(true))]);
        let bytes = cbor::encode(&e.to_cbor());
        let read = TreeEntry::from_cbor(cbor::decode(&bytes).unwrap()).unwrap();
        assert_eq!(read, e);
        assert_eq!(cbor::encode(&read.to_cbor()), bytes);
        let json = serde_json::to_string(&read).unwrap();
        assert_eq!(serde_json::from_str::<TreeEntry>(&json).unwrap(), e);
    }

    #[test]
    fn folders_come_first_then_names_ignoring_case() {
        let mut names = vec![
            entry_key(EntryKind::File, "b.txt"),
            entry_key(EntryKind::File, "B.txt"),
            entry_key(EntryKind::Dir, "zeta"),
            entry_key(EntryKind::File, "a.txt"),
            entry_key(EntryKind::Dir, "Alpha"),
            entry_key(EntryKind::File, "ab.txt"),
        ];
        names.sort_by(|a, b| crate::tree::dir_tree::cmp_key(a, b));
        let shown: Vec<&str> = names.iter().map(|k| k.rsplit('\u{0}').next().unwrap()).collect();
        assert_eq!(shown, ["Alpha", "zeta", "a.txt", "ab.txt", "B.txt", "b.txt"]);
    }

    #[test]
    fn names_are_stored_composed() {
        assert_eq!(normalize_name("Cafe\u{301}.txt"), "Caf\u{e9}.txt");
        assert!(matches!(normalize_name("plain.txt"), Cow::Borrowed(_)));
    }

    #[test]
    fn a_real_entry_is_well_under_half_its_json_size() {
        let e = entry(&"ab".repeat(32), Some(&"0f".repeat(16)));
        let cbor = cbor::encode(&e.to_cbor()).len();
        let json = serde_json::to_vec(&e).unwrap().len();
        assert!(cbor * 2 < json, "{cbor} bytes vs {json}");
    }
}
