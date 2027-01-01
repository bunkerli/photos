//! Mirror settings through the real backend: one device adds a mirror, another sees it, a run
//! against an unreachable store fails the way a dropped connection does, and removing it on one
//! device removes it on the other. Opt-in: `cargo test -p bunkerli-app --test mirror_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::sync::Arc;

use bunkerli_app::mirror::{browse_dir, MirrorBrowse, MirrorDestination, MirrorHub, MirrorScope, MirrorState};
use bunkerli_app::session::VaultSession;
use bunkerli_app::settings::{LocalDeviceSettings, SettingsFile};
use bunkerli_app::vault::VaultApp;
use bunkerli_core::mirror::S3Config;

fn destination() -> MirrorDestination {
    MirrorDestination { s3: S3Config { endpoint: "http://127.0.0.1:1".into(), region: "eu".into(), bucket: "vault".into(), prefix: "bunkerli".into(), access_key: "key".into(), secret_key: "secret".into() }, pack_kb: 64 }
}

fn open(app: &Arc<VaultApp>) -> (Arc<MirrorHub>, Arc<SettingsFile<LocalDeviceSettings>>) {
    let settings = SettingsFile::in_memory(LocalDeviceSettings::default());
    (MirrorHub::open(app, settings.clone(), MirrorScope::photos()), settings)
}

#[test]
#[ignore]
fn mirror_settings_reach_every_device() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let (a_dir, b_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let a = VaultApp::open(VaultSession::register(&backend.url, "mirror-live", "a good password", None, a_dir.path()).unwrap()).unwrap();
    let b = VaultApp::open(VaultSession::sign_in(&backend.url, "mirror-live", "a good password", b_dir.path()).unwrap()).unwrap();
    let ((hub_a, settings_a), (hub_b, settings_b)) = (open(&a), open(&b));
    runtime.block_on(async {
        hub_a.start().await;
        hub_b.start().await;
        assert!(hub_a.mirrors().is_empty());

        let service = hub_a.add(destination()).await.unwrap();
        assert!(settings_a.value().mirror_from_device, "adding a mirror turns mirroring on for this device");
        assert_eq!(service.destination().unwrap().label(), "vault/bunkerli on 127.0.0.1");
        assert!(hub_a.holds(&destination(), None));
        assert!(!hub_a.holds(&destination(), Some(&service.slot)));

        hub_b.refresh().await;
        let seen = hub_b.by_slot(&service.slot).expect("the other device has the mirror");
        assert_eq!(seen.destination(), service.destination());
        assert!(!settings_b.value().mirror_from_device, "another device's mirror does not turn this one on");
        assert!(!seen.takes_part());

        let complete = service.run_once(true).await;
        assert!(!complete);
        let view = service.view();
        assert!(matches!(view.state, MirrorState::Waiting | MirrorState::Error), "a store that cannot be reached is not an up to date mirror: {:?}", view.state);
        assert!(service.retry_at().is_some(), "a failed run waits out a backoff");
        assert!(!service.is_running());

        service.pause();
        assert!(!service.takes_part());
        assert_eq!(service.view().state, MirrorState::Paused);

        hub_a.remove(&service).await.unwrap();
        assert!(hub_a.mirrors().is_empty());
        hub_b.refresh().await;
        assert!(hub_b.mirrors().is_empty(), "removing it removes it everywhere");
    });
}

#[test]
#[ignore]
fn a_run_copies_the_vault_and_says_how_far_behind_it_is() {
    use bunkerli_core::mirror::target::MemoryTarget;
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let app = VaultApp::open(VaultSession::register(&backend.url, "mirror-run", "a good password", None, dir.path()).unwrap()).unwrap();
    let store = MemoryTarget::new();
    let settings = SettingsFile::in_memory(LocalDeviceSettings::default());
    let shared = store.clone();
    let hub = MirrorHub::open_with(&app, settings, MirrorScope::photos(), Arc::new(move |_| Ok(shared.clone() as Arc<dyn bunkerli_core::mirror::target::MirrorTarget>)));
    let source = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../test-assets/kitchen-sink.jpg")).unwrap();
    let photo = |n: usize| {
        let path = dir.path().join(format!("p{n}.jpg"));
        let mut bytes = source.clone();
        bytes.extend(std::iter::repeat_n(7u8, n));
        std::fs::write(&path, bytes).unwrap();
        (format!("IMG_{n}.jpg"), path.to_string_lossy().into_owned())
    };
    runtime.block_on(async {
        let settled = |app: &Arc<VaultApp>| {
            app.sync.kick();
            let app = app.clone();
            async move { tokio::time::timeout(std::time::Duration::from_secs(60), app.wait_for_sync_idle(&bunkerli_app::jobs::CancelToken::new())).await.unwrap() }
        };
        app.create_folder(&[], "Photos").unwrap();
        settled(&app).await;
        assert!(app.add_files(&["Photos".into()], &[photo(1), photo(2)]).await.unwrap().is_empty());
        settled(&app).await;

        let tested = hub.test(&destination()).await.unwrap();
        assert_eq!(tested, 0, "a new mirror holds no versions");
        let service = hub.add(destination()).await.unwrap();
        assert!(service.run_once(true).await, "a run against a reachable store completes");
        let view = service.view();
        assert_eq!(view.state, MirrorState::Idle);
        let last = view.last.expect("the run is recorded");
        assert!(last.head >= 1 && last.blobs > 0 && last.bytes > 0);
        assert!(!store.keys_with("ctl/s/Photos/head/").is_empty(), "the scope's head is written");

        service.refresh_behind().await;
        assert!(service.view().behind.unwrap().current, "nothing is missing after a run");

        assert!(app.add_files(&["Photos".into()], &[photo(3)]).await.unwrap().is_empty());
        settled(&app).await;
        service.refresh_behind().await;
        let behind = service.view().behind.unwrap();
        assert!(!behind.current);
        assert_eq!(behind.items, Some(1), "one new photo");
        assert!(behind.files >= 2, "the photo and its thumbnail");
        assert!(behind.bytes > 0 && behind.versions.is_some_and(|v| v >= 1));
        assert!(service.view().mirrored_commit_at.is_some());

        assert!(service.run_once(true).await);
        service.refresh_behind().await;
        assert!(service.view().behind.unwrap().current);

        app.jobs.unregister("mirror");
        let again = MirrorHub::open_with(&app, SettingsFile::in_memory(LocalDeviceSettings::default()), MirrorScope::photos(), Arc::new(|_| unreachable!()));
        again.start().await;
        assert_eq!(again.mirrors().len(), 1, "a restart finds the mirrors this device knows");
        assert_eq!(again.mirrors()[0].destination(), service.destination());
    });
}

#[test]
#[ignore]
fn a_window_onto_the_mirror_reads_only_the_mirror() {
    use bunkerli_core::mirror::read::MirrorBudget;
    use bunkerli_core::mirror::target::MemoryTarget;
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let app = VaultApp::open(VaultSession::register(&backend.url, "mirror-browse", "a good password", None, dir.path()).unwrap()).unwrap();
    let store = MemoryTarget::new();
    let shared = store.clone();
    let hub = MirrorHub::open_with(&app, SettingsFile::in_memory(LocalDeviceSettings::default()), MirrorScope::files(), Arc::new(move |_| Ok(shared.clone() as Arc<dyn bunkerli_core::mirror::target::MirrorTarget>)));
    let file = |name: &str, bytes: &[u8]| {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        (name.to_string(), path.to_string_lossy().into_owned())
    };
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let big: Vec<u8> = (0..3_000_000)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as u8
        })
        .collect();
    runtime.block_on(async {
        let settled = |app: &Arc<VaultApp>| {
            app.sync.kick();
            let app = app.clone();
            async move { tokio::time::timeout(std::time::Duration::from_secs(60), app.wait_for_sync_idle(&bunkerli_app::jobs::CancelToken::new())).await.unwrap() }
        };
        app.create_folder(&[], "Files").unwrap();
        app.create_folder(&[], "Photos").unwrap();
        settled(&app).await;
        assert!(app.add_files(&["Files".into()], &[file("a.txt", b"hello mirror"), file("big.bin", &big)]).await.unwrap().is_empty());
        settled(&app).await;
        let service = hub.add(destination()).await.unwrap();
        assert!(service.run_once(true).await);
    });
    let written = store.keys().len();

    let budget = MirrorBudget::new();
    let (browse, view) = MirrorBrowse::open(&app.session, destination(), "Files", store.clone(), budget.clone()).unwrap();
    assert!(view.read_only);
    let head = browse.show_newest_blocking(&view).unwrap().expect("the mirror has a head");
    assert!(head.n >= 1);
    let root = view.local_root().unwrap().expect("the window has a head");
    let top: Vec<String> = view.session.engine().read_dir(&root).unwrap().into_iter().map(|e| e.name).collect();
    assert_eq!(top, vec!["Files".to_string()], "only the app's folder is shown");

    let read = |name: &str| {
        let entry = runtime.block_on(view.lookup_local(&["Files".into(), name.into()])).unwrap().expect("the file is listed");
        let out = dir.path().join(format!("out-{name}"));
        view.session.engine().read_file_to(entry["hash"].as_str().unwrap(), &out, &bunkerli_core::vault::Op::default()).unwrap();
        std::fs::read(out).unwrap()
    };
    assert_eq!(read("a.txt"), b"hello mirror");
    let before = browse.blobs.target().stats().requests();
    assert_eq!(read("big.bin"), big);
    let after = browse.blobs.target().stats().requests();
    assert!(after > before, "the file came from the mirror");
    assert_eq!(read("big.bin"), big);
    assert_eq!(browse.blobs.target().stats().requests(), after, "a second read is served from the window's cache");

    assert!(view.create_folder(&["Files".into()], "new").is_err(), "nothing can be changed");
    assert!(view.session.client.token().is_none());
    assert!(runtime.block_on(view.session.client.get_head(&view.session.vault_id)).is_err(), "the window has no server");
    assert_eq!(store.keys().len(), written, "nothing was written to the mirror");
    assert!(browse_dir(&app.session, &destination(), "Files").starts_with(app.session.dir.join("mirror-view")));
    assert_ne!(view.session.dir, app.session.dir, "the window's store is its own");
}

#[test]
#[ignore]
fn the_recovery_phrase_opens_the_mirror_without_the_server() {
    use bunkerli_core::mirror::read::MirrorBudget;
    use bunkerli_core::mirror::target::{MemoryTarget, MirrorTarget};
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let app = VaultApp::open(VaultSession::register(&backend.url, "mirror-phrase", "a good password", None, &dir.path().join("device")).unwrap()).unwrap();
    let store = MemoryTarget::new();
    let shared = store.clone();
    let hub = MirrorHub::open_with(&app, SettingsFile::in_memory(LocalDeviceSettings::default()), MirrorScope::files(), Arc::new(move |_| Ok(shared.clone() as Arc<dyn MirrorTarget>)));
    let source = dir.path().join("a.txt");
    std::fs::write(&source, b"hello mirror").unwrap();
    let service = runtime.block_on(async {
        app.create_folder(&[], "Files").unwrap();
        assert!(app.add_files(&["Files".into()], &[("a.txt".into(), source.to_string_lossy().into_owned())]).await.unwrap().is_empty());
        app.sync.kick();
        tokio::time::timeout(std::time::Duration::from_secs(60), app.wait_for_sync_idle(&bunkerli_app::jobs::CancelToken::new())).await.unwrap();
        let service = hub.add(destination()).await.unwrap();
        assert!(service.run_once(true).await);
        service
    });
    let open = |phrase: &str, name: &str| VaultSession::from_mirror(&*store, &destination().s3, phrase, &dir.path().join(name), dir.path()).map_err(|e| e.to_string());
    let other = bunkerli_crypto::recovery::RecoveryPhrase::generate().words().join(" ");
    let elsewhere = S3Config { prefix: "other".into(), ..destination().s3 };
    assert!(VaultSession::from_mirror(&*store, &elsewhere, &other, &dir.path().join("elsewhere"), dir.path()).err().unwrap().to_string().contains("no mirror"));
    assert!(open(&other, "none").err().unwrap().contains("no recovery phrase"));

    let phrase = app.session.create_recovery_phrase("a good password").unwrap().join(" ");
    app.jobs.store.finished("mirror", &service.slot, Some("done".into()), 0);
    hub.account_keys_changed(&app.jobs.store);
    assert_eq!(app.jobs.store.of("mirror", &service.slot).done_at, None, "the mirror is due again though nothing was committed");
    assert!(runtime.block_on(service.run_once(true)));
    drop(backend);

    assert!(open(&other, "wrong").err().unwrap().contains("Wrong recovery phrase"));
    let alone = open(&phrase, "restored").unwrap();
    assert_eq!(alone.username, "mirror-phrase");
    let (browse, view) = MirrorBrowse::open(&alone, destination(), "Files", store.clone(), MirrorBudget::new()).unwrap();
    browse.show_newest_blocking(&view).unwrap().expect("the mirror has a head");
    let entry = runtime.block_on(view.lookup_local(&["Files".into(), "a.txt".into()])).unwrap().expect("the file is listed");
    let out = dir.path().join("out.txt");
    view.session.engine().read_file_to(entry["hash"].as_str().unwrap(), &out, &bunkerli_core::vault::Op::default()).unwrap();
    assert_eq!(std::fs::read(out).unwrap(), b"hello mirror");
}
