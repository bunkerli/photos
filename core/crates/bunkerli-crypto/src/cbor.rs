//! The subset of CBOR (RFC 8949) the photo index is written in, always in its core deterministic
//! encoding (§4.2): shortest-form integers and lengths, definite lengths only, and map entries
//! sorted by the bytes of their encoded keys. The same value therefore always encodes to the
//! same bytes, which matters because tree nodes are content-addressed. Decoding is strict: input
//! that is not in that form (or uses floats, tags or indefinite lengths) is refused, so a value
//! read and written again comes back byte for byte.

use std::cmp::Ordering;

use crate::error::{Error, Result};

const MAX_DEPTH: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Uint(u64),
    /// A negative integer, `-1 - n`.
    Nint(u64),
    Bytes(Vec<u8>),
    Text(String),
    Array(Vec<Value>),
    /// Entries are kept in canonical key order and keys are unique; build one with [Value::map].
    Map(Vec<(Value, Value)>),
    Bool(bool),
    Null,
}

impl Value {
    pub fn int(v: i64) -> Value {
        if v >= 0 { Value::Uint(v as u64) } else { Value::Nint((-1 - v) as u64) }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Value::Uint(n) => i64::try_from(n).ok(),
            Value::Nint(n) => i64::try_from(n).ok().map(|n| -1 - n),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match *self {
            Value::Uint(n) => Some(n),
            _ => None,
        }
    }

    /// A map of `entries` in canonical order; a later duplicate key replaces an earlier one.
    pub fn map(entries: impl IntoIterator<Item = (Value, Value)>) -> Value {
        let mut keyed: Vec<(Vec<u8>, Value, Value)> = Vec::new();
        for (k, v) in entries {
            let encoded = encode(&k);
            match keyed.iter_mut().find(|(e, _, _)| *e == encoded) {
                Some(slot) => slot.2 = v,
                None => keyed.push((encoded, k, v)),
            }
        }
        keyed.sort_by(|a, b| a.0.cmp(&b.0));
        Value::Map(keyed.into_iter().map(|(_, k, v)| (k, v)).collect())
    }
}

pub fn encode(value: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    write(value, &mut out);
    out
}

fn head(major: u8, n: u64, out: &mut Vec<u8>) {
    let m = major << 5;
    match n {
        0..=23 => out.push(m | n as u8),
        24..=0xFF => out.extend_from_slice(&[m | 24, n as u8]),
        0x100..=0xFFFF => {
            out.push(m | 25);
            out.extend_from_slice(&(n as u16).to_be_bytes());
        }
        0x1_0000..=0xFFFF_FFFF => {
            out.push(m | 26);
            out.extend_from_slice(&(n as u32).to_be_bytes());
        }
        _ => {
            out.push(m | 27);
            out.extend_from_slice(&n.to_be_bytes());
        }
    }
}

fn write(value: &Value, out: &mut Vec<u8>) {
    match value {
        Value::Uint(n) => head(0, *n, out),
        Value::Nint(n) => head(1, *n, out),
        Value::Bytes(b) => {
            head(2, b.len() as u64, out);
            out.extend_from_slice(b);
        }
        Value::Text(s) => {
            head(3, s.len() as u64, out);
            out.extend_from_slice(s.as_bytes());
        }
        Value::Array(items) => {
            head(4, items.len() as u64, out);
            for item in items {
                write(item, out);
            }
        }
        Value::Map(entries) => {
            let mut encoded: Vec<(Vec<u8>, &Value)> = entries.iter().map(|(k, v)| (encode(k), v)).collect();
            encoded.sort_by(|a, b| a.0.cmp(&b.0));
            head(5, encoded.len() as u64, out);
            for (k, v) in encoded {
                out.extend_from_slice(&k);
                write(v, out);
            }
        }
        Value::Bool(false) => out.push(0xF4),
        Value::Bool(true) => out.push(0xF5),
        Value::Null => out.push(0xF6),
    }
}

/// Decodes exactly one value that must fill `bytes`.
pub fn decode(bytes: &[u8]) -> Result<Value> {
    let mut reader = Reader { bytes, at: 0 };
    let value = reader.value(0)?;
    if reader.at != bytes.len() {
        return Err(bad("trailing bytes after the value"));
    }
    Ok(value)
}

fn bad(what: &str) -> Error {
    Error::Format(format!("not canonical CBOR: {what}"))
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8]> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.bytes.len()).ok_or_else(|| bad("truncated"))?;
        let slice = &self.bytes[self.at..end];
        self.at = end;
        Ok(slice)
    }

    fn argument(&mut self, info: u8) -> Result<u64> {
        let (n, min) = match info {
            0..=23 => return Ok(info as u64),
            24 => (self.take(1)?[0] as u64, 24),
            25 => (u16::from_be_bytes(self.take(2)?.try_into().unwrap()) as u64, 0x100),
            26 => (u32::from_be_bytes(self.take(4)?.try_into().unwrap()) as u64, 0x1_0000),
            27 => (u64::from_be_bytes(self.take(8)?.try_into().unwrap()), 0x1_0000_0000),
            _ => return Err(bad("indefinite length or reserved value")),
        };
        if n < min {
            return Err(bad("integer or length not in its shortest form"));
        }
        Ok(n)
    }

    fn length(&mut self, info: u8) -> Result<usize> {
        let n = self.argument(info)?;
        usize::try_from(n).ok().filter(|&n| n <= self.bytes.len() - self.at).ok_or_else(|| bad("length past the end"))
    }

    fn value(&mut self, depth: usize) -> Result<Value> {
        if depth > MAX_DEPTH {
            return Err(bad("nested too deeply"));
        }
        let initial = self.take(1)?[0];
        let (major, info) = (initial >> 5, initial & 0x1F);
        Ok(match major {
            0 => Value::Uint(self.argument(info)?),
            1 => Value::Nint(self.argument(info)?),
            2 => {
                let n = self.length(info)?;
                Value::Bytes(self.take(n)?.to_vec())
            }
            3 => {
                let n = self.length(info)?;
                let text = std::str::from_utf8(self.take(n)?).map_err(|_| bad("text is not UTF-8"))?;
                Value::Text(text.to_string())
            }
            4 => {
                let n = self.length(info)?;
                let mut items = Vec::with_capacity(n.min(1024));
                for _ in 0..n {
                    items.push(self.value(depth + 1)?);
                }
                Value::Array(items)
            }
            5 => {
                let n = self.length(info)?;
                let mut entries = Vec::with_capacity(n.min(1024));
                let mut last: Option<&[u8]> = None;
                for _ in 0..n {
                    let start = self.at;
                    let key = self.value(depth + 1)?;
                    let encoded = &self.bytes[start..self.at];
                    if last.is_some_and(|l| l.cmp(encoded) != Ordering::Less) {
                        return Err(bad("map keys out of order or repeated"));
                    }
                    last = Some(encoded);
                    entries.push((key, self.value(depth + 1)?));
                }
                Value::Map(entries)
            }
            7 => match info {
                20 => Value::Bool(false),
                21 => Value::Bool(true),
                22 => Value::Null,
                _ => return Err(bad("floats and other simple values are not used")),
            },
            _ => return Err(bad("tags are not used")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integers_use_their_shortest_form() {
        assert_eq!(encode(&Value::Uint(23)), [0x17]);
        assert_eq!(encode(&Value::Uint(24)), [0x18, 24]);
        assert_eq!(encode(&Value::Uint(256)), [0x19, 1, 0]);
        assert_eq!(encode(&Value::int(-1)), [0x20]);
        assert_eq!(encode(&Value::int(-500)), [0x39, 0x01, 0xF3]);
        assert!(decode(&[0x18, 5]).is_err());
    }

    #[test]
    fn maps_are_written_in_key_order_whatever_order_they_were_built_in() {
        let a = Value::map([(Value::Uint(10), Value::Null), (Value::Uint(1), Value::Bool(true))]);
        let b = Value::map([(Value::Uint(1), Value::Bool(true)), (Value::Uint(10), Value::Null)]);
        assert_eq!(encode(&a), encode(&b));
        assert_eq!(encode(&a), [0xA2, 0x01, 0xF5, 0x0A, 0xF6]);
    }

    #[test]
    fn a_value_read_back_encodes_to_the_same_bytes() {
        let v = Value::Array(vec![
            Value::Uint(1),
            Value::Text("a/b".into()),
            Value::Bytes(vec![0; 32]),
            Value::map([(Value::Uint(3), Value::Array(vec![Value::int(-337_000), Value::int(1_234_567)]))]),
        ]);
        let bytes = encode(&v);
        assert_eq!(decode(&bytes).unwrap(), v);
        assert_eq!(encode(&decode(&bytes).unwrap()), bytes);
    }

    #[test]
    fn non_canonical_input_is_refused() {
        assert!(decode(&[0xA2, 0x0A, 0xF6, 0x01, 0xF5]).is_err(), "keys out of order");
        assert!(decode(&[0xA2, 0x01, 0xF6, 0x01, 0xF5]).is_err(), "repeated key");
        assert!(decode(&[0x9F, 0xFF]).is_err(), "indefinite array");
        assert!(decode(&[0xF9, 0x3C, 0x00]).is_err(), "float");
        assert!(decode(&[0xC1, 0x00]).is_err(), "tag");
        assert!(decode(&[0x01, 0x02]).is_err(), "trailing bytes");
    }
}
