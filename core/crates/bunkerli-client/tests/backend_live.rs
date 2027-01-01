//! The client against a real backend. Opt-in (it builds and starts the .NET server):
//! `cargo test -p bunkerli-client --test backend_live -- --ignored`

mod backend;

use backend::Backend;
use bunkerli_client::*;
use bunkerli_crypto::seals;

const KEY: [u8; 32] = [3; 32];

fn root(n: u64) -> String {
    format!("{n:064x}")
}

#[tokio::test]
#[ignore]
async fn accounts_commits_indexes_leases_and_mirror_settings_work_against_the_real_server() {
    let backend = Backend::start().await;
    let (c, session) = backend.new_client(&KEY).await;
    let vault = session.user.id.clone();

    // the account
    let info = c.account().await.unwrap();
    assert_eq!(info.id, vault);
    assert!(info.usage.storage_used_bytes < info.usage.storage_limit_bytes);
    let salt = backend.client_anonymous().kdf_salt(&session.user.username).await.unwrap();
    assert_eq!(salt, session.user.kdf_salt_hex);
    let wrong = backend.client_anonymous().login(&session.user.username, &"00".repeat(32)).await.unwrap_err();
    assert_eq!(wrong.code(), Some("invalid_credentials"));
    assert!(!wrong.is_unauthorized());

    // the commit log and its chain
    assert!(c.get_head(&vault).await.unwrap().is_none());
    let first = c.commit(&vault, &[], &root(1), None).await.unwrap();
    let second = c.commit(&vault, &[root(1)], &root(2), None).await.unwrap();
    assert_eq!((first.seq, second.seq, second.prev.clone()), (1, 2, first.seal.clone()));
    let heads = c.get_heads(&vault).await.unwrap();
    assert_eq!(heads.heads.len(), 1);
    assert_eq!(heads.head.unwrap().unwrap().seal, second.seal);
    let page = c.history(&vault, 0, 10).await.unwrap();
    assert_eq!(page.commits.iter().map(|r| r.seq).collect::<Vec<_>>(), [2, 1], "newest first");
    let later = c.history(&vault, 1, 10).await.unwrap();
    assert_eq!(later.commits.iter().map(|r| r.seq).collect::<Vec<_>>(), [1], "the cursor is an offset from the newest");
    let commits = c.commits_after(&vault, 0, 10).await.unwrap();
    assert_eq!((commits.total, commits.commits.iter().map(|o| o.n).collect::<Vec<_>>()), (2, vec![1, 2]));
    let rolled = c.rollback(&vault, &root(1)).await.unwrap();
    assert_eq!((rolled.seq, rolled.root_hash.as_str()), (3, root(1).as_str()));
    let stale = c.commit(&vault, &[root(1)], &root(9), Some(Some(second.clone()))).await.unwrap_err();
    assert!(matches!(stale, ApiError::CommitConflict { current_head: Some(_) }), "{stale:?}");

    // a second device with the same key follows along; one with another key refuses
    let device = backend.client_anonymous();
    device.set_token(c.token());
    let device = device.with_chain(CommitChain::new(&KEY, Box::new(MemoryPinStore::default())));
    assert_eq!(device.get_head(&vault).await.unwrap().unwrap().seq, 3);
    let stranger = backend.client_anonymous().with_token(&c.token().unwrap()).with_chain(CommitChain::new(&[9; 32], Box::new(MemoryPinStore::default())));
    assert!(matches!(stranger.get_head(&vault).await, Err(ApiError::Tampered(_))));

    // index pointers (the server wants the root to be a blob it holds)
    let blob = b"an index root".to_vec();
    let blob_hash = bunkerli_crypto::crypto::hash_hex(&blob);
    let put_blob = reqwest::Client::new()
        .put(format!("{}/vault/{vault}/blob/{blob_hash}", backend.url))
        .bearer_auth(c.token().unwrap())
        .body(blob)
        .send()
        .await
        .unwrap();
    assert!(put_blob.status().is_success(), "{}", put_blob.status());
    let index_key = seals::index_pointer_key(&KEY);
    assert!(c.get_index_pointer(&vault, "photos").await.unwrap().is_none());
    let seal = seals::index_pointer_seal(&index_key, "photos", 2, &root(2), &blob_hash).unwrap();
    let put = c.put_index_pointer(&vault, "photos", 0, 2, &root(2), &blob_hash, &seal).await.unwrap();
    assert_eq!((put.version, put.covers_n), (1, 2));
    assert_eq!(c.get_index_pointer(&vault, "photos").await.unwrap().unwrap().root_hash, blob_hash);
    let again = c.put_index_pointer(&vault, "photos", 0, 2, &root(2), &blob_hash, &seal).await.unwrap_err();
    assert!(matches!(again, ApiError::IndexPointerConflict { current: Some(_) }), "{again:?}");

    // leases
    let lease_key = seals::lease_token_key(&KEY);
    let (lease, a, b) = (seals::lease(&lease_key, "mirror-1"), seals::holder(&lease_key, "dev-a"), seals::holder(&lease_key, "dev-b"));
    let rev = seals::revision(&lease_key, "mirror-1", "r1");
    let claim = c.claim_lease(&vault, &lease, &a, &rev).await.unwrap();
    assert_eq!(claim.outcome, LeaseOutcome::Granted);
    assert_eq!(c.claim_lease(&vault, &lease, &b, &rev).await.unwrap().outcome, LeaseOutcome::Held);
    let renewed = c.renew_lease(&vault, &lease, &a, claim.epoch, &rev).await.unwrap();
    assert_eq!(renewed.outcome, LeaseOutcome::Granted);
    c.release_lease(&vault, &lease, &a, renewed.epoch).await.unwrap();
    assert_eq!(c.claim_lease(&vault, &lease, &b, &rev).await.unwrap().outcome, LeaseOutcome::Granted);

    // mirror settings
    assert!(c.get_mirror_configs().await.unwrap().is_empty());
    let saved = c.put_mirror_config("slot-1", 0, "abcd").await.unwrap();
    assert_eq!((saved.version, saved.sealed()), (1, Some(vec![0xab, 0xcd])));
    let conflict = c.put_mirror_config("slot-1", 0, "ef").await.unwrap_err();
    assert!(matches!(conflict, ApiError::MirrorConfigConflict { current: Some(_) }), "{conflict:?}");
    c.delete_mirror_config("slot-1", 1).await.unwrap();
    assert!(c.get_mirror_configs().await.unwrap().is_empty());
    assert!(c.account_keys_json().await.unwrap().contains(&session.user.username));

    // the session
    c.logout().await.unwrap();
    assert!(c.account().await.unwrap_err().is_unauthorized());
}

#[tokio::test]
#[ignore]
async fn a_link_opens_exactly_the_shared_blobs_with_no_vault_key() {
    use bunkerli_crypto::crypto::{blob_chunk_key, content_encrypt, open_with_chunk_key};

    let backend = Backend::start().await;
    let vault_key: [u8; 32] = std::array::from_fn(|i| i as u8 + 1);
    let (owner, session) = backend.new_client(&vault_key).await;
    let vault = session.user.id;
    let put = |bytes: Vec<u8>, hash: String| {
        let url = format!("{}/vault/{vault}/blob/{hash}", backend.url);
        let token = owner.token().unwrap();
        async move { reqwest::Client::new().put(url).bearer_auth(token).body(bytes).send().await.unwrap().status().is_success() }
    };

    let photo = "the shared photo bytes".repeat(50).into_bytes();
    let secret = b"a file that stays private".to_vec();
    let (photo_blob, secret_blob) = (content_encrypt(&photo, &vault_key), content_encrypt(&secret, &vault_key));
    assert!(put(photo_blob.bytes.clone(), photo_blob.hash.clone()).await);
    assert!(put(secret_blob.bytes.clone(), secret_blob.hash.clone()).await);

    let headers = owner.blob_headers(&vault, &[photo_blob.hash.clone(), secret_blob.hash.clone(), "0".repeat(64)]).await.unwrap();
    assert!(headers[0].is_some() && headers[1].is_some() && headers[2].is_none());
    let chunk_key = blob_chunk_key(headers[0].as_ref().unwrap(), &vault_key).unwrap();

    let share_key = ShareBundle::generate_key();
    let id = ShareBundle::new_share_id();
    let bundle = ShareBundle {
        title: "Holiday".into(),
        mode: ShareMode::Frozen,
        version: 1,
        allow_contributions: false,
        members: vec![ShareMember { entry_id: "e1".into(), kind: "file".into(), name: "photo.jpg".into(), hash: photo_blob.hash.clone(), size: photo.len() as u64, path: String::new(), chunks: vec![], modified: None }],
        blob_keys: [(photo_blob.hash.clone(), chunk_key.to_vec())].into(),
    };
    let notes = seals::seal_owner_notes(&vault_key, &serde_json::json!({"title": "Holiday"})).unwrap();
    let sealed_bundle = bundle.seal(&share_key);
    let publish = |expected: u64, readable: &[String]| {
        let (id, sealed_bundle, notes, readable) = (id.clone(), sealed_bundle.clone(), notes.clone(), readable.to_vec());
        let owner = &owner;
        let vault = vault.clone();
        async move {
            owner
                .publish_share(&vault, &Publish { share_id: &id, expected_version: expected, sealed_bundle: &sealed_bundle, owner_sealed: &notes, readable: &readable, contribute_token: None, max_files: 0, max_bytes: 0, expires_at: None })
                .await
        }
    };
    assert_eq!(publish(0, std::slice::from_ref(&photo_blob.hash)).await.unwrap(), 1);

    let reader = backend.client_anonymous();
    let opened = reader.open_share(&id).await.unwrap().unwrap();
    assert!(!opened.contributions);
    let read = ShareBundle::open(&opened.sealed_bundle, &share_key).unwrap();
    let member = &read.members[0];
    let sealed = reader.read_share_blob(&id, &member.hash).await.unwrap();
    let key: [u8; 32] = read.blob_keys[&member.hash].clone().try_into().unwrap();
    assert_eq!(open_with_chunk_key(&sealed, &key).unwrap(), photo);

    assert!(reader.read_share_blob(&id, &secret_blob.hash).await.is_err(), "a blob that was not shared stays unreadable");
    assert!(ShareBundle::open(&opened.sealed_bundle, &ShareBundle::generate_key()).is_err());
    let listed = owner.list_shares(&vault).await.unwrap();
    assert_eq!(seals::open_owner_notes(&vault_key, &listed[0].owner_sealed).unwrap(), serde_json::json!({"title": "Holiday"}));
    assert!(matches!(publish(0, &[]).await, Err(ApiError::ShareVersionConflict { current_version: 1 })));
    owner.delete_share(&vault, &id).await.unwrap();
    assert!(reader.open_share(&id).await.unwrap().is_none());
}

#[tokio::test]
#[ignore]
async fn a_contributed_file_reaches_the_owner_sealed_under_the_link_key() {
    let backend = Backend::start().await;
    let (owner, session) = backend.new_client(&KEY).await;
    let vault = session.user.id;
    let share_key = ShareBundle::generate_key();
    let mut token = [0u8; 32];
    bunkerli_crypto::rng::fill(&mut token);
    let id = ShareBundle::new_share_id();
    owner
        .publish_share(
            &vault,
            &Publish { share_id: &id, expected_version: 0, sealed_bundle: &[0; 40], owner_sealed: &[0; 40], readable: &[], contribute_token: Some(&token), max_files: 5, max_bytes: 1 << 20, expires_at: None },
        )
        .await
        .unwrap();

    let file = b"guest photo".to_vec();
    let sealed = seals::seal_contribution(&share_key, "guest.jpg", &file);
    let note = seals::seal_contribution_note(&share_key, "guest.jpg", file.len() as u64);
    let hash = bunkerli_crypto::crypto::hash_hex(&sealed);
    let reader = backend.client_anonymous();
    assert!(reader.open_share(&id).await.unwrap().unwrap().contributions);
    reader.contribute(&id, &hash, sealed.clone(), &note, &token).await.unwrap();
    assert!(reader.contribute(&id, &hash, sealed, &note, &[9; 32]).await.is_err(), "a wrong token is refused");

    let inbox = owner.share_inbox(&vault, &id).await.unwrap();
    assert_eq!(inbox.len(), 1);
    assert_eq!(inbox[0].hash, hash);
    assert_eq!(seals::open_contribution_note(&share_key, &inbox[0].note).unwrap()["name"], "guest.jpg");
    let (name, bytes) = seals::open_contribution(&share_key, &owner.owner_blob(&vault, &hash).await.unwrap()).unwrap();
    assert_eq!((name.as_str(), bytes), ("guest.jpg", file));
    owner.ack_inbox(&vault, &id, &[hash]).await.unwrap();
    assert!(owner.share_inbox(&vault, &id).await.unwrap().is_empty());
}
