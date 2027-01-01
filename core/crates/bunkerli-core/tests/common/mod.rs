pub mod rig;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

/// A minimal HTTP server, so the real transport is exercised end to end. It keeps blobs per
/// vault, as the backend does (`/vault/<id>/blob/<hash>`); the store is keyed `<id>/<hash>`.
#[allow(dead_code)]
pub fn serve(store: Arc<Mutex<BTreeMap<String, Vec<u8>>>>) -> String {
    serve_recording_exists(store, Arc::new(Mutex::new(Vec::new())))
}

pub fn serve_recording_exists(store: Arc<Mutex<BTreeMap<String, Vec<u8>>>>, checks: Arc<Mutex<Vec<usize>>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let store = store.clone();
            let checks = checks.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    return;
                }
                let mut parts = line.split_whitespace();
                let (method, path) = (parts.next().unwrap().to_string(), parts.next().unwrap().to_string());
                let mut length = 0usize;
                loop {
                    let mut h = String::new();
                    reader.read_line(&mut h).unwrap();
                    if h.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0u8; length];
                reader.read_exact(&mut body).unwrap();

                // /vault/<id>/blob/<hash-or-"exists">
                let route: Option<(&str, &str)> = path
                    .strip_prefix("/vault/")
                    .and_then(|rest| rest.split_once("/blob/"))
                    .filter(|(vault, _)| !vault.is_empty() && !vault.contains('/'));
                let (status, payload): (&str, Vec<u8>) = match (method.as_str(), route) {
                    ("PUT", Some((vault, hash))) => {
                        store.lock().unwrap().insert(format!("{vault}/{hash}"), body);
                        ("201 Created", vec![])
                    }
                    ("GET", Some((vault, hash))) => match store.lock().unwrap().get(&format!("{vault}/{hash}")) {
                        Some(b) => ("200 OK", b.clone()),
                        None => ("404 Not Found", vec![]),
                    },
                    ("POST", Some((vault, "exists"))) => {
                        let hashes: serde_json::Value = serde_json::from_slice(&body).unwrap();
                        let count = hashes["hashes"].as_array().unwrap().len();
                        checks.lock().unwrap().push(count);
                        if count > 1_000 {
                            ("400 Bad Request", b"too many hashes".to_vec())
                        } else {
                            let have: Vec<&str> = hashes["hashes"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .filter_map(|h| h.as_str())
                                .filter(|h| store.lock().unwrap().contains_key(&format!("{vault}/{h}")))
                                .collect();
                            ("200 OK", serde_json::json!({ "existing": have }).to_string().into_bytes())
                        }
                    }
                    ("POST", Some((_, "read"))) => ("501 Not Implemented", vec![]),
                    _ => ("500 Internal Server Error", b"unexpected".to_vec()),
                };
                let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", payload.len());
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(&payload).unwrap();
            });
        }
    });
    format!("http://{addr}")
}

