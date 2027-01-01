use std::os::windows::ffi::OsStringExt;
use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE, FILE_NOTIFY_CHANGE_ATTRIBUTES, FILE_NOTIFY_CHANGE_DIR_NAME,
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FILE_NOTIFY_INFORMATION, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING, ReadDirectoryChangesW,
};
use windows::core::HSTRING;

/// What changes in a folder (and, with `subtree`, below it), by path relative to it.
pub struct Watcher {
    dir: HANDLE,
    subtree: bool,
    buf: Vec<u32>,
}

unsafe impl Send for Watcher {}

impl Watcher {
    pub fn new(dir: &Path, subtree: bool) -> Option<Watcher> {
        let handle = unsafe {
            CreateFileW(
                &HSTRING::from(dir.as_os_str()),
                FILE_LIST_DIRECTORY.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                None,
            )
        }
        .ok()?;
        Some(Watcher { dir: handle, subtree, buf: vec![0u32; 16384] })
    }

    /// The next changes, or none once the folder can't be watched. An empty list means more
    /// changed than could be told (look at everything).
    pub fn next(&mut self) -> Option<Vec<String>> {
        let filter: FILE_NOTIFY_CHANGE = FILE_NOTIFY_CHANGE_FILE_NAME
            | FILE_NOTIFY_CHANGE_DIR_NAME
            | FILE_NOTIFY_CHANGE_LAST_WRITE
            | FILE_NOTIFY_CHANGE_SIZE
            | FILE_NOTIFY_CHANGE_ATTRIBUTES;
        let mut returned = 0u32;
        unsafe { ReadDirectoryChangesW(self.dir, self.buf.as_mut_ptr().cast(), (self.buf.len() * 4) as u32, self.subtree, filter, Some(&mut returned), None, None) }
            .ok()?;
        let mut names = Vec::new();
        if returned == 0 {
            return Some(names);
        }
        let base = self.buf.as_ptr().cast::<u8>();
        let mut offset = 0usize;
        loop {
            let info = unsafe { &*(base.add(offset) as *const FILE_NOTIFY_INFORMATION) };
            let len = info.FileNameLength as usize / 2;
            let name = unsafe { std::slice::from_raw_parts(info.FileName.as_ptr(), len) };
            names.push(std::ffi::OsString::from_wide(name).to_string_lossy().into_owned());
            if info.NextEntryOffset == 0 {
                break;
            }
            offset += info.NextEntryOffset as usize;
        }
        Some(names)
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.dir);
        }
    }
}
