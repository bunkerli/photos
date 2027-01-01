//! Compressed archives are asked about before they are uploaded (`archive_warning.dart`): once
//! one changes little of it is like the last, so it neither compresses nor dedupes and every
//! version is stored whole.

const ARCHIVE_EXTENSIONS: [&str; 12] = ["zip", "7z", "rar", "gz", "tgz", "zst", "zstd", "tzst", "xz", "txz", "bz2", "tbz2"];

/// Archives smaller than this are not worth asking about.
pub const ARCHIVE_WARN_BYTES: i64 = 10 * 1024 * 1024;

/// How many archives the dialog names before "+ N more".
const NAMED: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct ArchiveFile {
    pub name: String,
    pub path: String,
    /// None when the size could not be read.
    pub bytes: Option<i64>,
}

/// Whether a file called `name` is a compressed archive, by its last extension in any case.
pub fn is_archive_name(name: &str) -> bool {
    match name.rfind('.') {
        Some(dot) if dot > 0 => ARCHIVE_EXTENSIONS.contains(&name[dot + 1..].to_lowercase().as_str()),
        _ => false,
    }
}

/// The archives among `files` (name, local path) big enough to ask about; one whose size cannot
/// be read counts. `bytes_of` reads a size.
pub fn archives_among_with(files: &[(String, String)], bytes_of: impl Fn(&str) -> Option<i64>) -> Vec<ArchiveFile> {
    files
        .iter()
        .filter(|(name, _)| is_archive_name(name))
        .filter_map(|(name, path)| {
            let bytes = bytes_of(path);
            bytes.is_none_or(|b| b >= ARCHIVE_WARN_BYTES).then(|| ArchiveFile { name: name.clone(), path: path.clone(), bytes })
        })
        .collect()
}

/// [`archives_among_with`] reading sizes from the files.
pub fn archives_among(files: &[(String, String)]) -> Vec<ArchiveFile> {
    archives_among_with(files, |path| std::fs::metadata(path).ok().map(|m| m.len() as i64))
}

/// What the dialog says: its title and the lines naming the archives (the host formats a size as
/// it formats every size, so it is given as bytes).
#[derive(Clone, Debug, PartialEq)]
pub struct ArchivePrompt {
    pub title: String,
    pub named: Vec<ArchiveFile>,
    /// How many more are not named ("+ N more"); 0 for none.
    pub more: usize,
    pub message: String,
    pub skip_label: String,
    pub upload_label: String,
    pub dont_remind_label: String,
}

/// The dialog for `archives`, or none when there is nothing to ask or `warn` (the device's
/// `warnAboutArchives`) is off.
pub fn archive_prompt(archives: &[ArchiveFile], warn: bool) -> Option<ArchivePrompt> {
    if archives.is_empty() || !warn {
        return None;
    }
    Some(ArchivePrompt {
        title: if archives.len() == 1 { "Upload this archive?" } else { "Upload these archives?" }.into(),
        named: archives.iter().take(NAMED).cloned().collect(),
        more: archives.len().saturating_sub(NAMED),
        message: "Archives don't compress or dedupe once they change. Extract them first and only what changed is stored.".into(),
        skip_label: "Skip".into(),
        upload_label: "Upload anyway".into(),
        dont_remind_label: "Don't remind me again".into(),
    })
}

/// The local paths to leave out after the dialog: none when the user chose to upload anyway,
/// every archive's when they skipped or dismissed it.
pub fn archives_left_out(archives: &[ArchiveFile], upload_anyway: bool) -> Vec<String> {
    if upload_anyway { Vec::new() } else { archives.iter().map(|a| a.path.clone()).collect() }
}
