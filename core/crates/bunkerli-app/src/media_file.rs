//! What a media file says about itself: whether its name is a photo or a video, the date it
//! states (EXIF, ISO 8601) and where it was taken. The thumbnailer reads these for every app;
//! Photos resolves capture times from them.

use fancy_regex::Regex;

const IMAGE: [&str; 10] = ["jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff", "heic", "heif"];
const VIDEO: [&str; 7] = ["mp4", "mov", "m4v", "webm", "mkv", "avi", "3gp"];

fn extension_of(filename: &str) -> String {
    match filename.rfind('.') {
        Some(dot) if dot + 1 < filename.len() => filename[dot + 1..].to_lowercase(),
        _ => String::new(),
    }
}

pub fn is_image_file(filename: &str) -> bool {
    IMAGE.contains(&extension_of(filename).as_str())
}

pub fn is_video_file(filename: &str) -> bool {
    VIDEO.contains(&extension_of(filename).as_str())
}

pub fn is_media_file(filename: &str) -> bool {
    is_image_file(filename) || is_video_file(filename)
}

/// Whether a coordinate pair is a place a photo can have: in range and not the null island.
pub fn is_valid_coordinate(latitude: Option<f64>, longitude: Option<f64>) -> bool {
    match (latitude, longitude) {
        (Some(a), Some(o)) => (-90.0..=90.0).contains(&a) && (-180.0..=180.0).contains(&o) && !(a == 0.0 && o == 0.0),
        _ => false,
    }
}

thread_local! {
    static EXIF_DATE: Regex = Regex::new(r"^\s*(\d{4}):(\d{2}):(\d{2})[ T](\d{2}):(\d{2}):(\d{2})").unwrap();
    static ISO_DATE: Regex = Regex::new(r"^\s*(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.\d+)?\s*(Z|[+-]\d{2}:?\d{2})?\s*$").unwrap();
}

/// `DateTime.utc` and its check that nothing rolled over into another month or day.
pub fn utc(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> Option<i64> {
    if !(1..=12).contains(&mo) || d < 1 {
        return None;
    }
    let date = chrono::NaiveDate::from_ymd_opt(y as i32, mo as u32, d as u32)?;
    let seconds = h * 3600 + mi * 60 + s;
    if !(0..86_400).contains(&seconds) {
        return None;
    }
    Some(date.and_hms_opt(0, 0, 0)?.and_utc().timestamp_millis() + seconds * 1000)
}

/// The first `n` groups of `caps` as numbers, 0 where one is missing.
pub fn groups(caps: &fancy_regex::Captures, n: usize) -> Vec<i64> {
    (1..=n).map(|i| caps.get(i).and_then(|m| m.as_str().parse().ok()).unwrap_or(0)).collect()
}

/// A date read out of a file: `wall` when the file states a local date and time (EXIF, or a video
/// date with an explicit offset), `instant` when it only gives a UTC moment (a video date ending
/// in Z, which says nothing about where it was taken).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EmbeddedDate {
    pub wall: Option<i64>,
    pub instant: Option<i64>,
}

fn wall_of_parts(p: &[i64]) -> Option<i64> {
    if p[0] < 1 {
        return None;
    }
    utc(p[0], p[1], p[2], p[3], p[4], p[5])
}

pub fn parse_embedded_date(raw: Option<&str>) -> EmbeddedDate {
    let Some(raw) = raw else { return EmbeddedDate::default() };
    if let Some(caps) = EXIF_DATE.with(|r| r.captures(raw).ok().flatten()) {
        return EmbeddedDate { wall: wall_of_parts(&groups(&caps, 6)), instant: None };
    }
    let Some(caps) = ISO_DATE.with(|r| r.captures(raw).ok().flatten()) else { return EmbeddedDate::default() };
    let Some(wall) = wall_of_parts(&groups(&caps, 6)) else { return EmbeddedDate::default() };
    match caps.get(7).map(|m| m.as_str()) {
        None | Some("Z") => EmbeddedDate { wall: None, instant: Some(wall) },
        Some(_) => EmbeddedDate { wall: Some(wall), instant: None },
    }
}
