//! Photos' sources on the vault's [ImportsHub]: dropped files from the start, Immich and the Mac's
//! own imports once the app has set them up.

use std::sync::Arc;

use bunkerli_app::imports::host::AppHost;
use bunkerli_app::imports::hub::{ImportSourceEntry, ImportsHub};
use bunkerli_app::vault::VaultApp;

use super::apple::ApplePhotosImport;
use super::dropped::DroppedFiles;
#[cfg(not(target_arch = "wasm32"))]
use super::immich::controller::ImmichImport;
use super::takeout::controller::TakeoutImport;

pub trait PhotoImports {
    /// Adds dropped files, which every open Photos vault has; the same one on every call.
    fn enable_dropped(&self, app: &Arc<VaultApp>) -> Arc<DroppedFiles>;
    fn dropped(&self) -> Option<Arc<DroppedFiles>>;
    /// Adds Immich once the app has handed over its keychain item.
    #[cfg(not(target_arch = "wasm32"))]
    fn enable_immich(&self, immich: Arc<ImmichImport>);
    #[cfg(not(target_arch = "wasm32"))]
    fn immich(&self) -> Option<Arc<ImmichImport>>;
    /// Adds the imports that read this Mac's own files and Photos library.
    fn enable_mac_imports(&self, takeout: Arc<TakeoutImport>, apple: Arc<ApplePhotosImport>);
    fn takeout(&self) -> Option<Arc<TakeoutImport>>;
    fn apple(&self) -> Option<Arc<ApplePhotosImport>>;
}

impl PhotoImports for ImportsHub {
    fn enable_dropped(&self, app: &Arc<VaultApp>) -> Arc<DroppedFiles> {
        if let Some(dropped) = self.dropped() {
            return dropped;
        }
        let dropped = Arc::new(DroppedFiles::new(Arc::new(AppHost(app.clone()))));
        let entry = ImportSourceEntry { label: "Dropped files".into(), startable: false, controller: dropped.controller.clone() };
        self.enable(dropped.clone(), entry);
        self.dropped().unwrap_or(dropped)
    }

    fn dropped(&self) -> Option<Arc<DroppedFiles>> {
        self.service()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn enable_immich(&self, immich: Arc<ImmichImport>) {
        let entry = ImportSourceEntry { label: "Immich".into(), startable: true, controller: immich.controller.clone() };
        self.enable(immich, entry);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn immich(&self) -> Option<Arc<ImmichImport>> {
        self.service()
    }

    fn enable_mac_imports(&self, takeout: Arc<TakeoutImport>, apple: Arc<ApplePhotosImport>) {
        let entry = ImportSourceEntry { label: "Google Photos".into(), startable: true, controller: takeout.import.controller.clone() };
        self.enable(takeout, entry);
        let entry = ImportSourceEntry { label: "Apple Photos".into(), startable: true, controller: apple.import.controller.clone() };
        self.enable(apple, entry);
    }

    fn takeout(&self) -> Option<Arc<TakeoutImport>> {
        self.service()
    }

    fn apple(&self) -> Option<Arc<ApplePhotosImport>> {
        self.service()
    }
}
