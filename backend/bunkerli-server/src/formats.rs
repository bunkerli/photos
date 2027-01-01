//! The shapes the server accepts. Ids and hashes go into paths, so every one is checked before use.

fn all(s: &str, ok: impl Fn(u8) -> bool) -> bool {
    s.bytes().all(ok)
}

fn lower_hex(b: u8) -> bool {
    b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
}

pub fn is_hash(s: &str) -> bool {
    s.len() == 64 && all(s, lower_hex)
}

pub fn is_vault_id(s: &str) -> bool {
    (1..=128).contains(&s.len()) && all(s, |b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn is_mirror_id(s: &str) -> bool {
    (1..=64).contains(&s.len()) && all(s, |b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn is_share_id(s: &str) -> bool {
    s.len() == 32 && all(s, lower_hex)
}

pub fn is_index_name(s: &str) -> bool {
    let bytes = s.as_bytes();
    (1..=64).contains(&bytes.len())
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes[1..]
            .iter()
            .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'_' || b == b'-')
}

pub fn is_username(s: &str) -> bool {
    (3..=64).contains(&s.len()) && all(s, |b| b.is_ascii_alphanumeric() || b".-_@+".contains(&b))
}

pub fn is_note(note: Option<&str>) -> bool {
    note.is_none_or(|n| !n.is_empty() && n.len() <= 2048 && n.len() % 2 == 0 && all(n, lower_hex))
}

/// Hex of exactly `bytes` bytes, either case, as `Convert.FromHexString` takes it.
pub fn hex_field(s: Option<&str>, bytes: usize) -> Option<Vec<u8>> {
    let s = s?;
    (s.len() == bytes * 2).then(|| hex::decode(s).ok()).flatten()
}

pub fn hash_bytes(hash: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    hex::decode_to_slice(hash, &mut out).expect("checked hash");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes() {
        assert!(is_hash(&"a".repeat(64)));
        assert!(!is_hash(&"A".repeat(64)));
        assert!(is_index_name("photos.v1"));
        assert!(!is_index_name(".hidden"));
        assert!(is_note(None));
        assert!(!is_note(Some("")));
        assert!(!is_note(Some("abc")));
        assert!(hex_field(Some("ABcd"), 2).is_some());
    }
}
