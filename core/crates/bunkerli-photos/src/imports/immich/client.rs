//! The slice of Immich's REST API the importer needs (`immich_client.dart`, `immich_models.dart`).
//! Reads fields defensively because the server's shape has changed between versions.

use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use chrono::{DateTime, NaiveDateTime, Utc};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};

/// Where an Immich asset lives, as the server's `visibility` says: the timeline, the archive, the
/// locked folder, or `hidden` (the motion part of a live photo). Older servers only have
/// `isArchived` / `isVisible`, which [ImmichAsset::from_json] maps onto the same names.
pub mod visibility {
    pub const TIMELINE: &str = "timeline";
    pub const ARCHIVE: &str = "archive";
    pub const HIDDEN: &str = "hidden";
    pub const LOCKED: &str = "locked";
}

fn parse_time(text: &str) -> Option<i64> {
    let text = text.trim();
    DateTime::parse_from_rfc3339(text).map(|t| t.timestamp_millis()).ok().or_else(|| {
        NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S%.f").map(|t| t.and_utc().timestamp_millis()).ok()
    })
}

fn time_of(value: &Value) -> Option<i64> {
    value.as_str().and_then(parse_time)
}

fn iso(ms: i64) -> String {
    DateTime::<Utc>::from_timestamp_millis(ms).unwrap_or_default().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImmichAsset {
    pub id: String,
    pub checksum: String,
    pub file_name: String,
    pub is_video: bool,
    /// UTC milliseconds.
    pub created: i64,
    pub favorite: bool,
    pub visibility: String,
    pub live_photo_video_id: Option<String>,
    pub size_bytes: Option<i64>,
    pub trashed: bool,
    /// Immich's `localDateTime`: the wall-clock time it was taken, labelled UTC.
    pub local_time: Option<i64>,
    /// Whether Immich read a date from the file's own metadata (rather than falling back to file times).
    pub has_metadata_date: bool,
    pub modified: Option<i64>,
    pub time_zone: Option<String>,
}

impl ImmichAsset {
    /// Reads an asset from the server's JSON, or none for something that is neither a photo nor a
    /// video (audio, "other") or is missing what an import needs.
    pub fn from_json(json: &Value) -> Option<ImmichAsset> {
        let kind = json["type"].as_str()?;
        if kind != "IMAGE" && kind != "VIDEO" {
            return None;
        }
        let (id, checksum) = (json["id"].as_str()?, json["checksum"].as_str()?);
        let created = time_of(&json["fileCreatedAt"]).or_else(|| time_of(&json["localDateTime"])).or_else(|| time_of(&json["fileModifiedAt"]))?;
        let exif = json["exifInfo"].as_object();
        let size = exif.and_then(|e| e.get("fileSizeInByte")).and_then(Value::as_f64).map(|s| s as i64);
        let visibility = json["visibility"].as_str().map(String::from).unwrap_or_else(|| {
            if json["isVisible"] == Value::Bool(false) {
                visibility::HIDDEN.into()
            } else if json["isArchived"] == Value::Bool(true) {
                visibility::ARCHIVE.into()
            } else {
                visibility::TIMELINE.into()
            }
        });
        let name = json["originalFileName"].as_str().map(str::trim).filter(|n| !n.is_empty());
        Some(ImmichAsset {
            id: id.into(),
            checksum: checksum.into(),
            file_name: name.map(String::from).unwrap_or_else(|| format!("{id}{}", if kind == "VIDEO" { ".mp4" } else { ".jpg" })),
            is_video: kind == "VIDEO",
            created,
            favorite: json["isFavorite"] == Value::Bool(true),
            visibility,
            live_photo_video_id: json["livePhotoVideoId"].as_str().map(String::from),
            size_bytes: size,
            trashed: json["isTrashed"] == Value::Bool(true),
            local_time: time_of(&json["localDateTime"]),
            has_metadata_date: exif.is_some_and(|e| e.get("dateTimeOriginal").is_some_and(|v| !v.is_null())),
            modified: time_of(&json["fileModifiedAt"]),
            time_zone: exif.and_then(|e| e.get("timeZone")).and_then(Value::as_str).map(String::from),
        })
    }

    /// The asset as the server would send it, as far as `from_json` reads it back.
    pub fn to_json(&self) -> Value {
        let mut m = serde_json::Map::new();
        m.insert("id".into(), json!(self.id));
        m.insert("type".into(), json!(if self.is_video { "VIDEO" } else { "IMAGE" }));
        m.insert("checksum".into(), json!(self.checksum));
        m.insert("originalFileName".into(), json!(self.file_name));
        m.insert("fileCreatedAt".into(), json!(iso(self.created)));
        m.insert("isFavorite".into(), json!(self.favorite));
        m.insert("visibility".into(), json!(self.visibility));
        if let Some(id) = &self.live_photo_video_id {
            m.insert("livePhotoVideoId".into(), json!(id));
        }
        m.insert("isTrashed".into(), json!(self.trashed));
        if let Some(t) = self.local_time {
            m.insert("localDateTime".into(), json!(iso(t)));
        }
        if let Some(t) = self.modified {
            m.insert("fileModifiedAt".into(), json!(iso(t)));
        }
        let mut exif = serde_json::Map::new();
        if let Some(size) = self.size_bytes {
            exif.insert("fileSizeInByte".into(), json!(size));
        }
        if self.has_metadata_date {
            exif.insert("dateTimeOriginal".into(), json!(true));
        }
        if let Some(zone) = &self.time_zone {
            exif.insert("timeZone".into(), json!(zone));
        }
        m.insert("exifInfo".into(), Value::Object(exif));
        Value::Object(m)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImmichAlbum {
    pub id: String,
    pub name: String,
    pub asset_count: i64,
}

/// The 128-bit stable item id an imported file gets, derived from the asset's SHA-1 checksum
/// (Immich sends it base64; hex is accepted too). The same asset always yields the same id, which
/// is how a second run recognises what it already imported. None if `checksum` is neither.
pub fn item_id_from_checksum(checksum: &str) -> Option<String> {
    checksum_bytes(checksum).map(|b| hex::encode(&b[..16]))
}

/// The raw SHA-1 bytes of a checksum, for verifying a download.
pub fn checksum_bytes(checksum: &str) -> Option<Vec<u8>> {
    let trimmed = checksum.trim();
    if trimmed.len() == 40 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return hex::decode(trimmed).ok();
    }
    let decoded = base64::engine::general_purpose::STANDARD.decode(trimmed).or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(trimmed.trim_end_matches('='))).ok()?;
    (decoded.len() == 20).then_some(decoded)
}

/// A failure talking to Immich. `status` is the HTTP status when there was one; `retryable` is
/// true for the kinds worth trying again (network trouble, 5xx, 429).
#[derive(Clone, Debug)]
pub struct ImmichError {
    pub message: String,
    pub status: Option<u16>,
    pub retryable: bool,
}

impl ImmichError {
    pub fn new(message: impl Into<String>) -> ImmichError {
        ImmichError { message: message.into(), status: None, retryable: false }
    }

    fn network(message: impl Into<String>) -> ImmichError {
        ImmichError { message: message.into(), status: None, retryable: true }
    }
}

impl std::fmt::Display for ImmichError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ImmichError {}

#[derive(Clone, Debug)]
pub enum ImmichAuth {
    ApiKey(String),
    Bearer(String),
}

pub struct ImmichClient {
    base: String,
    auth: std::sync::Mutex<ImmichAuth>,
    http: reqwest::Client,
    retry_delays: Vec<Duration>,
}

fn api_base(server_url: &str) -> String {
    let mut text = server_url.trim().trim_end_matches('/').to_string();
    if !text.starts_with("http://") && !text.starts_with("https://") {
        text = format!("https://{text}");
    }
    if !text.ends_with("/api") {
        text.push_str("/api");
    }
    text
}

#[bunkerli_wire::exempt("Immich import: the user's own Immich server, not the Bunkerli server; sent its API key and reads of the user's assets there")]
impl ImmichClient {
    pub fn new(server_url: &str, auth: ImmichAuth) -> Arc<ImmichClient> {
        Self::with_delays(server_url, auth, vec![Duration::from_secs(1), Duration::from_secs(3), Duration::from_secs(9)])
    }

    pub fn with_delays(server_url: &str, auth: ImmichAuth, retry_delays: Vec<Duration>) -> Arc<ImmichClient> {
        Arc::new(ImmichClient { base: api_base(server_url), auth: std::sync::Mutex::new(auth), http: reqwest::Client::new(), retry_delays })
    }

    /// How this client is signed in; after `login` it is the bearer token.
    pub fn auth(&self) -> ImmichAuth {
        self.auth.lock().unwrap().clone()
    }

    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        let builder = self.http.request(method, format!("{}{path}", self.base)).header("Accept", "application/json");
        match &*self.auth.lock().unwrap() {
            ImmichAuth::ApiKey(key) => builder.header("x-api-key", key),
            ImmichAuth::Bearer(token) => builder.header("Authorization", format!("Bearer {token}")),
        }
    }

    fn failure(status: reqwest::StatusCode, body: &str) -> ImmichError {
        let detail = serde_json::from_str::<Value>(body).ok().and_then(|j| j["message"].as_str().map(|m| format!(": {m}"))).unwrap_or_default();
        ImmichError {
            message: format!("Immich answered {} {}{detail}", status.as_u16(), status.canonical_reason().unwrap_or("")).replace("  ", " "),
            status: Some(status.as_u16()),
            retryable: status.is_server_error() || status.as_u16() == 429,
        }
    }

    async fn retrying<T, F, Fut>(&self, mut attempt: F) -> Result<T, ImmichError>
    where
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = Result<T, ImmichError>>,
    {
        let mut i = 0;
        loop {
            match attempt().await {
                Ok(v) => return Ok(v),
                Err(e) if e.retryable && i < self.retry_delays.len() => {
                    tokio::time::sleep(self.retry_delays[i]).await;
                    i += 1;
                }
                Err(e) => return Err(e),
            }
        }
    }

    async fn json(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value, ImmichError> {
        self.retrying(|| async {
            let mut request = self.request(method.clone(), path);
            if let Some(body) = &body {
                request = request.header("Content-Type", "application/json").body(body.to_string());
            }
            let response = tokio::time::timeout(Duration::from_secs(60), request.send())
                .await
                .map_err(|_| ImmichError::network("Timed out"))?
                .map_err(|e| ImmichError::network(format!("Network error: {e}")))?;
            let status = response.status();
            let text = tokio::time::timeout(Duration::from_secs(60), response.text()).await.map_err(|_| ImmichError::network("Timed out"))?.map_err(|e| ImmichError::network(format!("Network error: {e}")))?;
            if !status.is_success() {
                return Err(Self::failure(status, &text));
            }
            if text.is_empty() { Ok(Value::Null) } else { serde_json::from_str(&text).map_err(|e| ImmichError::new(format!("Unexpected answer from Immich: {e}"))) }
        })
        .await
    }

    /// Signs in with an email and password and switches this client to the token it gets.
    pub async fn login(&self, email: &str, password: &str) -> Result<(), ImmichError> {
        let json = self.json(reqwest::Method::POST, "/auth/login", Some(json!({"email": email, "password": password}))).await?;
        let token = json["accessToken"].as_str().ok_or_else(|| ImmichError::new("Immich did not return an access token."))?;
        *self.auth.lock().unwrap() = ImmichAuth::Bearer(token.into());
        Ok(())
    }

    /// Unlocks the locked folder for this session.
    pub async fn unlock_locked_folder(&self, pin: &str) -> Result<(), ImmichError> {
        self.json(reqwest::Method::POST, "/auth/session/unlock", Some(json!({"pinCode": pin}))).await.map(|_| ())
    }

    /// Checks the address and credentials; returns the account's name or email.
    pub async fn who_am_i(&self) -> Result<String, ImmichError> {
        let json = self.json(reqwest::Method::GET, "/users/me", None).await?;
        Ok(json["name"].as_str().or_else(|| json["email"].as_str()).unwrap_or("unknown").to_string())
    }

    /// Every photo and video with `visibility`, paged 1000 at a time. `on_page` reports how many
    /// have been read so far. Fails if the server rejects the visibility.
    pub async fn assets(&self, visibility: &str, on_page: &(dyn Fn(usize) + Send + Sync), is_cancelled: &(dyn Fn() -> bool + Send + Sync)) -> Result<Vec<ImmichAsset>, ImmichError> {
        let mut result = Vec::new();
        for item in self.search(visibility, None, is_cancelled).await? {
            if let Some(asset) = ImmichAsset::from_json(&item).filter(|a| !a.trashed) {
                result.push(asset);
            }
            on_page(result.len());
        }
        Ok(result)
    }

    /// The raw records of every photo and video in album `album_id`, in the timeline and in the
    /// archive. Newer Immich servers no longer put an album's assets in the album itself (`GET
    /// /albums/{id}`), so they are searched for by album instead.
    pub async fn album_assets(&self, album_id: &str, is_cancelled: &(dyn Fn() -> bool + Send + Sync)) -> Result<Vec<Value>, ImmichError> {
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for vis in [visibility::TIMELINE, visibility::ARCHIVE] {
            for item in self.search(vis, Some(album_id), is_cancelled).await? {
                if seen.insert(item["id"].as_str().map_or_else(|| item["id"].to_string(), String::from)) {
                    out.push(item);
                }
            }
        }
        Ok(out)
    }

    async fn search(&self, visibility: &str, album_id: Option<&str>, is_cancelled: &(dyn Fn() -> bool + Send + Sync)) -> Result<Vec<Value>, ImmichError> {
        let mut out = Vec::new();
        let mut page = Some(1u64);
        while let Some(number) = page {
            if is_cancelled() {
                break;
            }
            let mut body = json!({"page": number, "size": 1000, "visibility": visibility, "withExif": true, "withDeleted": false});
            if let Some(album) = album_id {
                body["albumIds"] = json!([album]);
            }
            let json = self.json(reqwest::Method::POST, "/search/metadata", Some(body)).await?;
            let assets = json["assets"].as_object().ok_or_else(|| ImmichError::new("Unexpected answer from Immich search."))?;
            out.extend(assets.get("items").and_then(Value::as_array).into_iter().flatten().filter(|i| i.is_object()).cloned());
            page = match assets.get("nextPage") {
                Some(Value::Null) | None => None,
                Some(Value::String(s)) if s.is_empty() => None,
                Some(next) => next.as_str().map(String::from).unwrap_or_else(|| next.to_string()).parse().ok(),
            };
        }
        Ok(out)
    }

    /// Immich's complete record of one asset: exif, people with face boxes, tags, stack and
    /// everything else, as the server sent it.
    pub async fn asset_detail(&self, id: &str) -> Result<Value, ImmichError> {
        let json = self.json(reqwest::Method::GET, &format!("/assets/{id}"), None).await?;
        if json.is_object() { Ok(json) } else { Err(ImmichError::new(format!("Unexpected answer for asset {id}."))) }
    }

    pub async fn asset(&self, id: &str) -> Result<Option<ImmichAsset>, ImmichError> {
        Ok(ImmichAsset::from_json(&self.asset_detail(id).await?))
    }

    pub async fn albums(&self) -> Result<Vec<ImmichAlbum>, ImmichError> {
        let json = self.json(reqwest::Method::GET, "/albums", None).await?;
        Ok(json
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|item| {
                Some(ImmichAlbum { id: item["id"].as_str()?.into(), name: item["albumName"].as_str().unwrap_or("Untitled").into(), asset_count: item["assetCount"].as_f64().unwrap_or(0.0) as i64 })
            })
            .collect())
    }

    /// One album with its details and its assets, as the server sent it.
    pub async fn album_detail(&self, id: &str) -> Result<Value, ImmichError> {
        let json = self.json(reqwest::Method::GET, &format!("/albums/{id}"), None).await?;
        if json.is_object() { Ok(json) } else { Err(ImmichError::new(format!("Unexpected answer for album {id}."))) }
    }

    /// Streams asset `id`'s original into `target` through a `.part` neighbour renamed into place
    /// once it is whole, checking it against `expected_checksum` as it goes. Returns the number of
    /// bytes written. A mismatch fails (and leaves no file).
    pub async fn download_original(&self, id: &str, target: &Path, expected_checksum: Option<&str>, on_bytes: &(dyn Fn(u64) + Send + Sync)) -> Result<u64, ImmichError> {
        self.retrying(|| async {
            let mut response = tokio::time::timeout(Duration::from_secs(60), self.request(reqwest::Method::GET, &format!("/assets/{id}/original")).send())
                .await
                .map_err(|_| ImmichError::network("Timed out"))?
                .map_err(|e| ImmichError::network(format!("Network error: {e}")))?;
            if response.status() != reqwest::StatusCode::OK {
                let status = response.status();
                let body = response.text().await.unwrap_or_default();
                return Err(Self::failure(status, &body));
            }
            let part = target.with_file_name(format!("{}.part", target.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()));
            let io = |e: std::io::Error| ImmichError::new(format!("Could not write the download: {e}"));
            let mut out = std::fs::File::create(&part).map_err(io)?;
            let mut hasher = Sha1::new();
            let mut written = 0u64;
            let streamed: Result<(), ImmichError> = async {
                loop {
                    let chunk = tokio::time::timeout(Duration::from_secs(90), response.chunk()).await.map_err(|_| ImmichError::network("Timed out"))?.map_err(|e| ImmichError::network(format!("Network error: {e}")))?;
                    let Some(chunk) = chunk else { break };
                    out.write_all(&chunk).map_err(io)?;
                    hasher.update(&chunk);
                    written += chunk.len() as u64;
                    on_bytes(chunk.len() as u64);
                }
                out.flush().map_err(io)
            }
            .await;
            drop(out);
            if let Err(e) = streamed {
                let _ = std::fs::remove_file(&part);
                return Err(e);
            }
            if let Some(expected) = expected_checksum.and_then(checksum_bytes) {
                if expected != hasher.finalize().as_slice() {
                    let _ = std::fs::remove_file(&part);
                    return Err(ImmichError::network("The download did not match its checksum."));
                }
            }
            std::fs::rename(&part, target).map_err(io)?;
            Ok(written)
        })
        .await
    }

    /// Whether `file` is whole: its SHA-1 is the asset's `checksum`.
    pub fn matches_checksum(file: &Path, checksum: &str) -> bool {
        let Some(expected) = checksum_bytes(checksum) else { return false };
        let Ok(mut f) = std::fs::File::open(file) else { return false };
        let mut hasher = Sha1::new();
        std::io::copy(&mut f, &mut hasher).is_ok() && hasher.finalize().as_slice() == expected.as_slice()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums_become_stable_item_ids() {
        let hex_sum = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(item_id_from_checksum(hex_sum).as_deref(), Some("0123456789abcdef0123456789abcdef"));
        let b64 = base64::engine::general_purpose::STANDARD.encode(hex::decode(hex_sum).unwrap());
        assert_eq!(item_id_from_checksum(&b64), item_id_from_checksum(hex_sum));
        assert_eq!(item_id_from_checksum("nonsense"), None);
        assert_eq!(item_id_from_checksum(&base64::engine::general_purpose::STANDARD.encode([1u8; 8])), None);
    }

    #[test]
    fn assets_are_read_defensively() {
        let json = json!({"id": "a1", "type": "IMAGE", "checksum": "0123456789abcdef0123456789abcdef01234567", "originalFileName": " IMG_1.jpg ", "fileCreatedAt": "2024-05-06T07:08:09.000Z",
            "isFavorite": true, "isArchived": true, "livePhotoVideoId": "v1", "localDateTime": "2024-05-06T09:08:09.000Z", "exifInfo": {"fileSizeInByte": 1234, "dateTimeOriginal": "x", "timeZone": "UTC+2"}});
        let asset = ImmichAsset::from_json(&json).unwrap();
        assert_eq!((asset.file_name.as_str(), asset.visibility.as_str(), asset.size_bytes, asset.has_metadata_date, asset.favorite), ("IMG_1.jpg", "archive", Some(1234), true, true));
        assert_eq!(asset.created, 1_714_979_289_000);
        assert_eq!(ImmichAsset::from_json(&asset.to_json()).unwrap(), asset, "the saved form reads back the same");
        assert!(ImmichAsset::from_json(&json!({"id": "a", "type": "AUDIO", "checksum": "x"})).is_none());
        assert!(ImmichAsset::from_json(&json!({"id": "a", "type": "IMAGE", "checksum": "x"})).is_none(), "no date, no asset");
        let hidden = ImmichAsset::from_json(&json!({"id": "a", "type": "VIDEO", "checksum": "c", "fileCreatedAt": "2024-01-01T00:00:00Z", "isVisible": false})).unwrap();
        assert_eq!((hidden.visibility.as_str(), hidden.file_name.as_str()), ("hidden", "a.mp4"));
    }

    #[test]
    fn the_api_address_is_tidied() {
        assert_eq!(api_base("immich.example.com/"), "https://immich.example.com/api");
        assert_eq!(api_base("http://10.0.0.5:2283/api"), "http://10.0.0.5:2283/api");
    }
}
