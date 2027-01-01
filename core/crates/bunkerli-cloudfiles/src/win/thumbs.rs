//! Thumbnails in Explorer without downloading the files: Explorer loads the thumbnail handler
//! (`bunkerli_files_thumbs.dll`, its own crate) for items of the roots, and the handler asks this
//! process over a pipe for the thumbnail Keep or Photos made (`FinderVault::thumbnails`). A file
//! without one gets the system's icon.

use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::io::FromRawHandle;
use std::path::PathBuf;
use std::sync::Arc;

use bunkerli_keep_api::{FinderThumbnailKey, WorkTicket};
use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, GetLastError, HLOCAL, INVALID_HANDLE_VALUE, LocalFree};
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_SZ, RegSetKeyValueW};
use windows::core::HSTRING;

use super::Provider;
use super::disk;
use super::ids::wide;
use super::storage;

/// The handler's class (`bunkerli-cloudfiles-thumbs`, `CLSID`).
pub const CLSID: &str = "{6E0F3A71-2C94-4B8D-A5E3-91F27C4D0B68}";

/// The pipe of this Windows session (`bunkerli-cloudfiles-thumbs` derives the same name).
fn pipe_name() -> String {
    let mut session = 0u32;
    let _ = unsafe { windows::Win32::System::RemoteDesktop::ProcessIdToSessionId(std::process::id(), &mut session) };
    format!("\\\\.\\pipe\\com.bunkerli.files.thumbs.{session}")
}

fn set_value(root: windows::Win32::System::Registry::HKEY, key: &str, name: Option<&str>, value: &str) -> bool {
    let data = wide(value);
    let name = name.map(wide);
    let status = unsafe {
        RegSetKeyValueW(
            root,
            &HSTRING::from(key),
            name.as_ref().map(|n| windows::core::PCWSTR(n.as_ptr())).unwrap_or(windows::core::PCWSTR::null()),
            REG_SZ.0,
            Some(data.as_ptr() as _),
            (data.len() * 2) as u32,
        )
    };
    status.is_ok()
}

fn handler_dll() -> PathBuf {
    std::env::current_exe().unwrap_or_default().with_file_name("bunkerli_files_thumbs.dll")
}

/// Registers the handler's class for this user (the MSIX package declares it in its manifest).
pub fn register_handler() {
    if storage::packaged() {
        return;
    }
    let key = format!("Software\\Classes\\CLSID\\{CLSID}");
    let server = format!("{key}\\InprocServer32");
    let ok = set_value(HKEY_CURRENT_USER, &key, None, "Bunkerli thumbnails")
        && set_value(HKEY_CURRENT_USER, &server, None, &handler_dll().to_string_lossy())
        && set_value(HKEY_CURRENT_USER, &server, Some("ThreadingModel"), "Apartment");
    if !ok {
        log::warn!("could not register the thumbnail handler");
    }
}

pub fn unregister_handler() {
    if storage::packaged() {
        return;
    }
    let key = wide(&format!("Software\\Classes\\CLSID\\{CLSID}"));
    let _ = unsafe { windows::Win32::System::Registry::RegDeleteTreeW(HKEY_CURRENT_USER, windows::core::PCWSTR(key.as_ptr())) };
}

/// Names the handler on the root's registration, where Explorer looks for it.
pub fn attach_to_root(root_id: &str) {
    if storage::packaged() {
        return;
    }
    let key = format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\SyncRootManager\\{root_id}");
    if !set_value(HKEY_LOCAL_MACHINE, &key, Some("ThumbnailProvider"), CLSID) {
        log::warn!("could not attach the thumbnail handler to the location");
    }
}

/// Answers the handler: a UTF-8 path (its length first, 4 bytes little-endian) in, the JPEG
/// (its length first, 0 for none) out. Only this user may connect.
pub fn serve(provider: Arc<Provider>) {
    std::thread::spawn(move || {
        let name = HSTRING::from(pipe_name());
        let sddl = HSTRING::from(format!("D:P(A;;GA;;;{})", super::root::user_sid()));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        if unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(&sddl, SDDL_REVISION_1, &mut descriptor, None) }.is_err() {
            log::error!("thumbnails: no security descriptor");
            return;
        }
        let attributes = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        };
        loop {
            let pipe = unsafe {
                CreateNamedPipeW(
                    &name,
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                    PIPE_UNLIMITED_INSTANCES,
                    1 << 16,
                    1 << 12,
                    0,
                    Some(&attributes),
                )
            };
            if pipe == INVALID_HANDLE_VALUE {
                log::error!("thumbnails: no pipe");
                break;
            }
            let connected = unsafe { ConnectNamedPipe(pipe, None) }.is_ok() || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
            let file = unsafe { File::from_raw_handle(pipe.0) };
            if !connected {
                continue;
            }
            let provider = provider.clone();
            std::thread::spawn(move || answer(&provider, file));
        }
        unsafe {
            let _ = LocalFree(Some(HLOCAL(descriptor.0)));
        }
    });
}

fn answer(provider: &Provider, mut pipe: File) {
    let mut len = [0u8; 4];
    if pipe.read_exact(&mut len).is_err() {
        return;
    }
    let len = u32::from_le_bytes(len) as usize;
    if len > 1 << 15 {
        return;
    }
    let mut path = vec![0u8; len];
    if pipe.read_exact(&mut path).is_err() {
        return;
    }
    let path = PathBuf::from(String::from_utf8_lossy(&path).into_owned());
    let jpeg = thumbnail(provider, &path).unwrap_or_default();
    let _ = pipe.write_all(&(jpeg.len() as u32).to_le_bytes());
    let _ = pipe.write_all(&jpeg);
}

fn thumbnail(provider: &Provider, path: &std::path::Path) -> Option<Vec<u8>> {
    let root = provider.root_for(path)?;
    let info = disk::info(path)?;
    let vault = root.context.get().ok()?;
    let item = root.resolve(&vault, &info.identity).ok()?;
    let id = item.id.clone().filter(|_| !item.is_dir)?;
    let thumbs = vault.thumbnails(vec![FinderThumbnailKey { path: item.path, id }], WorkTicket::new()).ok()?;
    thumbs.into_iter().next().flatten()
}
