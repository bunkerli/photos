//! Placeholders on disk: making, reading and changing them.

use std::path::Path;

use bunkerli_keep_api::FinderItemInfo;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::CloudFilters::*;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_TAG_INFO, FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_WRITE_ATTRIBUTES, FileAttributeTagInfo, FileBasicInfo, GetFileInformationByHandleEx,
    OPEN_EXISTING, WRITE_DAC,
};
use windows::core::{HSTRING, PCWSTR};

use super::ids::{filetime, identity, wide};

/// An open file or folder, closed when dropped.
pub struct Handle(pub HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Opens `path` to read its state, or with `write` to change its placeholder.
pub fn open(path: &Path, write: bool) -> windows::core::Result<Handle> {
    let access = if write { FILE_READ_ATTRIBUTES.0 | FILE_WRITE_ATTRIBUTES.0 | WRITE_DAC.0 } else { FILE_READ_ATTRIBUTES.0 };
    let handle = unsafe {
        CreateFileW(
            &HSTRING::from(path.as_os_str()),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    }?;
    Ok(Handle(handle))
}

/// What the system says of `path`: a placeholder or not, whether its content is all on disk.
pub fn state(path: &Path) -> Option<CF_PLACEHOLDER_STATE> {
    let h = open(path, false).ok()?;
    let mut tag = FILE_ATTRIBUTE_TAG_INFO::default();
    unsafe { GetFileInformationByHandleEx(h.0, FileAttributeTagInfo, &mut tag as *mut _ as _, std::mem::size_of_val(&tag) as u32) }.ok()?;
    Some(unsafe { CfGetPlaceholderStateFromAttributeTag(tag.FileAttributes, tag.ReparseTag) })
}

pub fn is_placeholder(state: CF_PLACEHOLDER_STATE) -> bool {
    (state & CF_PLACEHOLDER_STATE_PLACEHOLDER).0 != 0
}

/// A placeholder folder whose entries have not been listed yet, or a file not wholly on disk.
pub fn is_partial(state: CF_PLACEHOLDER_STATE) -> bool {
    (state & CF_PLACEHOLDER_STATE_PARTIAL).0 != 0 || (state & CF_PLACEHOLDER_STATE_PARTIALLY_ON_DISK).0 != 0
}

pub fn basic(path: &Path) -> Option<FILE_BASIC_INFO> {
    let h = open(path, false).ok()?;
    let mut info = FILE_BASIC_INFO::default();
    unsafe { GetFileInformationByHandleEx(h.0, FileBasicInfo, &mut info as *mut _ as _, std::mem::size_of_val(&info) as u32) }.ok()?;
    Some(info)
}

pub fn last_write(path: &Path) -> i64 {
    basic(path).map(|b| b.LastWriteTime).unwrap_or(0)
}

/// A placeholder's pin state and identity.
pub struct Info {
    pub pin: CF_PIN_STATE,
    pub identity: String,
}

pub fn info(path: &Path) -> Option<Info> {
    let h = open(path, false).ok()?;
    let mut buf = vec![0u8; std::mem::size_of::<CF_PLACEHOLDER_BASIC_INFO>() + 4096];
    let mut returned = 0u32;
    unsafe { CfGetPlaceholderInfo(h.0, CF_PLACEHOLDER_INFO_BASIC, buf.as_mut_ptr() as _, buf.len() as u32, Some(&mut returned)) }.ok()?;
    let basic = unsafe { &*(buf.as_ptr() as *const CF_PLACEHOLDER_BASIC_INFO) };
    let identity = unsafe { std::slice::from_raw_parts(basic.FileIdentity.as_ptr(), basic.FileIdentityLength as usize) };
    Some(Info { pin: basic.PinState, identity: String::from_utf8_lossy(identity).into_owned() })
}

/// The metadata the system shows for `item`: its dates (none left as the system sets them) and size.
pub fn metadata(item: &FinderItemInfo) -> CF_FS_METADATA {
    let modified = filetime(item.modified);
    let created = filetime(item.created.or(item.modified));
    let mut m = CF_FS_METADATA::default();
    m.BasicInfo.CreationTime = created;
    m.BasicInfo.LastWriteTime = modified;
    m.BasicInfo.ChangeTime = modified;
    m.BasicInfo.LastAccessTime = modified;
    m.BasicInfo.FileAttributes = if item.is_dir { FILE_ATTRIBUTE_DIRECTORY.0 } else { FILE_ATTRIBUTE_NORMAL.0 };
    m.FileSize = if item.is_dir { 0 } else { item.size.unwrap_or(0) };
    m
}

pub fn item_identity(item: &FinderItemInfo) -> String {
    identity(item.id.as_deref(), &item.path)
}

/// Placeholders for `items` in the folder `dir`, as one call; an entry already there is left.
pub fn create(dir: &Path, items: &[FinderItemInfo]) -> windows::core::Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    let names: Vec<Vec<u16>> = items.iter().map(|i| wide(i.path.last().map(String::as_str).unwrap_or(""))).collect();
    let identities: Vec<String> = items.iter().map(item_identity).collect();
    let mut infos: Vec<CF_PLACEHOLDER_CREATE_INFO> = items
        .iter()
        .enumerate()
        .map(|(n, item)| CF_PLACEHOLDER_CREATE_INFO {
            RelativeFileName: PCWSTR(names[n].as_ptr()),
            FsMetadata: metadata(item),
            FileIdentity: identities[n].as_ptr() as _,
            FileIdentityLength: identities[n].len() as u32,
            Flags: if item.status.is_none() { CF_PLACEHOLDER_CREATE_FLAG_MARK_IN_SYNC } else { CF_PLACEHOLDER_CREATE_FLAG_NONE },
            ..Default::default()
        })
        .collect();
    unsafe { CfCreatePlaceholders(&HSTRING::from(dir.as_os_str()), &mut infos, CF_CREATE_FLAG_NONE, None) }
}

/// Makes a file or folder made in Explorer a placeholder of `item`; a folder counts as listed.
pub fn convert(path: &Path, item: &FinderItemInfo) -> windows::core::Result<()> {
    let h = open(path, true)?;
    let id = item_identity(item);
    let flags = if item.status.is_none() { CF_CONVERT_FLAG_MARK_IN_SYNC } else { CF_CONVERT_FLAG_NONE };
    unsafe { CfConvertToPlaceholder(h.0, Some(id.as_ptr() as _), id.len() as u32, flags, None, None) }
}

/// New metadata and identity for the placeholder at `path`; with `dehydrate`, its content is
/// dropped so the next read fetches the new one.
pub fn update(path: &Path, item: &FinderItemInfo, dehydrate: bool) -> windows::core::Result<()> {
    let h = open(path, true)?;
    let id = item_identity(item);
    let meta = metadata(item);
    let mut flags = if item.status.is_none() { CF_UPDATE_FLAG_MARK_IN_SYNC } else { CF_UPDATE_FLAG_CLEAR_IN_SYNC };
    if dehydrate && !item.is_dir {
        flags |= CF_UPDATE_FLAG_DEHYDRATE;
    }
    unsafe { CfUpdatePlaceholder(h.0, Some(&meta), Some(id.as_ptr() as _), id.len() as u32, None, flags, None, None) }
}

/// Only the identity of the placeholder at `path` changes (an edit kept as a conflicted copy).
pub fn set_identity(path: &Path, item: &FinderItemInfo) -> windows::core::Result<()> {
    let h = open(path, true)?;
    let id = item_identity(item);
    unsafe { CfUpdatePlaceholder(h.0, None, Some(id.as_ptr() as _), id.len() as u32, None, CF_UPDATE_FLAG_NONE, None, None) }
}

/// Shows the item as on the server or still uploading.
pub fn set_in_sync(path: &Path, in_sync: bool) -> windows::core::Result<()> {
    let h = open(path, true)?;
    let state = if in_sync { CF_IN_SYNC_STATE_IN_SYNC } else { CF_IN_SYNC_STATE_NOT_IN_SYNC };
    unsafe { CfSetInSyncState(h.0, state, CF_SET_IN_SYNC_FLAG_NONE, None) }
}

pub fn set_pin(path: &Path, pin: CF_PIN_STATE) -> windows::core::Result<()> {
    let h = open(path, true)?;
    let flags = if path.is_dir() { CF_SET_PIN_FLAG_RECURSE } else { CF_SET_PIN_FLAG_NONE };
    unsafe { CfSetPinState(h.0, pin, flags, None) }
}

/// Fetches the content of the file at `path` (the fetch comes back to this provider).
pub fn hydrate(path: &Path) -> windows::core::Result<()> {
    let h = open(path, false)?;
    unsafe { CfHydratePlaceholder(h.0, 0, -1, CF_HYDRATE_FLAG_NONE, None) }
}

pub fn dehydrate(path: &Path) -> windows::core::Result<()> {
    let h = open(path, true)?;
    unsafe { CfDehydratePlaceholder(h.0, 0, -1, CF_DEHYDRATE_FLAG_NONE, None) }
}

/// Every file at or under `path`, listing folders as it goes (each listing comes back to this
/// provider as a request for its entries).
pub fn files_under(path: &Path) -> Vec<std::path::PathBuf> {
    if !path.is_dir() {
        return vec![path.to_path_buf()];
    }
    let mut out = Vec::new();
    let mut todo = vec![path.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                todo.push(p);
            } else {
                out.push(p);
            }
        }
    }
    out
}
