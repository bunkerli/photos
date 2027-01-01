//! A Nextcloud import through the real backend, from a tiny fake Nextcloud: one commit for the
//! whole import, each file with its thumbnail.
//! Opt-in: `cargo test -p bunkerli-app --test nextcloud_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::sync::Arc;
use std::time::{Duration, Instant};

use image::codecs::jpeg::JpegEncoder;
use bunkerli_app::history::HistoryIndex;
use bunkerli_keep::nextcloud::client::NextcloudLogin;
use bunkerli_keep::nextcloud::import::NextcloudImport;
use bunkerli_keep::nextcloud::store::{FolderChoice, NextcloudConnection};
use bunkerli_app::imports::secrets::{MemorySecrets, Secrets};
use bunkerli_app::imports::{ImportEnd, ImportStage};
use bunkerli_app::jobs::CancelToken;
use bunkerli_app::session::VaultSession;
use bunkerli_app::vault::VaultApp;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn files() -> Vec<(&'static str, Vec<u8>)> {
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 90).encode_image(&image::RgbImage::from_fn(160, 120, |x, y| image::Rgb([x as u8, y as u8, 128]))).unwrap();
    vec![("IMG_0001.jpg", jpeg), ("notes.txt", b"hello".to_vec())]
}

fn propfind(depth: &str) -> String {
    let entry = |href: &str, prop: String| format!("<d:response><d:href>{href}</d:href><d:propstat><d:prop>{prop}<d:getlastmodified>Tue, 15 Nov 1994 08:12:31 GMT</d:getlastmodified></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>");
    let mut out = String::from(r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:" xmlns:oc="http://owncloud.org/ns" xmlns:nc="http://nextcloud.org/ns">"#);
    out.push_str(&entry("/remote.php/dav/files/me/", "<d:resourcetype><d:collection/></d:resourcetype>".into()));
    if depth == "1" {
        for (i, (name, bytes)) in files().iter().enumerate() {
            out.push_str(&entry(&format!("/remote.php/dav/files/me/{name}"), format!("<d:resourcetype/><d:getcontentlength>{}</d:getcontentlength><d:getetag>\"e{i}\"</d:getetag><oc:fileid>{i}</oc:fileid>", bytes.len())));
        }
    }
    out + "</d:multistatus>"
}

async fn serve() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else { return };
            tokio::spawn(async move {
                let mut buffer = Vec::new();
                let mut chunk = [0u8; 8192];
                while !buffer.windows(4).any(|w| w == b"\r\n\r\n") {
                    let n = stream.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buffer.extend_from_slice(&chunk[..n]);
                }
                let head = String::from_utf8_lossy(&buffer).to_string();
                let mut first = head.lines().next().unwrap_or("").split(' ');
                let (method, path) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
                let depth = if head.contains("Depth: 1") || head.contains("depth: 1") { "1" } else { "0" };
                let (status, extra, body): (u16, String, Vec<u8>) = match method {
                    "PROPFIND" => (207, String::new(), propfind(depth).into_bytes()),
                    _ => match files().into_iter().enumerate().find(|(_, (name, _))| path.ends_with(name)) {
                        Some((i, (_, bytes))) => (200, format!("ETag: \"e{i}\"\r\n"), bytes),
                        None => (404, String::new(), Vec::new()),
                    },
                };
                let _ = stream.write_all(format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n", body.len()).as_bytes()).await;
                let _ = stream.write_all(&body).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    base
}

#[test]
#[ignore]
fn an_import_is_one_commit_with_thumbnails() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let app = VaultApp::open(VaultSession::register(&backend.url, "nextcloud-live", "a good password", None, dir.path()).unwrap()).unwrap();
    let server = runtime.block_on(async {
        let server = serve().await;
        app.create_folder(&[], "Files").unwrap();
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();
        server
    });
    let history = HistoryIndex::new(app.session.clone(), vec!["Files".into()]);
    assert!(history.catch_up(&|| true));
    let before = history.page(None, 50).unwrap().entries.len();
    runtime.block_on(async {
        let secrets = Secrets(Arc::new(MemorySecrets::default()));
        NextcloudConnection::new(&app.session.root, secrets.clone()).save(&NextcloudLogin { server, login_name: "me".into(), app_password: "APP".into() }, "me");
        let nextcloud = NextcloudImport::new(app.clone(), secrets);
        nextcloud.begin(Vec::new(), &FolderChoice::default()).unwrap();
        let c = nextcloud.controller.clone();
        let deadline = Instant::now() + Duration::from_secs(120);
        tokio::time::sleep(Duration::from_millis(50)).await;
        while c.stage() != ImportStage::Done {
            assert!(Instant::now() < deadline, "the import never ended: {:?}", c.figures());
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(c.outcome(), ImportEnd::Finished, "{:?} {:?}", c.error(), c.problems());
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();

        let names: Vec<String> = app.listing_for(&["Files".into(), "Nextcloud".into()]).await.unwrap().into_iter().map(|i| i.name).collect();
        assert!(names.contains(&"IMG_0001.jpg".to_string()) && names.contains(&"notes.txt".to_string()), "{names:?}");
        let thumbs = app.listing_for(&["Files".into(), "Nextcloud".into(), ".thumbs".into()]).await.unwrap();
        assert_eq!(thumbs.len(), 1, "the photo's thumbnail is beside it");
    });
    assert!(history.catch_up(&|| true));
    assert_eq!(history.page(None, 50).unwrap().entries.len(), before + 1, "the whole import is one commit");
}
