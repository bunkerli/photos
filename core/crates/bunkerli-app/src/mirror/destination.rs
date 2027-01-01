use bunkerli_core::mirror::S3Config;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// What the pack size can be set to (KiB; 0 is off).
pub const PACK_SIZES: [u32; 6] = [0, 64, 256, 1024, 4096, 16384];
const DEFAULT_PACK_KB: u32 = 64;

/// Where the account's mirror is: any S3-compatible store. Saved sealed, so the server never
/// sees these.
#[derive(Clone, Debug, PartialEq)]
pub struct MirrorDestination {
    pub s3: S3Config,
    /// How big, in KiB, a pack of small blobs gets before it is written; 0 for no packing. Every
    /// device uses the same, since it is part of the sealed settings.
    pub pack_kb: u32,
}

impl MirrorDestination {
    /// `doc` is the sealed document: `{"v": 1, "s3": {...}, "pack_kb": 64}`.
    pub fn from_document(doc: &Value) -> Option<MirrorDestination> {
        let s3: S3Config = serde_json::from_value(doc.get("s3")?.clone()).ok()?;
        let pack_kb = doc.get("pack_kb").and_then(Value::as_u64).map_or(DEFAULT_PACK_KB, |n| n as u32);
        Some(MirrorDestination { s3, pack_kb })
    }

    pub fn to_document(&self) -> Value {
        json!({ "v": 1, "s3": self.s3, "pack_kb": self.pack_kb })
    }

    pub fn pack_bytes(&self) -> usize {
        self.pack_kb as usize * 1024
    }

    /// What was typed as an endpoint, made into a URL: `https://` when it has no scheme, and no
    /// trailing slash.
    pub fn normalize_endpoint(typed: &str) -> String {
        let text = typed.trim();
        if text.is_empty() {
            return String::new();
        }
        let with_scheme = if text.contains("://") { text.to_string() } else { format!("https://{text}") };
        with_scheme.strip_suffix('/').map(String::from).unwrap_or(with_scheme)
    }

    fn authority(&self) -> Option<&str> {
        let rest = self.s3.endpoint.split_once("://")?.1;
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        (!authority.is_empty()).then_some(authority)
    }

    fn host(&self) -> &str {
        let Some(authority) = self.authority() else { return &self.s3.endpoint };
        let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        if host.starts_with('[') { host } else { host.split(':').next().unwrap_or(host) }
    }

    /// What is still missing or wrong, by the names the form uses; empty when complete.
    pub fn missing(&self) -> Vec<&'static str> {
        let s = &self.s3;
        let mut out = Vec::new();
        if self.authority().is_none() {
            out.push("endpoint");
        }
        if s.region.is_empty() {
            out.push("region");
        }
        if s.bucket.is_empty() || s.bucket.contains('/') {
            out.push("bucket");
        }
        if s.access_key.is_empty() {
            out.push("access key ID");
        }
        if s.secret_key.is_empty() {
            out.push("secret access key");
        }
        out
    }

    /// A short name for lists: `bucket on host` (`bucket/folder on host` when it has a folder).
    pub fn label(&self) -> String {
        let folder = self.s3.prefix.trim_matches('/');
        let folder = if folder.is_empty() { String::new() } else { format!("/{folder}") };
        format!("{}{folder} on {}", self.s3.bucket, self.host())
    }

    /// What makes two destinations the same mirror (the core names its lease and caches by the same
    /// three things).
    pub fn identity(&self) -> String {
        format!("{}|{}|{}", self.s3.endpoint.to_lowercase(), self.s3.bucket, self.s3.prefix.trim_matches('/'))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MirrorState {
    #[default]
    NotSetUp,
    Idle,
    Running,
    Waiting,
    Paused,
    Off,
    Error,
}

impl MirrorState {
    pub fn as_str(self) -> &'static str {
        match self {
            MirrorState::NotSetUp => "notSetUp",
            MirrorState::Idle => "idle",
            MirrorState::Running => "running",
            MirrorState::Waiting => "waiting",
            MirrorState::Paused => "paused",
            MirrorState::Off => "off",
            MirrorState::Error => "error",
        }
    }
}

/// What the last successful run did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MirrorLast {
    /// Milliseconds since the epoch.
    pub at: i64,
    pub head: u64,
    pub blobs: u64,
    pub bytes: u64,
    /// Objects the store confirmed by checksum, and ones it took without saying whether they
    /// arrived intact.
    #[serde(default)]
    pub verified: u64,
    #[serde(default)]
    pub unverified: u64,
}

/// How far the mirror is behind the vault, worked out from two roots this device can compare: the
/// root of the tree the mirror is complete up to and the root of the vault's head. A file added
/// and deleted since is not in the difference though the mirror copies its version too.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct MirrorBehind {
    /// Commits the mirror lacks, when the server could be asked.
    pub versions: Option<u64>,
    pub files: u64,
    pub bytes: u64,
    /// App-specific original items among `files`, when the app counts them.
    pub items: Option<u64>,
    /// The vault is what the mirror holds.
    pub current: bool,
    /// The mirror could not be asked just now: the position is the last this device saw of it.
    pub cached: bool,
    pub seen_at: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn destination(endpoint: &str, prefix: &str) -> MirrorDestination {
        MirrorDestination { s3: S3Config { endpoint: endpoint.into(), region: "eu".into(), bucket: "vault".into(), prefix: prefix.into(), access_key: "k".into(), secret_key: "s".into() }, pack_kb: 64 }
    }

    #[test]
    fn an_endpoint_gets_https_and_loses_its_trailing_slash() {
        assert_eq!(MirrorDestination::normalize_endpoint(" s3.example.com/ "), "https://s3.example.com");
        assert_eq!(MirrorDestination::normalize_endpoint("http://127.0.0.1:9000"), "http://127.0.0.1:9000");
        assert_eq!(MirrorDestination::normalize_endpoint("  "), "");
    }

    #[test]
    fn the_label_names_bucket_folder_and_host() {
        assert_eq!(destination("https://s3.eu.example.com:9000/", "/backup/").label(), "vault/backup on s3.eu.example.com");
        assert_eq!(destination("https://s3.example.com", "").label(), "vault on s3.example.com");
    }

    #[test]
    fn missing_lists_what_the_form_still_needs() {
        let mut d = destination("not a url", "");
        d.s3.bucket = "a/b".into();
        d.s3.secret_key.clear();
        assert_eq!(d.missing(), vec!["endpoint", "bucket", "secret access key"]);
        assert!(destination("https://s3.example.com", "").missing().is_empty());
    }

    #[test]
    fn the_document_round_trips_and_defaults_the_pack_size() {
        let d = destination("https://s3.example.com", "x");
        assert_eq!(MirrorDestination::from_document(&d.to_document()), Some(d.clone()));
        let mut old = d.to_document();
        old.as_object_mut().unwrap().remove("pack_kb");
        assert_eq!(MirrorDestination::from_document(&old).unwrap().pack_kb, 64);
        assert_eq!(destination("https://S3.Example.com", "/x/").identity(), d.identity().replace("s3.example.com", "s3.example.com"));
    }
}
