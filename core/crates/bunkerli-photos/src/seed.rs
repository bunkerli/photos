//! Fills a vault with synthetic photos, for trying the Photos app without a real library:
//! JPEG originals and thumbnails in `Photos`, a record for each in `.photos.v1`, and one
//! commit.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::{ImageEncoder, RgbImage};
use bunkerli_core::cbor::Value;
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_core::tree::photo_index::{PhotoRecord, field, flag, record_key};
use bunkerli_core::vault::{Op, PathEntry, random_id};
use bunkerli_crypto::Result;

use crate::library_view::{THUMBS_FOLDER, index_path, library_path};
use crate::model::original_name_for;
use crate::xmp::{SidecarData, build_xmp};
use bunkerli_app::session::VaultSession;

mod scenes;

pub struct SeedOptions {
    pub count: usize,
    pub original_edge: u32,
    pub thumb_edge: u32,
    /// The newest photo was taken this long before now.
    pub newest_ms: u64,
    /// Photos are this far apart in time.
    pub spacing_ms: u64,
    /// Gives each photo a place: home in Toronto, with a week in Paris and five days in Rome.
    pub located: bool,
    /// Video files to add as the newest items, with a synthetic poster each.
    pub videos: Vec<std::path::PathBuf>,
    /// Picture files to add as the newest items, each with a thumbnail made from it.
    pub photos: Vec<std::path::PathBuf>,
    /// Live photos (a still and its motion clip) to add after `photos`.
    pub live: Vec<(std::path::PathBuf, std::path::PathBuf)>,
    /// The synthetic pictures start at this number, so a later seed adds different-looking ones.
    pub first: usize,
    /// Makes a few photos again from earlier ones ([`REMAKES`]), so the duplicates screen has an
    /// exact copy, a likely duplicate and a group of similar shots.
    pub duplicates: bool,
}

/// How a photo is made again from another.
#[derive(Clone, Copy, Debug)]
pub enum Remake {
    /// The same file.
    Exact,
    /// The same picture, smaller and compressed harder: a likely duplicate.
    Smaller,
    /// The same scene a little closer and moved over, as the next shot of a burst: similar.
    Shifted(u32),
}

/// With [`SeedOptions::duplicates`]: (photo, the earlier photo it is made from, how), all below
/// the first screen of the timeline.
pub const REMAKES: &[(usize, usize, Remake)] = &[(31, 30, Remake::Exact), (42, 41, Remake::Smaller), (50, 49, Remake::Shifted(1)), (51, 49, Remake::Shifted(2))];

fn shape(n: usize, edge: u32) -> (u32, u32) {
    if n % 5 == 0 { (edge * 3 / 4, edge) } else { (edge, edge * 3 / 4) }
}

/// Photo `n` of a seed, `(picture, JPEG quality, how long before its source it was taken)`.
pub fn seed_picture(n: usize, first: usize, edge: u32, duplicates: bool) -> (RgbImage, u8, Option<(usize, u64)>) {
    let remake = REMAKES.iter().find(|r| duplicates && r.0 == n);
    let Some(&(_, source, how)) = remake else {
        let (w, h) = shape(n, edge);
        return (picture(n + first, w, h), 72, None);
    };
    let (w, h) = shape(source, edge);
    match how {
        Remake::Exact => (picture(source + first, w, h), 72, Some((source, 1_000))),
        Remake::Smaller => (picture(source + first, w * 5 / 8, h * 5 / 8), 50, Some((source, 1_000))),
        Remake::Shifted(k) => {
            let (bw, bh) = (w * 103 / 100, h * 103 / 100);
            let big = picture(source + first, bw, bh);
            let (x, y) = ((bw - w) * k / 3, (bh - h) / 2);
            (image::imageops::crop_imm(&big, x, y, w, h).to_image(), 72, Some((source, k as u64 * 4_000)))
        }
    }
}

impl Default for SeedOptions {
    fn default() -> Self {
        SeedOptions { count: 200, original_edge: 1280, thumb_edge: 640, newest_ms: 1_760_000_000_000, spacing_ms: 3_600_000, located: false, videos: Vec::new(), photos: Vec::new(), live: Vec::new(), first: 0, duplicates: false }
    }
}

/// A flat, cartoon-like scene that is different for each `n` and easy to tell apart at a glance:
/// mountains, hills, a beach, a lake, a forest, a night sky, a desert, a city, birds, a sailboat,
/// balloons, flowers or a lighthouse, by day, at dusk or at night. The same `n` gives the same
/// picture at any size.
pub fn picture(n: usize, width: u32, height: u32) -> RgbImage {
    scenes::render(n, width, height)
}

fn jpeg(image: &RgbImage, quality: u8) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    JpegEncoder::new_with_quality(&mut out, quality)
        .write_image(image.as_raw(), image.width(), image.height(), image::ExtendedColorType::Rgb8)
        .expect("a JPEG is encoded in memory");
    out.into_inner()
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

/// Adds `options.count` photos to the session's vault and commits them. Returns the new root.
pub fn seed(session: &VaultSession, options: &SeedOptions) -> Result<String> {
    let engine = session.engine();
    let batch = engine.batch();
    let scratch = session.dir.join("seed-scratch");
    std::fs::create_dir_all(&scratch)?;
    let mut entries = Vec::new();
    let mut records = Vec::new();
    let (lib, thumbs) = (library_path(), {
        let mut p = library_path();
        p.push(THUMBS_FOLDER.to_string());
        p
    });
    // Each original is named by its id with the name it came with in its sidecar, as an import
    // names it, so a device opening the vault has nothing to rename (`original_names`).
    let named = |id: &str, came_as: &str, captured: u64| -> Result<(String, PathEntry)> {
        let meta_name = crate::model::meta_name_for(id);
        let meta_path = scratch.join(&meta_name);
        std::fs::write(&meta_path, build_xmp(&SidecarData { original_file_name: Some(came_as.into()), ..Default::default() }))?;
        let meta_added = batch.add_file(&meta_path, &Op::default())?;
        std::fs::remove_file(&meta_path).ok();
        let mut path = library_path();
        path.push(crate::model::META_FOLDER.to_string());
        path.push(meta_name.clone());
        Ok((original_name_for(id, came_as), PathEntry { path, entry: file_entry(&meta_name, &meta_added.hash, meta_added.size, &random_id(), captured) }))
    };
    let checked = flag::XMP | flag::STACK_CHECKED | flag::GEO_CHECKED;
    for n in 0..options.count {
        let id = random_id();
        let (original, quality, source) = seed_picture(n, options.first, options.original_edge, options.duplicates);
        let captured = match source {
            Some((source, before)) => options.newest_ms - source as u64 * options.spacing_ms - before,
            None => options.newest_ms - n as u64 * options.spacing_ms,
        };
        let (w, h) = (original.width(), original.height());
        let thumb_h = options.thumb_edge * h / w.max(h);
        let thumb_w = options.thumb_edge * w / w.max(h);
        let thumb = image::imageops::resize(&original, thumb_w, thumb_h, image::imageops::FilterType::Triangle);

        let came_as = format!("IMG_{}_{:05}.jpg", &id[..4], n + options.first + 1);
        let (name, meta) = named(&id, &came_as, captured)?;
        entries.push(meta);
        let original_bytes = jpeg(&original, quality);
        let original_path = scratch.join(&name);
        std::fs::write(&original_path, &original_bytes)?;
        let added = batch.add_file(&original_path, &Op::default())?;

        let thumb_name = format!("{id}.thumb");
        let thumb_bytes = jpeg(&thumb, 70);
        let thumb_path = scratch.join(&thumb_name);
        std::fs::write(&thumb_path, &thumb_bytes)?;
        let thumb_added = batch.add_file(&thumb_path, &Op::default())?;

        let mut path = lib.clone();
        path.push(name.clone());
        entries.push(PathEntry { path, entry: file_entry(&name, &added.hash, added.size, &id, captured) });
        let mut tpath = thumbs.clone();
        tpath.push(thumb_name.clone());
        entries.push(PathEntry { path: tpath, entry: file_entry(&thumb_name, &thumb_added.hash, thumb_added.size, &random_id(), captured) });

        let mut record = PhotoRecord { key: record_key(captured, &id), fields: Default::default() };
        record.fields.insert(field::THUMB, Value::Bytes(hex::decode(&thumb_added.hash).expect("a hash is hex")));
        record.fields.insert(field::FLAGS, Value::Uint(checked | if n % 11 == 0 { flag::FAVOURITE } else { 0 }));
        if options.located {
            let day = (options.newest_ms - captured) / 86_400_000;
            let (lat, lon) = match day {
                20..=26 => (488_566, 23_522),
                60..=64 => (419_028, 124_964),
                _ => (436_532, -793_832),
            };
            let jitter = (n % 7) as i64 * 30;
            record.fields.insert(field::LOCATION, Value::Array(vec![Value::int(lat + jitter), Value::int(lon - jitter)]));
        }
        records.push((record.key.clone(), Some(record)));
        std::fs::remove_file(&original_path).ok();
        std::fs::remove_file(&thumb_path).ok();
    }
    let pictures = options.photos.iter().map(|p| (p, None)).chain(options.live.iter().map(|(still, clip)| (still, Some(clip))));
    for (n, (picture, clip)) in pictures.enumerate() {
        let id = random_id();
        let captured = options.newest_ms + (options.videos.len() as u64 + n as u64 + 1) * options.spacing_ms;
        let extension = picture.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_else(|| "jpg".into());
        let (name, meta) = named(&id, &format!("IMG_{}_{:05}.{extension}", &id[..4], n + 1), captured)?;
        entries.push(meta);
        let added = batch.add_file(picture, &Op::default())?;
        let decoded = image::open(picture).map_err(|e| bunkerli_store::Error::Format(e.to_string()))?.to_rgb8();
        let (w, h) = (decoded.width(), decoded.height());
        let thumb = image::imageops::resize(&decoded, options.thumb_edge * w / w.max(h), options.thumb_edge * h / w.max(h), image::imageops::FilterType::Triangle);
        let thumb_name = format!("{id}.thumb");
        let thumb_path = scratch.join(&thumb_name);
        std::fs::write(&thumb_path, jpeg(&thumb, 80))?;
        let thumb_added = batch.add_file(&thumb_path, &Op::default())?;
        let mut path = lib.clone();
        path.push(name.clone());
        entries.push(PathEntry { path, entry: file_entry(&name, &added.hash, added.size, &id, captured) });
        let mut tpath = thumbs.clone();
        tpath.push(thumb_name.clone());
        entries.push(PathEntry { path: tpath, entry: file_entry(&thumb_name, &thumb_added.hash, thumb_added.size, &random_id(), captured) });
        let mut record = PhotoRecord { key: record_key(captured, &id), fields: Default::default() };
        record.fields.insert(field::THUMB, Value::Bytes(hex::decode(&thumb_added.hash).expect("a hash is hex")));
        record.fields.insert(field::FLAGS, Value::Uint(checked));
        if let Some(clip) = clip {
            let extension = clip.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_else(|| "mov".into());
            let clip_name = crate::model::live_name_for(&id, &extension);
            let clip_added = batch.add_file(clip, &Op::default())?;
            let mut cpath = lib.clone();
            cpath.push(crate::model::LIVE_FOLDER.to_string());
            cpath.push(clip_name.clone());
            entries.push(PathEntry { path: cpath, entry: file_entry(&clip_name, &clip_added.hash, clip_added.size, &random_id(), captured) });
            record.fields.insert(field::FLAGS, Value::Uint(checked | flag::LIVE));
        }
        records.push((record.key.clone(), Some(record)));
        std::fs::remove_file(&thumb_path).ok();
    }
    for (n, video) in options.videos.iter().enumerate() {
        let id = random_id();
        let captured = options.newest_ms + (n as u64 + 1) * options.spacing_ms;
        let extension = video.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_else(|| "mov".into());
        let (name, meta) = named(&id, &format!("MOV_{}_{:05}.{extension}", &id[..4], n + 1), captured)?;
        entries.push(meta);
        let added = batch.add_file(video, &Op::default())?;
        let poster = picture(n + 7, options.thumb_edge, options.thumb_edge * 9 / 16);
        let thumb_name = format!("{id}.thumb");
        let thumb_path = scratch.join(&thumb_name);
        std::fs::write(&thumb_path, jpeg(&poster, 70))?;
        let thumb_added = batch.add_file(&thumb_path, &Op::default())?;
        let mut path = lib.clone();
        path.push(name.clone());
        entries.push(PathEntry { path, entry: file_entry(&name, &added.hash, added.size, &id, captured) });
        let mut tpath = thumbs.clone();
        tpath.push(thumb_name.clone());
        entries.push(PathEntry { path: tpath, entry: file_entry(&thumb_name, &thumb_added.hash, thumb_added.size, &random_id(), captured) });
        let mut record = PhotoRecord { key: record_key(captured, &id), fields: Default::default() };
        record.fields.insert(field::THUMB, Value::Bytes(hex::decode(&thumb_added.hash).expect("a hash is hex")));
        record.fields.insert(field::FLAGS, Value::Uint(checked));
        records.push((record.key.clone(), Some(record)));
        std::fs::remove_file(&thumb_path).ok();
    }
    let head = session.head_root()?;
    let root = batch.set_entries(head.as_deref(), entries, true)?;
    let root = batch.photo_index_put(Some(&root), &index_path(), records, Some(random_id()))?.expect("a root");
    batch.flush()?;
    session.commit(&root)?;
    std::fs::remove_dir_all(&scratch).ok();
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::duplicates::{MAX_ASPECT_DIFFERENCE, MIN_CLOSE_FRACTION, MIN_PIXEL_CORRELATION, MIN_SIMILAR_CORRELATION, SIMILAR_HASH_DISTANCE};
    use bunkerli_core::phash;

    fn files(n: usize) -> (Vec<u8>, Vec<u8>) {
        let o = SeedOptions::default();
        let (original, quality, _) = seed_picture(n, 0, o.original_edge, true);
        let (w, h) = (original.width(), original.height());
        let thumb = image::imageops::resize(&original, o.thumb_edge * w / w.max(h), o.thumb_edge * h / w.max(h), image::imageops::FilterType::Triangle);
        (jpeg(&original, quality), jpeg(&thumb, 70))
    }

    #[test]
    fn each_remake_lands_in_its_section_of_the_duplicates_screen() {
        for &(n, source, how) in REMAKES {
            let ((copy, copy_thumb), (original, thumb)) = (files(n), files(source));
            let bits = phash::distance(phash::hash_bytes(&copy_thumb).unwrap().hash, phash::hash_bytes(&thumb).unwrap().hash);
            let c = phash::compare_bytes(&copy_thumb, &thumb).unwrap();
            let same = f64::from(c.pixel_correlation) >= MIN_PIXEL_CORRELATION && f64::from(c.close_fraction) >= MIN_CLOSE_FRACTION && f64::from(c.aspect_difference) <= MAX_ASPECT_DIFFERENCE;
            match how {
                Remake::Exact => assert_eq!(copy, original),
                Remake::Smaller => assert!(bits <= SIMILAR_HASH_DISTANCE && same),
                Remake::Shifted(_) => assert!(bits <= SIMILAR_HASH_DISTANCE && f64::from(c.correlation) >= MIN_SIMILAR_CORRELATION && !same),
            }
        }
    }
}
