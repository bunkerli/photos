//! Why a mirror is not up to date, through the real backend: a store that refuses the keys or
//! has no such bucket, a hotspot or the battery holding a run back, another device holding the
//! lease, and settings changed on another device. A test binary of its own, as it turns this
//! process's network and power state. Opt-in:
//! `cargo test -p bunkerli-app --test mirror_waits_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;
#[path = "../../bunkerli-core/tests/s3/mod.rs"]
mod s3;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bunkerli_app::jobs::gate::{NetworkPolicy, PowerPolicy};
use bunkerli_app::mirror::{MirrorDestination, MirrorError, MirrorHub, MirrorScope, MirrorState};
use bunkerli_app::session::VaultSession;
use bunkerli_app::settings::{LocalDeviceSettings, SettingsFile};
use bunkerli_app::vault::VaultApp;
use bunkerli_core::mirror::S3Config;
use bunkerli_core::mirror::target::{MemoryTarget, MirrorTarget};

fn destination(endpoint: &str) -> MirrorDestination {
    MirrorDestination { s3: S3Config { endpoint: endpoint.into(), region: "eu".into(), bucket: "vault".into(), prefix: "bunkerli".into(), access_key: "key".into(), secret_key: "secret".into() }, pack_kb: 64 }
}

async fn settled(app: &Arc<VaultApp>) {
    app.sync.kick();
    tokio::time::timeout(std::time::Duration::from_secs(60), app.wait_for_sync_idle(&bunkerli_app::jobs::CancelToken::new())).await.unwrap();
}

fn on_device() -> Arc<SettingsFile<LocalDeviceSettings>> {
    SettingsFile::in_memory(LocalDeviceSettings { mirror_from_device: true, ..Default::default() })
}

#[test]
#[ignore]
fn a_mirror_says_why_it_is_not_up_to_date() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let (a_dir, b_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let a = VaultApp::open(VaultSession::register(&backend.url, "mirror-waits", "a good password", None, a_dir.path()).unwrap()).unwrap();
    let b = VaultApp::open(VaultSession::sign_in(&backend.url, "mirror-waits", "a good password", b_dir.path()).unwrap()).unwrap();
    let fake = s3::FakeS3::start();
    let settings = on_device();
    let hub = MirrorHub::open(&a, settings.clone(), MirrorScope::photos());
    let other = MirrorHub::open(&b, on_device(), MirrorScope::photos());
    runtime.block_on(async {
        a.create_folder(&[], "Photos").unwrap();
        settled(&a).await;
        hub.start().await;
        other.start().await;
        let service = hub.add(destination(&fake.url)).await.unwrap();
        assert!(!service.is_paused() && service.progress_bytes().is_none() && service.indexing().is_none());

        let long = format!("<Error><Code>{}</Code></Error>", "Slow".repeat(60));
        for (status, body, note) in [(403, "<Error><Code>SignatureDoesNotMatch</Code></Error>", "The store refused the keys".to_string()), (404, "<Error><Code>NoSuchBucket</Code></Error>", "The store has no such bucket".into()), (400, long.as_str(), String::new())] {
            fake.with(|s| s.fail = Some((status, body.into())));
            assert!(!service.run_once(true).await);
            let view = service.view();
            assert_eq!(view.state, MirrorState::Error, "{view:?}");
            let shown = view.note.unwrap();
            if note.is_empty() {
                assert!(shown.ends_with('…') && shown.chars().count() == 141, "a long answer is cut short: {shown}");
            } else {
                assert_eq!(shown, note);
            }
        }
        fake.with(|s| s.fail = None);

        NetworkPolicy::instance().set(true, false);
        assert!(!service.run_once(true).await);
        assert_eq!(service.view().note.as_deref(), Some("Paused on hotspot"));
        NetworkPolicy::instance().set(false, false);
        let power = PowerPolicy::instance();
        power.set_conserve_setting(true);
        power.set(true, false);
        assert!(!service.run_once(false).await);
        assert_eq!(service.view().note.as_deref(), Some("Waiting for power"));
        power.set(false, false);
        power.set_conserve_setting(false);

        other.refresh().await;
        let stale = other.by_slot(&service.slot).expect("the other device has the mirror");
        service.save_destination(destination(&format!("{}/", fake.url))).await.unwrap();
        let conflict = stale.save_destination(destination(&fake.url)).await.unwrap_err();
        assert!(matches!(conflict, MirrorError::Conflict) && conflict.to_string() == "The mirror settings changed on another device");
        other.refresh().await;
        let stale = other.by_slot(&service.slot).unwrap();
        service.save_destination(destination(&fake.url)).await.unwrap();
        assert!(matches!(stale.remove().await, Err(MirrorError::Conflict)));
        assert_eq!(MirrorError::Failed("the server said no".into()).to_string(), "the server said no");
    });
}

#[test]
#[ignore]
fn a_device_waits_while_another_holds_the_lease() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let (a_dir, b_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let a = VaultApp::open(VaultSession::register(&backend.url, "mirror-lease", "a good password", None, a_dir.path()).unwrap()).unwrap();
    let b = VaultApp::open(VaultSession::sign_in(&backend.url, "mirror-lease", "a good password", b_dir.path()).unwrap()).unwrap();
    let store = MemoryTarget::new();
    let target = |store: &Arc<MemoryTarget>| -> bunkerli_app::mirror::OpenTarget {
        let store = store.clone();
        Arc::new(move |_| Ok(store.clone() as Arc<dyn MirrorTarget>))
    };
    let hub = MirrorHub::open_with(&a, on_device(), MirrorScope::photos(), target(&store));
    let other = MirrorHub::open_with(&b, on_device(), MirrorScope::photos(), target(&store));
    runtime.block_on(async {
        a.create_folder(&[], "Photos").unwrap();
        settled(&a).await;
        let service = hub.add(destination("http://127.0.0.1:1")).await.unwrap();
        other.refresh().await;
        let waiting = other.by_slot(&service.slot).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let asked = Arc::new(AtomicBool::new(false));
        store.after_put(move |key| {
            // The account document is kept before the lease is taken.
            if key.contains("/account/") || asked.swap(true, Ordering::SeqCst) {
                return;
            }
            let runner = waiting.clone();
            let ran = std::thread::spawn(move || bunkerli_core::blobs::runtime().block_on(runner.run_once(true))).join().unwrap();
            tx.send((ran, waiting.view())).unwrap();
        });
        assert!(service.run_once(true).await);
        let (ran, view) = rx.recv().unwrap();
        assert!(!ran);
        assert_eq!((view.state, view.note.as_deref()), (MirrorState::Waiting, Some("Another device is mirroring")));
    });
}
