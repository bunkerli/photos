use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::time::Instant;

use bunkerli_client::ApiError;
use bunkerli_core::error::Error;
use bunkerli_core::mirror::run::{Outcome, Params};
use bunkerli_core::mirror::target::MirrorTarget;
use bunkerli_core::mirror::S3Config;
use serde_json::{json, Value};

use super::destination::{MirrorBehind, MirrorDestination, MirrorLast, MirrorState};
use super::{MirrorScope, INDEX_NAMES};
use crate::jobs::gate::{NetworkPolicy, PowerPolicy};
use crate::jobs::{BoxFuture, CancelToken, Listeners, Listening};
use crate::session::VaultSession;
use crate::settings::{LocalDeviceSettings, SettingsFile};

const BACKOFF_BASE_MS: u64 = 60_000;
const BACKOFF_MAX_MS: u64 = 86_400_000;
const NOTIFY_EVERY_MS: u128 = 400;
const BANK_EVERY_MS: i64 = 15_000;

pub type OpenTarget = Arc<dyn Fn(&S3Config) -> Result<Arc<dyn MirrorTarget>, Error> + Send + Sync>;

/// What a mirror needs of the app around it.
pub struct MirrorEnv {
    pub session: Arc<VaultSession>,
    pub settings: Arc<SettingsFile<LocalDeviceSettings>>,
    pub power: Arc<PowerPolicy>,
    pub network: Arc<NetworkPolicy>,
    /// Where this device keeps what it knows of each mirror (`mirror-<slot>.json`, pack caches).
    pub directory: PathBuf,
    /// This install's id as the lease's holder.
    pub holder: String,
    pub scope: MirrorScope,
    /// The vault's confirmed head root, none before the first sync.
    pub confirmed_root: Arc<dyn Fn() -> Option<String> + Send + Sync>,
    /// Asks the scheduler for a run: forced (the user asked) or not (something that may have
    /// unblocked it changed).
    pub request_run: Arc<dyn Fn(bool) + Send + Sync>,
    /// Opens the store a destination names (an S3 bucket; a stand-in in tests).
    pub open_target: OpenTarget,
    /// Fetches every mirror's settings again (a save found another device had changed them).
    pub reload_all: Arc<dyn Fn() -> BoxFuture<'static, ()> + Send + Sync>,
}

#[derive(Debug)]
pub enum MirrorError {
    /// Another device saved different settings first; this device now has theirs.
    Conflict,
    Failed(String),
}

impl std::fmt::Display for MirrorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MirrorError::Conflict => write!(f, "The mirror settings changed on another device"),
            MirrorError::Failed(m) => write!(f, "{m}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Diff {
    from: String,
    to: String,
    files: u64,
    bytes: u64,
    items: Option<u64>,
}

#[derive(Default)]
struct Inner {
    destination: Option<MirrorDestination>,
    state: MirrorState,
    note: Option<String>,
    last: Option<MirrorLast>,
    sent_bytes: Option<u64>,
    indexing: Option<(u64, u64)>,
    behind: Option<MirrorBehind>,
    checking_behind: bool,
    behind_note: Option<String>,
    version: u64,
    running: bool,
    paused: bool,
    retry_at: Option<i64>,
    stop_reason: String,
    carried: i64,
    carried_from: Option<String>,
    disposed: bool,
    started: bool,
    cancel: Option<Arc<CancelToken>>,
    mirrored_head: Option<u64>,
    mirrored_root: Option<String>,
    mirrored_at: Option<i64>,
    mirrored_commit_at: Option<i64>,
    diff: Option<Diff>,
    failures: u32,
    last_notified: Option<Instant>,
    last_banked: i64,
}

/// Everything a screen shows of one mirror.
#[derive(Clone, Debug)]
pub struct MirrorView {
    pub slot: String,
    pub destination: Option<MirrorDestination>,
    pub state: MirrorState,
    pub note: Option<String>,
    pub last: Option<MirrorLast>,
    pub sent_bytes: Option<u64>,
    pub behind: Option<MirrorBehind>,
    pub checking_behind: bool,
    pub behind_note: Option<String>,
    pub running: bool,
    pub paused: bool,
    pub preparing_to_upload: bool,
    /// Pack indexes read of those a run has to read before it uploads, and that total.
    pub indexing: Option<(u64, u64)>,
    /// Bytes sent towards what the mirror lacks, and that total, when it can be told.
    pub progress: Option<(u64, u64)>,
    pub mirrored_commit_at: Option<i64>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn is_network(e: &Error) -> bool {
    matches!(e, Error::Network(_))
}

fn describe(e: &Error) -> String {
    let text = e.to_string();
    if let Error::Http { .. } = e {
        if text.contains("403") || text.contains("SignatureDoesNotMatch") {
            return "The store refused the keys".into();
        }
        if text.contains("404") || text.contains("NoSuchBucket") {
            return "The store has no such bucket".into();
        }
    }
    if text.chars().count() > 140 { format!("{}…", text.chars().take(140).collect::<String>()) } else { text }
}

/// Keeps one second copy of the vault's ciphertext in a store the user owns up to date. An account
/// can have several; [super::MirrorHub] holds them.
///
/// The settings (endpoint, credentials) are one sealed document on the server, so every device
/// that can open the vault mirrors without being set up again. Each device catches the mirror up
/// on its own when the system says it may; automatic runs happen only when power allows (with
/// "Conserve energy on battery" on: not on battery, not in Low Power Mode), the network is not a hotspot or, with "Upload only on Wi-Fi",
/// cellular, and this device has not paused this mirror. "Mirror now" ignores the power condition.
pub struct MirrorService {
    pub slot: String,
    env: Arc<MirrorEnv>,
    state_file: PathBuf,
    inner: Mutex<Inner>,
    listeners: Arc<Listeners>,
    idle: tokio::sync::Notify,
    behind_idle: tokio::sync::Notify,
    watching: Mutex<Vec<Listening>>,
    me: Weak<MirrorService>,
}

impl MirrorService {
    pub fn new(slot: &str, env: Arc<MirrorEnv>) -> Arc<MirrorService> {
        let state_file = match env.scope.name.as_str() {
            crate::layout::PHOTOS_FOLDER => env.directory.join(format!("mirror-{slot}.json")),
            scope => env.directory.join(format!("mirror-{slot}.{scope}.json")),
        };
        Arc::new_cyclic(|me| MirrorService {
            slot: slot.into(),
            env,
            state_file,
            inner: Mutex::new(Inner { stop_reason: "stopped".into(), ..Default::default() }),
            listeners: Listeners::new(),
            idle: tokio::sync::Notify::new(),
            behind_idle: tokio::sync::Notify::new(),
            watching: Mutex::new(Vec::new()),
            me: me.clone(),
        })
    }

    pub fn listen(&self, f: crate::jobs::Callback) -> Listening {
        self.listeners.add(f)
    }

    pub fn destination(&self) -> Option<MirrorDestination> {
        self.inner.lock().unwrap().destination.clone()
    }

    pub fn is_set_up(&self) -> bool {
        self.inner.lock().unwrap().destination.is_some()
    }

    pub fn is_running(&self) -> bool {
        self.inner.lock().unwrap().running
    }

    pub fn is_paused(&self) -> bool {
        self.inner.lock().unwrap().paused
    }

    /// Not before this (milliseconds since the epoch), after a failure or while another device
    /// holds the lease.
    pub fn retry_at(&self) -> Option<i64> {
        self.inner.lock().unwrap().retry_at
    }

    /// Whether this device is keeping this mirror up to date now and then.
    pub fn takes_part(&self) -> bool {
        let i = self.inner.lock().unwrap();
        i.destination.is_some() && self.env.settings.value().mirror_from_device && !i.paused
    }

    fn progress_of(i: &Inner) -> Option<(u64, u64)> {
        let total = i.behind.as_ref()?.bytes;
        if !i.running || total == 0 || i.behind.as_ref().is_some_and(|b| b.current) {
            return None;
        }
        let sent = i.sent_bytes.unwrap_or(0) as i64;
        let done = ((i.carried + sent).max(0) as u64).min(total.saturating_sub(1).max(total * 99 / 100));
        Some((done, total))
    }

    /// How much of what the mirror lacks a running run has sent, as (bytes, total).
    pub fn progress_bytes(&self) -> Option<(u64, u64)> {
        Self::progress_of(&self.inner.lock().unwrap())
    }

    /// How many of the pack indexes a running run reads before it uploads are read, and of how many.
    pub fn indexing(&self) -> Option<(u64, u64)> {
        let i = self.inner.lock().unwrap();
        i.indexing.filter(|_| i.running)
    }

    pub fn view(&self) -> MirrorView {
        let i = self.inner.lock().unwrap();
        MirrorView {
            slot: self.slot.clone(),
            destination: i.destination.clone(),
            state: i.state,
            note: i.note.clone(),
            last: i.last.clone(),
            sent_bytes: i.sent_bytes,
            behind: i.behind.clone(),
            checking_behind: i.checking_behind,
            behind_note: i.behind_note.clone(),
            running: i.running,
            paused: i.paused,
            preparing_to_upload: i.running && i.sent_bytes.unwrap_or(0) == 0 && i.carried <= 0,
            indexing: i.indexing.filter(|_| i.running),
            progress: Self::progress_of(&i),
            mirrored_commit_at: i.mirrored_commit_at,
        }
    }

    // --- state kept on this device -------------------------------------------------------

    /// Reads what this device remembers and starts watching what decides when to run. The hub
    /// hands it the server's settings (`apply`) once they are fetched.
    pub async fn start(self: &Arc<Self>) {
        {
            let mut i = self.inner.lock().unwrap();
            if i.started {
                return;
            }
            i.started = true;
        }
        self.load();
        let weak = self.me.clone();
        let changed = move || {
            if let Some(me) = weak.upgrade() {
                me.evaluate();
            }
        };
        let mut watching = vec![self.env.power.listen(Arc::new(changed.clone()))];
        let (woken, weak) = (self.me.clone(), self.me.clone());
        watching.push(self.env.network.listen(Arc::new(move || {
            if let Some(me) = woken.upgrade() {
                me.on_wake();
            }
        })));
        self.env.settings.add_listener(move || {
            if let Some(me) = weak.upgrade() {
                me.evaluate();
            }
        });
        *self.watching.lock().unwrap() = watching;
        self.evaluate();
        if self.is_set_up() {
            let me = self.clone();
            bunkerli_core::blobs::runtime().spawn(async move { me.refresh_behind().await });
        }
    }

    fn load(&self) {
        let Ok(text) = std::fs::read_to_string(&self.state_file) else { return };
        let Ok(json) = serde_json::from_str::<Value>(&text) else {
            log::warn!("could not read the mirror state of {}", self.slot);
            return;
        };
        let mut i = self.inner.lock().unwrap();
        i.version = json["version"].as_u64().unwrap_or(0);
        i.mirrored_head = json["mirrored_head"].as_u64();
        i.mirrored_root = json["mirrored_root"].as_str().map(String::from);
        i.mirrored_at = json["mirrored_at"].as_i64();
        i.mirrored_commit_at = json["mirrored_commit_at"].as_i64();
        i.paused = json["paused"].as_bool().unwrap_or(false);
        i.carried_from = json["carried_from"].as_str().map(String::from);
        i.carried = if i.carried_from.as_deref() == Some(i.mirrored_root.as_deref().unwrap_or("")) { json["carried"].as_i64().unwrap_or(0) } else { 0 };
        if let (Some(from), Some(to), Some(files), Some(bytes)) = (json["diff"]["from"].as_str(), json["diff"]["to"].as_str(), json["diff"]["files"].as_u64(), json["diff"]["bytes"].as_u64()) {
            i.diff = Some(Diff { from: from.into(), to: to.into(), files, bytes, items: json["diff"]["items"].as_u64() });
        }
        if let Some(sealed) = json["sealed_hex"].as_str().and_then(|h| hex::decode(h).ok()) {
            match self.open(&sealed) {
                Ok(destination) => i.destination = Some(destination),
                Err(e) => log::warn!("could not open the settings of mirror {}: {e}", self.slot),
            }
        }
        i.last = serde_json::from_value(json["last"].clone()).ok();
    }

    fn open(&self, sealed: &[u8]) -> Result<MirrorDestination, Error> {
        let plain = bunkerli_core::mirror::open_config(&self.env.session.vault_key, sealed)?;
        let doc: Value = serde_json::from_slice(&plain)?;
        MirrorDestination::from_document(&doc).ok_or_else(|| Error::Format("the mirror settings are not an S3 store".into()))
    }

    fn save(&self, sealed_hex: Option<&str>, running: i64) {
        let previous: Value = std::fs::read_to_string(&self.state_file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        let i = self.inner.lock().unwrap();
        let mut doc = json!({ "version": i.version, "paused": i.paused });
        let map = doc.as_object_mut().unwrap();
        if i.destination.is_some() {
            if let Some(sealed) = sealed_hex.map(String::from).or_else(|| previous["sealed_hex"].as_str().map(String::from)) {
                map.insert("sealed_hex".into(), json!(sealed));
            }
        }
        if let Some(last) = &i.last {
            map.insert("last".into(), serde_json::to_value(last).unwrap());
        }
        for (key, value) in [("mirrored_head", i.mirrored_head.map(|n| json!(n))), ("mirrored_root", i.mirrored_root.clone().map(|r| json!(r))), ("mirrored_at", i.mirrored_at.map(|n| json!(n))), ("mirrored_commit_at", i.mirrored_commit_at.map(|n| json!(n)))] {
            if let Some(value) = value {
                map.insert(key.into(), value);
            }
        }
        if let Some(from) = &i.carried_from {
            map.insert("carried_from".into(), json!(from));
            map.insert("carried".into(), json!(i.carried + running));
        }
        if let Some(d) = &i.diff {
            let mut diff = json!({ "from": d.from, "to": d.to, "files": d.files, "bytes": d.bytes });
            if let Some(items) = d.items {
                diff["items"] = json!(items);
            }
            map.insert("diff".into(), diff);
        }
        drop(i);
        let written = std::fs::create_dir_all(&self.env.directory).and_then(|()| std::fs::write(&self.state_file, doc.to_string()));
        if let Err(e) = written {
            log::warn!("could not save the mirror state: {e}");
        }
    }

    /// Takes what the server has for this mirror, if it changed.
    pub async fn apply(&self, record: &bunkerli_client::MirrorConfigRecord) {
        let changed = {
            let i = self.inner.lock().unwrap();
            !i.disposed && (record.version != i.version || i.destination.is_none())
        };
        if changed {
            let opened = record.sealed().ok_or_else(|| Error::Format("the mirror settings are not hex".into())).and_then(|sealed| self.open(&sealed));
            match opened {
                Ok(destination) => {
                    {
                        let mut i = self.inner.lock().unwrap();
                        i.destination = Some(destination);
                        i.version = record.version;
                    }
                    self.save(Some(&record.sealed_hex), 0);
                }
                Err(e) => {
                    log::warn!("could not read the settings of mirror {}: {e}", self.slot);
                    let mut i = self.inner.lock().unwrap();
                    i.state = MirrorState::Error;
                    i.note = Some(if matches!(e, Error::Auth) { "Can't read the mirror settings" } else { "Couldn't load the mirror settings" }.into());
                }
            }
        }
        self.evaluate();
    }

    /// Proves the endpoint, bucket and keys work. Returns how many versions the mirror already
    /// holds (0 when it is new).
    pub async fn test(&self, candidate: &MirrorDestination) -> Result<u64, Error> {
        test_destination(&self.env, candidate).await
    }

    /// Saves `candidate` as the account's mirror, for every device.
    pub async fn save_destination(self: &Arc<Self>, candidate: MirrorDestination) -> Result<(), MirrorError> {
        let sealed = bunkerli_core::mirror::seal_config(&self.env.session.vault_key, candidate.to_document().to_string().as_bytes());
        let sealed_hex = hex::encode(sealed);
        let version = self.inner.lock().unwrap().version;
        match self.env.session.client.put_mirror_config(&self.slot, version, &sealed_hex).await {
            Ok(record) => self.inner.lock().unwrap().version = record.version,
            Err(ApiError::MirrorConfigConflict { .. }) => {
                (self.env.reload_all)().await;
                return Err(MirrorError::Conflict);
            }
            Err(e) => return Err(MirrorError::Failed(e.to_string())),
        }
        self.stop("the settings changed");
        self.wait_idle().await;
        {
            let mut i = self.inner.lock().unwrap();
            i.destination = Some(candidate);
            i.carried = 0;
            i.carried_from = None;
            i.last = None;
            i.behind = None;
            i.behind_note = None;
            i.mirrored_head = None;
            i.mirrored_root = None;
            i.mirrored_at = None;
            i.mirrored_commit_at = None;
            i.diff = None;
            i.state = MirrorState::Idle;
            i.note = None;
        }
        self.save(Some(&sealed_hex), 0);
        self.notify(true);
        self.evaluate();
        (self.env.request_run)(true);
        Ok(())
    }

    /// Forgets this mirror for every device. What is already in the store stays there.
    pub async fn remove(self: &Arc<Self>) -> Result<(), MirrorError> {
        self.stop("the mirror was removed");
        let version = self.inner.lock().unwrap().version;
        match self.env.session.client.delete_mirror_config(&self.slot, version).await {
            Ok(()) => {}
            Err(ApiError::MirrorConfigConflict { .. }) => {
                (self.env.reload_all)().await;
                return Err(MirrorError::Conflict);
            }
            Err(e) => return Err(MirrorError::Failed(e.to_string())),
        }
        self.forget().await;
        Ok(())
    }

    /// Drops what this device holds of the mirror (it was removed here or on another device).
    pub async fn forget(&self) {
        self.stop("the mirror was removed");
        self.wait_idle().await;
        {
            let mut i = self.inner.lock().unwrap();
            i.destination = None;
            i.state = MirrorState::NotSetUp;
            i.note = None;
        }
        let _ = std::fs::remove_file(&self.state_file);
        self.notify(true);
    }

    /// Stops any transfer now and keeps this device from mirroring until `resume`.
    pub fn pause(&self) {
        self.inner.lock().unwrap().paused = true;
        self.stop("paused");
        self.save(None, 0);
        self.evaluate();
    }

    /// Lets this device mirror again, and starts a run now.
    pub fn resume(&self) {
        self.inner.lock().unwrap().paused = false;
        self.save(None, 0);
        self.evaluate();
        (self.env.request_run)(true);
    }

    async fn wait_idle(&self) {
        loop {
            let notified = self.idle.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if !self.inner.lock().unwrap().running {
                return;
            }
            notified.await;
        }
    }

    // --- how far behind ------------------------------------------------------------------

    /// Works out how far behind the mirror is. Asks the mirror where it has got to (its newest
    /// head), and if it cannot be reached uses the last position this device saw; asks for the
    /// vault's head root; and if the two roots differ, compares the trees. The comparison is kept
    /// for the pair of roots, so it is only redone when one of them moves.
    pub async fn refresh_behind(self: &Arc<Self>) {
        enum Check {
            Skip,
            Wait,
            Run,
        }
        let check = {
            let mut i = self.inner.lock().unwrap();
            if i.destination.is_none() {
                i.behind = None;
                Check::Skip
            } else if i.disposed {
                Check::Skip
            } else if i.checking_behind {
                Check::Wait
            } else {
                i.checking_behind = true;
                i.behind_note = None;
                Check::Run
            }
        };
        match check {
            Check::Skip => return,
            Check::Wait => return self.wait_behind().await,
            Check::Run => {}
        }
        let cancel = CancelToken::new();
        self.notify(true);
        self.read_behind(&cancel).await;
        self.inner.lock().unwrap().checking_behind = false;
        self.behind_idle.notify_waiters();
        self.notify(true);
    }

    async fn wait_behind(&self) {
        loop {
            let notified = self.behind_idle.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if !self.inner.lock().unwrap().checking_behind {
                return;
            }
            notified.await;
        }
    }

    async fn read_behind(self: &Arc<Self>, cancel: &Arc<CancelToken>) {
        let Some(target) = self.destination() else { return };
        let session = self.env.session.clone();
        let scope = self.env.scope.name.clone();
        let mut cached = false;
        let asked = {
            let (s3, vault_id, open) = (target.s3.clone(), session.vault_id.clone(), self.env.open_target.clone());
            tokio::task::spawn_blocking(move || bunkerli_core::mirror::frontier(&*open(&s3)?, &s3, &vault_id, Some(&scope))).await.map_err(|e| Error::Format(e.to_string())).and_then(|r| r)
        };
        match asked {
            Ok(frontier) => {
                let head = frontier.as_ref().map_or(0, |h| h.n);
                let (known_time, known_head) = {
                    let i = self.inner.lock().unwrap();
                    (i.mirrored_commit_at.is_some(), i.mirrored_head)
                };
                let root = frontier.as_ref().map(|h| h.root.clone()).filter(|r| !r.is_empty());
                let time_known = Some(head) == known_head && known_time;
                let commit = if head == 0 || (time_known && root.is_some()) { None } else { self.commit_of(head, root.is_none()).await.unwrap_or(None) };
                let mut i = self.inner.lock().unwrap();
                i.mirrored_head = Some(head);
                i.mirrored_root = if head == 0 { None } else { root.or_else(|| commit.as_ref().map(|c| c.root_hash.clone())) };
                if head == 0 {
                    i.mirrored_commit_at = None;
                } else if let Some(commit) = &commit {
                    i.mirrored_commit_at = chrono::DateTime::parse_from_rfc3339(&commit.ts).ok().map(|t| t.timestamp_millis());
                }
                i.mirrored_at = Some(now_ms());
                if i.carried_from.as_deref() != Some(i.mirrored_root.as_deref().unwrap_or("")) {
                    i.carried = -(i.sent_bytes.unwrap_or(0) as i64);
                    i.carried_from = Some(i.mirrored_root.clone().unwrap_or_default());
                }
                drop(i);
                self.save(None, 0);
            }
            Err(e) => {
                cached = true;
                let note = if is_network(&e) { "Can't reach the store" } else { "Can't read the store" };
                self.inner.lock().unwrap().behind_note = Some(note.into());
                log::warn!("could not read how far the mirror has got ({e}). Using what this device last saw of it");
            }
        }
        if self.inner.lock().unwrap().disposed {
            return;
        }
        let Some(seen) = self.inner.lock().unwrap().mirrored_at else {
            self.inner.lock().unwrap().behind = None;
            return;
        };
        let result: Result<Option<MirrorBehind>, ApiError> = async {
            let head_root = (self.env.confirmed_root)();
            let position = self.inner.lock().unwrap().mirrored_head.unwrap_or(0);
            let total = session.client.commits_after(&session.vault_id, position, 1).await?.total;
            let versions = total.saturating_sub(position);
            let mirrored_root = self.inner.lock().unwrap().mirrored_root.clone();
            let current = |cached| MirrorBehind { versions: Some(0), current: true, cached, seen_at: Some(seen), ..Default::default() };
            let Some(head_root) = head_root.filter(|_| versions > 0) else { return Ok(Some(current(cached))) };
            if Some(&head_root) == mirrored_root.as_ref() {
                return Ok(Some(current(cached)));
            }
            let known = self.inner.lock().unwrap().diff.clone();
            let counts_items = self.env.scope.items.is_some();
            let from = mirrored_root.clone().unwrap_or_default();
            let (files, bytes, items) = match known {
                Some(d) if d.from == from && d.to == head_root && (!counts_items || d.items.is_some()) => (d.files, d.bytes, d.items),
                _ => match self.difference(mirrored_root.clone(), head_root.clone(), cancel.clone()).await {
                    Ok(found) => found,
                    Err(Error::Cancelled) => return Ok(None),
                    Err(e) => return Err(ApiError::Format(e.to_string())),
                },
            };
            self.inner.lock().unwrap().diff = Some(Diff { from, to: head_root, files, bytes, items });
            self.save(None, 0);
            if files == 0 && bytes == 0 {
                return Ok(Some(current(cached)));
            }
            log::info!("mirror is behind: at version {position}, vault at {}; {files} file(s), {bytes} bytes new or changed", position + versions);
            Ok(Some(MirrorBehind { versions: Some(versions), files, bytes, items, current: false, cached, seen_at: Some(seen) }))
        }
        .await;
        match result {
            Ok(Some(behind)) => self.inner.lock().unwrap().behind = Some(behind),
            Ok(None) => {}
            Err(e) => {
                log::warn!("could not work out how far behind the mirror is: {e}");
                let mut i = self.inner.lock().unwrap();
                if i.behind_note.is_none() {
                    i.behind_note = Some(if matches!(e, ApiError::Network(_)) { "Can't reach the server" } else { "Couldn't work it out" }.into());
                }
            }
        }
    }

    async fn commit_of(&self, n: u64, required: bool) -> Result<Option<bunkerli_client::CommitRecord>, ApiError> {
        let session = &self.env.session;
        match session.client.commits_after(&session.vault_id, n.saturating_sub(1), 1).await {
            Ok(page) => Ok(page.commits.into_iter().next().map(|c| c.record)),
            Err(e) if required => Err(e),
            Err(_) => Ok(None),
        }
    }

    /// The files that are new or changed going from the tree at `from` (nothing, for an empty
    /// mirror) to the tree at `to`, their sizes and how many are the app's items; everything
    /// inside a new folder.
    async fn difference(&self, from: Option<String>, to: String, cancel: Arc<CancelToken>) -> Result<(u64, u64, Option<u64>), Error> {
        use bunkerli_core::tree::node::EntryKind;
        use bunkerli_core::vault::ChangeKind;
        let session = self.env.session.clone();
        let scope = self.env.scope.clone();
        tokio::task::spawn_blocking(move || {
            let engine = session.engine();
            let changes = match engine.tree_diff(from.as_deref(), Some(&to)) {
                Err(Error::NotFound(_)) if from.is_some() => {
                    log::warn!("the previous mirror tree is no longer available from the vault; counting the current tree ({to}) from scratch");
                    engine.tree_diff(None, Some(&to))?
                }
                other => other?,
            };
            let op = cancel.op();
            let (mut files, mut bytes, mut items) = (0u64, 0u64, 0u64);
            let prefix = format!("{}/", scope.name);
            for change in changes {
                let Some(entry) = change.new.filter(|_| change.kind != ChangeKind::Removed) else { continue };
                if change.path != scope.name && !change.path.starts_with(&prefix) {
                    continue;
                }
                let path: Vec<String> = change.path.split('/').map(String::from).collect();
                match entry.kind {
                    EntryKind::File => {
                        files += 1;
                        bytes += entry.size.unwrap_or(0);
                        if scope.items.is_some_and(|i| (i.matches_file)(&path)) {
                            items += 1;
                        }
                    }
                    EntryKind::Dir => {
                        let (f, b) = engine.subtree_stats(&entry.hash, &op)?;
                        files += f;
                        bytes += b;
                        if let Some(counter) = scope.items {
                            items += count_items(&engine, &entry.hash, &path, &counter, &op)?;
                        }
                    }
                    EntryKind::Index => {}
                }
            }
            Ok((files, bytes, scope.items.map(|_| items)))
        })
        .await
        .map_err(|e| Error::Format(e.to_string()))?
    }

    // --- when to run ---------------------------------------------------------------------

    fn on_wake(&self) {
        {
            let mut i = self.inner.lock().unwrap();
            i.failures = 0;
            i.retry_at = None;
        }
        (self.env.request_run)(false);
        self.evaluate();
    }

    fn evaluate(&self) {
        let mut request = false;
        let mut stop = false;
        {
            let mut i = self.inner.lock().unwrap();
            if i.disposed {
                return;
            }
            let mirror_from_device = self.env.settings.value().mirror_from_device;
            if i.running && !mirror_from_device {
                stop = true;
            }
            if i.destination.is_none() {
                if !i.running {
                    i.state = MirrorState::NotSetUp;
                    i.note = None;
                }
            } else if !i.running {
                match self.blocked_reason(&i, false) {
                    Some(reason) => self.set_blocked(&mut i, &reason),
                    None if matches!(i.state, MirrorState::NotSetUp | MirrorState::Waiting | MirrorState::Paused | MirrorState::Off) => {
                        i.state = MirrorState::Idle;
                        i.note = None;
                        request = true;
                    }
                    None => {}
                }
            }
        }
        if stop {
            self.stop("mirroring was turned off on this device");
        }
        if request {
            (self.env.request_run)(false);
        }
        self.notify(false);
    }

    fn set_blocked(&self, i: &mut Inner, reason: &str) {
        let on = self.env.settings.value().mirror_from_device;
        i.state = if !on {
            MirrorState::Off
        } else if i.paused {
            MirrorState::Paused
        } else {
            MirrorState::Waiting
        };
        i.note = if !on || i.paused { None } else { Some(reason.into()) };
    }

    fn blocked_reason(&self, i: &Inner, force: bool) -> Option<String> {
        let settings = self.env.settings.value();
        if !settings.mirror_from_device {
            return Some("Off on this device".into());
        }
        if i.paused {
            return Some("Paused".into());
        }
        if settings.pause_sync_on_hotspot && self.env.network.on_hotspot() {
            return Some("Paused on hotspot".into());
        }
        if !force && self.env.power.conserving() {
            return Some("Waiting for power".into());
        }
        None
    }

    /// One catch-up run. With `force` (the user asked, or the system gave a processing window
    /// while charging) it ignores the power condition. True when the mirror is complete after it,
    /// false when it was blocked, busy, cut short or failed.
    pub async fn run_once(self: &Arc<Self>, force: bool) -> bool {
        let target = {
            let mut i = self.inner.lock().unwrap();
            let Some(target) = i.destination.clone().filter(|_| !i.running && !i.disposed) else { return false };
            if let Some(blocked) = self.blocked_reason(&i, force) {
                log::debug!("mirror {} not run: {}", target.label(), blocked.to_lowercase());
                self.set_blocked(&mut i, &blocked);
                drop(i);
                self.notify(false);
                return false;
            }
            i.retry_at = None;
            i.stop_reason = "stopped".into();
            i.running = true;
            i.state = MirrorState::Running;
            i.note = None;
            i.sent_bytes = None;
            target
        };
        self.run(target, force).await
    }

    async fn run(self: &Arc<Self>, target: MirrorDestination, force: bool) -> bool {
        let session = self.env.session.clone();
        let cancel = CancelToken::new();
        self.inner.lock().unwrap().cancel = Some(cancel.clone());
        self.notify(true);
        log::info!("mirror {}: starting a run{}", target.label(), if force { " (asked for)" } else { "" });
        let mut complete = false;
        let account_doc = session.client.account_keys_json().await.ok();
        let outcome = match session.client.token() {
            None => Err(Error::Auth),
            Some(token) => {
                let op = cancel.op();
                let (env, scope_name, holder, open) = (target.clone(), self.env.scope.name.clone(), self.env.holder.clone(), self.env.open_target.clone());
                let (server_url, vault_id, vault) = (session.server_url.clone(), session.vault_id.clone(), session.vault.clone());
                let cache_dir = self.env.directory.clone();
                let run_op = op.clone();
                self.inner.lock().unwrap().sent_bytes = Some(0);
                let me = Arc::downgrade(self);
                op.on_progress(move |done, _| {
                    let Some(me) = me.upgrade() else { return };
                    {
                        let mut i = me.inner.lock().unwrap();
                        i.sent_bytes = Some(done);
                        i.indexing = None;
                    }
                    me.notify(false);
                    me.bank_progress();
                });
                let me = Arc::downgrade(self);
                let index_progress: Arc<dyn Fn(u64, u64) + Send + Sync> = Arc::new(move |done, total| {
                    let Some(me) = me.upgrade() else { return };
                    me.inner.lock().unwrap().indexing = Some((done, total));
                    me.notify(done == total);
                });
                let work = tokio::task::spawn_blocking(move || -> Result<Outcome, Error> {
                    let s3 = env.s3.clone();
                    let scoped = s3.scoped_id(Some(&scope_name));
                    let server = Arc::new(bunkerli_core::mirror::server::HttpServer::new(&server_url, &vault_id, &token, &scoped)?);
                    let store = open(&s3)?;
                    let layout = bunkerli_core::mirror::layout_for(&s3, &vault_id, Some(&scope_name))?;
                    let mut params = Params::new(&holder);
                    params.index_names = INDEX_NAMES.iter().map(|n| n.to_string()).collect();
                    params.deletions_index = Some(crate::purge::PURGED_INDEX.to_string());
                    params.account_doc = account_doc.map(String::into_bytes);
                    params.pack_size = env.pack_bytes();
                    let shared = cache_dir.join(format!("{}.packs", s3.scoped_id(None)));
                    for scope in [crate::layout::PHOTOS_FOLDER, crate::files::FILES_FOLDER] {
                        let old = cache_dir.join(format!("{}.packs", s3.scoped_id(Some(scope))));
                        if let Err(e) = bunkerli_core::mirror::packs::PackIndex::adopt(&old, &shared, scope == scope_name) {
                            log::warn!("could not fold the {scope} pack cache into the shared one: {e}");
                        }
                    }
                    params.pack_cache = Some(shared);
                    params.open_cache = Some(cache_dir.join(format!("{scoped}.open")));
                    params.index_progress = Some(index_progress);
                    bunkerli_core::mirror::run::run(&*server, server.clone(), store, &layout, vault, run_op, &params)
                });
                work.await.unwrap_or_else(|e| Err(Error::Format(e.to_string())))
            }
        };
        match outcome {
            Ok(Outcome::Busy { retry_after }) => {
                log::info!("mirror {}: another device holds the lease for {}s", target.label(), retry_after.as_secs());
                let mut i = self.inner.lock().unwrap();
                i.failures = 0;
                i.state = MirrorState::Waiting;
                i.note = Some("Another device is mirroring".into());
                i.retry_at = Some(now_ms() + retry_after.as_millis() as i64 + 5_000);
            }
            Ok(outcome) => {
                complete = true;
                {
                    let mut i = self.inner.lock().unwrap();
                    i.failures = 0;
                    i.carried = 0;
                    i.state = MirrorState::Idle;
                    i.note = None;
                    if let Outcome::Copied(c) = outcome {
                        i.last = Some(MirrorLast { at: now_ms(), head: c.head, blobs: c.blobs, bytes: c.bytes, verified: c.verified, unverified: c.unverified });
                        log::info!("mirrored {} version(s), {} blob(s), {} bytes; complete up to version {}", c.commits, c.blobs, c.bytes, c.head);
                    }
                }
                self.save(None, 0);
            }
            Err(Error::Cancelled) => {
                let mut i = self.inner.lock().unwrap();
                log::info!("mirror {}: run ended because {} after {} bytes sent", target.label(), i.stop_reason, i.sent_bytes.unwrap_or(0));
                i.state = if i.paused { MirrorState::Paused } else { MirrorState::Idle };
                i.note = None;
            }
            Err(e) => {
                log::info!("mirror {}: run interrupted after {} bytes sent: {e}", target.label(), self.inner.lock().unwrap().sent_bytes.unwrap_or(0));
                self.fail(&e);
            }
        }
        {
            let mut i = self.inner.lock().unwrap();
            if !complete {
                i.carried += i.sent_bytes.unwrap_or(0) as i64;
            }
            i.running = false;
            i.cancel = None;
            i.sent_bytes = None;
            i.indexing = None;
        }
        self.save(None, 0);
        self.idle.notify_waiters();
        self.notify(true);
        if !self.inner.lock().unwrap().disposed {
            let me = self.clone();
            bunkerli_core::blobs::runtime().spawn(async move { me.refresh_behind().await });
        }
        complete
    }

    fn bank_progress(&self) {
        let (due, sent) = {
            let mut i = self.inner.lock().unwrap();
            let now = now_ms();
            if now - i.last_banked < BANK_EVERY_MS {
                return;
            }
            i.last_banked = now;
            log::info!("mirror progress: sent {}, carried {}, behind {:?}", i.sent_bytes.unwrap_or(0), i.carried, i.behind.as_ref().map(|b| b.bytes));
            (true, i.sent_bytes.unwrap_or(0))
        };
        if due {
            self.save(None, sent as i64);
        }
    }

    fn fail(&self, error: &Error) {
        let mut i = self.inner.lock().unwrap();
        i.failures += 1;
        if matches!(error, Error::Lease(_)) {
            i.state = MirrorState::Waiting;
            i.note = Some("Another device took over".into());
            i.retry_at = Some(now_ms() + 5 * 60_000);
            return;
        }
        if is_network(error) {
            i.state = MirrorState::Waiting;
            i.note = Some("Waiting for the connection".into());
        } else {
            i.state = MirrorState::Error;
            i.note = Some(describe(error));
            log::warn!("mirroring failed: {error}");
        }
        let delay = (BACKOFF_BASE_MS << (i.failures - 1).min(12)).min(BACKOFF_MAX_MS);
        let mut random = [0u8; 4];
        bunkerli_crypto::rng::fill(&mut random);
        let jitter = (delay as f64 * 0.2 * (u32::from_le_bytes(random) as f64 / u32::MAX as f64)) as u64;
        i.retry_at = Some(now_ms() + (delay + jitter) as i64);
    }

    /// Ends a running run at the next safe point (the lease is given up, nothing is left half
    /// written). `reason` is what the log says ended it.
    pub fn stop(&self, reason: &str) {
        let cancel = {
            let mut i = self.inner.lock().unwrap();
            i.stop_reason = reason.into();
            i.cancel.clone()
        };
        if let Some(cancel) = cancel.filter(|c| !c.is_cancelled()) {
            cancel.cancel();
        }
    }

    fn notify(&self, force: bool) {
        {
            let mut i = self.inner.lock().unwrap();
            if i.disposed {
                return;
            }
            if !force && i.last_notified.is_some_and(|t| t.elapsed().as_millis() < NOTIFY_EVERY_MS) {
                return;
            }
            i.last_notified = Some(Instant::now());
        }
        self.listeners.notify();
    }

    pub fn dispose(&self) {
        self.inner.lock().unwrap().disposed = true;
        self.stop("the vault was closed");
        self.watching.lock().unwrap().clear();
    }
}

fn count_items(engine: &bunkerli_core::vault::Engine, hash: &str, path: &[String], counter: &super::ItemCount, op: &bunkerli_core::vault::Op) -> Result<u64, Error> {
    use bunkerli_core::tree::node::EntryKind;
    if !(counter.may_contain_files)(path) {
        return Ok(0);
    }
    let mut count = 0;
    for entry in engine.read_dir(hash)? {
        op.check()?;
        let mut child = path.to_vec();
        child.push(entry.name.clone());
        match entry.kind {
            EntryKind::File if (counter.matches_file)(&child) => count += 1,
            EntryKind::Dir => count += count_items(engine, &entry.hash, &child, counter, op)?,
            _ => {}
        }
    }
    Ok(count)
}

/// Reads the newest head and writes a probe object. Returns how many versions the mirror holds.
pub async fn test_destination(env: &MirrorEnv, candidate: &MirrorDestination) -> Result<u64, Error> {
    let (s3, vault_id, scope) = (candidate.s3.clone(), env.session.vault_id.clone(), env.scope.name.clone());
    let open = env.open_target.clone();
    let head = tokio::task::spawn_blocking(move || bunkerli_core::mirror::test_connection(&*open(&s3)?, &s3, &vault_id, Some(&scope))).await.map_err(|e| Error::Format(e.to_string()))??;
    Ok(head.unwrap_or(0))
}
