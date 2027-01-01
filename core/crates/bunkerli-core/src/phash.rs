//! Perceptual hashes for finding the same picture in different files: the DCT hash of the
//! pHash family. A picture is reduced to 32x32 grey levels, transformed with a 2-D DCT, and the
//! 8x8 block of low frequencies after the first row and column is compared to its median, one
//! bit each. Re-encoded, resized or lightly edited copies differ in few bits, so similarity is
//! the Hamming distance between hashes. Spec: features.md, "Duplicate photos (perceptual)".

use std::sync::OnceLock;

use image::imageops::FilterType;

use crate::error::{Error, Result};

const SIDE: usize = 32;
const BLOCK: usize = 8;

/// A hash, with the size of the picture it was made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hashed {
    pub hash: u64,
    pub width: u32,
    pub height: u32,
}

fn cosines() -> &'static [[f32; SIDE]; BLOCK + 1] {
    static TABLE: OnceLock<[[f32; SIDE]; BLOCK + 1]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut t = [[0f32; SIDE]; BLOCK + 1];
        for (k, row) in t.iter_mut().enumerate() {
            for (n, v) in row.iter_mut().enumerate() {
                *v = ((std::f64::consts::PI / SIDE as f64) * (n as f64 + 0.5) * k as f64).cos() as f32;
            }
        }
        t
    })
}

/// The hash of a [`SIDE`]x[`SIDE`] grey picture, row-major.
pub fn hash_grey(pixels: &[f32]) -> u64 {
    assert_eq!(pixels.len(), SIDE * SIDE);
    let c = cosines();
    let mut rows = [[0f32; BLOCK + 1]; SIDE];
    for (y, out) in rows.iter_mut().enumerate() {
        for (u, o) in out.iter_mut().enumerate() {
            *o = (0..SIDE).map(|x| pixels[y * SIDE + x] * c[u][x]).sum();
        }
    }
    let mut coefficients = [0f32; BLOCK * BLOCK];
    for v in 1..=BLOCK {
        for u in 1..=BLOCK {
            coefficients[(v - 1) * BLOCK + (u - 1)] = (0..SIDE).map(|y| rows[y][u] * c[v][y]).sum();
        }
    }
    let mut sorted = coefficients;
    sorted.sort_by(f32::total_cmp);
    let median = (sorted[BLOCK * BLOCK / 2 - 1] + sorted[BLOCK * BLOCK / 2]) / 2.0;
    coefficients.iter().enumerate().fold(0u64, |h, (i, v)| if *v > median { h | 1 << i } else { h })
}

fn hash_image(img: &image::DynamicImage) -> Hashed {
    let small = img.resize_exact(SIDE as u32, SIDE as u32, FilterType::Lanczos3).to_luma8();
    let pixels: Vec<f32> = small.pixels().map(|p| f32::from(p.0[0])).collect();
    Hashed { hash: hash_grey(&pixels), width: img.width(), height: img.height() }
}

/// Decodes an encoded picture (JPEG, PNG or WebP) and hashes it.
pub fn hash_bytes(bytes: &[u8]) -> Result<Hashed> {
    let img = image::load_from_memory(bytes).map_err(|e| Error::Format(format!("cannot decode the picture: {e}")))?;
    Ok(hash_image(&img))
}

pub fn hash_file(path: &str) -> Result<Hashed> {
    hash_bytes(&crate::fsx::read(path)?)
}

/// The pixel size of a picture from the start of its file: JPEG, PNG, WebP and the like through
/// the decoder's header reading, and HEIC/AVIF from the largest `ispe` box (a tiled picture's
/// tiles are smaller than the whole). Orientation is not applied.
pub fn image_size(prefix: &[u8]) -> Option<(u32, u32)> {
    let guessed = image::ImageReader::new(std::io::Cursor::new(prefix)).with_guessed_format().ok()?;
    if guessed.format().is_some() {
        return guessed.into_dimensions().ok();
    }
    let mut best: Option<(u32, u32)> = None;
    for at in prefix.windows(4).enumerate().filter(|(_, w)| *w == b"ispe").map(|(i, _)| i) {
        let Some(body) = prefix.get(at + 8..at + 16) else { continue };
        let (w, h) = (u32::from_be_bytes(body[..4].try_into().ok()?), u32::from_be_bytes(body[4..].try_into().ok()?));
        if w > 0 && h > 0 && best.is_none_or(|(bw, bh)| u64::from(w) * u64::from(h) > u64::from(bw) * u64::from(bh)) {
            best = Some((w, h));
        }
    }
    best
}

/// How alike two pictures are, in grey and with each normalised to zero mean and unit variance,
/// so a different compression, brightness, contrast or a slight colour change hardly matters.
/// `correlation` and `rms_difference` are of both reduced to [`COMPARE_SIDE`] squares: whether
/// they show the same scene. `pixel_correlation` and `close_fraction` are of every pixel of the
/// thumbnails (the larger brought down to the smaller's size): whether they are the same picture,
/// since another frame of the scene, shifted or with something moved, no longer lines up. Both
/// are 0 when the shapes differ. `aspect_difference` is the relative difference of the
/// width/height ratios.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comparison {
    pub correlation: f32,
    pub rms_difference: f32,
    pub pixel_correlation: f32,
    pub close_fraction: f32,
    pub aspect_difference: f32,
}

const COMPARE_SIDE: u32 = 64;

/// What a normalised pixel may differ by (in standard deviations of the picture) to count as
/// unchanged.
const CLOSE: f32 = 0.3;

fn normalise(pixels: impl Iterator<Item = u8>) -> Vec<f32> {
    let pixels: Vec<f32> = pixels.map(f32::from).collect();
    let n = pixels.len().max(1) as f32;
    let mean = pixels.iter().sum::<f32>() / n;
    let deviation = (pixels.iter().map(|p| (p - mean).powi(2)).sum::<f32>() / n).sqrt();
    pixels.iter().map(|p| if deviation > 0.0 { (p - mean) / deviation } else { 0.0 }).collect()
}

fn normalised_grey(img: &image::DynamicImage, width: u32, height: u32) -> Vec<f32> {
    normalise(img.resize_exact(width, height, FilterType::Lanczos3).to_luma8().pixels().map(|p| p.0[0]))
}

fn agreement(a: &[f32], b: &[f32]) -> (f32, f32, f32) {
    let n = a.len().max(1) as f32;
    let correlation = a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>() / n;
    let rms = (a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f32>() / n).sqrt();
    let close = a.iter().zip(b).filter(|(x, y)| (*x - *y).abs() <= CLOSE).count() as f32 / n;
    (correlation, rms, close)
}

pub fn compare_images(a: &image::DynamicImage, b: &image::DynamicImage) -> Comparison {
    let (ra, rb) = (a.width() as f32 / a.height().max(1) as f32, b.width() as f32 / b.height().max(1) as f32);
    let aspect_difference = (ra - rb).abs() / ra.max(rb).max(f32::EPSILON);
    let (coarse_a, coarse_b) = (normalised_grey(a, COMPARE_SIDE, COMPARE_SIDE), normalised_grey(b, COMPARE_SIDE, COMPARE_SIDE));
    let (correlation, rms_difference, _) = agreement(&coarse_a, &coarse_b);
    let (pixel_correlation, close_fraction) = if aspect_difference > 0.02 {
        (0.0, 0.0)
    } else {
        let (small, large) = if u64::from(a.width()) * u64::from(a.height()) <= u64::from(b.width()) * u64::from(b.height()) { (a, b) } else { (b, a) };
        let (w, h) = (small.width(), small.height());
        let fine_small = normalise(small.to_luma8().pixels().map(|p| p.0[0]));
        let fine_large = normalised_grey(large, w, h);
        let (pixel, _, close) = agreement(&fine_small, &fine_large);
        (pixel, close)
    };
    Comparison { correlation, rms_difference, pixel_correlation, close_fraction, aspect_difference }
}

/// [compare_files] for two encoded pictures already in memory.
pub fn compare_bytes(a: &[u8], b: &[u8]) -> Result<Comparison> {
    let load = |bytes: &[u8]| {
        let bad = |e: &dyn std::fmt::Display| Error::Format(format!("cannot decode the picture: {e}"));
        image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| bad(&e))?.decode().map_err(|e| bad(&e))
    };
    Ok(compare_images(&load(a)?, &load(b)?))
}

pub fn compare_files(a: &str, b: &str) -> Result<Comparison> {
    let load = |path: &str| {
        let bad = |e: &dyn std::fmt::Display| Error::Format(format!("cannot decode the picture: {e}"));
        image::ImageReader::open(path).map_err(|e| bad(&e))?.with_guessed_format().map_err(|e| bad(&e))?.decode().map_err(|e| bad(&e))
    };
    Ok(compare_images(&load(a)?, &load(b)?))
}

pub fn distance(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

/// Groups of two or more entries of `hashes` (by position) whose hashes are within
/// `max_distance` bits of one another, directly or through a chain, largest first. A pair within
/// distance `d` agrees exactly on at least one of `d + 1` slices of the hash, so only entries
/// sharing a slice are compared.
pub fn group_similar(hashes: &[u64], max_distance: u32) -> Vec<Vec<usize>> {
    let max_distance = max_distance.min(32);
    let slices = (max_distance + 1) as usize;
    let mut parent: Vec<usize> = (0..hashes.len()).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for s in 0..slices {
        let (from, to) = (s * 64 / slices, (s + 1) * 64 / slices);
        let mask = if to - from == 64 { u64::MAX } else { ((1u64 << (to - from)) - 1) << from };
        let mut order: Vec<usize> = (0..hashes.len()).collect();
        order.sort_by_key(|&i| hashes[i] & mask);
        let mut start = 0;
        while start < order.len() {
            let key = hashes[order[start]] & mask;
            let mut end = start + 1;
            while end < order.len() && hashes[order[end]] & mask == key {
                end += 1;
            }
            for a in start..end {
                for b in a + 1..end {
                    if distance(hashes[order[a]], hashes[order[b]]) <= max_distance {
                        let (ra, rb) = (find(&mut parent, order[a]), find(&mut parent, order[b]));
                        if ra != rb {
                            parent[ra] = rb;
                        }
                    }
                }
            }
            start = end;
        }
    }
    let mut groups: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for i in 0..hashes.len() {
        let root = find(&mut parent, i);
        groups.entry(root).or_default().push(i);
    }
    let mut out: Vec<Vec<usize>> = groups.into_values().filter(|g| g.len() > 1).collect();
    out.sort_by(|a, b| b.len().cmp(&a.len()).then(a[0].cmp(&b[0])));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, ImageBuffer, Luma};

    fn picture(seed: u32, side: u32) -> DynamicImage {
        let mut state = seed.wrapping_mul(2_654_435_761).wrapping_add(1);
        let blobs: Vec<(f32, f32, f32, f32)> = (0..6)
            .map(|_| {
                let mut next = || {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (state >> 8) as f32 / (1u32 << 24) as f32
                };
                (next(), next(), 0.08 + next() * 0.2, 40.0 + next() * 200.0)
            })
            .collect();
        DynamicImage::ImageLuma8(ImageBuffer::from_fn(side, side, |x, y| {
            let (fx, fy) = (x as f32 / side as f32, y as f32 / side as f32);
            let v: f32 = blobs
                .iter()
                .map(|(cx, cy, r, amp)| amp * (-(((fx - cx).powi(2) + (fy - cy).powi(2)) / (r * r))).exp())
                .sum();
            Luma([v.min(255.0) as u8])
        }))
    }

    #[test]
    fn resized_copies_are_close_and_other_pictures_are_far() {
        let a = picture(1, 512);
        let small = a.resize_exact(128, 128, FilterType::Triangle);
        let blurred = a.blur(3.0);
        let other = picture(2, 512);
        let (ha, hs, hb, ho) = (hash_image(&a).hash, hash_image(&small).hash, hash_image(&blurred).hash, hash_image(&other).hash);
        assert!(distance(ha, hs) <= 4, "resized {}", distance(ha, hs));
        assert!(distance(ha, hb) <= 6, "blurred {}", distance(ha, hb));
        assert!(distance(ha, ho) >= 16, "other {}", distance(ha, ho));
    }

    #[test]
    fn compression_and_colour_changes_compare_close_and_other_pictures_do_not() {
        let a = picture(1, 512);
        let small = a.resize_exact(256, 256, FilterType::Triangle);
        let brighter = DynamicImage::ImageLuma8(ImageBuffer::from_fn(512, 512, |x, y| {
            Luma([(f32::from(a.to_luma8().get_pixel(x, y).0[0]) * 0.8 + 30.0) as u8])
        }));
        let mut jpeg = Vec::new();
        a.to_rgb8().write_to(&mut std::io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
        let recompressed = image::load_from_memory(&jpeg).unwrap();
        let other = picture(2, 512);
        for copy in [&small, &brighter, &recompressed] {
            let c = compare_images(&a, copy);
            assert!(c.correlation > 0.99 && c.pixel_correlation > 0.98 && c.close_fraction > 0.9 && c.aspect_difference < 0.001, "{c:?}");
        }
        let different = compare_images(&a, &other);
        assert!(different.correlation < 0.9 && different.pixel_correlation < 0.9, "{different:?}");
        let wide = compare_images(&a, &a.resize_exact(512, 256, FilterType::Triangle));
        assert!(wide.aspect_difference > 0.3 && wide.pixel_correlation == 0.0);
    }

    #[test]
    fn a_shifted_frame_matches_the_scene_but_not_the_pixels() {
        let blobs = picture(1, 512).to_luma8();
        let grain = |x: u32, y: u32| (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)).wrapping_mul(2_246_822_519) >> 27;
        let textured = |dx: u32| {
            DynamicImage::ImageLuma8(ImageBuffer::from_fn(512, 512, |x, y| {
                let base = f32::from(blobs.get_pixel((x + dx).min(511), y).0[0]);
                Luma([(base * 0.8 + grain(x + dx, y) as f32).min(255.0) as u8])
            }))
        };
        let (frame, shifted) = (textured(0), textured(12));
        let same = compare_images(&frame, &textured(0));
        let c = compare_images(&frame, &shifted);
        assert!(same.pixel_correlation > 0.999 && same.close_fraction > 0.999, "{same:?}");
        assert!(c.correlation > 0.95 && c.pixel_correlation < c.correlation && c.pixel_correlation < 0.98 && c.close_fraction < 0.8, "{c:?}");
    }

    #[test]
    fn files_are_read_by_content_not_by_extension() {
        let dir = std::env::temp_dir().join(format!("bunkerli-phash-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.thumb"), dir.join("b.thumb"));
        let picture = picture(1, 200);
        picture.to_rgb8().save_with_format(&a, image::ImageFormat::Jpeg).unwrap();
        picture.to_rgb8().save_with_format(&b, image::ImageFormat::Png).unwrap();
        let c = compare_files(a.to_str().unwrap(), b.to_str().unwrap()).unwrap();
        assert!(c.correlation > 0.99, "{c:?}");
        assert_eq!(hash_file(a.to_str().unwrap()).unwrap().hash, hash_file(b.to_str().unwrap()).unwrap().hash);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sizes_come_from_headers() {
        let mut png = Vec::new();
        picture(4, 40).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        assert_eq!(image_size(&png[..64]), Some((40, 40)));
        let mut heic = b"\0\0\0\x18ftypheic\0\0\0\0".to_vec();
        for (w, h) in [(512u32, 512u32), (4032, 3024)] {
            heic.extend_from_slice(b"\0\0\0\x14ispe\0\0\0\0");
            heic.extend_from_slice(&w.to_be_bytes());
            heic.extend_from_slice(&h.to_be_bytes());
        }
        assert_eq!(image_size(&heic), Some((4032, 3024)));
        assert_eq!(image_size(b"not a picture"), None);
    }

    #[test]
    fn hashing_is_deterministic_and_reports_the_size() {
        let a = picture(3, 200);
        assert_eq!(hash_image(&a), hash_image(&a));
        assert_eq!((hash_image(&a).width, hash_image(&a).height), (200, 200));
    }

    #[test]
    fn grouping_chains_near_hashes_and_ignores_far_ones() {
        let base = 0xF0F0_1234_ABCD_0F0Fu64;
        let hashes = [base, base ^ 0b11, 0x0123_4567_89AB_CDEF, base ^ 0b1100_0000, !base, 0x0123_4567_89AB_CDEE];
        assert_eq!(group_similar(&hashes, 4), vec![vec![0, 1, 3], vec![2, 5]]);
        assert_eq!(group_similar(&hashes, 0), Vec::<Vec<usize>>::new());
    }
}
