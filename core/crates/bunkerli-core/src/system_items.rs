//! What a file provider never uploads and never lists: clutter operating systems leave behind,
//! and what the apps keep beside the user's files. The same lists as
//! the Flutter `shared/lib/services/system_files.dart`.

const SYSTEM_FILES: &[&str] = &[".DS_Store", "Thumbs.db", "desktop.ini", "Icon\r"];
const SYSTEM_FOLDERS: &[&str] = &[".Spotlight-V100", ".Trashes", ".fseventsd", ".TemporaryItems", ".DocumentRevisions-V100"];
const GENERATED: &[&str] = &[
    ".thumbs", ".live", ".meta", ".faces", ".labels", ".people", ".photos.v1", ".dupes.v1", ".dupes.v2", ".dupes.v3",
    ".search", ".search.v1", ".faces.v1", ".people.v1", ".settings.json", ".settings",
];

/// System clutter: never uploaded.
pub fn is_system_item(name: &str, is_dir: bool) -> bool {
    if is_dir { SYSTEM_FOLDERS.contains(&name) } else { SYSTEM_FILES.contains(&name) || name.starts_with("._") }
}

/// System clutter or something the apps generate: never listed.
pub fn is_hidden_item(name: &str, is_dir: bool) -> bool {
    GENERATED.contains(&name) || is_system_item(name, is_dir)
}

/// Whether the file at `path` (folders, then its own name) is hidden, or goes through a hidden folder.
pub fn is_hidden_path(path: &[String]) -> bool {
    match path.last() {
        None => false,
        Some(last) => path.iter().any(|n| GENERATED.contains(&n.as_str()) || is_system_item(n, true)) || is_system_item(last, false),
    }
}
