//! Plays a video before it has all arrived (`clip_stream.dart`): a [ClipSession] fetches one
//! encrypted file a chunk at a time, and a [ClipServer] lets a player read it as an ordinary
//! URL, answering each request as soon as its chunks are decrypted.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use bunkerli_core::vault::Op;
use bunkerli_crypto::{Error, Result};

use bunkerli_app::previews::Previews;

/// Where a player should read a clip from: a file on this device, or the address of a
/// [ClipServer] that is still fetching it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClipSource {
    File(String),
    Url(String),
}

const INDEX_IN_FRONT: i64 = 0;
const INDEX_UNKNOWN: i64 = -1;
const ISO_BOXES: [&[u8; 4]; 7] = [b"ftyp", b"moov", b"mdat", b"free", b"wide", b"skip", b"pnot"];
const WAIT_FOR_CHUNK: Duration = Duration::from_secs(60);

#[derive(Default)]
struct State {
    loaded: bool,
    chunks: Vec<String>,
    size: u64,
    complete: bool,
    length: HashMap<usize, u64>,
    inflight: HashSet<usize>,
    token: Arc<Op>,
    filling: bool,
    failure: Option<String>,
    changes: u64,
}

impl State {
    /// The chunk holding byte `pos` and where it starts, once known: chunks placed from the front
    /// of the file by the lengths before them, and from the back by the lengths after.
    fn chunk_at(&self, pos: u64) -> Option<(usize, u64)> {
        let mut start = 0;
        for i in 0..self.chunks.len() {
            let Some(&length) = self.length.get(&i) else { break };
            if pos < start + length {
                return Some((i, start));
            }
            start += length;
        }
        let mut end = self.size;
        for i in (0..self.chunks.len()).rev() {
            let Some(&length) = self.length.get(&i) else { break };
            let begin = end.saturating_sub(length);
            if pos >= begin {
                return Some((i, begin));
            }
            end = begin;
        }
        None
    }
}

/// One encrypted file being fetched a chunk at a time, so it can start playing before it has all
/// arrived.
///
/// The store has no range reads and a file's manifest lists its chunks without their lengths, so
/// the only chunks whose place in the file is known up front are the first (it starts at 0) and
/// the last (it ends at the file's size). The first is fetched, and its MP4 box headers say where
/// the index (`moov`) is: in that chunk itself for a fast-start file, otherwise at the byte offset
/// after the media data, which is fetched by taking chunks from the back until one covers that
/// offset (usually just the last). A file that isn't MP4/MOV gets its first and last chunk as a
/// guess. A player can begin once it has those. The chunks between are then fetched in order, two
/// at a time, each one placing the next; a request for bytes not there yet waits for them. Chunks
/// are kept as files beside the final path and, once they are all here, joined into it, so the
/// clip is an ordinary cached original from then on.
pub struct ClipSession {
    previews: Arc<Previews>,
    pub hash: String,
    pub name: String,
    final_path: PathBuf,
    manifest: Mutex<()>,
    state: Mutex<State>,
    changed: Condvar,
}

impl ClipSession {
    pub fn new(previews: Arc<Previews>, hash: String, name: String, final_path: PathBuf) -> Arc<ClipSession> {
        Arc::new(ClipSession { previews, hash, name, final_path, manifest: Mutex::new(()), state: Mutex::new(State::default()), changed: Condvar::new() })
    }

    fn dir(&self) -> PathBuf {
        PathBuf::from(format!("{}.chunks", self.final_path.display()))
    }

    fn file(&self, i: usize) -> PathBuf {
        self.dir().join(i.to_string())
    }

    fn signal(&self, state: &mut State) {
        state.changes += 1;
        self.changed.notify_all();
    }

    fn load_manifest(&self) -> Result<()> {
        let _one = self.manifest.lock().unwrap();
        if self.state.lock().unwrap().loaded {
            return Ok(());
        }
        if let Ok(whole) = std::fs::metadata(&self.final_path) {
            if whole.is_file() {
                let mut s = self.state.lock().unwrap();
                s.complete = true;
                s.size = whole.len();
                s.loaded = true;
                drop(s);
                self.drop_chunks();
                return Ok(());
            }
        }
        let (chunks, size) = self.previews.read_manifest(&self.hash)?;
        let mut length = HashMap::new();
        for i in 0..chunks.len() {
            if let Ok(m) = std::fs::metadata(self.file(i)) {
                if m.is_file() {
                    length.insert(i, m.len());
                }
            }
        }
        let mut s = self.state.lock().unwrap();
        s.chunks = chunks;
        s.size = size;
        s.length.extend(length);
        s.loaded = true;
        Ok(())
    }

    /// Fetches the first chunk and whichever chunks hold the index, then carries on with the rest
    /// in the background until [stop](Self::stop). Returns as soon as those are here.
    pub fn prime(self: &Arc<Self>) -> Result<()> {
        self.load_manifest()?;
        {
            let s = self.state.lock().unwrap();
            if s.complete || s.chunks.is_empty() {
                return Ok(());
            }
        }
        self.fetch(0)?;
        self.fetch_index()?;
        self.start_fill();
        Ok(())
    }

    /// Fetches whatever has not arrived yet and waits until the whole file is joined into the
    /// cache, keeping the chunks a player already fetched. A [stop](Self::stop) meanwhile (the
    /// page was left) does not end it. Blocks.
    pub fn finish(self: &Arc<Self>) -> Result<PathBuf> {
        self.load_manifest()?;
        self.state.lock().unwrap().failure = None;
        loop {
            {
                let mut s = self.state.lock().unwrap();
                if s.complete {
                    return Ok(self.final_path.clone());
                }
                if s.chunks.is_empty() {
                    return Err(Error::NotFound(self.name.clone()));
                }
                if !s.filling {
                    if let Some(failure) = s.failure.take() {
                        return Err(Error::Network(failure));
                    }
                }
            }
            match self.fetch(0) {
                Err(Error::Cancelled) => continue,
                other => other?,
            }
            self.start_fill();
            let s = self.state.lock().unwrap();
            drop(self.changed.wait_while(s, |s| s.filling && !s.complete).unwrap());
        }
    }

    fn fetch_index(&self) -> Result<()> {
        let last = self.state.lock().unwrap().chunks.len() - 1;
        if last == 0 {
            return Ok(());
        }
        let at = self.index_offset()?;
        if at == INDEX_IN_FRONT {
            return Ok(());
        }
        for i in (1..=last).rev() {
            if at >= 0 && self.state.lock().unwrap().chunk_at(at as u64).is_some() {
                return Ok(());
            }
            self.fetch(i)?;
            if at == INDEX_UNKNOWN {
                return Ok(());
            }
        }
        Ok(())
    }

    /// Where the index box is, read from the top-level MP4/MOV box headers in the first chunk:
    /// `INDEX_IN_FRONT` if `moov` is in it, `INDEX_UNKNOWN` if the file isn't laid out as boxes (or
    /// no `moov` is found), else the byte offset of the first box after the ones that fit in the
    /// first chunk (the media data ends there, and the index follows it).
    fn index_offset(&self) -> Result<i64> {
        let (available, size) = {
            let s = self.state.lock().unwrap();
            (s.length.get(&0).copied().unwrap_or(0), s.size)
        };
        let mut file = std::fs::File::open(self.file(0))?;
        let mut head = [0u8; 16];
        let mut offset: u64 = 0;
        for _ in 0..64 {
            if offset >= available {
                return Ok(offset as i64);
            }
            file.seek(SeekFrom::Start(offset))?;
            let read = read_up_to(&mut file, &mut head)?;
            if read < 8 {
                return Ok(offset as i64);
            }
            let kind = &head[4..8];
            if offset == 0 && !ISO_BOXES.iter().any(|b| b.as_slice() == kind) {
                return Ok(INDEX_UNKNOWN);
            }
            if kind == b"moov" {
                return Ok(INDEX_IN_FRONT);
            }
            let size32 = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
            if size32 == 1 && read < 16 {
                return Ok(offset as i64);
            }
            let box_size = if size32 == 1 { u64::from_be_bytes(head[8..16].try_into().unwrap()) } else { size32 as u64 };
            if box_size < 8 {
                return Ok(INDEX_UNKNOWN);
            }
            offset += box_size;
            if offset >= size {
                return Ok(INDEX_UNKNOWN);
            }
        }
        Ok(INDEX_UNKNOWN)
    }

    /// Stops fetching (a page was left) without forgetting what has arrived; a player that is
    /// still reading restarts it.
    pub fn stop(&self) {
        let complete = {
            let mut s = self.state.lock().unwrap();
            s.token.cancel();
            s.token = Arc::new(Op::default());
            s.complete
        };
        if complete {
            self.drop_chunks();
        }
    }

    fn fetch(&self, i: usize) -> Result<()> {
        let (chunk, token) = {
            let mut s = self.state.lock().unwrap();
            loop {
                if s.length.contains_key(&i) {
                    return Ok(());
                }
                if !s.inflight.contains(&i) {
                    break;
                }
                s = self.changed.wait(s).unwrap();
            }
            s.inflight.insert(i);
            (s.chunks[i].clone(), s.token.clone())
        };
        let result = self.previews.read_chunk(&chunk, &self.file(i), &token);
        let mut s = self.state.lock().unwrap();
        s.inflight.remove(&i);
        if let Ok(length) = result {
            s.length.insert(i, length);
        }
        self.signal(&mut s);
        result.map(|_| ())
    }

    fn start_fill(self: &Arc<Self>) {
        {
            let mut s = self.state.lock().unwrap();
            if s.complete || s.filling {
                return;
            }
            s.filling = true;
        }
        let me = self.clone();
        std::thread::spawn(move || {
            me.fill();
            let mut s = me.state.lock().unwrap();
            s.filling = false;
            me.signal(&mut s);
        });
    }

    fn fill(&self) {
        let (token, last) = {
            let s = self.state.lock().unwrap();
            (s.token.clone(), s.chunks.len().saturating_sub(1))
        };
        let next = AtomicUsize::new(1);
        let worker = || -> Result<()> {
            while token.check().is_ok() {
                let i = next.fetch_add(1, Ordering::SeqCst);
                if i > last {
                    return Ok(());
                }
                self.fetch(i)?;
            }
            Ok(())
        };
        let fetched = std::thread::scope(|scope| {
            let a = scope.spawn(worker);
            let b = scope.spawn(worker);
            let a = a.join().unwrap_or(Ok(()));
            let b = b.join().unwrap_or(Ok(()));
            a.and(b)
        });
        let result = fetched.and_then(|()| if token.check().is_ok() { self.assemble() } else { Ok(()) });
        match result {
            Ok(()) | Err(Error::Cancelled) => {}
            Err(e) => {
                log::debug!("fetching {} stopped: {e}", self.name);
                self.state.lock().unwrap().failure = Some(e.to_string());
            }
        }
    }

    fn assemble(&self) -> Result<()> {
        let part = PathBuf::from(format!("{}.stream", self.final_path.display()));
        if let Some(parent) = part.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let count = self.state.lock().unwrap().chunks.len();
        let joined = (|| -> std::io::Result<()> {
            let mut out = std::io::BufWriter::new(std::fs::File::create(&part)?);
            for i in 0..count {
                std::io::copy(&mut std::fs::File::open(self.file(i))?, &mut out)?;
            }
            out.flush()
        })();
        if let Err(e) = joined {
            let _ = std::fs::remove_file(&part);
            return Err(e.into());
        }
        std::fs::rename(&part, &self.final_path)?;
        self.state.lock().unwrap().complete = true;
        self.previews.cache_changed();
        log::debug!("{} is complete in the cache", self.name);
        Ok(())
    }

    fn drop_chunks(&self) {
        let _ = std::fs::remove_dir_all(self.dir());
    }

    /// The chunk holding `pos`, its start and length, waiting for it to arrive.
    fn reach(self: &Arc<Self>, pos: u64) -> Result<(usize, u64, u64)> {
        loop {
            let seen = {
                let mut s = self.state.lock().unwrap();
                if let Some((i, start)) = s.chunk_at(pos) {
                    return Ok((i, start, s.length[&i]));
                }
                if let Some(failure) = s.failure.take() {
                    return Err(Error::Network(failure));
                }
                s.changes
            };
            self.start_fill();
            let s = self.state.lock().unwrap();
            let (_s, waited) = self.changed.wait_timeout_while(s, WAIT_FOR_CHUNK, |s| s.changes == seen).unwrap();
            if waited.timed_out() {
                return Err(Error::Network(format!("byte {pos} of {} did not arrive", self.name)));
            }
        }
    }

    /// Answers one HTTP request for this file, honouring `Range`. An error after the head was
    /// written leaves the connection to be closed.
    fn serve(self: &Arc<Self>, head_only: bool, range: Option<&str>, out: &mut TcpStream) -> std::io::Result<()> {
        self.state.lock().unwrap().failure = None;
        if let Err(e) = self.load_manifest() {
            log::debug!("request for {} ended early: {e}", self.name);
            write_head(out, "500 Internal Server Error", &[("Content-Length", "0".into())])?;
            return Err(std::io::Error::other(e.to_string()));
        }
        let (total, complete) = {
            let s = self.state.lock().unwrap();
            (s.size, s.complete)
        };
        let mut from = 0u64;
        let mut to = total.saturating_sub(1);
        let ranged = range.and_then(parse_range);
        if let Some((a, b)) = &ranged {
            match a {
                None => from = total.saturating_sub(b.unwrap_or(0)),
                Some(a) => {
                    from = *a;
                    if let Some(b) = b {
                        to = to.min(*b);
                    }
                }
            }
        }
        if total > 0 && (from > to || from >= total) {
            return write_head(out, "416 Range Not Satisfiable", &[("Content-Range", format!("bytes */{total}")), ("Content-Length", "0".into())]);
        }
        let length = if total == 0 { 0 } else { to - from + 1 };
        let mut headers = vec![("Content-Type", content_type(&self.name).to_string()), ("Accept-Ranges", "bytes".into()), ("Content-Length", length.to_string())];
        if ranged.is_some() && total > 0 {
            headers.push(("Content-Range", format!("bytes {from}-{to}/{total}")));
        }
        write_head(out, if ranged.is_some() { "206 Partial Content" } else { "200 OK" }, &headers)?;
        if head_only || total == 0 {
            return Ok(());
        }
        if complete {
            return copy_range(&self.final_path, from, length, out);
        }
        let mut pos = from;
        while pos <= to {
            let (i, start, chunk_length) = self.reach(pos).map_err(|e| std::io::Error::other(e.to_string()))?;
            let end = to.min(start + chunk_length - 1);
            copy_range(&self.file(i), pos - start, end - pos + 1, out)?;
            pos = end + 1;
        }
        Ok(())
    }
}

fn read_up_to(file: &mut std::fs::File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut read = 0;
    while read < buf.len() {
        match file.read(&mut buf[read..])? {
            0 => break,
            n => read += n,
        }
    }
    Ok(read)
}

fn copy_range(path: &Path, offset: u64, length: u64, out: &mut TcpStream) -> std::io::Result<()> {
    let mut file = std::fs::File::open(path)?;
    file.seek(SeekFrom::Start(offset))?;
    let copied = std::io::copy(&mut file.take(length), out)?;
    if copied < length {
        return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "the file is shorter than its range"));
    }
    Ok(())
}

fn write_head(out: &mut TcpStream, status: &str, headers: &[(&str, String)]) -> std::io::Result<()> {
    let mut head = format!("HTTP/1.1 {status}\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    out.write_all(head.as_bytes())
}

/// `bytes=a-b` with either end missing, as `^bytes=(\d*)-(\d*)$`.
fn parse_range(value: &str) -> Option<(Option<u64>, Option<u64>)> {
    let (a, b) = value.strip_prefix("bytes=")?.split_once('-')?;
    let number = |s: &str| -> Option<Option<u64>> {
        if s.is_empty() {
            Some(None)
        } else if s.bytes().all(|c| c.is_ascii_digit()) {
            s.parse().ok().map(Some)
        } else {
            None
        }
    };
    Some((number(a)?, number(b)?))
}

fn content_type(name: &str) -> &'static str {
    let extension = Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "mov" => "video/quicktime",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "3gp" => "video/3gpp",
        "avi" => "video/x-msvideo",
        _ => "application/octet-stream",
    }
}

fn percent_encode(segment: &str) -> String {
    let mut out = String::new();
    for b in segment.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

type Sessions = Arc<Mutex<HashMap<String, Arc<ClipSession>>>>;

struct Bound {
    port: u16,
    closed: Arc<AtomicBool>,
}

/// A loopback-only HTTP server that lets a video player read [ClipSession]s as ordinary URLs, so
/// the player asks for the bytes it wants (the index, then the start) and gets them as soon as
/// their chunks are decrypted. Each session has its own unguessable path, since anything else on
/// the machine could reach the port.
#[derive(Default)]
pub struct ClipServer {
    bound: Mutex<Option<Bound>>,
    by_token: Sessions,
    tokens: Mutex<HashMap<usize, String>>,
}

impl ClipServer {
    pub fn url_for(&self, session: &Arc<ClipSession>) -> Result<String> {
        let port = {
            let mut bound = self.bound.lock().unwrap();
            match &*bound {
                Some(b) => b.port,
                None => {
                    let b = self.bind()?;
                    let port = b.port;
                    *bound = Some(b);
                    port
                }
            }
        };
        let key = Arc::as_ptr(session) as usize;
        let token = self
            .tokens
            .lock()
            .unwrap()
            .entry(key)
            .or_insert_with(|| {
                let made = bunkerli_core::vault::random_id();
                self.by_token.lock().unwrap().insert(made.clone(), session.clone());
                made
            })
            .clone();
        Ok(format!("http://{}:{port}/{token}/{}", Ipv4Addr::LOCALHOST, percent_encode(&session.name)))
    }

    fn bind(&self) -> Result<Bound> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let closed = Arc::new(AtomicBool::new(false));
        let (sessions, stop) = (self.by_token.clone(), closed.clone());
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                if stop.load(Ordering::Acquire) {
                    return;
                }
                match conn {
                    Ok(conn) => {
                        let sessions = sessions.clone();
                        std::thread::spawn(move || handle(conn, &sessions));
                    }
                    Err(e) => log::debug!("clip server: {e}"),
                }
            }
        });
        Ok(Bound { port, closed })
    }

    pub fn close(&self) {
        if let Some(bound) = self.bound.lock().unwrap().take() {
            bound.closed.store(true, Ordering::Release);
            let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, bound.port));
        }
        self.by_token.lock().unwrap().clear();
        self.tokens.lock().unwrap().clear();
    }
}

/// Answers the requests on one connection, kept open between them as the player asks.
fn handle(conn: TcpStream, sessions: &Sessions) {
    let _ = conn.set_nodelay(true);
    let _ = conn.set_read_timeout(Some(WAIT_FOR_CHUNK));
    let Ok(read) = conn.try_clone() else { return };
    let mut reader = BufReader::new(read);
    let mut out = conn;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        let mut parts = line.split_whitespace();
        let (method, target) = (parts.next().unwrap_or("").to_string(), parts.next().unwrap_or("").to_string());
        let (mut range, mut close) = (None, false);
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header).unwrap_or(0) == 0 {
                return;
            }
            let header = header.trim_end();
            if header.is_empty() {
                break;
            }
            if let Some((name, value)) = header.split_once(':') {
                let value = value.trim();
                if name.eq_ignore_ascii_case("range") {
                    range = Some(value.to_string());
                } else if name.eq_ignore_ascii_case("connection") && value.eq_ignore_ascii_case("close") {
                    close = true;
                }
            }
        }
        let token = target.trim_start_matches('/').split('/').next().unwrap_or("");
        let session = sessions.lock().unwrap().get(token).cloned();
        let served = match session {
            None => write_head(&mut out, "404 Not Found", &[("Content-Length", "0".into())]),
            Some(_) if method != "GET" && method != "HEAD" => write_head(&mut out, "405 Method Not Allowed", &[("Content-Length", "0".into())]),
            Some(session) => session.serve(method == "HEAD", range.as_deref(), &mut out),
        };
        if let Err(e) = served {
            log::debug!("clip request ended early: {e}");
            return;
        }
        if close || out.flush().is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_parse_like_the_dart_pattern() {
        assert_eq!(parse_range("bytes=0-1"), Some((Some(0), Some(1))));
        assert_eq!(parse_range("bytes=100-"), Some((Some(100), None)));
        assert_eq!(parse_range("bytes=-500"), Some((None, Some(500))));
        assert_eq!(parse_range("bytes=0-1,4-5"), None);
        assert_eq!(parse_range("items=0-1"), None);
    }

    #[test]
    fn chunks_are_placed_from_the_front_and_the_back() {
        let mut s = State { chunks: vec!["a".into(), "b".into(), "c".into()], size: 30, ..Default::default() };
        s.length.insert(0, 10);
        s.length.insert(2, 8);
        assert_eq!(s.chunk_at(5), Some((0, 0)));
        assert_eq!(s.chunk_at(10), None);
        assert_eq!(s.chunk_at(22), Some((2, 22)));
        s.length.insert(1, 12);
        assert_eq!(s.chunk_at(10), Some((1, 10)));
    }

    #[test]
    fn names_are_encoded_for_the_path() {
        assert_eq!(percent_encode("IMG 1#.MOV"), "IMG%201%23.MOV");
        assert_eq!(content_type("a.MOV"), "video/quicktime");
    }
}
