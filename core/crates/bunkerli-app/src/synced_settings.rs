//! Preferences of one vault that every device shares (`synced_vault_settings.dart`,
//! `synced_settings.dart`). Each setting carries its own stamped choice and settings merge one by
//! one, so devices changing different settings never overwrite each other. Each device keeps its own
//! file (`.settings/<device id>.json`) and reads everyone's.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex};

use bunkerli_core::roots::placeholder::is_placeholder;
use bunkerli_store::Result;
use serde_json::{Map, Value, json};

use crate::previews::PrepareOptions;
use crate::settings::{SettingsFile, SettingsValue};
use crate::uploads::{UploadOptions, UploadRequest};
use crate::vault::VaultApp;

/// The folder at the vault's root that holds the synced settings, one file per device.
pub const SYNCED_SETTINGS_FOLDER: &str = ".settings";

/// A setting's value with when and by which device it was chosen. Two devices that changed the same
/// setting meet at the later choice; a tie goes to the larger device id, so every device settles on
/// the same one.
#[derive(Clone, Debug, PartialEq)]
pub struct Stamped<T> {
    pub value: T,
    /// Unix milliseconds, kept strictly increasing on one device.
    pub at: i64,
    pub by: String,
}

impl<T: Clone> Stamped<T> {
    pub fn beats<U>(&self, other: &Stamped<U>) -> bool {
        if self.at != other.at { self.at > other.at } else { self.by > other.by }
    }

    pub fn newer(a: &Option<Stamped<T>>, b: &Option<Stamped<T>>) -> Option<Stamped<T>> {
        match (a, b) {
            (None, b) => b.clone(),
            (a, None) => a.clone(),
            (Some(a), Some(b)) => Some(if b.beats(a) { b.clone() } else { a.clone() }),
        }
    }

    fn to_json(&self, write: impl Fn(&T) -> Value) -> Value {
        json!({"at": self.at, "by": self.by, "value": write(&self.value)})
    }

    fn from_json(json: Option<&Value>, read: impl Fn(&Value) -> Option<T>) -> Option<Stamped<T>> {
        let m = json?.as_object()?;
        let at = m.get("at")?.as_i64()?;
        let by = m.get("by")?.as_str()?.to_string();
        let value = read(m.get("value")?)?;
        Some(Stamped { value, at, by })
    }
}

/// Hands out the stamp for one change.
#[derive(Clone, Debug)]
pub struct Stamp {
    pub at: i64,
    pub by: String,
}

impl Stamp {
    pub fn of<T>(&self, value: T) -> Stamped<T> {
        Stamped { value, at: self.at, by: self.by.clone() }
    }
}

/// What Photos sorts albums by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlbumSort {
    LatestPhoto,
    Name,
    Count,
}

impl AlbumSort {
    /// The direction a sort starts in: names run A to Z, dates and counts biggest first.
    pub fn ascending_by_default(self) -> bool {
        self == AlbumSort::Name
    }
}

/// How the album list is sorted, the same on every device and in every library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlbumOrder {
    pub sort: AlbumSort,
    pub ascending: bool,
}

impl AlbumOrder {
    /// Newest photo first.
    pub const INITIAL: AlbumOrder = AlbumOrder { sort: AlbumSort::LatestPhoto, ascending: false };

    fn from_json(v: &Value) -> Option<AlbumOrder> {
        let m = v.as_object()?;
        let sort = match m.get("sort")?.as_str()? {
            "latestPhoto" => AlbumSort::LatestPhoto,
            "name" => AlbumSort::Name,
            "count" => AlbumSort::Count,
            _ => return None,
        };
        Some(AlbumOrder { sort, ascending: m.get("ascending")?.as_bool()? })
    }

    fn to_json(self) -> Value {
        let sort = match self.sort {
            AlbumSort::LatestPhoto => "latestPhoto",
            AlbumSort::Name => "name",
            AlbumSort::Count => "count",
        };
        json!({"sort": sort, "ascending": self.ascending})
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SyncedVaultSettings {
    /// How the album list is sorted; none until someone chooses.
    pub album_order: Option<Stamped<AlbumOrder>>,
    pub photo_search_enabled: Option<Stamped<bool>>,
    pub photo_search_only_while_charging: Option<Stamped<bool>>,
    pub people_enabled: Option<Stamped<bool>>,
    pub people_background: Option<Stamped<bool>>,
    pub people_only_while_charging: Option<Stamped<bool>>,
    pub face_model: Option<Stamped<String>>,
    pub people_minimum_appearances: BTreeMap<String, Stamped<i64>>,
    /// Settings a newer version of the app wrote that this one doesn't know, kept as they are so
    /// rewriting the file doesn't drop them.
    pub unknown: BTreeMap<String, Stamped<Value>>,
}

const KNOWN: [&str; 8] = [
    "albumOrder",
    "photoSearchEnabled",
    "photoSearchOnlyWhileCharging",
    "peopleEnabled",
    "peopleBackground",
    "peopleOnlyWhileCharging",
    "faceModel",
    "peopleMinimumAppearances",
];

fn as_bool(v: &Value) -> Option<bool> {
    v.as_bool()
}

impl SyncedVaultSettings {
    /// People settings as the job checks read them.
    pub fn people_settings(&self) -> crate::settings::JobSettings {
        crate::settings::JobSettings {
            enabled: self.people_enabled.as_ref().map(|s| s.value).unwrap_or(false),
            background: self.people_background.as_ref().map(|s| s.value).unwrap_or(true),
            only_while_charging: false,
        }
    }

    /// The later choice of every setting.
    pub fn merge(&self, other: &SyncedVaultSettings) -> SyncedVaultSettings {
        let mut unknown = self.unknown.clone();
        for (k, v) in &other.unknown {
            let merged = Stamped::newer(&unknown.get(k).cloned(), &Some(v.clone())).unwrap();
            unknown.insert(k.clone(), merged);
        }
        let mut minimum: BTreeMap<String, Stamped<i64>> = BTreeMap::new();
        for key in self.people_minimum_appearances.keys().chain(other.people_minimum_appearances.keys()) {
            let m = Stamped::newer(&self.people_minimum_appearances.get(key).cloned(), &other.people_minimum_appearances.get(key).cloned()).unwrap();
            minimum.insert(key.clone(), m);
        }
        SyncedVaultSettings {
            album_order: Stamped::newer(&self.album_order, &other.album_order),
            photo_search_enabled: Stamped::newer(&self.photo_search_enabled, &other.photo_search_enabled),
            photo_search_only_while_charging: Stamped::newer(&self.photo_search_only_while_charging, &other.photo_search_only_while_charging),
            people_enabled: Stamped::newer(&self.people_enabled, &other.people_enabled),
            people_background: Stamped::newer(&self.people_background, &other.people_background),
            people_only_while_charging: Stamped::newer(&self.people_only_while_charging, &other.people_only_while_charging),
            face_model: Stamped::newer(&self.face_model, &other.face_model),
            people_minimum_appearances: minimum,
            unknown,
        }
    }

    /// The latest time any setting here was chosen, or 0.
    pub fn latest_at(&self) -> i64 {
        [
            self.album_order.as_ref().map(|s| s.at),
            self.photo_search_enabled.as_ref().map(|s| s.at),
            self.photo_search_only_while_charging.as_ref().map(|s| s.at),
            self.people_enabled.as_ref().map(|s| s.at),
            self.people_background.as_ref().map(|s| s.at),
            self.people_only_while_charging.as_ref().map(|s| s.at),
            self.face_model.as_ref().map(|s| s.at),
        ]
        .into_iter()
        .flatten()
        .chain(self.people_minimum_appearances.values().map(|s| s.at))
        .chain(self.unknown.values().map(|s| s.at))
        .max()
        .unwrap_or(0)
    }
}

impl SettingsValue for SyncedVaultSettings {
    fn from_json(json: &Map<String, Value>) -> Self {
        let mut unknown = BTreeMap::new();
        for (k, v) in json {
            if KNOWN.contains(&k.as_str()) {
                continue;
            }
            if let Some(s) = Stamped::from_json(Some(v), |v| Some(v.clone())) {
                unknown.insert(k.clone(), s);
            }
        }
        let mut minimum = BTreeMap::new();
        if let Some(values) = json.get("peopleMinimumAppearances").and_then(Value::as_object) {
            for (k, v) in values {
                if let Some(s) = Stamped::from_json(Some(v), |v| v.as_i64().filter(|n| *n >= 0)) {
                    minimum.insert(k.clone(), s);
                }
            }
        }
        SyncedVaultSettings {
            album_order: Stamped::from_json(json.get("albumOrder"), AlbumOrder::from_json),
            photo_search_enabled: Stamped::from_json(json.get("photoSearchEnabled"), as_bool),
            photo_search_only_while_charging: Stamped::from_json(json.get("photoSearchOnlyWhileCharging"), as_bool),
            people_enabled: Stamped::from_json(json.get("peopleEnabled"), as_bool),
            people_background: Stamped::from_json(json.get("peopleBackground"), as_bool),
            people_only_while_charging: Stamped::from_json(json.get("peopleOnlyWhileCharging"), as_bool),
            face_model: Stamped::from_json(json.get("faceModel"), |v| v.as_str().map(String::from)),
            people_minimum_appearances: minimum,
            unknown,
        }
    }

    fn to_json(&self) -> Value {
        let mut m = Map::new();
        for (k, v) in &self.unknown {
            m.insert(k.clone(), v.to_json(|v| v.clone()));
        }
        if let Some(s) = &self.album_order {
            m.insert("albumOrder".into(), s.to_json(|v| v.to_json()));
        }
        macro_rules! put {
            ($name:literal, $field:expr, $write:expr) => {
                if let Some(s) = &$field {
                    m.insert($name.into(), s.to_json($write));
                }
            };
        }
        put!("photoSearchEnabled", self.photo_search_enabled, |v| json!(v));
        put!("photoSearchOnlyWhileCharging", self.photo_search_only_while_charging, |v| json!(v));
        put!("peopleEnabled", self.people_enabled, |v| json!(v));
        put!("peopleBackground", self.people_background, |v| json!(v));
        put!("peopleOnlyWhileCharging", self.people_only_while_charging, |v| json!(v));
        put!("faceModel", self.face_model, |v| json!(v));
        if !self.people_minimum_appearances.is_empty() {
            let mut inner = Map::new();
            for (k, v) in &self.people_minimum_appearances {
                inner.insert(k.clone(), v.to_json(|v| json!(v)));
            }
            m.insert("peopleMinimumAppearances".into(), Value::Object(inner));
        }
        Value::Object(m)
    }
}

/// The vault's `SyncedVaultSettings` on this device: the merged value (kept in a local file so it is
/// right before the vault is read and offline) plus the traffic with the vault. A change shows at
/// once, is stamped and goes up as this device's own file; other devices' files are read by
/// `refresh` and merged in.
pub struct SyncedSettings {
    app: Arc<VaultApp>,
    device_id: String,
    pub settings: Arc<SettingsFile<SyncedVaultSettings>>,
    remote: Mutex<HashMap<String, (String, SyncedVaultSettings)>>,
    last_at: Mutex<i64>,
    uploads: Mutex<()>,
}

impl SyncedSettings {
    pub fn open(app: Arc<VaultApp>, cache: &Path, device_id: &str) -> Arc<SyncedSettings> {
        let settings = SettingsFile::load(cache, SyncedVaultSettings::default());
        let last = settings.value().latest_at();
        Arc::new(SyncedSettings { app, device_id: device_id.into(), settings, remote: Mutex::new(HashMap::new()), last_at: Mutex::new(last), uploads: Mutex::new(()) })
    }

    fn stamp(&self) -> Stamp {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        let mut last = self.last_at.lock().unwrap();
        *last = if now > *last { now } else { *last + 1 };
        Stamp { at: *last, by: self.device_id.clone() }
    }

    /// Applies a change, stamping what it chooses, and uploads this device's file.
    pub fn update(&self, change: impl FnOnce(&SyncedVaultSettings, &Stamp) -> SyncedVaultSettings) -> Result<()> {
        let before = self.settings.value();
        let stamp = self.stamp();
        self.settings.update(|current| change(current, &stamp))?;
        let after = self.settings.value();
        if after == before {
            return Ok(());
        }
        self.upload(&after)
    }

    /// Takes in what other devices chose. Cheap when nothing changed (a listing, no download).
    pub fn refresh(&self) -> Result<()> {
        let items = crate::vault::futures_block(self.app.listing_for(&[SYNCED_SETTINGS_FOLDER.to_string()]))?;
        let mut names = Vec::new();
        for item in items {
            let Some(hash) = item.hash.clone() else { continue };
            if item.is_dir || !item.name.ends_with(".json") || is_placeholder(&hash) {
                continue;
            }
            names.push(item.name.clone());
            if self.remote.lock().unwrap().get(&item.name).is_some_and(|(h, _)| *h == hash) {
                continue;
            }
            let read = (|| -> Result<Option<SyncedVaultSettings>> {
                let path = self.app.previews.prepare_preview(&hash, &item.name, &PrepareOptions { small: true, ..Default::default() })?;
                Ok(match serde_json::from_str::<Value>(&std::fs::read_to_string(path)?) {
                    Ok(Value::Object(m)) => Some(SyncedVaultSettings::from_json(&m)),
                    _ => None,
                })
            })();
            match read {
                Ok(Some(value)) => {
                    self.remote.lock().unwrap().insert(item.name.clone(), (hash, value));
                }
                Ok(None) => {}
                Err(e) => log::warn!("could not read {}: {e}", item.name),
            }
        }
        let merged = {
            let mut remote = self.remote.lock().unwrap();
            remote.retain(|name, _| names.contains(name));
            remote.values().fold(self.settings.value(), |all, (_, r)| all.merge(r))
        };
        {
            let mut last = self.last_at.lock().unwrap();
            if merged.latest_at() > *last {
                *last = merged.latest_at();
            }
        }
        self.settings.update(|_| merged.clone())?;
        Ok(())
    }

    fn upload(&self, value: &SyncedVaultSettings) -> Result<()> {
        let _serial = self.uploads.lock().unwrap();
        let name = format!("{}.json", self.device_id);
        let scratch = self.app.session.dir.join("settings_tmp").join(bunkerli_core::vault::random_id());
        std::fs::create_dir_all(&scratch)?;
        let result = (|| -> Result<()> {
            let file = scratch.join(&name);
            std::fs::write(&file, serde_json::to_string_pretty(&value.to_json())?)?;
            crate::vault::futures_block(self.app.add_uploads(
                &[UploadRequest { parent_path: vec![SYNCED_SETTINGS_FOLDER.to_string()], name, local_source_path: file.to_string_lossy().into_owned() }],
                UploadOptions::default(),
                None,
            ))?;
            Ok(())
        })();
        let _ = std::fs::remove_dir_all(&scratch);
        result
    }
}
