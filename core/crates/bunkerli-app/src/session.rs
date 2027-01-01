//! A signed-in account with its vault open: the keys, the engine over the server's blobs, and the
//! client for the commit log.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bunkerli_client::{Client, CommitChain, FilePinStore, ReqwestHttp, upgraded_server_url};
use bunkerli_core::blobs::{HttpBlobs, LocalFirst, runtime};
use bunkerli_core::roots::nodes::{DEFAULT_BUDGET, NodeTable};
use bunkerli_core::store::Store as CoreStore;
use bunkerli_core::vault::{Engine, Vault};
use bunkerli_crypto::crypto::Key;
use bunkerli_crypto::kdf::{self, DeviceClass};
use bunkerli_crypto::recovery::RecoveryPhrase;
use bunkerli_crypto::seals;
use bunkerli_crypto::{Error, Result};

pub struct VaultSession {
    pub server_url: String,
    pub vault_id: String,
    pub username: String,
    pub vault_key: Key,
    pub vault: Arc<Vault>,
    pub core_store: Arc<CoreStore>,
    pub client: Client,
    /// The vault's own folder, `<root>/vaults/<vault id>`.
    pub dir: PathBuf,
    /// The folder the app keeps everything in; settings of the device are here.
    pub root: PathBuf,
}

fn api<T>(r: bunkerli_client::ApiResult<T>) -> Result<T> {
    r.map_err(Error::from)
}

fn block<T>(future: impl std::future::Future<Output = T>) -> T {
    runtime().block_on(future)
}

impl VaultSession {
    /// Creates an account (a fresh key pair and vault key, wrapped under the password's key)
    /// and signs in as it.
    pub fn register(server_url: &str, username: &str, password: &str, invite_code: Option<&str>, dir: &Path) -> Result<VaultSession> {
        let server_url = &block(upgraded_server_url(server_url));
        let mut salt = [0u8; 16];
        bunkerli_crypto::rng::fill(&mut salt);
        let master = kdf::derive_kek(password, &salt, DeviceClass::Mobile)?;
        let keys = seals::account_keys(&master);
        let pair = seals::account_key_pair();
        let vault_key = kdf::generate_key();
        let wrapped_private = kdf::wrap(&pair.private_key, &keys.kek);
        let wrapped_vault = kdf::wrap(&vault_key, &keys.kek);
        let client = Client::new(server_url, Arc::new(ReqwestHttp::new()?));
        let session = api(block(client.register(
            username,
            &hex::encode(salt),
            &hex::encode(keys.login_key),
            &hex::encode(pair.public_key),
            &hex::encode(wrapped_private),
            &hex::encode(wrapped_vault),
            invite_code,
        )))?;
        Self::open(server_url, client, session.user.id, session.user.username, &session.token, vault_key, dir)
    }

    /// Signs in and unwraps the vault key. A wrong username or password is an error with the
    /// server's `invalid_credentials` code.
    pub fn sign_in(server_url: &str, username: &str, password: &str, dir: &Path) -> Result<VaultSession> {
        let server_url = &block(upgraded_server_url(server_url));
        let client = Client::new(server_url, Arc::new(ReqwestHttp::new()?));
        let salt = hex::decode(api(block(client.kdf_salt(username)))?).map_err(|e| Error::Format(e.to_string()))?;
        let master = kdf::derive_kek(password, &salt, DeviceClass::Mobile)?;
        let keys = seals::account_keys(&master);
        let session = api(block(client.login(username, &hex::encode(keys.login_key))))?;
        let wrapped = hex::decode(&session.user.wrapped_vault_key_hex).map_err(|e| Error::Format(e.to_string()))?;
        let vault_key = kdf::unwrap(&wrapped, &keys.kek)?;
        Self::open(server_url, client, session.user.id, session.user.username, &session.token, vault_key, dir)
    }

    /// Changes the account's password (`AccountService.changePassword`): the current one is
    /// checked by signing in with it on a connection of its own, then the login key is replaced
    /// and both keys are wrapped again under the new password's key, so no content changes. The
    /// account's other sessions end; this one stays. A wrong current password is an error with the
    /// server's `invalid_credentials` code.
    pub fn change_password(&self, current: &str, new: &str) -> Result<()> {
        let check = Client::new(&self.server_url, Arc::new(ReqwestHttp::new()?));
        let salt = hex::decode(api(block(check.kdf_salt(&self.username)))?).map_err(|e| Error::Format(e.to_string()))?;
        let current_keys = seals::account_keys(&kdf::derive_kek(current, &salt, DeviceClass::Mobile)?);
        let signed_in = api(block(check.login(&self.username, &hex::encode(current_keys.login_key))))?;
        let _ = block(check.logout());
        let unhex = |text: &str| hex::decode(text).map_err(|e| Error::Format(e.to_string()));
        let private_key = kdf::unwrap(&unhex(&signed_in.user.wrapped_private_key_hex)?, &current_keys.kek)?;
        let vault_key = kdf::unwrap(&unhex(&signed_in.user.wrapped_vault_key_hex)?, &current_keys.kek)?;
        let mut new_salt = [0u8; 16];
        bunkerli_crypto::rng::fill(&mut new_salt);
        let new_keys = seals::account_keys(&kdf::derive_kek(new, &new_salt, DeviceClass::Mobile)?);
        api(block(self.client.change_password(
            &hex::encode(current_keys.login_key),
            &hex::encode(new_keys.login_key),
            &hex::encode(new_salt),
            &hex::encode(kdf::wrap(&private_key, &new_keys.kek)),
            &hex::encode(kdf::wrap(&vault_key, &new_keys.kek)),
        )))
    }

    /// Whether `password` is the account's: it opens the keys the server keeps for it. A wrong
    /// password is a 403 error.
    pub fn check_password(&self, password: &str) -> Result<()> {
        self.unlock_with(password).map(|_| ())
    }

    fn unlock_with(&self, password: &str) -> Result<(seals::AccountKeys, Key)> {
        let account: bunkerli_client::AccountKeysResponse = serde_json::from_str(&api(block(self.client.account_keys_json()))?)?;
        let unhex = |text: &str| hex::decode(text).map_err(|e| Error::Format(e.to_string()));
        let keys = seals::account_keys(&kdf::derive_kek(password, &unhex(&account.kdf_salt_hex)?, DeviceClass::Mobile)?);
        let private_key = kdf::unwrap(&unhex(&account.wrapped_private_key_hex)?, &keys.kek)
            .map_err(|_| Error::Http { status: 403, message: "The password is wrong.".into() })?;
        Ok((keys, private_key))
    }

    /// Makes a new recovery phrase, replacing any before, and returns its words to be shown once.
    /// The password is needed (the server checks its login key, so a session token alone cannot
    /// plant a phrase); the account's keys are wrapped again under the phrase's recovery key.
    /// Changing the password later leaves the phrase working. A wrong password is a 403 error.
    pub fn create_recovery_phrase(&self, password: &str) -> Result<Vec<String>> {
        let (keys, private_key) = self.unlock_with(password)?;
        let phrase = RecoveryPhrase::generate();
        let recovery = phrase.keys();
        api(block(self.client.set_recovery(
            &hex::encode(keys.login_key),
            &hex::encode(recovery.login_key),
            &hex::encode(kdf::wrap(&private_key, &recovery.key)),
            &hex::encode(kdf::wrap(&self.vault_key, &recovery.key)),
        )))?;
        Ok(phrase.words())
    }

    /// Gets back into an account with its recovery phrase: the phrase's login key fetches the keys
    /// wrapped under its recovery key, they are wrapped again under `new_password` and the server's
    /// login key is replaced, then the vault opens. The phrase stays valid; the account's other
    /// sessions end. A wrong username or phrase is the server's 401 `invalid_credentials`.
    pub fn recover(server_url: &str, username: &str, phrase: &str, new_password: &str, dir: &Path) -> Result<VaultSession> {
        let recovery = RecoveryPhrase::parse(phrase)?.keys();
        let server_url = &block(upgraded_server_url(server_url));
        let client = Client::new(server_url, Arc::new(ReqwestHttp::new()?));
        let login_key = hex::encode(recovery.login_key);
        let (wrapped_private, wrapped_vault) = api(block(client.recovery_keys(username, &login_key)))?;
        let unhex = |text: &str| hex::decode(text).map_err(|e| Error::Format(e.to_string()));
        let private_key = kdf::unwrap(&unhex(&wrapped_private)?, &recovery.key)?;
        let vault_key = kdf::unwrap(&unhex(&wrapped_vault)?, &recovery.key)?;
        let mut salt = [0u8; 16];
        bunkerli_crypto::rng::fill(&mut salt);
        let keys = seals::account_keys(&kdf::derive_kek(new_password, &salt, DeviceClass::Mobile)?);
        let session = api(block(client.reset_password(
            username,
            &login_key,
            &hex::encode(keys.login_key),
            &hex::encode(salt),
            &hex::encode(kdf::wrap(&private_key, &keys.kek)),
            &hex::encode(kdf::wrap(&vault_key, &keys.kek)),
        )))?;
        Self::open(server_url, client, session.user.id, session.user.username, &session.token, vault_key, dir)
    }

    /// Opens the vault of an account that signed in before, from what staying signed in keeps:
    /// the vault key and the session token, never the password. No request: `server_url` is the
    /// one signing in settled on.
    pub fn resume(server_url: &str, vault_id: &str, username: &str, vault_key: Key, token: &str, dir: &Path) -> Result<VaultSession> {
        if crate::signed_out::is_marked(dir, vault_id) {
            return Err(Error::Format("This account was signed out on this device. Sign in again.".into()));
        }
        let client = Client::new(server_url, Arc::new(ReqwestHttp::new()?));
        Self::open(server_url, client, vault_id.into(), username.into(), token, vault_key, dir)
    }

    /// The session token the server gave this device.
    pub fn token(&self) -> Option<String> {
        self.client.token()
    }

    fn open(server_url: &str, client: Client, vault_id: String, username: String, token: &str, vault_key: Key, dir: &Path) -> Result<VaultSession> {
        if !bunkerli_core::blobs::is_valid_vault_id(&vault_id) {
            return Err(Error::Format("the server gave an account id that is not valid".into()));
        }
        let root = dir;
        crate::signed_out::clear(root, &vault_id)?;
        let dir = &root.join("vaults").join(&vault_id);
        std::fs::create_dir_all(dir)?;
        let token = token.to_string();
        let client = client.with_chain(CommitChain::new(&vault_key, Box::new(FilePinStore::new(dir.join("pins.json")))));
        client.set_token(Some(token.clone()));
        let blobs: Arc<dyn bunkerli_core::blobs::Blobs> = Arc::new(HttpBlobs::with_token(server_url, &vault_id, Some(&token)));
        let blobs: Arc<dyn bunkerli_core::blobs::Blobs> = Arc::new(LocalFirst { dir: offline_blob_dir(root, &vault_id), inner: blobs });
        let blobs = Arc::new(LocalFirst { dir: dir.join("core-blobs"), inner: blobs });
        let vault = Vault::new(vault_key, blobs);
        let t = std::time::Instant::now(); // LAUNCHDBG
        let store = Arc::new(CoreStore::open(&dir.join("core.sqlite3"))?);
        let store_ms = t.elapsed().as_millis(); // LAUNCHDBG
        vault.attach_nodes(Arc::new(NodeTable::new(store.clone(), DEFAULT_BUDGET)?));
        log::debug!("LAUNCHDBG session: core store {store_ms}ms, node table at {}ms", t.elapsed().as_millis()); // LAUNCHDBG
        Ok(VaultSession {
            server_url: server_url.into(),
            vault_id,
            username,
            vault_key,
            vault,
            core_store: store,
            client,
            dir: dir.to_path_buf(),
            root: root.to_path_buf(),
        })
    }

    /// The same account and vault read from `blobs` (a mirror) instead of the server, kept in
    /// `dir`. Its client refuses every request, so nothing made over it reaches the server.
    pub fn over_mirror(&self, blobs: Arc<dyn bunkerli_core::blobs::Blobs>, dir: &Path) -> Result<VaultSession> {
        Self::without_server(&self.server_url, &self.vault_id, &self.username, self.vault_key, blobs, dir, &self.root)
    }

    /// The account of a mirror opened with its recovery phrase and nothing from the server: the
    /// phrase unwraps the vault key from the account documents kept beside the mirror. For
    /// [MirrorBrowse::open](crate::mirror::MirrorBrowse::open), which reads the files; `dir` is a
    /// folder of its own (see [opened](crate::mirror::opened)) and `root` the app's.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_mirror(
        target: &dyn bunkerli_core::mirror::target::MirrorTarget,
        store: &bunkerli_core::mirror::S3Config,
        phrase: &str,
        dir: &Path,
        root: &Path,
    ) -> Result<VaultSession> {
        let recovery = RecoveryPhrase::parse(phrase)?.keys();
        let prefix = store.prefix.trim_matches('/');
        let prefix = if prefix.is_empty() { String::new() } else { format!("{prefix}/") };
        let mut vaults = target.folders(&prefix, bunkerli_core::mirror::run::LIST_TIMEOUT)?;
        vaults.retain(|id| bunkerli_core::blobs::is_valid_vault_id(id));
        let (mut accounts, mut phrases) = (false, false);
        for vault_id in vaults {
            let layout = bunkerli_core::mirror::layout_for(store, &vault_id, None)?;
            for doc in bunkerli_core::mirror::run::read_account_docs(target, &layout)? {
                let Ok(account) = serde_json::from_slice::<bunkerli_client::AccountKeysResponse>(&doc) else { continue };
                if account.id != vault_id {
                    continue;
                }
                accounts = true;
                let Some(keys) = account.recovery else { continue };
                phrases = true;
                let Ok(wrapped) = hex::decode(&keys.wrapped_vault_key_hex) else { continue };
                if let Ok(vault_key) = kdf::unwrap(&wrapped, &recovery.key) {
                    return Self::without_server("", &vault_id, &account.username, vault_key, bunkerli_core::blobs::MemoryBlobs::new(), dir, root);
                }
            }
        }
        Err(Error::Format(match (accounts, phrases) {
            (_, true) => "Wrong recovery phrase.",
            (true, false) => "This mirror has no recovery phrase.",
            (false, false) => "There is no mirror in this folder of the bucket.",
        }.into()))
    }

    fn without_server(server_url: &str, vault_id: &str, username: &str, vault_key: Key, blobs: Arc<dyn bunkerli_core::blobs::Blobs>, dir: &Path, root: &Path) -> Result<VaultSession> {
        std::fs::create_dir_all(dir)?;
        let client = Client::new(server_url, Arc::new(bunkerli_client::NoServer));
        let vault = Vault::new(vault_key, blobs);
        let store = Arc::new(CoreStore::open(&dir.join("core.sqlite3"))?);
        vault.attach_nodes(Arc::new(NodeTable::new(store.clone(), DEFAULT_BUDGET)?));
        Ok(VaultSession {
            server_url: server_url.into(),
            vault_id: vault_id.into(),
            username: username.into(),
            vault_key,
            vault,
            core_store: store,
            client,
            dir: dir.to_path_buf(),
            root: root.to_path_buf(),
        })
    }

    pub fn engine(&self) -> Engine {
        Engine::new(self.vault.clone())
    }

    /// The root of the vault's newest commit, checked against the commit chain.
    pub fn head_root(&self) -> Result<Option<String>> {
        Ok(api(block(self.client.get_head(&self.vault_id)))?.map(|h| h.root_hash))
    }

    /// Commits `root` on top of the current head.
    pub fn commit(&self, root: &str) -> Result<()> {
        let head = api(block(self.client.get_head(&self.vault_id)))?;
        let parents: Vec<String> = head.iter().map(|h| h.root_hash.clone()).collect();
        api(block(self.client.commit(&self.vault_id, &parents, root, Some(head))))?;
        Ok(())
    }
}

/// Where a vault's offline blobs live: `<data root>/offline/<vault id>`. Reads look there before
/// the server, so files Keep pinned open with no connection.
pub fn offline_blob_dir(data_root: &std::path::Path, vault_id: &str) -> std::path::PathBuf {
    data_root.join("offline").join(vault_id)
}
