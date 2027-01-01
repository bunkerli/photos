//! A file both sides changed to different content stays one file: the later edit is shown and
//! the other is kept on the entry as an unresolved version (features.md "Conflicting edits of one
//! file"). The same answer on every device, whichever merges.

use crate::tree::node::{ConflictVersion, EntryKind, TreeEntry};

/// Whether `a` is shown over `b`: the later `modified` (none counts as 0), then the higher hash.
pub fn shown_over(a: &TreeEntry, b: &TreeEntry) -> bool {
    (a.modified.unwrap_or(0), a.hash.as_str()) > (b.modified.unwrap_or(0), b.hash.as_str())
}

pub fn both_files(a: &TreeEntry, b: &TreeEntry) -> bool {
    a.kind == EntryKind::File && b.kind == EntryKind::File
}

/// The unresolved versions of `a` and `b` against `ancestor`'s: one either side resolved is gone,
/// one either side gained is in.
fn merge_lists(ancestor: &[ConflictVersion], a: &[ConflictVersion], b: &[ConflictVersion]) -> Vec<ConflictVersion> {
    let has = |list: &[ConflictVersion], v: &ConflictVersion| list.iter().any(|x| x.hash == v.hash);
    let mut out: Vec<ConflictVersion> = Vec::new();
    for v in a.iter().chain(b) {
        let kept = if has(ancestor, v) { has(a, v) && has(b, v) } else { true };
        if kept && !has(&out, v) {
            out.push(v.clone());
        }
    }
    out
}

/// The entry for a file `keep` and `other` both changed since `ancestor`: `keep`'s name,
/// identity and unknown fields, the content [shown_over] picks, and the other content added to
/// the merged unresolved versions.
pub fn merge_file(ancestor: Option<&TreeEntry>, keep: &TreeEntry, other: &TreeEntry) -> TreeEntry {
    let ancestor = ancestor.filter(|a| a.kind == EntryKind::File).map_or(&[][..], |a| a.conflicts.as_slice());
    let mut versions = merge_lists(ancestor, &keep.conflicts, &other.conflicts);
    let (shown, lost) = if shown_over(other, keep) { (other, keep) } else { (keep, other) };
    if lost.hash != shown.hash && !versions.iter().any(|v| v.hash == lost.hash) {
        versions.push(ConflictVersion::of(lost));
    }
    versions.retain(|v| v.hash != shown.hash);
    versions.sort_by(|a, b| a.hash.cmp(&b.hash));
    TreeEntry {
        hash: shown.hash.clone(),
        size: shown.size,
        modified: shown.modified,
        created: shown.created,
        conflicts: versions,
        ..keep.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(hash: &str, modified: Option<u64>, conflicts: &[&str]) -> TreeEntry {
        TreeEntry {
            name: "notes.txt".into(),
            hash: hash.into(),
            kind: EntryKind::File,
            size: Some(1),
            count: None,
            id: Some("id".into()),
            modified,
            created: None,
            conflicts: conflicts.iter().map(|h| ConflictVersion { hash: (*h).into(), size: Some(1), modified: None, created: None }).collect(),
            extra: Default::default(),
        }
    }

    fn hashes(e: &TreeEntry) -> Vec<&str> {
        e.conflicts.iter().map(|v| v.hash.as_str()).collect()
    }

    #[test]
    fn the_later_edit_is_shown_and_the_other_kept_whichever_side_merges() {
        let (old, new) = (file("aa", Some(10), &[]), file("bb", Some(20), &[]));
        for merged in [merge_file(None, &old, &new), merge_file(None, &new, &old)] {
            assert_eq!(merged.hash, "bb");
            assert_eq!(merged.modified, Some(20));
            assert_eq!(hashes(&merged), ["aa"]);
        }
    }

    #[test]
    fn equal_times_go_to_the_higher_hash_and_no_time_counts_as_oldest() {
        assert_eq!(merge_file(None, &file("bb", Some(5), &[]), &file("cc", Some(5), &[])).hash, "cc");
        assert_eq!(merge_file(None, &file("ff", None, &[]), &file("aa", Some(1), &[])).hash, "aa");
    }

    #[test]
    fn a_version_resolved_on_one_side_stays_resolved_and_new_ones_are_added() {
        let ancestor = file("aa", Some(1), &["xx"]);
        let resolved = file("aa", Some(1), &[]);
        let edited = file("bb", Some(9), &["xx", "yy"]);
        let merged = merge_file(Some(&ancestor), &resolved, &edited);
        assert_eq!(merged.hash, "bb");
        assert_eq!(hashes(&merged), ["aa", "yy"]);
    }

    #[test]
    fn the_shown_content_is_never_also_a_version() {
        let merged = merge_file(None, &file("aa", Some(1), &["bb"]), &file("bb", Some(2), &["aa"]));
        assert_eq!(merged.hash, "bb");
        assert_eq!(hashes(&merged), ["aa"]);
    }
}
