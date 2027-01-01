//! Import from Nextcloud (Keep): sign in with Login Flow v2, browse, tick folders, run
//! (`nextcloud_import_screen.dart`). The run itself is an import like any other: its progress,
//! stop and dismiss go through `core()`'s import calls with the owner `nextcloud`.

use std::sync::Arc;

use bunkerli_keep::nextcloud::client::NextcloudError;
use bunkerli_keep::nextcloud::import::NextcloudImport;
use bunkerli_keep::nextcloud::store::FolderChoice;
use bunkerli_keep::nextcloud::NextcloudSource;
use bunkerli_app::imports::secrets::Secrets;
use bunkerli_core::blobs::runtime;

use bunkerli_api::{ForeignSecrets, SecretVault};
use crate::keep::{KeepApp, WorkTicket};
use bunkerli_api::ApiError;

/// One entry of a Nextcloud folder, folders first.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct NextcloudEntryInfo {
    pub path: Vec<String>,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    /// Shared with the user by someone else: shown greyed, never imported.
    pub shared_with_me: bool,
}

fn nc_failed(e: NextcloudError) -> ApiError {
    if e.cancelled { ApiError::Cancelled } else { ApiError::Failed { message: e.message } }
}

impl KeepApp {
    fn nextcloud(&self) -> Result<Arc<NextcloudImport>, ApiError> {
        self.core.imports.nextcloud().ok_or(ApiError::Failed { message: "Nextcloud imports are not set up".into() })
    }
}

#[uniffi::export]
impl KeepApp {
    /// Hands over the keychain item the importers keep their secrets in, which turns Nextcloud on,
    /// and carries on an import that was under way when the app last stopped.
    pub fn set_secret_vault(&self, vault: Arc<dyn SecretVault>) {
        let nextcloud = NextcloudImport::new(self.vault().clone(), Secrets(Arc::new(ForeignSecrets(vault))));
        self.core.imports.enable_nextcloud(nextcloud.clone());
        runtime().spawn_blocking(move || nextcloud.resume());
    }

    /// Whether a Nextcloud connection is remembered (reads no keychain).
    pub async fn nextcloud_connected(self: Arc<Self>) -> bool {
        bunkerli_api::blocking(move || {
            self.nextcloud().map(|n| n.has_connection()).unwrap_or(false)
        })
        .await
    }

    /// "login@server" of the remembered connection.
    pub async fn nextcloud_account(self: Arc<Self>) -> Option<String> {
        bunkerli_api::blocking(move || {
            let client = self.nextcloud().ok()?.client()?;
            let host = client.server.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_string();
            Some(format!("{}@{}", client.login_name, host))
        })
        .await
    }

    /// Step 1 of signing in: returns the address to open in the browser.
    pub async fn nextcloud_start_login(self: Arc<Self>, server: String) -> Result<String, ApiError> {
        bunkerli_api::blocking(move || {
            let nextcloud = self.nextcloud()?;
            let flow = runtime().block_on(async move { nextcloud.start_login(&server).await }).map_err(nc_failed)?;
            let url = flow.login_url.clone();
            *self.login_flow.lock().unwrap() = Some(flow);
            Ok(url)
        })
        .await
    }

    /// Step 2: waits (polling every 2 s, up to Nextcloud's 20 minutes) until access is granted in
    /// the browser, then remembers the connection. Returns the name signed in with.
    pub async fn nextcloud_finish_login(self: Arc<Self>, ticket: Arc<WorkTicket>) -> Result<String, ApiError> {
        bunkerli_api::blocking(move || {
            let nextcloud = self.nextcloud()?;
            let flow = self.login_flow.lock().unwrap().clone().ok_or(ApiError::Failed { message: "Start signing in first.".into() })?;
            let result = runtime().block_on(async move { nextcloud.finish_login(&flow, &ticket.cancel).await });
            self.login_flow.lock().unwrap().take();
            result.map_err(nc_failed)
        })
        .await
    }

    /// Revokes the app password in Nextcloud and forgets the connection.
    pub async fn nextcloud_disconnect(self: Arc<Self>) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            let nextcloud = self.nextcloud()?;
            runtime().block_on(async move { nextcloud.disconnect().await });
            Ok(())
        })
        .await
    }

    /// What is directly inside `folder` (from the account's root), folders first.
    pub async fn nextcloud_list(self: Arc<Self>, folder: Vec<String>) -> Result<Vec<NextcloudEntryInfo>, ApiError> {
        bunkerli_api::blocking(move || {
            let nextcloud = self.nextcloud()?;
            let entries = runtime().block_on(async move { nextcloud.list(&folder).await }).map_err(nc_failed)?;
            Ok(entries
                .iter()
                .map(|e| NextcloudEntryInfo { path: e.path.clone(), name: e.name().to_string(), is_dir: e.is_dir, size: e.size, shared_with_me: e.shared_with_me })
                .collect())
        })
        .await
    }

    /// Imports `source` (empty: the whole account) into `Files/Nextcloud[/<folder>]` as one
    /// version, leaving out the folders at `excluded`.
    pub async fn nextcloud_begin(self: Arc<Self>, source: Vec<String>, excluded: Vec<Vec<String>>) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            let nextcloud = self.nextcloud()?;
            let mut choice = FolderChoice::default();
            let mut excluded = excluded;
            excluded.sort_by_key(|p| p.len());
            for path in &excluded {
                if !(1..=path.len()).any(|n| choice.included_state(&path[..n]) == Some(false)) {
                    choice.toggle(path);
                }
            }
            nextcloud.begin(source, &choice).map_err(|message| ApiError::Failed { message })
        })
        .await
    }

    /// Where the import under way (or last run) puts its files, from the vault root.
    pub fn nextcloud_destination(&self) -> Vec<String> {
        self.nextcloud().map(|n| n.destination()).unwrap_or_default()
    }

    /// The folders shared with the user that the last scan left out.
    pub fn nextcloud_shared_skipped(&self) -> Vec<String> {
        self.nextcloud().map(|n| n.shared_skipped()).unwrap_or_default()
    }

    pub fn nextcloud_excluded_count(&self) -> u64 {
        self.nextcloud().map(|n| n.excluded_count() as u64).unwrap_or(0)
    }
}
