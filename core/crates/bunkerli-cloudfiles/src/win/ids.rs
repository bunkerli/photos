use base64::Engine;
use base64::engine::general_purpose::URL_SAFE;

/// A NUL-terminated UTF-16 string.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Items are named by their vault id (`i:<id>`), which renames and moves keep; an entry written
/// before items had ids by its path (`p:<base64url of the JSON path>`), as in Finder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemRef {
    Id(String),
    Path(Vec<String>),
}

pub fn identity(id: Option<&str>, path: &[String]) -> String {
    match id {
        Some(id) => format!("i:{id}"),
        None => format!("p:{}", URL_SAFE.encode(serde_json::to_vec(path).unwrap_or_default())),
    }
}

pub fn reference(identity: &str) -> Option<ItemRef> {
    if let Some(id) = identity.strip_prefix("i:") {
        return Some(ItemRef::Id(id.to_string()));
    }
    let encoded = identity.strip_prefix("p:")?;
    let bytes = URL_SAFE.decode(encoded).ok()?;
    serde_json::from_slice(&bytes).ok().map(ItemRef::Path)
}

const UNIX_EPOCH_AS_FILETIME: i64 = 116_444_736_000_000_000;

/// Unix milliseconds as a FILETIME (100 ns since 1601); none or 0 and less is left unset (0).
pub fn filetime(ms: Option<i64>) -> i64 {
    match ms {
        Some(ms) if ms > 0 => ms * 10_000 + UNIX_EPOCH_AS_FILETIME,
        _ => 0,
    }
}

pub fn unix_ms(filetime: i64) -> Option<i64> {
    (filetime > UNIX_EPOCH_AS_FILETIME).then(|| (filetime - UNIX_EPOCH_AS_FILETIME) / 10_000)
}
