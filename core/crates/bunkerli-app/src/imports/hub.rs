//! The services the open vault can import from, each with its controller (`app.dart`'s import
//! controllers and `photosImportsScreen`'s list of sources). Each app adds its own sources (Photos:
//! `bunkerli_photos::imports::hub`).

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::{ImportController, ImportRecord};

/// One service on the Imports screen.
#[derive(Clone)]
pub struct ImportSourceEntry {
    pub label: String,
    /// Whether **+** offers it. Not for an import that only starts from elsewhere, such as a drop.
    pub startable: bool,
    pub controller: Arc<ImportController>,
}

#[derive(Default)]
pub struct ImportsHub {
    sources: Mutex<Vec<ImportSourceEntry>>,
    services: Mutex<HashMap<TypeId, Arc<dyn Any + Send + Sync>>>,
}

/// The services in the order the Imports screen offers them.
const ORDER: [&str; 5] = ["Nextcloud", "Immich", "Google Photos", "Apple Photos", "Dropped files"];

impl ImportsHub {
    pub fn new() -> Arc<ImportsHub> {
        Arc::new(ImportsHub::default())
    }

    /// Adds `service` and its entry, once per type of service; false if one is there already.
    pub fn enable<T: Any + Send + Sync>(&self, service: Arc<T>, entry: ImportSourceEntry) -> bool {
        {
            let mut services = self.services.lock().unwrap();
            if services.contains_key(&TypeId::of::<T>()) {
                return false;
            }
            services.insert(TypeId::of::<T>(), service);
        }
        let mut sources = self.sources.lock().unwrap();
        sources.push(entry);
        sources.sort_by_key(|s| ORDER.iter().position(|l| *l == s.label).unwrap_or(ORDER.len()));
        true
    }

    /// The service of type `T`, once it has been [enabled](Self::enable).
    pub fn service<T: Any + Send + Sync>(&self) -> Option<Arc<T>> {
        let service = self.services.lock().unwrap().get(&TypeId::of::<T>()).cloned()?;
        service.downcast::<T>().ok()
    }

    pub fn sources(&self) -> Vec<ImportSourceEntry> {
        self.sources.lock().unwrap().clone()
    }

    pub fn controller(&self, owner: &str) -> Option<Arc<ImportController>> {
        self.sources().into_iter().map(|s| s.controller).find(|c| c.owner() == owner)
    }

    /// Every record that has ended, newest first, with the controller of its service. A record a
    /// service is retrying is left out while it runs.
    pub fn past(&self) -> Vec<(ImportRecord, Arc<ImportController>)> {
        let mut out: Vec<(ImportRecord, Arc<ImportController>)> = Vec::new();
        for source in &self.sources() {
            let retrying = source.controller.retrying_record_id();
            for record in source.controller.records() {
                if !(source.controller.is_running() && Some(&record.id) == retrying.as_ref()) {
                    out.push((record, source.controller.clone()));
                }
            }
        }
        out.sort_by(|a, b| b.0.ended_at_ms.cmp(&a.0.ended_at_ms));
        out
    }
}
