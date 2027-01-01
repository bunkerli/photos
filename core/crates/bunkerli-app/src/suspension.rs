//! Letting go of the vault's files while the app is in the background. iOS ends a suspended app
//! that holds a file lock or an SQLite lock on a file in a shared container (0xdead10cc), and
//! both apps keep their vaults in one. Every vault open in this process stops its work and gives
//! up its file locks, and every store closes its connections, until [resume_all].

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

use crate::jobs::CancelToken;
use crate::vault::VaultApp;
use bunkerli_core::blobs::runtime;

static OPEN: Mutex<Vec<Weak<VaultApp>>> = Mutex::new(Vec::new());
static SUSPENDED: AtomicBool = AtomicBool::new(false);
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// A vault opened while the app is in the background (a processing window that ended, a restore
/// still opening) is suspended at once.
pub(crate) fn opened(app: &Arc<VaultApp>) {
    OPEN.lock().unwrap().push(Arc::downgrade(app));
    if SUSPENDED.load(Ordering::SeqCst) {
        let app = app.clone();
        runtime().spawn(async move {
            let _turn = TURN.lock().await;
            if SUSPENDED.load(Ordering::SeqCst) {
                app.suspend().await;
            }
        });
    }
}

fn live() -> Vec<Arc<VaultApp>> {
    let mut open = OPEN.lock().unwrap();
    open.retain(|weak| weak.strong_count() > 0);
    open.iter().filter_map(|weak| weak.upgrade()).collect()
}

/// Stops every open vault's work and lets go of its file locks, then closes every store's
/// connections. False when `cancel` fired first (the background time ran out): the stores are
/// closed all the same, but a vault still running a step keeps its lead.
pub async fn suspend_all(cancel: &CancelToken) -> bool {
    let _turn = TURN.lock().await;
    SUSPENDED.store(true, Ordering::SeqCst);
    let apps = live();
    let all = async {
        for app in &apps {
            app.suspend().await;
        }
    };
    let done = tokio::select! {
        _ = all => true,
        _ = cancel.cancelled() => false,
    };
    bunkerli_store::park_all();
    bunkerli_core::store::park_all();
    done
}

/// Back in the foreground: the stores keep connections again and every vault goes on.
pub async fn resume_all() {
    let _turn = TURN.lock().await;
    SUSPENDED.store(false, Ordering::SeqCst);
    bunkerli_store::unpark_all();
    bunkerli_core::store::unpark_all();
    for app in live() {
        app.unsuspend();
    }
}
