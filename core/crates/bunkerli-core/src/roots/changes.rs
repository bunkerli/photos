//! What differs between two versions of a root: the items (entries and photo records) that went,
//! changed or appeared, in an order that is safe to apply.

use std::collections::{HashMap, HashSet};

use crate::error::Result;
use crate::roots::placeholder::is_placeholder;
use crate::tree::children::TreeKind;
use crate::tree::dir_tree::{DecodedNode, IndexRecord, Leaf, Pointer};
use crate::tree::node::{EntryKind, TreeEntry};
use crate::tree::photo_index::PhotoRecord;
use crate::vault::Engine;

/// One item that appeared, went or changed under a followed folder.
pub enum OwnedItem {
    Entry { path: Vec<String>, entry: TreeEntry },
    Record { index: Vec<String>, record: PhotoRecord },
}

pub struct OwnedChange {
    pub old: Option<OwnedItem>,
    pub new: Option<OwnedItem>,
    pub uploaded: bool,
}

pub(crate) fn join(prefix: &[String], name: &str) -> Vec<String> {
    let mut p = prefix.to_vec();
    p.push(name.to_string());
    p
}

fn dir_at(reader: &Engine, root: Option<&str>, under: &[String]) -> Result<Option<String>> {
    let Some(root) = root else { return Ok(None) };
    if under.is_empty() {
        return Ok(Some(root.to_string()));
    }
    Ok(reader.lookup_path(root, under)?.filter(|e| e.kind == EntryKind::Dir).map(|e| e.hash))
}

fn subtrees(reader: &Engine, mut pending: Vec<(Vec<String>, TreeEntry, bool)>, out: &mut Vec<OwnedChange>) -> Result<()> {
    while !pending.is_empty() {
        let hashes = pending.iter().filter(|(_, e, _)| e.kind != EntryKind::File).map(|(_, e, _)| e.hash.clone()).collect::<Vec<_>>();
        reader.prefetch_nodes(&hashes)?;
        let dirs = pending.iter().filter(|(_, e, _)| e.kind == EntryKind::Dir).map(|(_, e, _)| e.hash.clone()).collect::<Vec<_>>();
        let indexes = pending.iter().filter(|(_, e, _)| e.kind == EntryKind::Index).map(|(_, e, _)| e.hash.clone()).collect::<Vec<_>>();
        let mut dir_entries = reader.read_dirs(&dirs)?.into_iter();
        let mut photo_records = reader.photo_reads(&indexes)?.into_iter();
        let mut next = Vec::new();
        for (path, entry, gone) in pending {
            let change = |item| if gone { OwnedChange { old: Some(item), new: None, uploaded: false } }
                else { OwnedChange { old: None, new: Some(item), uploaded: false } };
            out.push(change(OwnedItem::Entry { path: path.clone(), entry: entry.clone() }));
            match entry.kind {
                EntryKind::Dir => {
                    for child in dir_entries.next().unwrap() { next.push((join(&path, &child.name), child, gone)); }
                }
                EntryKind::Index => {
                    for record in photo_records.next().unwrap() { out.push(change(OwnedItem::Record { index: path.clone(), record })); }
                }
                EntryKind::File => {}
            }
        }
        pending = next;
    }
    Ok(())
}

fn diff_dirs(reader: &Engine, old: Option<&str>, new: Option<&str>, prefix: &[String], out: &mut Vec<OwnedChange>) -> Result<()> {
    if old == new {
        return Ok(());
    }
    let changes = reader.diff(old, new)?;
    let hashes = changes.iter().filter(|d| !matches!((&d.old, &d.new), (Some(o), Some(n)) if o.kind == n.kind && o.hash == n.hash)).flat_map(|d| d.old.iter().chain(&d.new)).filter(|e| e.kind != EntryKind::File).map(|e| e.hash.clone()).collect::<Vec<_>>();
    reader.prefetch_nodes(&hashes)?;
    let mut pending = Vec::new();
    for d in changes {
        match (d.old, d.new) {
            (None, Some(n)) => pending.push((join(prefix, &n.name), n, false)),
            (Some(o), None) => pending.push((join(prefix, &o.name), o, true)),
            (Some(o), Some(n)) => {
                let path = join(prefix, &n.name);
                match (o.kind, n.kind) {
                    (EntryKind::Dir, EntryKind::Dir) => {
                        let (mut a, mut b) = (o.clone(), n.clone());
                        (a.hash.clear(), b.hash.clear());
                        (a.count, b.count) = (None, None);
                        if a != b {
                            out.push(OwnedChange {
                                old: Some(OwnedItem::Entry { path: path.clone(), entry: o.clone() }),
                                new: Some(OwnedItem::Entry { path: path.clone(), entry: n.clone() }),
                                uploaded: false,
                            });
                        }
                        diff_dirs(reader, Some(&o.hash), Some(&n.hash), &path, out)?;
                    }
                    (EntryKind::Index, EntryKind::Index) => {
                        out.push(OwnedChange {
                            old: Some(OwnedItem::Entry { path: path.clone(), entry: o.clone() }),
                            new: Some(OwnedItem::Entry { path: path.clone(), entry: n.clone() }),
                            uploaded: false,
                        });
                        for r in reader.photo_index_diff(Some(&o.hash), Some(&n.hash))? {
                            out.push(OwnedChange {
                                old: r.old.map(|record| OwnedItem::Record { index: path.clone(), record }),
                                new: r.new.map(|record| OwnedItem::Record { index: path.clone(), record }),
                                uploaded: false,
                            });
                        }
                    }
                    (EntryKind::File, EntryKind::File) => {
                        let uploaded = is_placeholder(&o.hash) && !is_placeholder(&n.hash) && {
                            let mut a = o.clone();
                            (a.hash, a.size) = (n.hash.clone(), n.size);
                            a == n
                        };
                        out.push(OwnedChange {
                            old: Some(OwnedItem::Entry { path: path.clone(), entry: o }),
                            new: Some(OwnedItem::Entry { path, entry: n }),
                            uploaded,
                        });
                    }
                    _ => {
                        pending.push((path.clone(), o, true));
                        pending.push((path, n, false));
                    }
                }
            }
            (None, None) => {}
        }
    }
    subtrees(reader, pending, out)
}

/// The items that differ between two versions of a root under `under`: those that went first,
/// then those that changed, then those that appeared, so that an item moved from one path to
/// another (gone here, new there) is not taken away after it has been put back.
pub fn changes_between(reader: &Engine, old: Option<&str>, new: Option<&str>, under: &[String]) -> Result<Vec<OwnedChange>> {
    let (old_dir, new_dir) = (dir_at(reader, old, under)?, dir_at(reader, new, under)?);
    let mut out = Vec::new();
    diff_dirs(reader, old_dir.as_deref(), new_dir.as_deref(), under, &mut out)?;
    out.sort_by_key(|c| match (&c.old, &c.new) {
        (Some(_), None) => 0,
        (Some(_), Some(_)) => 1,
        _ => 2,
    });
    Ok(out)
}


/// One tree that differs between two versions of a root, as far down as [prefetch_steps] has
/// read it: each side's nodes at the level reached, the nodes both sides share left out.
struct Walk {
    kind: TreeKind,
    path: Vec<String>,
    old: Vec<String>,
    new: Vec<String>,
}

struct Shape {
    level: u32,
    pointers: Vec<String>,
    entries: Vec<TreeEntry>,
}

fn shape(reader: &Engine, hash: &str, kind: TreeKind) -> Result<Shape> {
    let plain = reader.node(hash)?;
    let pointers = |level, pointers: Vec<Pointer>| Shape { level, pointers: pointers.into_iter().map(|p| p.hash).collect(), entries: Vec::new() };
    let leaves = |entries| Shape { level: 0, pointers: Vec::new(), entries };
    Ok(match kind {
        TreeKind::Dir => match TreeEntry::decode_node(hash, &plain)? {
            DecodedNode::Pointers(level, p) => pointers(level, p),
            DecodedNode::Leaves(entries) => leaves(entries),
        },
        TreeKind::Index => match PhotoRecord::decode_node(hash, &plain) {
            Ok(DecodedNode::Pointers(level, p)) => pointers(level, p),
            Ok(DecodedNode::Leaves(_)) => leaves(Vec::new()),
            Err(_) => match IndexRecord::decode_node(hash, &plain)? {
                DecodedNode::Pointers(level, p) => pointers(level, p),
                DecodedNode::Leaves(_) => leaves(Vec::new()),
            },
        },
    })
}

fn followed(path: &[String], under: &[Vec<String>]) -> bool {
    under.iter().any(|u| u.starts_with(path) || path.starts_with(u))
}

fn tree_kind(kind: EntryKind) -> Option<TreeKind> {
    match kind {
        EntryKind::Dir => Some(TreeKind::Dir),
        EntryKind::Index => Some(TreeKind::Index),
        EntryKind::File => None,
    }
}

/// Takes `walk` one level down. The side whose nodes are higher in its tree goes down alone, so
/// the two sides meet at the same level and share what they can; at the leaves, each folder or
/// index that differs (under `under`) becomes a walk of its own.
fn step(reader: &Engine, walk: Walk, under: &[Vec<String>], next: &mut Vec<Walk>) -> Result<()> {
    let old = walk.old.iter().map(|h| shape(reader, h, walk.kind)).collect::<Result<Vec<_>>>()?;
    let new = walk.new.iter().map(|h| shape(reader, h, walk.kind)).collect::<Result<Vec<_>>>()?;
    let level = |side: &[Shape]| side.iter().map(|s| s.level).max();
    let (old_level, new_level) = (level(&old), level(&new));
    let down = |mine: Option<u32>, theirs: Option<u32>| mine.is_some_and(|l| l > 0 && theirs.is_none_or(|t| l >= t));
    let (old_down, new_down) = (down(old_level, new_level), down(new_level, old_level));
    if old_down || new_down {
        let children = |side: Vec<Shape>, hashes: Vec<String>, go: bool| if go { side.into_iter().flat_map(|s| s.pointers).collect() } else { hashes };
        let mut old_next: Vec<String> = children(old, walk.old, old_down);
        let mut new_next: Vec<String> = children(new, walk.new, new_down);
        let new_set: HashSet<&String> = new_next.iter().collect();
        let shared: HashSet<String> = old_next.iter().filter(|h| new_set.contains(h)).cloned().collect();
        old_next.retain(|h| !shared.contains(h));
        new_next.retain(|h| !shared.contains(h));
        if !old_next.is_empty() || !new_next.is_empty() {
            next.push(Walk { kind: walk.kind, path: walk.path, old: old_next, new: new_next });
        }
        return Ok(());
    }
    if walk.kind != TreeKind::Dir {
        return Ok(());
    }
    let by_key = |side: &[Shape]| -> HashMap<String, (EntryKind, String, String)> {
        side.iter().flat_map(|s| &s.entries).map(|e| (e.key().into_owned(), (e.kind, e.name.clone(), e.hash.clone()))).collect()
    };
    let (olds, news) = (by_key(&old), by_key(&new));
    for (key, (kind, name, hash)) in &news {
        let Some(tree) = tree_kind(*kind) else { continue };
        let path = join(&walk.path, name);
        if !followed(&path, under) {
            continue;
        }
        let old = match olds.get(key) {
            Some((k, _, h)) if k == kind && h == hash => continue,
            Some((k, _, h)) if k == kind => vec![h.clone()],
            _ => Vec::new(),
        };
        next.push(Walk { kind: tree, path, old, new: vec![hash.clone()] });
    }
    for (key, (kind, name, hash)) in &olds {
        let Some(tree) = tree_kind(*kind) else { continue };
        let path = join(&walk.path, name);
        if news.get(key).is_some_and(|(k, ..)| k == kind) || !followed(&path, under) {
            continue;
        }
        next.push(Walk { kind: tree, path, old: vec![hash.clone()], new: Vec::new() });
    }
    Ok(())
}

/// Reads the tree nodes that [changes_between] reads under each of the folders `under` when
/// moving through `roots` one after another (each root against the one before it), a level at
/// a time across all of them: a few batched requests for a page of commits instead of a few per
/// commit. Only the nodes that differ are read; returns how many levels it took.
pub fn prefetch_steps(reader: &Engine, roots: &[Option<String>], under: &[Vec<String>]) -> Result<usize> {
    let mut walks: Vec<Walk> = roots
        .windows(2)
        .filter(|w| w[0] != w[1])
        .map(|w| Walk { kind: TreeKind::Dir, path: Vec::new(), old: w[0].iter().cloned().collect(), new: w[1].iter().cloned().collect() })
        .collect();
    let mut rounds = 0;
    while !walks.is_empty() {
        rounds += 1;
        let hashes: Vec<String> = walks.iter().flat_map(|w| w.old.iter().chain(&w.new)).cloned().collect();
        reader.prefetch_nodes(&hashes)?;
        let mut next = Vec::new();
        for walk in walks {
            step(reader, walk, under, &mut next)?;
        }
        walks = next;
    }
    log::debug!("prefetch steps: roots={}, rounds={rounds}", roots.len());
    Ok(rounds)
}
