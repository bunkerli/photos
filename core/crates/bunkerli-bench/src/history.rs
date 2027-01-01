//! A vault's history as a person builds it over years: photo imports of a few photos at a time,
//! favourites, deletions, and Keep files added, renamed and deleted, each its own commit. The mix
//! comes from a seeded generator, so the same seed always makes the same steps (ids of folders the
//! engine makes are still random, which does not change the tree's size).

use std::path::PathBuf;

use bunkerli_app::session::VaultSession;
use bunkerli_core::cbor::Value;
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_core::tree::photo_index::{PhotoRecord, field, flag, record_key};
use bunkerli_core::vault::{Batch, Op, PathEntry};
use bunkerli_crypto::Result;
use bunkerli_photos::library_view::{THUMBS_FOLDER, index_path, library_path};
use bunkerli_photos::seed::picture;

pub const FILES_FOLDER: &str = "Files";
const THUMB_EDGE: u32 = 512;
const ORIGINAL_EDGE: u32 = 768;
const POOL: usize = 24;
/// 2021-01-01: the oldest photo.
const FIRST_CAPTURE_MS: u64 = 1_609_459_200_000;

/// splitmix64: small, fast and the same everywhere.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }

    pub fn id(&mut self) -> String {
        format!("{:016x}{:016x}", self.next(), self.next())
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len + 8);
        while out.len() < len {
            out.extend_from_slice(&self.next().to_le_bytes());
        }
        out.truncate(len);
        out
    }
}

fn jpeg(image: &image::RgbImage, quality: u8) -> Vec<u8> {
    use image::ImageEncoder;
    let mut out = std::io::Cursor::new(Vec::new());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
        .write_image(image.as_raw(), image.width(), image.height(), image::ExtendedColorType::Rgb8)
        .expect("a JPEG is encoded in memory");
    out.into_inner()
}

/// `base` with a comment segment holding `tag` after its start marker: a different file (and so
/// different blobs) for the cost of a copy instead of an encode.
fn tagged(base: &[u8], tag: &str) -> Vec<u8> {
    let len = (tag.len() + 2) as u16;
    let mut out = Vec::with_capacity(base.len() + tag.len() + 4);
    out.extend_from_slice(&base[..2]);
    out.extend_from_slice(&[0xff, 0xfe]);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(tag.as_bytes());
    out.extend_from_slice(&base[2..]);
    out
}

struct Pools {
    thumbs: Vec<Vec<u8>>,
    originals: Vec<Vec<u8>>,
}

impl Pools {
    fn new() -> Pools {
        let (mut thumbs, mut originals) = (Vec::new(), Vec::new());
        for n in 0..POOL {
            let (w, h) = if n % 5 == 0 { (ORIGINAL_EDGE * 3 / 4, ORIGINAL_EDGE) } else { (ORIGINAL_EDGE, ORIGINAL_EDGE * 3 / 4) };
            let original = picture(n, w, h);
            let thumb = image::imageops::resize(&original, THUMB_EDGE * w / w.max(h), THUMB_EDGE * h / w.max(h), image::imageops::FilterType::Triangle);
            originals.push(jpeg(&original, 72));
            thumbs.push(jpeg(&thumb, 70));
        }
        Pools { thumbs, originals }
    }
}

#[derive(Clone)]
struct Photo {
    id: String,
    name: String,
    record: PhotoRecord,
}

#[derive(Clone)]
struct File {
    path: Vec<String>,
    entry: TreeEntry,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Totals {
    pub commits: usize,
    pub photos: usize,
    pub files: usize,
    pub folders: usize,
}

fn file_entry(name: &str, hash: &str, size: u64, id: &str, modified: u64) -> TreeEntry {
    TreeEntry {
        name: name.into(),
        hash: hash.into(),
        kind: EntryKind::File,
        size: Some(size),
        count: None,
        id: Some(id.into()),
        modified: Some(modified),
        created: Some(modified),
        conflicts: Vec::new(),
        extra: Default::default(),
    }
}

fn thumbs_path() -> Vec<String> {
    let mut p = library_path();
    p.push(THUMBS_FOLDER.to_string());
    p
}

/// Makes commits on a vault the way its owner would, one step at a time. It only knows what it
/// made itself, so steps that change existing items (favourites, renames, deletions) pick among
/// those.
pub struct Writer<'a> {
    session: &'a VaultSession,
    scratch: PathBuf,
    rng: Rng,
    pools: Pools,
    root: Option<String>,
    photos: Vec<Photo>,
    files: Vec<File>,
    folders: Vec<Vec<String>>,
    clock_ms: u64,
    made: u64,
    pub totals: Totals,
}

impl<'a> Writer<'a> {
    /// A writer on the vault's current head. `clock_ms` is when its first photo was taken: a writer
    /// that adds to a generated history starts after it, so its photos are the newest.
    pub fn new(session: &'a VaultSession, seed: u64, clock_ms: Option<u64>) -> Result<Writer<'a>> {
        let scratch = session.dir.join("bench-scratch");
        std::fs::create_dir_all(&scratch)?;
        Ok(Writer {
            session,
            scratch,
            rng: Rng::new(seed),
            pools: Pools::new(),
            root: session.head_root()?,
            photos: Vec::new(),
            files: Vec::new(),
            folders: vec![vec![FILES_FOLDER.to_string()]],
            clock_ms: clock_ms.unwrap_or(FIRST_CAPTURE_MS),
            made: 0,
            totals: Totals::default(),
        })
    }

    pub fn clock_ms(&self) -> u64 {
        self.clock_ms
    }

    fn stage(&mut self, batch: &Batch, name: &str, bytes: &[u8]) -> Result<bunkerli_core::vault::FileAdded> {
        let path = self.scratch.join(name);
        std::fs::write(&path, bytes)?;
        let added = batch.add_file(&path, &Op::default());
        std::fs::remove_file(&path).ok();
        added
    }

    fn commit(&mut self, batch: Batch, root: String) -> Result<()> {
        batch.flush()?;
        self.session.commit(&root)?;
        self.root = Some(root);
        self.totals.commits += 1;
        Ok(())
    }

    /// One import of `count` photos: originals, thumbnails and their records, in one commit.
    /// Returns the new photos' record keys.
    pub fn import_photos(&mut self, count: usize) -> Result<Vec<String>> {
        let batch = self.session.engine().batch();
        let mut entries = Vec::new();
        let mut records = Vec::new();
        let mut keys = Vec::new();
        for _ in 0..count {
            self.made += 1;
            let id = self.rng.id();
            self.clock_ms += 600_000 + self.rng.below(6 * 3_600_000);
            let captured = self.clock_ms;
            let pick = self.rng.below(POOL as u64) as usize;
            // Named by id, as the apps name originals; another name sets every reader renaming.
            let name = format!("{id}.jpg");
            let original = tagged(&self.pools.originals[pick], &id);
            let added = self.stage(&batch, &name, &original)?;
            let thumb_name = format!("{id}.thumb");
            let thumb = tagged(&self.pools.thumbs[pick], &id);
            let thumb_added = self.stage(&batch, &thumb_name, &thumb)?;
            let mut path = library_path();
            path.push(name.clone());
            entries.push(PathEntry { path, entry: file_entry(&name, &added.hash, added.size, &id, captured) });
            let mut tpath = thumbs_path();
            tpath.push(thumb_name.clone());
            entries.push(PathEntry { path: tpath, entry: file_entry(&thumb_name, &thumb_added.hash, thumb_added.size, &self.rng.id(), captured) });
            let mut record = PhotoRecord { key: record_key(captured, &id), fields: Default::default() };
            record.fields.insert(field::THUMB, Value::Bytes(hex::decode(&thumb_added.hash).expect("a hash is hex")));
            keys.push(record.key.clone());
            records.push((record.key.clone(), Some(record.clone())));
            self.photos.push(Photo { id, name, record });
        }
        let root = batch.set_entries(self.root.as_deref(), entries, true)?;
        let root = batch.photo_index_put(Some(&root), &index_path(), records, Some(self.rng.id()))?.expect("a root");
        self.commit(batch, root)?;
        self.totals.photos += count;
        Ok(keys)
    }

    /// Turns favourite on or off for `count` of the photos this writer made.
    pub fn toggle_favourites(&mut self, count: usize) -> Result<()> {
        if self.photos.is_empty() {
            return self.import_photos(1).map(|_| ());
        }
        let batch = self.session.engine().batch();
        let mut records = Vec::new();
        for _ in 0..count {
            let at = self.rng.below(self.photos.len() as u64) as usize;
            let record = &mut self.photos[at].record;
            let flags = match record.fields.get(&field::FLAGS) {
                Some(Value::Uint(f)) => *f,
                _ => 0,
            };
            record.fields.insert(field::FLAGS, Value::Uint(flags ^ flag::FAVOURITE));
            records.push((record.key.clone(), Some(record.clone())));
        }
        let root = batch.photo_index_put(self.root.as_deref(), &index_path(), records, None)?.expect("a root");
        self.commit(batch, root)
    }

    pub fn delete_photo(&mut self) -> Result<()> {
        if self.photos.len() < 10 {
            return self.import_photos(1).map(|_| ());
        }
        let at = self.rng.below(self.photos.len() as u64) as usize;
        let photo = self.photos.swap_remove(at);
        let batch = self.session.engine().batch();
        let mut original = library_path();
        original.push(photo.name.clone());
        let mut thumb = thumbs_path();
        thumb.push(format!("{}.thumb", photo.id));
        let root = batch.remove_entries(self.root.as_deref(), vec![original, thumb])?;
        let root = batch.photo_index_put(Some(&root), &index_path(), vec![(photo.record.key.clone(), None)], None)?.expect("a root");
        self.commit(batch, root)?;
        self.totals.photos -= 1;
        Ok(())
    }

    /// Adds `count` files to `folder`, or to one of `Files` picked at random (now and then a new
    /// one first).
    pub fn add_files(&mut self, count: usize, folder: Option<Vec<String>>) -> Result<Vec<Vec<String>>> {
        if folder.is_none() && (self.folders.len() < 3 || self.rng.below(10) == 0) {
            let parent = self.folders[self.rng.below(self.folders.len() as u64) as usize].clone();
            let mut folder = if parent.len() > 3 { vec![FILES_FOLDER.to_string()] } else { parent };
            folder.push(format!("Folder {:03}", self.folders.len()));
            self.folders.push(folder);
            self.totals.folders += 1;
        }
        let folder = folder.unwrap_or_else(|| self.folders[self.rng.below(self.folders.len() as u64) as usize].clone());
        let batch = self.session.engine().batch();
        let mut entries = Vec::new();
        let mut paths = Vec::new();
        for _ in 0..count {
            self.made += 1;
            let ext = ["pdf", "txt", "docx", "xlsx", "png", "md"][self.rng.below(6) as usize];
            let name = format!("Document {:05}.{ext}", self.made);
            let size = 2_048 + self.rng.below(62 * 1024) as usize;
            let bytes = self.rng.bytes(size);
            let added = self.stage(&batch, &name, &bytes)?;
            let mut path = folder.clone();
            path.push(name.clone());
            let entry = file_entry(&name, &added.hash, added.size, &self.rng.id(), self.clock_ms);
            entries.push(PathEntry { path: path.clone(), entry: entry.clone() });
            paths.push(path.clone());
            self.files.push(File { path, entry });
        }
        let root = batch.set_entries(self.root.as_deref(), entries, true)?;
        self.commit(batch, root)?;
        self.totals.files += count;
        Ok(paths)
    }

    pub fn rename_file(&mut self) -> Result<()> {
        if self.files.is_empty() {
            return self.add_files(1, None).map(|_| ());
        }
        let at = self.rng.below(self.files.len() as u64) as usize;
        let file = self.files[at].clone();
        let mut renamed = file.clone();
        let name = format!("Renamed {:05} {}", self.made, file.entry.name);
        self.made += 1;
        *renamed.path.last_mut().unwrap() = name.clone();
        renamed.entry.name = name;
        let batch = self.session.engine().batch();
        let root = batch.remove_entries(self.root.as_deref(), vec![file.path.clone()])?;
        let root = batch.set_entries(Some(&root), vec![PathEntry { path: renamed.path.clone(), entry: renamed.entry.clone() }], true)?;
        self.commit(batch, root)?;
        self.files[at] = renamed;
        Ok(())
    }

    pub fn delete_file(&mut self) -> Result<()> {
        if self.files.len() < 10 {
            return self.add_files(1, None).map(|_| ());
        }
        let at = self.rng.below(self.files.len() as u64) as usize;
        let file = self.files.swap_remove(at);
        let batch = self.session.engine().batch();
        let root = batch.remove_entries(self.root.as_deref(), vec![file.path])?;
        self.commit(batch, root)?;
        self.totals.files -= 1;
        Ok(())
    }

    /// One commit's worth of activity, picked by the mix: 55% photo imports of 1–4, 15%
    /// favourites, 3% photo deletions, 20% Keep uploads of 1–3, 4% renames, 3% file deletions.
    pub fn random_step(&mut self) -> Result<()> {
        match self.rng.below(100) {
            0..55 => {
                let n = 1 + self.rng.below(4) as usize;
                self.import_photos(n).map(|_| ())
            }
            55..70 => {
                let n = 1 + self.rng.below(3) as usize;
                self.toggle_favourites(n)
            }
            70..73 => self.delete_photo(),
            73..93 => {
                let n = 1 + self.rng.below(3) as usize;
                self.add_files(n, None).map(|_| ())
            }
            93..97 => self.rename_file(),
            _ => self.delete_file(),
        }
    }
}

impl Drop for Writer<'_> {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.scratch).ok();
    }
}
