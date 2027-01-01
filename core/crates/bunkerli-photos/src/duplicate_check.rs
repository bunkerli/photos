//! Whether a file about to be imported is already in the vault (`import/duplicate_check.dart`).
//!
//! The same bytes always hash the same within a vault, so a photo is "the same" when its file hash
//! matches one already stored, in any library but Hidden (unless the import is into Hidden), so that
//! a match never reveals what Hidden holds. A file is only hashed when something of exactly its
//! size is already known. Once the bytes match, the two records are compared on the metadata they
//! both have: the same photo with nothing in conflict is a `Duplicate`, and one where they disagree
//! is a `Conflict`.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use bunkerli_core::vault::Op;
use bunkerli_store::Result;

use super::capture_time::DateSource;
use super::library::projected_photo_records_async;
use super::model::*;
use super::record::PhotoRecord;
use super::sidecars::read_sidecar_xml;
use super::xmp::{XmpSummary, parse_xmp_summary};
use super::{INDEX_NAME, LIBRARIES_FOLDER, PHOTOS_FOLDER};
use bunkerli_app::vault::VaultApp;

const TIME_TOLERANCE_MS: i64 = 2000;
const COORDINATE_TOLERANCE: f64 = 0.00015;

/// What an import knows about a photo it is about to add, to be compared with one already in the
/// vault. Every field is optional: one that is missing on either side never conflicts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PhotoMetadata {
    /// The local wall-clock time it was taken (UTC-labelled ms), and whether that came from the
    /// file's own metadata rather than a guess from a file name or file time.
    pub captured: Option<i64>,
    pub captured_from_metadata: bool,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub description: Option<String>,
    pub rating: Option<i64>,
    pub tags: Vec<String>,
}

fn reliable(source: Option<&str>) -> bool {
    source.is_some_and(|s| s == DateSource::FileMetadata.label() || s == DateSource::ImmichMetadata.label())
}

fn text(v: Option<&str>) -> Option<String> {
    let t = v?.trim();
    if t.is_empty() { None } else { Some(t.to_string()) }
}

impl PhotoMetadata {
    pub fn has_sidecar_fields(&self) -> bool {
        self.description.is_some() || self.rating.is_some() || !self.tags.is_empty()
    }

    pub fn with_sidecar(&self, sidecar: Option<&XmpSummary>) -> PhotoMetadata {
        let Some(s) = sidecar else { return self.clone() };
        PhotoMetadata {
            captured: self.captured,
            captured_from_metadata: reliable(s.date_source.as_deref()),
            latitude: self.latitude.or(s.latitude),
            longitude: self.longitude.or(s.longitude),
            description: text(s.description.as_deref()),
            rating: self.rating.or(s.rating),
            tags: s.tags.clone(),
        }
    }
}

fn same_set(a: &[String], b: &[String]) -> bool {
    let (l, r): (HashSet<&String>, HashSet<&String>) = (a.iter().collect(), b.iter().collect());
    l.len() == r.len() && l.iter().all(|x| r.contains(x))
}

/// The fields on which two records of the same photo disagree, by the name a person would use. A
/// field set on only one side is not a disagreement, and neither is a capture time that at least one
/// side only guessed at.
pub fn conflicting_fields(existing: &PhotoMetadata, incoming: &PhotoMetadata) -> Vec<String> {
    let mut fields = Vec::new();
    if let (Some(a), Some(b)) = (existing.captured, incoming.captured) {
        if existing.captured_from_metadata && incoming.captured_from_metadata && (a - b).abs() > TIME_TOLERANCE_MS {
            fields.push("capture time".to_string());
        }
    }
    if let (Some(ea), Some(eo), Some(ia), Some(io)) = (existing.latitude, existing.longitude, incoming.latitude, incoming.longitude) {
        if (ea - ia).abs() > COORDINATE_TOLERANCE || (eo - io).abs() > COORDINATE_TOLERANCE {
            fields.push("location".to_string());
        }
    }
    let (old_text, new_text) = (text(existing.description.as_deref()), text(incoming.description.as_deref()));
    if let (Some(o), Some(n)) = (&old_text, &new_text) {
        if o != n {
            fields.push("description".to_string());
        }
    }
    if let (Some(a), Some(b)) = (existing.rating, incoming.rating) {
        if a != b {
            fields.push("rating".to_string());
        }
    }
    if !existing.tags.is_empty() && !incoming.tags.is_empty() && !same_set(&existing.tags, &incoming.tags) {
        fields.push("tags".to_string());
    }
    fields
}

/// A photo already in the vault, or one accepted earlier in the same run.
#[derive(Clone, Debug)]
pub struct KnownPhoto {
    pub library: Option<LibraryRef>,
    pub name: String,
    /// The id of its record, which names its sidecar; none for a file accepted in this run.
    pub id: Option<String>,
    pub size: i64,
    pub metadata: PhotoMetadata,
    /// Whether `metadata` is all there is to know, so no sidecar has to be read.
    pub complete: bool,
    pub has_sidecar: bool,
    /// Its record in its library's photo index; none for a file accepted in this run.
    pub record: Option<PhotoRecord>,
    source_path: Option<String>,
    hash: Option<String>,
    /// The name it came with, from its sidecar, once a conflict needs it shown.
    shown: Option<String>,
}

impl KnownPhoto {
    pub fn for_test(library: LibraryRef, name: &str) -> KnownPhoto {
        KnownPhoto { library: Some(library), name: name.into(), id: None, size: 0, metadata: PhotoMetadata::default(), complete: true, has_sidecar: false, record: None, source_path: None, hash: None, shown: None }
    }

    pub fn hash(&self) -> Option<&str> {
        self.hash.as_deref()
    }

    pub fn location(&self) -> String {
        let name = self.shown.as_ref().unwrap_or(&self.name);
        match &self.library {
            None => name.clone(),
            Some(l) => format!("{}/{name}", l.name),
        }
    }
}

fn join(items: &[String]) -> String {
    if items.len() <= 1 {
        items.join("")
    } else {
        format!("{} and {}", items[..items.len() - 1].join(", "), items.last().unwrap())
    }
}

#[derive(Clone, Debug)]
pub enum DuplicateVerdict {
    /// Same bytes and no conflicting metadata: the import is skipped as already there.
    Duplicate(KnownPhoto),
    /// Same bytes but the two records disagree on `fields`: the import is refused as an error.
    Conflict(KnownPhoto, Vec<String>),
}

impl DuplicateVerdict {
    pub fn of(&self) -> &KnownPhoto {
        match self {
            DuplicateVerdict::Duplicate(k) | DuplicateVerdict::Conflict(k, _) => k,
        }
    }
}

pub fn describe_conflict(known: &KnownPhoto, fields: &[String], name: &str) -> String {
    format!("{name} is already in the vault as {}, with different {}.", known.location(), join(fields))
}

/// The libraries of the open vault, default first then by name, from one (cached, so offline-safe)
/// listing of `Photos/Libraries/` (`discoverLibraries`).
pub async fn discover_libraries(app: &VaultApp) -> Result<Vec<LibraryRef>> {
    let items = app.listing_for(&[PHOTOS_FOLDER.to_string(), LIBRARIES_FOLDER.to_string()]).await?;
    let mut found = vec![LibraryRef::main()];
    found.extend(items.iter().filter(|i| i.is_dir && !i.name.starts_with('.')).map(|i| LibraryRef::named(&i.name)));
    found.sort_by(|a, b| {
        if *a == LibraryRef::main() {
            return std::cmp::Ordering::Less;
        }
        if *b == LibraryRef::main() {
            return std::cmp::Ordering::Greater;
        }
        compare_names(&a.name.to_lowercase(), &b.name.to_lowercase())
    });
    Ok(found)
}

/// Decides whether a file about to be imported is already in the vault.
pub struct DuplicateChecker {
    app: Arc<VaultApp>,
    by_size: std::sync::Mutex<HashMap<i64, Vec<KnownPhoto>>>,
}

impl DuplicateChecker {
    /// Reads every library that may be compared against. A library that can't be read (offline, and
    /// never opened) is skipped rather than failing the import.
    pub async fn load(app: Arc<VaultApp>, into: &LibraryRef) -> DuplicateChecker {
        let checker = DuplicateChecker { app: app.clone(), by_size: Default::default() };
        match discover_libraries(&app).await {
            Err(e) => {
                log::warn!("could not list the libraries, checking only the target: {e}");
                checker.read(into).await;
            }
            Ok(libraries) => {
                for library in &libraries {
                    if library.is_hidden() && !into.is_hidden() {
                        continue;
                    }
                    checker.read(library).await;
                }
            }
        }
        checker
    }

    async fn read(&self, library: &LibraryRef) {
        let result: Result<()> = async {
            let originals = self.app.listing_for(&library.root).await?;
            let records: HashMap<String, PhotoRecord> = if originals.iter().any(|i| i.name == INDEX_NAME && i.is_index) {
                projected_photo_records_async(&self.app, library).await?
            } else {
                HashMap::new()
            };
            let photos = build_photos(&originals, &RecordIndex::new(records));
            let mut by_size = self.by_size.lock().unwrap();
            for photo in photos {
                let (Some(hash), Some(size)) = (photo.hash().map(String::from), photo.size_bytes()) else { continue };
                by_size.entry(size).or_default().push(KnownPhoto {
                    library: Some(library.clone()),
                    name: photo.name().to_string(),
                    id: photo.record_id().map(String::from),
                    size,
                    hash: Some(hash),
                    has_sidecar: photo.has_meta,
                    record: photo.record.clone(),
                    complete: false,
                    source_path: None,
                    shown: None,
                    metadata: PhotoMetadata {
                        captured: photo.captured_wall(),
                        latitude: photo.latitude,
                        longitude: photo.longitude,
                        rating: if photo.favorite { Some(5) } else { None },
                        ..Default::default()
                    },
                });
            }
            Ok(())
        }
        .await;
        if let Err(e) = result {
            log::warn!("{} not checked for duplicates: {e}", library.name);
        }
    }

    fn hash_of(&self, path: &str, cancel: &Op) -> Result<String> {
        let added = self.app.session.engine().batch().hash_file(Path::new(path), cancel)?;
        Ok(added.hash)
    }

    /// The photos with the same bytes as the file at `path`, and the file's hash if it had to be
    /// worked out. Empty for almost everything, at no more cost than a lookup by size.
    pub fn same_content(&self, path: &str, cancel: &Op) -> Result<(Option<String>, Vec<KnownPhoto>)> {
        let size = std::fs::metadata(path)?.len() as i64;
        let candidates = self.by_size.lock().unwrap().get(&size).cloned();
        let Some(mut candidates) = candidates else { return Ok((None, Vec::new())) };
        let hash = self.hash_of(path, cancel)?;
        let mut matches = Vec::new();
        for known in candidates.iter_mut() {
            if known.hash.is_none() {
                let Some(source) = known.source_path.clone() else { continue };
                if !Path::new(&source).exists() {
                    continue;
                }
                match self.hash_of(&source, cancel) {
                    Ok(h) => known.hash = Some(h),
                    Err(_) => continue,
                }
                let mut by_size = self.by_size.lock().unwrap();
                if let Some(slot) = by_size.get_mut(&size).and_then(|v| v.iter_mut().find(|k| k.source_path == known.source_path)) {
                    slot.hash = known.hash.clone();
                }
            }
            if known.hash.as_deref() == Some(hash.as_str()) {
                matches.push(known.clone());
            }
        }
        Ok((Some(hash), matches))
    }

    /// Compares the incoming photo with each of `matches`: a `Duplicate` if any of them agrees with
    /// it, otherwise a `Conflict` with the first.
    pub fn judge(&self, matches: &[KnownPhoto], incoming: &PhotoMetadata) -> DuplicateVerdict {
        let mut first: Option<DuplicateVerdict> = None;
        for known in matches {
            let fields = self.disagreements(known, incoming);
            if fields.is_empty() {
                return DuplicateVerdict::Duplicate(known.clone());
            }
            if first.is_none() {
                let mut known = known.clone();
                known.shown = self.shown_name(&known);
                first = Some(DuplicateVerdict::Conflict(known, fields));
            }
        }
        first.expect("a judgement needs a match")
    }

    /// The name `known` came with, from its sidecar, when its file is named by id.
    fn shown_name(&self, known: &KnownPhoto) -> Option<String> {
        let (Some(library), Some(id)) = (&known.library, &known.id) else { return None };
        photo_id_of_original(&known.name)?;
        parse_xmp_summary(&read_sidecar_xml(&self.app, library, id).ok()??)?.original_file_name
    }

    fn disagreements(&self, known: &KnownPhoto, incoming: &PhotoMetadata) -> Vec<String> {
        let mut existing = known.metadata.clone();
        let early = conflicting_fields(&existing, incoming);
        let times_differ = match (existing.captured, incoming.captured) {
            (Some(a), Some(b)) => incoming.captured_from_metadata && (a - b).abs() > TIME_TOLERANCE_MS,
            _ => false,
        };
        let needs_sidecar = !known.complete && known.has_sidecar && known.id.is_some() && (incoming.has_sidecar_fields() || times_differ);
        if !needs_sidecar {
            return early;
        }
        match read_sidecar_xml(&self.app, known.library.as_ref().unwrap(), known.id.as_ref().unwrap()) {
            Ok(Some(xml)) => existing = existing.with_sidecar(parse_xmp_summary(&xml).as_ref()),
            Ok(None) => {}
            Err(e) => log::debug!("no sidecar for {}: {e}", known.location()),
        }
        conflicting_fields(&existing, incoming)
    }

    /// Notes a file that is about to be imported, so a second copy of it in the same run is caught
    /// even though neither is in the vault yet. Its metadata isn't known yet, so a copy of it is
    /// simply a `Duplicate`.
    pub fn remember(&self, path: &str, size: i64, name: &str, hash: Option<String>) {
        self.by_size.lock().unwrap().entry(size).or_default().push(KnownPhoto {
            library: None,
            name: name.into(),
            id: None,
            size,
            metadata: PhotoMetadata::default(),
            complete: true,
            has_sidecar: false,
            record: None,
            source_path: Some(path.into()),
            hash,
            shown: None,
        });
    }
}
