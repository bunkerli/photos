//! Share links the signed-in vault makes (`share_service.dart`).
//!
//! A share is built from the confirmed head, because only blobs the server has can be read
//! through a link. Each refresh resolves the shared items again (by path, falling back to the
//! stable item id after a rename or move), derives the key for every blob that is new since the
//! last bundle, and replaces the bundle with one compare-and-set. Files contributed through the
//! link are taken into the vault in one upload batch, so they show as pending at once and commit
//! together.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE;
use bunkerli_client::shares::url_decode;
use bunkerli_client::{ApiError, Publish, ShareBundle, ShareLink, ShareMember, ShareMode, ShareSummary};
use bunkerli_core::tree::node::{EntryKind, TreeEntry};
use bunkerli_core::vault::{Engine, random_id};
use bunkerli_crypto::crypto::{self, Key};
use bunkerli_crypto::kdf::{self, DeviceClass};
use bunkerli_crypto::{Error, Result, seals};
use serde_json::{Value, json};

use crate::jobs::CancelToken;
use crate::layout::PHOTOS_FOLDER;
use crate::system::{THUMBS_FOLDER_NAME, is_system_file, is_system_folder};
use crate::uploads::{UploadOptions, UploadRequest};
use crate::vault::VaultApp;

const MAX_MEMBERS: usize = 20000;
pub const DEFAULT_MAX_FILES: u64 = 200;
pub const DEFAULT_MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
pub const NOTHING_SYNCED: &str = "Nothing is synced yet, so there is nothing to share.";

#[derive(Clone, Debug, PartialEq)]
pub struct ShareItem {
    pub path: Vec<String>,
    pub is_folder: bool,
    pub id: Option<String>,
}

impl ShareItem {
    fn to_json(&self) -> Value {
        let mut json = json!({ "path": self.path, "folder": self.is_folder });
        if let Some(id) = &self.id {
            json["id"] = json!(id);
        }
        json
    }

    fn from_json(json: &Value) -> Result<ShareItem> {
        let path = json["path"].as_array().ok_or_else(|| bad("an item path"))?;
        Ok(ShareItem {
            path: path.iter().map(|p| p.as_str().map(String::from).ok_or_else(|| bad("an item path"))).collect::<Result<_>>()?,
            is_folder: json["folder"].as_bool().ok_or_else(|| bad("an item kind"))?,
            id: json["id"].as_str().map(String::from),
        })
    }
}

fn bad(what: &str) -> Error {
    Error::Format(format!("a share's notes have no {what}"))
}

fn key_of(bytes: Vec<u8>) -> Result<Key> {
    bytes.try_into().map_err(|_| Error::Format("a share key has the wrong length".into()))
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// A link as its owner keeps it: the notes sealed under the vault key, and the counts the
/// server holds.
#[derive(Clone, Debug)]
pub struct ShareInfo {
    pub id: String,
    pub key: Key,
    pub title: String,
    pub mode: ShareMode,
    pub items: Vec<ShareItem>,
    pub web_host: String,
    pub version: u64,
    pub last_head: Option<String>,
    pub passcode: Option<String>,
    pub contribute_token: Option<Key>,
    pub max_files: u64,
    pub max_bytes: u64,
    pub expires_at: Option<i64>,
    pub contribution_folder: Option<Vec<String>>,
    pub inbox_count: u64,
    pub member_count: u64,
}

impl ShareInfo {
    pub fn allows_contributions(&self) -> bool {
        self.contribute_token.is_some()
    }

    pub fn expired(&self) -> bool {
        self.expires_at.is_some_and(|at| at <= now_ms())
    }

    fn to_notes(&self) -> Value {
        let mut notes = json!({
            "key": URL_SAFE.encode(self.key),
            "title": self.title,
            "mode": self.mode,
            "items": self.items.iter().map(ShareItem::to_json).collect::<Vec<_>>(),
            "host": self.web_host,
            "head": self.last_head,
            "maxFiles": self.max_files,
            "maxBytes": self.max_bytes,
            "members": self.member_count,
        });
        if let Some(passcode) = &self.passcode {
            notes["passcode"] = json!(passcode);
        }
        if let Some(token) = &self.contribute_token {
            notes["token"] = json!(URL_SAFE.encode(token));
        }
        if let Some(folder) = &self.contribution_folder {
            notes["contribute"] = json!(folder);
        }
        notes
    }

    fn from_notes(id: &str, notes: &Value, summary: &ShareSummary) -> Result<ShareInfo> {
        let text = |k: &str| notes[k].as_str().map(String::from).ok_or_else(|| bad(k));
        let decode = |k: &str| -> Result<Key> { key_of(url_decode(&text(k)?)?) };
        Ok(ShareInfo {
            id: id.into(),
            key: decode("key")?,
            title: text("title")?,
            mode: serde_json::from_value(notes["mode"].clone())?,
            items: notes["items"].as_array().ok_or_else(|| bad("items"))?.iter().map(ShareItem::from_json).collect::<Result<_>>()?,
            web_host: text("host")?,
            version: summary.version,
            last_head: notes["head"].as_str().map(String::from),
            passcode: notes["passcode"].as_str().map(String::from),
            contribute_token: if notes["token"].is_null() { None } else { Some(decode("token")?) },
            max_files: summary.max_files,
            max_bytes: summary.max_bytes,
            expires_at: summary.expires_at,
            contribution_folder: notes["contribute"].as_array().map(|f| f.iter().filter_map(|p| p.as_str().map(String::from)).collect()),
            inbox_count: summary.inbox_count,
            member_count: notes["members"].as_u64().unwrap_or(0),
        })
    }
}

/// What a new link is made with.
pub struct NewShare {
    pub title: String,
    pub items: Vec<ShareItem>,
    pub mode: ShareMode,
    pub allow_contributions: bool,
    pub expires_at: Option<i64>,
    pub passcode: Option<String>,
}

/// The web app's address, from the server's: `app.example.com` becomes `photos.example.com` and
/// `api.bunkerli.example.com` becomes `photos.bunkerli.example.com`; a server already on
/// `keep.` or `photos.` keeps its own domain.
pub fn default_web_host(server_url: &str, app: &str) -> String {
    let (scheme, rest) = server_url.split_once("://").unwrap_or(("https", server_url));
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) => (host, Some(port)),
        _ => (authority, None),
    };
    let root = ["api.", "app.", "keep.", "photos."].iter().find_map(|p| host.strip_prefix(p)).unwrap_or(host);
    match port {
        Some(port) => format!("{scheme}://{app}.{root}:{port}"),
        None => format!("{scheme}://{app}.{root}"),
    }
}

pub struct ShareService {
    app: Arc<VaultApp>,
    app_root: Vec<String>,
    web_host: String,
}

impl ShareService {
    /// For the Files app: its links open the Keep web app.
    pub fn files(app: Arc<VaultApp>) -> ShareService {
        let web_host = default_web_host(&app.session.server_url, "keep");
        ShareService { app, app_root: vec![crate::files::FILES_FOLDER.to_string()], web_host }
    }

    /// For the Photos app: its links open the Photos web app.
    pub fn photos(app: Arc<VaultApp>) -> ShareService {
        let web_host = default_web_host(&app.session.server_url, "photos");
        ShareService { app, app_root: vec![PHOTOS_FOLDER.to_string()], web_host }
    }

    pub async fn list(&self) -> Result<Vec<ShareInfo>> {
        let session = &self.app.session;
        let summaries = session.client.list_shares(&session.vault_id).await?;
        self.keep_listed(&summaries);
        Ok(self.open_all(summaries))
    }

    /// The links as the server last listed them, opened from the sealed copy this device keeps;
    /// none before the first listing. No request.
    pub fn listed(&self) -> Option<Vec<ShareInfo>> {
        let text = std::fs::read_to_string(self.listed_path()).ok()?;
        let summaries: Vec<ShareSummary> = serde_json::from_str(&text).ok()?;
        Some(self.open_all(summaries))
    }

    fn open_all(&self, summaries: Vec<ShareSummary>) -> Vec<ShareInfo> {
        let key = &self.app.session.vault_key;
        let mut out = Vec::new();
        for s in summaries {
            match seals::open_owner_notes(key, &s.owner_sealed).and_then(|notes| ShareInfo::from_notes(&s.id, &notes, &s)) {
                Ok(info) => out.push(info),
                Err(e) => log::warn!("share {} could not be read: {e}", s.id),
            }
        }
        out
    }

    fn listed_path(&self) -> std::path::PathBuf {
        self.app.session.dir.join("shares.json")
    }

    fn keep_listed(&self, summaries: &[ShareSummary]) {
        let path = self.listed_path();
        let tmp = path.with_extension(format!("{}.tmp", random_id()));
        let written = serde_json::to_vec(summaries).map_err(std::io::Error::other).and_then(|bytes| std::fs::write(&tmp, bytes)).and_then(|_| std::fs::rename(&tmp, &path));
        if let Err(e) = written {
            log::warn!("could not keep the shared links: {e}");
            let _ = std::fs::remove_file(&tmp);
        }
    }

    pub async fn find(&self, id: &str) -> Result<ShareInfo> {
        self.list().await?.into_iter().find(|s| s.id == id).ok_or_else(|| Error::NotFound(format!("share {id}")))
    }

    /// The link to give out: with a passcode, the fragment holds the key wrapped under it.
    pub async fn link_of(&self, info: &ShareInfo) -> Result<String> {
        let fragment = match &info.passcode {
            None => ShareLink::encode_key(&info.key),
            Some(passcode) => {
                let (key, passcode, id) = (info.key, passcode.clone(), info.id.clone());
                tokio::task::spawn_blocking(move || passcode_fragment(&key, &passcode, &id)).await.map_err(|e| Error::Io(e.to_string()))??
            }
        };
        Ok(ShareLink { share_id: info.id.clone(), fragment }.to_url(&info.web_host))
    }

    pub async fn create(&self, new: NewShare, cancel: &Arc<CancelToken>) -> Result<ShareInfo> {
        if new.items.is_empty() {
            return Err(Error::Format("choose something to share".into()));
        }
        let mut items = new.items;
        let mut folder = None;
        if new.allow_contributions {
            folder = items.iter().find(|i| i.is_folder).map(|i| i.path.clone());
            if folder.is_none() {
                let made = [self.app_root.clone(), vec![format!("{} (shared)", new.title)]].concat();
                items.push(ShareItem { path: made.clone(), is_folder: true, id: None });
                folder = Some(made);
            }
        }
        let key = crate::shares::generate_key();
        let mut info = ShareInfo {
            id: ShareBundle::new_share_id(),
            key,
            title: new.title,
            mode: new.mode,
            items,
            web_host: self.web_host.clone(),
            version: 0,
            last_head: None,
            passcode: new.passcode.filter(|p| !p.is_empty()),
            contribute_token: new.allow_contributions.then(|| seals::contribute_token(&key)),
            max_files: if new.allow_contributions { DEFAULT_MAX_FILES } else { 0 },
            max_bytes: if new.allow_contributions { DEFAULT_MAX_BYTES } else { 0 },
            expires_at: new.expires_at,
            contribution_folder: folder,
            inbox_count: 0,
            member_count: 0,
        };
        self.publish(&mut info, cancel).await?;
        Ok(info)
    }

    pub async fn revoke(&self, id: &str) -> Result<()> {
        let session = &self.app.session;
        Ok(session.client.delete_share(&session.vault_id, id).await?)
    }

    /// Rebuilds `info`'s bundle from the confirmed head and publishes it.
    pub async fn publish(&self, info: &mut ShareInfo, cancel: &Arc<CancelToken>) -> Result<()> {
        let session = self.app.session.clone();
        let root = self.app.ops.queue_confirmed()?.ok_or_else(|| Error::Format(NOTHING_SYNCED.into()))?;
        let previous = if info.version > 0 {
            match session.client.open_share(&info.id).await? {
                Some(opened) => Some(ShareBundle::open(&opened.sealed_bundle, &info.key)?),
                None => None,
            }
        } else {
            None
        };

        let folder = info.contribution_folder.clone();
        let keep = info.mode == ShareMode::Frozen && previous.is_some();
        let mut members: Vec<ShareMember> = match (&previous, keep) {
            (Some(previous), true) => previous.members.iter().filter(|m| !inside(m, folder.as_deref())).cloned().collect(),
            _ => Vec::new(),
        };
        let live = info.mode == ShareMode::Live || previous.is_none();
        let sources: Vec<ShareItem> = if live {
            info.items.clone()
        } else {
            folder.iter().map(|f| ShareItem { path: f.clone(), is_folder: true, id: None }).collect()
        };
        let reusable: HashMap<String, ShareMember> = previous.iter().flat_map(|b| b.members.iter().map(|m| (m.hash.clone(), m.clone()))).collect();
        let resolver = Resolver { engine: session.engine(), app_root: self.app_root.clone(), reusable, cancel: cancel.clone() };
        let members = tokio::task::spawn_blocking(move || {
            for item in &sources {
                resolver.resolve(&root, item, &mut members)?;
                if members.len() > MAX_MEMBERS {
                    return Err(Error::Format(format!("A share can hold up to {MAX_MEMBERS} files.")));
                }
            }
            Ok::<_, Error>((members, root))
        })
        .await
        .map_err(|e| Error::Io(e.to_string()))??;
        let (members, root) = members;

        let mut keys: HashMap<String, Vec<u8>> = HashMap::new();
        let mut wanted: Vec<String> = Vec::new();
        let mut seen = HashSet::new();
        let known = previous.as_ref().map(|b| &b.blob_keys);
        for chunk in members.iter().flat_map(|m| &m.chunks) {
            match known.and_then(|k| k.get(chunk)) {
                Some(have) => {
                    keys.insert(chunk.clone(), have.clone());
                }
                None if seen.insert(chunk.clone()) => wanted.push(chunk.clone()),
                None => {}
            }
        }
        let headers = session.client.blob_headers(&session.vault_id, &wanted).await?;
        for (hash, header) in wanted.iter().zip(headers) {
            if let Some(key) = header.and_then(|h| crypto::blob_chunk_key(&h, &session.vault_key).ok()) {
                keys.insert(hash.clone(), key.to_vec());
            }
        }
        let readable: Vec<ShareMember> = members.iter().filter(|m| m.chunks.iter().all(|c| keys.contains_key(c))).cloned().collect();
        if readable.len() != members.len() {
            log::warn!("share {}: {} file(s) are not fully on the server yet", info.id, members.len() - readable.len());
        }

        let blob_keys: BTreeMap<String, Vec<u8>> = readable.iter().flat_map(|m| &m.chunks).map(|c| (c.clone(), keys[c].clone())).collect();
        let bundle = ShareBundle {
            title: info.title.clone(),
            mode: info.mode,
            version: info.version + 1,
            allow_contributions: info.allows_contributions(),
            members: readable,
            blob_keys,
        };
        info.last_head = Some(root);
        info.member_count = bundle.members.len() as u64;
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let readable_hashes: Vec<String> = bundle.blob_keys.keys().cloned().collect();
        let sealed_bundle = bundle.seal(&info.key);
        let owner_sealed = seals::seal_owner_notes(&session.vault_key, &info.to_notes())?;
        let published = session
            .client
            .publish_share(
                &session.vault_id,
                &Publish {
                    share_id: &info.id,
                    expected_version: info.version,
                    sealed_bundle: &sealed_bundle,
                    owner_sealed: &owner_sealed,
                    readable: &readable_hashes,
                    contribute_token: info.contribute_token.as_ref().map(|t| t.as_slice()),
                    max_files: info.max_files,
                    max_bytes: info.max_bytes,
                    expires_at: info.expires_at,
                },
            )
            .await;
        match published {
            Ok(version) => {
                info.version = version;
                Ok(())
            }
            Err(ApiError::ShareVersionConflict { current_version }) => {
                info.version = current_version;
                Err(ApiError::ShareVersionConflict { current_version }.into())
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Takes the files visitors added through the link into the vault: one upload batch, so they
    /// are pending in the folder at once and commit together. Returns how many.
    pub async fn adopt_contributions(&self, info: &ShareInfo, cancel: &Arc<CancelToken>) -> Result<usize> {
        let Some(folder) = info.contribution_folder.clone() else { return Ok(0) };
        let session = self.app.session.clone();
        let inbox = session.client.share_inbox(&session.vault_id, &info.id).await?;
        if inbox.is_empty() {
            return Ok(0);
        }
        let scratch = std::env::temp_dir().join(format!("bunkerli_share_{}", random_id()));
        std::fs::create_dir_all(&scratch)?;
        let result = self.adopt_into(info, &folder, &inbox, &scratch, cancel).await;
        let _ = std::fs::remove_dir_all(&scratch);
        result
    }

    async fn adopt_into(&self, info: &ShareInfo, folder: &[String], inbox: &[bunkerli_client::InboxEntry], scratch: &std::path::Path, cancel: &Arc<CancelToken>) -> Result<usize> {
        let session = &self.app.session;
        let mut names: HashSet<String> = self.app.best_effort_listing(folder).await?.into_iter().map(|t| t.name).collect();
        let mut files = Vec::new();
        let mut adopted = Vec::new();
        let mut rejected = Vec::new();
        for entry in inbox {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let sealed = match session.client.owner_blob(&session.vault_id, &entry.hash).await {
                Ok(sealed) => sealed,
                Err(e) => {
                    log::warn!("share {}: contribution {} could not be fetched, left for later: {e}", info.id, &entry.hash[..12.min(entry.hash.len())]);
                    continue;
                }
            };
            let (name, bytes) = match seals::open_contribution(&info.key, &sealed) {
                Ok(opened) => opened,
                Err(e) => {
                    log::warn!("share {}: contribution {} does not open with the link key, dropped: {e}", info.id, &entry.hash[..12.min(entry.hash.len())]);
                    rejected.push(entry.hash.clone());
                    continue;
                }
            };
            let name = unique(&safe_name(&name), &names);
            names.insert(name.clone());
            let source = scratch.join(format!("{}_{name}", files.len()));
            std::fs::write(&source, bytes)?;
            files.push(UploadRequest { parent_path: folder.to_vec(), name, local_source_path: source.to_string_lossy().into_owned() });
            adopted.push(entry.hash.clone());
        }
        if files.is_empty() {
            session.client.ack_inbox(&session.vault_id, &info.id, &rejected).await?;
            return Ok(0);
        }
        let batch = self.app.open_upload_batch(None, None)?;
        let filled = async {
            let exists = self.app.lookup_local(folder).await?.is_some();
            let options = UploadOptions { folders: if exists { Vec::new() } else { vec![folder.to_vec()] }, consume_sources: true, ..Default::default() };
            self.app.add_uploads(&files, options, Some(&batch)).await?;
            Ok::<_, Error>(session.client.ack_inbox(&session.vault_id, &info.id, &[adopted.clone(), rejected].concat()).await?)
        }
        .await;
        self.app.close_batch(&batch)?;
        filled?;
        Ok(adopted.len())
    }
}

pub fn generate_key() -> Key {
    ShareBundle::generate_key()
}

fn inside(member: &ShareMember, folder: Option<&[String]>) -> bool {
    folder.and_then(|f| f.last()).is_some_and(|last| member.path.starts_with(&format!("{last}/")))
}

/// The link's fragment with a passcode: `p.<key wrapped under a key made from the passcode>`.
fn passcode_fragment(key: &Key, passcode: &str, share_id: &str) -> Result<String> {
    let salt = hex::decode(share_id).map_err(|e| Error::Format(format!("not a share id: {e}")))?;
    let kek = kdf::derive_kek(passcode, &salt, DeviceClass::Mobile)?;
    Ok(format!("{}{}", ShareLink::PASSCODE_MARKER, ShareLink::encode_key(&kdf::wrap(key, &kek))))
}

fn safe_name(name: &str) -> String {
    let cleaned: String = name.chars().map(|c| if matches!(c, '\\' | '/') || c.is_control() { '_' } else { c }).collect();
    let stripped = cleaned.trim_start_matches('.');
    let cleaned = if stripped.len() == cleaned.len() { cleaned } else { format!("_{stripped}") };
    let cleaned = cleaned.trim();
    if cleaned.is_empty() { "file".into() } else { cleaned.into() }
}

fn unique(name: &str, taken: &HashSet<String>) -> String {
    if !taken.contains(name) {
        return name.into();
    }
    let (stem, ext) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    };
    (2..).map(|n| format!("{stem} {n}{ext}")).find(|candidate| !taken.contains(candidate)).unwrap()
}

/// Finds what a link shares in the confirmed tree.
struct Resolver {
    engine: Engine,
    app_root: Vec<String>,
    reusable: HashMap<String, ShareMember>,
    cancel: Arc<CancelToken>,
}

impl Resolver {
    fn check(&self) -> Result<()> {
        if self.cancel.is_cancelled() { Err(Error::Cancelled) } else { Ok(()) }
    }

    fn resolve(&self, root: &str, item: &ShareItem, out: &mut Vec<ShareMember>) -> Result<()> {
        self.check()?;
        let mut entry = self.engine.lookup_path(root, &item.path)?;
        let mismatched = entry.as_ref().is_none_or(|e| item.id.is_some() && e.id != item.id);
        if mismatched && let Some(id) = &item.id && let Some(moved) = self.find_by_id(root, id)? {
            entry = Some(moved);
        }
        let Some(entry) = entry else { return Ok(()) };
        match entry.kind {
            EntryKind::File if !is_system_file(&entry.name) => self.add_file(&entry, "", out),
            EntryKind::Dir => self.walk(&entry.hash, &entry.name, out),
            _ => Ok(()),
        }
    }

    fn walk(&self, hash: &str, prefix: &str, out: &mut Vec<ShareMember>) -> Result<()> {
        self.check()?;
        for entry in self.engine.read_dir(hash)? {
            match entry.kind {
                EntryKind::Dir if entry.name != THUMBS_FOLDER_NAME && !is_system_folder(&entry.name) => self.walk(&entry.hash, &format!("{prefix}/{}", entry.name), out)?,
                EntryKind::File if !is_system_file(&entry.name) => self.add_file(&entry, prefix, out)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn add_file(&self, entry: &TreeEntry, prefix: &str, out: &mut Vec<ShareMember>) -> Result<()> {
        let path = if prefix.is_empty() { entry.name.clone() } else { format!("{prefix}/{}", entry.name) };
        let (chunks, size) = match self.reusable.get(&entry.hash).filter(|m| !m.chunks.is_empty()) {
            Some(old) => (old.chunks.clone(), old.size),
            None => {
                let manifest = self.engine.read_manifest(&entry.hash)?;
                (manifest.chunks, manifest.size)
            }
        };
        out.push(ShareMember {
            entry_id: entry.id.clone().unwrap_or_else(|| entry.hash.clone()),
            kind: "file".into(),
            name: entry.name.clone(),
            hash: entry.hash.clone(),
            size,
            path,
            chunks,
            modified: entry.modified.map(|m| m as i64),
        });
        Ok(())
    }

    fn find_by_id(&self, root: &str, id: &str) -> Result<Option<TreeEntry>> {
        let base = if self.app_root.is_empty() { Some(root.to_string()) } else { self.engine.lookup_path(root, &self.app_root)?.map(|e| e.hash) };
        let Some(base) = base else { return Ok(None) };
        let mut folders = vec![base];
        while let Some(folder) = folders.pop() {
            self.check()?;
            for entry in self.engine.read_dir(&folder)? {
                if entry.id.as_deref() == Some(id) {
                    return Ok(Some(entry));
                }
                if entry.kind == EntryKind::Dir && entry.name != THUMBS_FOLDER_NAME && !is_system_folder(&entry.name) {
                    folders.push(entry.hash);
                }
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_host_follows_the_server() {
        assert_eq!(default_web_host("https://app.example.com", "photos"), "https://photos.example.com");
        assert_eq!(default_web_host("https://api.bunkerli.example.com/", "keep"), "https://keep.bunkerli.example.com");
        assert_eq!(default_web_host("http://localhost:8080", "photos"), "http://photos.localhost:8080");
    }

    #[test]
    fn contributed_names_are_made_safe_and_unique() {
        assert_eq!(safe_name("../a/b.jpg"), "__a_b.jpg");
        assert_eq!(safe_name("   "), "file");
        let taken: HashSet<String> = ["a.jpg".to_string(), "a 2.jpg".to_string()].into();
        assert_eq!(unique("a.jpg", &taken), "a 3.jpg");
        assert_eq!(unique("b.jpg", &taken), "b.jpg");
    }

    #[test]
    fn notes_round_trip() {
        let summary = ShareSummary { id: "x".into(), version: 3, owner_sealed: vec![], contributions: true, max_files: 5, max_bytes: 9, files_used: 0, bytes_used: 0, expires_at: Some(7), inbox_count: 2 };
        let key = generate_key();
        let info = ShareInfo {
            id: "x".into(),
            key,
            title: "t".into(),
            mode: ShareMode::Live,
            items: vec![ShareItem { path: vec!["Photos".into(), "a.jpg".into()], is_folder: false, id: Some("i".into()) }],
            web_host: "https://photos.example".into(),
            version: 3,
            last_head: Some("h".into()),
            passcode: Some("pw".into()),
            contribute_token: Some(seals::contribute_token(&key)),
            max_files: 5,
            max_bytes: 9,
            expires_at: Some(7),
            contribution_folder: Some(vec!["Photos".into(), "t (shared)".into()]),
            inbox_count: 2,
            member_count: 4,
        };
        let back = ShareInfo::from_notes("x", &info.to_notes(), &summary).unwrap();
        assert_eq!((back.key, back.title, back.mode, back.items, back.passcode, back.contribute_token, back.member_count), (info.key, info.title, info.mode, info.items, info.passcode, info.contribute_token, 4));
        assert_eq!(back.contribution_folder, info.contribution_folder);
    }
}
