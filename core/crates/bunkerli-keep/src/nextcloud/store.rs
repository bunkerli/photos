//! What a Nextcloud import remembers (`nextcloud_store.dart`): the connection, the job under way,
//! and the ledger of files imported before.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value, json};

use super::client::{NextcloudClient, NextcloudLogin};
use bunkerli_app::imports::job_file::JobFile;
use bunkerli_app::imports::secrets::Secrets;

pub const DEFAULT_WORKERS: usize = 3;
pub const MAX_WORKERS: usize = 8;

const SECRET_KEY: &str = "appPassword";

/// The Nextcloud connection this device remembers: the server, names and the app password
/// Nextcloud issued. The app password is the only secret and is in the keychain item; the rest is
/// a plain file, so showing the import screen touches the keychain only when connected.
pub struct NextcloudConnection {
    file: PathBuf,
    secrets: Secrets,
}

impl NextcloudConnection {
    pub fn new(root: &Path, secrets: Secrets) -> NextcloudConnection {
        NextcloudConnection { file: root.join("nextcloud.json"), secrets }
    }

    /// Whether a connection is remembered, without reading the keychain.
    pub fn exists(&self) -> bool {
        self.file.exists()
    }

    /// The remembered connection, or none when there is none (or its app password is missing).
    pub fn load(&self) -> Option<Arc<NextcloudClient>> {
        let json: Value = serde_json::from_str(&std::fs::read_to_string(&self.file).ok()?).ok()?;
        let password = self.secrets.read().get(SECRET_KEY).and_then(Value::as_str).map(String::from)?;
        Some(NextcloudClient::new(json["server"].as_str()?, json["loginName"].as_str()?, &password, json["userId"].as_str()?))
    }

    pub fn save(&self, login: &NextcloudLogin, user_id: &str) {
        self.secrets.update(|s| {
            s.insert(SECRET_KEY.into(), json!(login.app_password));
        });
        let mut job = Map::new();
        job.insert("server".into(), json!(login.server));
        job.insert("loginName".into(), json!(login.login_name));
        job.insert("userId".into(), json!(user_id));
        JobFile(self.file.clone()).save(&job);
    }

    pub fn clear(&self) {
        self.secrets.update(|s| {
            s.remove(SECRET_KEY);
        });
        let _ = std::fs::remove_file(&self.file);
    }
}

/// An import that is under way, kept so it carries on after a crash or a quit: the app restarts it
/// when the vault opens until it finishes, is stopped, or is dismissed. Nothing here is secret.
#[derive(Clone, Debug, PartialEq)]
pub struct NextcloudJob {
    pub vault_id: String,
    pub source: Vec<String>,
    /// Folders under `source`, as paths, left out with everything inside them.
    pub excluded: Vec<Vec<String>>,
    pub workers: usize,
    /// The run's resumable upload batch, so a run carried on after a restart is still one version.
    pub batch_id: String,
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default()
}

impl NextcloudJob {
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("vaultId".into(), json!(self.vault_id));
        m.insert("source".into(), json!(self.source));
        if !self.excluded.is_empty() {
            m.insert("excluded".into(), json!(self.excluded));
        }
        m.insert("workers".into(), json!(self.workers));
        m.insert("batchId".into(), json!(self.batch_id));
        Value::Object(m)
    }

    pub fn from_json(json: &Value) -> Option<NextcloudJob> {
        Some(NextcloudJob {
            vault_id: json["vaultId"].as_str()?.into(),
            source: json.get("source").filter(|s| s.is_array()).map(strings)?,
            excluded: json["excluded"].as_array().map(|a| a.iter().filter(|p| p.is_array()).map(strings).collect()).unwrap_or_default(),
            workers: json["workers"].as_u64().map_or(DEFAULT_WORKERS, |w| w as usize),
            batch_id: json["batchId"].as_str()?.into(),
        })
    }
}

pub struct NextcloudJobStore(JobFile);

impl NextcloudJobStore {
    pub fn new(root: &Path) -> NextcloudJobStore {
        NextcloudJobStore(JobFile(root.join("nextcloud_job.json")))
    }

    pub fn load(&self) -> Option<NextcloudJob> {
        NextcloudJob::from_json(&Value::Object(self.0.load()?))
    }

    pub fn save(&self, job: &NextcloudJob) {
        self.0.save(job.to_json().as_object().unwrap());
    }

    pub fn save_workers(&self, workers: usize) {
        self.0.update(Map::from_iter([("workers".to_string(), json!(workers))]));
    }

    /// Forgets the job; with `vault_id`, only that vault's.
    pub fn clear(&self, vault_id: Option<&str>) {
        if let Some(id) = vault_id {
            if self.load().is_some_and(|j| j.vault_id != id) {
                return;
            }
        }
        self.0.clear();
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NextcloudLedgerEntry {
    /// The version imported.
    pub etag: String,
    /// The version the scan listed, when a newer one was fetched: a run carried on from that scan
    /// still counts the file as imported.
    pub listed_etag: Option<String>,
    pub path: Vec<String>,
    /// The upload batch (the job) that imported it, so a resumed run counts it as done by the job
    /// rather than as already there.
    pub batch: Option<String>,
}

impl NextcloudLedgerEntry {
    pub fn is_version(&self, etag: &str) -> bool {
        etag == self.etag || Some(etag) == self.listed_etag.as_deref()
    }

    fn to_json(&self) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("etag".into(), json!(self.etag));
        if let Some(listed) = &self.listed_etag {
            m.insert("listed".into(), json!(listed));
        }
        m.insert("path".into(), json!(self.path));
        if let Some(batch) = &self.batch {
            m.insert("batch".into(), json!(batch));
        }
        m
    }

    fn from_json(json: &Value) -> Option<NextcloudLedgerEntry> {
        Some(NextcloudLedgerEntry { etag: json["etag"].as_str()?.into(), listed_etag: json["listed"].as_str().map(String::from), path: json.get("path").filter(|p| p.is_array()).map(strings)?, batch: json["batch"].as_str().map(String::from) })
    }
}

/// Which Nextcloud files a vault already has from earlier imports: Nextcloud's file id to the etag
/// imported and where it went. A file whose etag is unchanged and that is still at that place is
/// not fetched again, so an import that stopped carries on where it left off.
///
/// Each file is noted in a journal beside the ledger the moment it is queued (only the local
/// record: the vault's commit still waits for the end of the import), so a run cut short by a quit
/// does not fetch it again; the journal is folded into the ledger every 500 files and at the end.
pub struct NextcloudLedger {
    file: PathBuf,
    inner: Mutex<(HashMap<String, NextcloudLedgerEntry>, usize)>,
}

pub const LEDGER_FOLD_EVERY: usize = 500;

impl NextcloudLedger {
    pub fn path_in(vault_dir: &Path) -> PathBuf {
        vault_dir.join("nextcloud_ledger.json")
    }

    fn journal(&self) -> PathBuf {
        let mut name = self.file.as_os_str().to_owned();
        name.push(".journal");
        name.into()
    }

    pub fn open(vault_dir: &Path) -> NextcloudLedger {
        let file = Self::path_in(vault_dir);
        let mut entries = HashMap::new();
        match std::fs::read_to_string(&file).ok().map(|t| serde_json::from_str::<Value>(&t)) {
            Some(Ok(Value::Object(json))) => {
                for (id, value) in json {
                    if let Some(entry) = NextcloudLedgerEntry::from_json(&value) {
                        entries.insert(id, entry);
                    }
                }
            }
            Some(Err(e)) => log::warn!("could not read the Nextcloud ledger: {e}"),
            _ => {}
        }
        let ledger = NextcloudLedger { file, inner: Mutex::new((entries, 0)) };
        if let Ok(text) = std::fs::read_to_string(ledger.journal()) {
            let mut inner = ledger.inner.lock().unwrap();
            // A line cut short by the app stopping mid-write is skipped.
            for line in text.lines() {
                let Ok(json) = serde_json::from_str::<Value>(line) else { continue };
                let Some(id) = json["id"].as_str() else { continue };
                if let Some(entry) = NextcloudLedgerEntry::from_json(&json) {
                    inner.0.insert(id.into(), entry);
                }
                inner.1 += 1;
            }
        }
        ledger
    }

    pub fn get(&self, file_id: &str) -> Option<NextcloudLedgerEntry> {
        self.inner.lock().unwrap().0.get(file_id).cloned()
    }

    /// Notes an imported file, written to the journal before this returns.
    pub fn record(&self, file_id: &str, entry: NextcloudLedgerEntry) {
        let mut line = entry.to_json();
        line.insert("id".into(), json!(file_id));
        let due = {
            let mut inner = self.inner.lock().unwrap();
            inner.0.insert(file_id.into(), entry);
            inner.1 += 1;
            let appended = std::fs::create_dir_all(self.file.parent().unwrap_or(Path::new("."))).and_then(|()| {
                let mut journal = std::fs::OpenOptions::new().create(true).append(true).open(self.journal())?;
                journal.write_all(format!("{}\n", Value::Object(line)).as_bytes())?;
                journal.sync_data()
            });
            if let Err(e) = appended {
                log::warn!("could not note {file_id} in the Nextcloud journal: {e}");
            }
            inner.1 >= LEDGER_FOLD_EVERY
        };
        if due {
            self.save();
        }
    }

    /// Writes the whole ledger and empties the journal.
    pub fn save(&self) {
        let mut inner = self.inner.lock().unwrap();
        if inner.1 == 0 {
            return;
        }
        let json = Value::Object(inner.0.iter().map(|(id, e)| (id.clone(), Value::Object(e.to_json()))).collect());
        let temp = self.file.with_extension("json.tmp");
        let written = std::fs::create_dir_all(self.file.parent().unwrap_or(Path::new("."))).and_then(|()| std::fs::write(&temp, json.to_string())).and_then(|()| std::fs::rename(&temp, &self.file));
        match written {
            Ok(()) => {
                inner.1 = 0;
                let _ = std::fs::remove_file(self.journal());
            }
            Err(e) => log::warn!("could not save the Nextcloud ledger: {e}"),
        }
    }
}

/// The folders ticked and left out in the folder browser (`nextcloud_import_screen.dart`): a set
/// of left-out paths, each keyed `a/b/c`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FolderChoice {
    excluded: std::collections::BTreeSet<String>,
}

fn key(path: &[String]) -> String {
    path.join("/")
}

impl FolderChoice {
    /// The exclusions that apply to importing `folder`: those inside it.
    pub fn left_out(&self, folder: &[String]) -> Vec<Vec<String>> {
        let prefix = if folder.is_empty() { String::new() } else { format!("{}/", key(folder)) };
        self.excluded.iter().filter(|k| k.starts_with(&prefix)).map(|k| k.split('/').map(String::from).collect()).collect()
    }

    /// Whether `path` is imported whole (true), left out (false) or only partly imported (none).
    pub fn included_state(&self, path: &[String]) -> Option<bool> {
        let k = key(path);
        if self.excluded.contains(&k) {
            return Some(false);
        }
        let inside = format!("{k}/");
        if self.excluded.iter().any(|e| e.starts_with(&inside)) { None } else { Some(true) }
    }

    pub fn include(&mut self, path: &[String]) {
        let k = key(path);
        let inside = format!("{k}/");
        self.excluded.retain(|e| *e != k && !e.starts_with(&inside));
    }

    /// Ticks a folder imported whole off; anything else is included whole.
    pub fn toggle(&mut self, path: &[String]) {
        let whole = self.included_state(path) == Some(true);
        self.include(path);
        if whole {
            self.excluded.insert(key(path));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bunkerli_app::imports::secrets::{MemorySecrets, SecretStore};

    fn p(s: &str) -> Vec<String> {
        s.split('/').map(String::from).collect()
    }

    #[test]
    fn the_connection_keeps_only_the_app_password_secret() {
        let dir = tempfile::tempdir().unwrap();
        let memory = Arc::new(MemorySecrets::default());
        let connection = NextcloudConnection::new(dir.path(), Secrets(memory.clone()));
        assert!(connection.load().is_none() && memory.read().is_none());
        connection.save(&NextcloudLogin { server: "https://h".into(), login_name: "me@example.com".into(), app_password: "APP".into() }, "me");
        let file = std::fs::read_to_string(dir.path().join("nextcloud.json")).unwrap();
        assert!(!file.contains("APP"), "{file}");
        let client = connection.load().unwrap();
        assert_eq!((client.server.as_str(), client.login_name.as_str(), client.user_id.as_str(), client.app_password()), ("https://h", "me@example.com", "me", "APP"));
        connection.clear();
        assert!(connection.load().is_none() && memory.read().is_none() && !connection.exists());
    }

    #[test]
    fn a_job_round_trips_and_is_cleared_only_for_its_vault() {
        let dir = tempfile::tempdir().unwrap();
        let store = NextcloudJobStore::new(dir.path());
        let job = NextcloudJob { vault_id: "v".into(), source: p("Photos"), excluded: vec![p("Photos/Old")], workers: 3, batch_id: "b".into() };
        store.save(&job);
        assert_eq!(store.load(), Some(job.clone()));
        store.save_workers(6);
        assert_eq!(store.load().unwrap().workers, 6);
        store.clear(Some("other"));
        assert!(store.load().is_some());
        store.clear(Some("v"));
        assert!(store.load().is_none());
    }

    #[test]
    fn the_journal_survives_a_quit_and_is_folded_in() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = NextcloudLedger::open(dir.path());
        ledger.record("1", NextcloudLedgerEntry { etag: "e1".into(), listed_etag: None, path: p("Files/Nextcloud/a.txt"), batch: None });
        ledger.record("2", NextcloudLedgerEntry { etag: "e3".into(), listed_etag: Some("e2".into()), path: p("Files/Nextcloud/b.txt"), batch: Some("j".into()) });
        std::fs::OpenOptions::new().append(true).open(ledger.journal()).unwrap().write_all(b"{\"id\":\"3\",\"et").unwrap();
        drop(ledger);
        let again = NextcloudLedger::open(dir.path());
        assert!(again.get("2").unwrap().is_version("e2") && again.get("2").unwrap().is_version("e3"));
        assert!(again.get("3").is_none());
        again.save();
        assert!(!again.journal().exists());
        assert_eq!(NextcloudLedger::open(dir.path()).get("1").unwrap().etag, "e1");
    }

    #[test]
    fn folders_are_ticked_and_left_out_like_the_browser_does() {
        let mut choice = FolderChoice::default();
        choice.toggle(&p("A/B"));
        assert_eq!(choice.included_state(&p("A/B")), Some(false));
        assert_eq!(choice.included_state(&p("A")), None, "partly imported");
        assert_eq!(choice.left_out(&p("A")), vec![p("A/B")]);
        assert!(choice.left_out(&p("C")).is_empty());
        choice.toggle(&p("A"));
        assert_eq!(choice.included_state(&p("A")), Some(true), "a dash includes everything again");
        choice.toggle(&p("A/B/C"));
        choice.include(&p("A"));
        assert_eq!(choice.left_out(&[]), Vec::<Vec<String>>::new());
    }
}
