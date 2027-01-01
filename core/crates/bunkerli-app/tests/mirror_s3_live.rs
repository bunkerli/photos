//! A mirror to a real S3-compatible store (Versity Gateway in CI): a run writes the vault with signed
//! requests, a second run after a change catches up, and a read-only window reads a large file back
//! through ranged requests. The in-process store in bunkerli-core's tests does not check signatures
//! or behave like a real server; this does. Opt-in, and skipped unless a store is given:
//! `BUNKERLI_TEST_S3=http://127.0.0.1:9000 [BUNKERLI_TEST_S3_KEY=… BUNKERLI_TEST_S3_SECRET=…
//! BUNKERLI_TEST_S3_BUCKET=…] cargo test -p bunkerli-app --test mirror_s3_live -- --ignored`.
//! The bucket must exist; each run writes under a prefix of its own.

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::sync::Arc;
use std::time::Duration;

use bunkerli_app::jobs::CancelToken;
use bunkerli_app::mirror::{MirrorBrowse, MirrorDestination, MirrorHub, MirrorScope, MirrorState};
use bunkerli_app::session::VaultSession;
use bunkerli_app::settings::{LocalDeviceSettings, SettingsFile};
use bunkerli_app::vault::VaultApp;
use bunkerli_core::mirror::S3Config;
use bunkerli_core::mirror::read::MirrorBudget;
use bunkerli_core::mirror::s3::S3Target;
use bunkerli_core::mirror::target::MirrorTarget;

fn destination() -> Option<MirrorDestination> {
    let endpoint = std::env::var("BUNKERLI_TEST_S3").ok()?;
    let var = |name: &str, default: &str| std::env::var(name).unwrap_or_else(|_| default.into());
    let mut prefix = [0u8; 6];
    bunkerli_crypto::rng::fill(&mut prefix);
    Some(MirrorDestination {
        s3: S3Config {
            endpoint,
            region: "us-east-1".into(),
            bucket: var("BUNKERLI_TEST_S3_BUCKET", "bunkerli"),
            prefix: format!("test-{}", prefix.iter().map(|b| format!("{b:02x}")).collect::<String>()),
            access_key: var("BUNKERLI_TEST_S3_KEY", "minioadmin"),
            secret_key: var("BUNKERLI_TEST_S3_SECRET", "minioadmin"),
        },
        pack_kb: 256,
    })
}

#[test]
#[ignore]
fn a_mirror_to_a_real_s3_store_copies_catches_up_and_reads_back() {
    let Some(destination) = destination() else {
        eprintln!("skipped: set BUNKERLI_TEST_S3 to an S3-compatible store");
        return;
    };
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let app = VaultApp::open(VaultSession::register(&backend.url, "mirror-s3", "a good password", None, dir.path()).unwrap()).unwrap();
    let hub = MirrorHub::open(&app, SettingsFile::in_memory(LocalDeviceSettings::default()), MirrorScope::files());
    let file = |name: &str, bytes: &[u8]| {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        (name.to_string(), path.to_string_lossy().into_owned())
    };
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let big: Vec<u8> = (0..3_000_000)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as u8
        })
        .collect();
    let settled = |app: &Arc<VaultApp>| {
        app.sync.kick();
        let app = app.clone();
        async move { tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap() }
    };
    runtime.block_on(async {
        app.create_folder(&[], "Files").unwrap();
        settled(&app).await;
        assert!(app.add_files(&["Files".into()], &[file("a.txt", b"hello s3"), file("big.bin", &big)]).await.unwrap().is_empty());
        settled(&app).await;

        assert_eq!(hub.test(&destination).await.unwrap(), 0, "a new prefix holds no versions");
        let service = hub.add(destination.clone()).await.unwrap();
        assert!(service.run_once(true).await, "a run against the store completes: {:?}", service.view());
        assert_eq!(service.view().state, MirrorState::Idle);
        let first = service.view().last.expect("the run is recorded");
        assert!(first.blobs > 0 && first.bytes as usize > big.len() / 2, "{first:?}");

        assert!(app.add_files(&["Files".into()], &[file("b.txt", b"later")]).await.unwrap().is_empty());
        settled(&app).await;
        service.refresh_behind().await;
        assert!(!service.view().behind.unwrap().current, "the change is not mirrored yet");
        assert!(service.run_once(true).await);
        service.refresh_behind().await;
        assert!(service.view().behind.unwrap().current, "the second run catches up");
    });

    let target: Arc<dyn MirrorTarget> = Arc::new(S3Target::new(destination.s3.clone()).unwrap());
    let (browse, view) = MirrorBrowse::open(&app.session, destination, "Files", target, MirrorBudget::new()).unwrap();
    browse.show_newest_blocking(&view).unwrap().expect("the mirror has a head");
    let read = |name: &str| {
        let entry = runtime.block_on(view.lookup_local(&["Files".into(), name.into()])).unwrap().expect("the file is listed");
        let out = dir.path().join(format!("out-{name}"));
        view.session.engine().read_file_to(entry["hash"].as_str().unwrap(), &out, &bunkerli_core::vault::Op::default()).unwrap();
        std::fs::read(out).unwrap()
    };
    assert_eq!(read("a.txt"), b"hello s3");
    assert_eq!(read("b.txt"), b"later");
    assert_eq!(read("big.bin"), big, "a large file reads back whole from the store");
}
