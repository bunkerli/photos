//! Which copy of a duplicate group to keep, and why (features.md "Duplicate photos (perceptual)",
//! keeper ranking v2). Each pair of copies is put through tests that give findings: which copy
//! they favour and whether it was measured, read from the header, or not yet checked. The
//! verdict is the copy no other copy beats. Findings are structure; the screens word them.

use std::collections::HashMap;

use super::duplicates::DuplicateMember;
use super::file_header::{PhotoFormat, SoftwareKind};
use super::image_compare::{DETAIL_MIN, FIDELITY_BAND, PairMeasures};

/// How a finding was arrived at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Basis {
    Measured,
    Header,
    /// Read from the header only because the originals have not been measured.
    Unchecked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FindingKind {
    /// Fewer compression artifacts at the common scale.
    LessCompressed,
    /// More pixels, and the extra pixels hold detail.
    DetailConfirmed,
    /// More pixels (not checked for detail).
    MorePixels,
    /// The larger copy holds no detail the smaller does not: an upscale.
    NoExtraDetail,
    /// The larger copy is more compressed than the smaller and adds no detail.
    WorseEncode,
    /// Has the Live Photo clip.
    LiveClip,
}

impl FindingKind {
    pub fn key(self) -> &'static str {
        match self {
            FindingKind::LessCompressed => "less_compressed",
            FindingKind::DetailConfirmed => "detail_confirmed",
            FindingKind::MorePixels => "more_pixels",
            FindingKind::NoExtraDetail => "no_extra_detail",
            FindingKind::WorseEncode => "worse_encode",
            FindingKind::LiveClip => "live_clip",
        }
    }

    fn strength(self) -> u8 {
        match self {
            FindingKind::DetailConfirmed => 6,
            FindingKind::WorseEncode => 5,
            FindingKind::LessCompressed => 4,
            FindingKind::NoExtraDetail => 3,
            FindingKind::MorePixels => 2,
            FindingKind::LiveClip => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Finding {
    pub kind: FindingKind,
    pub basis: Basis,
}

/// Something about how a copy was made that explains a result; it never decides one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    Messaging,
    Editor,
    /// The camera's metadata is gone though another copy has it.
    NoCameraData,
    /// The file's extension is not its format's.
    ExtensionMismatch,
}

impl Mark {
    pub fn key(self) -> &'static str {
        match self {
            Mark::Messaging => "messaging",
            Mark::Editor => "editor",
            Mark::NoCameraData => "no_camera_data",
            Mark::ExtensionMismatch => "extension_mismatch",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VerdictKind {
    /// One copy is better than another and no copy is better than it.
    Clear,
    /// A copy has more pixels and another is cleaner: the choice is the user's.
    Mixed,
    /// Nothing tells the copies apart.
    NoClearBest,
}

/// Why a copy other than the one kept loses to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Lost {
    pub id: String,
    /// What favours the kept copy over this one.
    pub findings: Vec<Finding>,
    pub marks: Vec<Mark>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub kind: VerdictKind,
    /// What favours the kept copy, strongest first.
    pub keeper_findings: Vec<Finding>,
    /// One for each of the other copies, in the order of the group.
    pub lost: Vec<Lost>,
}

impl Verdict {
    pub fn alone() -> Verdict {
        Verdict { kind: VerdictKind::NoClearBest, keeper_findings: Vec::new(), lost: Vec::new() }
    }

    /// Whether any finding is only read from the header, for want of measuring.
    pub fn unchecked(&self) -> bool {
        self.keeper_findings.iter().chain(self.lost.iter().flat_map(|l| l.findings.iter())).any(|f| f.basis == Basis::Unchecked)
    }

    pub fn lost_of(&self, id: &str) -> Option<&Lost> {
        self.lost.iter().find(|l| l.id == id)
    }
}

/// How two copies compare: the one that wins (by index into the pair) with what favours it, or
/// that each is better at something.
#[derive(Clone, Debug, PartialEq)]
enum Outcome {
    Tie,
    Wins(usize, Vec<Finding>),
    Mixed,
}

pub type Pairs = HashMap<String, PairMeasures>;

pub fn pair_key(a: &str, b: &str) -> String {
    if a < b { format!("{a}|{b}") } else { format!("{b}|{a}") }
}

/// What was measured of two copies, in their order, if it has been.
fn measures_of(a: &DuplicateMember, b: &DuplicateMember, pairs: &Pairs) -> Option<PairMeasures> {
    let (ha, hb) = (a.photo.hash()?, b.photo.hash()?);
    let found = *pairs.get(&pair_key(ha, hb))?;
    Some(if ha <= hb { found } else { found.swapped() })
}

fn judge(a: &DuplicateMember, b: &DuplicateMember, measures: Option<PairMeasures>) -> Outcome {
    let sizes = [a.record.pixels(), b.record.pixels()];
    let finding = |kind, basis| Finding { kind, basis };
    let pixels = match (sizes, measures) {
        (_, Some(m)) if sizes[0].is_some() && sizes[0] == sizes[1] => {
            let (x, y) = (m.artifacts[0], m.artifacts[1]);
            if (x - y).abs() <= FIDELITY_BAND { Outcome::Tie } else { Outcome::Wins(usize::from(x > y), vec![finding(FindingKind::LessCompressed, Basis::Measured)]) }
        }
        ([Some(pa), Some(pb)], Some(m)) => {
            let (large, small) = if pa > pb { (0, 1) } else { (1, 0) };
            let as_clean = m.artifacts[large] <= m.artifacts[small] + FIDELITY_BAND;
            let detail = m.extra_detail[large] >= DETAIL_MIN;
            match (as_clean, detail) {
                (true, true) => Outcome::Wins(large, vec![finding(FindingKind::DetailConfirmed, Basis::Measured)]),
                (true, false) => Outcome::Wins(small, vec![finding(FindingKind::NoExtraDetail, Basis::Measured)]),
                (false, false) => Outcome::Wins(small, vec![finding(FindingKind::WorseEncode, Basis::Measured), finding(FindingKind::NoExtraDetail, Basis::Measured)]),
                (false, true) => Outcome::Mixed,
            }
        }
        ([Some(pa), Some(pb)], None) if pa != pb => Outcome::Wins(usize::from(pb > pa), vec![finding(FindingKind::MorePixels, Basis::Unchecked)]),
        _ => Outcome::Tie,
    };
    if pixels != Outcome::Tie {
        return pixels;
    }
    match (a.photo.live, b.photo.live) {
        (true, false) => Outcome::Wins(0, vec![finding(FindingKind::LiveClip, Basis::Header)]),
        (false, true) => Outcome::Wins(1, vec![finding(FindingKind::LiveClip, Basis::Header)]),
        _ => Outcome::Tie,
    }
}

fn extension_fits(name: &str, format: PhotoFormat) -> bool {
    let Some((_, ext)) = name.rsplit_once('.') else { return true };
    let ext = ext.to_ascii_lowercase();
    let expected: &[&str] = match format {
        PhotoFormat::Jpeg => &["jpg", "jpeg", "jpe", "jfif"],
        PhotoFormat::Heic => &["heic", "heif", "hif"],
        PhotoFormat::Avif => &["avif"],
        PhotoFormat::Png => &["png"],
        PhotoFormat::Webp => &["webp"],
        PhotoFormat::Gif => &["gif"],
        PhotoFormat::Tiff => &["tif", "tiff"],
        PhotoFormat::Raw | PhotoFormat::Other => return true,
    };
    expected.contains(&ext.as_str())
}

fn marks_of(m: &DuplicateMember, keeper: &DuplicateMember) -> Vec<Mark> {
    let mut marks = Vec::new();
    match m.record.software_kind() {
        Some(SoftwareKind::Messaging) => marks.push(Mark::Messaging),
        Some(SoftwareKind::Editor) => marks.push(Mark::Editor),
        None => {}
    }
    if m.record.camera == Some(false) && keeper.record.camera == Some(true) {
        marks.push(Mark::NoCameraData);
    }
    if m.record.format.is_some_and(|f| !extension_fits(m.photo.name(), f)) {
        marks.push(Mark::ExtensionMismatch);
    }
    marks
}

/// Puts the copy to keep first, then the others in the order they would be kept, and says why.
/// Pairs that tie leave the order to pixels, then file size, then the oldest.
pub fn rank(members: &mut Vec<DuplicateMember>, pairs: &Pairs) -> Verdict {
    let n = members.len();
    if n < 2 {
        return Verdict::alone();
    }
    let mut outcomes: Vec<Vec<Outcome>> = vec![vec![Outcome::Tie; n]; n];
    let (mut beaten, mut wins) = (vec![0usize; n], vec![0usize; n]);
    for i in 0..n {
        for j in i + 1..n {
            let outcome = judge(&members[i], &members[j], measures_of(&members[i], &members[j], pairs));
            if let Outcome::Wins(side, _) = &outcome {
                let (w, l) = if *side == 0 { (i, j) } else { (j, i) };
                wins[w] += 1;
                beaten[l] += 1;
            }
            outcomes[j][i] = match &outcome {
                Outcome::Wins(side, f) => Outcome::Wins(1 - side, f.clone()),
                other => other.clone(),
            };
            outcomes[i][j] = outcome;
        }
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&i| {
        let m = &members[i];
        (beaten[i], std::cmp::Reverse(wins[i]), std::cmp::Reverse(m.record.pixels().unwrap_or(-1)), std::cmp::Reverse(m.photo.size_bytes().unwrap_or(0)), m.photo.captured_ms.unwrap_or(0), m.photo.name().to_string())
    });
    let keeper = order[0];
    let mut keeper_findings: Vec<Finding> = Vec::new();
    let mut lost = Vec::new();
    let mut mixed = beaten[keeper] > 0;
    for &other in &order[1..] {
        let mut findings = Vec::new();
        match &outcomes[keeper][other] {
            Outcome::Wins(side, f) => {
                debug_assert_eq!(*side, 0);
                findings = f.clone();
            }
            Outcome::Mixed => mixed = true,
            Outcome::Tie => {}
        }
        for f in &findings {
            if !keeper_findings.contains(f) {
                keeper_findings.push(*f);
            }
        }
        lost.push(Lost { id: members[other].record.id.clone(), findings, marks: marks_of(&members[other], &members[keeper]) });
    }
    keeper_findings.sort_by_key(|f| std::cmp::Reverse(f.kind.strength()));
    let kind = if mixed {
        VerdictKind::Mixed
    } else if keeper_findings.is_empty() {
        VerdictKind::NoClearBest
    } else {
        VerdictKind::Clear
    };
    let mut slots: Vec<Option<DuplicateMember>> = std::mem::take(members).into_iter().map(Some).collect();
    *members = order.into_iter().filter_map(|i| slots[i].take()).collect();
    Verdict { kind, keeper_findings, lost }
}

#[cfg(test)]
pub(crate) mod ladder {
    use std::sync::Arc;

    use super::*;
    use crate::duplicates::{DupeRecord, DuplicateCluster, DuplicateKind};
    use crate::file_header::HEADER_VERSION;
    use crate::image_compare::{Picture, measure_pair};
    use crate::model::Photo;

    pub fn member(name: &str, bytes: i64, record: DupeRecord) -> DuplicateMember {
        let original = bunkerli_app::listing::BrowserItem {
            name: name.into(),
            is_dir: false,
            is_index: false,
            hash: Some(format!("h-{name}")),
            id: Some(format!("id-{name}")),
            size_bytes: Some(bytes),
            child_count: None,
            pending_status: None,
            pending_error: None,
            op_id: None,
            pending_inside: 0,
            modified: None,
            created: None,
        };
        DuplicateMember { photo: Arc::new(Photo::bare(original)), record: DupeRecord { id: name.into(), ..record } }
    }

    pub fn header(format: PhotoFormat, q: Option<u8>, camera: bool, software: Option<&str>, w: i64, h: i64) -> DupeRecord {
        DupeRecord { width: Some(w), height: Some(h), format: Some(format), jpeg_quality: q, camera: Some(camera), software: software.map(String::from), header: Some(HEADER_VERSION), ..Default::default() }
    }

    fn noise(x: u32, y: u32, salt: u32) -> f64 {
        let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ salt.wrapping_mul(0xC2B2_AE3D);
        h ^= h >> 15;
        h = h.wrapping_mul(0x2C1B_3C6D);
        h ^= h >> 12;
        h = h.wrapping_mul(0x297A_2D39);
        h ^= h >> 15;
        f64::from(h & 0xFFFF) / 65535.0
    }

    /// A synthetic scene with broad shapes, edges and fine texture, drawn at `n` by `n * 3 / 4`.
    pub fn scene(n: u32) -> image::RgbImage {
        let h = n * 3 / 4;
        image::RgbImage::from_fn(n, h, |x, y| {
            let (u, v) = (f64::from(x) / f64::from(n), f64::from(y) / f64::from(h));
            let mut l = 90.0 + 80.0 * u + 30.0 * (v * 6.0).sin();
            let (dx, dy) = (u - 0.35, v - 0.45);
            if dx * dx + dy * dy < 0.04 {
                l += 60.0;
            }
            if (0.6..0.9).contains(&u) && (0.2..0.8).contains(&v) {
                l = 60.0 + 70.0 * ((u * 90.0).sin() * 0.5 + 0.5);
            }
            let cell = (f64::from(n) / 85.0).max(1.0) as u32;
            let fine = (noise(x / cell, y / cell, 1) - 0.5) * 50.0 * (0.3 + 0.7 * ((u * 5.0).sin() * 0.5 + 0.5));
            let l = (l + fine).clamp(0.0, 255.0);
            image::Rgb([l as u8, (l * 0.92) as u8, (l * 0.85) as u8])
        })
    }

    pub fn jpeg(img: &image::RgbImage, quality: u8) -> Vec<u8> {
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality).encode_image(img).unwrap();
        bytes
    }

    pub fn decoded(bytes: &[u8]) -> image::RgbImage {
        image::load_from_memory(bytes).unwrap().to_rgb8()
    }

    pub fn resize(img: &image::RgbImage, n: u32) -> image::RgbImage {
        image::imageops::resize(img, n, n * 3 / 4, image::imageops::FilterType::Lanczos3)
    }

    pub fn picture(bytes: &[u8]) -> Picture {
        let rgb = decoded(bytes);
        let (width, height) = (rgb.width() as usize, rgb.height() as usize);
        let rgba = rgb.pixels().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
        Picture { rgba, width, height, file_bytes: bytes.len() as u64, jpeg_quality: None }
    }

    /// A copy that is a JPEG file of `bytes`, named `name`, as the index would hold it.
    pub fn jpeg_copy(name: &str, bytes: &[u8]) -> (DuplicateMember, Picture) {
        let p = picture(bytes);
        (member(name, bytes.len() as i64, header(PhotoFormat::Jpeg, None, true, None, p.width as i64, p.height as i64)), p)
    }

    /// Ranks the copies as the review would after measuring every pair.
    pub fn judged(copies: Vec<(DuplicateMember, Picture)>, measure: bool) -> (Vec<String>, Verdict) {
        let mut pairs = Pairs::new();
        if measure {
            for (i, (ma, pa)) in copies.iter().enumerate() {
                for (mb, pb) in &copies[i + 1..] {
                    let (ha, hb) = (ma.photo.hash().unwrap(), mb.photo.hash().unwrap());
                    let m = measure_pair(pa, pb);
                    pairs.insert(pair_key(ha, hb), if ha <= hb { m } else { m.swapped() });
                }
            }
        }
        let mut members: Vec<DuplicateMember> = copies.into_iter().map(|(m, _)| m).collect();
        let verdict = rank(&mut members, &pairs);
        let cluster = DuplicateCluster { kind: DuplicateKind::Duplicates, members, verdict: verdict.clone() };
        (cluster.members.iter().map(|m| m.record.id.clone()).collect(), verdict)
    }

    struct Rungs {
        big: Vec<u8>,
        small: Vec<u8>,
    }

    fn rungs() -> Rungs {
        let big = scene(256);
        Rungs { big: jpeg(&big, 95), small: jpeg(&resize(&big, 128), 95) }
    }

    fn upscale(bytes: &[u8], quality: u8) -> Vec<u8> {
        jpeg(&image::imageops::resize(&decoded(bytes), 256, 192, image::imageops::FilterType::CatmullRom), quality)
    }

    fn kinds(v: &Verdict) -> Vec<FindingKind> {
        v.keeper_findings.iter().map(|f| f.kind).collect()
    }

    #[test]
    fn resize_and_jpeg_keeps_the_larger_with_its_detail() {
        let r = rungs();
        let (order, v) = judged(vec![jpeg_copy("small.jpg", &r.small), jpeg_copy("big.jpg", &r.big)], true);
        assert_eq!(order[0], "big.jpg");
        assert_eq!((v.kind, kinds(&v)), (VerdictKind::Clear, vec![FindingKind::DetailConfirmed]));
        assert_eq!(v.lost[0].findings[0].kind, FindingKind::DetailConfirmed);
    }

    #[test]
    fn a_quality_100_resave_is_no_better_than_the_jpeg_it_was_made_from() {
        let q70 = jpeg(&resize(&scene(256), 128), 70);
        let resave = jpeg(&decoded(&q70), 100);
        assert!(resave.len() > q70.len() * 3 / 2, "the resave is the larger file");
        let (_, v) = judged(vec![jpeg_copy("q70.jpg", &q70), jpeg_copy("q100.jpg", &resave)], true);
        assert_eq!((v.kind, kinds(&v)), (VerdictKind::NoClearBest, vec![]));
    }

    #[test]
    fn an_upscale_is_equivalent_and_the_original_is_kept() {
        let r = rungs();
        let up = upscale(&r.small, 90);
        let (order, v) = judged(vec![jpeg_copy("up.jpg", &up), jpeg_copy("small.jpg", &r.small)], true);
        assert_eq!(order[0], "small.jpg");
        assert_eq!((v.kind, kinds(&v)), (VerdictKind::Clear, vec![FindingKind::NoExtraDetail]));
    }

    #[test]
    fn a_copy_saved_twice_at_low_quality_loses_on_fidelity() {
        let r = rungs();
        let twice = jpeg(&decoded(&jpeg(&decoded(&r.small), 40)), 40);
        let (order, v) = judged(vec![jpeg_copy("twice.jpg", &twice), jpeg_copy("small.jpg", &r.small)], true);
        assert_eq!((order[0].as_str(), v.kind, kinds(&v)), ("small.jpg", VerdictKind::Clear, vec![FindingKind::LessCompressed]));
    }

    #[test]
    fn sharpening_is_not_a_compression_artifact() {
        let r = rungs();
        let sharp = jpeg(&image::imageops::unsharpen(&decoded(&r.small), 1.5, 8), 95);
        let (_, v) = judged(vec![jpeg_copy("a.jpg", &r.small), jpeg_copy("b.jpg", &sharp)], true);
        assert_eq!(v.kind, VerdictKind::NoClearBest);
    }

    #[test]
    fn a_large_heavily_compressed_copy_against_a_clean_smaller_one() {
        let r = rungs();
        let heavy_with_detail = jpeg(&scene(256), 15);
        let (order, v) = judged(vec![jpeg_copy("small.jpg", &r.small), jpeg_copy("heavy.jpg", &heavy_with_detail)], true);
        assert_eq!(v.kind, VerdictKind::Mixed, "more pixels and more artifacts: the user chooses");
        assert_eq!(order[0], "heavy.jpg", "the larger is still suggested");

        let heavy_upscale = upscale(&r.small, 8);
        let (order, v) = judged(vec![jpeg_copy("heavy.jpg", &heavy_upscale), jpeg_copy("small.jpg", &r.small)], true);
        assert_eq!(order[0], "small.jpg");
        assert_eq!((v.kind, kinds(&v)), (VerdictKind::Clear, vec![FindingKind::WorseEncode, FindingKind::NoExtraDetail]));
    }

    #[test]
    fn three_copies_a_full_size_original_and_two_small_exports() {
        let r = rungs();
        let export = jpeg(&decoded(&r.small), 85);
        let resave = jpeg(&decoded(&export), 100);
        let (order, v) = judged(vec![jpeg_copy("export-q100.jpg", &resave), jpeg_copy("IMG.HEIC", &r.big), jpeg_copy("export.jpg", &export)], true);
        assert_eq!(order[0], "IMG.HEIC");
        assert_eq!((v.kind, kinds(&v)), (VerdictKind::Clear, vec![FindingKind::DetailConfirmed]));
        assert!(v.lost.iter().all(|l| l.findings.iter().any(|f| f.kind == FindingKind::DetailConfirmed)));
    }

    #[test]
    fn unmeasured_copies_are_judged_by_the_header_and_say_so() {
        let r = rungs();
        let (order, v) = judged(vec![jpeg_copy("small.jpg", &r.small), jpeg_copy("big.jpg", &r.big)], false);
        assert_eq!(order[0], "big.jpg");
        assert_eq!(v.keeper_findings, vec![Finding { kind: FindingKind::MorePixels, basis: Basis::Unchecked }]);
        assert!(v.unchecked());
    }

    #[test]
    fn export_marks_explain_and_never_decide() {
        let r = rungs();
        let (mut tagged, p) = jpeg_copy("IMG_1.JPG", &r.small);
        tagged.record.software = Some("Telegram".into());
        tagged.record.camera = Some(false);
        tagged.record.format = Some(PhotoFormat::Heic);
        let (clean, q) = jpeg_copy("IMG_1 (1).jpg", &r.small);
        let (order, v) = judged(vec![(tagged, p), (clean, q)], true);
        assert_eq!(v.kind, VerdictKind::NoClearBest, "marks alone decide nothing");
        assert_eq!(order, ["IMG_1 (1).jpg", "IMG_1.JPG"]);
        assert_eq!(v.lost[0].marks, [Mark::Messaging, Mark::NoCameraData, Mark::ExtensionMismatch]);
    }

    #[test]
    fn a_live_clip_breaks_a_tie_in_pixels() {
        let r = rungs();
        let (mut a, pa) = jpeg_copy("a.jpg", &r.small);
        Arc::make_mut(&mut a.photo).live = true;
        let (b, pb) = jpeg_copy("b.jpg", &r.small);
        let (order, v) = judged(vec![(b, pb), (a, pa)], true);
        assert_eq!((order[0].as_str(), kinds(&v)), ("a.jpg", vec![FindingKind::LiveClip]));
    }

    #[test]
    fn copies_alike_have_no_clear_best_and_the_oldest_is_kept() {
        let r = rungs();
        let (mut a, pa) = jpeg_copy("a.jpg", &r.small);
        let (mut b, pb) = jpeg_copy("b.jpg", &r.small);
        Arc::make_mut(&mut a.photo).captured_ms = Some(2_000);
        Arc::make_mut(&mut b.photo).captured_ms = Some(1_000);
        let (order, v) = judged(vec![(a, pa), (b, pb)], true);
        assert_eq!((order[0].as_str(), v.kind), ("b.jpg", VerdictKind::NoClearBest));
    }
}
