//! The file system the engine reads and writes through. On `wasm32` there is none, so it is a
//! flat in-memory one that the host fills (picked files) and empties (files the engine wrote
//! for it to read back); see [crate::web].

#[cfg(not(target_arch = "wasm32"))]
pub use std::fs::{File, create_dir_all, metadata, read, remove_file, rename, write};

#[cfg(target_arch = "wasm32")]
pub use mem::*;

pub fn exists(path: &std::path::Path) -> bool {
    metadata(path).is_ok()
}

#[cfg(target_arch = "wasm32")]
mod mem {
    use std::collections::BTreeMap;
    use std::io::{self, Read, Seek, SeekFrom, Write};
    use std::path::Path;
    use std::sync::{Arc, Mutex, OnceLock};

    fn files() -> &'static Mutex<BTreeMap<String, Arc<Vec<u8>>>> {
        static FILES: OnceLock<Mutex<BTreeMap<String, Arc<Vec<u8>>>>> = OnceLock::new();
        FILES.get_or_init(Mutex::default)
    }

    fn key(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    fn missing(path: &Path) -> io::Error {
        io::Error::new(io::ErrorKind::NotFound, format!("{} does not exist", path.display()))
    }

    pub fn put(path: &str, bytes: Vec<u8>) {
        files().lock().unwrap().insert(path.to_owned(), Arc::new(bytes));
        crate::web::changed(path, false);
    }

    pub fn take(path: &str) -> Option<Arc<Vec<u8>>> {
        files().lock().unwrap().get(path).cloned()
    }

    pub fn delete(path: &str) {
        if files().lock().unwrap().remove(path).is_some() {
            crate::web::changed(path, true);
        }
    }

    pub fn delete_under(prefix: &str) {
        let doomed: Vec<String> = files().lock().unwrap().keys().filter(|k| k.starts_with(prefix)).cloned().collect();
        for path in doomed {
            delete(&path);
        }
    }

    pub fn list(prefix: &str) -> Vec<(String, u64)> {
        files().lock().unwrap().iter().filter(|(k, _)| k.starts_with(prefix)).map(|(k, v)| (k.clone(), v.len() as u64)).collect()
    }

    pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
        let path = path.as_ref();
        take(&key(path)).map(|bytes| bytes.as_ref().clone()).ok_or_else(|| missing(path))
    }

    pub fn write(path: impl AsRef<Path>, contents: impl AsRef<[u8]>) -> io::Result<()> {
        put(&key(path.as_ref()), contents.as_ref().to_vec());
        Ok(())
    }

    pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
        let (from, to) = (from.as_ref(), to.as_ref());
        let bytes = files().lock().unwrap().remove(&key(from)).ok_or_else(|| missing(from))?;
        crate::web::changed(&key(from), true);
        files().lock().unwrap().insert(key(to), bytes);
        crate::web::changed(&key(to), false);
        Ok(())
    }

    pub fn remove_file(path: impl AsRef<Path>) -> io::Result<()> {
        let path = path.as_ref();
        if files().lock().unwrap().contains_key(&key(path)) {
            delete(&key(path));
            Ok(())
        } else {
            Err(missing(path))
        }
    }

    pub fn create_dir_all(_path: impl AsRef<Path>) -> io::Result<()> {
        Ok(())
    }

    pub struct Metadata {
        len: u64,
    }

    impl Metadata {
        pub fn len(&self) -> u64 {
            self.len
        }

        pub fn is_empty(&self) -> bool {
            self.len == 0
        }
    }

    pub fn metadata(path: impl AsRef<Path>) -> io::Result<Metadata> {
        let path = path.as_ref();
        take(&key(path)).map(|bytes| Metadata { len: bytes.len() as u64 }).ok_or_else(|| missing(path))
    }

    pub struct File {
        path: String,
        data: Arc<Vec<u8>>,
        pos: u64,
        writable: bool,
        dirty: bool,
    }

    impl File {
        pub fn open(path: impl AsRef<Path>) -> io::Result<File> {
            let path = path.as_ref();
            let data = take(&key(path)).ok_or_else(|| missing(path))?;
            Ok(File { path: key(path), data, pos: 0, writable: false, dirty: false })
        }

        pub fn create(path: impl AsRef<Path>) -> io::Result<File> {
            let path = key(path.as_ref());
            Ok(File { path, data: Arc::new(Vec::new()), pos: 0, writable: true, dirty: true })
        }

        pub fn metadata(&self) -> io::Result<Metadata> {
            Ok(Metadata { len: self.data.len() as u64 })
        }

        pub fn sync_all(&self) -> io::Result<()> {
            Ok(())
        }

        fn commit(&mut self) {
            if self.writable && self.dirty {
                self.dirty = false;
                put(&self.path, self.data.as_ref().clone());
            }
        }
    }

    impl Read for File {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let start = (self.pos as usize).min(self.data.len());
            let n = buf.len().min(self.data.len() - start);
            buf[..n].copy_from_slice(&self.data[start..start + n]);
            self.pos += n as u64;
            Ok(n)
        }
    }

    impl Seek for File {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
            let next = match to {
                SeekFrom::Start(n) => n as i64,
                SeekFrom::End(n) => self.data.len() as i64 + n,
                SeekFrom::Current(n) => self.pos as i64 + n,
            };
            if next < 0 {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "seek before the start"));
            }
            self.pos = next as u64;
            Ok(self.pos)
        }
    }

    impl Write for File {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if !self.writable {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, "not open for writing"));
            }
            let data = Arc::make_mut(&mut self.data);
            let at = self.pos as usize;
            if data.len() < at {
                data.resize(at, 0);
            }
            let overlap = (data.len() - at).min(buf.len());
            data[at..at + overlap].copy_from_slice(&buf[..overlap]);
            data.extend_from_slice(&buf[overlap..]);
            self.pos += buf.len() as u64;
            self.dirty = true;
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            self.commit();
            Ok(())
        }
    }

    impl Drop for File {
        fn drop(&mut self) {
            self.commit();
        }
    }
}
