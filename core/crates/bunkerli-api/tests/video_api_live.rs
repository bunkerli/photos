//! Videos streamed to a device that does not have them, through the local clip server, against a
//! throwaway `bunkerli-server`: fast-start and index-at-the-end MP4s, a file that is not MP4, ranges,
//! and the server's refusals. Opt-in (it builds the server):
//! `cargo test -p bunkerli-api --test video_api_live -- --ignored`

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;

use common::*;
use bunkerli_api::*;

fn noise(len: usize, seed: u32) -> Vec<u8> {
    let mut x = seed.wrapping_mul(2_654_435_761) | 1;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect()
}

fn iso_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut b = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
    b.extend_from_slice(kind);
    b.extend_from_slice(payload);
    b
}

fn mp4(index_first: bool, seed: u32) -> Vec<u8> {
    let ftyp = iso_box(b"ftyp", b"isom\0\0\x02\0isomiso2");
    let moov = iso_box(b"moov", &noise(4096, seed + 1));
    let mdat = iso_box(b"mdat", &noise((6 << 20) + seed as usize * 1000, seed));
    if index_first { [ftyp, moov, mdat].concat() } else { [ftyp, mdat, moov].concat() }
}

struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Answer {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

fn request(url: &str, method: &str, range: Option<&str>) -> Answer {
    let rest = url.strip_prefix("http://").unwrap();
    let (host, path) = rest.split_once('/').unwrap();
    let mut conn = TcpStream::connect(host).unwrap();
    let range = range.map(|r| format!("Range: {r}\r\n")).unwrap_or_default();
    write!(conn, "{method} /{path} HTTP/1.1\r\nHost: {host}\r\n{range}Connection: close\r\n\r\n").unwrap();
    let mut reader = BufReader::new(conn);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let status = line.split_whitespace().nth(1).unwrap().parse().unwrap();
    let mut headers = Vec::new();
    loop {
        let mut h = String::new();
        reader.read_line(&mut h).unwrap();
        let h = h.trim_end().to_string();
        if h.is_empty() {
            break;
        }
        let (n, v) = h.split_once(':').unwrap();
        headers.push((n.trim().to_string(), v.trim().to_string()));
    }
    let len: usize = headers.iter().find(|(n, _)| n.eq_ignore_ascii_case("content-length")).map(|(_, v)| v.parse().unwrap()).unwrap_or(0);
    let mut body = vec![0; if method == "HEAD" { 0 } else { len }];
    reader.read_exact(&mut body).unwrap();
    Answer { status, headers, body }
}

#[test]
#[ignore]
fn videos_stream_to_a_device_that_does_not_have_them() {
    let server = Server::start();
    let app = server.photos("videos", "a");
    let dir = tempfile::tempdir().unwrap();
    let files = [("fast.mp4", mp4(true, 1)), ("slow.mov", mp4(false, 2)), ("other.webm", noise(5 << 20, 3)), ("tiny.mp4", mp4(true, 4)[..4096].to_vec())];
    let mut paths = Vec::new();
    for (name, bytes) in &files {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        paths.push(path);
    }
    let vault = app.core().vault_app().clone();
    let options = bunkerli_photos::seed::SeedOptions { count: 0, videos: paths, original_edge: 256, thumb_edge: 128, ..Default::default() };
    bunkerli_photos::seed::seed(&vault.session, &options).unwrap();
    vault.sync_now().unwrap();
    wait("the videos reach the server", || app.core().sync_status().pending == 0);

    let other = PhotosApp::sign_in(server.url(), "videos".into(), "a good password".into(), server.dir("b")).wait().unwrap();
    wait("the other device lists them", || {
        other.clone().reload().wait().unwrap();
        other.count() == 4
    });
    let videos = other.window(0, 10);
    assert!(videos.iter().all(|v| v.is_video));
    for (name, bytes) in &files {
        let video = videos.iter().find(|v| v.size == Some(bytes.len() as i64)).unwrap_or_else(|| panic!("{name} is listed"));
        other.prefetch_video(video.key.clone());
        let source = other.clone().video_source(video.key.clone()).wait().unwrap();
        if !source.is_url {
            assert_eq!(&std::fs::read(&source.location).unwrap(), bytes, "{name}");
            continue;
        }
        let url = source.location;
        let head = request(&url, "HEAD", None);
        assert_eq!(head.status, 200);
        assert_eq!(head.header("Content-Length").unwrap(), bytes.len().to_string());
        let start = request(&url, "GET", Some("bytes=0-99"));
        assert_eq!(start.status, 206);
        assert_eq!(start.body, bytes[..100]);
        let tail = request(&url, "GET", Some("bytes=-100"));
        assert_eq!(tail.body, bytes[bytes.len() - 100..]);
        let middle = request(&url, "GET", Some(&format!("bytes={}-", bytes.len() / 2)));
        assert_eq!(middle.body, bytes[bytes.len() / 2..]);
        assert_eq!(request(&url, "GET", Some(&format!("bytes={}-", bytes.len() + 10))).status, 416);
        let whole = request(&url, "GET", None);
        assert_eq!(whole.status, 200);
        assert_eq!(&whole.body, bytes, "{name}");
        assert_eq!(request(&url, "POST", None).status, 405);
        let (base, _) = url.rsplit_once('/').unwrap();
        let (origin, _) = base.rsplit_once('/').unwrap();
        assert_eq!(request(&format!("{origin}/nothing/x.mp4"), "GET", None).status, 404);
        other.stop_video(video.key.clone());
        let again = other.clone().video_source(video.key.clone()).wait().unwrap();
        if again.is_url {
            assert_eq!(&request(&again.location, "GET", None).body, bytes);
        }
    }
    let photo = &videos[0];
    assert_eq!(other.clone().live_clip(photo.key.clone()).wait().unwrap(), None, "a video is not a live photo");
    assert!(other.clone().live_clip("missing".into()).wait().is_err());
    assert!(other.clone().video_source("missing".into()).wait().is_err());
    other.prefetch_video("missing".into());
    other.stop_video("missing".into());
}
