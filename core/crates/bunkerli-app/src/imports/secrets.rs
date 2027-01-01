//! Where secrets live: one item the platform keeps in its keychain, holding a JSON object. Every
//! keychain read is an access check that can put up a password prompt, so all of an importer's
//! secrets are one item, and nothing reads it unless it has to.

use std::sync::Arc;

use serde_json::{Map, Value};

/// The platform's keychain item for the importers. Implemented by the app.
pub trait SecretStore: Send + Sync {
    fn read(&self) -> Option<String>;
    /// Writes the item; none deletes it.
    fn write(&self, value: Option<String>);
}

#[derive(Clone)]
pub struct Secrets(pub Arc<dyn SecretStore>);

impl Secrets {
    pub fn read(&self) -> Map<String, Value> {
        self.0.read().and_then(|text| serde_json::from_str::<Value>(&text).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default()
    }

    pub fn write(&self, secrets: Map<String, Value>) {
        let kept: Map<String, Value> = secrets.into_iter().filter(|(_, v)| !v.is_null() && v.as_str() != Some("")).collect();
        self.0.write(if kept.is_empty() { None } else { Some(Value::Object(kept).to_string()) });
    }

    /// Reads the item, lets `change` edit it, and writes it back.
    pub fn update(&self, change: impl FnOnce(&mut Map<String, Value>)) {
        let mut secrets = self.read();
        change(&mut secrets);
        self.write(secrets);
    }
}

/// An in-memory item, for tests.
#[derive(Default)]
pub struct MemorySecrets(pub std::sync::Mutex<Option<String>>);

impl SecretStore for MemorySecrets {
    fn read(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }

    fn write(&self, value: Option<String>) {
        *self.0.lock().unwrap() = value;
    }
}
