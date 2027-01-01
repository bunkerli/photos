use std::borrow::Cow;
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::node::{EntryKind, TreeEntry, entry_key, hex_or_text, normalize_name, text_of};
use crate::cbor::{self, Value};
use crate::error::{Error, Result};

pub struct DirRef {
    pub hash: String,
    pub count: u64,
}

pub struct DirEdit<L = TreeEntry> {
    pub name: String,
    pub entry: Option<L>,
}

pub struct DiffEntry<L = TreeEntry> {
    pub old: Option<L>,
    pub new: Option<L>,
}

/// What a prolly tree stores in its leaves: anything with a string key. The
/// key decides the order (see [`cmp_key`]) and where node boundaries fall.
/// A pointer from an internal node to a child, as a node codec sees it.
pub struct PointerRef<'a> {
    pub key: &'a str,
    pub hash: &'a str,
    pub count: u64,
}

pub struct Pointer {
    pub key: String,
    pub hash: String,
    pub count: u64,
}

pub enum DecodedNode<L> {
    Leaves(Vec<L>),
    Pointers(u32, Vec<Pointer>),
}

pub trait Leaf: Clone {
    fn key(&self) -> Cow<'_, str>;

    /// What edits and lookups call the leaf by. For most trees it is the key itself.
    fn name(&self) -> &str;

    /// Every key a leaf called `name` could have, the likeliest first (a lookup tries them in
    /// this order).
    fn keys_for(name: &str) -> Vec<String> {
        vec![name.to_string()]
    }

    fn normalize(name: &str) -> Cow<'_, str> {
        Cow::Borrowed(name)
    }

    fn normalized(self) -> Self {
        self
    }

    /// Whether `self` is a change from `old`, both under the same key.
    fn differs(&self, old: &Self) -> bool;

    /// What replaces `old` when an edit upserts `self` over it and the caller
    /// asked to keep existing identities.
    fn carry_identity(&self, _old: &Self) -> Self {
        self.clone()
    }

    /// The node formats: how a leaf node of these entries and an internal node are written and
    /// read. Their bytes are hashed, so an encoding must be deterministic.
    fn encode_leaves(entries: &[&Self]) -> Result<Vec<u8>>;

    fn encode_pointers(level: u32, pointers: &[PointerRef<'_>]) -> Result<Vec<u8>>;

    fn decode_node(hash: &str, bytes: &[u8]) -> Result<DecodedNode<Self>>;
}

impl Leaf for TreeEntry {
    fn key(&self) -> Cow<'_, str> {
        Cow::Owned(entry_key(self.kind, &self.name))
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn keys_for(name: &str) -> Vec<String> {
        vec![entry_key(EntryKind::File, name), entry_key(EntryKind::Dir, name)]
    }

    fn normalize(name: &str) -> Cow<'_, str> {
        normalize_name(name)
    }

    fn normalized(self) -> Self {
        match normalize_name(&self.name) {
            Cow::Borrowed(_) => self,
            Cow::Owned(name) => TreeEntry { name, ..self },
        }
    }

    /// Unresolved versions count: a merge or a resolve can change them alone, and every device
    /// must see that.
    fn differs(&self, old: &Self) -> bool {
        self.hash != old.hash || self.kind != old.kind || self.conflicts != old.conflicts
    }

    fn carry_identity(&self, old: &Self) -> Self {
        if old.kind == self.kind && old.id.is_some() { self.with_id(old.id.clone()) } else { self.clone() }
    }

    fn encode_leaves(entries: &[&Self]) -> Result<Vec<u8>> {
        Ok(cbor_node(0, entries.iter().map(|e| e.to_cbor()).collect()))
    }

    fn encode_pointers(level: u32, pointers: &[PointerRef<'_>]) -> Result<Vec<u8>> {
        Ok(cbor_node(level, cbor_pointers(pointers)))
    }

    fn decode_node(hash: &str, bytes: &[u8]) -> Result<DecodedNode<Self>> {
        let (level, items) = cbor_decode_node(hash, bytes, "directory")?;
        if level == 0 {
            return Ok(DecodedNode::Leaves(items.into_iter().map(TreeEntry::from_cbor).collect::<Result<_>>()?));
        }
        Ok(DecodedNode::Pointers(level, cbor_decode_pointers(items)?))
    }
}

pub const CBOR_NODE_FORMAT: u64 = 2;

/// A node as canonical CBOR: `[2, level, items]`, the leading 2 being the node format.
pub fn cbor_node(level: u32, items: Vec<Value>) -> Vec<u8> {
    cbor::encode(&Value::Array(vec![Value::Uint(CBOR_NODE_FORMAT), Value::Uint(level as u64), Value::Array(items)]))
}

/// An internal node's items: `[last key, child hash (32 bytes), entry count]`.
pub fn cbor_pointers(pointers: &[PointerRef<'_>]) -> Vec<Value> {
    pointers
        .iter()
        .map(|p| Value::Array(vec![Value::Text(p.key.to_string()), hex_or_text(p.hash), Value::Uint(p.count)]))
        .collect()
}

pub fn cbor_decode_node(hash: &str, bytes: &[u8], what: &str) -> Result<(u32, Vec<Value>)> {
    let bad = || Error::Format(format!("{what} node {hash} is not in this version's format; the vault must be recreated"));
    let Ok(Value::Array(parts)) = cbor::decode(bytes) else { return Err(bad()) };
    let Ok([Value::Uint(CBOR_NODE_FORMAT), Value::Uint(level), Value::Array(items)]) = <[Value; 3]>::try_from(parts) else {
        return Err(bad());
    };
    Ok((u32::try_from(level).map_err(|_| bad())?, items))
}

pub fn cbor_decode_pointers(items: Vec<Value>) -> Result<Vec<Pointer>> {
    items
        .into_iter()
        .map(|item| match item {
            Value::Array(triple) => match <[Value; 3]>::try_from(triple) {
                Ok([Value::Text(key), hash, Value::Uint(count)]) => Ok(Pointer { key, hash: text_of(hash)?, count }),
                _ => Err(Error::Format("a pointer is not [key, hash, count]".into())),
            },
            _ => Err(Error::Format("a pointer is not [key, hash, count]".into())),
        })
        .collect()
}

/// A record of a generic index tree: an ordered string key and a small JSON
/// value. Nothing random or time-dependent may go in `v`, so the same records
/// always give the same root hash.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct IndexRecord {
    pub k: String,
    pub v: serde_json::Value,
}

impl Leaf for IndexRecord {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.k)
    }

    fn name(&self) -> &str {
        &self.k
    }

    fn differs(&self, old: &Self) -> bool {
        self.v != old.v
    }

    fn encode_leaves(entries: &[&Self]) -> Result<Vec<u8>> {
        json_encode_leaves(entries)
    }

    fn encode_pointers(level: u32, pointers: &[PointerRef<'_>]) -> Result<Vec<u8>> {
        json_encode_pointers(level, pointers)
    }

    fn decode_node(hash: &str, bytes: &[u8]) -> Result<DecodedNode<Self>> {
        json_decode_node(hash, bytes)
    }
}

pub const DEFAULT_ONE_IN: u32 = 128;

/// Where a tree's nodes come from and go to.
pub trait NodeStore: Send + Sync {
    fn read(&self, hash: &str) -> Result<Vec<u8>>;
    fn prefetch(&self, hashes: &[String]) -> Result<()> {
        for hash in hashes { self.read(hash)?; }
        Ok(())
    }
    fn write(&self, plaintext: &[u8]) -> Result<String>;
}

/// Directory names sort by UTF-16 code unit, as they always have in this
/// format; Rust's default `str` order (UTF-8 bytes / code points) differs for
/// characters outside the basic plane.
pub fn cmp_key(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

#[derive(Clone)]
enum Body<L> {
    Entry(L),
    Pointer(String),
}

#[derive(Clone)]
struct Item<L> {
    key: String,
    count: u64,
    body: Body<L>,
}

impl<L: Leaf> Item<L> {
    fn entry(e: L) -> Item<L> {
        Item { key: e.key().into_owned(), count: 1, body: Body::Entry(e) }
    }

    fn entry_ref(&self) -> &L {
        match &self.body {
            Body::Entry(e) => e,
            Body::Pointer(_) => unreachable!("pointer item where an entry was expected"),
        }
    }

    fn hash(&self) -> &str {
        match &self.body {
            Body::Pointer(h) => h,
            Body::Entry(_) => unreachable!("entry item where a pointer was expected"),
        }
    }
}

struct Node<L> {
    level: u32,
    items: Vec<Item<L>>,
    hash: String,
}

impl<L> Node<L> {
    fn last_key(&self) -> &str {
        self.items.last().map(|i| i.key.as_str()).unwrap_or("")
    }

    fn count(&self) -> u64 {
        self.items.iter().map(|i| i.count).sum()
    }
}

#[derive(Serialize)]
struct LeafJson<'a, L> {
    l: u32,
    e: Vec<&'a L>,
}

#[derive(Serialize)]
struct PtrJson<'a> {
    k: &'a str,
    h: &'a str,
    n: u64,
}

#[derive(Serialize)]
struct InternalJson<'a> {
    l: u32,
    c: Vec<PtrJson<'a>>,
}

#[derive(Deserialize)]
struct RawPtr {
    k: String,
    h: String,
    n: u64,
}

#[derive(Deserialize)]
struct RawNode<L> {
    l: Option<u32>,
    e: Option<Vec<L>>,
    c: Option<Vec<RawPtr>>,
}

fn json_encode_leaves<L: Serialize>(entries: &[&L]) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec(&LeafJson { l: 0, e: entries.to_vec() })?)
}

fn json_encode_pointers(level: u32, pointers: &[PointerRef<'_>]) -> Result<Vec<u8>> {
    let c = pointers.iter().map(|p| PtrJson { k: p.key, h: p.hash, n: p.count }).collect();
    Ok(serde_json::to_vec(&InternalJson { l: level, c })?)
}

fn json_decode_node<L: serde::de::DeserializeOwned>(hash: &str, bytes: &[u8]) -> Result<DecodedNode<L>> {
    let raw: RawNode<L> = serde_json::from_slice(bytes)?;
    let Some(level) = raw.l else {
        return Err(Error::Format(format!(
            "Directory node {hash} is not in the prolly-tree format — this vault predates it and must be recreated."
        )));
    };
    Ok(if level == 0 {
        DecodedNode::Leaves(raw.e.unwrap_or_default())
    } else {
        DecodedNode::Pointers(
            level,
            raw.c.unwrap_or_default().into_iter().map(|p| Pointer { key: p.k, hash: p.h, count: p.n }).collect(),
        )
    })
}

type LevelEdit<L> = (String, Option<Item<L>>);

/// A directory stored as a prolly tree; see the Dart `DirTree` for the full
/// description. The structure is canonical: whether an item ends a node
/// depends only on its own name and level, so the same entries always give
/// the same root hash.
pub struct DirTree<L = TreeEntry> {
    store: Arc<dyn NodeStore>,
    one_in: u32,
    cache: RefCell<HashMap<String, Arc<Node<L>>>>,
    read_hashes: RefCell<HashSet<String>>,
}

impl<L: Leaf> DirTree<L> {
    pub fn new(store: Arc<dyn NodeStore>, one_in: u32) -> DirTree<L> {
        DirTree { store, one_in, cache: RefCell::new(HashMap::new()), read_hashes: RefCell::new(HashSet::new()) }
    }

    fn is_boundary(&self, level: u32, key: &str) -> bool {
        let mut h: u32 = 0x811C_9DC5 ^ ((level as u64 * 0x9E37_79B1) & 0xFFFF_FFFF) as u32;
        for unit in key.encode_utf16() {
            h ^= (unit & 0xFF) as u32;
            h = h.wrapping_mul(0x0100_0193);
            h ^= (unit >> 8) as u32;
            h = h.wrapping_mul(0x0100_0193);
        }
        h ^= h >> 16;
        h = h.wrapping_mul(0x85EB_CA6B);
        h ^= h >> 13;
        h = h.wrapping_mul(0xC2B2_AE35);
        h ^= h >> 16;
        (h as u64) < (0x1_0000_0000u64 / self.one_in as u64)
    }

    fn encode(node_level: u32, items: &[Item<L>]) -> Result<Vec<u8>> {
        if node_level == 0 {
            let entries: Vec<&L> = items.iter().map(|i| i.entry_ref()).collect();
            L::encode_leaves(&entries)
        } else {
            let pointers: Vec<PointerRef<'_>> =
                items.iter().map(|i| PointerRef { key: &i.key, hash: i.hash(), count: i.count }).collect();
            L::encode_pointers(node_level, &pointers)
        }
    }

    fn parse(hash: &str, bytes: &[u8]) -> Result<Node<L>> {
        let (level, items) = match L::decode_node(hash, bytes)? {
            DecodedNode::Leaves(entries) => (0, entries.into_iter().map(Item::entry).collect()),
            DecodedNode::Pointers(level, pointers) => (
                level,
                pointers.into_iter().map(|p| Item { key: p.key, count: p.count, body: Body::Pointer(p.hash) }).collect(),
            ),
        };
        Ok(Node { level, items, hash: hash.to_string() })
    }

    fn load(&self, hash: &str) -> Result<Arc<Node<L>>> {
        self.read_hashes.borrow_mut().insert(hash.to_string());
        if let Some(node) = self.cache.borrow().get(hash) {
            return Ok(node.clone());
        }
        let node = Arc::new(Self::parse(hash, &self.store.read(hash)?)?);
        self.cache.borrow_mut().insert(hash.to_string(), node.clone());
        Ok(node)
    }

    pub(crate) fn prefetch<'a>(&self, hashes: impl Iterator<Item = &'a str>) -> Result<()> {
        let missing: Vec<String> = {
            let cache = self.cache.borrow();
            hashes.filter(|h| !cache.contains_key(*h)).map(str::to_string).collect::<HashSet<_>>().into_iter().collect()
        };
        self.store.prefetch(&missing)
    }

    pub fn read_hashes(&self) -> HashSet<String> { self.read_hashes.borrow().clone() }

    fn write_node(&self, level: u32, items: Vec<Item<L>>) -> Result<Arc<Node<L>>> {
        let hash = self.store.write(&Self::encode(level, &items)?)?;
        let node = Arc::new(Node { level, items, hash: hash.clone() });
        self.cache.borrow_mut().insert(hash, node.clone());
        Ok(node)
    }

    fn pointer(node: &Node<L>) -> Item<L> {
        Item { key: node.last_key().to_string(), count: node.count(), body: Body::Pointer(node.hash.clone()) }
    }

    fn dir_ref(node: &Arc<Node<L>>) -> DirRef {
        DirRef { hash: node.hash.clone(), count: node.count() }
    }

    fn chunk(&self, items: Vec<Item<L>>, level: u32) -> Vec<Vec<Item<L>>> {
        let mut chunks = Vec::new();
        let mut current = Vec::new();
        for item in items {
            let boundary = self.is_boundary(level, &item.key);
            current.push(item);
            if boundary {
                chunks.push(std::mem::take(&mut current));
            }
        }
        if !current.is_empty() {
            chunks.push(current);
        }
        chunks
    }

    // ---- build

    /// A later entry with the same (normalized) name replaces an earlier one.
    pub fn build(&self, entries: Vec<L>) -> Result<DirRef> {
        if entries.is_empty() {
            return Ok(Self::dir_ref(&self.write_node(0, Vec::new())?));
        }
        let mut by_name: HashMap<String, L> = HashMap::new();
        for e in entries {
            let e = e.normalized();
            by_name.insert(e.name().to_string(), e);
        }
        let mut items: Vec<Item<L>> = by_name.into_values().map(Item::entry).collect();
        items.sort_by(|a, b| cmp_key(&a.key, &b.key));
        Ok(Self::dir_ref(&self.build_up(items, 0)?))
    }

    fn build_up(&self, items: Vec<Item<L>>, mut level: u32) -> Result<Arc<Node<L>>> {
        let mut nodes = self.write_chunks(items, level)?;
        while nodes.len() > 1 {
            level += 1;
            let pointers = nodes.iter().map(|n| Self::pointer(n)).collect();
            nodes = self.write_chunks(pointers, level)?;
        }
        Ok(nodes.remove(0))
    }

    fn write_chunks(&self, items: Vec<Item<L>>, level: u32) -> Result<Vec<Arc<Node<L>>>> {
        self.chunk(items, level).into_iter().map(|c| self.write_node(level, c)).collect()
    }

    // ---- read

    pub fn count(&self, root: &str) -> Result<u64> {
        Ok(self.load(root)?.count())
    }

    pub fn read_all(&self, root: &str) -> Result<Vec<L>> {
        Ok(self.read_many(&[root.to_string()])?.remove(0))
    }

    pub fn read_many(&self, roots: &[String]) -> Result<Vec<Vec<L>>> {
        self.prefetch(roots.iter().map(String::as_str))?;
        let mut out = vec![Vec::new(); roots.len()];
        let mut nodes = roots.iter().enumerate().map(|(i, h)| Ok((i, self.load(h)?))).collect::<Result<Vec<_>>>()?;
        let mut rounds = 0;
        while !nodes.is_empty() {
            rounds += 1;
            self.prefetch(nodes.iter().filter(|(_, n)| n.level > 0).flat_map(|(_, n)| n.items.iter().map(|i| i.hash())))?;
            let mut next = Vec::new();
            for (owner, node) in nodes {
                if node.level == 0 {
                    out[owner].extend(node.items.iter().map(|i| i.entry_ref().clone()));
                } else {
                    for item in &node.items {
                        let child = self.load(item.hash())?;
                        if child.level >= node.level { return Err(Error::Format("invalid prolly tree level".into())); }
                        next.push((owner, child));
                    }
                }
            }
            nodes = next;
        }
        log::debug!("tree read: roots={}, frontier_rounds={rounds}, nodes={}", roots.len(), self.read_hashes.borrow().len());
        Ok(out)
    }

    pub fn lookup(&self, root: &str, name: &str) -> Result<Option<L>> {
        for key in L::keys_for(&L::normalize(name)) {
            if let Some(found) = self.lookup_key(root, &key)? {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    fn lookup_key(&self, root: &str, key: &str) -> Result<Option<L>> {
        let Some((node, _)) = self.locate(root, 0, key, false)? else { return Ok(None) };
        Ok(node.items.iter().find(|i| i.key == key).map(|i| i.entry_ref().clone()))
    }

    /// Up to `limit` records in key order, starting strictly after `after`
    /// (from the beginning when `None`). Reads only the nodes on the way down
    /// to `after` and the leaves it then walks, so a page costs a handful of
    /// fetches however large the tree is.
    pub fn scan(&self, root: &str, after: Option<&str>, limit: usize) -> Result<Vec<L>> {
        let mut out = Vec::new();
        self.scan_node(root, after, limit, &mut out)?;
        Ok(out)
    }

    fn scan_node(&self, hash: &str, after: Option<&str>, limit: usize, out: &mut Vec<L>) -> Result<()> {
        let node = self.load(hash)?;
        if node.level == 0 {
            for item in &node.items {
                if out.len() >= limit {
                    break;
                }
                if after.is_none_or(|a| cmp_key(&item.key, a) == Ordering::Greater) {
                    out.push(item.entry_ref().clone());
                }
            }
            return Ok(());
        }
        let start = match after {
            Some(a) => node.items.iter().position(|i| cmp_key(&i.key, a) == Ordering::Greater),
            None => Some(0),
        };
        let Some(start) = start else { return Ok(()) };
        for (n, item) in node.items[start..].iter().enumerate() {
            if out.len() >= limit {
                break;
            }
            if n == 0 {
                self.prefetch(node.items[start..].iter().take(3).map(|i| i.hash()))?;
            }
            self.scan_node(item.hash(), if n == 0 { after } else { None }, limit, out)?;
        }
        Ok(())
    }

    fn locate(&self, root: &str, level: u32, key: &str, strict_after: bool) -> Result<Option<(Arc<Node<L>>, bool)>> {
        let mut node = self.load(root)?;
        let mut is_last = true;
        while node.level > level {
            let found = node.items.iter().position(|i| {
                let c = cmp_key(&i.key, key);
                if strict_after { c == Ordering::Greater } else { c != Ordering::Less }
            });
            let idx = match found {
                Some(i) => i,
                None if strict_after => return Ok(None),
                None => node.items.len() - 1,
            };
            is_last = is_last && idx == node.items.len() - 1;
            let child = node.items[idx].hash().to_string();
            node = self.load(&child)?;
        }
        Ok(Some((node, is_last)))
    }

    // ---- mutate

    /// Edits by name: a name is one entry, so setting a file where a folder of that name is
    /// (or the other way round) replaces it.
    pub fn apply(&self, root: Option<&str>, edits: Vec<DirEdit<L>>, keep_existing_ids: bool) -> Result<DirRef> {
        let mut by_name: HashMap<String, Option<L>> = HashMap::new();
        for e in edits {
            by_name.insert(L::normalize(&e.name).into_owned(), e.entry.map(L::normalized));
        }
        let Some(root_hash) = root else {
            return self.build(by_name.into_values().flatten().collect());
        };
        let root_node = self.load(root_hash)?;

        let mut level_edits: Vec<LevelEdit<L>> = Vec::new();
        for (name, entry) in by_name {
            let new_key = entry.as_ref().map(|e| e.key().into_owned());
            let keys = L::keys_for(&name);
            if keys.len() == 1 {
                level_edits.push((new_key.unwrap_or_else(|| keys[0].clone()), entry.map(Item::entry)));
                continue;
            }
            for key in keys {
                if Some(&key) != new_key.as_ref() && self.lookup_key(root_hash, &key)?.is_some() {
                    level_edits.push((key, None));
                }
            }
            if let (Some(key), Some(e)) = (new_key, entry) {
                level_edits.push((key, Some(Item::entry(e))));
            }
        }
        level_edits.sort_by(|a, b| cmp_key(&a.0, &b.0));

        for level in 0..=root_node.level {
            if level_edits.is_empty() {
                return Ok(Self::dir_ref(&root_node));
            }
            let (chunks, parent_edits) = self.apply_level(root_hash, level, &level_edits, keep_existing_ids)?;
            if level == root_node.level {
                return self.finish(chunks, level);
            }
            level_edits = parent_edits;
        }
        unreachable!("the loop returns at the root level")
    }

    fn apply_level(
        &self,
        root: &str,
        level: u32,
        edits: &[LevelEdit<L>],
        keep_ids: bool,
    ) -> Result<(Vec<Arc<Node<L>>>, Vec<LevelEdit<L>>)> {
        let mut parent_edits: HashMap<String, Option<Item<L>>> = HashMap::new();
        let mut all_chunks: Vec<Arc<Node<L>>> = Vec::new();
        let mut i = 0;

        while i < edits.len() {
            let (first, mut is_last) = self.locate(root, level, &edits[i].0, false)?.expect("non-strict locate always finds a node");
            let mut window = vec![first.clone()];
            let mut items: Vec<Item<L>> = Vec::new();
            let up_to = if is_last { None } else { Some(first.last_key().to_string()) };
            i = Self::merge_edits(&first.items, edits, i, up_to.as_deref(), &mut items, keep_ids);

            let mut chunks = self.chunk(items.clone(), level);
            while !(items.is_empty() || is_last || self.is_boundary(level, &chunks.last().unwrap().last().unwrap().key)) {
                let last_key = window.last().unwrap().last_key().to_string();
                let Some((next, next_last)) = self.locate(root, level, &last_key, true)? else { break };
                window.push(next.clone());
                is_last = next_last;
                let up_to = if is_last { None } else { Some(next.last_key().to_string()) };
                i = Self::merge_edits(&next.items, edits, i, up_to.as_deref(), &mut items, keep_ids);
                chunks = self.chunk(items.clone(), level);
            }

            let mut nodes = Vec::new();
            for chunk in chunks {
                nodes.push(self.write_node(level, chunk)?);
            }

            let old_by_key: HashMap<&str, &str> = window.iter().map(|n| (n.last_key(), n.hash.as_str())).collect();
            let new_by_key: HashMap<&str, &str> = nodes.iter().map(|n| (n.last_key(), n.hash.as_str())).collect();
            for key in old_by_key.keys() {
                if !new_by_key.contains_key(key) {
                    parent_edits.insert(key.to_string(), None);
                }
            }
            for n in &nodes {
                if old_by_key.get(n.last_key()) != Some(&n.hash.as_str()) {
                    parent_edits.insert(n.last_key().to_string(), Some(Self::pointer(n)));
                }
            }
            all_chunks.extend(nodes);
        }

        let mut sorted: Vec<LevelEdit<L>> = parent_edits.into_iter().collect();
        sorted.sort_by(|a, b| cmp_key(&a.0, &b.0));
        Ok((all_chunks, sorted))
    }

    fn merge_edits(
        old: &[Item<L>],
        edits: &[LevelEdit<L>],
        mut i: usize,
        up_to: Option<&str>,
        out: &mut Vec<Item<L>>,
        keep_ids: bool,
    ) -> usize {
        let mut o = 0;
        loop {
            let has_edit = i < edits.len() && up_to.is_none_or(|u| cmp_key(&edits[i].0, u) != Ordering::Greater);
            if !has_edit {
                out.extend(old[o..].iter().cloned());
                return i;
            }
            let (key, item) = &edits[i];
            if o >= old.len() {
                if let Some(item) = item {
                    out.push(item.clone());
                }
                i += 1;
                continue;
            }
            match cmp_key(&old[o].key, key) {
                Ordering::Less => {
                    out.push(old[o].clone());
                    o += 1;
                }
                c => {
                    if let Some(item) = item {
                        out.push(if c == Ordering::Equal { Self::carry_id(&old[o], item, keep_ids) } else { item.clone() });
                    }
                    if c == Ordering::Equal {
                        o += 1;
                    }
                    i += 1;
                }
            }
        }
    }

    fn carry_id(old: &Item<L>, replacement: &Item<L>, keep: bool) -> Item<L> {
        if let (true, Body::Entry(o), Body::Entry(n)) = (keep, &old.body, &replacement.body) {
            return Item::entry(n.carry_identity(o));
        }
        replacement.clone()
    }

    fn finish(&self, chunks: Vec<Arc<Node<L>>>, level: u32) -> Result<DirRef> {
        if chunks.is_empty() {
            return Ok(Self::dir_ref(&self.write_node(0, Vec::new())?));
        }
        if chunks.len() == 1 {
            let mut root = chunks[0].clone();
            while root.level > 0 && root.items.len() == 1 {
                let child = root.items[0].hash().to_string();
                root = self.load(&child)?;
            }
            return Ok(Self::dir_ref(&root));
        }
        let pointers = chunks.iter().map(|c| Self::pointer(c)).collect();
        Ok(Self::dir_ref(&self.build_up(pointers, level + 1)?))
    }

    // ---- diff

    pub fn diff(&self, old_root: Option<&str>, new_root: Option<&str>) -> Result<Vec<DiffEntry<L>>> {
        let mut out = Vec::new();
        self.diff_each(old_root, new_root, |d| {
            out.push(d);
            ControlFlow::Continue(())
        })?;
        Ok(Self::pair_by_name(out))
    }

    /// The entries of [`Self::diff`] one changed region of leaves at a time, without pairing a
    /// file replaced by a folder of the same name (it comes as a removal and an addition).
    /// Stops reading the tree as soon as `visit` breaks.
    pub fn diff_each(&self, old_root: Option<&str>, new_root: Option<&str>, mut visit: impl FnMut(DiffEntry<L>) -> ControlFlow<()>) -> Result<()> {
        if old_root == new_root {
            return Ok(());
        }
        let a = match old_root { Some(r) => self.leaf_pointers(r)?, None => Vec::new() };
        let b = match new_root { Some(r) => self.leaf_pointers(r)?, None => Vec::new() };
        let (mut i, mut j) = (0, 0);

        while i < a.len() || j < b.len() {
            if i < a.len() && j < b.len() && a[i].hash() == b[j].hash() {
                i += 1;
                j += 1;
                continue;
            }
            let mut region_a = Vec::new();
            let mut region_b = Vec::new();
            while i < a.len() || j < b.len() {
                let non_empty = !region_a.is_empty() || !region_b.is_empty();
                if non_empty && i < a.len() && j < b.len() && a[i].hash() == b[j].hash() {
                    break;
                }
                if j >= b.len() || (i < a.len() && cmp_key(&a[i].key, &b[j].key) != Ordering::Greater) {
                    region_a.push(a[i].hash().to_string());
                    i += 1;
                } else {
                    region_b.push(b[j].hash().to_string());
                    j += 1;
                }
            }
            self.prefetch(region_a.iter().chain(&region_b).map(String::as_str))?;
            let mut old_entries: Vec<(String, L)> = Vec::new();
            for h in &region_a {
                for item in &self.load(h)?.items {
                    old_entries.push((item.key.clone(), item.entry_ref().clone()));
                }
            }
            let mut new_entries: Vec<(String, L)> = Vec::new();
            for h in &region_b {
                for item in &self.load(h)?.items {
                    new_entries.push((item.key.clone(), item.entry_ref().clone()));
                }
            }
            let old_map: HashMap<&str, &L> = old_entries.iter().map(|(k, e)| (k.as_str(), e)).collect();
            let new_map: HashMap<&str, &L> = new_entries.iter().map(|(k, e)| (k.as_str(), e)).collect();
            let mut names: Vec<&str> = old_map.keys().chain(new_map.keys()).copied().collect();
            names.sort_by(|a, b| cmp_key(a, b));
            names.dedup();
            for name in names {
                let (o, n) = (old_map.get(name), new_map.get(name));
                let changed = match (o, n) {
                    (Some(o), Some(n)) => n.differs(o),
                    _ => true,
                };
                if changed && visit(DiffEntry { old: o.map(|e| (*e).clone()), new: n.map(|e| (*e).clone()) }).is_break() {
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    /// A file replaced by a folder of the same name (or the reverse) sits under two keys, so it
    /// shows up as a removal and an addition; this makes it one change again.
    fn pair_by_name(changes: Vec<DiffEntry<L>>) -> Vec<DiffEntry<L>> {
        let mut out: Vec<DiffEntry<L>> = Vec::with_capacity(changes.len());
        let mut at: HashMap<String, usize> = HashMap::new();
        for d in changes {
            let name = d.old.as_ref().or(d.new.as_ref()).expect("a diff entry has a side").name().to_string();
            if let Some(&i) = at.get(&name) {
                let prev = &mut out[i];
                let (added, removed) = (prev.old.is_none() && prev.new.is_some(), prev.old.is_some() && prev.new.is_none());
                if added && d.old.is_some() && d.new.is_none() {
                    prev.old = d.old;
                    continue;
                }
                if removed && d.old.is_none() && d.new.is_some() {
                    prev.new = d.new;
                    continue;
                }
            }
            at.insert(name, out.len());
            out.push(d);
        }
        out
    }

    /// The hashes of the tree's leaves in key order, reading only its internal nodes.
    pub fn leaf_hashes(&self, root: &str) -> Result<Vec<String>> {
        Ok(self.leaf_pointers(root)?.iter().map(|i| i.hash().to_string()).collect())
    }

    fn leaf_pointers(&self, root: &str) -> Result<Vec<Item<L>>> {
        let root_node = self.load(root)?;
        if root_node.level == 0 {
            return Ok(vec![Self::pointer(&root_node)]);
        }
        let mut nodes = vec![root_node];
        while nodes[0].level > 1 {
            self.prefetch(nodes.iter().flat_map(|n| n.items.iter().map(|i| i.hash())))?;
            let mut next = Vec::new();
            for n in &nodes {
                for item in &n.items {
                    next.push(self.load(item.hash())?);
                }
            }
            nodes = next;
        }
        Ok(nodes.iter().flat_map(|n| n.items.iter().cloned()).collect())
    }
}

impl DirTree<TreeEntry> {
    /// The folder called `name`, in one descent: for walking a path, where anything else there
    /// is not a way through.
    pub fn lookup_dir(&self, root: &str, name: &str) -> Result<Option<TreeEntry>> {
        self.lookup_key(root, &entry_key(EntryKind::Dir, &normalize_name(name)))
    }
}

pub fn is_dir(entry: &TreeEntry) -> bool {
    entry.kind == EntryKind::Dir
}
