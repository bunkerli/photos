use crate::crypto::{self, Key};

pub const MIN_CHUNK: usize = 1 << 20;
pub const MAX_CHUNK: usize = 4 << 20;
const MASK: u64 = (1 << 21) - 1;

/// Content-defined chunking with a Gear table derived from a per-vault
/// secret, so chunk boundaries can't be predicted without the key.
pub struct Chunker {
    table: [u64; 256],
}

impl Chunker {
    pub fn from_key(chunking_key: &Key) -> Self {
        let mut hasher = blake3::Hasher::new_keyed(chunking_key);
        // Fixed deployed protocol namespace; product renames must preserve these bytes.
        hasher.update(b"\x74\x72\x75\x68\x65-cdc-gear-table-v2");
        let mut raw = [0u8; 256 * 8];
        hasher.finalize_xof().fill(&mut raw);
        let mut table = [0u64; 256];
        for (i, slot) in table.iter_mut().enumerate() {
            *slot = u64::from_le_bytes(raw[i * 8..i * 8 + 8].try_into().unwrap());
        }
        Self { table }
    }

    pub fn for_vault(vault_key: &Key) -> Self {
        Self::from_key(&crypto::hkdf_sha256(vault_key, b"\x74\x72\x75\x68\x65-cdc-gear-key-v1"))
    }

    /// Length of the next chunk at the start of `buf`, or `None` when more
    /// data is needed to decide (`eof` says there isn't any). Streaming a file
    /// through this gives exactly the boundaries chunking it whole would.
    pub fn next_len(&self, buf: &[u8], eof: bool) -> Option<usize> {
        if buf.is_empty() {
            return None;
        }
        let limit = buf.len().min(MAX_CHUNK);
        let mut fingerprint: u64 = 0;
        for i in MIN_CHUNK..limit {
            fingerprint = (fingerprint << 1).wrapping_add(self.table[buf[i] as usize]);
            if fingerprint & MASK == 0 {
                return Some(i + 1);
            }
        }
        if buf.len() >= MAX_CHUNK {
            Some(MAX_CHUNK)
        } else if eof {
            Some(buf.len())
        } else {
            None
        }
    }

    pub fn lengths(&self, data: &[u8]) -> Vec<usize> {
        let mut out = Vec::new();
        let mut start = 0;
        while start < data.len() {
            let len = self.next_len(&data[start..], true).expect("eof always decides");
            out.push(len);
            start += len;
        }
        out
    }
}
