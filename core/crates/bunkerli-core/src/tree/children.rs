use crate::error::{Error, Result};
use crate::tree::dir_tree::{DecodedNode, IndexRecord, Leaf};
use crate::tree::node::{EntryKind, TreeEntry};
use crate::tree::photo_index::PhotoRecord;

fn require_hash(text: &str) -> Result<()> {
    if text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) { Ok(()) } else { Err(Error::Format(format!("not a blob hash: {text}"))) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeKind {
    /// A directory of the vault: entries that are files, folders, or indexes.
    Dir,
    /// An index tree (the photo index, `deleted.v1`): its records are not followed.
    Index,
}

#[derive(Default, Debug, PartialEq)]
pub struct Children {
    /// Manifests of files, their unresolved versions too.
    pub files: Vec<String>,
    pub nodes: Vec<(String, TreeKind)>,
}

/// What the decrypted node `plain` (blob `hash`) refers to.
pub fn children_of(hash: &str, plain: &[u8], kind: TreeKind) -> Result<Children> {
    let mut out = Children::default();
    match kind {
        TreeKind::Dir => match TreeEntry::decode_node(hash, plain)? {
            DecodedNode::Pointers(_, pointers) => out.nodes.extend(pointers.into_iter().map(|p| (p.hash, TreeKind::Dir))),
            DecodedNode::Leaves(entries) => {
                for TreeEntry { hash, kind, conflicts, .. } in entries {
                    match kind {
                        EntryKind::File => {
                            out.files.push(hash);
                            out.files.extend(conflicts.into_iter().map(|v| v.hash));
                        }
                        EntryKind::Dir => out.nodes.push((hash, TreeKind::Dir)),
                        EntryKind::Index => out.nodes.push((hash, TreeKind::Index)),
                    }
                }
            }
        },
        TreeKind::Index => {
            let pointers = match PhotoRecord::decode_node(hash, plain) {
                Ok(DecodedNode::Pointers(_, pointers)) => Some(pointers),
                Ok(DecodedNode::Leaves(_)) => None,
                Err(_) => match IndexRecord::decode_node(hash, plain)? {
                    DecodedNode::Pointers(_, pointers) => Some(pointers),
                    DecodedNode::Leaves(_) => None,
                },
            };
            out.nodes.extend(pointers.into_iter().flatten().map(|p| (p.hash, TreeKind::Index)));
        }
    }
    for id in out.files.iter().chain(out.nodes.iter().map(|(h, _)| h)) {
        require_hash(id)?;
    }
    Ok(out)
}
