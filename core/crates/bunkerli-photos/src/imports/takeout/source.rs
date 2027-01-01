//! Where a Takeout is and what to do with it (`takeout_source.dart`): zip files (parts of one
//! export, or several), a folder it was unpacked into, or a mix.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::planner::{TakeoutContainer, TakeoutEntry, TakeoutFile, TakeoutScan};
use super::zip::{ZipEntry, ZipReader};
use crate::imports::photo_importer::{AlbumPlan, PhotoImportPlan, PhotoSource, PreparedFacts, SourceItem};
use crate::is_video_file;
use crate::model::{DEFAULT_ARCHIVED_LIBRARY_NAME, LibraryRef};
use crate::xmp::SidecarData;

pub struct ZipContainer {
    reader: ZipReader,
    entries: HashMap<String, ZipEntry>,
}

impl ZipContainer {
    pub fn open(path: &Path) -> Result<(Arc<ZipContainer>, Vec<Arc<TakeoutFile>>), String> {
        let reader = ZipReader::open(path)?;
        let mut entries = HashMap::new();
        let mut listed = Vec::new();
        for entry in reader.entries.iter().filter(|e| !e.is_directory()) {
            let name = entry.name.replace('\\', "/");
            entries.insert(name.clone(), entry.clone());
            listed.push((name, entry.size, entry.crc32));
        }
        let container = Arc::new(ZipContainer { reader, entries });
        let files = listed.into_iter().map(|(name, size, crc)| TakeoutFile::new(name, size, Some(crc), container.clone())).collect();
        Ok((container, files))
    }

    fn entry(&self, file: &TakeoutFile) -> Result<&ZipEntry, String> {
        self.entries.get(&file.path).ok_or_else(|| format!("{} is not in the zip.", file.path))
    }
}

impl TakeoutContainer for ZipContainer {
    fn extract(&self, file: &TakeoutFile, dest: &Path, on_bytes: &dyn Fn(u64)) -> Result<(), String> {
        self.reader.extract(self.entry(file)?, dest, on_bytes)
    }

    fn read_text(&self, file: &TakeoutFile) -> Result<String, String> {
        self.reader.read_text(self.entry(file)?)
    }

    fn compute_crc32(&self, file: &TakeoutFile) -> Result<u32, String> {
        Ok(self.entry(file)?.crc32)
    }
}

pub struct FolderContainer {
    root: PathBuf,
}

impl FolderContainer {
    pub fn list(root: &Path) -> Result<Vec<Arc<TakeoutFile>>, String> {
        let container = Arc::new(FolderContainer { root: root.into() });
        let mut files = Vec::new();
        let mut folders = vec![root.to_path_buf()];
        while let Some(folder) = folders.pop() {
            let mut children: Vec<_> = std::fs::read_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))?.flatten().collect();
            children.sort_by_key(|c| c.file_name());
            for child in children {
                let path = child.path();
                let Ok(kind) = child.file_type() else { continue };
                if kind.is_symlink() {
                    continue;
                }
                if kind.is_dir() {
                    folders.push(path);
                } else if kind.is_file() {
                    let relative = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
                    if relative.split('/').any(|s| s.starts_with('.')) {
                        continue;
                    }
                    files.push(TakeoutFile::new(relative, child.metadata().map(|m| m.len()).unwrap_or(0), None, container.clone()));
                }
            }
        }
        Ok(files)
    }

    fn path(&self, file: &TakeoutFile) -> PathBuf {
        self.root.join(&file.path)
    }
}

impl TakeoutContainer for FolderContainer {
    fn extract(&self, file: &TakeoutFile, dest: &Path, on_bytes: &dyn Fn(u64)) -> Result<(), String> {
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::copy(self.path(file), dest).map_err(|e| format!("{}: {e}", file.path))?;
        on_bytes(file.size);
        Ok(())
    }

    fn read_text(&self, file: &TakeoutFile) -> Result<String, String> {
        Ok(String::from_utf8_lossy(&std::fs::read(self.path(file)).map_err(|e| e.to_string())?).into_owned())
    }

    fn compute_crc32(&self, file: &TakeoutFile) -> Result<u32, String> {
        let mut input = std::fs::File::open(self.path(file)).map_err(|e| e.to_string())?;
        let mut hasher = crc32fast::Hasher::new();
        let mut buffer = vec![0u8; 256 * 1024];
        loop {
            let n = input.read(&mut buffer).map_err(|e| e.to_string())?;
            if n == 0 {
                return Ok(hasher.finalize());
            }
            hasher.update(&buffer[..n]);
        }
    }
}

/// Every file of the selection.
pub fn list_takeout(zips: &[String], folders: &[String], on_progress: &dyn Fn(&str, usize, usize)) -> Result<Vec<Arc<TakeoutFile>>, String> {
    let mut files = Vec::new();
    let total = zips.len() + folders.len();
    let base = |p: &str| Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    for (done, path) in zips.iter().enumerate() {
        on_progress(&format!("Opening {}", base(path)), done, total);
        files.extend(ZipContainer::open(Path::new(path)).map_err(|e| format!("{}: {e}", base(path)))?.1);
    }
    for (i, path) in folders.iter().enumerate() {
        on_progress(&format!("Reading {}", base(path)), zips.len() + i, total);
        files.extend(FolderContainer::list(Path::new(path))?);
    }
    Ok(files)
}

/// The bytes of every file of the selection, unpacked.
pub fn takeout_size(zips: &[String], folders: &[String]) -> Result<u64, String> {
    Ok(list_takeout(zips, folders, &|_, _, _| {})?.iter().fold(0u64, |sum, f| sum.saturating_add(f.size)))
}

pub struct TakeoutSource;

impl PhotoSource for TakeoutSource {
    fn source_name(&self) -> String {
        "google-photos".into()
    }

    fn fetch(&self, item: &SourceItem, dest: &Path, on_bytes: &(dyn Fn(u64) + Sync)) -> Result<(), String> {
        let entry = item.reference.downcast_ref::<TakeoutEntry>().ok_or("not a Takeout item")?;
        entry.file.container.extract(&entry.file, dest, on_bytes)
    }

    fn fetch_clip(&self, item: &SourceItem, dest: &Path) -> Result<bool, String> {
        let entry = item.reference.downcast_ref::<TakeoutEntry>().ok_or("not a Takeout item")?;
        let Some(clip) = &entry.clip else { return Ok(false) };
        clip.container.extract(clip, dest, &|_| {})?;
        Ok(true)
    }
}

pub fn sidecar_from_takeout(entry: &TakeoutEntry, facts: &PreparedFacts, imported_at_ms: i64) -> SidecarData {
    let meta = entry.meta.as_ref();
    SidecarData {
        description: meta.and_then(|m| m.description.clone()),
        rating: meta.is_some_and(|m| m.favorite).then_some(5),
        tags: meta.map(|m| m.people.iter().map(|p| format!("People/{p}")).collect()).unwrap_or_default(),
        wall_ms: Some(facts.resolved.wall_ms),
        offset_minutes: facts.resolved.offset_minutes,
        latitude: facts.latitude,
        longitude: facts.longitude,
        source: "google-photos".into(),
        date_source: Some(facts.resolved.source.label().into()),
        imported_at_utc_ms: Some(imported_at_ms),
        created_at_utc_ms: meta.and_then(|m| m.taken_at),
        original_file_name: Some(meta.and_then(|m| m.title.clone()).unwrap_or_else(|| entry.file.name().to_string())),
        original_path: Some(entry.file.path.clone()),
        visibility: Some(if meta.is_some_and(|m| m.archived) { "archive" } else { "timeline" }.into()),
        archived: Some(meta.is_some_and(|m| m.archived)),
        duration_seconds: facts.duration_seconds,
        raw_json: meta.map(|m| m.raw.clone()),
        ..Default::default()
    }
}

/// What the app will do with a scanned Takeout.
pub fn takeout_plan(scan: &TakeoutScan, include_archived: bool, import_albums: bool) -> PhotoImportPlan {
    let imported_at = chrono::Utc::now().timestamp_millis();
    let mut items = Vec::new();
    let mut kept = std::collections::HashSet::new();
    for entry in &scan.entries {
        let archived = entry.meta.as_ref().is_some_and(|m| m.archived);
        if archived && !include_archived {
            continue;
        }
        kept.insert(entry.content_key.clone());
        let clip_extension = entry
            .clip
            .as_ref()
            .and_then(|c| Path::new(c.name()).extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())))
            .unwrap_or_else(|| ".mov".into());
        let meta = entry.meta.clone();
        let shared = entry.clone();
        items.push(SourceItem {
            key: entry.content_key.clone(),
            file_name: entry.file.name().to_string(),
            size: Some(entry.file.size),
            library: if archived { LibraryRef::named(DEFAULT_ARCHIVED_LIBRARY_NAME) } else { LibraryRef::main() },
            item_id: None,
            content_key: Some(entry.content_key.clone()),
            is_video: is_video_file(entry.file.name()),
            favorite: meta.as_ref().is_some_and(|m| m.favorite),
            has_clip: entry.clip.is_some(),
            clip_extension,
            created_at: meta.as_ref().and_then(|m| m.taken_at),
            latitude: meta.as_ref().and_then(|m| m.latitude),
            longitude: meta.as_ref().and_then(|m| m.longitude),
            reference: Arc::new(entry.clone()),
            sidecar: Arc::new(move |facts| sidecar_from_takeout(&shared, facts, imported_at)),
        });
    }
    PhotoImportPlan {
        items,
        albums: if import_albums {
            scan.albums
                .iter()
                .map(|album| AlbumPlan {
                    name: album.name.clone(),
                    description: album.description.clone(),
                    item_keys: album.content_keys.iter().filter(|k| kept.contains(*k)).cloned().collect(),
                    ..Default::default()
                })
                .collect()
        } else {
            Vec::new()
        },
        problems: scan.problems.clone(),
    }
}
