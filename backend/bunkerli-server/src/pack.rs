//! The record framing shared by pack files and batch uploads: each blob is
//! `hash (32 bytes) ‖ length (u32 little-endian) ‖ ciphertext`, back to back. A pack file starts
//! with [`MAGIC`], holds its records sorted by hash and is named by the BLAKE3 hash of the file.

use bytes::Bytes;

pub const HASH_BYTES: usize = 32;
pub const RECORD_HEADER_BYTES: usize = HASH_BYTES + 4;
pub const MAGIC: &[u8] = b"TRUHPAK1";

/// One blob's ciphertext (often a slice of a batch body) and the hash it is stored under.
#[derive(Clone, Debug)]
pub struct BlobBytes {
    pub hash: [u8; 32],
    pub bytes: Bytes,
}

#[derive(Clone, Copy, Debug)]
pub struct PackRecord {
    pub hash: [u8; 32],
    pub offset: u64,
    pub length: u32,
}

/// A pack as the pieces it is written from, in order, without copying the ciphertext into one buffer.
pub struct PackLayout {
    pub name: [u8; 32],
    pub length: u64,
    pub pieces: Vec<Bytes>,
    pub records: Vec<PackRecord>,
}

pub fn lay(blobs: &[BlobBytes]) -> PackLayout {
    let mut sorted: Vec<&BlobBytes> = blobs.iter().collect();
    sorted.sort_by(|a, b| a.hash.cmp(&b.hash));
    let mut headers = Vec::with_capacity(sorted.len() * RECORD_HEADER_BYTES);
    for blob in &sorted {
        headers.extend_from_slice(&blob.hash);
        headers.extend_from_slice(&(blob.bytes.len() as u32).to_le_bytes());
    }
    let headers = Bytes::from(headers);
    let mut pieces = Vec::with_capacity(1 + sorted.len() * 2);
    pieces.push(Bytes::from_static(MAGIC));
    let mut records = Vec::with_capacity(sorted.len());
    let mut at = MAGIC.len() as u64;
    for (i, blob) in sorted.iter().enumerate() {
        pieces.push(headers.slice(i * RECORD_HEADER_BYTES..(i + 1) * RECORD_HEADER_BYTES));
        pieces.push(blob.bytes.clone());
        at += RECORD_HEADER_BYTES as u64;
        records.push(PackRecord { hash: blob.hash, offset: at, length: blob.bytes.len() as u32 });
        at += blob.bytes.len() as u64;
    }
    let mut hasher = blake3::Hasher::new();
    for piece in &pieces {
        hasher.update(piece);
    }
    PackLayout { name: *hasher.finalize().as_bytes(), length: at, pieces, records }
}

/// Records framed back to back (a batch body), each blob a slice of `data`. None if the framing is broken.
pub fn parse_records(data: &Bytes) -> Option<Vec<BlobBytes>> {
    let mut blobs = Vec::new();
    let mut at = 0usize;
    while at < data.len() {
        if data.len() - at < RECORD_HEADER_BYTES {
            return None;
        }
        let length = u32::from_le_bytes(data[at + HASH_BYTES..at + RECORD_HEADER_BYTES].try_into().unwrap()) as usize;
        if length > data.len() - at - RECORD_HEADER_BYTES {
            return None;
        }
        let hash: [u8; 32] = data[at..at + HASH_BYTES].try_into().unwrap();
        let start = at + RECORD_HEADER_BYTES;
        blobs.push(BlobBytes { hash, bytes: data.slice(start..start + length) });
        at = start + length;
    }
    Some(blobs)
}

/// The records of a pack file. None if it does not start with [`MAGIC`] or its framing is broken.
pub fn scan(pack: &[u8]) -> Option<Vec<PackRecord>> {
    if !pack.starts_with(MAGIC) {
        return None;
    }
    let mut records = Vec::new();
    let mut at = MAGIC.len();
    while at < pack.len() {
        if pack.len() - at < RECORD_HEADER_BYTES {
            return None;
        }
        let length = u32::from_le_bytes(pack[at + HASH_BYTES..at + RECORD_HEADER_BYTES].try_into().unwrap());
        if length as usize > pack.len() - at - RECORD_HEADER_BYTES {
            return None;
        }
        records.push(PackRecord {
            hash: pack[at..at + HASH_BYTES].try_into().unwrap(),
            offset: (at + RECORD_HEADER_BYTES) as u64,
            length,
        });
        at += RECORD_HEADER_BYTES + length as usize;
    }
    Some(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blob(text: &str) -> BlobBytes {
        let bytes = Bytes::copy_from_slice(text.as_bytes());
        BlobBytes { hash: *blake3::hash(&bytes).as_bytes(), bytes }
    }

    #[test]
    fn lay_parse_and_scan_agree() {
        let blobs = vec![blob("b"), blob("a"), blob("c")];
        let layout = lay(&blobs);
        let file: Vec<u8> = layout.pieces.iter().flat_map(|p| p.iter().copied()).collect();
        assert_eq!(file.len() as u64, layout.length);
        assert_eq!(*blake3::hash(&file).as_bytes(), layout.name);
        let scanned = scan(&file).unwrap();
        assert_eq!(scanned.len(), 3);
        for record in &scanned {
            let at = record.offset as usize;
            assert_eq!(*blake3::hash(&file[at..at + record.length as usize]).as_bytes(), record.hash);
        }
        let body = Bytes::from(file[MAGIC.len()..].to_vec());
        assert_eq!(parse_records(&body).unwrap().len(), 3);
        assert!(parse_records(&body.slice(..body.len() - 1)).is_none());
    }
}
