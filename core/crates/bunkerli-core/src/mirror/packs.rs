//! Small blobs on the mirror are gathered into packs, so a library's many manifests, tree nodes,
//! thumbnails and small files become a few objects instead of hundreds of thousands (object
//! stores bill small objects at a minimum, e.g. 64 kB on Hetzner, and cap object counts).
//!
//! **Format.** A pack is the server's (`TRUHPAK1`, then records `hash (32) ‖ length (u32 LE) ‖
//! ciphertext`), named by the BLAKE3 hash of the whole file once it is sealed, at
//! `<vault>/packs/<name[0:2]>/<name>`. Records are in the order they were added, not sorted. Every
//! record names its blob, so a pack can be checked, and its index rebuilt, from the pack alone.
//!
//! **The index is on the mirror.** Beside each sealed pack, written after it, is an index object
//! `<vault>/ctl/pack/<name>` (`TRUHIDX1`, then `hash (32) ‖ offset (u64 LE) ‖ length (u32 LE)` per
//! blob, offset being where the ciphertext starts in the pack). A blob is on the mirror as a pack
//! member exactly when some index lists it, so a pack whose index was not written (a run died
//! between the two) is not trusted and its blobs are written again. A device keeps what it has
//! read of the sealed indexes in a file of its own and, on every run, lists `ctl/pack/` and reads
//! only those it does not know (and forgets those that are gone), so a new device or a lost file
//! costs one read per pack, never a walk.
//!
//! **Pack sets gather the indexes.** One read per pack is still thousands of requests once
//! another scope or device has sealed thousands of packs, and object stores have no batch read. So
//! the writer also keeps pack sets at `<vault>/ctl/packset/<gen><f|d>-<hash>` (`TRUHSET1`, a
//! `u32 LE` count, then per pack `name (32) ‖ entries (u32 LE) ‖ entries`), named by a generation
//! one past the highest it saw, `f` for a full set (every pack it knew) or `d` for a delta (the
//! packs it knew in no set yet), and the BLAKE3 hash of the object. A delta is written once 256
//! packs are in no set; every sixteenth set is a full one, after which older sets are deleted
//! where the store allows. A reader with many indexes to read takes the deltas from the newest
//! full set's generation on, then that full set, keeps only the packs `ctl/pack/` lists, and
//! reads the rest one by one. Sets only save requests: what they miss is read the slow way, so two
//! writers (two scopes share the packs) can never make a reader wrong. The device's own file
//! remembers which packs are in a set.
//!
//! **The open pack grows across runs.** New small blobs are appended to one pack, `packs/open`,
//! which is rewritten (records only ever added at its end, so an older index of it stays valid
//! against a newer pack) until it reaches the pack size; then it is written once under its hash
//! name as a sealed pack with its index, and the open pack starts again empty. Its index is
//! `ctl/open` (`TRUHOPN1`, the byte length the pack had, the BLAKE3 hash of those bytes, then the
//! entries), written after the pack: bytes past that length (a run died between the two writes)
//! are ignored, and the length and hash say whether a copy of the pack kept on the device is the
//! current one or has to be downloaded again. The blobs in the open pack count as mirrored like
//! any others. This overwrites an object, so it relies on there being one writer at a time (the
//! lease, and its rule that no write starts unless the lease outlasts it, provides that) and on
//! the bucket not keeping every old version of an overwritten object (turn versioning off, or
//! keep only the newest version, on stores where it is on).
//!
//! **Within a run**, blobs wait in memory until the pack size's worth has gathered (counting what
//! the open pack already holds), before a loose blob that could refer to something waiting, and
//! at the end of the run, and are then appended to the open pack (or seal it). Nothing waiting is
//! kept anywhere: a head only claims what is written, so a run that dies with blobs waiting walks
//! those commits again from the newest head. Writes happen in the order the batches closed (each
//! waits for the one before), so a pack that holds a parent never appears before the pack that
//! holds its children. Blobs that are big enough (or with packing off) are objects of their own at
//! `blobs/…`, and a blob is looked for in both places, so a mirror can hold either form and change
//! its mind.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::sync::atomic::AtomicUsize;
use std::time::{Duration, Instant};

use super::lease::{Gate, SMALL_TIMEOUT, put_timeout};
use super::target::MirrorTarget;
use super::{Layout, is_hash};
use crate::crypto;
use crate::error::{Error, Result};

pub const PACK_MAGIC: &[u8; 8] = b"TRUHPAK1";
const INDEX_MAGIC: &[u8; 8] = b"TRUHIDX1";
const OPEN_MAGIC: &[u8; 8] = b"TRUHOPN1";
const SET_MAGIC: &[u8; 8] = b"TRUHSET1";
const LOCAL_MAGIC_V1: &[u8; 8] = b"TRUHLOC1";
const LOCAL_MAGIC: &[u8; 8] = b"TRUHLOC2";
const RECORD_HEADER: usize = 32 + 4;
const ENTRY: usize = 32 + 8 + 4;

/// Blobs smaller than this go into packs (when packing is on); bigger ones are objects of their
/// own. Chunks are at least 1 MiB except a file's last, so what is packed is manifests, tree
/// nodes, small files, thumbnails and the tails of bigger files.
pub const PACK_BELOW: usize = 1 << 20;

/// What [PackIndex::locate] calls the open pack.
pub const OPEN: &str = "open";

/// How long a listing of the mirror's pack indexes may take.
const LIST_TIMEOUT: Duration = Duration::from_secs(60);
const READ_TIMEOUT: Duration = Duration::from_secs(60);
/// Pack indexes read at once (the network scheduler may admit fewer).
const INDEX_READS: usize = 4;
/// How often a long read of the indexes hands what it has to be remembered.
const CHECKPOINT_EVERY: Duration = Duration::from_secs(15);
/// Packs in no set before a delta is written.
pub(crate) const SET_EVERY: usize = 256;
/// Indexes still to read before reading pack sets is worth it.
pub(crate) const SET_WORTH: usize = 64;
/// Sets since the newest full one before the next is full.
const COMPACT_AFTER: usize = 16;

type Hash = [u8; 32];

fn hash_of(text: &str) -> Option<Hash> {
    let mut out = [0u8; 32];
    hex::decode_to_slice(text, &mut out).ok().map(|()| out)
}

/// One blob's place in a pack: where its ciphertext starts and how long it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub hash: Hash,
    pub offset: u64,
    pub len: u32,
}

pub struct Built {
    pub name: String,
    pub bytes: Vec<u8>,
    pub entries: Vec<Entry>,
}

/// Appends `blobs` (hash, ciphertext) to `pack` (starting it if it is empty) and says where each
/// went.
fn append_records(pack: &mut Vec<u8>, blobs: &[(String, Vec<u8>)]) -> Result<Vec<Entry>> {
    if pack.is_empty() {
        pack.extend_from_slice(PACK_MAGIC);
    }
    let mut entries = Vec::with_capacity(blobs.len());
    for (hash, body) in blobs {
        let raw = hash_of(hash).ok_or_else(|| Error::Format(format!("not a blob hash: {hash}")))?;
        let len = u32::try_from(body.len()).map_err(|_| Error::Format("a blob is too big for a pack".into()))?;
        pack.extend_from_slice(&raw);
        pack.extend_from_slice(&len.to_le_bytes());
        entries.push(Entry { hash: raw, offset: pack.len() as u64, len });
        pack.extend_from_slice(body);
    }
    Ok(entries)
}

/// A pack of `blobs` (hash, ciphertext), in the order given, named by the hash of its bytes.
pub fn build_pack(blobs: Vec<(String, Vec<u8>)>) -> Result<Built> {
    let mut bytes = Vec::new();
    let entries = append_records(&mut bytes, &blobs)?;
    Ok(Built { name: crypto::hash_hex(&bytes), bytes, entries })
}

/// The records of a pack file, checking its framing.
pub fn scan_pack(pack: &[u8]) -> Result<Vec<Entry>> {
    if !pack.starts_with(PACK_MAGIC) {
        return Err(Error::Format("not a pack".into()));
    }
    let mut entries = Vec::new();
    let mut at = PACK_MAGIC.len();
    while at < pack.len() {
        if pack.len() - at < RECORD_HEADER {
            return Err(Error::Format("a pack ends inside a record".into()));
        }
        let len = u32::from_le_bytes(pack[at + 32..at + 36].try_into().expect("four bytes")) as usize;
        if len > pack.len() - at - RECORD_HEADER {
            return Err(Error::Format("a pack record is longer than the pack".into()));
        }
        entries.push(Entry { hash: pack[at..at + 32].try_into().expect("32 bytes"), offset: (at + RECORD_HEADER) as u64, len: len as u32 });
        at += RECORD_HEADER + len;
    }
    Ok(entries)
}

pub fn encode_index(entries: &[Entry]) -> Vec<u8> {
    let mut out = Vec::with_capacity(INDEX_MAGIC.len() + entries.len() * ENTRY);
    out.extend_from_slice(INDEX_MAGIC);
    for e in entries {
        out.extend_from_slice(&e.hash);
        out.extend_from_slice(&e.offset.to_le_bytes());
        out.extend_from_slice(&e.len.to_le_bytes());
    }
    out
}

pub fn decode_index(bytes: &[u8]) -> Result<Vec<Entry>> {
    let body = bytes.strip_prefix(INDEX_MAGIC.as_slice()).ok_or_else(|| Error::Format("not a pack index".into()))?;
    if body.len() % ENTRY != 0 {
        return Err(Error::Format("a pack index ends inside an entry".into()));
    }
    Ok(body
        .chunks_exact(ENTRY)
        .map(|c| Entry {
            hash: c[..32].try_into().expect("32 bytes"),
            offset: u64::from_le_bytes(c[32..40].try_into().expect("8 bytes")),
            len: u32::from_le_bytes(c[40..44].try_into().expect("4 bytes")),
        })
        .collect())
}

/// What `ctl/open` says: the open pack was `len` bytes long, which hash to `hash`, and holds these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenIndex {
    pub len: u64,
    pub hash: Hash,
    pub entries: Vec<Entry>,
}

pub fn encode_open_index(open: &OpenIndex) -> Vec<u8> {
    let mut out = Vec::with_capacity(OPEN_MAGIC.len() + 40 + open.entries.len() * ENTRY);
    out.extend_from_slice(OPEN_MAGIC);
    out.extend_from_slice(&open.len.to_le_bytes());
    out.extend_from_slice(&open.hash);
    out.extend_from_slice(&encode_index(&open.entries)[INDEX_MAGIC.len()..]);
    out
}

pub fn decode_open_index(bytes: &[u8]) -> Result<OpenIndex> {
    let body = bytes.strip_prefix(OPEN_MAGIC.as_slice()).ok_or_else(|| Error::Format("not an open pack index".into()))?;
    if body.len() < 40 {
        return Err(Error::Format("an open pack index is cut short".into()));
    }
    let entries = decode_index(&[INDEX_MAGIC.as_slice(), &body[40..]].concat())?;
    Ok(OpenIndex {
        len: u64::from_le_bytes(body[..8].try_into().expect("8 bytes")),
        hash: body[8..40].try_into().expect("32 bytes"),
        entries,
    })
}

/// A pack set's name on the mirror: `<gen, 10 digits><f|d>-<hash>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SetName {
    pub generation: u64,
    pub full: bool,
    pub hash: String,
}

impl SetName {
    pub fn parse(name: &str) -> Option<SetName> {
        let (head, hash) = name.split_once('-')?;
        let (generation, kind) = head.split_at_checked(10)?;
        let full = match kind {
            "f" => true,
            "d" => false,
            _ => return None,
        };
        (generation.bytes().all(|b| b.is_ascii_digit()) && is_hash(hash)).then(|| SetName { generation: generation.parse().unwrap_or(0), full, hash: hash.into() })
    }

    pub fn name(&self) -> String {
        format!("{:010}{}-{}", self.generation, if self.full { "f" } else { "d" }, self.hash)
    }
}

/// The sets a reader takes, cheapest first: the deltas from the newest full set's generation on,
/// newest first, then that full set.
pub(crate) fn current_sets(sets: &[SetName]) -> Vec<SetName> {
    let full = sets.iter().filter(|s| s.full).max_by_key(|s| s.generation);
    let from = full.map_or(0, |f| f.generation);
    let mut deltas: Vec<SetName> = sets.iter().filter(|s| !s.full && s.generation >= from).cloned().collect();
    deltas.sort_by(|a, b| b.generation.cmp(&a.generation));
    deltas.extend(full.cloned());
    deltas
}

pub(crate) fn list_sets(target: &dyn MirrorTarget, layout: &Layout) -> Result<Vec<SetName>> {
    Ok(target.list(&layout.pack_set_dir(), LIST_TIMEOUT)?.iter().filter_map(|key| key.rsplit('/').next()).filter_map(SetName::parse).collect())
}

/// `magic`, a count, then per pack its name, entry count and entries, and with `flags` a byte
/// saying whether it is in a set.
fn encode_packs(magic: &[u8; 8], packs: &[(&str, &[Entry], bool)], flags: bool) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(12 + packs.iter().map(|(_, e, _)| 37 + e.len() * ENTRY).sum::<usize>());
    out.extend_from_slice(magic);
    out.extend_from_slice(&(packs.len() as u32).to_le_bytes());
    for (name, entries, covered) in packs {
        out.extend_from_slice(&hex::decode(name).map_err(|e| Error::Format(e.to_string()))?);
        if flags {
            out.push(u8::from(*covered));
        }
        out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        out.extend_from_slice(&encode_index(entries)[INDEX_MAGIC.len()..]);
    }
    Ok(out)
}

fn decode_packs(bytes: &[u8], magic: &[u8; 8], flags: bool) -> Option<Vec<(String, Vec<Entry>, bool)>> {
    let mut rest = bytes.strip_prefix(magic.as_slice())?;
    let mut take = |n: usize| -> Option<&[u8]> {
        let (head, tail) = rest.split_at_checked(n)?;
        rest = tail;
        Some(head)
    };
    let count = u32::from_le_bytes(take(4)?.try_into().ok()?);
    let mut packs = Vec::with_capacity(count.min(1 << 20) as usize);
    for _ in 0..count {
        let name = hex::encode(take(32)?);
        let covered = flags && take(1)?[0] == 1;
        let n = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
        let entries = take(n.checked_mul(ENTRY)?)?
            .chunks_exact(ENTRY)
            .map(|c| Entry {
                hash: c[..32].try_into().expect("32 bytes"),
                offset: u64::from_le_bytes(c[32..40].try_into().expect("8 bytes")),
                len: u32::from_le_bytes(c[40..44].try_into().expect("4 bytes")),
            })
            .collect();
        packs.push((name, entries, covered));
    }
    rest.is_empty().then_some(packs)
}

static SAVES: AtomicU64 = AtomicU64::new(0);

/// Which small blobs are in which pack, as far as this device knows: read from the mirror's
/// index objects and remembered in a file between runs.
#[derive(Default)]
pub struct PackIndex {
    packs: Vec<(String, Vec<Entry>)>,
    known: HashSet<String>,
    /// Packs this device knows to be in a pack set on the mirror.
    covered: HashSet<String>,
    /// The pack sets the mirror held when last listed.
    sets: Vec<SetName>,
    map: HashMap<Hash, (u32, u64, u32)>,
    open: Option<OpenIndex>,
    open_map: HashMap<Hash, (u64, u32)>,
    by_name: HashMap<String, u32>,
}

impl PackIndex {
    pub fn contains(&self, hash: &str) -> bool {
        hash_of(hash).is_some_and(|h| self.map.contains_key(&h) || self.open_map.contains_key(&h))
    }

    /// The pack (by name, [OPEN] for the open pack), offset and length of `hash`. A sealed pack
    /// is preferred to the open one.
    pub fn locate(&self, hash: &str) -> Option<(&str, u64, u32)> {
        let h = hash_of(hash)?;
        if let Some((pack, offset, len)) = self.map.get(&h) {
            return Some((self.packs[*pack as usize].0.as_str(), *offset, *len));
        }
        self.open_map.get(&h).map(|(offset, len)| (OPEN, *offset, *len))
    }

    pub fn open(&self) -> Option<&OpenIndex> {
        self.open.as_ref()
    }

    /// Replaces what is known of the open pack.
    pub fn set_open(&mut self, open: Option<OpenIndex>) {
        self.open_map = open.iter().flat_map(|o| o.entries.iter().map(|e| (e.hash, (e.offset, e.len)))).collect();
        self.open = open;
    }

    pub fn packs(&self) -> usize {
        self.packs.len()
    }

    /// Whether the index of sealed pack `name` has been read.
    pub fn knows(&self, name: &str) -> bool {
        self.known.contains(name)
    }

    /// What sealed pack `name` holds ([OPEN] for the open pack), from its index.
    pub fn members(&self, name: &str) -> Option<&[Entry]> {
        if name == OPEN {
            return self.open.as_ref().map(|o| o.entries.as_slice());
        }
        self.by_name.get(name).map(|at| self.packs[*at as usize].1.as_slice())
    }

    /// How many bytes of pack `name` its index covers: the end of its last member.
    pub fn pack_len(&self, name: &str) -> Option<u64> {
        if name == OPEN {
            return self.open.as_ref().map(|o| o.len);
        }
        self.members(name).map(|entries| entries.iter().map(|e| e.offset + u64::from(e.len)).max().unwrap_or(0))
    }

    pub fn blobs(&self) -> usize {
        self.map.len()
    }

    /// Adds a pack (false if it was there already).
    pub fn add(&mut self, name: &str, entries: Vec<Entry>) -> bool {
        if !self.known.insert(name.to_string()) {
            return false;
        }
        let at = self.packs.len() as u32;
        self.by_name.insert(name.to_string(), at);
        for e in &entries {
            self.map.entry(e.hash).or_insert((at, e.offset, e.len));
        }
        self.packs.push((name.to_string(), entries));
        true
    }

    fn keep_only(&mut self, names: &HashSet<String>) {
        if self.packs.iter().all(|(n, _)| names.contains(n)) {
            return;
        }
        let kept: Vec<(String, Vec<Entry>)> = std::mem::take(&mut self.packs).into_iter().filter(|(n, _)| names.contains(n)).collect();
        let (open, mut covered, sets) = (self.open.take(), std::mem::take(&mut self.covered), std::mem::take(&mut self.sets));
        covered.retain(|n| names.contains(n));
        *self = PackIndex { covered, sets, ..PackIndex::default() };
        self.set_open(open);
        for (name, entries) in kept {
            self.add(&name, entries);
        }
    }

    /// Brings this in step with the mirror: reads the index objects it does not know, forgets
    /// the ones the mirror no longer has (a mirror that was emptied or replaced must not be
    /// believed from memory). Returns how many indexes it read.
    pub fn sync(&mut self, target: &dyn MirrorTarget, layout: &Layout) -> Result<usize> {
        self.sync_with(target, layout, &|_, _| {}, &mut |_| {})
    }

    /// [Self::sync], taking pack sets first when there are many indexes to read, reading the rest
    /// a few at a time, saying how many of those are read (`progress`, done and total) and
    /// handing itself to `checkpoint` every so often, so a long read that is cut short is kept.
    pub fn sync_with(&mut self, target: &dyn MirrorTarget, layout: &Layout, progress: &dyn Fn(u64, u64), checkpoint: &mut dyn FnMut(&PackIndex)) -> Result<usize> {
        let listed = target.list(&layout.pack_index_dir(), LIST_TIMEOUT)?;
        let on_mirror: HashSet<String> =
            listed.iter().filter_map(|key| key.rsplit('/').next()).filter(|name| is_hash(name)).map(str::to_string).collect();
        self.keep_only(&on_mirror);
        self.sets = list_sets(target, layout)?;
        for set in current_sets(&self.sets) {
            if on_mirror.iter().filter(|n| !self.known.contains(*n)).count() < SET_WORTH {
                break;
            }
            let Some(body) = target.get(&layout.pack_set(&set.name()), READ_TIMEOUT)? else { continue };
            let Some(packs) = (crypto::hash_hex(&body) == set.hash).then(|| decode_packs(&body, SET_MAGIC, false)).flatten() else {
                log::warn!("mirror: pack set {} is damaged; reading its indexes one by one", set.name());
                continue;
            };
            for (name, entries, _) in packs.into_iter().filter(|(name, _, _)| on_mirror.contains(name)) {
                self.add(&name, entries);
                self.covered.insert(name);
            }
            checkpoint(self);
        }
        let missing: Vec<String> = on_mirror.iter().filter(|n| !self.known.contains(*n)).cloned().collect();
        let read = self.read_indexes(target, layout, &missing, progress, checkpoint)?;
        let open = match target.get(&layout.open_index(), READ_TIMEOUT)? {
            Some(body) => Some(decode_open_index(&body)?),
            None => None,
        };
        self.set_open(open);
        Ok(read)
    }

    fn read_indexes(&mut self, target: &dyn MirrorTarget, layout: &Layout, names: &[String], progress: &dyn Fn(u64, u64), checkpoint: &mut dyn FnMut(&PackIndex)) -> Result<usize> {
        let total = names.len() as u64;
        let next = AtomicUsize::new(0);
        let mut read = 0;
        let mut failed = None;
        std::thread::scope(|scope| {
            let (tx, rx) = std::sync::mpsc::channel();
            for _ in 0..INDEX_READS.min(names.len()) {
                let (tx, next) = (tx.clone(), &next);
                scope.spawn(move || {
                    while let Some(name) = names.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let got = target.get(&layout.pack_index(name), READ_TIMEOUT).and_then(|body| body.map(|b| decode_index(&b)).transpose());
                        let stop = got.is_err();
                        if tx.send((name, got)).is_err() || stop {
                            break;
                        }
                    }
                });
            }
            drop(tx);
            let mut saved = Instant::now();
            for (done, (name, got)) in rx.into_iter().enumerate() {
                match got {
                    Ok(Some(entries)) => {
                        self.add(name, entries);
                        read += 1;
                    }
                    Ok(None) => {}
                    Err(e) => {
                        next.store(names.len(), Ordering::Relaxed);
                        failed.get_or_insert(e);
                    }
                }
                progress(done as u64 + 1, total);
                if saved.elapsed() >= CHECKPOINT_EVERY {
                    checkpoint(self);
                    saved = Instant::now();
                }
            }
        });
        failed.map_or(Ok(read), Err)
    }

    /// What an earlier run remembered, or nothing at all if there is no such file or it is damaged.
    pub fn load(path: &Path) -> PackIndex {
        Self::read_file(path).unwrap_or_default()
    }

    fn read_file(path: &Path) -> Option<PackIndex> {
        let bytes = std::fs::read(path).ok()?;
        let packs = decode_packs(&bytes, LOCAL_MAGIC, true).or_else(|| decode_packs(&bytes, LOCAL_MAGIC_V1, false))?;
        let mut index = PackIndex::default();
        for (name, entries, covered) in packs {
            if covered {
                index.covered.insert(name.clone());
            }
            index.add(&name, entries);
        }
        Some(index)
    }

    /// Writes what this knows to `path`, keeping what the file already holds that this does not:
    /// the file is shared by every scope that mirrors to the same store, and each app saves it.
    pub fn save(&self, path: &Path) -> Result<()> {
        let on_disk = std::fs::read(path).ok().and_then(|b| decode_packs(&b, LOCAL_MAGIC, true).or_else(|| decode_packs(&b, LOCAL_MAGIC_V1, false))).unwrap_or_default();
        let mut packs: Vec<(&str, &[Entry], bool)> = self.packs.iter().map(|(n, e)| (n.as_str(), e.as_slice(), self.covered.contains(n))).collect();
        packs.extend(on_disk.iter().filter(|(n, _, _)| !self.known.contains(n)).map(|(n, e, c)| (n.as_str(), e.as_slice(), *c)));
        let out = encode_packs(LOCAL_MAGIC, &packs, true)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let temp = PathBuf::from(format!("{}.{}-{}.part", path.display(), std::process::id(), SAVES.fetch_add(1, Ordering::Relaxed)));
        std::fs::write(&temp, out).and_then(|()| std::fs::rename(&temp, path)).inspect_err(|_| {
            let _ = std::fs::remove_file(&temp);
        })?;
        Ok(())
    }

    /// Folds a file kept by an earlier version (one per scope) into `into`. `remove` only for this
    /// app's own scope: an older build of the other app may still be running and using its file,
    /// which is then folded in again whenever it is newer than `into`.
    pub fn adopt(old: &Path, into: &Path, remove: bool) -> Result<()> {
        if old == into || !old.exists() {
            return Ok(());
        }
        let modified = |path: &Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
        if remove || modified(old) > modified(into) {
            if let Some(index) = Self::read_file(old) {
                index.save(into)?;
            }
        }
        if remove {
            std::fs::remove_file(old)?;
        }
        Ok(())
    }

    /// The set to write, if one is due: whether it is full, and the packs it holds.
    fn set_due(&self) -> Option<(bool, Vec<&(String, Vec<Entry>)>)> {
        let uncovered: Vec<&(String, Vec<Entry>)> = self.packs.iter().filter(|(n, _)| !self.covered.contains(n)).collect();
        if uncovered.len() < SET_EVERY {
            return None;
        }
        let current = current_sets(&self.sets);
        let full = !current.iter().any(|s| s.full) || current.len() >= COMPACT_AFTER;
        Some((full, if full { self.packs.iter().collect() } else { uncovered }))
    }

    fn next_gen(&self) -> u64 {
        self.sets.iter().map(|s| s.generation).max().unwrap_or(0) + 1
    }
}

#[derive(Default)]
struct State {
    /// Blobs waiting to be appended to the open pack, and their size as records.
    pending: Vec<(String, Vec<u8>)>,
    pending_bytes: usize,
    /// Hashes waiting, or in a batch that has been closed but not yet written.
    queued: HashSet<String>,
    /// Blobs added so far, and how many of them are written.
    added: u64,
    durable: u64,
    next_seq: u64,
    publishing: u64,
    failed: bool,
}

struct Closed {
    seq: u64,
    covers: u64,
    blobs: Vec<(String, Vec<u8>)>,
}

/// What the mirror's open pack is (from `ctl/open`), and, once it has been needed, its bytes.
#[derive(Default)]
struct Base {
    open: Option<OpenIndex>,
    bytes: Option<Vec<u8>>,
}

/// Every record of `pack` must be the blob it names. Checked on the whole pack just before it
/// leaves the device (BLAKE3 does this at memory speed), so a blob damaged after it was read, or a
/// pack put together wrongly, is never written.
pub fn verify_pack(pack: &[u8], entries: &[Entry]) -> Result<()> {
    for e in entries {
        let end = e.offset as usize + e.len as usize;
        let body = pack.get(e.offset as usize..end).ok_or_else(|| Error::Format("a pack entry is outside its pack".into()))?;
        if crypto::digest(body) != e.hash {
            return Err(Error::Format(format!("blob {} in the pack being written no longer matches its hash", &hex::encode(e.hash)[..12])));
        }
    }
    Ok(())
}

/// The packs of one run: collects small blobs and appends them to the open pack, sealing it when
/// it is full. See the module docs.
pub struct Packs {
    target: Arc<dyn MirrorTarget>,
    layout: Layout,
    gate: Arc<dyn Gate>,
    pack_size: usize,
    index: RwLock<PackIndex>,
    state: Mutex<State>,
    turn: Condvar,
    base: Mutex<Base>,
    /// How long the mirror's open pack is (0 for none), so a batch is closed when it would fill it.
    base_len: AtomicU64,
    open_cache: Option<PathBuf>,
    /// Sealed packs written, and times the open pack was rewritten.
    pub written: AtomicU64,
    pub appended: AtomicU64,
}

impl Packs {
    /// `pack_size` 0 turns packing off (blobs already in packs are still found). `open_cache` is
    /// where a copy of the open pack is kept between runs so it need not be downloaded again.
    pub fn new(
        target: Arc<dyn MirrorTarget>,
        layout: Layout,
        gate: Arc<dyn Gate>,
        pack_size: usize,
        index: PackIndex,
        open_cache: Option<PathBuf>,
    ) -> Packs {
        let open = index.open().filter(|o| !o.entries.is_empty()).cloned();
        Packs {
            target,
            layout,
            gate,
            pack_size,
            base_len: AtomicU64::new(open.as_ref().map_or(0, |o| o.len)),
            base: Mutex::new(Base { open, bytes: None }),
            index: RwLock::new(index),
            state: Mutex::new(State::default()),
            turn: Condvar::new(),
            open_cache,
            written: AtomicU64::new(0),
            appended: AtomicU64::new(0),
        }
    }

    pub fn enabled(&self) -> bool {
        self.pack_size > 0
    }

    /// Whether the blob is in a written pack (open or sealed) or waiting to be appended
    /// (whatever waits is written before a head that depends on it, or before a blob that could).
    pub fn contains(&self, hash: &str) -> bool {
        self.index.read().unwrap().contains(hash) || self.state.lock().unwrap().queued.contains(hash)
    }

    /// How many blobs have been added, and how many of those are written. Blobs are added in
    /// dependency order, so everything added before a point is written once `durable` reaches it.
    pub fn position(&self) -> u64 {
        self.state.lock().unwrap().added
    }

    pub fn durable(&self) -> u64 {
        self.state.lock().unwrap().durable
    }

    /// Adds a blob to the ones waiting. It is checked against its hash first, so that a blob that
    /// changed since it was read is refused here and not written.
    pub fn add(&self, hash: &str, body: Vec<u8>) -> Result<()> {
        if crypto::hash_hex(&body) != hash {
            return Err(Error::Format(format!("blob {} no longer matches its hash: not writing it", &hash[..hash.len().min(12)])));
        }
        let closed = {
            let mut st = self.state.lock().unwrap();
            if st.failed {
                return Err(Error::Io("an earlier pack could not be written".into()));
            }
            if !st.queued.insert(hash.to_string()) {
                return Ok(());
            }
            st.added += 1;
            st.pending_bytes += body.len() + RECORD_HEADER;
            st.pending.push((hash.to_string(), body));
            let base = (self.base_len.load(Ordering::Relaxed) as usize).max(PACK_MAGIC.len());
            if base + st.pending_bytes >= self.pack_size { Some(Self::close(&mut st)) } else { None }
        };
        match closed {
            Some(closed) => self.publish(closed),
            None => Ok(()),
        }
    }

    fn close(st: &mut State) -> Closed {
        let closed = Closed { seq: st.next_seq, covers: st.added, blobs: std::mem::take(&mut st.pending) };
        st.next_seq += 1;
        st.pending_bytes = 0;
        closed
    }

    /// Writes what is waiting (into the open pack, or sealing it) and waits until every batch
    /// closed so far is written: after this, everything added is on the mirror.
    pub fn seal_all(&self) -> Result<()> {
        let closed = {
            let mut st = self.state.lock().unwrap();
            if st.failed {
                return Err(Error::Io("an earlier pack could not be written".into()));
            }
            if st.pending.is_empty() { None } else { Some(Self::close(&mut st)) }
        };
        if let Some(closed) = closed {
            self.publish(closed)?;
        }
        let mut st = self.state.lock().unwrap();
        while st.publishing < st.next_seq && !st.failed {
            st = self.turn.wait(st).unwrap();
        }
        if st.failed { Err(Error::Io("a pack could not be written".into())) } else { Ok(()) }
    }

    fn publish(&self, closed: Closed) -> Result<()> {
        {
            let mut st = self.state.lock().unwrap();
            while st.publishing != closed.seq && !st.failed {
                st = self.turn.wait(st).unwrap();
            }
            if st.failed {
                return Err(Error::Io("an earlier pack could not be written".into()));
            }
        }
        let hashes: Vec<String> = closed.blobs.iter().map(|b| b.0.clone()).collect();
        let result = self.write(closed.blobs);
        let mut st = self.state.lock().unwrap();
        let outcome = match result {
            Ok(()) => {
                for hash in &hashes {
                    st.queued.remove(hash);
                }
                st.durable = closed.covers;
                st.publishing += 1;
                Ok(())
            }
            Err(e) => {
                st.failed = true;
                Err(e)
            }
        };
        self.turn.notify_all();
        outcome
    }

    /// Appends `blobs` to the open pack, and writes it: as the open pack again, or, once it has
    /// reached the pack size, as a sealed pack, after which the open pack starts empty. Pack
    /// before index each time, so the index only ever says what is there.
    fn write(&self, blobs: Vec<(String, Vec<u8>)>) -> Result<()> {
        let mut base = self.base.lock().unwrap();
        let mut bytes = self.load_base(&mut base)?;
        let old_len = bytes.len();
        let mut entries = base.open.as_ref().map(|o| o.entries.clone()).unwrap_or_default();
        entries.extend(append_records(&mut bytes, &blobs)?);
        verify_pack(&bytes, &entries)?;
        let outcome = if bytes.len() >= self.pack_size {
            self.seal(&bytes, &entries).map(|()| None)
        } else {
            let open = OpenIndex { len: bytes.len() as u64, hash: crypto::digest(&bytes), entries };
            self.put_open(&bytes, &open).map(|()| Some(open))
        };
        match outcome {
            Ok(open) => {
                self.base_len.store(open.as_ref().map_or(0, |o| o.len), Ordering::Relaxed);
                self.index.write().unwrap().set_open(open.clone());
                base.bytes = open.as_ref().map(|_| bytes);
                if let (Some(path), Some(bytes)) = (&self.open_cache, &base.bytes) {
                    let temp = PathBuf::from(format!("{}.tmp", path.display()));
                    if std::fs::write(&temp, bytes).and_then(|()| std::fs::rename(&temp, path)).is_err() {
                        let _ = std::fs::remove_file(&temp);
                    }
                }
                base.open = open;
                Ok(())
            }
            Err(e) => {
                bytes.truncate(old_len);
                base.bytes = (old_len > 0).then_some(bytes);
                Err(e)
            }
        }
    }

    /// The first `open.len` bytes of the open pack: kept from the last write, or from the copy on
    /// this device if it is the one the index describes, or downloaded. Bytes past the length the
    /// index gives (a write that died before its index) are dropped.
    fn load_base(&self, base: &mut Base) -> Result<Vec<u8>> {
        let Some(open) = base.open.as_ref() else { return Ok(Vec::new()) };
        if let Some(bytes) = base.bytes.take() {
            return Ok(bytes);
        }
        let want = open.len as usize;
        let current = |mut bytes: Vec<u8>| -> Option<Vec<u8>> {
            if bytes.len() < want {
                return None;
            }
            bytes.truncate(want);
            (crypto::digest(&bytes) == open.hash).then_some(bytes)
        };
        if let Some(path) = &self.open_cache {
            if let Some(bytes) = std::fs::read(path).ok().and_then(current) {
                return Ok(bytes);
            }
        }
        let timeout = put_timeout(want);
        self.gate.ensure(timeout)?;
        self.target
            .get(&self.layout.open_pack(), timeout)?
            .and_then(current)
            .ok_or_else(|| Error::Format("the mirror's open pack is not the one its index describes".into()))
    }

    fn put_open(&self, bytes: &[u8], open: &OpenIndex) -> Result<()> {
        let timeout = put_timeout(bytes.len());
        self.gate.ensure(timeout)?;
        self.target.put(&self.layout.open_pack(), bytes, timeout)?;
        let index = encode_open_index(open);
        let timeout = put_timeout(index.len());
        self.gate.ensure(timeout)?;
        self.target.put(&self.layout.open_index(), &index, timeout)?;
        self.appended.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    fn seal(&self, bytes: &[u8], entries: &[Entry]) -> Result<()> {
        let name = crypto::hash_hex(bytes);
        let timeout = put_timeout(bytes.len());
        self.gate.ensure(timeout)?;
        self.target.put(&self.layout.pack(&name), bytes, timeout)?;
        let index = encode_index(entries);
        let timeout = put_timeout(index.len());
        self.gate.ensure(timeout)?;
        self.target.put(&self.layout.pack_index(&name), &index, timeout)?;
        self.index.write().unwrap().add(&name, entries.to_vec());
        self.written.fetch_add(1, Ordering::Relaxed);
        let empty = OpenIndex { len: PACK_MAGIC.len() as u64, hash: crypto::digest(PACK_MAGIC), entries: Vec::new() };
        self.put_open(PACK_MAGIC, &empty)
    }

    /// Remembers what the mirror's sealed packs hold, for the next run.
    pub fn save(&self, path: &Path) -> Result<()> {
        self.index.read().unwrap().save(path)
    }

    /// Writes a pack set when enough sealed packs are in none (see the module notes), and after a
    /// full one deletes the older sets, where the store allows it.
    pub fn write_sets(&self) -> Result<()> {
        let (body, set, names, stale) = {
            let index = self.index.read().unwrap();
            let Some((full, packs)) = index.set_due() else { return Ok(()) };
            let listed: Vec<(&str, &[Entry], bool)> = packs.iter().map(|(n, e)| (n.as_str(), e.as_slice(), false)).collect();
            let body = encode_packs(SET_MAGIC, &listed, false)?;
            let set = SetName { generation: index.next_gen(), full, hash: crypto::hash_hex(&body) };
            let stale: Vec<SetName> = if full { index.sets.iter().filter(|s| s.generation < set.generation).cloned().collect() } else { Vec::new() };
            (body, set, packs.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>(), stale)
        };
        let timeout = put_timeout(body.len());
        self.gate.ensure(timeout)?;
        self.target.put(&self.layout.pack_set(&set.name()), &body, timeout)?;
        log::debug!("mirror: wrote pack set {} ({} packs, {} bytes)", set.name(), names.len(), body.len());
        {
            let mut index = self.index.write().unwrap();
            index.covered.extend(names);
            index.sets.retain(|s| !stale.contains(s));
            index.sets.push(set);
        }
        for old in stale {
            if let Err(e) = self.gate.ensure(SMALL_TIMEOUT).and_then(|()| self.target.delete(&self.layout.pack_set(&old.name()), SMALL_TIMEOUT)) {
                log::info!("mirror: could not delete the older pack set {} ({e})", old.name());
                break;
            }
        }
        Ok(())
    }
}

/// Reads blobs back out of a mirror, wherever they are: for a restore, and for tests.
pub struct MirrorReader {
    target: Arc<dyn MirrorTarget>,
    layout: Layout,
    index: PackIndex,
}

impl MirrorReader {
    pub fn open(target: Arc<dyn MirrorTarget>, layout: Layout) -> Result<MirrorReader> {
        let mut index = PackIndex::default();
        index.sync(&*target, &layout)?;
        Ok(MirrorReader { target, layout, index })
    }

    pub fn contains(&self, hash: &str) -> Result<bool> {
        Ok(self.index.contains(hash) || self.target.exists(&self.layout.blob(hash), READ_TIMEOUT)?)
    }

    /// The blob's ciphertext, checked against its hash.
    pub fn read(&self, hash: &str) -> Result<Vec<u8>> {
        let bytes = match self.index.locate(hash) {
            Some((pack, offset, len)) => {
                let key = if pack == OPEN { self.layout.open_pack() } else { self.layout.pack(pack) };
                self.target.get_range(&key, offset, u64::from(len), READ_TIMEOUT)?
            }
            None => self.target.get(&self.layout.blob(hash), READ_TIMEOUT)?,
        };
        let bytes = bytes.ok_or_else(|| Error::NotFound(hash.to_string()))?;
        if crypto::hash_hex(&bytes) == hash {
            Ok(bytes)
        } else {
            Err(Error::Format(format!("blob {} came back with different content", &hash[..12])))
        }
    }

    pub fn index(&self) -> &PackIndex {
        &self.index
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mirror::lease::NoGate;
    use crate::mirror::target::MemoryTarget;
    use std::sync::atomic::Ordering::Relaxed;

    fn blob(n: u8, len: usize) -> (String, Vec<u8>) {
        let body = vec![n; len];
        (crypto::hash_hex(&body), body)
    }

    fn layout() -> Layout {
        Layout::new("", "v")
    }

    fn packs(target: &Arc<MemoryTarget>, size: usize, cache: Option<PathBuf>) -> Packs {
        let mut index = PackIndex::default();
        index.sync(&**target, &layout()).unwrap();
        Packs::new(target.clone(), layout(), Arc::new(NoGate), size, index, cache)
    }

    fn add(packs: &Packs, n: u8, len: usize) {
        let (hash, body) = blob(n, len);
        packs.add(&hash, body).unwrap();
    }

    fn open_index(target: &Arc<MemoryTarget>) -> OpenIndex {
        decode_open_index(&target.read("v/ctl/open").unwrap()).unwrap()
    }

    #[test]
    fn a_pack_is_named_by_its_hash_keeps_the_order_given_and_scans_back() {
        let blobs = vec![blob(3, 10), blob(1, 20), blob(2, 0)];

        let built = build_pack(blobs.clone()).unwrap();

        assert_eq!(built.name, crypto::hash_hex(&built.bytes));
        assert!(built.bytes.starts_with(b"TRUHPAK1"));
        assert_eq!(scan_pack(&built.bytes).unwrap(), built.entries);
        let hashes: Vec<String> = built.entries.iter().map(|e| hex::encode(e.hash)).collect();
        assert_eq!(hashes, blobs.iter().map(|b| b.0.clone()).collect::<Vec<_>>());
        for (e, b) in built.entries.iter().zip(&blobs) {
            assert_eq!(b.1, built.bytes[e.offset as usize..e.offset as usize + e.len as usize]);
        }
        verify_pack(&built.bytes, &built.entries).unwrap();
    }

    #[test]
    fn framing_that_is_broken_is_refused() {
        let built = build_pack(vec![blob(1, 50)]).unwrap();
        assert!(scan_pack(&built.bytes[..built.bytes.len() - 1]).is_err());
        assert!(scan_pack(&built.bytes[..12]).is_err());
        assert!(scan_pack(b"NOTAPACK").is_err());
        let index = encode_index(&built.entries);
        assert_eq!(decode_index(&index).unwrap(), built.entries);
        assert!(decode_index(&index[..index.len() - 1]).is_err());
        assert!(decode_index(b"TRUHPAK1").is_err());
        assert!(build_pack(vec![("nothex".into(), vec![1])]).is_err());
        let open = OpenIndex { len: 99, hash: [7; 32], entries: built.entries };
        assert_eq!(decode_open_index(&encode_open_index(&open)).unwrap(), open);
        assert!(decode_open_index(&encode_open_index(&open)[..30]).is_err());
    }

    #[test]
    fn a_blob_that_changed_after_it_was_read_is_refused_before_it_is_written() {
        let target = MemoryTarget::new();
        let packs = packs(&target, 1 << 20, None);
        let (hash, mut body) = blob(1, 100);
        body[50] ^= 1;

        assert!(matches!(packs.add(&hash, body), Err(Error::Format(_))));
        assert_eq!(packs.position(), 0);

        let built = build_pack(vec![blob(2, 100)]).unwrap();
        let mut damaged = built.bytes.clone();
        damaged[60] ^= 1;
        assert!(matches!(verify_pack(&damaged, &built.entries), Err(Error::Format(_))), "a pack put together wrongly is not written");
    }

    #[test]
    fn what_a_device_remembers_reads_back_and_a_damaged_file_is_ignored() {
        let dir = std::env::temp_dir().join(format!("bunkerli_packs_{}", std::process::id()));
        let file = dir.join("m.packs");
        let built = build_pack(vec![blob(1, 30), blob(2, 40)]).unwrap();
        let mut index = PackIndex::default();
        index.add(&built.name, built.entries.clone());
        index.save(&file).unwrap();

        let back = PackIndex::load(&file);

        assert_eq!((back.packs(), back.blobs()), (1, 2));
        let first = hex::encode(built.entries[0].hash);
        assert_eq!(back.locate(&first), Some((built.name.as_str(), built.entries[0].offset, built.entries[0].len)));
        let bytes = std::fs::read(&file).unwrap();
        std::fs::write(&file, &bytes[..bytes.len() - 3]).unwrap();
        assert_eq!(PackIndex::load(&file).packs(), 0);
        assert_eq!(PackIndex::load(&dir.join("missing")).packs(), 0);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn sync_reads_the_indexes_it_does_not_know_and_forgets_the_ones_the_mirror_lost() {
        let target = MemoryTarget::new();
        let layout = layout();
        let a = build_pack(vec![blob(1, 30)]).unwrap();
        let b = build_pack(vec![blob(2, 30)]).unwrap();
        target.insert(&layout.pack_index(&a.name), &encode_index(&a.entries));
        target.insert(&layout.pack_index(&b.name), &encode_index(&b.entries));
        let open = build_pack(vec![blob(3, 30)]).unwrap();
        let described = OpenIndex { len: open.bytes.len() as u64, hash: crypto::digest(&open.bytes), entries: open.entries.clone() };
        target.insert(&layout.open_index(), &encode_open_index(&described));
        let mut index = PackIndex::default();

        assert_eq!(index.sync(&*target, &layout).unwrap(), 2);
        assert_eq!(index.sync(&*target, &layout).unwrap(), 0, "nothing new to read");
        assert!(index.contains(&blob(1, 30).0) && index.contains(&blob(2, 30).0) && index.contains(&blob(3, 30).0));
        assert_eq!(index.locate(&blob(3, 30).0).map(|l| l.0), Some(OPEN));

        target.remove(&layout.pack_index(&a.name));
        target.remove(&layout.open_index());
        index.sync(&*target, &layout).unwrap();
        assert!(!index.contains(&blob(1, 30).0), "an index that is gone is not believed from memory");
        assert!(!index.contains(&blob(3, 30).0));
        assert!(index.contains(&blob(2, 30).0));
    }

    #[test]
    fn small_blobs_go_into_the_open_pack_which_grows_by_appending_across_batches() {
        let target = MemoryTarget::new();
        let first = packs(&target, 1 << 20, None);
        add(&first, 1, 60);
        add(&first, 2, 70);
        assert_eq!((first.position(), first.durable()), (2, 0), "waiting");
        assert!(target.keys().is_empty());
        first.seal_all().unwrap();
        assert_eq!(first.durable(), 2);
        let (pack_a, index_a) = (target.read("v/packs/open").unwrap(), open_index(&target));
        assert!(target.keys_with("/packs/").len() == 1 && target.keys_with("/ctl/pack/").is_empty(), "nothing sealed yet");

        let second = packs(&target, 1 << 20, None);
        add(&second, 3, 80);
        second.seal_all().unwrap();

        let (pack_b, index_b) = (target.read("v/packs/open").unwrap(), open_index(&target));
        assert!(pack_b.starts_with(&pack_a), "records are only ever added at the end");
        assert_eq!(index_b.entries.len(), 3);
        assert_eq!(&index_b.entries[..2], &index_a.entries[..], "an older index is still right for the newer pack");
        verify_pack(&pack_b, &index_b.entries).unwrap();
        assert_eq!(index_b.len as usize, pack_b.len());
        assert_eq!(index_b.hash, crypto::digest(&pack_b));
        for n in 1..=3 {
            assert!(second.contains(&blob(n, 60 + 10 * (n as usize - 1)).0));
        }
    }

    #[test]
    fn a_full_open_pack_is_sealed_under_its_hash_and_the_open_pack_starts_again() {
        let target = MemoryTarget::new();
        let writer = packs(&target, 300, None);

        for n in 0..4u8 {
            add(&writer, n, 60);
        }

        assert_eq!(writer.durable(), 4, "the fourth filled it");
        let sealed: Vec<String> = target.keys_with("/ctl/pack/");
        assert_eq!(sealed.len(), 1);
        let name = sealed[0].rsplit('/').next().unwrap().to_string();
        let bytes = target.read(&format!("v/packs/{}/{name}", &name[..2])).unwrap();
        assert_eq!(crypto::hash_hex(&bytes), name);
        assert_eq!(decode_index(&target.read(&sealed[0]).unwrap()).unwrap(), scan_pack(&bytes).unwrap());
        assert!(open_index(&target).entries.is_empty(), "the open pack starts again");

        add(&writer, 9, 60);
        writer.seal_all().unwrap();
        assert_eq!(open_index(&target).entries.len(), 1);
        assert!(writer.contains(&blob(0, 60).0), "what was sealed is still found");
        assert_eq!((writer.written.load(Relaxed), writer.appended.load(Relaxed)), (1, 2));
    }

    #[test]
    fn the_open_pack_is_believed_only_as_far_as_its_index_says_so_a_write_that_died_leaves_no_trace() {
        let target = MemoryTarget::new();
        let one = packs(&target, 1 << 20, None);
        add(&one, 1, 60);
        one.seal_all().unwrap();
        target.fail_puts_when(|key, _| key == "v/ctl/open");
        let two = packs(&target, 1 << 20, None);
        add(&two, 2, 60);
        assert!(two.seal_all().is_err());
        assert!(target.read("v/packs/open").unwrap().len() > open_index(&target).len as usize, "the pack got longer, its index did not");
        target.stop_failing();

        let three = packs(&target, 1 << 20, None);
        assert!(!three.contains(&blob(2, 60).0), "not claimed: it was never indexed");
        add(&three, 3, 60);
        three.seal_all().unwrap();

        let open = open_index(&target);
        let pack = target.read("v/packs/open").unwrap();
        assert_eq!(open.entries.len(), 2);
        assert_eq!(open.len as usize, pack.len(), "the stray bytes were dropped");
        verify_pack(&pack, &open.entries).unwrap();
        let reader = MirrorReader::open(target.clone(), layout()).unwrap();
        assert_eq!(reader.read(&blob(1, 60).0).unwrap(), blob(1, 60).1);
        assert_eq!(reader.read(&blob(3, 60).0).unwrap(), blob(3, 60).1);
        assert!(matches!(reader.read(&blob(2, 60).0), Err(Error::NotFound(_))));
    }

    #[test]
    fn a_copy_of_the_open_pack_on_the_device_is_used_only_when_it_is_the_current_one() {
        let dir = std::env::temp_dir().join(format!("bunkerli_open_{}", std::process::id()));
        let cache = dir.join("m.open");
        std::fs::create_dir_all(&dir).unwrap();
        let target = MemoryTarget::new();
        let one = packs(&target, 1 << 20, Some(cache.clone()));
        add(&one, 1, 500);
        one.seal_all().unwrap();
        assert!(cache.exists());

        let before = target.gets.load(Relaxed);
        let two = packs(&target, 1 << 20, Some(cache.clone()));
        let after_sync = target.gets.load(Relaxed);
        add(&two, 2, 500);
        two.seal_all().unwrap();
        assert_eq!(target.gets.load(Relaxed), after_sync, "the copy on the device was current: nothing downloaded ({before})");

        let mut bytes = std::fs::read(&cache).unwrap();
        bytes[20] ^= 1;
        std::fs::write(&cache, &bytes).unwrap();
        let three = packs(&target, 1 << 20, Some(cache.clone()));
        let after_sync = target.gets.load(Relaxed);
        add(&three, 3, 500);
        three.seal_all().unwrap();
        assert_eq!(target.gets.load(Relaxed), after_sync + 1, "a damaged copy is not used: the open pack was downloaded");
        assert_eq!(open_index(&target).entries.len(), 3);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_partly_filled_batch_stays_waiting_until_it_is_sealed_and_blobs_in_it_count_as_there() {
        let target = MemoryTarget::new();
        let packs = packs(&target, 1 << 20, None);
        let one = blob(1, 60);

        packs.add(&one.0, one.1.clone()).unwrap();
        packs.add(&one.0, one.1).unwrap();

        assert_eq!((packs.position(), packs.durable()), (1, 0), "a blob added twice counts once");
        assert!(packs.contains(&one.0));
        assert!(target.keys().is_empty(), "nothing written yet");
        packs.seal_all().unwrap();
        assert_eq!((packs.position(), packs.durable()), (1, 1));
        assert_eq!(target.keys().len(), 2, "the open pack and its index");
        packs.seal_all().unwrap();
        assert_eq!(target.keys().len(), 2, "nothing waiting, nothing to write");
    }

    #[test]
    fn a_write_that_fails_poisons_the_ones_after_it_and_nothing_it_held_becomes_durable() {
        let target = MemoryTarget::new();
        target.fail_puts_when(|key, _| key.contains("/packs/"));
        let writer = packs(&target, 300, None);

        for n in 0..3u8 {
            add(&writer, n, 60);
        }
        assert!(writer.add(&blob(3, 60).0, blob(3, 60).1).is_err(), "the batch that filled the pack could not be written");
        assert!(writer.add(&blob(4, 60).0, blob(4, 60).1).is_err());
        assert!(writer.seal_all().is_err());

        assert_eq!(writer.durable(), 0);
        assert!(target.keys().is_empty());
    }

    fn sealed_indexes(target: &MemoryTarget, from: usize, count: usize) -> Vec<Built> {
        (from..from + count)
            .map(|i| {
                let built = build_pack(vec![blob((i % 250) as u8, 10 + i)]).unwrap();
                target.insert(&layout().pack_index(&built.name), &encode_index(&built.entries));
                built
            })
            .collect()
    }

    struct FailingGets {
        inner: Arc<MemoryTarget>,
        after: u64,
        seen: AtomicU64,
    }

    impl MirrorTarget for FailingGets {
        fn exists(&self, key: &str, timeout: Duration) -> Result<bool> {
            self.inner.exists(key, timeout)
        }
        fn get(&self, key: &str, timeout: Duration) -> Result<Option<Vec<u8>>> {
            if self.seen.fetch_add(1, Relaxed) >= self.after {
                return Err(Error::Network("dropped".into()));
            }
            self.inner.get(key, timeout)
        }
        fn put(&self, key: &str, bytes: &[u8], timeout: Duration) -> Result<()> {
            self.inner.put(key, bytes, timeout)
        }
        fn list(&self, prefix: &str, timeout: Duration) -> Result<Vec<String>> {
            self.inner.list(prefix, timeout)
        }
    }

    #[test]
    fn a_long_read_of_the_indexes_says_how_far_it_got_and_a_cut_short_one_keeps_what_it_read() {
        let target = MemoryTarget::new();
        sealed_indexes(&target, 0, 40);
        let failing = FailingGets { inner: target.clone(), after: 25, seen: AtomicU64::new(0) };
        let seen = Mutex::new((0, 0));
        let mut index = PackIndex::default();

        let result = index.sync_with(
            &failing,
            &layout(),
            &|done, total| {
                let mut seen = seen.lock().unwrap();
                *seen = (done.max(seen.0), total);
            },
            &mut |_| {},
        );

        assert!(result.is_err());
        assert_eq!(index.packs(), 25, "every index read before the failure is kept");
        assert_eq!(seen.lock().unwrap().1, 40);
        assert_eq!(index.sync(&*target, &layout()).unwrap(), 15, "the next sync reads only the rest");
    }

    #[test]
    fn a_writer_gathers_the_indexes_into_pack_sets_and_a_new_reader_takes_those_instead() {
        let target = MemoryTarget::new();
        sealed_indexes(&target, 0, SET_EVERY + 44);
        let writer = packs(&target, 1 << 16, None);

        writer.write_sets().unwrap();

        let sets = target.keys_with("ctl/packset/");
        assert_eq!(sets.len(), 1);
        assert!(SetName::parse(sets[0].rsplit('/').next().unwrap()).unwrap().full);
        let before = target.gets.load(Relaxed);
        let mut reader = PackIndex::default();
        reader.sync(&*target, &layout()).unwrap();
        assert_eq!(reader.packs(), SET_EVERY + 44);
        assert!(target.gets.load(Relaxed) - before <= 2, "one set and the open index, not an index per pack");
        writer.write_sets().unwrap();
        assert_eq!(target.keys_with("ctl/packset/").len(), 1, "nothing new to gather");

        let newer = sealed_indexes(&target, 1000, SET_EVERY);
        let writer = packs(&target, 1 << 16, None);
        writer.write_sets().unwrap();
        let sets: Vec<SetName> = target.keys_with("ctl/packset/").iter().filter_map(|k| SetName::parse(k.rsplit('/').next().unwrap())).collect();
        assert_eq!((sets.len(), sets.iter().filter(|s| s.full).count()), (2, 1), "the new packs went into a delta");

        target.remove(&layout().pack_index(&newer[0].name));
        let before = target.gets.load(Relaxed);
        let mut reader = PackIndex::default();
        reader.sync(&*target, &layout()).unwrap();
        assert_eq!(reader.packs(), 2 * SET_EVERY + 43, "a pack the mirror no longer lists is not taken from a set");
        assert!(target.gets.load(Relaxed) - before <= 3);
    }

    #[test]
    fn the_device_file_is_shared_so_saves_merge_and_an_old_per_scope_file_is_folded_in() {
        let dir = std::env::temp_dir().join(format!("bunkerli_packs_shared_{}", std::process::id()));
        let file = dir.join("shared.packs");
        let (a, b, c) = (build_pack(vec![blob(1, 30)]).unwrap(), build_pack(vec![blob(2, 30)]).unwrap(), build_pack(vec![blob(3, 30)]).unwrap());
        let mut first = PackIndex::default();
        first.add(&a.name, a.entries.clone());
        first.covered.insert(a.name.clone());
        let mut second = PackIndex::default();
        second.add(&b.name, b.entries.clone());

        first.save(&file).unwrap();
        second.save(&file).unwrap();

        let back = PackIndex::load(&file);
        assert_eq!(back.packs(), 2, "the second app's save kept the first's packs");
        assert!(back.covered.contains(&a.name) && !back.covered.contains(&b.name));
        let old = dir.join("scope.packs");
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(&old, encode_packs(LOCAL_MAGIC_V1, &[(c.name.as_str(), c.entries.as_slice(), false)], false).unwrap()).unwrap();
        PackIndex::adopt(&old, &file, false).unwrap();
        assert_eq!(PackIndex::load(&file).packs(), 3, "the other scope's newer file is folded in");
        assert!(old.exists(), "and left for the older build that may still use it");
        PackIndex::adopt(&old, &file, true).unwrap();
        assert!(!old.exists(), "this scope's own old file is removed");
        PackIndex::adopt(&old, &file, true).unwrap();
        std::fs::remove_dir_all(dir).ok();
    }
}
