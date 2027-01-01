//! What an Immich import remembers (`immich_credentials.dart`): the address and email, the API key,
//! the job under way so it can carry on after a quit, and the login kept for a week to retry an
//! import that ended with failures. Secrets are one keychain item; everything else is a plain file,
//! whose absence means "nothing to resume" without any keychain access.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, Utc};
use serde_json::{Map, Value, json};

use super::importer::{DEFAULT_WORKERS, ImmichImportOptions};
use bunkerli_app::imports::secrets::Secrets;

/// What the import screen remembers between runs: the server address and email, and the API key.
/// The password and the locked-folder PIN are never stored by the screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedImmich {
    pub server_url: String,
    pub api_key: String,
    pub email: String,
}

fn read_json(path: &Path) -> Map<String, Value> {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

fn write_json(path: &Path, json: &Map<String, Value>) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(e) = std::fs::write(path, Value::Object(json.clone()).to_string()) {
        log::warn!("could not save {}: {e}", path.display());
    }
}

pub struct ImmichCredentials {
    dir: PathBuf,
    secrets: Secrets,
}

impl ImmichCredentials {
    pub fn new(dir: &Path, secrets: Secrets) -> ImmichCredentials {
        ImmichCredentials { dir: dir.into(), secrets }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// The address and email from a file, the API key from the keychain. Called only when the
    /// import screen is opened.
    pub fn load(&self) -> SavedImmich {
        let settings = read_json(&self.file("immich_settings.json"));
        let text = |k: &str| settings.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        SavedImmich { server_url: text("serverUrl"), email: text("email"), api_key: self.secrets.read().get("apiKey").and_then(Value::as_str).unwrap_or("").into() }
    }

    pub fn save(&self, value: &SavedImmich) {
        let mut settings = Map::new();
        settings.insert("serverUrl".into(), json!(value.server_url));
        settings.insert("email".into(), json!(value.email));
        write_json(&self.file("immich_settings.json"), &settings);
        self.secrets.update(|s| {
            s.insert("apiKey".into(), json!(value.api_key));
        });
    }
}

/// An import that is under way, kept so it can carry on after a crash or a quit: the app restarts
/// it on launch until it finishes, is stopped, or is dismissed. What is needed to sign in again
/// without asking is kept in the keychain (the API key, or the login token, never the password,
/// and the locked-folder PIN if that folder is being imported).
#[derive(Clone, Debug, PartialEq)]
pub struct ImmichJob {
    pub vault_id: String,
    pub server_url: String,
    pub api_key: Option<String>,
    pub token: Option<String>,
    pub pin: Option<String>,
    pub include_timeline: bool,
    pub include_archived: bool,
    pub include_locked: bool,
    pub import_albums: bool,
    /// The albums chosen, by Immich's id; none means all.
    pub album_ids: Option<Vec<String>>,
    /// The names of `album_ids`, for the import's title.
    pub album_names: Option<Vec<String>>,
    pub workers: usize,
    /// The run's resumable upload batch, so a run carried on after a restart is still one version.
    pub batch_id: String,
    pub record_id: Option<String>,
}

impl ImmichJob {
    pub fn new(vault_id: &str, server_url: &str) -> ImmichJob {
        ImmichJob {
            vault_id: vault_id.into(),
            server_url: server_url.into(),
            api_key: None,
            token: None,
            pin: None,
            include_timeline: true,
            include_archived: true,
            include_locked: false,
            import_albums: true,
            album_ids: None,
            album_names: None,
            workers: DEFAULT_WORKERS,
            batch_id: bunkerli_core::vault::random_id(),
            record_id: None,
        }
    }

    /// The same settings as a new run, with a batch of its own, signing in as given.
    pub fn rerun(&self, api_key: Option<String>, token: Option<String>, pin: Option<String>, record_id: &str) -> ImmichJob {
        ImmichJob { api_key, token, pin, batch_id: bunkerli_core::vault::random_id(), record_id: Some(record_id.into()), ..self.clone() }
    }

    pub fn host_of(server_url: &str) -> String {
        let rest = server_url.split_once("://").map_or(server_url, |(_, r)| r);
        let host = rest.split(['/', ':', '?', '#']).next().unwrap_or("");
        if host.is_empty() { server_url.into() } else { host.into() }
    }

    pub fn host(&self) -> String {
        Self::host_of(&self.server_url)
    }

    /// What the import brings in and from where, e.g. "Entire library from Immich@host".
    pub fn title(&self) -> String {
        let albums_all = self.import_albums && self.album_ids.is_none();
        let scope = if self.include_timeline && self.include_archived && albums_all {
            "Entire library".to_string()
        } else if self.include_locked && !self.include_timeline && !self.include_archived && !self.import_albums {
            "Hidden library".to_string()
        } else {
            let names = self.album_names.clone().unwrap_or_default();
            let mut parts: Vec<String> = Vec::new();
            if self.include_timeline {
                parts.push("Timeline".into());
            }
            if self.include_archived {
                parts.push("Archive".into());
            }
            if self.include_locked {
                parts.push("Hidden library".into());
            }
            if albums_all {
                parts.push("All albums".into());
            } else if self.import_albums && !names.is_empty() {
                parts.push(if names.len() == 1 { format!("Album {}", names[0]) } else { format!("Album {} (+{} more)", names[0], names.len() - 1) });
            } else if self.import_albums {
                parts.push("Albums".into());
            }
            parts.join(", ")
        };
        format!("{scope} from Immich@{}", self.host())
    }

    pub fn options(&self) -> ImmichImportOptions {
        ImmichImportOptions {
            include_timeline: self.include_timeline,
            include_archived: self.include_archived,
            include_locked: self.include_locked,
            import_albums: self.import_albums,
            album_ids: self.album_ids.as_ref().map(|ids| ids.iter().cloned().collect::<HashSet<_>>()),
            workers: self.workers,
            ..Default::default()
        }
    }

    /// The parts that are not secret.
    pub fn to_json(&self) -> Value {
        json!({
            "vaultId": self.vault_id, "serverUrl": self.server_url, "includeTimeline": self.include_timeline, "includeArchived": self.include_archived,
            "includeLocked": self.include_locked, "importAlbums": self.import_albums, "albumIds": self.album_ids, "albumNames": self.album_names,
            "workers": self.workers, "batchId": self.batch_id, "recordId": self.record_id,
        })
    }

    pub fn from_json(json: &Value, api_key: Option<String>, token: Option<String>, pin: Option<String>) -> Option<ImmichJob> {
        let strings = |k: &str| json[k].as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect::<Vec<_>>());
        Some(ImmichJob {
            vault_id: json["vaultId"].as_str()?.into(),
            server_url: json["serverUrl"].as_str()?.into(),
            api_key,
            token,
            pin,
            include_timeline: json["includeTimeline"] != Value::Bool(false),
            include_archived: json["includeArchived"] != Value::Bool(false),
            include_locked: json["includeLocked"] == Value::Bool(true),
            import_albums: json["importAlbums"] != Value::Bool(false),
            album_ids: strings("albumIds"),
            album_names: strings("albumNames"),
            workers: json["workers"].as_u64().map_or(DEFAULT_WORKERS, |w| w as usize),
            batch_id: json["batchId"].as_str().map(String::from).unwrap_or_else(bunkerli_core::vault::random_id),
            record_id: json["recordId"].as_str().map(String::from),
        })
    }
}

pub struct ImmichJobStore {
    dir: PathBuf,
    secrets: Secrets,
}

impl ImmichJobStore {
    pub fn new(dir: &Path, secrets: Secrets) -> ImmichJobStore {
        ImmichJobStore { dir: dir.into(), secrets }
    }

    fn file(&self) -> PathBuf {
        self.dir.join("immich_job.json")
    }

    /// The job to resume, if any. With no job file this does not touch the keychain.
    pub fn load(&self) -> Option<ImmichJob> {
        let json = read_json(&self.file());
        if json.is_empty() {
            return None;
        }
        let secrets = self.secrets.read();
        let secret = |k: &str| secrets.get(k).and_then(Value::as_str).map(String::from);
        ImmichJob::from_json(&Value::Object(json), secret("jobApiKey"), secret("jobToken"), secret("jobPin"))
    }

    pub fn save(&self, job: &ImmichJob) {
        write_json(&self.file(), job.to_json().as_object().unwrap());
        self.secrets.update(|s| {
            s.insert("jobApiKey".into(), json!(job.api_key));
            s.insert("jobToken".into(), json!(job.token));
            s.insert("jobPin".into(), json!(job.pin));
        });
    }

    /// Changes the saved job's worker count, so a resumed run uses it too. Only the plain file is
    /// rewritten: the keychain is not touched.
    pub fn save_workers(&self, workers: usize) {
        let mut json = read_json(&self.file());
        if json.is_empty() {
            return;
        }
        json.insert("workers".into(), json!(workers));
        write_json(&self.file(), &json);
    }

    /// Forgets the job. Skips the keychain entirely when there was none.
    pub fn clear(&self) {
        if !self.file().exists() {
            return;
        }
        let _ = std::fs::remove_file(self.file());
        self.secrets.update(|s| {
            for key in ["jobApiKey", "jobToken", "jobPin"] {
                s.remove(key);
            }
        });
    }
}

/// How to sign in again to retry an import that ended with failures, kept for a week after it
/// ended and dropped sooner if a retry finishes cleanly. The keychain has no expiry of its own, so
/// which imports have a login, and until when, is a plain file.
pub struct ImmichRetryStore {
    dir: PathBuf,
    secrets: Secrets,
}

pub const RETRY_LIFETIME: Duration = Duration::days(7);

impl ImmichRetryStore {
    pub fn new(dir: &Path, secrets: Secrets) -> ImmichRetryStore {
        ImmichRetryStore { dir: dir.into(), secrets }
    }

    fn file(&self) -> PathBuf {
        self.dir.join("immich_retry.json")
    }

    /// The records that can still be retried. Expired ones are dropped, with their logins.
    pub fn record_ids(&self) -> HashSet<String> {
        let json = read_json(&self.file());
        let now = Utc::now();
        let (mut live, mut expired) = (Map::new(), Vec::new());
        for (id, until) in json {
            match until.as_str().and_then(|t| DateTime::parse_from_rfc3339(t).ok()) {
                Some(until) if until > now => {
                    live.insert(id, until.to_rfc3339().into());
                }
                _ => expired.push(id),
            }
        }
        if !expired.is_empty() {
            write_json(&self.file(), &live);
            self.drop_logins(&expired);
        }
        live.keys().cloned().collect()
    }

    pub fn save(&self, record_id: &str, job: &ImmichJob) {
        let mut json = read_json(&self.file());
        json.insert(record_id.into(), json!((Utc::now() + RETRY_LIFETIME).to_rfc3339_opts(chrono::SecondsFormat::Millis, true)));
        write_json(&self.file(), &json);
        self.secrets.update(|s| {
            let mut retry = s.get("retry").and_then(Value::as_object).cloned().unwrap_or_default();
            retry.insert(record_id.into(), json!({"apiKey": job.api_key, "token": job.token, "pin": job.pin}));
            s.insert("retry".into(), Value::Object(retry));
        });
    }

    /// The login kept for `record_id` as (API key, token, PIN), or none when there is none or it
    /// has expired.
    pub fn load(&self, record_id: &str) -> Option<(Option<String>, Option<String>, Option<String>)> {
        if !self.record_ids().contains(record_id) {
            return None;
        }
        let secrets = self.secrets.read();
        let entry = secrets.get("retry")?.get(record_id)?;
        let text = |k: &str| entry.get(k).and_then(Value::as_str).map(String::from);
        Some((text("apiKey"), text("token"), text("pin")))
    }

    pub fn remove(&self, record_id: &str) {
        let mut json = read_json(&self.file());
        if json.remove(record_id).is_none() {
            return;
        }
        write_json(&self.file(), &json);
        self.drop_logins(&[record_id.to_string()]);
    }

    fn drop_logins(&self, ids: &[String]) {
        self.secrets.update(|s| {
            let Some(mut retry) = s.get("retry").and_then(Value::as_object).cloned() else { return };
            for id in ids {
                retry.remove(id);
            }
            if retry.is_empty() {
                s.remove("retry");
            } else {
                s.insert("retry".into(), Value::Object(retry));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bunkerli_app::imports::secrets::{MemorySecrets, SecretStore};
    use std::sync::Arc;

    fn secrets() -> (Secrets, Arc<MemorySecrets>) {
        let memory = Arc::new(MemorySecrets::default());
        (Secrets(memory.clone()), memory)
    }

    #[test]
    fn titles_say_what_is_brought_in_and_from_where() {
        let mut job = ImmichJob::new("v", "https://photos.example.com:2283/x");
        assert_eq!(job.title(), "Entire library from Immich@photos.example.com");
        job.include_timeline = false;
        job.include_archived = false;
        job.import_albums = false;
        job.include_locked = true;
        assert_eq!(job.title(), "Hidden library from Immich@photos.example.com");
        job.include_locked = false;
        job.import_albums = true;
        job.album_ids = Some(vec!["a".into(), "b".into()]);
        job.album_names = Some(vec!["Trip".into(), "Home".into()]);
        job.include_timeline = true;
        assert_eq!(job.title(), "Timeline, Album Trip (+1 more) from Immich@photos.example.com");
    }

    #[test]
    fn a_job_keeps_its_secrets_in_the_keychain_item_only() {
        let dir = tempfile::tempdir().unwrap();
        let (secrets, memory) = secrets();
        let store = ImmichJobStore::new(dir.path(), secrets);
        assert!(store.load().is_none() && memory.read().is_none(), "nothing saved, nothing read");
        let mut job = ImmichJob::new("vault", "https://h");
        job.api_key = Some("KEY".into());
        job.pin = Some("1234".into());
        job.album_ids = Some(vec!["x".into()]);
        store.save(&job);
        let file = std::fs::read_to_string(dir.path().join("immich_job.json")).unwrap();
        assert!(!file.contains("KEY") && !file.contains("1234"), "the file holds nothing secret: {file}");
        assert_eq!(store.load(), Some(job.clone()));
        store.save_workers(4);
        assert_eq!(store.load().unwrap().workers, 4);
        store.clear();
        assert!(store.load().is_none() && memory.read().is_none(), "forgetting the job empties the keychain item");
    }

    #[test]
    fn a_retry_login_lasts_a_week_and_goes_when_removed() {
        let dir = tempfile::tempdir().unwrap();
        let (secrets, _memory) = secrets();
        let store = ImmichRetryStore::new(dir.path(), secrets);
        let mut job = ImmichJob::new("v", "https://h");
        job.token = Some("TOKEN".into());
        store.save("rec", &job);
        assert_eq!(store.record_ids(), HashSet::from(["rec".to_string()]));
        assert_eq!(store.load("rec"), Some((None, Some("TOKEN".into()), None)));
        assert_eq!(store.load("other"), None);
        store.remove("rec");
        assert!(store.record_ids().is_empty() && store.load("rec").is_none());
        let mut expired = Map::new();
        expired.insert("old".into(), json!("2020-01-01T00:00:00.000Z"));
        write_json(&dir.path().join("immich_retry.json"), &expired);
        assert!(store.record_ids().is_empty(), "an expired login is dropped");
    }

    #[test]
    fn credentials_are_remembered_without_the_password() {
        let dir = tempfile::tempdir().unwrap();
        let (secrets, _memory) = secrets();
        let credentials = ImmichCredentials::new(dir.path(), secrets);
        credentials.save(&SavedImmich { server_url: "https://h".into(), api_key: "K".into(), email: "me@example.com".into() });
        assert_eq!(credentials.load(), SavedImmich { server_url: "https://h".into(), api_key: "K".into(), email: "me@example.com".into() });
        assert!(!std::fs::read_to_string(dir.path().join("immich_settings.json")).unwrap().contains('K'));
    }
}
