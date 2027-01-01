//! Accounts and sessions. The server holds only what a client hands it: the login key's hash (never
//! the password or the key), the KDF salt, the public key and two keys wrapped under a key it
//! cannot derive. Stored hash: `PBKDF2-HMAC-SHA512(HMAC-SHA256(pepper, login_key), salt)`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use base64::Engine;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256, Sha512};

use crate::config::AccountOptions;
use crate::db::Db;
use crate::formats;
use crate::sql::{Row, args};
use crate::time::Clock;

pub const SALT_LENGTH: usize = 16;
const HASH_LENGTH: usize = 32;
const SESSION_CACHE_TTL: Duration = Duration::from_secs(30);
const MAX_CACHED_SESSIONS: usize = 10_000;

#[derive(Clone, Debug)]
pub struct UserRecord {
    pub id: String,
    pub username: String,
    pub kdf_salt: Vec<u8>,
    pub public_key: Vec<u8>,
    pub wrapped_private_key: Vec<u8>,
    pub wrapped_vault_key: Vec<u8>,
}

pub struct NewAccount {
    pub username: String,
    pub kdf_salt: Vec<u8>,
    pub login_key: Vec<u8>,
    pub public_key: Vec<u8>,
    pub wrapped_private_key: Vec<u8>,
    pub wrapped_vault_key: Vec<u8>,
}

pub struct SessionGrant {
    pub token: String,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

pub enum LoginResult {
    Success(UserRecord),
    InvalidCredentials,
    LockedOut,
}

/// What the recovery phrase opens: the account's two keys wrapped under the recovery key.
pub struct RecoveryKeys {
    pub wrapped_private_key: Vec<u8>,
    pub wrapped_vault_key: Vec<u8>,
}

pub enum RecoveryResult<T> {
    Success(T),
    InvalidCredentials,
    LockedOut,
}

/// A new password set with the recovery phrase.
pub struct PasswordReset {
    pub login_key: Vec<u8>,
    pub kdf_salt: Vec<u8>,
    pub wrapped_private_key: Vec<u8>,
    pub wrapped_vault_key: Vec<u8>,
}

struct RecoveryRow {
    user: UserRecord,
    auth_hash: Vec<u8>,
    keys: RecoveryKeys,
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    getrandom::fill(&mut out).expect("system randomness");
    out
}

pub struct PasswordHasher {
    pepper: Vec<u8>,
    pub iterations: u32,
}

impl PasswordHasher {
    /// `local_root`: the storage directory, where a pepper is generated when none is configured.
    pub fn new(options: &AccountOptions, local_root: Option<&Path>) -> Result<Self> {
        Ok(Self { pepper: load_pepper(options, local_root)?, iterations: options.hash_iterations })
    }

    pub fn hash(&self, login_key: &[u8], salt: &[u8], iterations: u32) -> Vec<u8> {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.pepper).expect("any key length");
        mac.update(login_key);
        let peppered = mac.finalize().into_bytes();
        let mut out = vec![0u8; HASH_LENGTH];
        pbkdf2::pbkdf2_hmac::<Sha512>(&peppered, salt, iterations, &mut out);
        out
    }

    pub fn verify(&self, login_key: &[u8], salt: &[u8], iterations: u32, expected: &[u8]) -> bool {
        constant_time_eq(&self.hash(login_key, salt, iterations), expected)
    }

    /// A stable stand-in salt for a username with no account, so salt lookups reveal nothing.
    pub fn decoy_salt(&self, username: &str) -> Vec<u8> {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.pepper).expect("any key length");
        mac.update(format!("decoy-salt\n{}", username.to_lowercase()).as_bytes());
        mac.finalize().into_bytes()[..SALT_LENGTH].to_vec()
    }
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn load_pepper(options: &AccountOptions, local_root: Option<&Path>) -> Result<Vec<u8>> {
    if let Some(configured) = &options.pepper {
        let pepper = base64::engine::general_purpose::STANDARD.decode(configured.trim())?;
        if pepper.len() < 32 {
            bail!("BUNKERLI_PEPPER must be at least 32 bytes, base64-encoded.");
        }
        return Ok(pepper);
    }
    let Some(root) = local_root else {
        bail!("BUNKERLI_PEPPER must be set when the accounts are in Postgres (BUNKERLI_DATABASE_URL): there is no storage directory to keep a generated one in.");
    };
    let (text, path, made) = stored_secret(root, "pepper", || base64::engine::general_purpose::STANDARD.encode(random_bytes::<32>()))?;
    tracing::warn!(
        "No pepper is configured (BUNKERLI_PEPPER), so the server {} {}: anyone with a copy of the storage directory has everything needed to attack the password hashes. For more protection, set BUNKERLI_PEPPER to this file's contents and move the file out of the storage directory.",
        if made { "generated one and keeps it in" } else { "is using the one it generated in" },
        path.display()
    );
    Ok(base64::engine::general_purpose::STANDARD.decode(text.trim())?)
}

/// A secret the server made for itself and keeps in `<root>/.accounts/<name>`, readable by its
/// user alone: the file's contents, its path, and whether it was made just now.
fn stored_secret(root: &Path, name: &str, make: impl FnOnce() -> String) -> Result<(String, std::path::PathBuf, bool)> {
    let path = crate::db::ensure_directory(root)?.join(name);
    if let Ok(text) = std::fs::read_to_string(&path) {
        return Ok((text.trim().to_string(), path, false));
    }
    let text = make();
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    std::io::Write::write_all(&mut options.open(&path)?, text.as_bytes())?;
    Ok((text, path, true))
}

/// After too many consecutive failures for one key, attempts are refused until the lockout passes.
/// In memory; purged when it grows large.
pub struct LoginThrottle {
    limit: i32,
    lockout_ms: i64,
    state: Mutex<HashMap<String, (i32, i64, i64)>>,
}

impl LoginThrottle {
    pub fn new(options: &AccountOptions) -> Self {
        Self {
            limit: options.max_login_failures,
            lockout_ms: options.login_lockout_minutes * 60_000,
            state: Mutex::new(HashMap::new()),
        }
    }

    pub fn is_locked(&self, key: &str, now: i64) -> bool {
        self.state.lock().unwrap().get(&key.to_lowercase()).is_some_and(|s| s.1 > now)
    }

    pub fn record_failure(&self, key: &str, now: i64) {
        let mut state = self.state.lock().unwrap();
        if state.len() > 10_000 {
            let lockout = self.lockout_ms;
            state.retain(|_, s| !(s.1 <= now && now - s.2 > lockout));
        }
        let entry = state.entry(key.to_lowercase()).or_insert((0, i64::MIN, now));
        let stale = now - entry.2 > self.lockout_ms && entry.1 <= now;
        let failures = if stale || (entry.1 <= now && entry.0 >= self.limit) { 1 } else { entry.0 + 1 };
        let locked_until = if failures >= self.limit { now + self.lockout_ms } else { entry.1 };
        *entry = (failures, locked_until, now);
    }

    pub fn reset(&self, key: &str) {
        self.state.lock().unwrap().remove(&key.to_lowercase());
    }
}

/// The invite code a new account must present, when `Accounts:InviteCode` sets one; without one
/// anyone who reaches the server can register. `Accounts:AcceptAnyInviteCode` accepts every code.
pub struct InviteGate {
    code: Option<Vec<u8>>,
    accept_any: bool,
}

impl InviteGate {
    pub fn new(options: &AccountOptions) -> Result<Self> {
        let accept_any = options.accept_any_invite_code;
        let configured = normalize_code(options.invite_code.as_deref());
        if configured.is_empty() {
            if options.allow_registration && !accept_any {
                tracing::warn!("Registration is open: anyone who can reach this server can create an account. Set BUNKERLI_INVITE_CODE to require a code, or BUNKERLI_ALLOW_REGISTRATION=false once everyone has an account.");
            }
            return Ok(Self { code: None, accept_any });
        }
        if configured.len() < 12 && !accept_any {
            bail!("BUNKERLI_INVITE_CODE must be at least 12 characters (letters and digits); a short code can be guessed.");
        }
        Ok(Self { code: Some(configured.into_bytes()), accept_any })
    }

    pub fn accepts(&self, code: Option<&str>) -> bool {
        match &self.code {
            Some(expected) => self.accept_any || constant_time_eq(expected, normalize_code(code).as_bytes()),
            None => true,
        }
    }
}

fn normalize_code(code: Option<&str>) -> String {
    code.unwrap_or("").chars().filter(|c| *c != '-' && *c != ' ').flat_map(char::to_uppercase).collect()
}

struct CachedSession {
    user: Arc<UserRecord>,
    expires_at: i64,
    checked: Instant,
}

pub struct Accounts {
    db: Arc<Db>,
    pub hasher: PasswordHasher,
    throttle: LoginThrottle,
    options: AccountOptions,
    clock: Clock,
    sessions: Mutex<HashMap<[u8; 32], CachedSession>>,
}

fn hash_token(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

impl Accounts {
    pub fn new(db: Arc<Db>, options: AccountOptions, local_root: Option<&Path>, clock: Clock) -> Result<Self> {
        Ok(Self {
            hasher: PasswordHasher::new(&options, local_root)?,
            throttle: LoginThrottle::new(&options),
            db,
            options,
            clock,
            sessions: Mutex::new(HashMap::new()),
        })
    }

    fn session_lifetime_secs(&self) -> i64 {
        self.options.session_days * 86_400
    }

    pub fn register(&self, account: NewAccount) -> Result<Option<UserRecord>> {
        let id = uuid::Uuid::new_v7(uuid::Timestamp::from_unix(
            uuid::NoContext,
            self.clock.now_secs() as u64,
            self.clock.now().timestamp_subsec_nanos(),
        ))
        .to_string();
        let auth_salt = random_bytes::<SALT_LENGTH>().to_vec();
        let iterations = self.hasher.iterations;
        let hash = self.hasher.hash(&account.login_key, &auth_salt, iterations);
        let (storage, traffic, now) =
            (self.options.default_storage_limit_bytes, self.options.default_traffic_limit_bytes, self.clock.now_secs());
        let user = UserRecord {
            id: id.clone(),
            username: account.username.clone(),
            kdf_salt: account.kdf_salt.clone(),
            public_key: account.public_key.clone(),
            wrapped_private_key: account.wrapped_private_key.clone(),
            wrapped_vault_key: account.wrapped_vault_key.clone(),
        };
        let inserted = self.db.write_blocking(move |c| {
            let inserted = c.execute(
                "INSERT INTO users (id, username, kdf_salt, auth_salt, auth_hash, hash_iterations, public_key,
                                    wrapped_private_key, wrapped_vault_key, storage_limit_bytes, traffic_limit_bytes, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12) ON CONFLICT DO NOTHING",
                args![
                    id, account.username, account.kdf_salt, auth_salt, hash, iterations, account.public_key,
                    account.wrapped_private_key, account.wrapped_vault_key, storage, traffic, now
                ],
            )?;
            Ok(inserted == 1)
        })?;
        if inserted {
            tracing::info!(user = %user.id, "account registered");
        }
        Ok(inserted.then_some(user))
    }

    pub fn kdf_salt(&self, username: &str) -> Result<Vec<u8>> {
        if !formats::is_username(username) {
            let short: String = username.chars().take(64).collect();
            return Ok(self.hasher.decoy_salt(&short));
        }
        let name = username.to_string();
        let found: Option<Vec<u8>> = self
            .db
            .read_blocking(|c| c.query_opt("SELECT kdf_salt FROM users WHERE username = ?1", args![&name])?.map(|r| r.get(0)).transpose())?;
        Ok(found.unwrap_or_else(|| self.hasher.decoy_salt(username)))
    }

    /// Checks a login key. Failures are counted per username and client address.
    pub fn login(&self, username: &str, login_key: &[u8], client: &str) -> Result<LoginResult> {
        let dummy = [0u8; SALT_LENGTH];
        if !formats::is_username(username) {
            self.hasher.hash(login_key, &dummy, self.hasher.iterations);
            return Ok(LoginResult::InvalidCredentials);
        }
        let key = format!("login:{client}\n{username}");
        let now = self.clock.now_ms();
        if self.throttle.is_locked(&key, now) {
            return Ok(LoginResult::LockedOut);
        }
        let name = username.to_string();
        let found = self.db.read_blocking(|c| {
            c.query_opt(
                "SELECT id, username, kdf_salt, auth_salt, auth_hash, hash_iterations, public_key, wrapped_private_key, wrapped_vault_key
                 FROM users WHERE username = ?1",
                args![&name],
            )?
            .map(|r: Row| -> Result<_> {
                Ok((
                    UserRecord {
                        id: r.get(0)?,
                        username: r.get(1)?,
                        kdf_salt: r.get(2)?,
                        public_key: r.get(6)?,
                        wrapped_private_key: r.get(7)?,
                        wrapped_vault_key: r.get(8)?,
                    },
                    r.get::<Vec<u8>>(3)?,
                    r.get::<Vec<u8>>(4)?,
                    r.get::<u32>(5)?,
                ))
            })
            .transpose()
        })?;
        let user = match found {
            Some((user, salt, hash, iterations)) if self.hasher.verify(login_key, &salt, iterations, &hash) => Some(user),
            Some(_) => None,
            None => {
                self.hasher.hash(login_key, &dummy, self.hasher.iterations);
                None
            }
        };
        match user {
            Some(user) => {
                self.throttle.reset(&key);
                Ok(LoginResult::Success(user))
            }
            None => {
                self.throttle.record_failure(&key, now);
                Ok(LoginResult::InvalidCredentials)
            }
        }
    }

    pub fn create_session(&self, user_id: &str) -> Result<SessionGrant> {
        let token = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random_bytes::<32>());
        let now = self.clock.now();
        let expires = now + chrono::Duration::seconds(self.session_lifetime_secs());
        let (hash, user, ticks, expires_secs, now_secs, max) = (
            hash_token(&token),
            user_id.to_string(),
            self.clock.now_ticks(),
            expires.timestamp(),
            now.timestamp(),
            self.options.max_sessions_per_account,
        );
        self.db.write_blocking(move |c| {
            c.execute(
                "INSERT INTO sessions (token_hash, user_id, created_at, expires_at) VALUES (?1, ?2, ?3, ?4)",
                args![&hash, &user, ticks, expires_secs],
            )?;
            c.execute("DELETE FROM sessions WHERE expires_at < ?1", args![now_secs])?;
            c.execute(
                "DELETE FROM sessions WHERE user_id = ?1 AND token_hash NOT IN
                    (SELECT token_hash FROM sessions WHERE user_id = ?1 ORDER BY created_at DESC LIMIT ?2)",
                args![user, max],
            )?;
            Ok(())
        })?;
        Ok(SessionGrant { token, expires_at: expires })
    }

    /// The account a live token belongs to, from memory when it was checked in the last 30 s.
    pub fn authenticate_cached(&self, token: &str) -> Option<Arc<UserRecord>> {
        let hash = hash_token(token);
        let sessions = self.sessions.lock().unwrap();
        let cached = sessions.get(&hash)?;
        (cached.checked.elapsed() < SESSION_CACHE_TTL && cached.expires_at > self.clock.now_secs()).then(|| cached.user.clone())
    }

    /// The account a live token belongs to; using it renews it once half its lifetime has passed.
    pub fn authenticate(&self, token: &str) -> Result<Option<Arc<UserRecord>>> {
        if let Some(user) = self.authenticate_cached(token) {
            return Ok(Some(user));
        }
        let hash = hash_token(token);
        let now = self.clock.now_secs();
        let found = self.db.read_blocking(|c| {
            c.query_opt(
                "SELECT u.id, u.username, u.kdf_salt, u.public_key, u.wrapped_private_key, u.wrapped_vault_key, s.expires_at
                 FROM sessions s JOIN users u ON u.id = s.user_id WHERE s.token_hash = ?1 AND s.expires_at > ?2",
                args![&hash, now],
            )?
            .map(|r: Row| -> Result<_> {
                Ok((
                    UserRecord {
                        id: r.get(0)?,
                        username: r.get(1)?,
                        kdf_salt: r.get(2)?,
                        public_key: r.get(3)?,
                        wrapped_private_key: r.get(4)?,
                        wrapped_vault_key: r.get(5)?,
                    },
                    r.get::<i64>(6)?,
                ))
            })
            .transpose()
        })?;
        let Some((user, mut expires_at)) = found else {
            self.sessions.lock().unwrap().remove(&hash);
            return Ok(None);
        };
        let lifetime = self.session_lifetime_secs();
        if expires_at - now < lifetime / 2 {
            expires_at = now + lifetime;
            self.db.write_blocking(move |c| {
                c.execute("UPDATE sessions SET expires_at = ?1 WHERE token_hash = ?2", args![expires_at, &hash])?;
                Ok(())
            })?;
        }
        let user = Arc::new(user);
        let mut sessions = self.sessions.lock().unwrap();
        if sessions.len() >= MAX_CACHED_SESSIONS {
            sessions.retain(|_, s| s.checked.elapsed() < SESSION_CACHE_TTL);
            if sessions.len() >= MAX_CACHED_SESSIONS {
                sessions.clear();
            }
        }
        sessions.insert(hash, CachedSession { user: user.clone(), expires_at, checked: Instant::now() });
        Ok(Some(user))
    }

    pub fn revoke_session(&self, token: &str) -> Result<()> {
        let hash = hash_token(token);
        self.sessions.lock().unwrap().remove(&hash);
        self.db.write_blocking(move |c| {
            c.execute("DELETE FROM sessions WHERE token_hash = ?1", args![&hash])?;
            Ok(())
        })
    }

    /// Replaces the login key and both wrapped keys after checking the current login key; every
    /// other session of the account ends. The hashing happens outside the write, which only applies
    /// if the stored hash is still the one that was checked.
    #[allow(clippy::too_many_arguments)]
    pub fn change_password(
        &self,
        user_id: &str,
        current: &[u8],
        new_key: &[u8],
        new_kdf_salt: Vec<u8>,
        new_private: Vec<u8>,
        new_vault: Vec<u8>,
        keep_token: &str,
    ) -> Result<bool> {
        let key = format!("password-change:{user_id}");
        let now = self.clock.now_ms();
        if self.throttle.is_locked(&key, now) {
            return Ok(false);
        }
        let id = user_id.to_string();
        let stored: Option<(Vec<u8>, Vec<u8>, u32)> = self.db.read_blocking(|c| {
            c.query_opt("SELECT auth_salt, auth_hash, hash_iterations FROM users WHERE id = ?1", args![&id])?
                .map(|r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .transpose()
        })?;
        let Some((salt, old_hash, iterations)) = stored.filter(|(s, h, i)| self.hasher.verify(current, s, *i, h)) else {
            self.throttle.record_failure(&key, now);
            return Ok(false);
        };
        let _ = (salt, iterations);
        let auth_salt = random_bytes::<SALT_LENGTH>().to_vec();
        let iterations = self.hasher.iterations;
        let hash = self.hasher.hash(new_key, &auth_salt, iterations);
        let keep = hash_token(keep_token);
        let changed = self.db.write_blocking(move |c| {
            let updated = c.execute(
                "UPDATE users SET kdf_salt = ?1, auth_salt = ?2, auth_hash = ?3, hash_iterations = ?4,
                                  wrapped_private_key = ?5, wrapped_vault_key = ?6
                 WHERE id = ?7 AND auth_hash = ?8",
                args![new_kdf_salt, auth_salt, hash, iterations, new_private, new_vault, &id, old_hash],
            )?;
            if updated == 1 {
                c.execute("DELETE FROM sessions WHERE user_id = ?1 AND token_hash <> ?2", args![&id, &keep])?;
            }
            Ok(updated == 1)
        })?;
        if !changed {
            return Ok(false);
        }
        self.sessions.lock().unwrap().retain(|_, s| s.user.id != user_id);
        self.throttle.reset(&key);
        tracing::info!(user = %user_id, "password changed, other sessions ended");
        Ok(true)
    }

    /// Sets the account's recovery phrase, replacing any before: the recovery login key's hash and
    /// both keys wrapped under the recovery key. The current login key must be right, so a stolen
    /// session token cannot plant a phrase of its own.
    pub fn set_recovery(&self, user_id: &str, current: &[u8], recovery_login_key: &[u8], keys: RecoveryKeys) -> Result<bool> {
        let key = format!("recovery-set:{user_id}");
        let now = self.clock.now_ms();
        if self.throttle.is_locked(&key, now) {
            return Ok(false);
        }
        let id = user_id.to_string();
        let stored: Option<(Vec<u8>, Vec<u8>, u32)> = self.db.read_blocking(|c| {
            c.query_opt("SELECT auth_salt, auth_hash, hash_iterations FROM users WHERE id = ?1", args![&id])?
                .map(|r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .transpose()
        })?;
        if !stored.is_some_and(|(s, h, i)| self.hasher.verify(current, &s, i, &h)) {
            self.throttle.record_failure(&key, now);
            return Ok(false);
        }
        let auth_salt = random_bytes::<SALT_LENGTH>().to_vec();
        let iterations = self.hasher.iterations;
        let hash = self.hasher.hash(recovery_login_key, &auth_salt, iterations);
        let created = self.clock.now_secs();
        self.db.write_blocking(move |c| {
            c.execute(
                "INSERT INTO recovery (user_id, auth_salt, auth_hash, hash_iterations, wrapped_private_key, wrapped_vault_key, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT (user_id) DO UPDATE SET auth_salt = excluded.auth_salt, auth_hash = excluded.auth_hash,
                     hash_iterations = excluded.hash_iterations, wrapped_private_key = excluded.wrapped_private_key,
                     wrapped_vault_key = excluded.wrapped_vault_key, created_at = excluded.created_at",
                args![&id, auth_salt, hash, iterations, keys.wrapped_private_key, keys.wrapped_vault_key, created],
            )?;
            Ok(())
        })?;
        self.throttle.reset(&key);
        tracing::info!(user = %user_id, "recovery phrase set");
        Ok(true)
    }

    /// When the account's recovery phrase was made (Unix seconds), if it has one.
    pub fn recovery_created_at(&self, user_id: &str) -> Result<Option<i64>> {
        let id = user_id.to_string();
        self.db.read_blocking(|c| c.query_opt("SELECT created_at FROM recovery WHERE user_id = ?1", args![&id])?.map(|r| r.get(0)).transpose())
    }

    /// The account's keys wrapped under its recovery phrase's key, if it has a phrase.
    pub fn recovery_wrapped_keys(&self, user_id: &str) -> Result<Option<RecoveryKeys>> {
        let id = user_id.to_string();
        self.db.read_blocking(|c| {
            c.query_opt("SELECT wrapped_private_key, wrapped_vault_key FROM recovery WHERE user_id = ?1", args![&id])?
                .map(|r| Ok(RecoveryKeys { wrapped_private_key: r.get(0)?, wrapped_vault_key: r.get(1)? }))
                .transpose()
        })
    }

    /// Checks a recovery login key as `login` checks a login key, counting failures per username
    /// and client address.
    fn check_recovery(&self, username: &str, recovery_login_key: &[u8], client: &str) -> Result<RecoveryResult<RecoveryRow>> {
        let dummy = [0u8; SALT_LENGTH];
        if !formats::is_username(username) {
            self.hasher.hash(recovery_login_key, &dummy, self.hasher.iterations);
            return Ok(RecoveryResult::InvalidCredentials);
        }
        let key = format!("recover:{client}\n{username}");
        let now = self.clock.now_ms();
        if self.throttle.is_locked(&key, now) {
            return Ok(RecoveryResult::LockedOut);
        }
        let name = username.to_string();
        let found = self.db.read_blocking(|c| {
            c.query_opt(
                "SELECT u.id, u.username, u.kdf_salt, u.public_key, u.wrapped_private_key, u.wrapped_vault_key,
                        r.auth_salt, r.auth_hash, r.hash_iterations, r.wrapped_private_key, r.wrapped_vault_key
                 FROM users u JOIN recovery r ON r.user_id = u.id WHERE u.username = ?1",
                args![&name],
            )?
            .map(|r: Row| -> Result<_> {
                Ok((
                    RecoveryRow {
                        user: UserRecord {
                            id: r.get(0)?,
                            username: r.get(1)?,
                            kdf_salt: r.get(2)?,
                            public_key: r.get(3)?,
                            wrapped_private_key: r.get(4)?,
                            wrapped_vault_key: r.get(5)?,
                        },
                        auth_hash: r.get(7)?,
                        keys: RecoveryKeys { wrapped_private_key: r.get(9)?, wrapped_vault_key: r.get(10)? },
                    },
                    r.get::<Vec<u8>>(6)?,
                    r.get::<u32>(8)?,
                ))
            })
            .transpose()
        })?;
        let row = match found {
            Some((row, salt, iterations)) if self.hasher.verify(recovery_login_key, &salt, iterations, &row.auth_hash) => Some(row),
            Some(_) => None,
            None => {
                self.hasher.hash(recovery_login_key, &dummy, self.hasher.iterations);
                None
            }
        };
        match row {
            Some(row) => {
                self.throttle.reset(&key);
                Ok(RecoveryResult::Success(row))
            }
            None => {
                self.throttle.record_failure(&key, now);
                Ok(RecoveryResult::InvalidCredentials)
            }
        }
    }

    /// The keys the recovery phrase wraps, once its login key is checked. No session is made: the
    /// client sets a new password next (`reset_password`).
    pub fn recovery_keys(&self, username: &str, recovery_login_key: &[u8], client: &str) -> Result<RecoveryResult<RecoveryKeys>> {
        Ok(match self.check_recovery(username, recovery_login_key, client)? {
            RecoveryResult::Success(row) => RecoveryResult::Success(row.keys),
            RecoveryResult::InvalidCredentials => RecoveryResult::InvalidCredentials,
            RecoveryResult::LockedOut => RecoveryResult::LockedOut,
        })
    }

    /// Sets a new password with the recovery phrase: after its login key is checked, the login
    /// key, KDF salt and password-wrapped keys are replaced and every session of the account ends.
    /// The recovery phrase stays valid. The write applies only if the recovery hash is still the
    /// one that was checked.
    pub fn reset_password(&self, username: &str, recovery_login_key: &[u8], reset: PasswordReset, client: &str) -> Result<RecoveryResult<UserRecord>> {
        let row = match self.check_recovery(username, recovery_login_key, client)? {
            RecoveryResult::Success(row) => row,
            RecoveryResult::InvalidCredentials => return Ok(RecoveryResult::InvalidCredentials),
            RecoveryResult::LockedOut => return Ok(RecoveryResult::LockedOut),
        };
        let auth_salt = random_bytes::<SALT_LENGTH>().to_vec();
        let iterations = self.hasher.iterations;
        let hash = self.hasher.hash(&reset.login_key, &auth_salt, iterations);
        let user = UserRecord {
            kdf_salt: reset.kdf_salt.clone(),
            wrapped_private_key: reset.wrapped_private_key.clone(),
            wrapped_vault_key: reset.wrapped_vault_key.clone(),
            ..row.user
        };
        let (id, recovery_hash) = (user.id.clone(), row.auth_hash);
        let changed = self.db.write_blocking(move |c| {
            let updated = c.execute(
                "UPDATE users SET kdf_salt = ?1, auth_salt = ?2, auth_hash = ?3, hash_iterations = ?4,
                                  wrapped_private_key = ?5, wrapped_vault_key = ?6
                 WHERE id = ?7 AND EXISTS (SELECT 1 FROM recovery WHERE user_id = ?7 AND auth_hash = ?8)",
                args![reset.kdf_salt, auth_salt, hash, iterations, reset.wrapped_private_key, reset.wrapped_vault_key, &id, recovery_hash],
            )?;
            if updated == 1 {
                c.execute("DELETE FROM sessions WHERE user_id = ?1", args![&id])?;
            }
            Ok(updated == 1)
        })?;
        if !changed {
            return Ok(RecoveryResult::InvalidCredentials);
        }
        self.sessions.lock().unwrap().retain(|_, s| s.user.id != user.id);
        tracing::info!(user = %user.id, "password reset with the recovery phrase, every session ended");
        Ok(RecoveryResult::Success(user))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::db::tests::tempdir;

    fn options(pairs: &[(&str, &str)]) -> AccountOptions {
        Config::from_pairs(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string()))).accounts()
    }

    #[test]
    fn without_a_pepper_one_is_made_in_the_storage_directory_and_kept() {
        let root = tempdir();
        let first = PasswordHasher::new(&options(&[]), Some(&root)).unwrap();
        let path = root.join(".accounts/pepper");
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&path).unwrap().permissions()) & 0o777, 0o600);
        let again = PasswordHasher::new(&options(&[]), Some(&root)).unwrap();
        assert_eq!(first.hash(b"key", b"salt", 1), again.hash(b"key", b"salt", 1));

        let stored = std::fs::read_to_string(&path).unwrap();
        let configured = PasswordHasher::new(&options(&[("BUNKERLI_PEPPER", stored.as_str())]), None).unwrap();
        assert_eq!(first.hash(b"key", b"salt", 1), configured.hash(b"key", b"salt", 1));
    }

    #[test]
    fn postgres_needs_a_configured_pepper() {
        assert!(PasswordHasher::new(&options(&[]), None).is_err());
    }

    #[test]
    fn the_invite_code_is_off_unless_configured() {
        let open = InviteGate::new(&options(&[])).unwrap();
        assert!(open.accepts(None) && open.accepts(Some("anything")));
        let gated = InviteGate::new(&options(&[("BUNKERLI_INVITE_CODE", "abcd-efgh-jklm")])).unwrap();
        assert!(gated.accepts(Some("ABCDEFGHJKLM")));
        assert!(!gated.accepts(None) && !gated.accepts(Some("ABCD-EFGH-JKLX")));
        assert!(InviteGate::new(&options(&[("BUNKERLI_INVITE_CODE", "short")])).is_err());
    }
}
