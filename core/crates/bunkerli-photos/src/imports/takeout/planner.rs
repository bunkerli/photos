//! Reads a Google Takeout's file list into what to import (`takeout_planner.dart`). Folders with
//! no photo JSON next to media are not Google Photos folders and are left alone.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use fancy_regex::Regex;
use bunkerli_core::tree::node::normalize_name;
use serde_json::Value;

use crate::{is_media_file, is_valid_coordinate, is_video_file};

/// A file somewhere in a Takeout: `path` is its path inside the export (always with `/`), and
/// `container` knows how to read it. `crc32` is known up front for a zip entry; for a loose file it
/// is worked out only when another file has the same size.
pub struct TakeoutFile {
    pub path: String,
    pub size: u64,
    pub crc32: Mutex<Option<u32>>,
    pub container: Arc<dyn TakeoutContainer>,
}

impl TakeoutFile {
    pub fn new(path: String, size: u64, crc32: Option<u32>, container: Arc<dyn TakeoutContainer>) -> Arc<TakeoutFile> {
        Arc::new(TakeoutFile { path, size, crc32: Mutex::new(crc32), container })
    }

    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    pub fn dir(&self) -> &str {
        self.path.rfind('/').map_or("", |i| &self.path[..i])
    }
}

pub trait TakeoutContainer: Send + Sync {
    fn extract(&self, file: &TakeoutFile, dest: &Path, on_bytes: &dyn Fn(u64)) -> Result<(), String>;
    fn read_text(&self, file: &TakeoutFile) -> Result<String, String>;
    fn compute_crc32(&self, file: &TakeoutFile) -> Result<u32, String>;
}

/// What Google keeps about one photo in its `.json` file.
#[derive(Clone, Debug, Default)]
pub struct TakeoutMeta {
    pub raw: String,
    pub title: Option<String>,
    pub description: Option<String>,
    /// UTC milliseconds.
    pub taken_at: Option<i64>,
    pub uploaded_at: Option<i64>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub favorite: bool,
    pub archived: bool,
    pub trashed: bool,
    pub people: Vec<String>,
    pub url: Option<String>,
}

fn time(v: &Value) -> Option<i64> {
    let seconds = v.get("timestamp")?;
    let n = seconds.as_f64().or_else(|| seconds.as_str().and_then(|s| s.trim().parse().ok()))?;
    (n > 0.0).then(|| (n * 1000.0).round() as i64)
}

fn text(v: &Value) -> Option<String> {
    let s = v.as_str()?.trim();
    (!s.is_empty()).then(|| s.to_string())
}

fn geo(v: &Value) -> Option<(f64, f64)> {
    let (lat, lon) = (v.get("latitude")?.as_f64()?, v.get("longitude")?.as_f64()?);
    if lat == 0.0 && lon == 0.0 {
        return None;
    }
    is_valid_coordinate(Some(lat), Some(lon)).then_some((lat, lon))
}

impl TakeoutMeta {
    pub fn parse(raw: &str) -> Option<TakeoutMeta> {
        let json: Value = serde_json::from_str(raw).ok()?;
        if !json.is_object() {
            return None;
        }
        let position = geo(&json["geoData"]).or_else(|| geo(&json["geoDataExif"]));
        Some(TakeoutMeta {
            raw: raw.into(),
            title: text(&json["title"]),
            description: text(&json["description"]),
            taken_at: time(&json["photoTakenTime"]),
            uploaded_at: time(&json["creationTime"]),
            latitude: position.map(|p| p.0),
            longitude: position.map(|p| p.1),
            favorite: json["favorited"] == Value::Bool(true),
            archived: json["archived"] == Value::Bool(true),
            trashed: json["trashed"] == Value::Bool(true),
            people: json["people"].as_array().into_iter().flatten().filter_map(|p| text(&p["name"])).collect(),
            url: text(&json["url"]),
        })
    }
}

/// One photo or video to import, merged from every copy of it in the export: `file` is the copy to
/// import, `clip` its live-photo video, `albums` the albums any copy sat in.
#[derive(Clone)]
pub struct TakeoutEntry {
    pub file: Arc<TakeoutFile>,
    pub clip: Option<Arc<TakeoutFile>>,
    pub meta: Option<TakeoutMeta>,
    pub albums: BTreeSet<String>,
    pub content_key: String,
}

#[derive(Clone, Debug)]
pub struct TakeoutAlbum {
    pub name: String,
    pub description: Option<String>,
    pub content_keys: BTreeSet<String>,
}

pub struct TakeoutScan {
    pub entries: Vec<TakeoutEntry>,
    pub albums: Vec<TakeoutAlbum>,
    pub ignored: usize,
    pub trashed: usize,
    pub problems: Vec<String>,
}

const TAG: &str = "supplemental-metadata";

fn regex(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap())
}

fn dup_suffix() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    regex(&R, r"^(.*?)(\(\d+\))$")
}

fn edited_name() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    regex(&R, r"^(.*)-([^-.\d()\s]+)(\.[^.]+)$")
}

fn year_folder() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    regex(&R, r"^(.*\D)?\s*((?:19|20)\d{2})$")
}

const NOT_ALBUMS: [&str; 3] = ["trash", "bin", "archive"];

fn stem(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}

fn ext(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[dot..],
        _ => "",
    }
}

/// Which JSON file belongs to which media file in one folder, by Google's several naming schemes:
/// `photo.jpg.supplemental-metadata.json` (cut short when the name is long), `photo.jpg.json`,
/// names cut to 46 characters, `photo(1).jpg` with `photo.jpg(1).json`, and an edited copy
/// (`photo-edited.jpg`) that shares the original's.
pub fn pair_jsons(media_names: &[String], json_names: &[String]) -> HashMap<String, String> {
    let media: HashSet<&String> = media_names.iter().collect();
    let mut pairs: HashMap<String, String> = HashMap::new();
    let mut by_length: Vec<&String> = media_names.iter().collect();
    by_length.sort_by_key(|n| n.chars().count());
    for json in json_names {
        let mut base = json[..json.len() - 5].to_string();
        let mut dup = String::new();
        if let Ok(Some(d)) = dup_suffix().captures(&base) {
            let (b, s) = (d[1].to_string(), d[2].to_string());
            base = b;
            dup = s;
        }
        for k in (1..=TAG.len()).rev() {
            let suffix = format!(".{}", &TAG[..k]);
            if base.len() > suffix.len() && base.ends_with(&suffix) {
                base.truncate(base.len() - suffix.len());
                break;
            }
        }
        let candidate = if dup.is_empty() { base.clone() } else { format!("{}{dup}{}", stem(&base), ext(&base)) };
        let mut target: Option<String> = None;
        if media.contains(&candidate) {
            target = Some(candidate);
        } else if dup.is_empty() && base.chars().count() >= 30 {
            target = by_length.iter().find(|name| name.starts_with(&base) && !pairs.contains_key(**name)).map(|n| (*n).clone());
        }
        if let Some(target) = target {
            pairs.entry(target).or_insert_with(|| json.clone());
        }
    }
    for name in media_names {
        if pairs.contains_key(name) {
            continue;
        }
        let Ok(Some(edited)) = edited_name().captures(name) else { continue };
        let original = format!("{}{}", &edited[1], &edited[3]);
        if let Some(json) = pairs.get(&original).cloned() {
            pairs.insert(name.clone(), json);
        }
    }
    pairs
}

struct Raw {
    file: Arc<TakeoutFile>,
    clip: Option<Arc<TakeoutFile>>,
    json: Option<Arc<TakeoutFile>>,
    album: Option<String>,
}

/// Reads a Takeout's file list into what to import. `on_progress` hears (label, done, total).
pub fn plan_takeout(files: &[Arc<TakeoutFile>], on_progress: &dyn Fn(&str, usize, usize), is_cancelled: &dyn Fn() -> bool) -> TakeoutScan {
    let mut by_dir: Vec<(String, Vec<Arc<TakeoutFile>>)> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for file in files {
        let i = *index.entry(file.dir().to_string()).or_insert_with(|| {
            by_dir.push((file.dir().to_string(), Vec::new()));
            by_dir.len() - 1
        });
        by_dir[i].1.push(file.clone());
    }
    let family_of = |dir: &str| -> String {
        let parent = dir.rfind('/').map_or("", |i| &dir[..i]);
        let name = dir.rsplit('/').next().unwrap_or(dir);
        match year_folder().captures(name) {
            Ok(Some(m)) => format!("{parent}|{}", m.get(1).map_or("", |g| g.as_str()).trim()),
            _ => String::new(),
        }
    };
    let mut year_families: HashMap<String, usize> = HashMap::new();
    for (dir, _) in &by_dir {
        let family = family_of(dir);
        if !family.is_empty() {
            *year_families.entry(family).or_default() += 1;
        }
    }
    let (mut ignored, mut trashed) = (0, 0);
    let mut problems = Vec::new();
    let mut raw: Vec<Raw> = Vec::new();
    let mut album_descriptions: HashMap<String, Option<String>> = HashMap::new();
    for (done, (dir, in_dir)) in by_dir.iter().enumerate() {
        if is_cancelled() {
            break;
        }
        on_progress("Reading folders", done, by_dir.len());
        let folder_name = dir.rsplit('/').next().unwrap_or(dir);
        let media_files: Vec<&Arc<TakeoutFile>> = in_dir.iter().filter(|f| is_media_file(f.name())).collect();
        if media_files.is_empty() {
            continue;
        }
        let json_files: Vec<&Arc<TakeoutFile>> = in_dir.iter().filter(|f| f.name().to_lowercase().ends_with(".json") && f.name().to_lowercase() != "metadata.json").collect();
        let folder_meta: Vec<&Arc<TakeoutFile>> = in_dir.iter().filter(|f| f.name().to_lowercase() == "metadata.json").collect();
        let pairs = pair_jsons(&media_files.iter().map(|f| f.name().to_string()).collect::<Vec<_>>(), &json_files.iter().map(|f| f.name().to_string()).collect::<Vec<_>>());
        if pairs.is_empty() && folder_meta.is_empty() {
            ignored += media_files.len();
            continue;
        }
        let lower = folder_name.to_lowercase();
        if NOT_ALBUMS.contains(&lower.as_str()) && lower != "archive" {
            ignored += media_files.len();
            continue;
        }
        let mut album: Option<String> = None;
        let family = family_of(dir);
        let is_year = !family.is_empty() && (year_families.get(&family).copied().unwrap_or(0) >= 2 || folder_meta.is_empty());
        if !is_year && !NOT_ALBUMS.contains(&lower.as_str()) {
            let (mut title, mut description) = (folder_name.to_string(), None);
            if let Some(meta) = folder_meta.first() {
                if let Some(json) = meta.container.read_text(meta).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
                    if let Some(t) = text(&json["title"]) {
                        title = t;
                    }
                    description = text(&json["description"]);
                }
            }
            let name = normalize_name(&title).into_owned();
            album_descriptions.entry(name.clone()).or_insert(description);
            album = Some(name);
        }
        let json_by_name: HashMap<&str, &Arc<TakeoutFile>> = json_files.iter().map(|f| (f.name(), *f)).collect();
        let mut videos_by_stem: HashMap<String, &Arc<TakeoutFile>> = HashMap::new();
        for f in &media_files {
            if is_video_file(f.name()) {
                videos_by_stem.entry(stem(f.name()).to_lowercase()).or_insert(f);
            }
        }
        let mut claimed: Vec<*const TakeoutFile> = Vec::new();
        let mut clip_of: HashMap<*const TakeoutFile, Arc<TakeoutFile>> = HashMap::new();
        for f in &media_files {
            if is_video_file(f.name()) {
                continue;
            }
            if let Some(clip) = videos_by_stem.get(&stem(f.name()).to_lowercase()) {
                let pointer = Arc::as_ptr(clip);
                if !claimed.contains(&pointer) {
                    claimed.push(pointer);
                    clip_of.insert(Arc::as_ptr(f), (*clip).clone());
                }
            }
        }
        for f in &media_files {
            if claimed.contains(&Arc::as_ptr(f)) {
                continue;
            }
            raw.push(Raw { file: (*f).clone(), clip: clip_of.get(&Arc::as_ptr(f)).cloned(), json: pairs.get(f.name()).and_then(|j| json_by_name.get(j.as_str())).map(|j| (*j).clone()), album: album.clone() });
        }
    }

    let mut size_ties: HashMap<u64, usize> = HashMap::new();
    for r in &raw {
        *size_ties.entry(r.file.size).or_default() += 1;
    }
    let mut hashed = 0;
    let mut group_order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, r) in raw.iter().enumerate() {
        if is_cancelled() {
            break;
        }
        let file = &r.file;
        if file.crc32.lock().unwrap().is_none() && size_ties.get(&file.size).copied().unwrap_or(0) > 1 {
            on_progress("Comparing files", hashed, raw.len());
            hashed += 1;
            match file.container.compute_crc32(file) {
                Ok(crc) => *file.crc32.lock().unwrap() = Some(crc),
                Err(e) => problems.push(format!("{}: {e}", file.path)),
            }
        }
        let crc = *file.crc32.lock().unwrap();
        let key = format!("{}:{}", file.size, crc.map_or_else(|| format!("u{}", file.path), |c| c.to_string()));
        groups.entry(key.clone()).or_insert_with(|| {
            group_order.push(key.clone());
            Vec::new()
        }).push(i);
    }

    let mut entries: Vec<TakeoutEntry> = Vec::new();
    let mut album_keys: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (done, content_key) in group_order.iter().enumerate() {
        if is_cancelled() {
            break;
        }
        on_progress("Reading metadata", done, groups.len());
        let copies: Vec<&Raw> = groups[content_key].iter().map(|&i| &raw[i]).collect();
        let primary = copies.iter().find(|c| c.album.is_none()).copied().unwrap_or(copies[0]);
        let mut meta = None;
        for c in std::iter::once(primary).chain(copies.iter().filter(|c| !std::ptr::eq(**c, primary)).copied()).filter(|c| c.json.is_some()) {
            let json = c.json.as_ref().unwrap();
            match json.container.read_text(json) {
                Ok(text) => meta = TakeoutMeta::parse(&text),
                Err(e) => problems.push(format!("{}: {e}", json.path)),
            }
            if meta.is_some() {
                break;
            }
        }
        if meta.as_ref().is_some_and(|m| m.trashed) {
            trashed += 1;
            continue;
        }
        let albums: BTreeSet<String> = copies.iter().filter_map(|c| c.album.clone()).collect();
        let clip = primary.clip.clone().or_else(|| copies.iter().find_map(|c| c.clip.clone()));
        for album in &albums {
            album_keys.entry(album.clone()).or_default().insert(content_key.clone());
        }
        entries.push(TakeoutEntry { file: primary.file.clone(), clip, meta, albums, content_key: content_key.clone() });
    }
    entries.sort_by(|a, b| {
        match (a.meta.as_ref().and_then(|m| m.taken_at), b.meta.as_ref().and_then(|m| m.taken_at)) {
            (Some(x), Some(y)) => y.cmp(&x),
            (None, None) => std::cmp::Ordering::Equal,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (Some(_), None) => std::cmp::Ordering::Less,
        }
    });
    TakeoutScan {
        entries,
        albums: album_keys.into_iter().map(|(name, content_keys)| TakeoutAlbum { description: album_descriptions.get(&name).cloned().flatten(), name, content_keys }).collect(),
        ignored,
        trashed,
        problems,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn json_files_find_their_photos_by_googles_naming_schemes() {
        let media = names(&["IMG_1.jpg", "IMG_2.jpg", "IMG_2(1).jpg", "IMG_3-edited.jpg", "IMG_3.jpg", "a_very_long_photo_name_that_google_cuts_short.jpg", "plain.png"]);
        let json = names(&["IMG_1.jpg.supplemental-metadata.json", "IMG_2.jpg.supplemental-meta.json", "IMG_2.jpg.supplemental-metadata(1).json", "IMG_3.jpg.json", "a_very_long_photo_name_that_google_cuts.json", "other.jpg.json"]);
        let pairs = pair_jsons(&media, &json);
        assert_eq!(pairs["IMG_1.jpg"], "IMG_1.jpg.supplemental-metadata.json");
        assert_eq!(pairs["IMG_2.jpg"], "IMG_2.jpg.supplemental-meta.json", "a tag cut short still matches");
        assert_eq!(pairs["IMG_2(1).jpg"], "IMG_2.jpg.supplemental-metadata(1).json", "a numbered copy has its own");
        assert_eq!(pairs["IMG_3.jpg"], "IMG_3.jpg.json");
        assert_eq!(pairs["IMG_3-edited.jpg"], "IMG_3.jpg.json", "an edited copy shares the original's");
        assert_eq!(pairs["a_very_long_photo_name_that_google_cuts_short.jpg"], "a_very_long_photo_name_that_google_cuts.json", "a long name cut short");
        assert!(!pairs.contains_key("plain.png"));
    }

    #[test]
    fn metadata_is_read_from_googles_json() {
        let meta = TakeoutMeta::parse(r#"{"title":"IMG_1.jpg","description":" Beach ","photoTakenTime":{"timestamp":"1700000000"},"geoData":{"latitude":0.0,"longitude":0.0},"geoDataExif":{"latitude":48.85,"longitude":2.35},"favorited":true,"people":[{"name":"Ann"},{"name":" "}],"trashed":false}"#).unwrap();
        assert_eq!((meta.title.as_deref(), meta.description.as_deref(), meta.taken_at, meta.latitude, meta.favorite), (Some("IMG_1.jpg"), Some("Beach"), Some(1_700_000_000_000), Some(48.85), true));
        assert_eq!(meta.people, ["Ann"]);
        assert!(TakeoutMeta::parse("[1]").is_none() && TakeoutMeta::parse("nope").is_none());
    }
}
