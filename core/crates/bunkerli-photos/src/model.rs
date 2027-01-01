//! The Photos model (`models/photo.dart`): libraries, photos, groups by month, album previews and
//! the orders albums and their photos are shown in.

use std::cmp::Ordering;
use std::collections::HashMap;

use super::record::PhotoRecord;
use super::{ALBUMS_FOLDER, INDEX_NAME, DUPES_INDEX_NAME, LIBRARIES_FOLDER, PHOTOS_FOLDER, THUMBS_FOLDER, flag, is_media_file, is_video_file, wall_ms_of};
use bunkerli_app::listing::BrowserItem;

pub const LIVE_FOLDER: &str = ".live";
pub const META_FOLDER: &str = ".meta";
pub const DEFAULT_HIDDEN_LIBRARY_NAME: &str = "Hidden";
pub const DEFAULT_ARCHIVED_LIBRARY_NAME: &str = "Archived";
pub const SEMANTIC_SEARCH_FOLDER: &str = ".search";
pub const FACES_FOLDER: &str = ".faces";
pub const PEOPLE_FOLDER: &str = ".people";
pub const ALBUM_COVER_COUNT: usize = 4;

/// A library is a folder with a fixed layout inside: the default library is the `Photos` folder,
/// and every other one lives in `Photos/Libraries/<name>`.
#[derive(Clone, Debug)]
pub struct LibraryRef {
    pub id: String,
    pub name: String,
    pub root: Vec<String>,
}

impl PartialEq for LibraryRef {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for LibraryRef {}

fn with(root: &[String], name: &str) -> Vec<String> {
    let mut p = root.to_vec();
    p.push(name.to_string());
    p
}

impl LibraryRef {
    pub fn main() -> LibraryRef {
        LibraryRef { id: "photos".into(), name: "Photos".into(), root: vec![PHOTOS_FOLDER.into()] }
    }

    pub fn named(name: &str) -> LibraryRef {
        LibraryRef { id: format!("lib:{name}"), name: name.into(), root: vec![PHOTOS_FOLDER.into(), LIBRARIES_FOLDER.into(), name.into()] }
    }

    pub fn thumbs(&self) -> Vec<String> {
        with(&self.root, THUMBS_FOLDER)
    }
    pub fn index(&self) -> Vec<String> {
        with(&self.root, INDEX_NAME)
    }
    pub fn dupes(&self) -> Vec<String> {
        with(&self.root, DUPES_INDEX_NAME)
    }
    pub fn search(&self) -> Vec<String> {
        with(&self.root, super::record::SEMANTIC_INDEX_NAME)
    }
    pub fn faces_index(&self) -> Vec<String> {
        with(&self.root, super::record::FACES_INDEX_NAME)
    }
    pub fn people_index(&self) -> Vec<String> {
        with(&self.root, super::record::PEOPLE_INDEX_NAME)
    }
    pub fn live(&self) -> Vec<String> {
        with(&self.root, LIVE_FOLDER)
    }
    pub fn meta(&self) -> Vec<String> {
        with(&self.root, META_FOLDER)
    }
    pub fn albums(&self) -> Vec<String> {
        with(&self.root, ALBUMS_FOLDER)
    }
    pub fn album_path(&self, album: &str) -> Vec<String> {
        with(&self.albums(), album)
    }

    /// Where each album's details (description, cover, source) are kept, one JSON file per album.
    pub fn album_details(&self) -> Vec<String> {
        with(&self.meta(), ".albums")
    }

    /// The library the Immich import puts its locked folder in.
    pub fn is_hidden(&self) -> bool {
        self.id == format!("lib:{DEFAULT_HIDDEN_LIBRARY_NAME}")
    }

    pub fn is_side(&self) -> bool {
        self.name == DEFAULT_ARCHIVED_LIBRARY_NAME || self.name == DEFAULT_HIDDEN_LIBRARY_NAME
    }

    /// What the sidebar and the move menus call it.
    pub fn nav_label(&self) -> String {
        if self.name == DEFAULT_ARCHIVED_LIBRARY_NAME {
            "Archive".into()
        } else if self.name == DEFAULT_HIDDEN_LIBRARY_NAME {
            "Hidden".into()
        } else if *self == LibraryRef::main() {
            "Library".into()
        } else {
            self.name.clone()
        }
    }
}

/// An album's details file in `<library>/.meta/.albums`.
pub fn album_details_name_for(album: &str) -> String {
    format!("{album}.json")
}

/// The XMP sidecar's name in `<library>/.meta`: the photo's id, never its filename.
pub fn meta_name_for(photo_id: &str) -> String {
    format!("{photo_id}.xmp")
}

/// The name of a live photo's motion clip in `<library>/.live`: the photo's id plus the clip's own
/// extension (".mov"), which the player needs.
pub fn live_name_for(photo_id: &str, clip_extension: &str) -> String {
    format!("{photo_id}{}{clip_extension}", if clip_extension.starts_with('.') { "" } else { "." })
}

/// An original's name in the library folder: the photo's item id plus the extension of the name it
/// came with (case kept). The name it came with is kept in its sidecar (`OriginalFileName`).
pub fn original_name_for(photo_id: &str, source_name: &str) -> String {
    match source_name.rfind('.') {
        Some(dot) if dot > 0 && dot < source_name.len() - 1 => format!("{photo_id}{}", &source_name[dot..]),
        _ => photo_id.to_string(),
    }
}

/// The item id an original's (or its album entry's) name carries, when it is named by id.
pub fn photo_id_of_original(name: &str) -> Option<&str> {
    let stem = name.rfind('.').filter(|&d| d > 0).map_or(name, |d| &name[..d]);
    (stem.len() == 32 && stem.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())).then_some(stem)
}

pub fn photo_id_of_live_clip(clip_name: &str) -> Option<String> {
    let dot = clip_name.rfind('.')?;
    if dot == 0 || !is_video_file(clip_name) {
        return None;
    }
    Some(clip_name[..dot].to_string())
}

/// One photo or video as the grid shows it: the original's listing row, plus what its record in
/// the library's photo index says. `captured_ms` is none for a file with no record.
#[derive(Clone, Debug, PartialEq)]
pub struct Photo {
    pub original: BrowserItem,
    /// The thumbnail file the record names, as a row: its hash once uploaded.
    pub thumb: Option<BrowserItem>,
    pub record: Option<PhotoRecord>,
    pub captured_ms: Option<i64>,
    pub favorite: bool,
    pub live: bool,
    pub has_meta: bool,
    /// Quarter turns clockwise the photo is shown rotated (0 to 3).
    pub quarter_turns: i64,
    /// Whether `captured_ms` is already a wall clock rather than an instant.
    pub wall_clock: bool,
    pub geo_checked: bool,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub stack: Option<String>,
    pub stack_primary: bool,
    pub stack_checked: bool,
    pub hdr: bool,
    /// Whether the original has been looked at for HDR yet.
    pub hdr_checked: bool,
}

impl Photo {
    pub fn bare(original: BrowserItem) -> Photo {
        Photo {
            original, thumb: None, record: None, captured_ms: None, favorite: false, live: false, has_meta: false, quarter_turns: 0, wall_clock: false,
            geo_checked: false, latitude: None, longitude: None, stack: None, stack_primary: false, stack_checked: false, hdr: false, hdr_checked: false,
        }
    }

    pub fn of(original: BrowserItem, record: Option<PhotoRecord>, thumb: Option<BrowserItem>) -> Photo {
        let Some(record) = record else { return Photo::bare(original) };
        Photo {
            original,
            thumb,
            captured_ms: Some(record.captured_ms()),
            favorite: record.has(flag::FAVOURITE),
            live: record.has(flag::LIVE),
            has_meta: record.has(flag::XMP),
            quarter_turns: record.quarter_turns(),
            wall_clock: record.has(flag::WALL_CLOCK),
            geo_checked: record.has(flag::GEO_CHECKED) || record.location().is_some(),
            latitude: record.latitude(),
            longitude: record.longitude(),
            stack: record.stack.clone(),
            stack_primary: record.has(flag::STACK_PRIMARY),
            stack_checked: record.has(flag::STACK_CHECKED) || record.stack.is_some(),
            hdr: record.has(flag::HDR),
            hdr_checked: record.has(flag::HDR_CHECKED),
            record: Some(record),
        }
    }

    pub fn has_location(&self) -> bool {
        self.latitude.is_some() && self.longitude.is_some()
    }

    /// When it was taken, as the local date and time it was taken by (UTC-labelled ms). None for
    /// a file with no record.
    pub fn captured_wall(&self) -> Option<i64> {
        self.captured_ms.map(|at| wall_ms_of(at, self.wall_clock))
    }

    pub fn name(&self) -> &str {
        &self.original.name
    }

    /// The id of the photo's record, which ties it to its face file.
    pub fn record_id(&self) -> Option<&str> {
        self.record.as_ref().map(|r| r.id())
    }

    /// What tells this photo from every other in a list: its stable item id (kept when it is
    /// renamed or moved); the name only for a file from before ids.
    pub fn key(&self) -> String {
        self.original.id.clone().unwrap_or_else(|| format!("name:{}", self.original.name))
    }

    pub fn hash(&self) -> Option<&str> {
        self.original.hash.as_deref()
    }

    pub fn size_bytes(&self) -> Option<i64> {
        self.original.size_bytes
    }

    pub fn is_pending(&self) -> bool {
        self.original.pending_status.is_some()
    }

    pub fn is_video(&self) -> bool {
        is_video_file(&self.original.name)
    }
}

/// A library's records, to be matched to files: a library original by its item id; an album's
/// entry for a photo, which has an id of its own, by the original's id its name carries, else (an
/// entry from before originals were named by id) by its content (hash and name) once `learn` has
/// been told of the library's photos.
pub struct RecordIndex {
    pub by_id: HashMap<String, PhotoRecord>,
    by_content: HashMap<String, PhotoRecord>,
}

impl RecordIndex {
    pub fn new(by_id: HashMap<String, PhotoRecord>) -> RecordIndex {
        RecordIndex { by_id, by_content: HashMap::new() }
    }

    pub fn lookup(&self, original: &BrowserItem) -> Option<&PhotoRecord> {
        if let Some(id) = &original.id {
            if let Some(m) = self.by_id.get(id) {
                return Some(m);
            }
        }
        if let Some(m) = photo_id_of_original(&original.name).and_then(|id| self.by_id.get(id)) {
            return Some(m);
        }
        let hash = original.hash.as_ref()?;
        self.by_content.get(&format!("{hash}/{}", original.name))
    }

    pub fn thumb_of(&self, record: &PhotoRecord) -> Option<BrowserItem> {
        let hash = record.thumb.clone()?;
        Some(BrowserItem {
            name: record.thumb_name(),
            is_dir: false,
            is_index: false,
            hash: Some(hash),
            id: None,
            size_bytes: None,
            child_count: None,
            pending_status: None,
            pending_error: None,
            op_id: None,
            pending_inside: 0,
            modified: None,
            created: None,
        })
    }

    /// Remembers each of `photos`' record by content, so a copy of one in an album finds it.
    pub fn learn<'a>(&mut self, photos: impl IntoIterator<Item = &'a Photo>) {
        for photo in photos {
            let (Some(record), Some(hash)) = (&photo.record, photo.hash()) else { continue };
            if photo.original.id.is_none() {
                continue;
            }
            self.by_content.insert(format!("{hash}/{}", photo.name()), record.clone());
        }
    }
}

pub fn photo_for(original: &BrowserItem, records: &RecordIndex) -> Photo {
    let record = records.lookup(original).cloned();
    let thumb = record.as_ref().and_then(|r| records.thumb_of(r));
    Photo::of(original.clone(), record, thumb)
}

/// The timeline: every photo and video in `originals` with its record, newest first. Files without
/// a capture time follow, by name.
pub fn build_photos(originals: &[BrowserItem], records: &RecordIndex) -> Vec<Photo> {
    let mut photos: Vec<Photo> = originals.iter().filter(|i| !i.is_dir && is_media_file(&i.name)).map(|i| photo_for(i, records)).collect();
    photos.sort_by(compare_photos);
    photos
}

pub fn compare_photos(a: &Photo, b: &Photo) -> Ordering {
    compare_walls(a.captured_wall(), b.captured_wall(), a, b)
}

fn compare_walls(at: Option<i64>, bt: Option<i64>, a: &Photo, b: &Photo) -> Ordering {
    match (at, bt) {
        (Some(x), Some(y)) => {
            let by_time = y.cmp(&x);
            if by_time != Ordering::Equal {
                return by_time;
            }
        }
        (Some(_), None) => return Ordering::Less,
        (None, Some(_)) => return Ordering::Greater,
        _ => {}
    }
    compare_names(a.name(), b.name())
}

/// Dart's `String.compareTo`: by UTF-16 code unit.
pub fn compare_names(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

#[derive(Clone, Debug, PartialEq)]
pub struct PhotoGroup {
    pub title: String,
    pub photos: Vec<Photo>,
}

pub const MONTH_NAMES: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// The header title for a view spanning the month groups `older` to `newer` (titles as
/// `group_by_month` makes them), newest first like the view: one month as it is, a range within a
/// year as "April – March 2026", across years as "Jan 2026 – Jan 2024". "Undated" is left out of a
/// range; anything else not a month is shown as `newer`.
pub fn group_range_title(newer: &str, older: &str) -> String {
    fn parse(title: &str) -> Option<(usize, i64)> {
        let mut parts = title.split(' ');
        let (month, year) = (parts.next()?, parts.next()?);
        if parts.next().is_some() {
            return None;
        }
        let m = MONTH_NAMES.iter().position(|n| *n == month)?;
        Some((m, year.parse().ok()?))
    }
    let (Some((to_month, to_year)), Some((from_month, from_year))) = (parse(newer), parse(older)) else { return newer.to_string() };
    if newer == older {
        return newer.to_string();
    }
    if from_year == to_year {
        return format!("{} – {} {to_year}", MONTH_NAMES[to_month], MONTH_NAMES[from_month]);
    }
    let short = |m: usize| MONTH_NAMES[m].chars().take(3).collect::<String>();
    format!("{} {to_year} – {} {from_year}", short(to_month), short(from_month))
}

/// `photos` (already newest first) cut into one group per month, plus a trailing "Undated".
pub fn group_by_month(photos: &[Photo]) -> Vec<PhotoGroup> {
    use chrono::Datelike;
    let mut groups: Vec<PhotoGroup> = Vec::new();
    for photo in photos {
        let title = match photo.captured_wall() {
            None => "Undated".to_string(),
            Some(ms) => {
                let d = chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default();
                format!("{} {}", MONTH_NAMES[d.month0() as usize], d.year())
            }
        };
        match groups.last_mut() {
            Some(g) if g.title == title => g.photos.push(photo.clone()),
            _ => groups.push(PhotoGroup { title, photos: vec![photo.clone()] }),
        }
    }
    groups
}

#[derive(Clone, Debug, PartialEq)]
pub struct AlbumSummary {
    pub name: String,
    pub count: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AlbumPreview {
    pub count: usize,
    pub covers: Vec<Photo>,
}

impl AlbumPreview {
    /// When its newest photo was taken, as a wall clock. None for an empty album or one whose
    /// photos have no thumbnail record yet.
    pub fn newest(&self) -> Option<i64> {
        self.covers.first().and_then(|p| p.captured_wall())
    }
}

pub fn preview_album(items: &[BrowserItem], records: &RecordIndex) -> AlbumPreview {
    let mut covers: Vec<Photo> = Vec::new();
    let mut count = 0;
    for item in items {
        if item.is_dir || !is_media_file(&item.name) {
            continue;
        }
        count += 1;
        let photo = photo_for(item, records);
        let mut at = covers.len();
        while at > 0 && compare_photos(&photo, &covers[at - 1]) == Ordering::Less {
            at -= 1;
        }
        if at >= ALBUM_COVER_COUNT {
            continue;
        }
        covers.insert(at, photo);
        if covers.len() > ALBUM_COVER_COUNT {
            covers.pop();
        }
    }
    AlbumPreview { count, covers }
}

/// What the photos inside one album are ordered by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlbumPhotoSort {
    Taken,
    Name,
}

impl AlbumPhotoSort {
    /// The direction a sort starts in: names run A to Z, dates newest first.
    pub fn ascending_by_default(self) -> bool {
        self == AlbumPhotoSort::Name
    }

    pub fn name(self) -> &'static str {
        match self {
            AlbumPhotoSort::Taken => "taken",
            AlbumPhotoSort::Name => "name",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlbumPhotoOrder {
    pub sort: AlbumPhotoSort,
    pub ascending: bool,
}

pub const DEFAULT_ALBUM_PHOTO_ORDER: AlbumPhotoOrder = AlbumPhotoOrder { sort: AlbumPhotoSort::Taken, ascending: false };

/// The `sort` of an album's details file: `{"by": "taken" | "name", "ascending": bool}`.
pub fn album_photo_order_from_json(json: &serde_json::Value) -> Option<AlbumPhotoOrder> {
    let by = json["by"].as_str()?;
    let ascending = json["ascending"].as_bool()?;
    let sort = match by {
        "taken" => AlbumPhotoSort::Taken,
        "name" => AlbumPhotoSort::Name,
        _ => return None,
    };
    Some(AlbumPhotoOrder { sort, ascending })
}

pub fn album_photo_order_to_json(order: AlbumPhotoOrder) -> serde_json::Value {
    serde_json::json!({"by": order.sort.name(), "ascending": order.ascending})
}

fn by_lower_name(a: &str, b: &str) -> Ordering {
    compare_names(&a.to_lowercase(), &b.to_lowercase())
}

/// `photos` in the order `sort` asks for. Photos with no capture time come last in either
/// direction; ties fall back to the name. `shown` gives the name a photo came with (its sidecar's)
/// where it is known, for sorting by name.
pub fn sort_album_photos(photos: &[Photo], sort: AlbumPhotoSort, ascending: bool, shown: &HashMap<String, String>) -> Vec<Photo> {
    let mut sorted = photos.to_vec();
    sorted.sort_by(|a, b| {
        if sort == AlbumPhotoSort::Name {
            let name = |p: &Photo| shown.get(&p.key()).cloned().unwrap_or_else(|| p.name().to_string());
            let (an, bn) = (name(a), name(b));
            let order = if ascending { by_lower_name(&an, &bn) } else { by_lower_name(&bn, &an) };
            return order.then_with(|| a.name().cmp(b.name()));
        }
        match (a.captured_wall(), b.captured_wall()) {
            (Some(at), Some(bt)) => {
                let order = if ascending { at.cmp(&bt) } else { bt.cmp(&at) };
                if order != Ordering::Equal { order } else { by_lower_name(a.name(), b.name()) }
            }
            (None, None) => by_lower_name(a.name(), b.name()),
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
        }
    });
    sorted
}

pub use bunkerli_app::settings::AlbumLayout;
pub use bunkerli_app::synced_settings::AlbumSort;

/// `albums` in the order `sort` asks for. Albums missing what is sorted on (no photo date yet, or
/// a count not known yet) come last in either direction; ties fall back to the name.
pub fn sort_albums(albums: &[AlbumSummary], preview_of: &dyn Fn(&str) -> Option<AlbumPreview>, sort: AlbumSort, ascending: bool) -> Vec<AlbumSummary> {
    fn by_value<T: PartialOrd>(a: Option<T>, b: Option<T>, ascending: bool) -> Ordering {
        match (a, b) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => {
                let o = if ascending { a.partial_cmp(&b) } else { b.partial_cmp(&a) };
                o.unwrap_or(Ordering::Equal)
            }
        }
    }
    let name = |a: &AlbumSummary, b: &AlbumSummary| by_lower_name(&a.name, &b.name);
    let mut sorted = albums.to_vec();
    sorted.sort_by(|a, b| {
        let order = match sort {
            AlbumSort::Name => if ascending { name(a, b) } else { name(b, a) },
            AlbumSort::LatestPhoto => by_value(preview_of(&a.name).and_then(|p| p.newest()), preview_of(&b.name).and_then(|p| p.newest()), ascending),
            AlbumSort::Count => by_value(
                preview_of(&a.name).map(|p| p.count as i64).or(a.count),
                preview_of(&b.name).map(|p| p.count as i64).or(b.count),
                ascending,
            ),
        };
        if order != Ordering::Equal { order } else { name(a, b) }
    });
    sorted
}
