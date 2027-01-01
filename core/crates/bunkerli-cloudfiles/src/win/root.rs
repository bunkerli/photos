//! One account's location in Explorer: a Cloud Files sync root over the vault's `Files` folder.
//! Folders are listed when Explorer first opens them, files fetched when first read, and what
//! Explorer deletes or renames is done in the vault before Explorer is told it worked.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};

use bunkerli_keep_api::{FinderItemInfo, FinderVault, TicketListener, WorkTicket};
use windows::Security::Cryptography::{BinaryStringEncoding, CryptographicBuffer};
use windows::Storage::Provider::*;
use windows::Storage::StorageFolder;
use windows::Win32::Foundation::{HLOCAL, LocalFree, NTSTATUS, STATUS_CLOUD_FILE_UNSUCCESSFUL, STATUS_SUCCESS};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::Storage::CloudFilters::*;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{HSTRING, PWSTR};

use super::context::{Failure, VaultContext};
use super::ids::{ItemRef, reference};
use super::index::{Index, Row};
use super::storage::{self, Account};
use super::{disk, local, remote};

const PREFIX: &str = "com.bunkerli.files!";

pub struct SyncRoot {
    pub vault_id: String,
    pub dir: PathBuf,
    pub context: VaultContext,
    pub index: Index,
    pub local: local::Queue,
    pub remote: remote::Signal,
    connection: Mutex<Option<CF_CONNECTION_KEY>>,
    fetches: Mutex<HashMap<i64, Arc<WorkTicket>>>,
    scratch: PathBuf,
    raw: Mutex<Option<usize>>,
}

/// The id Explorer knows the root by: `<provider>!<user SID>!<vault id>`.
fn root_id(vault_id: &str) -> String {
    format!("{PREFIX}{}!{vault_id}", user_sid())
}

pub(super) fn user_sid() -> String {
    unsafe {
        let mut token = Default::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return "S".into();
        }
        let mut len = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
        let mut buf = vec![0u8; len as usize];
        let _ = windows::Win32::Foundation::CloseHandle(token);
        let mut token = Default::default();
        let _ = OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token);
        let ok = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr() as _), len, &mut len).is_ok();
        let _ = windows::Win32::Foundation::CloseHandle(token);
        if !ok {
            return "S".into();
        }
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut text = PWSTR::null();
        if ConvertSidToStringSidW(user.User.Sid, &mut text).is_err() {
            return "S".into();
        }
        let sid = text.to_string().unwrap_or_default();
        let _ = LocalFree(Some(HLOCAL(text.0 as _)));
        sid
    }
}

fn roots_file() -> PathBuf {
    storage::data_dir().join("cloudfiles").join("roots.json")
}

fn saved_folders() -> HashMap<String, PathBuf> {
    std::fs::read(roots_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_folders(folders: &HashMap<String, PathBuf>) {
    let file = roots_file();
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(folders) {
        let _ = std::fs::write(file, bytes);
    }
}

/// The account's folder in the user's profile, `Bunkerli - <username>` (with a number if another
/// account has that name), kept once chosen.
fn folder_for(account: &Account) -> PathBuf {
    let mut folders = saved_folders();
    if let Some(dir) = folders.get(&account.vault_id) {
        return dir.clone();
    }
    let safe: String = account.username.chars().map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let base = storage::profile_dir();
    let mut n = 1;
    let dir = loop {
        let name = if n == 1 { format!("Bunkerli - {safe}") } else { format!("Bunkerli - {safe} ({n})") };
        let dir = base.join(name);
        if !dir.exists() && !folders.values().any(|d| d == &dir) {
            break dir;
        }
        n += 1;
    };
    folders.insert(account.vault_id.clone(), dir.clone());
    save_folders(&folders);
    dir
}

fn register(account: &Account, dir: &Path) -> windows::core::Result<()> {
    let info = StorageProviderSyncRootInfo::new()?;
    info.SetId(&HSTRING::from(root_id(&account.vault_id)))?;
    let folder = StorageFolder::GetFolderFromPathAsync(&HSTRING::from(dir.as_os_str()))?.join()?;
    info.SetPath(&folder)?;
    info.SetDisplayNameResource(&HSTRING::from(format!("Bunkerli - {}", account.username)))?;
    let exe = std::env::current_exe().unwrap_or_default();
    let app = exe.with_file_name("bunkerli_photos.exe");
    let icon = if app.exists() { app } else { exe };
    info.SetIconResource(&HSTRING::from(format!("{},0", icon.display())))?;
    info.SetHydrationPolicy(StorageProviderHydrationPolicy::Full)?;
    info.SetHydrationPolicyModifier(StorageProviderHydrationPolicyModifier::AutoDehydrationAllowed)?;
    info.SetPopulationPolicy(StorageProviderPopulationPolicy::Full)?;
    info.SetInSyncPolicy(StorageProviderInSyncPolicy::Default)?;
    info.SetHardlinkPolicy(StorageProviderHardlinkPolicy::None)?;
    info.SetProtectionMode(StorageProviderProtectionMode::Unknown)?;
    info.SetShowSiblingsAsGroup(false)?;
    info.SetAllowPinning(true)?;
    info.SetVersion(&HSTRING::from(env!("CARGO_PKG_VERSION")))?;
    info.SetContext(&CryptographicBuffer::ConvertStringToBinary(&HSTRING::from(&account.vault_id), BinaryStringEncoding::Utf8)?)?;
    StorageProviderSyncRootManager::Register(&info)?;
    super::thumbs::attach_to_root(&root_id(&account.vault_id));
    Ok(())
}

/// Removes every account's folder this provider made (after their locations are unregistered).
pub fn remove_folders() {
    for dir in saved_folders().into_values() {
        let _ = std::fs::remove_dir_all(dir);
    }
    let _ = std::fs::remove_dir_all(storage::data_dir().join("cloudfiles"));
}

pub fn unregister(vault_id: &str) {
    if let Err(e) = StorageProviderSyncRootManager::Unregister(&HSTRING::from(root_id(vault_id))) {
        log::warn!("unregistering {vault_id}: {e}");
    }
}

/// The accounts with a location still registered that this provider does not serve.
pub fn orphaned(served: &[String]) -> Vec<String> {
    let mine = format!("{PREFIX}{}!", user_sid());
    let Ok(roots) = StorageProviderSyncRootManager::GetCurrentSyncRoots() else { return Vec::new() };
    let mut out = Vec::new();
    for info in roots {
        let Ok(id) = info.Id() else { continue };
        let id = id.to_string();
        if let Some(vault_id) = id.strip_prefix(&mine) {
            if !served.iter().any(|s| s == vault_id) {
                out.push(vault_id.to_string());
            }
        }
    }
    out
}

/// Tells the root the vault may have changed.
struct Changed(Weak<SyncRoot>);

impl bunkerli_api::ChangeListener for Changed {
    fn changed(&self) {
        if let Some(root) = self.0.upgrade() {
            root.remote.signal();
        }
    }
}

impl SyncRoot {
    pub fn start(account: &Account) -> Result<Arc<SyncRoot>, Failure> {
        let dir = folder_for(account);
        std::fs::create_dir_all(&dir)?;
        register(account, &dir)?;
        let state_dir = storage::data_dir().join("cloudfiles");
        let index = Index::open(&state_dir.join(format!("{}.sqlite3", account.vault_id))).map_err(|e| Failure::Io(e.to_string()))?;
        let scratch = state_dir.join("fetching");
        let _ = std::fs::remove_dir_all(&scratch);
        std::fs::create_dir_all(&scratch)?;
        let root = Arc::new_cyclic(|weak: &Weak<SyncRoot>| {
            let listener = weak.clone();
            SyncRoot {
                vault_id: account.vault_id.clone(),
                dir: dir.clone(),
                context: VaultContext::new(&account.vault_id, move |vault: &Arc<FinderVault>| {
                    vault.watch(Arc::new(Changed(listener.clone())));
                    if let Some(root) = listener.upgrade() {
                        root.remote.signal();
                    }
                }),
                index,
                local: local::Queue::new(),
                remote: remote::Signal::new(),
                connection: Mutex::new(None),
                fetches: Mutex::new(HashMap::new()),
                scratch,
                raw: Mutex::new(None),
            }
        });
        root.connect()?;
        remote::start(&root);
        local::start(&root);
        log::info!("serving {} at {}", account.vault_id, dir.display());
        Ok(root)
    }

    fn connect(self: &Arc<Self>) -> windows::core::Result<()> {
        let callbacks = [
            CF_CALLBACK_REGISTRATION { Type: CF_CALLBACK_TYPE_FETCH_PLACEHOLDERS, Callback: Some(on_fetch_placeholders) },
            CF_CALLBACK_REGISTRATION { Type: CF_CALLBACK_TYPE_FETCH_DATA, Callback: Some(on_fetch_data) },
            CF_CALLBACK_REGISTRATION { Type: CF_CALLBACK_TYPE_CANCEL_FETCH_DATA, Callback: Some(on_cancel_fetch) },
            CF_CALLBACK_REGISTRATION { Type: CF_CALLBACK_TYPE_NOTIFY_DELETE, Callback: Some(on_delete) },
            CF_CALLBACK_REGISTRATION { Type: CF_CALLBACK_TYPE_NOTIFY_RENAME, Callback: Some(on_rename) },
            CF_CALLBACK_REGISTRATION { Type: CF_CALLBACK_TYPE_NONE, Callback: None },
        ];
        let raw = Arc::into_raw(self.clone());
        let key = unsafe {
            CfConnectSyncRoot(&HSTRING::from(self.dir.as_os_str()), callbacks.as_ptr(), Some(raw as _), CF_CONNECT_FLAG_REQUIRE_FULL_FILE_PATH)
        };
        match key {
            Ok(key) => {
                *self.connection.lock().unwrap() = Some(key);
                *self.raw.lock().unwrap() = Some(raw as usize);
                Ok(())
            }
            Err(e) => {
                unsafe { drop(Arc::from_raw(raw)) };
                Err(e)
            }
        }
    }

    /// The account was signed out: Explorer stops showing it and its local copies go.
    pub fn remove(&self) {
        if let Some(key) = self.connection.lock().unwrap().take() {
            let _ = unsafe { CfDisconnectSyncRoot(key) };
        }
        if let Some(raw) = self.raw.lock().unwrap().take() {
            unsafe { drop(Arc::from_raw(raw as *const SyncRoot)) };
        }
        self.local.stop();
        self.remote.stop();
        self.context.close();
        unregister(&self.vault_id);
        let _ = std::fs::remove_dir_all(&self.dir);
        let mut folders = saved_folders();
        folders.remove(&self.vault_id);
        save_folders(&folders);
        let state = storage::data_dir().join("cloudfiles");
        for ext in ["sqlite3", "sqlite3-wal", "sqlite3-shm"] {
            let _ = std::fs::remove_file(state.join(format!("{}.{ext}", self.vault_id)));
        }
    }

    /// `path`'s place inside the root, or none when it is outside.
    pub fn relative(&self, path: &Path) -> Option<Vec<String>> {
        let base: Vec<String> = self.dir.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect();
        let parts: Vec<String> = path.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
        if parts.len() < base.len() || parts.iter().zip(&base).any(|(p, b)| p.to_lowercase() != *b) {
            return None;
        }
        Some(parts[base.len()..].to_vec())
    }

    pub fn full(&self, path: &[String]) -> PathBuf {
        path.iter().fold(self.dir.clone(), |p, n| p.join(n))
    }

    /// The item an identity on disk names, where it is in the vault now.
    pub fn resolve(&self, vault: &FinderVault, identity: &str) -> Result<FinderItemInfo, Failure> {
        match reference(identity) {
            Some(ItemRef::Id(id)) => Ok(vault.locate(id)?),
            Some(ItemRef::Path(path)) => Ok(vault.item(path)?),
            None => Err(Failure::Io(format!("not one of this provider's items: {identity}"))),
        }
    }

    pub fn remember(&self, item: &FinderItemInfo) {
        let path = self.full(&item.path);
        self.index.put(&Row { identity: disk::item_identity(item), path: item.path.clone(), version: item.content_version.clone(), written: disk::last_write(&path) });
    }
}

/// What a callback needs once it has returned.
#[derive(Clone, Copy)]
struct Request {
    key: CF_CONNECTION_KEY,
    transfer: i64,
    request: i64,
}

impl Request {
    fn of(info: &CF_CALLBACK_INFO) -> Request {
        Request { key: info.ConnectionKey, transfer: info.TransferKey, request: info.RequestKey }
    }

    fn execute(&self, kind: CF_OPERATION_TYPE, params: &mut CF_OPERATION_PARAMETERS) -> windows::core::Result<()> {
        let op = CF_OPERATION_INFO {
            StructSize: std::mem::size_of::<CF_OPERATION_INFO>() as u32,
            Type: kind,
            ConnectionKey: self.key,
            TransferKey: self.transfer,
            RequestKey: self.request,
            ..Default::default()
        };
        params.ParamSize = std::mem::size_of::<CF_OPERATION_PARAMETERS>() as u32;
        unsafe { CfExecute(&op, params) }
    }
}

unsafe fn root_of(info: *const CF_CALLBACK_INFO) -> Arc<SyncRoot> {
    unsafe {
        let raw = (*info).CallbackContext as *const SyncRoot;
        Arc::increment_strong_count(raw);
        Arc::from_raw(raw)
    }
}

unsafe fn full_path(volume: windows::core::PCWSTR, normalized: windows::core::PCWSTR) -> PathBuf {
    unsafe {
        let v = volume.to_string().unwrap_or_default();
        let n = normalized.to_string().unwrap_or_default();
        PathBuf::from(format!("{v}{n}"))
    }
}

unsafe fn identity_of(info: &CF_CALLBACK_INFO) -> String {
    if info.FileIdentity.is_null() || info.FileIdentityLength == 0 {
        return String::new();
    }
    let bytes = unsafe { std::slice::from_raw_parts(info.FileIdentity as *const u8, info.FileIdentityLength as usize) };
    String::from_utf8_lossy(bytes).into_owned()
}

/// Whether `path` is kept offline: it or a folder above it is pinned.
pub fn pinned(pins: &[Vec<String>], path: &[String]) -> bool {
    pins.iter().any(|p| !p.is_empty() && path.starts_with(p))
}

// Listing a folder.

unsafe extern "system" fn on_fetch_placeholders(info: *const CF_CALLBACK_INFO, _params: *const CF_CALLBACK_PARAMETERS) {
    let root = unsafe { root_of(info) };
    let request = Request::of(unsafe { &*info });
    let path = unsafe { full_path((*info).VolumeDosName, (*info).NormalizedPath) };
    std::thread::spawn(move || fetch_placeholders(&root, request, &path));
}

fn fetch_placeholders(root: &SyncRoot, request: Request, dir: &Path) {
    let Some(rel) = root.relative(dir) else { return };
    let listed = root.context.get().and_then(|vault| Ok((vault.list(rel.clone())?, vault.pins().paths)));
    let mut params = CF_OPERATION_PARAMETERS::default();
    match listed {
        Ok((items, pins)) => {
            let fresh: Vec<FinderItemInfo> = items.into_iter().filter(|i| !root.full(&i.path).exists()).collect();
            let names: Vec<Vec<u16>> = fresh.iter().map(|i| super::ids::wide(i.path.last().map(String::as_str).unwrap_or(""))).collect();
            let identities: Vec<String> = fresh.iter().map(disk::item_identity).collect();
            let mut infos: Vec<CF_PLACEHOLDER_CREATE_INFO> = fresh
                .iter()
                .enumerate()
                .map(|(n, item)| CF_PLACEHOLDER_CREATE_INFO {
                    RelativeFileName: windows::core::PCWSTR(names[n].as_ptr()),
                    FsMetadata: disk::metadata(item),
                    FileIdentity: identities[n].as_ptr() as _,
                    FileIdentityLength: identities[n].len() as u32,
                    Flags: if item.status.is_none() { CF_PLACEHOLDER_CREATE_FLAG_MARK_IN_SYNC } else { CF_PLACEHOLDER_CREATE_FLAG_NONE },
                    ..Default::default()
                })
                .collect();
            params.Anonymous.TransferPlaceholders = CF_OPERATION_PARAMETERS_0_4 {
                Flags: CF_OPERATION_TRANSFER_PLACEHOLDERS_FLAG_DISABLE_ON_DEMAND_POPULATION,
                CompletionStatus: STATUS_SUCCESS,
                PlaceholderTotalCount: infos.len() as i64,
                PlaceholderArray: infos.as_mut_ptr(),
                PlaceholderCount: infos.len() as u32,
                EntriesProcessed: 0,
            };
            if let Err(e) = request.execute(CF_OPERATION_TYPE_TRANSFER_PLACEHOLDERS, &mut params) {
                log::error!("listing a folder: {e}");
                return;
            }
            for item in &fresh {
                root.remember(item);
                if pinned(&pins, &item.path) {
                    root.local.keep_offline(root.full(&item.path));
                }
            }
        }
        Err(e) => {
            log::error!("listing a folder failed: {e}");
            params.Anonymous.TransferPlaceholders = CF_OPERATION_PARAMETERS_0_4 { CompletionStatus: e.status(), ..Default::default() };
            let _ = request.execute(CF_OPERATION_TYPE_TRANSFER_PLACEHOLDERS, &mut params);
        }
    }
}

// Reading a file.

struct Progress {
    request: Request,
}

impl TicketListener for Progress {
    fn progress(&self, done: u64, total: u64) {
        if total > 0 {
            let _ = unsafe { CfReportProviderProgress(self.request.key, self.request.transfer, total as i64, done.min(total) as i64) };
        }
    }
}

unsafe extern "system" fn on_fetch_data(info: *const CF_CALLBACK_INFO, params: *const CF_CALLBACK_PARAMETERS) {
    let root = unsafe { root_of(info) };
    let request = Request::of(unsafe { &*info });
    let identity = unsafe { identity_of(&*info) };
    let size = unsafe { (*info).FileSize };
    let fetch = unsafe { (*params).Anonymous.FetchData };
    let ticket = WorkTicket::new();
    root.fetches.lock().unwrap().insert(request.transfer, ticket.clone());
    std::thread::spawn(move || {
        if let Err(e) = fetch_data(&root, request, &identity, size, &ticket) {
            log::error!("fetching a file failed: {e}");
            let mut params = CF_OPERATION_PARAMETERS::default();
            params.Anonymous.TransferData = CF_OPERATION_PARAMETERS_0_0 {
                CompletionStatus: if e.status() == STATUS_SUCCESS { STATUS_CLOUD_FILE_UNSUCCESSFUL } else { e.status() },
                Offset: fetch.RequiredFileOffset,
                Length: fetch.RequiredLength,
                ..Default::default()
            };
            let _ = request.execute(CF_OPERATION_TYPE_TRANSFER_DATA, &mut params);
        }
        root.fetches.lock().unwrap().remove(&request.transfer);
    });
}

fn fetch_data(root: &SyncRoot, request: Request, identity: &str, size: i64, ticket: &Arc<WorkTicket>) -> Result<(), Failure> {
    use std::io::Read;
    let vault = root.context.get()?;
    let item = root.resolve(&vault, identity)?;
    let hash = item.hash.clone().filter(|_| !item.is_dir).ok_or_else(|| Failure::Io("not a file".into()))?;
    ticket.watch(Arc::new(Progress { request }));
    let target = root.scratch.join(format!("{}-{}", std::process::id(), request.transfer));
    let result = (|| {
        vault.fetch(hash, item.path.last().cloned().unwrap_or_default(), target.to_string_lossy().into_owned(), ticket.clone())?;
        let mut file = std::fs::File::open(&target)?;
        let len = file.metadata()?.len() as i64;
        if len != size {
            return Err(Failure::Io(format!("the file is {len} bytes, Explorer expects {size}")));
        }
        let mut buf = vec![0u8; 4 << 20];
        let mut offset = 0i64;
        while offset < len {
            let want = ((len - offset) as usize).min(buf.len());
            file.read_exact(&mut buf[..want])?;
            let mut params = CF_OPERATION_PARAMETERS::default();
            params.Anonymous.TransferData = CF_OPERATION_PARAMETERS_0_0 {
                Flags: CF_OPERATION_TRANSFER_DATA_FLAG_NONE,
                CompletionStatus: STATUS_SUCCESS,
                Buffer: buf.as_ptr() as _,
                Offset: offset,
                Length: want as i64,
            };
            request.execute(CF_OPERATION_TYPE_TRANSFER_DATA, &mut params)?;
            offset += want as i64;
        }
        Ok(())
    })();
    let _ = std::fs::remove_file(&target);
    result
}

unsafe extern "system" fn on_cancel_fetch(info: *const CF_CALLBACK_INFO, _params: *const CF_CALLBACK_PARAMETERS) {
    let root = unsafe { root_of(info) };
    let transfer = unsafe { (*info).TransferKey };
    if let Some(ticket) = root.fetches.lock().unwrap().get(&transfer) {
        ticket.cancel();
    }
}

// Deleting and renaming in Explorer.

fn ack(request: Request, kind: CF_OPERATION_TYPE, status: NTSTATUS) {
    let mut params = CF_OPERATION_PARAMETERS::default();
    if kind == CF_OPERATION_TYPE_ACK_DELETE {
        params.Anonymous.AckDelete = CF_OPERATION_PARAMETERS_0_7 { Flags: CF_OPERATION_ACK_DELETE_FLAG_NONE, CompletionStatus: status };
    } else {
        params.Anonymous.AckRename = CF_OPERATION_PARAMETERS_0_6 { Flags: CF_OPERATION_ACK_RENAME_FLAG_NONE, CompletionStatus: status };
    }
    if let Err(e) = request.execute(kind, &mut params) {
        log::error!("acknowledging: {e}");
    }
}

unsafe extern "system" fn on_delete(info: *const CF_CALLBACK_INFO, _params: *const CF_CALLBACK_PARAMETERS) {
    let root = unsafe { root_of(info) };
    let request = Request::of(unsafe { &*info });
    let identity = unsafe { identity_of(&*info) };
    std::thread::spawn(move || {
        let status = match delete(&root, &identity) {
            Ok(()) => STATUS_SUCCESS,
            Err(e) => {
                log::error!("deleting failed: {e}");
                e.status()
            }
        };
        ack(request, CF_OPERATION_TYPE_ACK_DELETE, status);
    });
}

/// Removes the item from the vault (it stays in its history and Lost & found). Already gone,
/// as when this provider removes what another device deleted, is fine.
fn delete(root: &SyncRoot, identity: &str) -> Result<(), Failure> {
    let vault = root.context.get()?;
    let item = match root.resolve(&vault, identity) {
        Ok(item) => item,
        Err(e) if e.is_not_found() => {
            if let Some(row) = root.index.get(identity) {
                root.index.remove_under(&row.path);
            }
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    log::info!("deleting an item");
    vault.remove(item.path.clone(), true)?;
    root.index.remove_under(&item.path);
    Ok(())
}

unsafe extern "system" fn on_rename(info: *const CF_CALLBACK_INFO, params: *const CF_CALLBACK_PARAMETERS) {
    let root = unsafe { root_of(info) };
    let request = Request::of(unsafe { &*info });
    let identity = unsafe { identity_of(&*info) };
    let rename = unsafe { (*params).Anonymous.Rename };
    let target = unsafe { full_path((*info).VolumeDosName, rename.TargetPath) };
    let in_scope = (rename.Flags & CF_CALLBACK_RENAME_FLAG_TARGET_IN_SCOPE).0 != 0;
    std::thread::spawn(move || {
        let status = match rename_item(&root, &identity, &target, in_scope) {
            Ok(()) => STATUS_SUCCESS,
            Err(e) => {
                log::error!("renaming failed: {e}");
                e.status()
            }
        };
        ack(request, CF_OPERATION_TYPE_ACK_RENAME, status);
    });
}

/// Moves the item in the vault to where Explorer is putting it. Out of the root (the Recycle
/// Bin), or to a name the vault keeps out, it is removed. Already there is fine.
fn rename_item(root: &SyncRoot, identity: &str, target: &Path, in_scope: bool) -> Result<(), Failure> {
    let vault = root.context.get()?;
    let item = match root.resolve(&vault, identity) {
        Ok(item) => item,
        Err(e) if e.is_not_found() => return Ok(()),
        Err(e) => return Err(e),
    };
    let to = if in_scope { root.relative(target) } else { None };
    let Some(to) = to.filter(|t| !t.is_empty()) else {
        log::info!("an item left the location");
        vault.remove(item.path.clone(), true)?;
        root.index.remove_under(&item.path);
        return Ok(());
    };
    let (name, parent) = to.split_last().map(|(n, p)| (n.clone(), p.to_vec())).unwrap_or_default();
    if bunkerli_keep_api::finder_is_excluded(name.clone(), item.is_dir) {
        log::info!("an item was renamed to a name kept out of the vault");
        vault.remove(item.path.clone(), true)?;
        root.index.remove_under(&item.path);
        return Ok(());
    }
    if item.path == to {
        return Ok(());
    }
    log::info!("moving an item");
    vault.move_item(item.path.clone(), parent, name)?;
    root.index.move_under(&item.path, &to);
    Ok(())
}
