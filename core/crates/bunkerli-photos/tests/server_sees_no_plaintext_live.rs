//! The promise the server is built on: it never holds the user's content or identifiable metadata
//! in a form it can read (backend/CLAUDE.md). A Takeout import with a file name, an embedded comment,
//! a description and an album, all carrying marker strings, goes through the real backend; then
//! every file under the server's storage root (databases, logs, blobs, packs) is searched for the
//! markers and for runs of the photo's own bytes. The account's username is stored in plaintext by
//! design, so finding it proves the search reads every file.
//! Opt-in: `cargo test -p bunkerli-photos --test server_sees_no_plaintext_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use image::codecs::jpeg::JpegEncoder;
use bunkerli_app::imports::{ImportEnd, ImportStage};
use bunkerli_app::jobs::CancelToken;
use bunkerli_app::session::VaultSession;
use bunkerli_photos::imports::takeout::controller::TakeoutImport;
use bunkerli_photos::model::LibraryRef;
use bunkerli_photos::seed::picture;

const USER: &str = "zqx-plaintext-account";
const FILE: &str = "zqx-file-name";
const COMMENT: &str = "zqx-embedded-comment";
const DESCRIPTION: &str = "zqx-photo-description";
const ALBUM: &str = "zqx-album-title";

/// A JPEG whose bytes carry `comment` in a COM segment, the way cameras embed text.
fn jpeg_with_comment(comment: &str) -> Vec<u8> {
    let mut encoded = Vec::new();
    JpegEncoder::new_with_quality(&mut encoded, 90).encode_image(&picture(1, 640, 480)).unwrap();
    let length = u16::try_from(comment.len() + 2).unwrap().to_be_bytes();
    let mut bytes = encoded[..2].to_vec();
    bytes.extend([0xFF, 0xFE, length[0], length[1]]);
    bytes.extend(comment.as_bytes());
    bytes.extend(&encoded[2..]);
    bytes
}

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// Every file under `root` and its bytes.
fn files(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                found.push((path.strip_prefix(root).unwrap().to_string_lossy().into_owned(), std::fs::read(&path).unwrap()));
            }
        }
    }
    found
}

fn holding<'a>(stored: &'a [(String, Vec<u8>)], needle: &[u8]) -> Vec<&'a str> {
    stored.iter().filter(|(_, bytes)| bytes.windows(needle.len()).any(|w| w == needle)).map(|(name, _)| name.as_str()).collect()
}

#[test]
#[ignore]
fn the_server_stores_no_photo_bytes_names_or_metadata_in_the_clear() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let takeout = tempfile::tempdir().unwrap();
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, USER, "a good password", None, dir.path()).unwrap()).unwrap();
    let photo = jpeg_with_comment(COMMENT);
    let year = takeout.path().join("Takeout/Google Photos/Photos from 2023");
    write(&year.join(format!("{FILE}.jpg")), &photo);
    write(
        &year.join(format!("{FILE}.jpg.supplemental-metadata.json")),
        format!(r#"{{"title":"{FILE}.jpg","description":"{DESCRIPTION}","photoTakenTime":{{"timestamp":"1690000000"}},"geoData":{{"latitude":48.8566,"longitude":2.3522}}}}"#).as_bytes(),
    );
    let album = takeout.path().join(format!("Takeout/Google Photos/{ALBUM}"));
    write(&album.join(format!("{FILE}.jpg")), &photo);
    write(&album.join(format!("{FILE}.jpg.supplemental-metadata.json")), format!(r#"{{"title":"{FILE}.jpg","photoTakenTime":{{"timestamp":"1690000000"}}}}"#).as_bytes());
    write(&album.join("metadata.json"), format!(r#"{{"title":"{ALBUM}"}}"#).as_bytes());

    runtime.block_on(async {
        let settle = || async { tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap() };
        app.create_folder(&[], "Photos").unwrap();
        settle().await;
        let import = TakeoutImport::new(app.clone(), None, None, Arc::new(|| true));
        import.begin(Vec::new(), vec![takeout.path().to_string_lossy().into_owned()], true, true, 3);
        let controller = import.import.controller.clone();
        let deadline = Instant::now() + Duration::from_secs(120);
        while controller.stage() != ImportStage::Done {
            assert!(Instant::now() < deadline, "the import never ended: {:?}", controller.error());
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let record = controller.last_record().unwrap();
        assert_eq!((record.outcome, record.imported, record.failed), (ImportEnd::Finished, 1, 0), "{record:?}");
        settle().await;
        let photos = app.listing_for(&LibraryRef::main().root).await.unwrap().into_iter().filter(|i| !i.is_dir && !i.name.starts_with('.')).count();
        assert_eq!(photos, 1, "the photo is in the library");
        assert_eq!(app.listing_for(&LibraryRef::main().album_path(ALBUM)).await.unwrap().len(), 1, "and in its album");
    });

    let stored = files(backend.storage());
    let total: usize = stored.iter().map(|(_, b)| b.len()).sum();
    assert!(total > photo.len(), "the upload reached the server ({total} bytes stored)");
    assert!(!holding(&stored, USER.as_bytes()).is_empty(), "the username, stored in the clear by design, is found: the search reads every file");

    let mut leaks = Vec::new();
    for marker in [FILE, COMMENT, DESCRIPTION, ALBUM] {
        let found = holding(&stored, marker.as_bytes());
        if !found.is_empty() {
            leaks.push(format!("{marker:?} in {found:?}"));
        }
    }
    for at in [photo.len() / 4, photo.len() / 2, photo.len() * 3 / 4] {
        let found = holding(&stored, &photo[at..at + 48]);
        if !found.is_empty() {
            leaks.push(format!("the photo's bytes at {at} in {found:?}"));
        }
    }
    assert!(leaks.is_empty(), "the server holds readable user content: {leaks:?}");
}
