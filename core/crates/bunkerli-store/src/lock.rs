#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::fs::{File, OpenOptions};
    use std::path::{Path, PathBuf};

    use crate::Result;

    /// Advisory locks for the work only one process should do at a time (sync, mirror, indexing),
    /// one per kind. The operating system releases a lock when its holder exits or crashes.
    #[derive(Clone)]
    pub struct VaultLock {
        dir: PathBuf,
    }

    pub struct LockGuard {
        _file: File,
    }

    impl VaultLock {
        pub fn new(vault_dir: &Path) -> Result<VaultLock> {
            let dir = vault_dir.join("locks");
            std::fs::create_dir_all(&dir)?;
            Ok(VaultLock { dir })
        }

        /// The lock for `kind`, or `None` if another process holds it.
        pub fn try_acquire(&self, kind: &str) -> Result<Option<LockGuard>> {
            let file = OpenOptions::new().create(true).truncate(false).write(true).open(self.dir.join(format!("{kind}.lock")))?;
            Ok(if try_lock_file(&file)? { Some(LockGuard { _file: file }) } else { None })
        }

        /// The lock for `kind`, waiting (blocking the thread) until its holder lets go.
        pub fn acquire(&self, kind: &str) -> Result<LockGuard> {
            let file = OpenOptions::new().create(true).truncate(false).write(true).open(self.dir.join(format!("{kind}.lock")))?;
            lock_file(&file)?;
            Ok(LockGuard { _file: file })
        }
    }

    #[cfg(not(target_os = "android"))]
    fn try_lock_file(file: &File) -> std::io::Result<bool> {
        match file.try_lock() {
            Ok(()) => Ok(true),
            Err(std::fs::TryLockError::WouldBlock) => Ok(false),
            Err(std::fs::TryLockError::Error(e)) => Err(e),
        }
    }

    #[cfg(not(target_os = "android"))]
    fn lock_file(file: &File) -> std::io::Result<()> {
        file.lock()
    }

    // std's File::lock is not implemented for Android; bionic has flock.
    #[cfg(target_os = "android")]
    fn flock(file: &File, op: libc::c_int) -> std::io::Result<bool> {
        use std::os::fd::AsRawFd;
        loop {
            if unsafe { libc::flock(file.as_raw_fd(), op) } == 0 {
                return Ok(true);
            }
            let e = std::io::Error::last_os_error();
            match e.raw_os_error() {
                Some(libc::EINTR) => continue,
                Some(libc::EWOULDBLOCK) => return Ok(false),
                _ => return Err(e),
            }
        }
    }

    #[cfg(target_os = "android")]
    fn try_lock_file(file: &File) -> std::io::Result<bool> {
        flock(file, libc::LOCK_EX | libc::LOCK_NB)
    }

    #[cfg(target_os = "android")]
    fn lock_file(file: &File) -> std::io::Result<()> {
        flock(file, libc::LOCK_EX).map(|_| ())
    }
}
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(target_arch = "wasm32")]
mod web {
    use std::path::Path;

    use crate::Result;

    /// One tab owns the vault at a time (the page elects it with a Web Lock), so these never wait.
    #[derive(Clone)]
    pub struct VaultLock;

    pub struct LockGuard;

    impl VaultLock {
        pub fn new(_vault_dir: &Path) -> Result<VaultLock> {
            Ok(VaultLock)
        }

        pub fn try_acquire(&self, _kind: &str) -> Result<Option<LockGuard>> {
            Ok(Some(LockGuard))
        }

        pub fn acquire(&self, _kind: &str) -> Result<LockGuard> {
            Ok(LockGuard)
        }
    }
}
#[cfg(target_arch = "wasm32")]
pub use web::*;
