//! What the start of a photo's file says about how it was stored: its size, its format, the JPEG
//! quality, whether its metadata names the camera and the software that last wrote it. The
//! duplicates scan reads it once per grouped photo and keeps it in the duplicates index, where it
//! decides which copy is least processed (features.md "Duplicate photos (perceptual)").

use std::io::Cursor;

use super::image_compare::jpeg_quality_of;

/// The reading of a file's start that a record's header fields come from: a record read by an
/// older one is read again.
pub const HEADER_VERSION: i64 = 1;

const MAX_SOFTWARE_CHARS: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PhotoFormat {
    Raw,
    Heic,
    Avif,
    Jpeg,
    Png,
    Webp,
    Gif,
    Tiff,
    Other,
}

impl PhotoFormat {
    pub const ALL: [PhotoFormat; 9] = [PhotoFormat::Raw, PhotoFormat::Heic, PhotoFormat::Avif, PhotoFormat::Jpeg, PhotoFormat::Png, PhotoFormat::Webp, PhotoFormat::Gif, PhotoFormat::Tiff, PhotoFormat::Other];

    pub fn key(self) -> &'static str {
        match self {
            PhotoFormat::Raw => "raw",
            PhotoFormat::Heic => "heic",
            PhotoFormat::Avif => "avif",
            PhotoFormat::Jpeg => "jpeg",
            PhotoFormat::Png => "png",
            PhotoFormat::Webp => "webp",
            PhotoFormat::Gif => "gif",
            PhotoFormat::Tiff => "tiff",
            PhotoFormat::Other => "other",
        }
    }

    pub fn from_key(key: &str) -> Option<PhotoFormat> {
        PhotoFormat::ALL.into_iter().find(|f| f.key() == key)
    }

    /// How close to what the camera wrote: a raw file, then the camera's own compressed format,
    /// then anything else (what a JPEG of the same shot was converted to).
    pub fn camera_rank(self) -> u8 {
        match self {
            PhotoFormat::Raw => 2,
            PhotoFormat::Heic | PhotoFormat::Avif => 1,
            _ => 0,
        }
    }

    /// Stored without loss: nothing was added by compressing it.
    pub fn lossless(self) -> bool {
        matches!(self, PhotoFormat::Raw | PhotoFormat::Png | PhotoFormat::Tiff)
    }
}

/// Who wrote a file, from its software tag, when that marks it as a re-encode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoftwareKind {
    Messaging,
    Editor,
}

const MESSAGING: [&str; 13] = ["whatsapp", "telegram", "signal", "messenger", "facebook", "instagram", "snapchat", "wechat", "viber", "kakaotalk", "discord", "skype", "threema"];

const EDITORS: [&str; 30] = [
    "adobe", "photoshop", "lightroom", "gimp", "snapseed", "vsco", "picasa", "paint.net", "pixelmator", "affinity", "luminar", "capture one", "darktable", "rawtherapee", "acdsee", "photoscape",
    "fotor", "picsart", "facetune", "meitu", "canva", "topaz", "gigapixel", "upscayl", "waifu2x", "remini", "irfanview", "xnview", "imagemagick", "windows photo",
];

/// What a software tag says about the file: written by a messaging app or an editor, or neither
/// (a camera's firmware, a phone's system version).
pub fn software_kind(software: &str) -> Option<SoftwareKind> {
    let s = software.to_lowercase();
    if MESSAGING.iter().any(|m| s.contains(m)) {
        Some(SoftwareKind::Messaging)
    } else if EDITORS.iter().any(|e| s.contains(e)) {
        Some(SoftwareKind::Editor)
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileHeader {
    pub size: Option<(u32, u32)>,
    pub format: PhotoFormat,
    pub jpeg_quality: Option<u8>,
    pub camera: bool,
    pub software: Option<String>,
}

fn format_of(prefix: &[u8]) -> PhotoFormat {
    let is = |from: usize, pattern: &[u8]| prefix.get(from..from + pattern.len()) == Some(pattern);
    if is(0, &[0xFF, 0xD8, 0xFF]) {
        return PhotoFormat::Jpeg;
    }
    if is(0, b"\x89PNG\r\n\x1a\n") {
        return PhotoFormat::Png;
    }
    if is(0, b"GIF8") {
        return PhotoFormat::Gif;
    }
    if is(0, b"RIFF") && is(8, b"WEBP") {
        return PhotoFormat::Webp;
    }
    if is(0, b"FUJIFILMCCD-RAW") || is(0, b"FOVb") || is(0, b"IIRO") || is(0, b"IIRS") || is(0, b"IIU\0") {
        return PhotoFormat::Raw;
    }
    if is(4, b"ftyp") {
        let size = prefix.get(0..4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
        let end = size.clamp(12, 256).min(prefix.len());
        let brands: Vec<&[u8]> = prefix.get(8..end).unwrap_or_default().chunks(4).enumerate().filter(|(i, _)| *i != 1).map(|(_, b)| b).collect();
        let has = |names: &[&[u8]]| brands.iter().any(|b| names.contains(b));
        if has(&[b"crx "]) {
            return PhotoFormat::Raw;
        }
        if brands.first().is_some_and(|b| [b"avif".as_slice(), b"avis"].contains(b)) {
            return PhotoFormat::Avif;
        }
        if has(&[b"heic", b"heix", b"hevc", b"hevx", b"heim", b"heis", b"hevm", b"hevs", b"mif1", b"msf1"]) {
            return PhotoFormat::Heic;
        }
        if has(&[b"avif", b"avis"]) {
            return PhotoFormat::Avif;
        }
        return PhotoFormat::Other;
    }
    if is(0, b"II*\0") || is(0, b"MM\0*") {
        return if is(8, b"CR") { PhotoFormat::Raw } else { PhotoFormat::Tiff };
    }
    PhotoFormat::Other
}

fn read_exif(prefix: &[u8], format: PhotoFormat) -> Option<exif::Exif> {
    let mut reader = exif::Reader::new();
    reader.continue_on_error(true);
    let partial = |r: Result<exif::Exif, exif::Error>| r.or_else(|e| e.distill_partial_result(|_| {})).ok();
    if matches!(format, PhotoFormat::Tiff | PhotoFormat::Raw) && (prefix.starts_with(b"II") || prefix.starts_with(b"MM")) {
        if let Some(exif) = partial(reader.read_raw(prefix.to_vec())) {
            return Some(exif);
        }
    }
    if let Some(exif) = partial(reader.read_from_container(&mut Cursor::new(prefix))) {
        return Some(exif);
    }
    let start = prefix.windows(6).position(|w| w == b"Exif\0\0")? + 6;
    partial(reader.read_raw(prefix[start..].to_vec()))
}

fn text_of(exif: &exif::Exif, tag: exif::Tag) -> Option<String> {
    let field = exif.get_field(tag, exif::In::PRIMARY)?;
    let exif::Value::Ascii(parts) = &field.value else { return None };
    let text: String = parts.iter().map(|p| String::from_utf8_lossy(p).trim_matches(char::from(0)).trim().to_string()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}

const DNG_VERSION: u16 = 0xC612;

/// Reads the start of a file (its first megabyte is plenty).
pub fn read_header(prefix: &[u8]) -> FileHeader {
    let mut format = format_of(prefix);
    let exif = read_exif(prefix, format);
    let camera = exif.as_ref().is_some_and(|e| text_of(e, exif::Tag::Make).is_some() || text_of(e, exif::Tag::Model).is_some());
    let software = exif.as_ref().and_then(|e| text_of(e, exif::Tag::Software)).map(|s| s.chars().take(MAX_SOFTWARE_CHARS).collect::<String>());
    if format == PhotoFormat::Tiff {
        let dng = exif.as_ref().is_some_and(|e| e.fields().any(|f| f.tag.number() == DNG_VERSION));
        if dng || (camera && software.as_deref().and_then(software_kind).is_none()) {
            format = PhotoFormat::Raw;
        }
    }
    FileHeader {
        size: bunkerli_core::phash::image_size(prefix),
        format,
        jpeg_quality: if format == PhotoFormat::Jpeg { jpeg_quality_of(prefix) } else { None },
        camera,
        software,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn ifd_entry(tag: u16, text: &str, offset: u32) -> Vec<u8> {
        let mut e = Vec::new();
        e.extend(tag.to_be_bytes());
        e.extend(2u16.to_be_bytes());
        e.extend((text.len() as u32 + 1).to_be_bytes());
        e.extend(offset.to_be_bytes());
        e
    }

    /// A big-endian TIFF block with the given ASCII tags in its first directory.
    pub(crate) fn tiff_with(tags: &[(u16, &str)]) -> Vec<u8> {
        let mut out = b"MM\0*".to_vec();
        out.extend(8u32.to_be_bytes());
        let directory = 2 + tags.len() * 12 + 4;
        let mut data_at = 8 + directory as u32;
        let mut entries = Vec::new();
        let mut data = Vec::new();
        for (tag, text) in tags {
            entries.extend(ifd_entry(*tag, text, data_at));
            data.extend(text.as_bytes());
            data.push(0);
            data_at += text.len() as u32 + 1;
        }
        out.extend((tags.len() as u16).to_be_bytes());
        out.extend(entries);
        out.extend(0u32.to_be_bytes());
        out.extend(data);
        out
    }

    /// A JPEG of `quality` with an EXIF block holding `tags` (none: no EXIF at all).
    pub(crate) fn jpeg_with(quality: u8, width: u32, height: u32, tags: &[(u16, &str)]) -> Vec<u8> {
        let mut encoded = Vec::new();
        let image = image::RgbImage::from_fn(width, height, |x, y| image::Rgb([(x * 7) as u8, (y * 5) as u8, 80]));
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut encoded, quality).encode_image(&image).unwrap();
        if tags.is_empty() {
            return encoded;
        }
        let mut app1 = b"Exif\0\0".to_vec();
        app1.extend(tiff_with(tags));
        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
        out.extend(((app1.len() + 2) as u16).to_be_bytes());
        out.extend(app1);
        out.extend(&encoded[2..]);
        out
    }

    pub(crate) const MAKE: u16 = 0x10F;
    pub(crate) const MODEL: u16 = 0x110;
    pub(crate) const SOFTWARE: u16 = 0x131;

    #[test]
    fn a_camera_jpeg_says_its_quality_and_camera() {
        let h = read_header(&jpeg_with(92, 64, 48, &[(MAKE, "Apple"), (MODEL, "iPhone 15 Pro"), (SOFTWARE, "17.1")]));
        assert_eq!((h.format, h.size, h.camera, h.software.as_deref()), (PhotoFormat::Jpeg, Some((64, 48)), true, Some("17.1")));
        assert!(h.jpeg_quality.is_some_and(|q| (90..=94).contains(&q)), "{:?}", h.jpeg_quality);
        assert_eq!(software_kind("17.1"), None);
    }

    #[test]
    fn a_stripped_copy_has_no_camera() {
        let h = read_header(&jpeg_with(70, 32, 32, &[]));
        assert_eq!((h.format, h.camera, h.software), (PhotoFormat::Jpeg, false, None));
    }

    #[test]
    fn software_tags_mark_messaging_apps_and_editors() {
        assert_eq!(software_kind("WhatsApp"), Some(SoftwareKind::Messaging));
        assert_eq!(software_kind("Adobe Photoshop 25.0 (Macintosh)"), Some(SoftwareKind::Editor));
        assert_eq!(software_kind("Topaz Gigapixel AI"), Some(SoftwareKind::Editor));
        assert_eq!(software_kind("HDR+ 1.0.540104767zd"), None);
    }

    #[test]
    fn formats_are_told_by_their_start() {
        let ftyp = |major: &[u8], compatible: &[&[u8]]| {
            let mut b = Vec::new();
            b.extend(((16 + compatible.len() * 4) as u32).to_be_bytes());
            b.extend(b"ftyp");
            b.extend(major);
            b.extend([0, 0, 0, 0]);
            for c in compatible {
                b.extend(*c);
            }
            b
        };
        assert_eq!(format_of(&ftyp(b"heic", &[b"mif1", b"heic"])), PhotoFormat::Heic);
        assert_eq!(format_of(&ftyp(b"avif", &[b"mif1", b"avif"])), PhotoFormat::Avif);
        assert_eq!(format_of(&ftyp(b"crx ", &[b"crx "])), PhotoFormat::Raw);
        assert_eq!(format_of(&ftyp(b"isom", &[b"mp41"])), PhotoFormat::Other);
        assert_eq!(format_of(b"\x89PNG\r\n\x1a\n...."), PhotoFormat::Png);
        assert_eq!(format_of(b"RIFF\0\0\0\0WEBPVP8 "), PhotoFormat::Webp);
        let mut cr2 = b"II*\0\x10\0\0\0CR\x02\0".to_vec();
        cr2.resize(32, 0);
        assert_eq!(format_of(&cr2), PhotoFormat::Raw);
        assert_eq!(read_header(&tiff_with(&[(MAKE, "NIKON CORPORATION"), (MODEL, "NIKON D850")])).format, PhotoFormat::Raw);
        assert_eq!(read_header(&tiff_with(&[(SOFTWARE, "Adobe Photoshop")])).format, PhotoFormat::Tiff);
        assert_eq!(PhotoFormat::from_key("heic"), Some(PhotoFormat::Heic));
    }
}
