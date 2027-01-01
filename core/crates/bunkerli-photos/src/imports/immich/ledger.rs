//! The Immich assets an import skipped because the same bytes were already in the vault
//! (`immich_ledger.dart`), kept on this device so that running the import again neither downloads
//! them once more nor leaves them out of albums: an asset skipped this way has no item id of its
//! own to be recognised by.
//!
//! An entry only counts while the photo it points at is still in its library, so deleting that
//! photo makes the asset importable again, as deleting an imported one does.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::{Value, json};

/// The photo already in the vault that an Immich asset was skipped for.
#[derive(Clone, Debug, PartialEq)]
pub struct LedgerEntry {
    pub library_id: String,
    pub name: String,
    pub hash: String,
    pub size: i64,
    /// Whether what the import knew about the asset has been added to that photo. Until it has,
    /// the asset is not counted as already there, so the next run adds it.
    pub merged: bool,
}

impl LedgerEntry {
    fn from_json(json: &Value) -> Option<LedgerEntry> {
        Some(LedgerEntry { library_id: json["lib"].as_str()?.into(), name: json["name"].as_str()?.into(), hash: json["hash"].as_str()?.into(), size: json["size"].as_i64()?, merged: json["merged"] == Value::Bool(true) })
    }

    fn to_json(&self) -> Value {
        json!({"lib": self.library_id, "name": self.name, "hash": self.hash, "size": self.size, "merged": self.merged})
    }
}

pub struct ImmichLedger {
    file: PathBuf,
    data: Mutex<Option<HashMap<String, HashMap<String, LedgerEntry>>>>,
    unsaved: Mutex<usize>,
}

impl ImmichLedger {
    pub fn new(file: PathBuf) -> ImmichLedger {
        ImmichLedger { file, data: Mutex::new(None), unsaved: Mutex::new(0) }
    }

    fn with_data<T>(&self, f: impl FnOnce(&mut HashMap<String, HashMap<String, LedgerEntry>>) -> T) -> T {
        let mut guard = self.data.lock().unwrap();
        let data = guard.get_or_insert_with(|| {
            let mut data: HashMap<String, HashMap<String, LedgerEntry>> = HashMap::new();
            match std::fs::read_to_string(&self.file).ok().map(|t| serde_json::from_str::<Value>(&t)) {
                Some(Ok(Value::Object(libraries))) => {
                    for (library, entries) in libraries {
                        let entries: HashMap<String, LedgerEntry> = entries.as_object().into_iter().flatten().filter_map(|(id, e)| Some((id.clone(), LedgerEntry::from_json(e)?))).collect();
                        data.insert(library, entries);
                    }
                }
                Some(Err(e)) => log::warn!("could not read the duplicate ledger: {e}"),
                _ => {}
            }
            data
        });
        f(data)
    }

    /// The libraries the entries for imports into `into` point at.
    pub fn libraries(&self, into: &str) -> Vec<String> {
        let mut libraries: Vec<String> = self.with_data(|d| d.get(into).map(|e| e.values().map(|e| e.library_id.clone()).collect()).unwrap_or_default());
        libraries.sort();
        libraries.dedup();
        libraries
    }

    /// The entries for imports into `into` whose photo is still there. `hashes_in` lists the
    /// `name\0hash` of everything a library holds.
    pub fn valid(&self, into: &str, hashes_in: &mut dyn FnMut(&str) -> HashSet<String>) -> HashMap<String, LedgerEntry> {
        let entries = self.with_data(|d| d.get(into).cloned()).unwrap_or_default();
        let mut by_library: HashMap<String, HashSet<String>> = HashMap::new();
        entries
            .into_iter()
            .filter(|(_, entry)| by_library.entry(entry.library_id.clone()).or_insert_with(|| hashes_in(&entry.library_id)).contains(&format!("{}\u{0}{}", entry.name, entry.hash)))
            .collect()
    }

    pub fn add(&self, into: &str, id: &str, entry: LedgerEntry) {
        self.with_data(|d| {
            d.entry(into.into()).or_default().insert(id.into(), entry);
        });
        let due = {
            let mut unsaved = self.unsaved.lock().unwrap();
            *unsaved += 1;
            *unsaved >= 50
        };
        if due {
            self.save();
        }
    }

    pub fn save(&self) {
        if std::mem::replace(&mut *self.unsaved.lock().unwrap(), 0) == 0 {
            return;
        }
        let json = self.with_data(|d| {
            Value::Object(d.iter().map(|(lib, entries)| (lib.clone(), Value::Object(entries.iter().map(|(id, e)| (id.clone(), e.to_json())).collect()))).collect())
        });
        if let Some(parent) = self.file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = std::fs::write(&self.file, json.to_string()) {
            log::warn!("could not save the duplicate ledger: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_counts_only_while_its_photo_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = ImmichLedger::new(dir.path().join("skipped.json"));
        let entry = LedgerEntry { library_id: "photos".into(), name: "a.jpg".into(), hash: "h1".into(), size: 5, merged: true };
        ledger.add("photos", "id1", entry.clone());
        ledger.add("photos", "id2", LedgerEntry { name: "b.jpg".into(), hash: "h2".into(), ..entry.clone() });
        ledger.save();
        let again = ImmichLedger::new(dir.path().join("skipped.json"));
        let valid = again.valid("photos", &mut |_| ["a.jpg\u{0}h1".to_string()].into());
        assert_eq!(valid.keys().collect::<Vec<_>>(), ["id1"], "b.jpg is gone from the library");
        assert_eq!(valid["id1"], entry);
        assert!(again.valid("lib:Archived", &mut |_| HashSet::new()).is_empty());
    }
}
