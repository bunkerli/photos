//! The imports a vault has run on this device, newest first, kept in `import_history.json`
//! (`import_history.dart`).

use std::path::{Path, PathBuf};

use chrono::{DateTime, SecondsFormat, TimeZone, Utc};
use serde_json::{Map, Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportEnd {
    Finished,
    Stopped,
    Failed,
}

impl ImportEnd {
    pub fn name(self) -> &'static str {
        match self {
            ImportEnd::Finished => "finished",
            ImportEnd::Stopped => "stopped",
            ImportEnd::Failed => "failed",
        }
    }

    fn named(name: &str) -> ImportEnd {
        match name {
            "stopped" => ImportEnd::Stopped,
            "failed" => ImportEnd::Failed,
            _ => ImportEnd::Finished,
        }
    }
}

/// One import that has ended, as listed on the Imports screen.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportRecord {
    pub id: String,
    pub source: String,
    /// What the import was ("Entire library from Immich@host"); none in older records.
    pub title: Option<String>,
    pub detail: String,
    pub started_at_ms: i64,
    pub ended_at_ms: i64,
    pub outcome: ImportEnd,
    pub imported: u64,
    pub already_there: u64,
    pub failed: u64,
    pub bytes: u64,
    pub error: Option<String>,
    /// The saved source-file listing for this import, stored separately from history.
    pub listing_id: Option<String>,
    /// What the import was set up to bring in (nothing secret), so it can be run again.
    pub job: Option<Value>,
}

fn iso(ms: i64) -> String {
    Utc.timestamp_millis_opt(ms).single().unwrap_or_default().to_rfc3339_opts(SecondsFormat::Millis, true)
}

impl ImportRecord {
    /// Records saved before a run with failed files counted as failed say finished.
    pub fn shown_outcome(&self) -> ImportEnd {
        if self.outcome == ImportEnd::Finished && self.failed > 0 { ImportEnd::Failed } else { self.outcome }
    }

    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("id".into(), json!(self.id));
        m.insert("source".into(), json!(self.source));
        if let Some(title) = &self.title {
            m.insert("title".into(), json!(title));
        }
        m.insert("detail".into(), json!(self.detail));
        m.insert("startedAt".into(), json!(iso(self.started_at_ms)));
        m.insert("endedAt".into(), json!(iso(self.ended_at_ms)));
        m.insert("outcome".into(), json!(self.outcome.name()));
        m.insert("imported".into(), json!(self.imported));
        m.insert("alreadyThere".into(), json!(self.already_there));
        m.insert("failed".into(), json!(self.failed));
        m.insert("bytes".into(), json!(self.bytes));
        if let Some(error) = &self.error {
            m.insert("error".into(), json!(error));
        }
        if let Some(id) = &self.listing_id {
            m.insert("listingId".into(), json!(id));
        }
        if let Some(job) = &self.job {
            m.insert("job".into(), job.clone());
        }
        Value::Object(m)
    }

    pub fn from_json(json: &Value) -> Option<ImportRecord> {
        let text = |k: &str| json[k].as_str().map(String::from);
        let time = |k: &str| DateTime::parse_from_rfc3339(json[k].as_str()?).ok().map(|t| t.timestamp_millis());
        let count = |k: &str| json[k].as_u64().unwrap_or(0);
        Some(ImportRecord {
            id: text("id")?,
            source: text("source")?,
            title: text("title"),
            detail: text("detail").unwrap_or_default(),
            started_at_ms: time("startedAt")?,
            ended_at_ms: time("endedAt")?,
            outcome: ImportEnd::named(json["outcome"].as_str()?),
            imported: count("imported"),
            already_there: count("alreadyThere"),
            failed: count("failed"),
            bytes: count("bytes"),
            error: text("error"),
            listing_id: text("listingId"),
            job: json.get("job").filter(|j| j.is_object()).cloned(),
        })
    }
}

pub struct ImportHistoryStore {
    path: PathBuf,
}

impl ImportHistoryStore {
    pub const KEEP: usize = 200;

    pub fn new(vault_dir: &Path) -> ImportHistoryStore {
        ImportHistoryStore { path: vault_dir.join("import_history.json") }
    }

    pub fn load(&self) -> Vec<ImportRecord> {
        let Ok(text) = std::fs::read_to_string(&self.path) else { return Vec::new() };
        match serde_json::from_str::<Value>(&text) {
            Ok(Value::Array(entries)) => entries.iter().filter_map(ImportRecord::from_json).collect(),
            Ok(_) => Vec::new(),
            Err(e) => {
                log::warn!("could not read the import history: {e}");
                Vec::new()
            }
        }
    }

    /// Saves `records`, the ones of one service, keeping the records of the other services that
    /// share this file (each service's controller only knows its own).
    pub fn save(&self, records: &[ImportRecord], source: Option<&str>) {
        let others: Vec<ImportRecord> = match source {
            Some(source) => self.load().into_iter().filter(|r| r.source != source).collect(),
            None => Vec::new(),
        };
        let mut merged: Vec<ImportRecord> = records.iter().cloned().chain(others).collect();
        merged.sort_by(|a, b| b.ended_at_ms.cmp(&a.ended_at_ms));
        merged.truncate(Self::KEEP);
        let text = Value::Array(merged.iter().map(ImportRecord::to_json).collect()).to_string();
        let temp = self.path.with_extension("json.tmp");
        let written = std::fs::write(&temp, text).and_then(|()| std::fs::rename(&temp, &self.path));
        if let Err(e) = written {
            log::warn!("could not save the import history: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: &str, source: &str, ended: i64) -> ImportRecord {
        ImportRecord {
            id: id.into(),
            source: source.into(),
            title: Some("Entire library".into()),
            detail: "From a to b".into(),
            started_at_ms: ended - 5000,
            ended_at_ms: ended,
            outcome: ImportEnd::Finished,
            imported: 4,
            already_there: 1,
            failed: 0,
            bytes: 99,
            error: None,
            listing_id: Some("batch".into()),
            job: Some(json!({"batchId": "batch", "workers": 3})),
        }
    }

    #[test]
    fn records_round_trip_and_keep_other_services() {
        let dir = tempfile::tempdir().unwrap();
        let store = ImportHistoryStore::new(dir.path());
        store.save(&[record("a", "Immich", 2000), record("b", "Immich", 1000)], Some("Immich"));
        store.save(&[record("c", "Dropped files", 3000)], Some("Dropped files"));
        let all = store.load();
        assert_eq!(all.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["c", "a", "b"], "newest first, both services kept");
        assert_eq!(all[1], record("a", "Immich", 2000));
        store.save(&[record("a", "Immich", 2000)], Some("Immich"));
        assert_eq!(store.load().len(), 2, "saving a service replaces only its own");
    }

    #[test]
    fn a_run_with_failed_files_shows_as_failed() {
        let mut r = record("a", "Immich", 10);
        assert_eq!(r.shown_outcome(), ImportEnd::Finished);
        r.failed = 2;
        assert_eq!(r.shown_outcome(), ImportEnd::Failed);
        r.outcome = ImportEnd::Stopped;
        assert_eq!(r.shown_outcome(), ImportEnd::Stopped);
    }

    #[test]
    fn the_flutter_file_format_is_read() {
        let json = json!({"id": "x", "source": "Immich", "detail": "", "startedAt": "2026-10-01T10:00:00.000000Z", "endedAt": "2026-10-01T10:05:00.000Z", "outcome": "failed", "imported": 3, "alreadyThere": 0, "failed": 1, "bytes": 5, "error": "boom"});
        let r = ImportRecord::from_json(&json).unwrap();
        assert_eq!((r.outcome, r.imported, r.error.as_deref(), r.ended_at_ms - r.started_at_ms), (ImportEnd::Failed, 3, Some("boom"), 300_000));
    }
}
