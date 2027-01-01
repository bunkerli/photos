//! An S3-compatible store in this process, for tests: path-style objects kept in memory, ranged
//! reads, paged listings, and switches for the ways real stores differ or fail. Signatures are
//! not checked.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checksums {
    Echo,
    Ignore,
    Refuse,
    EchoOther,
    Damaged,
}

pub struct State {
    pub objects: BTreeMap<String, Vec<u8>>,
    pub checksums: Checksums,
    pub partial_ranges: bool,
    pub page: usize,
    pub skewed_once: bool,
    pub clock_offset: i64,
    pub fail: Option<(u16, String)>,
    pub truncate_without_token: bool,
    pub requests: Vec<String>,
}

pub struct FakeS3 {
    pub url: String,
    pub state: Arc<Mutex<State>>,
}

impl FakeS3 {
    pub fn start() -> FakeS3 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State {
            objects: BTreeMap::new(),
            checksums: Checksums::Echo,
            partial_ranges: true,
            page: 1000,
            skewed_once: false,
            clock_offset: 0,
            fail: None,
            truncate_without_token: false,
            requests: Vec::new(),
        }));
        let shared = state.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let state = shared.clone();
                std::thread::spawn(move || serve(stream, state));
            }
        });
        FakeS3 { url, state }
    }

    pub fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        f(&mut self.state.lock().unwrap())
    }

    pub fn keys(&self) -> Vec<String> {
        self.with(|s| s.objects.keys().cloned().collect())
    }
}

struct Request {
    method: String,
    path: String,
    query: BTreeMap<String, String>,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

fn read_request(reader: &mut BufReader<TcpStream>) -> Option<Request> {
    let mut line = String::new();
    if reader.read_line(&mut line).ok()? == 0 {
        return None;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let mut headers = BTreeMap::new();
    loop {
        let mut h = String::new();
        reader.read_line(&mut h).ok()?;
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        let (n, v) = h.split_once(':')?;
        headers.insert(n.trim().to_ascii_lowercase(), v.trim().to_string());
    }
    let len = headers.get("content-length").and_then(|l| l.parse().ok()).unwrap_or(0);
    let mut body = vec![0; len];
    reader.read_exact(&mut body).ok()?;
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let query = query.split('&').filter(|p| !p.is_empty()).filter_map(|p| p.split_once('=')).map(|(k, v)| (decode(k), decode(v))).collect();
    Some(Request { method, path: decode(path), query, headers, body })
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            out.push(u8::from_str_radix(&text[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

fn serve(stream: TcpStream, state: Arc<Mutex<State>>) {
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    while let Some(request) = read_request(&mut reader) {
        let (status, headers, body) = answer(&request, &mut state.lock().unwrap());
        let offset = state.lock().unwrap().clock_offset;
        let mut head = format!("HTTP/1.1 {status} X\r\nDate: {}\r\nContent-Length: {}\r\n", http_date(offset), body.len());
        for (n, v) in headers {
            head.push_str(&format!("{n}: {v}\r\n"));
        }
        head.push_str("\r\n");
        let mut out = head.into_bytes();
        if request.method != "HEAD" {
            out.extend(body);
        }
        if writer.write_all(&out).is_err() {
            return;
        }
    }
}

fn error(status: u16, code: &str) -> (u16, Vec<(String, String)>, Vec<u8>) {
    (status, vec![], format!("<Error><Code>{code}</Code></Error>").into_bytes())
}

fn answer(r: &Request, s: &mut State) -> (u16, Vec<(String, String)>, Vec<u8>) {
    s.requests.push(format!("{} {}", r.method, r.path));
    if s.skewed_once {
        s.skewed_once = false;
        return error(403, "RequestTimeTooSkewed");
    }
    if let Some((status, body)) = &s.fail {
        return (*status, vec![], body.clone().into_bytes());
    }
    let key = r.path.trim_start_matches('/').to_string();
    match r.method.as_str() {
        "HEAD" => (if s.objects.contains_key(&key) { 200 } else { 404 }, vec![], vec![]),
        "DELETE" => {
            s.objects.remove(&key);
            (204, vec![], vec![])
        }
        "PUT" => {
            let sent = r.headers.get("x-amz-checksum-sha256").cloned();
            match (s.checksums, &sent) {
                (Checksums::Refuse, Some(_)) => return error(400, "NotImplemented: x-amz-checksum-sha256"),
                (Checksums::Damaged, _) => return error(400, "BadDigest"),
                _ => {}
            }
            s.objects.insert(key, r.body.clone());
            let echoed = match (s.checksums, sent) {
                (Checksums::Echo, Some(c)) => vec![("x-amz-checksum-sha256".to_string(), c)],
                (Checksums::EchoOther, Some(_)) => vec![("x-amz-checksum-sha256".to_string(), "AAAA".to_string())],
                _ => vec![],
            };
            (200, echoed, vec![])
        }
        "GET" if r.query.contains_key("list-type") => {
            let prefix = format!("{key}/{}", r.query.get("prefix").cloned().unwrap_or_default());
            let after = r.query.get("continuation-token").cloned().unwrap_or_default();
            let bucket = format!("{key}/");
            let delimited = r.query.get("delimiter").is_some_and(|d| d == "/");
            let folder = |k: &String| k[prefix.len()..].find('/').filter(|_| delimited).map(|end| k[..=prefix.len() + end].to_string());
            let mut matching: Vec<String> = s.objects.keys().filter(|k| k.starts_with(&prefix)).map(|k| folder(k).unwrap_or(k.clone())).filter(|k| *k > after).collect();
            matching.dedup();
            let page: Vec<&String> = matching.iter().take(s.page).collect();
            let truncated = matching.len() > page.len();
            let mut xml = format!("<ListBucketResult><Prefix>{}</Prefix>", &prefix[bucket.len()..]);
            for k in &page {
                let name = k.strip_prefix(&bucket).unwrap().replace('&', "&amp;").replace('<', "&lt;");
                if name.ends_with('/') {
                    xml.push_str(&format!("<CommonPrefixes><Prefix>{name}</Prefix></CommonPrefixes>"));
                } else {
                    xml.push_str(&format!("<Contents><Key>{name}</Key></Contents>"));
                }
            }
            xml.push_str(&format!("<IsTruncated>{truncated}</IsTruncated>"));
            if truncated && !s.truncate_without_token {
                xml.push_str(&format!("<NextContinuationToken>{}</NextContinuationToken>", page.last().unwrap()));
            }
            xml.push_str("</ListBucketResult>");
            (200, vec![], xml.into_bytes())
        }
        "GET" => {
            let Some(bytes) = s.objects.get(&key) else { return error(404, "NoSuchKey") };
            let range = r.headers.get("range").and_then(|r| r.strip_prefix("bytes=")).and_then(|r| r.split_once('-'));
            match range {
                Some((from, to)) if s.partial_ranges => {
                    let from: usize = from.parse().unwrap();
                    let to: usize = to.parse::<usize>().unwrap().min(bytes.len().saturating_sub(1));
                    let part = if from < bytes.len() { bytes[from..=to].to_vec() } else { vec![] };
                    (206, vec![], part)
                }
                _ => (200, vec![], bytes.clone()),
            }
        }
        _ => error(405, "MethodNotAllowed"),
    }
}

fn http_date(offset: i64) -> String {
    let secs = (SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64 + offset) as u64;
    let days = (secs / 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let weekdays = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    let rem = secs % 86_400;
    format!("{}, {day:02} {} {year} {:02}:{:02}:{:02} GMT", weekdays[(days % 7) as usize], months[(month - 1) as usize], rem / 3600, rem % 3600 / 60, rem % 60)
}
