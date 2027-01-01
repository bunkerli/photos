//! Thumbnails: the host's own decoders first (ImageIO and AVFoundation on Apple, so HEIC, RAW and
//! video work and look alike), then a decoder of ours for a picture they cannot draw
//! (`photo_thumbnailer.dart`, `native_thumbnailer.dart`).

use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

use crate::media_file::{EmbeddedDate, is_valid_coordinate, parse_embedded_date};

pub const THUMBNAIL_MAX_SIDE: u32 = 512;

/// A valid, fully transparent 1x1 PNG. Stored as the thumbnail of a file that no decoder can draw
/// (a video added by hand, say), so the file still has a record carrying its capture time and
/// flags; the grid shows its placeholder texture over it.
pub const PLACEHOLDER_THUMBNAIL: [u8; 70] = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x64, 0x60, 0xf8, 0x5f, 0x0f, 0x00, 0x02, 0x87, 0x01, 0x80, 0xeb, 0x47, 0xba, 0x92, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82];

/// What the host's decoder says of a file it drew.
#[derive(Clone, Debug, Default)]
pub struct NativeThumbnail {
    /// The capture date text the file carries (EXIF, or a video's creation time).
    pub captured: Option<String>,
    pub duration: Option<f64>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    /// The place in ISO 6709 text as QuickTime writes it, when no coordinates came.
    pub iso6709: Option<String>,
}

/// What a file is drawn as: a picture, a frame of a video (at min(1 s, half its length)), or the
/// first page of a PDF on white.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThumbnailKind {
    Image,
    Video,
    Pdf,
}

impl ThumbnailKind {
    pub fn parse(text: &str) -> Option<ThumbnailKind> {
        match text {
            "image" => Some(ThumbnailKind::Image),
            "video" => Some(ThumbnailKind::Video),
            "pdf" => Some(ThumbnailKind::Pdf),
            _ => None,
        }
    }

    /// The kind of a file called `name`, if it gets a thumbnail.
    pub fn for_name(name: &str) -> Option<ThumbnailKind> {
        crate::system::thumbnail_kind_for(name).and_then(ThumbnailKind::parse)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ThumbnailKind::Image => "image",
            ThumbnailKind::Video => "video",
            ThumbnailKind::Pdf => "pdf",
        }
    }
}

/// The host's decoders. Returns none if it cannot draw the file.
pub trait Thumbnailer: Send + Sync {
    fn render(&self, source: &str, output: &str, video: bool, max_side: u32) -> Option<NativeThumbnail>;

    /// Draws a file of `kind`. A host that cannot draw a PDF leaves this as it is.
    fn render_kind(&self, source: &str, output: &str, kind: ThumbnailKind, max_side: u32) -> Option<NativeThumbnail> {
        match kind {
            ThumbnailKind::Pdf => None,
            other => self.render(source, output, other == ThumbnailKind::Video, max_side),
        }
    }
}

/// A finished thumbnail. `path` is none when nothing could draw the file, in which case the caller
/// stores a placeholder.
#[derive(Clone, Debug, Default)]
pub struct ThumbnailResult {
    pub path: Option<String>,
    pub embedded: EmbeddedDate,
    pub duration_seconds: Option<f64>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

/// The place in ISO 6709 text as QuickTime writes it (`+43.6532-079.3832+012.000/`).
pub fn parse_iso6709(text: Option<&str>) -> Option<(f64, f64)> {
    let re = fancy_regex::Regex::new(r"^\s*([+-]\d{1,2}(?:\.\d+)?)([+-]\d{1,3}(?:\.\d+)?)").ok()?;
    let caps = re.captures(text?).ok()??;
    let lat: f64 = caps.get(1)?.as_str().parse().ok()?;
    let lon: f64 = caps.get(2)?.as_str().parse().ok()?;
    is_valid_coordinate(Some(lat), Some(lon)).then_some((lat, lon))
}

fn exif_capture_time(bytes: &[u8]) -> Option<i64> {
    let exif = exif::Reader::new().read_from_container(&mut Cursor::new(bytes)).ok()?;
    let field = exif.get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY)?;
    let raw = field.display_value().to_string();
    let raw = raw.trim().trim_matches('"');
    let parsed = parse_embedded_date(Some(&raw.replace('-', ":").replacen(' ', " ", 1)));
    parsed.wall.filter(|w| *w >= -2_208_988_800_000)
}

/// Draws a picture with our own decoder: a JPEG, longest side `max_side`, orientation applied.
fn render_with_rust(source: &Path, output: &Path, max_side: u32) -> (bool, Option<i64>) {
    let Ok(bytes) = std::fs::read(source) else { return (false, None) };
    let captured = exif_capture_time(&bytes);
    let orientation = exif::Reader::new()
        .read_from_container(&mut Cursor::new(&bytes))
        .ok()
        .and_then(|e| e.get_field(exif::Tag::Orientation, exif::In::PRIMARY).and_then(|f| f.value.get_uint(0)))
        .unwrap_or(1);
    let Ok(mut img) = image::load_from_memory(&bytes) else { return (false, captured) };
    img = match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    };
    let (w, h) = (img.width(), img.height());
    let (nw, nh) = if w >= h { (max_side, ((h as f64) * max_side as f64 / w as f64).round().max(1.0) as u32) } else { (((w as f64) * max_side as f64 / h as f64).round().max(1.0) as u32, max_side) };
    let small = image::imageops::resize(&img.to_rgb8(), nw, nh, image::imageops::FilterType::Triangle);
    let mut out = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 65);
    if enc.encode_image(&small).is_err() {
        return (false, captured);
    }
    (std::fs::write(output, out).is_ok(), captured)
}

/// Renders a thumbnail of `source` into `output`: a JPEG, longest side `THUMBNAIL_MAX_SIDE`,
/// orientation applied. The host's decoders do it; if they can't, ours tries a picture. Never fails.
pub fn render_thumbnail(host: Option<&Arc<dyn Thumbnailer>>, source: &str, output: &str, video: bool) -> ThumbnailResult {
    render_thumbnail_sized(host, source, output, video, THUMBNAIL_MAX_SIDE)
}

pub fn render_thumbnail_sized(host: Option<&Arc<dyn Thumbnailer>>, source: &str, output: &str, video: bool, max_side: u32) -> ThumbnailResult {
    render_thumbnail_kind(host, source, output, if video { ThumbnailKind::Video } else { ThumbnailKind::Image }, max_side)
}

/// [`render_thumbnail_sized`] for any kind. Only a picture falls back to our decoder.
pub fn render_thumbnail_kind(host: Option<&Arc<dyn Thumbnailer>>, source: &str, output: &str, kind: ThumbnailKind, max_side: u32) -> ThumbnailResult {
    if let Some(native) = host.and_then(|h| h.render_kind(source, output, kind, max_side)) {
        let (mut lat, mut lon) = (native.latitude, native.longitude);
        if lat.is_none() || lon.is_none() {
            let iso = parse_iso6709(native.iso6709.as_deref());
            lat = iso.map(|p| p.0);
            lon = iso.map(|p| p.1);
        }
        let located = is_valid_coordinate(lat, lon);
        return ThumbnailResult {
            path: Some(output.to_string()),
            embedded: parse_embedded_date(native.captured.as_deref()),
            duration_seconds: native.duration,
            latitude: if located { lat } else { None },
            longitude: if located { lon } else { None },
        };
    }
    if kind != ThumbnailKind::Image {
        return ThumbnailResult::default();
    }
    let (rendered, captured) = render_with_rust(Path::new(source), Path::new(output), max_side);
    ThumbnailResult { path: rendered.then(|| output.to_string()), embedded: EmbeddedDate { wall: captured, instant: None }, ..Default::default() }
}
