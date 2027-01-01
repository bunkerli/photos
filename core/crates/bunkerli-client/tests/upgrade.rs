//! The http → https upgrade against a local stand-in server, so no request leaves the machine.

use std::io::{Read, Write};
use std::net::TcpListener;

use bunkerli_client::upgraded_server_url;

fn run<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(f)
}

/// A server that answers one request with `status` and, when given, a `Location`.
fn answering(status: &str, location: Option<&str>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let head = format!("HTTP/1.1 {status}\r\n{}content-length: 0\r\nconnection: close\r\n\r\n", location.map(|l| format!("location: {}\r\n", l.replace("PORT", &port.to_string()))).unwrap_or_default());
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buf = [0u8; 1024];
        let _ = stream.read(&mut buf);
        stream.write_all(head.as_bytes()).unwrap();
    });
    format!("127.0.0.1:{port}")
}

#[test]
fn a_server_that_redirects_to_https_on_the_same_host_is_used_over_https() {
    let host = answering("301 Moved Permanently", Some("https://127.0.0.1/"));
    assert_eq!(run(upgraded_server_url(&format!("http://{host}/"))), "https://127.0.0.1", "HTTPS is where the redirect says, on its port");
    let port = answering("308 Permanent Redirect", Some("https://127.0.0.1:8443/login"));
    assert_eq!(run(upgraded_server_url(&format!("http://{port}/bunkerli"))), "https://127.0.0.1:8443/bunkerli");
}

#[test]
fn other_answers_keep_the_address() {
    let elsewhere = answering("302 Found", Some("https://example.org/"));
    assert_eq!(run(upgraded_server_url(&format!("http://{elsewhere}"))), format!("http://{elsewhere}"));
    let plain = answering("200 OK", None);
    assert_eq!(run(upgraded_server_url(&format!("http://{plain}"))), format!("http://{plain}"));
    let nowhere = answering("307 Temporary Redirect", None);
    assert_eq!(run(upgraded_server_url(&format!("http://{nowhere}"))), format!("http://{nowhere}"));
    assert_eq!(run(upgraded_server_url("https://secure.example/")), "https://secure.example");
    let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    assert_eq!(run(upgraded_server_url(&format!("http://127.0.0.1:{closed}"))), format!("http://127.0.0.1:{closed}"));
}
