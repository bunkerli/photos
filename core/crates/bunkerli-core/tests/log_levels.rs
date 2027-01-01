use std::fs;
use std::path::{Path, PathBuf};

/// Messages that may be logged at info: said once when something is set up or found out, or
/// when something goes wrong and is being retried. Anything that fires per request, per file or
/// on a timer belongs at debug, so the app's info log stays readable.
const ALLOWED: &[&str] = &[
    "blob client for",
    "server does not support blob read batches",
    "the server packs small blobs",
    "the server keeps every blob on its own",
    "the mirror's store does not take checksums",
    "mirror lease not released",
    "mirror: {what} {key} failed",
    "mirror: could not write a pack set",
    "mirror: could not delete the older pack set",
    "the mirror does not take deletions",
];

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn info_is_only_for_one_time_setup_and_events_never_per_request_or_periodic_diagnostics() {
    let mut files = Vec::new();
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    let mut offenders = Vec::new();
    for file in files {
        let text = fs::read_to_string(&file).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if !line.contains("log::info!(") {
                continue;
            }
            let context = format!("{line} {}", lines.get(i + 1).unwrap_or(&""));
            if !ALLOWED.iter().any(|allowed| context.contains(allowed)) {
                offenders.push(format!("{}:{}: {}", file.display(), i + 1, line.trim()));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "these log at info; log it at debug if it fires per request, per file or on a timer, or add its message to ALLOWED if it is said once:\n{}",
        offenders.join("\n")
    );
}
