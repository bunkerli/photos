use std::collections::HashMap;
use std::path::PathBuf;

/// The `BUNKERLI_*` settings and the key each sets. A `BUNKERLI_*` setting wins over the same key
/// given by its older name.
pub const BUNKERLI_NAMES: &[(&str, &str)] = &[
    ("BUNKERLI_ENVIRONMENT", "ASPNETCORE_ENVIRONMENT"),
    ("BUNKERLI_LISTEN", "ASPNETCORE_URLS"),
    ("BUNKERLI_ALLOWED_HOSTS", "AllowedHosts"),
    ("BUNKERLI_REQUIRE_HTTPS", "Hosting:RequireHttps"),
    ("BUNKERLI_TRUSTED_PROXIES", "Hosting:TrustedProxies"),
    ("BUNKERLI_STORAGE_ROOT", "Storage:Root"),
    ("BUNKERLI_BLOB_ROOT", "Storage:BlobRoot"),
    ("BUNKERLI_DATABASE_URL", "Storage:Database"),
    ("BUNKERLI_PACK_SIZE", "Storage:PackSize"),
    ("BUNKERLI_ALLOW_PERMANENT_DELETE", "Storage:AllowPermanentDelete"),
    ("BUNKERLI_PEPPER", "Accounts:Pepper"),
    ("BUNKERLI_INVITE_CODE", "Accounts:InviteCode"),
    ("BUNKERLI_ALLOW_REGISTRATION", "Accounts:AllowRegistration"),
    ("BUNKERLI_STORAGE_LIMIT_BYTES", "Accounts:DefaultStorageLimitBytes"),
    ("BUNKERLI_TRAFFIC_LIMIT_BYTES", "Accounts:DefaultTrafficLimitBytes"),
];

/// The server's settings, read from the environment: the `BUNKERLI_*` names (`BUNKERLI_NAMES`), and
/// every setting by its sectioned name as the .NET server read it (`Storage__Root` is section
/// `Storage`, key `Root`, compared without case; `ASPNETCORE_ENVIRONMENT` and `ASPNETCORE_URLS`).
#[derive(Clone, Debug)]
pub struct Config {
    values: HashMap<String, String>,
}

impl Config {
    pub fn from_env() -> Self {
        Self::from_pairs(std::env::vars())
    }

    pub fn from_pairs(pairs: impl IntoIterator<Item = (String, String)>) -> Self {
        let mut values: HashMap<String, String> = pairs
            .into_iter()
            .map(|(k, v)| (k.replace("__", ":").to_ascii_lowercase(), v))
            .collect();
        for (name, key) in BUNKERLI_NAMES {
            if let Some(value) = values.get(&name.to_ascii_lowercase()).filter(|v| !v.trim().is_empty()).cloned() {
                values.insert(key.to_ascii_lowercase(), value);
            }
        }
        Self { values }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.values
            .get(&key.to_ascii_lowercase())
            .map(String::as_str)
            .filter(|v| !v.trim().is_empty())
    }

    pub fn string(&self, key: &str, default: &str) -> String {
        self.get(key).unwrap_or(default).to_string()
    }

    pub fn i64(&self, key: &str, default: i64) -> i64 {
        self.get(key).and_then(|v| v.trim().parse().ok()).unwrap_or(default)
    }

    pub fn bool(&self, key: &str) -> Option<bool> {
        self.get(key).and_then(|v| match v.trim().to_ascii_lowercase().as_str() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        })
    }

    pub fn is_development(&self) -> bool {
        self.get("ASPNETCORE_ENVIRONMENT")
            .or_else(|| self.get("DOTNET_ENVIRONMENT"))
            .is_some_and(|e| e.eq_ignore_ascii_case("Development"))
    }

    pub fn storage(&self) -> StorageOptions {
        StorageOptions {
            root: PathBuf::from(self.string("Storage:Root", "./data")),
            blob_root: PathBuf::from(self.string("Storage:BlobRoot", "./data")),
            pack_size: self.i64("Storage:PackSize", -1),
            allow_permanent_delete: self.bool("Storage:AllowPermanentDelete").unwrap_or(false),
            log_segment_bytes: self.i64("Storage:LogSegmentBytes", 1024 * 1024),
            commit_cache_limit: self.i64("Storage:CommitCacheLimit", 100_000),
            database: self.get("Storage:Database").map(str::to_string),
            database_connections: self.i64("Storage:DatabaseConnections", 16).max(2) as usize,
        }
    }

    pub fn accounts(&self) -> AccountOptions {
        AccountOptions {
            pepper: self.get("Accounts:Pepper").map(str::to_string),
            hash_iterations: self.i64("Accounts:HashIterations", 210_000) as u32,
            allow_registration: self.bool("Accounts:AllowRegistration").unwrap_or(true),
            invite_code: self.get("Accounts:InviteCode").map(str::to_string),
            accept_any_invite_code: self.bool("Accounts:AcceptAnyInviteCode").unwrap_or(false),
            session_days: self.i64("Accounts:SessionDays", 90),
            default_storage_limit_bytes: self.i64("Accounts:DefaultStorageLimitBytes", 100 * 1024 * 1024 * 1024),
            default_traffic_limit_bytes: self.i64("Accounts:DefaultTrafficLimitBytes", 10 * 1024 * 1024 * 1024 * 1024),
            max_login_failures: self.i64("Accounts:MaxLoginFailures", 8) as i32,
            login_lockout_minutes: self.i64("Accounts:LoginLockoutMinutes", 15),
            max_sessions_per_account: self.i64("Accounts:MaxSessionsPerAccount", 20),
        }
    }

    pub fn hosting(&self) -> HostingOptions {
        HostingOptions {
            require_https: self.bool("Hosting:RequireHttps").unwrap_or(!self.is_development()),
            trusted_proxies: self.string(
                "Hosting:TrustedProxies",
                "127.0.0.0/8,::1/128,10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,fc00::/7",
            ),
            forward_limit: self.i64("Hosting:ForwardLimit", 1).max(1) as usize,
            max_concurrent_connections: self.i64("Hosting:MaxConcurrentConnections", 2000).max(1) as usize,
            allowed_hosts: self.string("AllowedHosts", "*"),
        }
    }

    pub fn rate_limits(&self) -> RateLimitOptions {
        RateLimitOptions {
            enabled: self.bool("RateLimits:Enabled").unwrap_or(true),
            login_per_minute: self.i64("RateLimits:LoginPerMinute", 10) as u32,
            register_per_hour: self.i64("RateLimits:RegisterPerHour", 10) as u32,
            salt_per_minute: self.i64("RateLimits:SaltPerMinute", 30) as u32,
            concurrent_hashes: self.i64("RateLimits:ConcurrentHashes", 4) as usize,
            hash_queue: self.i64("RateLimits:HashQueue", 64) as usize,
            blob_writes_per_address: self.i64("RateLimits:BlobWritesPerAddress", 16) as usize,
            concurrent_batches: self.i64("RateLimits:ConcurrentBatches", 8) as usize,
            requests_per_second: self.i64("RateLimits:RequestsPerSecond", 100) as u32,
        }
    }

    pub fn daily_traffic(&self) -> DailyTrafficOptions {
        DailyTrafficOptions {
            limit_bytes: self.i64("DailyTraffic:LimitBytes", 200_000_000_000),
            overhead_percent: self.i64("DailyTraffic:OverheadPercent", 10),
            response_overhead_bytes: self.i64("DailyTraffic:ResponseOverheadBytes", 1024),
        }
    }

    /// The address to listen on, from the first `ASPNETCORE_URLS` entry (`http://+:8080`).
    pub fn listen_address(&self) -> String {
        let urls = self.get("ASPNETCORE_URLS").or_else(|| self.get("urls")).unwrap_or("http://localhost:5000");
        let first = urls.split(';').next().unwrap_or("").trim();
        let rest = first.strip_prefix("http://").unwrap_or(first);
        let rest = rest.trim_end_matches('/');
        let (host, port) = rest.rsplit_once(':').unwrap_or((rest, "80"));
        let host = match host {
            "+" | "*" | "" | "0.0.0.0" => "0.0.0.0",
            "localhost" => "127.0.0.1",
            other => other,
        };
        format!("{host}:{port}")
    }
}

#[derive(Clone, Debug)]
pub struct StorageOptions {
    pub root: PathBuf,
    pub blob_root: PathBuf,
    pub pack_size: i64,
    pub allow_permanent_delete: bool,
    pub log_segment_bytes: i64,
    pub commit_cache_limit: i64,
    /// A Postgres URL: accounts, commits, index pointers, deletions and the blob index go there
    /// instead of under `root`.
    pub database: Option<String>,
    pub database_connections: usize,
}

impl StorageOptions {
    /// Everything under `dir`, with the defaults.
    #[cfg(test)]
    pub fn local(dir: &std::path::Path) -> Self {
        Config::from_pairs([("Storage:Root".to_string(), dir.display().to_string()), ("Storage:BlobRoot".to_string(), dir.display().to_string())])
            .storage()
    }
}

#[derive(Clone, Debug)]
pub struct AccountOptions {
    pub pepper: Option<String>,
    pub hash_iterations: u32,
    pub allow_registration: bool,
    pub invite_code: Option<String>,
    pub accept_any_invite_code: bool,
    pub session_days: i64,
    pub default_storage_limit_bytes: i64,
    pub default_traffic_limit_bytes: i64,
    pub max_login_failures: i32,
    pub login_lockout_minutes: i64,
    pub max_sessions_per_account: i64,
}

#[derive(Clone, Debug)]
pub struct HostingOptions {
    pub require_https: bool,
    pub trusted_proxies: String,
    pub forward_limit: usize,
    pub max_concurrent_connections: usize,
    pub allowed_hosts: String,
}

#[derive(Clone, Debug)]
pub struct RateLimitOptions {
    pub enabled: bool,
    pub login_per_minute: u32,
    pub register_per_hour: u32,
    pub salt_per_minute: u32,
    pub concurrent_hashes: usize,
    pub hash_queue: usize,
    pub blob_writes_per_address: usize,
    pub concurrent_batches: usize,
    pub requests_per_second: u32,
}

#[derive(Clone, Debug)]
pub struct DailyTrafficOptions {
    pub limit_bytes: i64,
    pub overhead_percent: i64,
    pub response_overhead_bytes: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(pairs: &[(&str, &str)]) -> Config {
        Config::from_pairs(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())))
    }

    #[test]
    fn bunkerli_names_win_over_the_old_names() {
        let c = config(&[("Storage__Root", "/old"), ("BUNKERLI_STORAGE_ROOT", "/new"), ("Accounts__Pepper", "old-pepper")]);
        assert_eq!(c.storage().root, PathBuf::from("/new"));
        assert_eq!(c.accounts().pepper.as_deref(), Some("old-pepper"));
        let c = config(&[("BUNKERLI_ENVIRONMENT", "Development"), ("BUNKERLI_LISTEN", "0.0.0.0:8080"), ("BUNKERLI_REQUIRE_HTTPS", "true"), ("BUNKERLI_STORAGE_ROOT", " ")]);
        assert!(c.is_development());
        assert!(c.hosting().require_https);
        assert_eq!(c.listen_address(), "0.0.0.0:8080");
        assert_eq!(c.storage().root, PathBuf::from("./data"));
    }
}
