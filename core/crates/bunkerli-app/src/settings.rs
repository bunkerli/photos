//! Preferences held in memory and kept in a JSON file (`settings_file.dart`,
//! `local_device_settings.dart`, `local_vault_settings.dart`). A field that is missing or has the
//! wrong type falls back to its default, so a damaged or older file never stops the rest from
//! loading.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value, json};

use crate::previews::DEFAULT_PREVIEW_CACHE_LIMIT;

pub trait SettingsValue: Clone + PartialEq + Send + Sync + 'static {
    fn from_json(json: &Map<String, Value>) -> Self;
    fn to_json(&self) -> Value;
}

fn bool_or(m: &Map<String, Value>, name: &str, fallback: bool) -> bool {
    m.get(name).and_then(Value::as_bool).unwrap_or(fallback)
}

fn int_or(m: &Map<String, Value>, name: &str, fallback: i64) -> i64 {
    m.get(name).and_then(Value::as_i64).unwrap_or(fallback)
}

fn double_or_none(m: &Map<String, Value>, name: &str) -> Option<f64> {
    m.get(name).and_then(Value::as_f64)
}

fn object_or_none<'a>(m: &'a Map<String, Value>, name: &str) -> Option<&'a Map<String, Value>> {
    m.get(name).and_then(Value::as_object)
}

type Listener = Arc<dyn Fn() + Send + Sync>;

/// One settings value held in memory and kept in a JSON file. `update` applies a change, notifies
/// and writes straight away: settings change by hand, rarely.
pub struct SettingsFile<T: SettingsValue> {
    value: Mutex<T>,
    path: Option<PathBuf>,
    listeners: Mutex<Vec<Listener>>,
}

impl<T: SettingsValue> SettingsFile<T> {
    /// Reads `path`, or starts from `defaults` if it is missing or unreadable.
    pub fn load(path: &Path, defaults: T) -> Arc<SettingsFile<T>> {
        let value = Self::read(path).unwrap_or(defaults);
        Arc::new(SettingsFile { value: Mutex::new(value), path: Some(path.to_path_buf()), listeners: Mutex::new(Vec::new()) })
    }

    fn read(path: &Path) -> Option<T> {
        match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<Value>(&text) {
                Ok(Value::Object(map)) => Some(T::from_json(&map)),
                Ok(_) => None,
                Err(e) => {
                    log::warn!("could not read {}: {e}", path.display());
                    None
                }
            },
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                log::warn!("could not read {}: {e}", path.display());
                None
            }
            Err(_) => None,
        }
    }

    /// Reads the file again, for another process on this device may have written it (Photos and
    /// Keep share it); tells the listeners and answers true when that changed anything.
    pub fn reload(&self) -> bool {
        let Some(read) = self.path.as_deref().and_then(Self::read) else { return false };
        {
            let mut v = self.value.lock().unwrap();
            if *v == read {
                return false;
            }
            *v = read;
        }
        for l in self.listeners.lock().unwrap().clone() {
            l();
        }
        true
    }

    /// Held in memory only, for tests.
    pub fn in_memory(value: T) -> Arc<SettingsFile<T>> {
        Arc::new(SettingsFile { value: Mutex::new(value), path: None, listeners: Mutex::new(Vec::new()) })
    }

    pub fn value(&self) -> T {
        self.value.lock().unwrap().clone()
    }

    pub fn add_listener(&self, listener: impl Fn() + Send + Sync + 'static) {
        self.listeners.lock().unwrap().push(Arc::new(listener));
    }

    pub fn update(&self, change: impl FnOnce(&T) -> T) -> std::io::Result<()> {
        self.reload();
        let next = {
            let mut v = self.value.lock().unwrap();
            let next = change(&v);
            if next == *v {
                return Ok(());
            }
            *v = next.clone();
            next
        };
        for l in self.listeners.lock().unwrap().clone() {
            l();
        }
        if let Some(path) = &self.path {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let tmp = path.with_extension("tmp");
            std::fs::write(&tmp, serde_json::to_string(&next.to_json())?)?;
            std::fs::rename(&tmp, path)?;
        }
        Ok(())
    }
}

/// Choices about one low power background job (finding people, finding duplicates). Every such job
/// is held by the same checks: whether it is enabled, whether the device is charging and not in Low
/// Power Mode, and whether the system may wake the app for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobSettings {
    /// Run the job. People starts off, because it is biometric processing and so a consent decision
    /// as much as a setting; Duplicates starts on.
    pub enabled: bool,
    /// Only while the device is plugged in (and not in Low Power Mode).
    pub only_while_charging: bool,
    /// Let the system wake the app to run while it is charging.
    pub background: bool,
}

impl Default for JobSettings {
    fn default() -> Self {
        JobSettings { enabled: false, only_while_charging: true, background: true }
    }
}

/// Finding duplicates starts on: it reads only brightness, not faces.
pub const DEFAULT_DUPLICATE_SETTINGS: JobSettings = JobSettings { enabled: true, only_while_charging: true, background: true };

impl JobSettings {
    pub fn from_json(json: Option<&Map<String, Value>>, d: &JobSettings) -> JobSettings {
        let Some(m) = json else { return d.clone() };
        JobSettings { enabled: bool_or(m, "enabled", d.enabled), only_while_charging: bool_or(m, "onlyWhileCharging", d.only_while_charging), background: bool_or(m, "background", d.background) }
    }

    pub fn to_json(&self) -> Value {
        json!({"enabled": self.enabled, "onlyWhileCharging": self.only_while_charging, "background": self.background})
    }
}

/// The face model People uses until another is chosen: the one built into the app.
pub const DEFAULT_FACE_MODEL: &str = "sface-2021dec";

/// Preferences that belong to this device rather than to any vault, shared by every app on it.
#[derive(Clone, Debug, PartialEq)]
pub struct LocalDeviceSettings {
    /// Hold file uploads back while the device is on cellular data.
    pub upload_only_on_wifi: bool,
    /// macOS: hold all syncing while the Mac is on a hotspot.
    pub pause_sync_on_hotspot: bool,
    /// While on battery power (or in Low Power Mode), run background work one job at a time.
    pub conserve_on_battery: bool,
    /// The most the preview cache may take of this device, in bytes; 0 for no limit.
    pub preview_cache_limit: i64,
    /// How the Files browser sorts and lays out a folder, kept as written.
    pub file_view: Option<Value>,
    /// macOS: the sidebar's width as last dragged, or none for its default.
    pub sidebar_width: Option<f64>,
    pub mirror_from_device: bool,
    pub mirror_background: bool,
    /// Whether adding a big archive asks first, since archives store poorly.
    pub warn_about_archives: bool,
    /// Photos: list the Hidden library in the navigation (it still asks for Touch ID to open).
    pub show_hidden_library: bool,
    /// Photos: show HDR photos and videos in the viewer as ordinary SDR pictures.
    pub disable_hdr: bool,
    /// Photos: mark photos the duplicates scan found to be the same scene with a bar across them.
    pub show_stack_suggestions: bool,
    pub welcomed_files: bool,
    pub welcomed_photos: bool,
    /// Keep: show every remembered account as a location in Finder / the Files app.
    pub files_location: bool,
    /// Photos: when the notice offering to delete backed-up photos from this device was last
    /// dismissed, in milliseconds since the epoch; 0 for never.
    pub clean_up_dismissed_at: i64,
}

impl Default for LocalDeviceSettings {
    fn default() -> Self {
        LocalDeviceSettings {
            upload_only_on_wifi: false,
            pause_sync_on_hotspot: true,
            conserve_on_battery: true,
            preview_cache_limit: DEFAULT_PREVIEW_CACHE_LIMIT as i64,
            file_view: None,
            sidebar_width: None,
            mirror_from_device: false,
            mirror_background: false,
            warn_about_archives: true,
            show_hidden_library: true,
            disable_hdr: false,
            show_stack_suggestions: true,
            welcomed_files: false,
            welcomed_photos: false,
            files_location: true,
            clean_up_dismissed_at: 0,
        }
    }
}

impl SettingsValue for LocalDeviceSettings {
    fn from_json(m: &Map<String, Value>) -> Self {
        let d = LocalDeviceSettings::default();
        LocalDeviceSettings {
            upload_only_on_wifi: bool_or(m, "uploadOnlyOnWifi", d.upload_only_on_wifi),
            pause_sync_on_hotspot: bool_or(m, "pauseSyncOnHotspot", d.pause_sync_on_hotspot),
            conserve_on_battery: bool_or(m, "conserveOnBattery", d.conserve_on_battery),
            preview_cache_limit: int_or(m, "previewCacheLimit", d.preview_cache_limit),
            file_view: object_or_none(m, "fileView").map(|o| Value::Object(o.clone())),
            sidebar_width: double_or_none(m, "sidebarWidth"),
            mirror_from_device: bool_or(m, "mirrorFromDevice", d.mirror_from_device),
            mirror_background: bool_or(m, "mirrorBackground", d.mirror_background),
            warn_about_archives: bool_or(m, "warnAboutArchives", d.warn_about_archives),
            show_hidden_library: bool_or(m, "showHiddenLibrary", d.show_hidden_library),
            disable_hdr: bool_or(m, "disableHdr", d.disable_hdr),
            show_stack_suggestions: bool_or(m, "showStackSuggestions", d.show_stack_suggestions),
            welcomed_files: bool_or(m, "welcomedFiles", d.welcomed_files),
            welcomed_photos: bool_or(m, "welcomedPhotos", d.welcomed_photos),
            files_location: bool_or(m, "filesLocation", d.files_location),
            clean_up_dismissed_at: int_or(m, "cleanUpDismissedAt", d.clean_up_dismissed_at),
        }
    }

    fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("uploadOnlyOnWifi".into(), json!(self.upload_only_on_wifi));
        m.insert("pauseSyncOnHotspot".into(), json!(self.pause_sync_on_hotspot));
        m.insert("conserveOnBattery".into(), json!(self.conserve_on_battery));
        m.insert("previewCacheLimit".into(), json!(self.preview_cache_limit));
        if let Some(v) = &self.file_view {
            m.insert("fileView".into(), v.clone());
        }
        if let Some(w) = self.sidebar_width {
            m.insert("sidebarWidth".into(), json!(w));
        }
        m.insert("mirrorFromDevice".into(), json!(self.mirror_from_device));
        m.insert("mirrorBackground".into(), json!(self.mirror_background));
        m.insert("warnAboutArchives".into(), json!(self.warn_about_archives));
        m.insert("showHiddenLibrary".into(), json!(self.show_hidden_library));
        m.insert("disableHdr".into(), json!(self.disable_hdr));
        m.insert("showStackSuggestions".into(), json!(self.show_stack_suggestions));
        m.insert("welcomedFiles".into(), json!(self.welcomed_files));
        m.insert("welcomedPhotos".into(), json!(self.welcomed_photos));
        m.insert("filesLocation".into(), json!(self.files_location));
        m.insert("cleanUpDismissedAt".into(), json!(self.clean_up_dismissed_at));
        Value::Object(m)
    }
}

/// The photo grid's zoom steps: negative shows smaller photos (more per row), positive larger.
pub const GRID_ZOOM_STEPS: std::ops::RangeInclusive<i64> = -2..=2;

/// The width a photo tile aims for at zoom 0, in points.
pub const GRID_TILE_TARGET: f64 = 160.0;

/// Photos per row for a grid `width` points wide at `zoom`. Zoom 0 aims for tiles about
/// [GRID_TILE_TARGET] wide, never fewer than 3 per row; each step away from 0 adds or removes about a
/// quarter of that count (at least one), down to 1 per row.
pub fn grid_columns(width: f64, zoom: i64) -> i64 {
    let base = if width > 0.0 { ((width / GRID_TILE_TARGET).round() as i64).max(3) } else { 3 };
    zoom_columns(base, zoom)
}

/// The columns of a grid that has `base` columns at zoom 0, at `zoom`: each step adds or removes
/// about a quarter of `base` (at least one), down to 1.
pub fn zoom_columns(base: i64, zoom: i64) -> i64 {
    let step = ((base as f64 / 4.0).round() as i64).max(1);
    (base - clamp_zoom(zoom) * step).max(1)
}

pub fn clamp_zoom(zoom: i64) -> i64 {
    zoom.clamp(*GRID_ZOOM_STEPS.start(), *GRID_ZOOM_STEPS.end())
}

/// The zoom closest to a photos-per-row count saved before the grid followed its width: the old
/// defaults (3 on a phone, 8 elsewhere) are zoom 0.
fn grid_zoom_from_columns(columns: i64, mobile: bool) -> i64 {
    let base = if mobile { 3 } else { 8 };
    let step = ((base as f64 / 4.0).round() as i64).max(1);
    GRID_ZOOM_STEPS.min_by_key(|z| ((base - z * step).max(1) - columns).abs()).unwrap_or(0)
}

/// How Photos shows albums.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlbumLayout {
    Tiles,
    List,
}

/// Preferences of one vault on this device, shared by every app that opens it. Not synced.
#[derive(Clone, Debug, PartialEq)]
pub struct LocalVaultSettings {
    /// Photos: the timeline's zoom step; see [grid_columns].
    pub grid_zoom: i64,
    /// Photos: the zoom steps of the trips, people and album tiles; see [zoom_columns].
    pub trips_zoom: i64,
    pub people_zoom: i64,
    pub albums_zoom: i64,
    /// Photos: whether albums are tiles or rows.
    pub album_layout: AlbumLayout,
    /// Photos: the timeline is in month groups, each under its date.
    pub group_by_date: bool,
    /// Photos: finding duplicates.
    pub duplicates: JobSettings,
    /// Photos: back up this device's photo library into the vault.
    pub device_backup: bool,
    /// Photos: offer to delete backed-up photos from this device, in a notice on the timeline.
    pub ask_to_clean_up: bool,
}

impl Default for LocalVaultSettings {
    fn default() -> Self {
        LocalVaultSettings { grid_zoom: 0, trips_zoom: 0, people_zoom: 0, albums_zoom: 0, album_layout: AlbumLayout::Tiles, group_by_date: false, duplicates: DEFAULT_DUPLICATE_SETTINGS, device_backup: false, ask_to_clean_up: true }
    }
}

/// Whether this build is for a phone. The macOS and Windows apps are not.
pub const MOBILE: bool = cfg!(any(target_os = "ios", target_os = "android"));

impl SettingsValue for LocalVaultSettings {
    fn from_json(m: &Map<String, Value>) -> Self {
        let d = LocalVaultSettings::default();
        LocalVaultSettings {
            grid_zoom: match m.get("gridZoom").and_then(Value::as_i64) {
                Some(z) => clamp_zoom(z),
                None => m.get("gridColumns").and_then(Value::as_i64).map_or(d.grid_zoom, |c| grid_zoom_from_columns(c, MOBILE)),
            },
            trips_zoom: m.get("tripsZoom").and_then(Value::as_i64).map_or(d.trips_zoom, clamp_zoom),
            people_zoom: m.get("peopleZoom").and_then(Value::as_i64).map_or(d.people_zoom, clamp_zoom),
            albums_zoom: m.get("albumsZoom").and_then(Value::as_i64).map_or(d.albums_zoom, clamp_zoom),
            album_layout: match m.get("albumLayout").and_then(Value::as_str) {
                Some("list") => AlbumLayout::List,
                Some("tiles") => AlbumLayout::Tiles,
                _ => d.album_layout,
            },
            group_by_date: bool_or(m, "groupByDate", d.group_by_date),
            duplicates: JobSettings::from_json(object_or_none(m, "duplicates"), &DEFAULT_DUPLICATE_SETTINGS),
            device_backup: bool_or(m, "deviceBackup", d.device_backup),
            ask_to_clean_up: bool_or(m, "askToCleanUp", d.ask_to_clean_up),
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "gridZoom": self.grid_zoom,
            "tripsZoom": self.trips_zoom,
            "peopleZoom": self.people_zoom,
            "albumsZoom": self.albums_zoom,
            "albumLayout": match self.album_layout { AlbumLayout::Tiles => "tiles", AlbumLayout::List => "list" },
            "groupByDate": self.group_by_date,
            "duplicates": self.duplicates.to_json(),
            "deviceBackup": self.device_backup,
            "askToCleanUp": self.ask_to_clean_up,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_columns_follow_the_width() {
        assert_eq!(grid_columns(390.0, 0), 3);
        assert_eq!(grid_columns(402.0, 0), 3);
        assert_eq!(grid_columns(1032.0, 0), 6);
        assert_eq!(grid_columns(1290.0, 0), 8);
        assert_eq!(grid_columns(0.0, 0), 3);
    }

    #[test]
    fn every_zoom_step_changes_the_count() {
        for width in [390.0, 820.0, 1290.0, 2400.0] {
            let counts: Vec<i64> = GRID_ZOOM_STEPS.map(|z| grid_columns(width, z)).collect();
            assert!(counts.windows(2).all(|w| w[0] > w[1]), "{width}: {counts:?}");
        }
        assert_eq!(grid_columns(1290.0, 9), grid_columns(1290.0, 2));
        assert_eq!(GRID_ZOOM_STEPS.map(|z| zoom_columns(3, z)).collect::<Vec<_>>(), [5, 4, 3, 2, 1]);
        assert_eq!(zoom_columns(2, 2), 1);
    }

    #[test]
    fn a_saved_count_becomes_the_nearest_zoom() {
        let read = |j: Value| LocalVaultSettings::from_json(j.as_object().unwrap()).grid_zoom;
        assert_eq!(grid_zoom_from_columns(3, true), 0);
        assert_eq!(grid_zoom_from_columns(2, true), 1);
        assert_eq!(grid_zoom_from_columns(6, true), -2);
        assert_eq!(grid_zoom_from_columns(8, false), 0);
        assert_eq!(grid_zoom_from_columns(4, false), 2);
        assert_eq!(grid_zoom_from_columns(12, false), -2);
        assert_eq!(read(json!({"gridZoom": -1, "gridColumns": 4})), -1);
        assert_eq!(read(json!({"gridZoom": 7})), 2);
        assert_eq!(read(json!({})), 0);
        assert_eq!(LocalVaultSettings::from_json(LocalVaultSettings { grid_zoom: 1, ..Default::default() }.to_json().as_object().unwrap()).grid_zoom, 1);
        let zooms = LocalVaultSettings { trips_zoom: -2, people_zoom: 1, albums_zoom: 2, ..Default::default() };
        assert_eq!(LocalVaultSettings::from_json(zooms.to_json().as_object().unwrap()), zooms);
        assert_eq!(LocalVaultSettings::from_json(json!({"peopleZoom": -9}).as_object().unwrap()).people_zoom, -2);
    }
}
