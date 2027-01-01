//! A small fake Immich server for import tests: a timeline, an archive and one album.

#![allow(dead_code)]

use std::sync::Arc;

use base64::Engine;
use image::codecs::jpeg::JpegEncoder;
use bunkerli_photos::seed::picture;
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

pub struct Fake {
    pub assets: Vec<(Value, Vec<u8>)>,
}

pub fn jpeg(n: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, 90).encode_image(&picture(n, 160, 120)).unwrap();
    bytes
}

pub fn asset(id: &str, name: &str, n: usize, visibility: &str, favorite: bool) -> (Value, Vec<u8>) {
    let bytes = jpeg(n);
    let checksum = base64::engine::general_purpose::STANDARD.encode(Sha1::digest(&bytes));
    (
        json!({
            "id": id, "type": "IMAGE", "checksum": checksum, "originalFileName": name, "fileCreatedAt": format!("2024-03-0{}T10:00:00.000Z", n + 1),
            "localDateTime": format!("2024-03-0{}T10:00:00.000Z", n + 1), "isFavorite": favorite, "visibility": visibility,
            "exifInfo": {"fileSizeInByte": bytes.len(), "dateTimeOriginal": "2024-03-01T10:00:00.000Z", "description": format!("photo {n}")},
        }),
        bytes,
    )
}

/// A small Immich: a timeline of three, an archive of one, one album of two timeline photos.
pub async fn serve(fake: Arc<Fake>) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else { return };
            let fake = fake.clone();
            tokio::spawn(async move {
                let mut buffer = Vec::new();
                let mut chunk = [0u8; 8192];
                let head_end = loop {
                    let n = stream.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buffer.extend_from_slice(&chunk[..n]);
                    if let Some(i) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
                        break i + 4;
                    }
                };
                let head = String::from_utf8_lossy(&buffer[..head_end]).to_string();
                let mut lines = head.lines();
                let mut first = lines.next().unwrap_or("").split(' ');
                let (_method, path) = (first.next().unwrap_or(""), first.next().unwrap_or("").to_string());
                let length = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0))).unwrap_or(0);
                while buffer.len() < head_end + length {
                    let n = stream.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buffer.extend_from_slice(&chunk[..n]);
                }
                let body: Value = serde_json::from_slice(&buffer[head_end..]).unwrap_or(Value::Null);
                let (status, content_type, payload): (u16, &str, Vec<u8>) = route(&fake, &path, &body);
                let response = format!("HTTP/1.1 {status} OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", payload.len());
                let _ = stream.write_all(response.as_bytes()).await;
                let _ = stream.write_all(&payload).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    format!("http://{address}")
}

fn route(fake: &Fake, path: &str, body: &Value) -> (u16, &'static str, Vec<u8>) {
    let json = |v: Value| (200, "application/json", v.to_string().into_bytes());
    let by_id = |id: &str| fake.assets.iter().find(|(a, _)| a["id"] == id);
    match path {
        "/api/users/me" => json(json!({"name": "Tester"})),
        "/api/search/metadata" => {
            let wanted = body["visibility"].as_str().unwrap_or("");
            let album = body["albumIds"][0].as_str();
            let items: Vec<Value> = fake.assets.iter().map(|(a, _)| a.clone()).filter(|a| a["visibility"] == wanted).filter(|a| album.is_none() || (album == Some("al1") && (a["id"] == "a1" || a["id"] == "a2"))).collect();
            json(json!({"assets": {"items": items, "nextPage": null}}))
        }
        "/api/albums" => json(json!([{"id": "al1", "albumName": "Trip", "assetCount": 2}])),
        "/api/albums/al1" => json(json!({"id": "al1", "albumName": "Trip", "description": "Spring", "albumThumbnailAssetId": "a2", "assets": []})),
        p if p.starts_with("/api/assets/") && p.ends_with("/original") => by_id(&p["/api/assets/".len()..p.len() - "/original".len()]).map_or((404, "text/plain", Vec::new()), |(_, bytes)| (200, "image/jpeg", bytes.clone())),
        p if p.starts_with("/api/assets/") => by_id(&p["/api/assets/".len()..]).map_or((404, "text/plain", Vec::new()), |(a, _)| json(a.clone())),
        _ => (404, "text/plain", Vec::new()),
    }
}
