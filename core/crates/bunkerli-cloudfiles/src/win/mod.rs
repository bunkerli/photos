mod context;
mod disk;
mod ids;
mod index;
mod local;
mod logger;
mod remote;
mod root;
mod storage;
mod thumbs;
mod watch;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::w;

use root::SyncRoot;

pub fn run() {
    logger::init(&storage::data_dir().join("logs").join("files.log"));
    if std::env::args().any(|a| a == "--uninstall") {
        uninstall();
        return;
    }
    let _instance = unsafe { CreateMutexW(None, true, w!("Local\\com.bunkerli.files")) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        log::info!("already running");
        return;
    }
    if let Err(e) = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) }.ok() {
        log::warn!("COM: {e}");
    }
    storage::start_at_sign_in();
    thumbs::register_handler();
    let provider = Arc::new(Provider { roots: Mutex::new(HashMap::new()) });
    thumbs::serve(provider.clone());
    provider.refresh();
    let data = storage::data_dir();
    let _ = std::fs::create_dir_all(&data);
    let mut watcher = match watch::Watcher::new(&data, false) {
        Some(w) => w,
        None => {
            log::error!("cannot watch {}", data.display());
            loop {
                std::thread::park();
            }
        }
    };
    while let Some(names) = watcher.next() {
        if names.iter().any(|n| n.eq_ignore_ascii_case("session.json")) {
            provider.refresh();
        }
    }
}

/// The sync roots served now: one per account remembered in `session.json`.
pub struct Provider {
    roots: Mutex<HashMap<String, Arc<SyncRoot>>>,
}

impl Provider {
    /// Serves every remembered account and stops serving (and removes) the ones forgotten.
    fn refresh(&self) {
        let accounts = storage::accounts();
        let mut roots = self.roots.lock().unwrap();
        let gone: Vec<String> = roots.keys().filter(|id| !accounts.iter().any(|a| &a.vault_id == *id)).cloned().collect();
        for id in gone {
            if let Some(root) = roots.remove(&id) {
                log::info!("signed out of {id}: removing its location");
                root.remove();
            }
        }
        for account in accounts {
            if roots.contains_key(&account.vault_id) {
                continue;
            }
            match SyncRoot::start(&account) {
                Ok(root) => {
                    roots.insert(account.vault_id.clone(), root);
                }
                Err(e) => log::error!("could not serve {}: {e}", account.vault_id),
            }
        }
        for id in root::orphaned(&roots.keys().cloned().collect::<Vec<_>>()) {
            log::info!("removing the location of a forgotten account {id}");
            root::unregister(&id);
        }
    }

    /// The sync root `path` is in.
    pub fn root_for(&self, path: &std::path::Path) -> Option<Arc<SyncRoot>> {
        self.roots.lock().unwrap().values().find(|r| r.relative(path).is_some()).cloned()
    }
}

/// Run by the uninstaller once the provider has stopped: Explorer stops showing this user's
/// locations, their folders go, and so does the handler's registration.
fn uninstall() {
    if let Err(e) = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) }.ok() {
        log::warn!("COM: {e}");
    }
    for id in root::orphaned(&[]) {
        root::unregister(&id);
    }
    root::remove_folders();
    thumbs::unregister_handler();
}
