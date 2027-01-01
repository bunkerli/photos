//! The preview cache: what trimming removes first, and when it runs (features.md "The preview cache
//! has a size limit").

use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use bunkerli_app::previews::{PrepareOptions, Previews, TrimResult};
use bunkerli_core::blobs::MemoryBlobs;
use bunkerli_core::network::Priority;
use bunkerli_core::vault::{Engine, Op, Vault};

fn file(path: &Path, bytes: usize, age: Duration) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, vec![7u8; bytes]).unwrap();
    std::fs::File::options().write(true).open(path).unwrap().set_modified(SystemTime::now() - age).unwrap();
}

fn size_of(dir: &Path) -> u64 {
    let mut total = 0;
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let meta = e.metadata().unwrap();
        total += if meta.is_dir() { size_of(&e.path()) } else { meta.len() };
    }
    total
}

const HOUR: Duration = Duration::from_secs(3600);

#[test]
fn originals_go_before_thumbnails_and_the_least_recently_used_first() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert_eq!(Previews::trim(&root.join("none"), 1), TrimResult::default());
    file(&root.join("a/original.jpg"), 400_000, HOUR);
    file(&root.join("b/old.jpg"), 100_000, 3 * HOUR);
    file(&root.join("c/newer.jpg"), 100_000, 2 * HOUR);
    file(&root.join("d/just fetched.jpg"), 100_000, Duration::ZERO);
    file(&root.join("e/download.part"), 900_000, 5 * HOUR);
    assert_eq!(Previews::trim(root, 10_000_000).removed_files, 0, "within the limit");

    let result = Previews::trim(root, 200_000);
    assert_eq!((result.removed_files, result.removed_bytes), (3, 600_000));
    assert!(!root.join("a").exists() && !root.join("b").exists() && !root.join("c").exists(), "emptied folders go too");
    assert!(root.join("d/just fetched.jpg").exists(), "a file touched in the last minute stays");
    assert!(root.join("e/download.part").exists(), "a download in progress stays");
    assert_eq!(result.remaining_bytes, 100_000);
}

#[test]
fn the_cache_is_trimmed_when_its_limit_is_set_and_after_a_tenth_of_it_is_fetched() {
    let dir = tempfile::tempdir().unwrap();
    let (previews_dir, browse_dir) = (dir.path().join("previews"), dir.path().join("browse"));
    let blobs = MemoryBlobs::new();
    let engine = Engine::new(Vault::new([3u8; 32], blobs.clone()));
    let source = dir.path().join("source.bin");
    std::fs::write(&source, (0..200_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect::<Vec<u8>>()).unwrap();
    let batch = engine.batch();
    let hash = batch.add_file(&source, &Op::default()).unwrap().hash;
    batch.flush().unwrap();
    let previews = Previews::new(engine, previews_dir.clone(), browse_dir.clone());
    let settled = |previews: &Previews| {
        let deadline = Instant::now() + Duration::from_secs(20);
        while previews.is_trimming() {
            assert!(Instant::now() < deadline, "the trim never ended");
            std::thread::yield_now();
        }
    };

    file(&previews_dir.join("x/old.jpg"), 150_000, 3 * HOUR);
    file(&browse_dir.join("y/cover.jpg"), 1_000, 3 * HOUR);
    let fetched = previews.prepare_preview(&hash, "a.bin", &PrepareOptions::default()).unwrap();
    assert!(fetched.exists() && previews_dir.join("x/old.jpg").exists(), "no limit is kept until one is set");

    previews.set_limit(300_000);
    settled(&previews);
    assert!(!previews_dir.join("x/old.jpg").exists(), "trimmed as soon as the limit was set");
    assert!(browse_dir.join("y/cover.jpg").exists(), "the browse cache is within its own limit");

    file(&previews_dir.join("z/stale.jpg"), 150_000, 3 * HOUR);
    std::fs::File::options().write(true).open(&fetched).unwrap().set_modified(SystemTime::now() - 7 * HOUR).unwrap();
    assert!(previews.preview_cached(&fetched), "an old cached file is marked as used");
    let browse = previews.prepare_preview(&hash, "b.bin", &PrepareOptions { browse: true, ..Default::default() }).unwrap();
    assert!(browse.starts_with(&browse_dir));
    settled(&previews);
    assert!(!previews_dir.join("z/stale.jpg").exists(), "fetching a tenth of the limit trims again");
    assert!(size_of(&previews_dir) <= 300_000);

    previews.set_limit(0);
    settled(&previews);
    assert!(fetched.exists(), "no limit keeps everything");
    assert_eq!(previews.progress(&hash, "a.bin"), None, "nothing is being fetched");
    previews.set_preview_priority(&hash, "a.bin", Priority::High);
    previews.prefetch_manifest(&hash).unwrap();
    assert!(previews.manifest_path_for(&hash).exists());
    previews.prefetch_manifest(&hash).unwrap();
    previews.clear().unwrap();
    assert!(!previews_dir.exists() && !browse_dir.exists());
}
