//! What each job remembers between passes and launches (`job_store.dart`): `jobs.json` in the
//! vault's local data, never synced.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

/// What a job remembers about one of its work units: the hash it last finished against, how much
/// was left over, when it last ran and how that ended.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobRecord {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done_at: Option<String>,
    #[serde(default)]
    pub backlog: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    /// The last pass could not finish because the account's storage is full.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub storage_full: bool,
    /// The local head when the person dismissed the storage notice; it shows again once the head
    /// moves on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dismissed_at: Option<String>,
}

impl JobRecord {
    pub fn done_at(hash: &str) -> JobRecord {
        JobRecord { done_at: Some(hash.into()), ..Default::default() }
    }
}

type Records = HashMap<String, HashMap<String, JobRecord>>;

/// [JobRecord]s by job and work unit. A job-wide record uses the empty unit.
pub struct JobStore {
    records: Mutex<Records>,
    file: Option<PathBuf>,
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

impl JobStore {
    pub fn in_memory() -> JobStore {
        JobStore { records: Mutex::new(HashMap::new()), file: None }
    }

    /// What `file` holds; a damaged or missing file means nothing recorded.
    pub fn load(file: PathBuf) -> JobStore {
        let records = match std::fs::read(&file) {
            Ok(bytes) => match serde_json::from_slice::<serde_json::Value>(&bytes) {
                Ok(serde_json::Value::Object(jobs)) => jobs
                    .into_iter()
                    .filter_map(|(job, units)| {
                        let serde_json::Value::Object(units) = units else { return None };
                        Some((job, units.into_iter().filter_map(|(unit, json)| serde_json::from_value(json).ok().map(|r| (unit, r))).collect()))
                    })
                    .collect(),
                _ => {
                    log::warn!("jobs.json unreadable");
                    HashMap::new()
                }
            },
            Err(_) => HashMap::new(),
        };
        JobStore { records: Mutex::new(records), file: Some(file) }
    }

    pub fn of(&self, job: &str, unit: &str) -> JobRecord {
        self.records.lock().unwrap().get(job).and_then(|u| u.get(unit)).cloned().unwrap_or_default()
    }

    pub fn put(&self, job: &str, unit: &str, record: JobRecord) {
        let mut records = self.records.lock().unwrap();
        records.entry(job.into()).or_default().insert(unit.into(), record);
        self.write(&records);
    }

    /// Records that `unit` of `job` is up to date with `done_at`, leaving `backlog` items over.
    pub fn finished(&self, job: &str, unit: &str, done_at: Option<String>, backlog: i64) {
        self.put(job, unit, JobRecord { done_at, backlog, last_run: Some(now()), ..Default::default() });
    }

    pub fn failed(&self, job: &str, unit: &str, error: &str) {
        let was = self.of(job, unit);
        let storage_full = crate::jobs::is_storage_full(error);
        let dismissed_at = if storage_full { was.dismissed_at } else { None };
        self.put(job, unit, JobRecord { done_at: was.done_at, backlog: was.backlog, last_run: Some(now()), last_error: Some(error.into()), storage_full, dismissed_at });
    }

    /// Whether `job` could not finish for storage and the notice was not dismissed at `head`.
    pub fn storage_notice(&self, job: &str, head: Option<&str>) -> bool {
        let records = self.records.lock().unwrap();
        records.get(job).is_some_and(|units| units.values().any(|r| r.storage_full && r.dismissed_at.as_deref() != head))
    }

    /// Hides `job`'s storage notice until the local head moves on from `head`.
    pub fn dismiss_storage_notice(&self, job: &str, head: Option<&str>) {
        let mut records = self.records.lock().unwrap();
        let Some(units) = records.get_mut(job) else { return };
        let mut changed = false;
        for record in units.values_mut().filter(|r| r.storage_full) {
            record.dismissed_at = head.map(str::to_string);
            changed = true;
        }
        if changed {
            self.write(&records);
        }
    }

    /// Forgets every storage mark (the account has room again); true when there were any.
    pub fn clear_storage_full(&self) -> bool {
        let mut records = self.records.lock().unwrap();
        let mut changed = false;
        for record in records.values_mut().flat_map(|units| units.values_mut()).filter(|r| r.storage_full) {
            record.storage_full = false;
            record.dismissed_at = None;
            record.last_error = None;
            changed = true;
        }
        if changed {
            self.write(&records);
        }
        changed
    }

    /// Forgets a job's records, or one unit's (a library was removed, an algorithm changed).
    pub fn forget(&self, job: &str, unit: Option<&str>) {
        let mut records = self.records.lock().unwrap();
        match unit {
            None => {
                records.remove(job);
            }
            Some(unit) => {
                if let Some(units) = records.get_mut(job) {
                    units.remove(unit);
                }
            }
        }
        self.write(&records);
    }

    fn write(&self, records: &Records) {
        let Some(file) = &self.file else { return };
        let Ok(text) = serde_json::to_vec(records) else { return };
        let part = file.with_extension("json.part");
        let written = std::fs::write(&part, text).and_then(|()| std::fs::rename(&part, file));
        if let Err(e) = written {
            log::warn!("could not write jobs.json: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_storage_notice_shows_until_dismissed_at_this_head_and_goes_when_cleared() {
        let store = JobStore::in_memory();
        store.failed("faces", "main", "server error 507: {\"code\":\"storage_limit_exceeded\"}");
        store.failed("deleted", "", "network error: down");
        assert!(store.storage_notice("faces", Some("h1")));
        assert!(!store.storage_notice("deleted", Some("h1")));
        store.dismiss_storage_notice("faces", Some("h1"));
        assert!(!store.storage_notice("faces", Some("h1")));
        assert!(store.storage_notice("faces", Some("h2")), "the head moved on");
        store.failed("faces", "main", crate::jobs::STORAGE_FULL);
        assert!(!store.storage_notice("faces", Some("h1")), "failing again keeps the dismissal");
        assert!(store.clear_storage_full());
        assert!(!store.storage_notice("faces", Some("h2")));
        assert!(!store.clear_storage_full());
        store.failed("faces", "main", crate::jobs::STORAGE_FULL);
        store.finished("faces", "main", Some("h3".into()), 0);
        assert!(!store.storage_notice("faces", Some("h3")), "a finished pass ends it");
    }
}
