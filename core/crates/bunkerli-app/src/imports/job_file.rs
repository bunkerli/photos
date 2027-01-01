//! The settings of an import under way, kept in one small file so that the same import is carried
//! on after a restart (`job_file.dart`). Nothing secret.

use std::path::PathBuf;

use serde_json::{Map, Value};

pub struct JobFile(pub PathBuf);

impl JobFile {
    pub fn save(&self, job: &Map<String, Value>) {
        if let Some(parent) = self.0.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let temp = self.0.with_extension("json.tmp");
        if let Err(e) = std::fs::write(&temp, Value::Object(job.clone()).to_string()).and_then(|()| std::fs::rename(&temp, &self.0)) {
            log::warn!("could not save {}: {e}", self.0.display());
        }
    }

    pub fn load(&self) -> Option<Map<String, Value>> {
        let text = std::fs::read_to_string(&self.0).ok()?;
        match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(job)) => Some(job),
            Ok(_) => None,
            Err(e) => {
                log::warn!("could not read {}: {e}", self.0.display());
                None
            }
        }
    }

    pub fn clear(&self) {
        let _ = std::fs::remove_file(&self.0);
    }

    pub fn update(&self, changes: Map<String, Value>) {
        if let Some(mut job) = self.load() {
            job.extend(changes);
            self.save(&job);
        }
    }
}
