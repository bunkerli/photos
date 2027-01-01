//! Content-addressed blob storage, one namespace per vault.
//!
//! Loose blobs are files under `<BlobRoot>/<vault>/blobs/<h[0:2]>/<h[2:4]>/<hash>`; small blobs that
//! arrive in a batch go into packs (`<BlobRoot>/<vault>/packs/<h[0:2]>/<pack hash>`) or are staged in
//! the vault's index until they fill one. The index ([`crate::pack_index`]) says where every blob
//! is: packed, staged or loose (which the .NET server did not record). Once a vault's loose blobs
//! have all been recorded (filled by a one-time background walk) a lookup never touches the blob
//! mount; a read that misses still checks the file, and records it if it is there.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail};
use bytes::Bytes;

use crate::pack::{self, BlobBytes};
use crate::pack_index::{Location, PackIndex, PackIndexes, PackRewrite};
use crate::stripes::Stripes;

pub const HEADER_BYTES: usize = 1 + 24 + 32 + 16;
const MAX_CACHED_INDEXES: usize = 256;
const MAX_OPEN_PACKS: usize = 64;
pub const MAX_STAGING_AGE_SECS: i64 = 24 * 60 * 60;

/// Takes and gives back room in an account's storage allowance.
pub trait Quota: Send + Sync {
    fn try_reserve(&self, vault: &str, bytes: i64) -> Result<bool>;
    fn release(&self, vault: &str, bytes: i64) -> Result<()>;
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum WriteResult {
    Created,
    AlreadyExists,
    HashMismatch,
    QuotaExceeded,
}

#[derive(Debug, PartialEq, Eq)]
pub enum BatchResult {
    Stored { stored: usize, deduped: usize },
    HashMismatch,
    QuotaExceeded,
}

pub enum Blob {
    File { file: File, length: u64 },
    Bytes(Vec<u8>),
}

impl Blob {
    pub fn len(&self) -> u64 {
        match self {
            Blob::File { length, .. } => *length,
            Blob::Bytes(b) => b.len() as u64,
        }
    }
}

struct StagedState {
    bytes: i64,
    oldest: Option<i64>,
}

/// A vault's index with what is kept beside it: open pack files, whether every loose blob is
/// recorded, and the staged totals.
struct VaultIndex {
    index: Box<dyn PackIndex>,
    packs: Mutex<HashMap<[u8; 32], Arc<File>>>,
    complete: AtomicBool,
    staged: Mutex<Option<StagedState>>,
    last_used: AtomicU64,
}

/// An upload in progress: the temp file it is written to, beside where it will be named.
pub struct PendingWrite {
    temp: PathBuf,
    target: PathBuf,
    file: File,
    hasher: blake3::Hasher,
    written: u64,
}

impl PendingWrite {
    pub fn append(&mut self, chunk: &[u8]) -> Result<()> {
        self.hasher.update(chunk);
        self.file.write_all(chunk)?;
        self.written += chunk.len() as u64;
        Ok(())
    }
}

impl Drop for PendingWrite {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.temp);
    }
}

pub enum WriteStart {
    Exists,
    New(PendingWrite),
}

pub struct BlobStore {
    blob_root: PathBuf,
    pack_size: i64,
    clock: crate::time::Clock,
    backend: Arc<dyn PackIndexes>,
    indexes: Mutex<HashMap<String, Arc<VaultIndex>>>,
    writers: Stripes,
    backfills: Mutex<HashSet<String>>,
    tick: AtomicU64,
}

impl BlobStore {
    pub fn new(options: &crate::config::StorageOptions, clock: crate::time::Clock, backend: Arc<dyn PackIndexes>) -> Arc<Self> {
        Arc::new(Self {
            blob_root: options.blob_root.clone(),
            pack_size: options.pack_size,
            clock,
            backend,
            indexes: Mutex::new(HashMap::new()),
            writers: Stripes::new(1024),
            backfills: Mutex::new(HashSet::new()),
            tick: AtomicU64::new(0),
        })
    }

    /// The pack size clients should fill a batch to, or -1 when blobs are not packed.
    pub fn pack_size(&self) -> i64 {
        if self.pack_size > 0 { self.pack_size } else { -1 }
    }

    fn packing(&self) -> bool {
        self.pack_size > 0
    }

    pub fn loose_path(&self, vault: &str, hash: &[u8; 32]) -> PathBuf {
        let h = hex::encode(hash);
        self.blob_root.join(vault).join("blobs").join(&h[..2]).join(&h[2..4]).join(&h)
    }

    fn pack_path(&self, vault: &str, pack: &[u8; 32]) -> PathBuf {
        let h = hex::encode(pack);
        self.blob_root.join(vault).join("packs").join(&h[..2]).join(&h)
    }

    fn index(self: &Arc<Self>, vault: &str) -> Result<Arc<VaultIndex>> {
        let tick = self.tick.fetch_add(1, Ordering::Relaxed);
        if let Some(index) = self.indexes.lock().unwrap().get(vault) {
            index.last_used.store(tick, Ordering::Relaxed);
            return Ok(index.clone());
        }

        let opened = self.backend.open(vault)?;
        let complete = opened.loose_indexed()?;
        let index = Arc::new(VaultIndex {
            index: opened,
            packs: Mutex::new(HashMap::new()),
            complete: AtomicBool::new(complete),
            staged: Mutex::new(None),
            last_used: AtomicU64::new(tick),
        });
        let index = {
            let mut indexes = self.indexes.lock().unwrap();
            if indexes.len() >= MAX_CACHED_INDEXES {
                let mut by_age: Vec<(u64, String)> =
                    indexes.iter().map(|(k, v)| (v.last_used.load(Ordering::Relaxed), k.clone())).collect();
                by_age.sort();
                for (_, key) in by_age.into_iter().take(MAX_CACHED_INDEXES / 4) {
                    indexes.remove(&key);
                }
            }
            indexes.entry(vault.to_string()).or_insert(index).clone()
        };
        if !complete {
            self.start_backfill(vault);
        }
        Ok(index)
    }

    /// Records every loose blob of `vault` in its index once, in the background; until it is done,
    /// lookups that miss the index also check the blob mount.
    fn start_backfill(self: &Arc<Self>, vault: &str) {
        if !self.backfills.lock().unwrap().insert(vault.to_string()) {
            return;
        }
        let store = self.clone();
        let vault = vault.to_string();
        std::thread::spawn(move || {
            match store.backfill(&vault) {
                Ok(count) => tracing::info!(vault = %vault, count, "recorded the vault's loose blobs in its index"),
                Err(e) => tracing::error!(vault = %vault, error = %e, "recording the vault's loose blobs failed"),
            }
            store.backfills.lock().unwrap().remove(&vault);
        });
    }

    /// Walks `<BlobRoot>/<vault>/blobs` and records each blob in the index; returns how many it found.
    pub fn backfill(self: &Arc<Self>, vault: &str) -> Result<u64> {
        let index = self.backend.open(vault)?;
        let mut batch: Vec<([u8; 32], i64)> = Vec::new();
        let mut count = 0u64;
        for path in walk_blob_files(&self.blob_root.join(vault).join("blobs"))? {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
            if !crate::formats::is_hash(name) {
                continue;
            }
            let length = fs::metadata(&path)?.len() as i64;
            batch.push((crate::formats::hash_bytes(name), length));
            count += 1;
            if batch.len() >= 1000 {
                index.record_loose(&batch)?;
                batch.clear();
            }
        }
        if !batch.is_empty() {
            index.record_loose(&batch)?;
        }
        index.mark_loose_indexed()?;
        if let Some(index) = self.indexes.lock().unwrap().get(vault) {
            index.complete.store(true, Ordering::Release);
        }
        Ok(count)
    }

    /// Where each of `hashes` the vault has is. Until every loose blob is recorded, a miss also
    /// checks the blob mount and records what it finds.
    fn locate(&self, vault: &str, index: &VaultIndex, hashes: &[[u8; 32]], fetch_staged: bool) -> Result<HashMap<[u8; 32], Location>> {
        let mut found = index.index.locate(hashes, fetch_staged)?;
        if !index.complete.load(Ordering::Acquire) {
            let mut recorded = Vec::new();
            for hash in hashes {
                if !found.contains_key(hash)
                    && let Ok(meta) = fs::metadata(self.loose_path(vault, hash))
                {
                    recorded.push((*hash, meta.len() as i64));
                    found.insert(*hash, Location::Loose);
                }
            }
            if !recorded.is_empty() {
                index.index.record_loose(&recorded)?;
            }
        }
        Ok(found)
    }

    pub fn exists(self: &Arc<Self>, vault: &str, hash: &[u8; 32]) -> Result<bool> {
        let index = self.index(vault)?;
        Ok(!self.locate(vault, &index, std::slice::from_ref(hash), false)?.is_empty())
    }

    /// The subset of `hashes` this vault has.
    pub fn existing(self: &Arc<Self>, vault: &str, hashes: &[[u8; 32]]) -> Result<HashSet<[u8; 32]>> {
        let index = self.index(vault)?;
        Ok(self.locate(vault, &index, hashes, false)?.into_keys().collect())
    }

    fn pack_file(&self, vault: &str, index: &VaultIndex, pack: &[u8; 32]) -> Result<Arc<File>> {
        let mut packs = index.packs.lock().unwrap();
        if let Some(file) = packs.get(pack) {
            return Ok(file.clone());
        }
        if packs.len() >= MAX_OPEN_PACKS {
            packs.clear();
        }
        let file = Arc::new(File::open(self.pack_path(vault, pack)).context("opening pack")?);
        packs.insert(*pack, file.clone());
        Ok(file)
    }

    /// The blob, or None if this vault has none under the hash. A packed or staged blob is checked
    /// against its hash; one that no longer matches is an error.
    pub fn open(self: &Arc<Self>, vault: &str, hash: &[u8; 32]) -> Result<Option<Blob>> {
        let mut blob = None;
        self.open_each(vault, std::slice::from_ref(hash), |_, found| {
            blob = found;
            Ok(true)
        })?;
        Ok(blob)
    }

    /// Hands `each` every one of `hashes` in order, opened as [`BlobStore::open`] would, after one
    /// index lookup for them all; stops early (returning false) when `each` returns false.
    pub fn open_each(
        self: &Arc<Self>,
        vault: &str,
        hashes: &[[u8; 32]],
        mut each: impl FnMut(&[u8; 32], Option<Blob>) -> Result<bool>,
    ) -> Result<bool> {
        let index = self.index(vault)?;
        let mut located = self.locate(vault, &index, hashes, true)?;
        for hash in hashes {
            let blob = self.read_located(vault, &index, hash, located.remove(hash))?;
            if !each(hash, blob)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn read_located(&self, vault: &str, index: &VaultIndex, hash: &[u8; 32], location: Option<Location>) -> Result<Option<Blob>> {
        let location = match location {
            Some(location) => location,
            None => match fs::metadata(self.loose_path(vault, hash)) {
                Ok(meta) => {
                    tracing::warn!(vault = %vault, hash = %hex::encode(hash), "blob file was missing from the index; recorded it");
                    index.index.record_loose(&[(*hash, meta.len() as i64)])?;
                    Location::Loose
                }
                Err(_) => return Ok(None),
            },
        };
        let bytes = match location {
            Location::Loose => {
                return match File::open(self.loose_path(vault, hash)) {
                    Ok(file) => {
                        let length = file.metadata()?.len();
                        Ok(Some(Blob::File { file, length }))
                    }
                    Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
                    Err(e) => Err(e.into()),
                };
            }
            Location::Staged(bytes) => bytes,
            Location::Packed { pack, offset, length } => {
                let file = self.pack_file(vault, index, &pack)?;
                let mut bytes = vec![0u8; length as usize];
                file.read_exact_at(&mut bytes, offset)?;
                bytes
            }
        };
        if blake3::hash(&bytes).as_bytes() != hash {
            tracing::error!(vault = %vault, hash = %hex::encode(hash), "stored blob no longer matches its hash");
            bail!("stored blob {} of vault {vault} no longer matches its hash", hex::encode(hash));
        }
        Ok(Some(Blob::Bytes(bytes)))
    }

    /// The blob's first [`HEADER_BYTES`] bytes, or None if it has none or is shorter.
    #[cfg(test)]
    pub fn header(self: &Arc<Self>, vault: &str, hash: &[u8; 32]) -> Result<Option<Vec<u8>>> {
        Ok(self.headers(vault, std::slice::from_ref(hash))?.pop().flatten())
    }

    /// [`BlobStore::header`] of each of `hashes`, in order, after one index lookup for them all.
    pub fn headers(self: &Arc<Self>, vault: &str, hashes: &[[u8; 32]]) -> Result<Vec<Option<Vec<u8>>>> {
        let index = self.index(vault)?;
        let mut located = self.locate(vault, &index, hashes, true)?;
        hashes.iter().map(|hash| self.header_at(vault, &index, hash, located.remove(hash))).collect()
    }

    fn header_at(&self, vault: &str, index: &VaultIndex, hash: &[u8; 32], location: Option<Location>) -> Result<Option<Vec<u8>>> {
        let location = match location {
            Some(location) => location,
            None if fs::metadata(self.loose_path(vault, hash)).is_ok() => Location::Loose,
            None => return Ok(None),
        };
        let mut header = vec![0u8; HEADER_BYTES];
        match location {
            Location::Loose => {
                let Ok(mut file) = File::open(self.loose_path(vault, hash)) else { return Ok(None) };
                let mut read = 0;
                while read < HEADER_BYTES {
                    let n = file.read(&mut header[read..])?;
                    if n == 0 {
                        return Ok(None);
                    }
                    read += n;
                }
            }
            Location::Staged(bytes) => {
                if bytes.len() < HEADER_BYTES {
                    return Ok(None);
                }
                header.copy_from_slice(&bytes[..HEADER_BYTES]);
            }
            Location::Packed { pack, offset, length } => {
                if (length as usize) < HEADER_BYTES {
                    return Ok(None);
                }
                self.pack_file(vault, index, &pack)?.read_exact_at(&mut header, offset)?;
            }
        }
        Ok(Some(header))
    }

    /// Starts an upload: Exists when the vault has the blob already, else a temp file to write it to.
    pub fn begin_write(self: &Arc<Self>, vault: &str, hash: &[u8; 32]) -> Result<WriteStart> {
        if self.exists(vault, hash)? {
            return Ok(WriteStart::Exists);
        }
        let target = self.loose_path(vault, hash);
        let directory = target.parent().unwrap().to_path_buf();
        let temp = directory.join(format!(".tmp-{}", uuid::Uuid::now_v7().simple()));
        let file = match File::create_new(&temp) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                fs::create_dir_all(&directory)?;
                File::create_new(&temp)?
            }
            Err(e) => return Err(e.into()),
        };
        Ok(WriteStart::New(PendingWrite { temp, target, file, hasher: blake3::Hasher::new(), written: 0 }))
    }

    /// Makes an upload durable and visible under its name once its bytes match the hash and, with a
    /// quota, the vault has room for a blob new to it.
    pub fn finish_write(
        self: &Arc<Self>,
        vault: &str,
        hash: &[u8; 32],
        pending: PendingWrite,
        quota: Option<&dyn Quota>,
    ) -> Result<WriteResult> {
        pending.file.sync_all()?;
        let actual = *pending.hasher.finalize().as_bytes();
        if &actual != hash {
            tracing::warn!(claimed = %hex::encode(hash), actual = %hex::encode(actual), "blob write rejected: hash mismatch");
            return Ok(WriteResult::HashMismatch);
        }
        let length = pending.written as i64;
        if let Some(quota) = quota
            && !quota.try_reserve(vault, length)?
        {
            return Ok(WriteResult::QuotaExceeded);
        }
        if pending.target.exists() {
            if let Some(quota) = quota {
                quota.release(vault, length)?;
            }
        } else if let Err(e) = fs::rename(&pending.temp, &pending.target) {
            if let Some(quota) = quota {
                quota.release(vault, length)?;
            }
            return Err(e.into());
        } else {
            sync_directory(pending.target.parent().unwrap())?;
        }
        self.index(vault)?.index.record_loose(&[(*hash, length)])?;
        tracing::debug!(hash = %hex::encode(hash), bytes = length, "blob written");
        Ok(WriteResult::Created)
    }

    fn write_loose_bytes(self: &Arc<Self>, vault: &str, blob: &BlobBytes) -> Result<()> {
        if let WriteStart::New(mut pending) = self.begin_write(vault, &blob.hash)? {
            pending.append(&blob.bytes)?;
            self.finish_write(vault, &blob.hash, pending, None)?;
        }
        Ok(())
    }

    /// Stores a batch: every blob is checked against its hash first and nothing is kept if one fails;
    /// blobs the vault has are skipped; the new ones are claimed from the quota together. With
    /// packing on, blobs smaller than a pack go to packs, the rest to files.
    pub fn write_batch(self: &Arc<Self>, vault: &str, blobs: Vec<BlobBytes>, quota: Option<&dyn Quota>) -> Result<BatchResult> {
        for blob in &blobs {
            if blake3::hash(&blob.bytes).as_bytes() != &blob.hash {
                tracing::warn!(claimed = %hex::encode(blob.hash), "batch rejected: hash mismatch");
                return Ok(BatchResult::HashMismatch);
            }
        }
        let mut seen = HashSet::new();
        let unique: Vec<BlobBytes> = blobs.into_iter().filter(|b| seen.insert(b.hash)).collect();
        let hashes: Vec<[u8; 32]> = unique.iter().map(|b| b.hash).collect();
        let existing = self.existing(vault, &hashes)?;
        let fresh: Vec<BlobBytes> = unique.iter().filter(|b| !existing.contains(&b.hash)).cloned().collect();
        let bytes: i64 = fresh.iter().map(|b| b.bytes.len() as i64).sum();
        if let Some(quota) = quota
            && !quota.try_reserve(vault, bytes)?
        {
            return Ok(BatchResult::QuotaExceeded);
        }
        let result = (|| -> Result<()> {
            let (packed, loose): (Vec<BlobBytes>, Vec<BlobBytes>) =
                fresh.iter().cloned().partition(|b| self.packing() && (b.bytes.len() as i64) < self.pack_size);
            for blob in &loose {
                self.write_loose_bytes(vault, blob)?;
            }
            self.add_packed(vault, packed)
        })();
        if let Err(e) = result {
            if let Some(quota) = quota {
                // What was stored before the failure stays charged. If that can't be told, all of it does.
                if let Ok(kept) = self.existing(vault, &fresh.iter().map(|b| b.hash).collect::<Vec<_>>()) {
                    let unstored = fresh.iter().filter(|b| !kept.contains(&b.hash) && !self.loose_path(vault, &b.hash).exists());
                    let _ = quota.release(vault, unstored.map(|b| b.bytes.len() as i64).sum());
                }
            }
            return Err(e);
        }
        Ok(BatchResult::Stored { stored: fresh.len(), deduped: unique.len() - fresh.len() })
    }

    fn add_packed(self: &Arc<Self>, vault: &str, blobs: Vec<BlobBytes>) -> Result<()> {
        if blobs.is_empty() {
            return Ok(());
        }
        let _writer = self.writers.lock(vault);
        let index = self.index(vault)?;
        let total: i64 = blobs.iter().map(|b| b.bytes.len() as i64).sum();
        if total >= self.pack_size {
            self.write_pack(vault, &index, &blobs)?;
        } else {
            self.stage(&index, &blobs)?;
        }
        self.seal_if_due(vault, &index)
    }

    fn staged_state<'a>(&self, index: &'a VaultIndex) -> Result<std::sync::MutexGuard<'a, Option<StagedState>>> {
        let mut state = index.staged.lock().unwrap();
        if state.is_none() {
            let (bytes, oldest) = index.index.staged_totals()?;
            *state = Some(StagedState { bytes, oldest });
        }
        Ok(state)
    }

    fn stage(&self, index: &VaultIndex, blobs: &[BlobBytes]) -> Result<()> {
        let now = self.clock.now_secs();
        let added = index.index.stage(blobs, now)?;
        let mut state = self.staged_state(index)?;
        let state = state.as_mut().unwrap();
        state.bytes += added;
        if added > 0 {
            state.oldest = Some(state.oldest.map_or(now, |o| o.min(now)));
        }
        Ok(())
    }

    fn seal_if_due(&self, vault: &str, index: &VaultIndex) -> Result<()> {
        {
            let state = self.staged_state(index)?;
            let state = state.as_ref().unwrap();
            let waited = self.clock.now_secs() - state.oldest.unwrap_or(0);
            if state.bytes == 0 || (state.bytes < self.pack_size && waited < MAX_STAGING_AGE_SECS) {
                return Ok(());
            }
        }
        let staged = index.index.staged()?;
        self.write_pack(vault, index, &staged)?;
        *index.staged.lock().unwrap() = Some(StagedState { bytes: 0, oldest: None });
        Ok(())
    }

    /// Writes one pack of `blobs` and points their rows at it, clearing staged copies. The pack is on
    /// disk before any row names it; a pack already there (the same blobs) is used as it is.
    fn write_pack(&self, vault: &str, index: &VaultIndex, blobs: &[BlobBytes]) -> Result<()> {
        let layout = pack::lay(blobs);
        write_pack_file(&self.pack_path(vault, &layout.name), &layout.pieces)?;
        index.index.record_pack(&layout.name, &layout.records)?;
        tracing::info!(vault = %vault, pack = %hex::encode(layout.name), count = layout.records.len(), bytes = layout.length, "packed blobs");
        Ok(())
    }

    /// Permanently removes those of `hashes` this vault has, loose or packed, and gives their bytes
    /// back to `quota`. Every pack that held one is rewritten without it: the new pack is on disk
    /// before any row names it, rows move in one transaction, and only then is the old file deleted.
    pub fn delete(self: &Arc<Self>, vault: &str, hashes: &[[u8; 32]], quota: Option<&dyn Quota>) -> Result<(usize, i64)> {
        let _writer = self.writers.lock(vault);
        let index = self.index(vault)?;
        let unique: Vec<[u8; 32]> = {
            let mut seen = HashSet::new();
            hashes.iter().copied().filter(|h| seen.insert(*h)).collect()
        };

        let mut count = 0usize;
        let mut bytes = 0i64;
        for hash in &unique {
            let path = self.loose_path(vault, hash);
            if let Ok(meta) = fs::metadata(&path) {
                fs::remove_file(&path)?;
                count += 1;
                bytes += meta.len() as i64;
            }
        }
        index.index.forget_loose(&unique)?;

        let (packed, packed_bytes) = self.remove_packed(vault, &index, &unique)?;
        count += packed;
        bytes += packed_bytes;
        if bytes > 0
            && let Some(quota) = quota
        {
            quota.release(vault, bytes)?;
        }
        tracing::info!(vault = %vault, count, bytes, "permanently deleted blobs");
        Ok((count, bytes))
    }

    fn remove_packed(&self, vault: &str, index: &VaultIndex, hashes: &[[u8; 32]]) -> Result<(usize, i64)> {
        let removed = index.index.packed(hashes)?;
        if removed.is_empty() {
            return Ok((0, 0));
        }

        let pack_ids: HashSet<i64> = removed.values().filter_map(|(_, p)| *p).collect();
        let mut rewrites: Vec<(PackRewrite, [u8; 32])> = Vec::new();
        for pack_id in pack_ids {
            let (old, rows) = index.index.pack_contents(pack_id)?;
            let file = File::open(self.pack_path(vault, &old))?;
            let mut kept = Vec::new();
            for (hash, offset, length) in rows {
                if removed.contains_key(&hash) {
                    continue;
                }
                let mut bytes = vec![0u8; length as usize];
                file.read_exact_at(&mut bytes, offset as u64)?;
                kept.push(BlobBytes { hash, bytes: Bytes::from(bytes) });
            }
            if kept.is_empty() {
                rewrites.push((PackRewrite { old: pack_id, new: None }, old));
                continue;
            }
            let layout = pack::lay(&kept);
            write_pack_file(&self.pack_path(vault, &layout.name), &layout.pieces)?;
            rewrites.push((PackRewrite { old: pack_id, new: Some((layout.name, layout.records)) }, old));
        }

        let (rewrites, old_names): (Vec<PackRewrite>, Vec<[u8; 32]>) = rewrites.into_iter().unzip();
        let removed_hashes: Vec<[u8; 32]> = removed.keys().copied().collect();
        index.index.replace_packs(&rewrites, &removed_hashes)?;
        *index.staged.lock().unwrap() = None;
        index.packs.lock().unwrap().clear();

        for old in &old_names {
            if let Err(e) = fs::remove_file(self.pack_path(vault, old)) {
                tracing::error!(vault = %vault, pack = %hex::encode(old), error = %e, "replaced pack could not be deleted");
            }
        }
        let total = removed.values().map(|(l, _)| *l).sum();
        Ok((removed.len(), total))
    }

    /// Bytes of blobs this vault has packed or staged, as its storage use counts them.
    pub fn packed_bytes(self: &Arc<Self>, vault: &str) -> Result<i64> {
        if !self.backend.exists(vault) {
            return Ok(0);
        }
        self.index(vault)?.index.total_bytes()
    }
}

/// Writes a pack durably under its name (temp file, fsync, rename, fsync of the directory); one
/// already there is the same pack, since the name is the hash of the bytes.
fn write_pack_file(path: &Path, pieces: &[Bytes]) -> Result<()> {
    if path.exists() {
        return Ok(());
    }
    let directory = path.parent().unwrap();
    fs::create_dir_all(directory)?;
    let temp = directory.join(format!(".tmp-{}", uuid::Uuid::now_v7().simple()));
    let result = (|| -> Result<()> {
        let mut file = std::io::BufWriter::with_capacity(256 * 1024, File::create_new(&temp)?);
        for piece in pieces {
            file.write_all(piece)?;
        }
        file.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        if !path.exists() {
            fs::rename(&temp, path)?;
            sync_directory(directory)?;
        }
        Ok(())
    })();
    let _ = fs::remove_file(&temp);
    result
}

/// Makes a rename in `directory` durable.
pub fn sync_directory(directory: &Path) -> Result<()> {
    File::open(directory)?.sync_all()?;
    Ok(())
}

fn walk_blob_files(blobs: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let Ok(level1) = fs::read_dir(blobs) else { return Ok(files) };
    for a in level1.flatten() {
        let Ok(level2) = fs::read_dir(a.path()) else { continue };
        for b in level2.flatten() {
            let Ok(level3) = fs::read_dir(b.path()) else { continue };
            for file in level3.flatten() {
                if file.file_type().is_ok_and(|t| t.is_file()) {
                    files.push(file.path());
                }
            }
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(root: &Path, pack_size: i64) -> Arc<BlobStore> {
        let options = crate::config::StorageOptions { pack_size, ..crate::config::StorageOptions::local(root) };
        let backend = Arc::new(crate::pack_index::SqlitePackIndexes::new(root.to_path_buf()));
        BlobStore::new(&options, crate::time::Clock::default(), backend)
    }

    fn blob(text: &str) -> BlobBytes {
        let bytes = Bytes::copy_from_slice(text.as_bytes());
        BlobBytes { hash: *blake3::hash(&bytes).as_bytes(), bytes }
    }

    fn read(store: &Arc<BlobStore>, hash: &[u8; 32]) -> Option<Vec<u8>> {
        match store.open("v", hash).unwrap()? {
            Blob::Bytes(b) => Some(b),
            Blob::File { mut file, .. } => {
                let mut out = Vec::new();
                file.read_to_end(&mut out).unwrap();
                Some(out)
            }
        }
    }

    #[test]
    fn batches_stage_pack_and_delete() {
        let root = crate::db::tests::tempdir();
        let store = store(&root, 64);
        let small: Vec<BlobBytes> = (0..3).map(|i| blob(&format!("small {i}"))).collect();
        assert_eq!(store.write_batch("v", small.clone(), None).unwrap(), BatchResult::Stored { stored: 3, deduped: 0 });
        let big = blob(&"x".repeat(100));
        let more: Vec<BlobBytes> = (3..10).map(|i| blob(&format!("small {i}"))).chain([big.clone()]).collect();
        assert_eq!(store.write_batch("v", more.clone(), None).unwrap(), BatchResult::Stored { stored: 8, deduped: 0 });
        for b in small.iter().chain(&more) {
            assert_eq!(read(&store, &b.hash).unwrap(), b.bytes.to_vec());
        }
        assert!(store.loose_path("v", &big.hash).exists());
        let (count, _) = store.delete("v", &[small[0].hash, big.hash], None).unwrap();
        assert_eq!(count, 2);
        assert!(read(&store, &small[0].hash).is_none());
        assert!(read(&store, &big.hash).is_none());
        assert_eq!(read(&store, &small[1].hash).unwrap(), small[1].bytes.to_vec());
        fs::remove_dir_all(root).unwrap();
    }

    struct Used(std::sync::atomic::AtomicI64);

    impl Quota for Used {
        fn try_reserve(&self, _: &str, bytes: i64) -> Result<bool> {
            self.0.fetch_add(bytes, Ordering::Relaxed);
            Ok(true)
        }
        fn release(&self, _: &str, bytes: i64) -> Result<()> {
            self.0.fetch_sub(bytes, Ordering::Relaxed);
            Ok(())
        }
    }

    #[test]
    fn a_batch_that_fails_halfway_charges_what_it_stored() {
        let root = crate::db::tests::tempdir();
        let store = store(&root, 64);
        let big = blob(&"x".repeat(100));
        let small: Vec<BlobBytes> = (0..10).map(|i| blob(&format!("small {i}"))).collect();
        let packs = store.pack_path("v", &[0; 32]).parent().unwrap().parent().unwrap().to_path_buf();
        fs::create_dir_all(packs.parent().unwrap()).unwrap();
        fs::write(&packs, "in the way").unwrap();
        let used = Used(Default::default());
        let batch: Vec<BlobBytes> = small.iter().cloned().chain([big.clone()]).collect();
        assert!(store.write_batch("v", batch.clone(), Some(&used)).is_err());
        assert!(store.exists("v", &big.hash).unwrap());
        assert_eq!(used.0.load(Ordering::Relaxed), 100);

        fs::remove_file(&packs).unwrap();
        assert_eq!(store.write_batch("v", batch, Some(&used)).unwrap(), BatchResult::Stored { stored: 10, deduped: 1 });
        assert_eq!(used.0.load(Ordering::Relaxed), 170);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn loose_blobs_written_before_the_index_are_found_and_backfilled() {
        let root = crate::db::tests::tempdir();
        let b = blob("written by the old server");
        let path = store(&root, -1).loose_path("v", &b.hash);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, &b.bytes).unwrap();
        let store = store(&root, -1);
        assert!(store.exists("v", &b.hash).unwrap());
        assert_eq!(store.backfill("v").unwrap(), 1);
        assert!(store.exists("v", &b.hash).unwrap());
        assert!(!store.exists("v", &blob("other").hash).unwrap());
        assert_eq!(store.header("v", &b.hash).unwrap(), None);
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod timing {
    use super::*;

    #[test]
    #[ignore]
    fn existing_cost() {
        let root = crate::db::tests::tempdir();
        let options = crate::config::StorageOptions { pack_size: 65536, ..crate::config::StorageOptions::local(&root) };
        let store = BlobStore::new(&options, crate::time::Clock::default(), Arc::new(crate::pack_index::SqlitePackIndexes::new(root.clone())));
        let blobs: Vec<BlobBytes> = (0..500).map(|i| { let b = Bytes::from(vec![i as u8; 4096 + i]); BlobBytes { hash: *blake3::hash(&b).as_bytes(), bytes: b } }).collect();
        for b in &blobs { store.write_loose_bytes("v", b).unwrap(); }
        std::thread::sleep(std::time::Duration::from_millis(300));
        let mut probe: Vec<[u8; 32]> = blobs.iter().map(|b| b.hash).collect();
        probe.extend((0..500).map(|i| *blake3::hash(&[i as u8, 7]).as_bytes()));
        for _ in 0..3 {
            let t = std::time::Instant::now();
            let found = store.existing("v", &probe).unwrap();
            println!("existing 1000: {:?} found {}", t.elapsed(), found.len());
        }
        let t = std::time::Instant::now();
        for _ in 0..1000 { store.exists("v", &probe[0]).unwrap(); }
        println!("exists x1000: {:?}", t.elapsed());
        fs::remove_dir_all(root).unwrap();
    }
}
