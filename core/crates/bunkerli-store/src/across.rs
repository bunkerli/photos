//! Telling the other processes on one store (Photos, Keep, the File Provider extension) that it
//! changed, so their subscriptions hear of it at once instead of only when they next write. On
//! Apple platforms a commit posts a Darwin notification named after the store's file; each process
//! waits on that name and reads the change log ([Store::catch_up]) when it fires. On Windows,
//! Linux and Android a commit rewrites `<store file>.changed` beside the store and each process
//! watches the folder for it (directory change notifications, inotify).

use crate::store::Store;

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod darwin {
    use std::ffi::{CString, c_char, c_int};
    use std::sync::Arc;

    use crate::store::Store;

    unsafe extern "C" {
        fn notify_post(name: *const c_char) -> u32;
        fn notify_register_file_descriptor(name: *const c_char, notify_fd: *mut c_int, flags: c_int, out_token: *mut c_int) -> u32;
        fn notify_cancel(token: c_int) -> u32;
    }

    /// The name both processes derive from the store's file, wherever each sees the folder from.
    fn name_for(store: &Store) -> CString {
        let path = std::fs::canonicalize(store.path()).unwrap_or_else(|_| store.path().to_path_buf());
        let digest = path.to_string_lossy().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3));
        CString::new(format!("com.bunkerli.store.{digest:016x}")).unwrap()
    }

    pub fn watch(store: &Store) {
        let name = name_for(store);
        let mut fd: c_int = -1;
        let mut token: c_int = 0;
        if unsafe { notify_register_file_descriptor(name.as_ptr(), &mut fd, 0, &mut token) } != 0 {
            log::warn!("could not listen for other processes' changes to the store");
            return;
        }
        let posted = Arc::new(name);
        let post = posted.clone();
        store.on_commit_signal(move || unsafe {
            notify_post(post.as_ptr());
        });
        let weak = store.downgrade();
        let wake = posted.clone();
        store.on_close(move || unsafe {
            notify_post(wake.as_ptr());
        });
        std::thread::Builder::new()
            .name("bunkerli-store-watch".into())
            .spawn(move || {
                let mut buf = [0u8; 4];
                loop {
                    let n = unsafe { libc_read(fd, buf.as_mut_ptr(), buf.len()) };
                    let Some(store) = weak.upgrade() else { break };
                    if n <= 0 {
                        break;
                    }
                    if let Err(e) = store.catch_up() {
                        log::warn!("reading other processes' changes failed: {e}");
                    }
                }
                unsafe {
                    notify_cancel(token);
                }
            })
            .ok();
    }

    unsafe extern "C" {
        #[link_name = "read"]
        fn libc_read(fd: c_int, buf: *mut u8, count: usize) -> isize;
    }
}

#[cfg(any(windows, target_os = "linux", target_os = "android"))]
mod signal_file {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use crate::store::{Store, WeakStore};

    fn signal_path(store: &Store) -> PathBuf {
        let name = store.path().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        store.path().with_file_name(format!("{name}.changed"))
    }

    fn post(path: &Path) {
        let _ = std::fs::write(path, [1u8]);
    }

    pub fn watch(store: &Store) {
        let path = Arc::new(signal_path(store));
        let Some(dir) = path.parent().map(Path::to_path_buf) else { return };
        let Some(name) = path.file_name().map(|n| n.to_os_string()) else { return };
        let Some(watcher) = super::os::Watcher::new(&dir) else {
            log::warn!("could not listen for other processes' changes to the store");
            return;
        };
        let post_path = path.clone();
        store.on_commit_signal(move || post(&post_path));
        let wake = path.clone();
        store.on_close(move || post(&wake));
        let weak = store.downgrade();
        std::thread::Builder::new()
            .name("bunkerli-store-watch".into())
            .spawn(move || run(watcher, weak, name))
            .ok();
    }

    fn run(mut watcher: super::os::Watcher, weak: WeakStore, name: std::ffi::OsString) {
        loop {
            let Some(names) = watcher.next() else { break };
            let Some(store) = weak.upgrade() else { break };
            if names.iter().any(|n| *n == name) {
                if let Err(e) = store.catch_up() {
                    log::warn!("reading other processes' changes failed: {e}");
                }
            }
        }
    }
}

#[cfg(windows)]
mod os {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::Path;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
        FILE_NOTIFY_CHANGE_SIZE, FILE_NOTIFY_INFORMATION, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        ReadDirectoryChangesW,
    };

    pub struct Watcher {
        dir: HANDLE,
        buf: Vec<u32>,
    }

    unsafe impl Send for Watcher {}

    impl Watcher {
        pub fn new(dir: &Path) -> Option<Watcher> {
            let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
            let handle = unsafe {
                CreateFileW(
                    wide.as_ptr(),
                    FILE_LIST_DIRECTORY,
                    FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_BACKUP_SEMANTICS,
                    std::ptr::null_mut(),
                )
            };
            if handle == INVALID_HANDLE_VALUE {
                return None;
            }
            Some(Watcher { dir: handle, buf: vec![0u32; 4096] })
        }

        /// The names of the files that changed next, or none once the folder can't be watched.
        pub fn next(&mut self) -> Option<Vec<OsString>> {
            let mut returned = 0u32;
            let ok = unsafe {
                ReadDirectoryChangesW(
                    self.dir,
                    self.buf.as_mut_ptr().cast(),
                    (self.buf.len() * 4) as u32,
                    0,
                    FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_FILE_NAME,
                    &mut returned,
                    std::ptr::null_mut(),
                    None,
                )
            };
            if ok == 0 {
                return None;
            }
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
                names.push(OsString::from_wide(name));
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
            unsafe { CloseHandle(self.dir) };
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
mod os {
    use std::ffi::{CString, OsString};
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    use std::path::Path;

    pub struct Watcher {
        fd: libc::c_int,
        buf: Vec<u8>,
    }

    impl Watcher {
        pub fn new(dir: &Path) -> Option<Watcher> {
            let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC) };
            if fd < 0 {
                return None;
            }
            let path = CString::new(dir.as_os_str().as_bytes()).ok()?;
            if unsafe { libc::inotify_add_watch(fd, path.as_ptr(), libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO) } < 0 {
                unsafe { libc::close(fd) };
                return None;
            }
            Some(Watcher { fd, buf: vec![0u8; 4096] })
        }

        /// The names of the files that changed next, or none once the folder can't be watched.
        pub fn next(&mut self) -> Option<Vec<OsString>> {
            let n = loop {
                let n = unsafe { libc::read(self.fd, self.buf.as_mut_ptr().cast(), self.buf.len()) };
                if n < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
                    continue;
                }
                break n;
            };
            if n <= 0 {
                return None;
            }
            let mut names = Vec::new();
            let header = std::mem::size_of::<libc::inotify_event>();
            let mut offset = 0usize;
            while offset + header <= n as usize {
                let event = unsafe { std::ptr::read_unaligned(self.buf.as_ptr().add(offset) as *const libc::inotify_event) };
                let start = offset + header;
                let end = start + event.len as usize;
                let raw = &self.buf[start..end.min(n as usize)];
                let raw = &raw[..raw.iter().position(|b| *b == 0).unwrap_or(raw.len())];
                names.push(OsString::from_vec(raw.to_vec()));
                offset = end;
            }
            Some(names)
        }
    }

    impl Drop for Watcher {
        fn drop(&mut self) {
            unsafe { libc::close(self.fd) };
        }
    }
}

/// Wakes this process when another commits to `store`, and the others when this one does.
pub fn watch_other_processes(store: &Store) {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    darwin::watch(store);
    #[cfg(any(windows, target_os = "linux", target_os = "android"))]
    signal_file::watch(store);
    #[cfg(not(any(target_os = "macos", target_os = "ios", windows, target_os = "linux", target_os = "android")))]
    let _ = store;
}
