//! Share links through the real backend: a link with a passcode that opens the shared photos, a
//! visitor adding a file that the owner takes into the vault, an update, and stopping sharing.
//! Opt-in: `cargo test -p bunkerli-app --test shares_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::sync::Arc;

use bunkerli_app::jobs::CancelToken;
use bunkerli_app::session::VaultSession;
use bunkerli_app::shares::{NewShare, ShareItem, ShareService};
use bunkerli_app::vault::VaultApp;
use bunkerli_client::{ShareBundle, ShareMode};
use bunkerli_crypto::{crypto, seals};

#[test]
#[ignore]
fn a_link_opens_the_photos_and_takes_files_from_visitors() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let app = VaultApp::open(VaultSession::register(&backend.url, "share-live", "a good password", None, dir.path()).unwrap()).unwrap();
    let source = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../test-assets/kitchen-sink.jpg")).unwrap();
    let photo = |n: usize| {
        let path = dir.path().join(format!("p{n}.jpg"));
        let mut bytes = source.clone();
        bytes.extend(std::iter::repeat_n(9u8, n));
        std::fs::write(&path, bytes).unwrap();
        (format!("IMG_{n}.jpg"), path.to_string_lossy().into_owned())
    };
    runtime.block_on(async {
        let settled = |app: &Arc<VaultApp>| {
            app.sync.kick();
            let app = app.clone();
            async move { tokio::time::timeout(std::time::Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap() }
        };
        app.create_folder(&[], "Photos").unwrap();
        settled(&app).await;
        assert!(app.add_files(&["Photos".into()], &[photo(1), photo(2)]).await.unwrap().is_empty());
        settled(&app).await;

        let service = ShareService::photos(app.clone());
        let cancel = CancelToken::new();
        let item = |n: usize| ShareItem { path: vec!["Photos".into(), format!("IMG_{n}.jpg")], is_folder: false, id: None };
        let mut info = service
            .create(NewShare { title: "Holiday".into(), items: vec![item(1), item(2)], mode: ShareMode::Frozen, allow_contributions: false, expires_at: None, passcode: Some("1234".into()) }, &cancel)
            .await
            .unwrap();
        assert_eq!((info.version, info.member_count), (1, 2));

        let listed = service.list().await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!((listed[0].title.as_str(), listed[0].passcode.as_deref(), listed[0].member_count), ("Holiday", Some("1234"), 2));
        let link = service.link_of(&listed[0]).await.unwrap();
        assert!(link.contains(&format!("/s/{}#p.", info.id)), "a passcode wraps the key: {link}");

        let client = &app.session.client;
        let opened = client.open_share(&info.id).await.unwrap().expect("the link opens without an account");
        let bundle = ShareBundle::open(&opened.sealed_bundle, &info.key).unwrap();
        assert_eq!(bundle.members.len(), 2);
        let member = &bundle.members[0];
        let sealed = client.read_share_blob(&info.id, &member.chunks[0]).await.unwrap();
        assert!(!crypto::open_with_chunk_key(&sealed, bundle.blob_keys[&member.chunks[0]].as_slice().try_into().unwrap()).unwrap().is_empty(), "the link's key opens the photo");

        let mut open = service
            .create(NewShare { title: "Drop box".into(), items: vec![item(1)], mode: ShareMode::Live, allow_contributions: true, expires_at: None, passcode: None }, &cancel)
            .await
            .unwrap();
        let folder = open.contribution_folder.clone().expect("a folder takes the files");
        assert_eq!(folder, vec!["Photos".to_string(), "Drop box (shared)".to_string()]);
        let sealed = seals::seal_contribution(&open.key, "hello.txt", b"hello");
        let note = seals::seal_contribution_note(&open.key, "hello.txt", 5);
        client.contribute(&open.id, &crypto::hash_hex(&sealed), sealed, &note, open.contribute_token.as_ref().unwrap()).await.unwrap();
        assert_eq!(service.find(&open.id).await.unwrap().inbox_count, 1);

        assert_eq!(service.adopt_contributions(&open, &cancel).await.unwrap(), 1);
        settled(&app).await;
        let taken = app.best_effort_listing(&folder).await.unwrap();
        assert!(taken.iter().any(|t| t.name == "hello.txt"), "the visitor's file is in the vault");
        assert_eq!(service.find(&open.id).await.unwrap().inbox_count, 0, "taken files leave the inbox");

        service.publish(&mut open, &cancel).await.unwrap();
        assert_eq!(open.version, 2);
        assert!(client.open_share(&open.id).await.unwrap().is_some());

        service.revoke(&info.id).await.unwrap();
        service.revoke(&open.id).await.unwrap();
        assert!(service.list().await.unwrap().is_empty());
        assert!(client.open_share(&info.id).await.unwrap().is_none(), "a revoked link stops at once");
        info.version = 0;
    });
}
