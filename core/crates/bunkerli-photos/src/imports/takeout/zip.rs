//! Reads one zip file without loading it (`zip_reader.dart`): the central directory up front
//! (`entries`), and each entry streamed to disk on request. Handles zip64 (Takeout parts are
//! several GB) and the stored and deflate methods; anything else is reported when that entry is
//! extracted.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use flate2::read::DeflateDecoder;

/// The largest entry read into memory; a Takeout's JSON files are a few KB.
const MAX_TEXT: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct ZipEntry {
    pub name: String,
    pub method: u16,
    pub crc32: u32,
    pub compressed_size: u64,
    pub size: u64,
    pub local_offset: u64,
}

impl ZipEntry {
    pub fn is_directory(&self) -> bool {
        self.name.ends_with('/')
    }
}

pub struct ZipReader {
    path: std::path::PathBuf,
    pub entries: Vec<ZipEntry>,
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

fn decode_name(bytes: &[u8], utf8: bool) -> String {
    if utf8 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

impl ZipReader {
    pub fn open(path: &Path) -> Result<ZipReader, String> {
        let io = |e: std::io::Error| e.to_string();
        let mut file = File::open(path).map_err(io)?;
        let length = file.metadata().map_err(io)?.len();
        let tail_size = length.min(65557);
        file.seek(SeekFrom::Start(length - tail_size)).map_err(io)?;
        let mut tail = vec![0u8; tail_size as usize];
        file.read_exact(&mut tail).map_err(io)?;
        let eocd = (0..tail.len().saturating_sub(21)).rev().find(|&i| tail[i..i + 4] == [0x50, 0x4b, 5, 6]).ok_or("Not a zip file.")?;
        let record = &tail[eocd..];
        let mut count = u64::from(u16_at(record, 10));
        let mut directory_size = u64::from(u32_at(record, 12));
        let mut directory_offset = u64::from(u32_at(record, 16));
        if count == 0xFFFF || directory_size == 0xFFFF_FFFF || directory_offset == 0xFFFF_FFFF {
            let locator_at = (length - tail_size + eocd as u64).checked_sub(20).ok_or("Damaged zip64 directory.")?;
            file.seek(SeekFrom::Start(locator_at)).map_err(io)?;
            let mut locator = [0u8; 20];
            file.read_exact(&mut locator).map_err(io)?;
            if u32_at(&locator, 0) != 0x0706_4b50 {
                return Err("Damaged zip64 directory.".into());
            }
            file.seek(SeekFrom::Start(u64_at(&locator, 8))).map_err(io)?;
            let mut z64 = [0u8; 56];
            file.read_exact(&mut z64).map_err(io)?;
            if u32_at(&z64, 0) != 0x0606_4b50 {
                return Err("Damaged zip64 directory.".into());
            }
            count = u64_at(&z64, 32);
            directory_size = u64_at(&z64, 40);
            directory_offset = u64_at(&z64, 48);
        }
        if directory_offset.checked_add(directory_size).is_none_or(|end| end > length) || count > directory_size / 46 {
            return Err("Damaged zip directory.".into());
        }
        file.seek(SeekFrom::Start(directory_offset)).map_err(io)?;
        let mut directory = vec![0u8; directory_size as usize];
        file.read_exact(&mut directory).map_err(io)?;
        let mut entries = Vec::with_capacity(count as usize);
        let mut at = 0usize;
        for _ in 0..count {
            if at + 46 > directory.len() || u32_at(&directory, at) != 0x0201_4b50 {
                return Err("Damaged zip directory.".into());
            }
            let flags = u16_at(&directory, at + 8);
            let method = u16_at(&directory, at + 10);
            let crc = u32_at(&directory, at + 16);
            let mut compressed = u64::from(u32_at(&directory, at + 20));
            let mut size = u64::from(u32_at(&directory, at + 24));
            let name_length = usize::from(u16_at(&directory, at + 28));
            let extra_length = usize::from(u16_at(&directory, at + 30));
            let comment_length = usize::from(u16_at(&directory, at + 32));
            let mut offset = u64::from(u32_at(&directory, at + 42));
            if at + 46 + name_length + extra_length > directory.len() {
                return Err("Damaged zip directory.".into());
            }
            let name = decode_name(&directory[at + 46..at + 46 + name_length], flags & 0x800 != 0);
            let mut extra = at + 46 + name_length;
            let extra_end = extra + extra_length;
            while extra + 4 <= extra_end {
                let id = u16_at(&directory, extra);
                let length = usize::from(u16_at(&directory, extra + 2));
                if id == 1 {
                    let mut field = extra + 4;
                    for value in [&mut size, &mut compressed, &mut offset] {
                        if *value == 0xFFFF_FFFF {
                            if field + 8 > extra_end {
                                return Err("Damaged zip directory.".into());
                            }
                            *value = u64_at(&directory, field);
                            field += 8;
                        }
                    }
                }
                extra += 4 + length;
            }
            entries.push(ZipEntry { name, method, crc32: crc, compressed_size: compressed, size, local_offset: offset });
            at += 46 + name_length + extra_length + comment_length;
        }
        Ok(ZipReader { path: path.into(), entries })
    }

    /// The bytes of `entry`, decompressed, handed to `sink` as they arrive; an error once there are
    /// more than the zip says the entry has.
    fn content(&self, entry: &ZipEntry, sink: &mut dyn FnMut(&[u8]) -> Result<(), String>) -> Result<(), String> {
        let io = |e: std::io::Error| e.to_string();
        let mut file = File::open(&self.path).map_err(io)?;
        file.seek(SeekFrom::Start(entry.local_offset)).map_err(io)?;
        let mut header = [0u8; 30];
        file.read_exact(&mut header).map_err(io)?;
        if u32_at(&header, 0) != 0x0403_4b50 {
            return Err(format!("Damaged zip entry {}.", entry.name));
        }
        let start = entry.local_offset.saturating_add(30) + u64::from(u16_at(&header, 26)) + u64::from(u16_at(&header, 28));
        file.seek(SeekFrom::Start(start)).map_err(io)?;
        let raw = file.take(entry.compressed_size);
        let mut reader: Box<dyn Read> = match entry.method {
            0 => Box::new(raw),
            8 => Box::new(DeflateDecoder::new(raw)),
            other => return Err(format!("Unsupported compression ({other}) in {}.", entry.name)),
        };
        let mut buffer = vec![0u8; 256 * 1024];
        let mut left = entry.size;
        loop {
            let n = reader.read(&mut buffer).map_err(io)?;
            if n == 0 {
                return Ok(());
            }
            left = left.checked_sub(n as u64).ok_or_else(|| format!("{} is larger than its zip file says.", entry.name))?;
            sink(&buffer[..n])?;
        }
    }

    /// Writes `entry` to `dest`, checking its CRC; `on_bytes` hears each chunk written.
    pub fn extract(&self, entry: &ZipEntry, dest: &Path, on_bytes: &dyn Fn(u64)) -> Result<(), String> {
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = File::create(dest).map_err(|e| e.to_string())?;
        let mut crc = crc32fast::Hasher::new();
        let written = self.content(entry, &mut |chunk| {
            crc.update(chunk);
            out.write_all(chunk).map_err(|e| e.to_string())?;
            on_bytes(chunk.len() as u64);
            Ok(())
        });
        drop(out);
        written.map_err(|e| {
            let _ = std::fs::remove_file(dest);
            e
        })?;
        if crc.finalize() != entry.crc32 {
            let _ = std::fs::remove_file(dest);
            return Err(format!("{} is damaged (checksum mismatch).", entry.name));
        }
        Ok(())
    }

    pub fn read_text(&self, entry: &ZipEntry) -> Result<String, String> {
        if entry.size > MAX_TEXT {
            return Err(format!("{} is too large to read.", entry.name));
        }
        let mut bytes = Vec::new();
        self.content(entry, &mut |chunk| {
            bytes.extend_from_slice(chunk);
            Ok(())
        })?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::DeflateEncoder;

    /// A zip with one stored and one deflated entry, written by hand.
    pub fn make_zip(path: &Path, files: &[(&str, &[u8], bool)]) {
        let mut out = Vec::new();
        let mut directory = Vec::new();
        for (name, data, deflate) in files {
            let offset = out.len() as u32;
            let packed = if *deflate {
                let mut e = DeflateEncoder::new(Vec::new(), Compression::default());
                e.write_all(data).unwrap();
                e.finish().unwrap()
            } else {
                data.to_vec()
            };
            let crc = crc32fast::hash(data);
            let method: u16 = if *deflate { 8 } else { 0 };
            out.extend(0x0403_4b50u32.to_le_bytes());
            out.extend([20, 0, 0, 0]);
            out.extend(method.to_le_bytes());
            out.extend([0, 0, 0, 0]);
            out.extend(crc.to_le_bytes());
            out.extend((packed.len() as u32).to_le_bytes());
            out.extend((data.len() as u32).to_le_bytes());
            out.extend((name.len() as u16).to_le_bytes());
            out.extend([0, 0]);
            out.extend(name.as_bytes());
            out.extend(&packed);
            directory.extend(0x0201_4b50u32.to_le_bytes());
            directory.extend([20, 0, 20, 0, 0, 0]);
            directory.extend(method.to_le_bytes());
            directory.extend([0, 0, 0, 0]);
            directory.extend(crc.to_le_bytes());
            directory.extend((packed.len() as u32).to_le_bytes());
            directory.extend((data.len() as u32).to_le_bytes());
            directory.extend((name.len() as u16).to_le_bytes());
            directory.extend([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            directory.extend(offset.to_le_bytes());
            directory.extend(name.as_bytes());
        }
        let at = out.len() as u32;
        out.extend(&directory);
        out.extend(0x0605_4b50u32.to_le_bytes());
        out.extend([0, 0, 0, 0]);
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((directory.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend([0, 0]);
        std::fs::write(path, out).unwrap();
    }

    #[test]
    fn entries_are_listed_and_extracted_with_their_checksums() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("t.zip");
        let big: Vec<u8> = (0..100_000u32).flat_map(|n| n.to_le_bytes()).collect();
        make_zip(&zip, &[("Takeout/a.json", br#"{"title":"a"}"#, false), ("Takeout/Photos/big.bin", &big, true), ("Takeout/dir/", b"", false)]);
        let reader = ZipReader::open(&zip).unwrap();
        assert_eq!(reader.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Takeout/a.json", "Takeout/Photos/big.bin", "Takeout/dir/"]);
        assert!(reader.entries[2].is_directory());
        assert_eq!(reader.read_text(&reader.entries[0]).unwrap(), r#"{"title":"a"}"#);
        let out = dir.path().join("out/big.bin");
        let seen = std::sync::atomic::AtomicU64::new(0);
        reader.extract(&reader.entries[1], &out, &|n| {
            seen.fetch_add(n, std::sync::atomic::Ordering::SeqCst);
        })
        .unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), big);
        assert_eq!(seen.load(std::sync::atomic::Ordering::SeqCst), big.len() as u64);
    }

    #[test]
    fn a_zip_that_lies_about_its_sizes_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("t.zip");
        make_zip(&zip, &[("x.bin", &[0u8; 900_000], true)]);
        let good = std::fs::read(&zip).unwrap();
        let central = good.windows(4).position(|w| w == [0x50, 0x4b, 1, 2]).unwrap();
        let end = good.windows(4).position(|w| w == [0x50, 0x4b, 5, 6]).unwrap();
        let open = |at: usize, value: &[u8]| {
            let mut bytes = good.clone();
            bytes[at..at + value.len()].copy_from_slice(value);
            std::fs::write(&zip, bytes).unwrap();
            ZipReader::open(&zip)
        };

        let reader = open(central + 24, &100u32.to_le_bytes()).unwrap();
        let out = dir.path().join("x.bin");
        assert!(reader.extract(&reader.entries[0], &out, &|_| {}).unwrap_err().contains("larger than"));
        assert!(!out.exists());
        assert!(reader.read_text(&reader.entries[0]).is_err());

        for (what, at, value) in [
            ("directory size", end + 12, 0xFFFF_FFF0u32.to_le_bytes().to_vec()),
            ("directory offset", end + 16, 0xFFFF_FFF0u32.to_le_bytes().to_vec()),
            ("entry count", end + 10, 0xFFF0u16.to_le_bytes().to_vec()),
            ("name length", central + 28, 0xFFF0u16.to_le_bytes().to_vec()),
            ("extra length", central + 30, 0xFFF0u16.to_le_bytes().to_vec()),
        ] {
            assert!(open(at, &value).is_err(), "{what}");
        }
    }

    #[test]
    fn damage_is_noticed() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("t.zip");
        make_zip(&zip, &[("x.bin", &[7u8; 5000], false)]);
        let mut bytes = std::fs::read(&zip).unwrap();
        bytes[60] ^= 0xFF;
        std::fs::write(&zip, bytes).unwrap();
        let reader = ZipReader::open(&zip).unwrap();
        let out = dir.path().join("x.bin");
        assert!(reader.extract(&reader.entries[0], &out, &|_| {}).unwrap_err().contains("damaged"));
        assert!(!out.exists(), "a damaged file is not left behind");
        assert!(ZipReader::open(&dir.path().join("missing.zip")).is_err());
        std::fs::write(dir.path().join("no.zip"), b"nothing like a zip file at all, really").unwrap();
        assert_eq!(ZipReader::open(&dir.path().join("no.zip")).err().as_deref(), Some("Not a zip file."));
    }
}
