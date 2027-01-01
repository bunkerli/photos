//! When a photo was taken, worked out from everything known at import (`models/capture_time.dart`).
//! Times are Unix milliseconds; a wall clock is UTC-labelled, so read its fields as they are.

use chrono::Datelike;
use fancy_regex::Regex;

use super::wall_ms_of;
pub use bunkerli_app::media_file::{EmbeddedDate, parse_embedded_date};
use bunkerli_app::media_file::{groups, utc};

/// Where a photo's capture time came from, best first. Recorded in the sidecar so a later tool can
/// tell a date read from the picture from one guessed from a file name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateSource {
    FileMetadata,
    ImmichMetadata,
    FileName,
    ImmichFileTime,
    FileCreated,
    FileModified,
}

impl DateSource {
    pub fn label(self) -> &'static str {
        match self {
            DateSource::FileMetadata => "file-metadata",
            DateSource::ImmichMetadata => "immich-metadata",
            DateSource::FileName => "file-name",
            DateSource::ImmichFileTime => "immich-file-time",
            DateSource::FileCreated => "file-created",
            DateSource::FileModified => "file-modified",
        }
    }

    pub fn from_label(label: &str) -> Option<DateSource> {
        [DateSource::FileMetadata, DateSource::ImmichMetadata, DateSource::FileName, DateSource::ImmichFileTime, DateSource::FileCreated, DateSource::FileModified]
            .into_iter()
            .find(|s| s.label() == label.trim())
    }

    /// Whether the date was worked out from something other than the picture's own metadata (its
    /// name or its file's times): another copy's metadata date wins over it in a merge.
    pub fn is_guess(self) -> bool {
        !matches!(self, DateSource::FileMetadata | DateSource::ImmichMetadata)
    }
}

/// A capture time resolved to the local date and time the photo was taken by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedCaptureTime {
    pub wall_ms: i64,
    pub source: DateSource,
    /// The UTC offset at the time, in minutes, when it could be worked out.
    pub offset_minutes: Option<i64>,
}

const DAY: i64 = 86_400_000;

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}


fn year_of(ms: i64) -> (i32, u32, u32) {
    let d = chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default();
    (d.year(), d.month(), d.day())
}

/// Whether `wall` is a believable capture time. Rejects what cameras and importers write when they
/// have no date: the Unix epoch, the QuickTime zero (1904-01-01), anything before 1900 and
/// anything more than two days ahead of `now`.
pub fn is_plausible_capture_time(wall: i64, now: Option<i64>) -> bool {
    let (y, m, d) = year_of(wall);
    if y < 1900 {
        return false;
    }
    if y == 1970 && m == 1 && d <= 2 {
        return false;
    }
    if y == 1904 && m == 1 && d == 1 {
        return false;
    }
    wall <= now.unwrap_or_else(now_ms) + 2 * DAY
}

thread_local! {
    static FULL: Regex = Regex::new(r"(?<!\d)((?:19|20)\d{2})[-_.]?(0[1-9]|1[0-2])[-_.]?(0[1-9]|[12]\d|3[01])[-_ .T]?([01]\d|2[0-3])[-_.:]?([0-5]\d)[-_.:]?([0-5]\d)").unwrap();
    static DATE_ONLY: Regex = Regex::new(r"(?<!\d)((?:19|20)\d{2})[-_.]?(0[1-9]|1[0-2])[-_.]?(0[1-9]|[12]\d|3[01])(?!\d)").unwrap();
    static OFFSET: Regex = Regex::new(r"^\s*(?:UTC|GMT)?\s*([+-])(\d{1,2})(?::?(\d{2}))?\s*$").unwrap();
}


fn built(parts: &[i64]) -> Option<i64> {
    utc(parts[0], parts[1], parts[2], parts.get(3).copied().unwrap_or(12), parts.get(4).copied().unwrap_or(0), parts.get(5).copied().unwrap_or(0))
}

/// A date (and time, when there is one) written in a file name: `IMG_20240131_183005.jpg`,
/// `PXL_20240131_183005123.jpg`, `Screenshot_2024-01-31-18-30-05.png`, `IMG-20240131-WA0001.jpg`
/// (date only, taken as noon). None if there is none.
pub fn date_from_file_name(name: &str) -> Option<i64> {
    if let Some(caps) = FULL.with(|r| r.captures(name).ok().flatten()) {
        if let Some(b) = built(&groups(&caps, 6)) {
            return Some(b);
        }
    }
    let caps = DATE_ONLY.with(|r| r.captures(name).ok().flatten())?;
    built(&groups(&caps, 3))
}

/// The UTC offset, in minutes, in an EXIF-style time zone text (`UTC+2`, `UTC-05:30`, `+02:00`,
/// `GMT+1`), or none for a named zone (`Europe/Berlin`) or anything else.
pub fn offset_of_time_zone(text: Option<&str>) -> Option<i64> {
    let caps = OFFSET.with(|r| r.captures(text?).ok().flatten())?;
    let minutes = caps.get(2)?.as_str().parse::<i64>().ok()? * 60 + caps.get(3).and_then(|m| m.as_str().parse::<i64>().ok()).unwrap_or(0);
    Some(if caps.get(1)?.as_str() == "-" { -minutes } else { minutes })
}

/// The offset implied by a wall clock and the UTC instant of the same moment, if it is one a time
/// zone can have (a multiple of 15 minutes, within 14 hours).
pub fn offset_between(wall: i64, instant: i64) -> Option<i64> {
    let minutes = (wall - instant) / 60_000;
    if minutes.abs() > 14 * 60 || minutes % 15 != 0 {
        return None;
    }
    Some(minutes)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CaptureInputs<'a> {
    pub embedded: Option<i64>,
    pub immich_local: Option<i64>,
    pub immich_from_metadata: bool,
    pub file_name: Option<&'a str>,
    pub created_at: Option<i64>,
    pub time_zone: Option<&'a str>,
    pub modified: Option<i64>,
    pub now: Option<i64>,
}

/// Works out when a photo was taken, as the local date and time it was taken by, from everything
/// known at import. The first plausible answer wins: the date in the file itself; Immich's, when it
/// took it from metadata; a date in the file name; Immich's even when it only had file times; the
/// creation instant shifted by the time zone when that is an offset; the modified instant, on this
/// device's clock. Never returns nothing: the last resort is now.
pub fn resolve_capture_time(i: &CaptureInputs) -> ResolvedCaptureTime {
    let ok = |d: Option<i64>| d.is_some_and(|d| is_plausible_capture_time(d, i.now));
    let offset_for = |wall: i64| match i.created_at {
        None => offset_of_time_zone(i.time_zone),
        Some(created) => offset_between(wall, created),
    };
    if ok(i.embedded) {
        let wall = i.embedded.unwrap();
        return ResolvedCaptureTime { wall_ms: wall, source: DateSource::FileMetadata, offset_minutes: offset_for(wall) };
    }
    if i.immich_from_metadata && ok(i.immich_local) {
        let wall = i.immich_local.unwrap();
        return ResolvedCaptureTime { wall_ms: wall, source: DateSource::ImmichMetadata, offset_minutes: offset_for(wall) };
    }
    let named = i.file_name.and_then(date_from_file_name);
    if ok(named) {
        return ResolvedCaptureTime { wall_ms: named.unwrap(), source: DateSource::FileName, offset_minutes: None };
    }
    if ok(i.immich_local) {
        return ResolvedCaptureTime { wall_ms: i.immich_local.unwrap(), source: DateSource::ImmichFileTime, offset_minutes: None };
    }
    if let Some(created) = i.created_at {
        let offset = offset_of_time_zone(i.time_zone);
        let wall = created + offset.unwrap_or(0) * 60_000;
        if ok(Some(wall)) {
            return ResolvedCaptureTime { wall_ms: wall, source: DateSource::FileCreated, offset_minutes: offset };
        }
    }
    if let Some(modified) = i.modified {
        let wall = wall_ms_of(modified, false);
        if ok(Some(wall)) {
            return ResolvedCaptureTime { wall_ms: wall, source: DateSource::FileModified, offset_minutes: None };
        }
    }
    ResolvedCaptureTime { wall_ms: wall_ms_of(i.now.unwrap_or_else(now_ms), false), source: DateSource::FileModified, offset_minutes: None }
}

