//! Importing a Nextcloud account's files into Files (`keep/lib/nextcloud/`).

#[cfg(not(target_arch = "wasm32"))]
pub mod client;
#[cfg(not(target_arch = "wasm32"))]
pub mod import;
mod md5;
#[cfg(not(target_arch = "wasm32"))]
pub mod store;

/// Nextcloud (Files) among the vault's import sources.
#[cfg(not(target_arch = "wasm32"))]
pub trait NextcloudSource {
    /// Adds Nextcloud once the app has handed over its keychain item.
    fn enable_nextcloud(&self, nextcloud: std::sync::Arc<import::NextcloudImport>);
    fn nextcloud(&self) -> Option<std::sync::Arc<import::NextcloudImport>>;
}

#[cfg(not(target_arch = "wasm32"))]
impl NextcloudSource for bunkerli_app::imports::hub::ImportsHub {
    fn enable_nextcloud(&self, nextcloud: std::sync::Arc<import::NextcloudImport>) {
        let entry = bunkerli_app::imports::hub::ImportSourceEntry { label: "Nextcloud".into(), startable: true, controller: nextcloud.controller.clone() };
        self.enable(nextcloud, entry);
    }

    fn nextcloud(&self) -> Option<std::sync::Arc<import::NextcloudImport>> {
        self.service()
    }
}
