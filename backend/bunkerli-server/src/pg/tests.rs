//! Every store against a real Postgres: `BUNKERLI_TEST_POSTGRES=postgres://… cargo test pg::`.
//! Skipped when it is unset. Each test works under fresh ids, so runs can share a database.

use std::sync::Arc;

use bytes::Bytes;

use crate::accounts::{Accounts, LoginResult, NewAccount};
use crate::blobs::{BatchResult, Blob, BlobStore, Quota};
use crate::commits::{CommitLog, Outcome};
use crate::config::{Config, StorageOptions};
use crate::egress::DailyBudget;
use crate::leases::{ClaimOutcome, ConfigOutcome, LeaseOutcome, Leases};
use crate::pack::BlobBytes;
use crate::pointers::{IndexPointer, SwapOutcome};
use crate::shares::{ContributeOutcome, PutOutcome, SharePut, Shares};
use crate::storage::Stores;
use crate::time::Clock;
use crate::usage::Usage;

fn config(dir: &std::path::Path) -> Option<Config> {
    let url = std::env::var("BUNKERLI_TEST_POSTGRES").ok()?;
    let dir = dir.display().to_string();
    Some(Config::from_pairs(
        [
            ("Storage:Database", url.as_str()),
            ("Storage:Root", "/nonexistent/bunkerli-root"),
            ("Storage:BlobRoot", dir.as_str()),
            ("Storage:PackSize", "64"),
            ("Accounts:Pepper", "MDEyMzQ1Njc4OTAxMjM0NTY3ODkwMTIzNDU2Nzg5MDE="),
            ("Accounts:HashIterations", "1000"),
        ]
        .map(|(k, v)| (k.to_string(), v.to_string())),
    ))
}

fn fresh() -> String {
    uuid::Uuid::now_v7().simple().to_string()
}

fn root(n: i64) -> String {
    format!("{n:064x}")
}

fn blob(text: &str) -> BlobBytes {
    let bytes = Bytes::copy_from_slice(text.as_bytes());
    BlobBytes { hash: *blake3::hash(&bytes).as_bytes(), bytes }
}

fn opened(dir: &std::path::Path) -> Option<(Config, StorageOptions, Stores)> {
    let config = config(dir)?;
    let storage = config.storage();
    let stores = Stores::open(&storage, Clock::default()).unwrap();
    assert!(stores.local_root.is_none());
    Some((config, storage, stores))
}

#[tokio::test(flavor = "multi_thread")]
async fn accounts_usage_leases_shares_and_egress() {
    let dir = crate::db::tests::tempdir();
    let Some((config, storage, stores)) = opened(&dir) else { return };
    let clock = Clock::default();
    let db = stores.db.clone();
    let accounts = Accounts::new(db.clone(), config.accounts(), stores.local_root.as_deref(), clock.clone()).unwrap();

    let name = format!("u{}", &fresh()[..20]);
    let account = |username: &str| NewAccount {
        username: username.to_string(),
        kdf_salt: vec![1; 16],
        login_key: b"key".to_vec(),
        public_key: vec![2; 32],
        wrapped_private_key: vec![3; 48],
        wrapped_vault_key: vec![4; 48],
    };
    let user = accounts.register(account(&name)).unwrap().expect("registered");
    assert!(accounts.register(account(&name.to_uppercase())).unwrap().is_none(), "usernames compare without case");
    assert_eq!(accounts.kdf_salt(&name.to_uppercase()).unwrap(), vec![1; 16]);
    assert!(matches!(accounts.login(&name, b"key", "test").unwrap(), LoginResult::Success(_)));
    assert!(matches!(accounts.login(&name, b"nope", "test").unwrap(), LoginResult::InvalidCredentials));
    let session = accounts.create_session(&user.id).unwrap();
    assert_eq!(accounts.authenticate(&session.token).unwrap().unwrap().id, user.id);
    assert!(accounts.change_password(&user.id, b"key", b"new", vec![5; 16], vec![6; 48], vec![7; 48], &session.token).unwrap());
    assert!(matches!(accounts.login(&name, b"new", "test").unwrap(), LoginResult::Success(_)));
    accounts.revoke_session(&session.token).unwrap();

    let usage = Usage::new(db.clone(), clock.clone());
    usage.add_traffic(&user.id, 10, 20);
    usage.flush().await.unwrap();
    usage.add_traffic(&user.id, 1, 2);
    usage.flush().await.unwrap();
    assert!(usage.try_reserve(&user.id, 100).unwrap());
    usage.release(&user.id, 300).unwrap();
    assert!(usage.set_limits(&user.id, Some(1000), None).unwrap());
    let snapshot = usage.get(&user.id).unwrap().unwrap();
    assert_eq!((snapshot.storage_used, snapshot.storage_limit, snapshot.traffic_in, snapshot.traffic_out), (0, 1000, 11, 22));
    assert!(!usage.try_reserve(&user.id, 1001).unwrap());

    let leases = Leases::new(db.clone(), clock.clone());
    let LeaseOutcome::Granted(epoch) = leases.mirror_acquire(&user.id, "m", "a").unwrap() else { panic!("mirror lease") };
    assert!(matches!(leases.mirror_acquire(&user.id, "m", "b").unwrap(), LeaseOutcome::Held { .. }));
    assert!(matches!(leases.mirror_renew(&user.id, "m", "a", epoch).unwrap(), LeaseOutcome::Granted(_)));
    leases.mirror_release(&user.id, "m", "a", epoch).unwrap();
    assert!(matches!(leases.mirror_acquire(&user.id, "m", "b").unwrap(), LeaseOutcome::Granted(e) if e == epoch + 1));
    let ConfigOutcome::Success(saved) = leases.put_config(&user.id, "main", 0, vec![9]).unwrap() else { panic!("config") };
    assert!(matches!(leases.put_config(&user.id, "main", 0, vec![9]).unwrap(), ConfigOutcome::VersionMismatch(Some(_))));
    assert_eq!(leases.list_configs(&user.id).unwrap().len(), 1);
    assert!(leases.delete_config(&user.id, "main", saved.version).unwrap());
    let ClaimOutcome::Granted(job) = leases.claim(&user.id, "job", "a", "r1").unwrap() else { panic!("claim") };
    assert!(matches!(leases.renew(&user.id, "job", "a", job, "r1").unwrap(), ClaimOutcome::Granted(_)));
    assert!(leases.complete(&user.id, "job", "a", job, "r1").unwrap());
    assert!(matches!(leases.claim(&user.id, "job", "b", "r1").unwrap(), ClaimOutcome::Complete));
    leases.release(&user.id, "job", "a", job).unwrap();

    let shares = Shares::new(db.clone(), storage.blob_root.clone(), clock.clone(), Arc::new(Usage::new(db.clone(), clock.clone())));
    let share = fresh();
    let hashes: Vec<String> = (0..1200).map(root).collect();
    let put = |expected| SharePut {
        expected_version: expected,
        bundle: Bytes::from_static(b"bundle"),
        owner_sealed: vec![1],
        hashes: hashes.clone(),
        token_hash: Some(<sha2::Sha256 as sha2::Digest>::digest(b"token").to_vec()),
        max_files: 2,
        max_bytes: 100,
        expires_at: None,
    };
    assert!(matches!(shares.put(&user.id, &share, put(0)).unwrap(), PutOutcome::Saved(1)));
    assert!(matches!(shares.put(&user.id, &share, put(0)).unwrap(), PutOutcome::Conflict(1)));
    assert!(matches!(shares.put(&user.id, &share, put(1)).unwrap(), PutOutcome::Saved(2)));
    assert!(shares.may_read(&share, &root(1199)).unwrap());
    assert!(!shares.may_read(&share, &root(5000)).unwrap());
    assert_eq!(shares.contribute(&share, b"token", &root(1), 10, vec![1]).unwrap(), ContributeOutcome::Accepted);
    assert_eq!(shares.contribute(&share, b"token", &root(1), 10, vec![1]).unwrap(), ContributeOutcome::Duplicate);
    assert_eq!(shares.contribute(&share, b"wrong", &root(2), 10, vec![1]).unwrap(), ContributeOutcome::Forbidden);
    assert_eq!(shares.contribute(&share, b"token", &root(2), 10, vec![1]).unwrap(), ContributeOutcome::Accepted);
    assert_eq!(shares.contribute(&share, b"token", &root(3), 10, vec![1]).unwrap(), ContributeOutcome::FileLimit);
    shares.uncontribute(&share, &root(2), 10).unwrap();
    let found = shares.find(&share).unwrap().unwrap();
    assert!(found.contributions);
    assert_eq!((found.version, found.files_used, found.bytes_used, found.inbox_count), (2, 1, 10, 1));
    assert_eq!(shares.list(&user.id).unwrap().len(), 1);
    assert_eq!(shares.inbox(&user.id, &share, 10).unwrap().len(), 1);
    shares.ack_inbox(&user.id, &share, vec![root(1)]).unwrap();
    assert!(shares.inbox(&user.id, &share, 10).unwrap().is_empty());
    assert!(shares.delete(&user.id, &share).unwrap());

    let budget = DailyBudget::new(db.clone(), clock.clone(), config.daily_traffic());
    assert!(budget.reserve(10, true));
    budget.flush().await.unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn commits_pointers_and_deletions() {
    let dir = crate::db::tests::tempdir();
    let Some((_, _, stores)) = opened(&dir) else { return };
    let log = CommitLog::new(stores.commits.clone(), Clock::default());
    let deletions = stores.deletions.clone();
    let next = |vault: &str, n: i64| {
        let parents = log.head(vault).unwrap().map(|h| vec![h.root_hash.clone()]).unwrap_or_default();
        log.append(vault, parents, root(n), n, root(1000 + n), Some(&*deletions), None, None).unwrap().outcome
    };
    let vaults = [fresh(), fresh()];
    for n in 1..=10 {
        for vault in &vaults {
            assert_eq!(next(vault, n), Outcome::Success);
        }
    }
    let vault = &vaults[0];
    assert_eq!(log.head(vault).unwrap().unwrap().seq, 10);
    assert_eq!(log.after(vault, 0, 100).unwrap().1, 10);
    assert_eq!(log.after(vault, 3, 2).unwrap().0.iter().map(|r| r.seq).collect::<Vec<_>>(), vec![4, 5]);
    assert_eq!(log.by_ordinal(vault, 7).unwrap().unwrap().seq, 7);
    let stale = log.append(vault, vec![root(10)], root(99), 10, root(99), None, None, None).unwrap();
    assert_eq!(stale.outcome, Outcome::ParentMismatch);
    let unknown = log.append(vault, vec![root(77)], root(99), 11, root(99), None, None, None).unwrap();
    assert_eq!(unknown.outcome, Outcome::UnknownParent);
    let (page, more) = log.history_page(vault, 0, 3).unwrap();
    assert_eq!((page.iter().map(|r| r.seq).collect::<Vec<_>>(), more), (vec![10, 9, 8], Some(3)));
    assert_eq!(log.history_page(vault, 8, 5).unwrap().1, None);
    assert_eq!(log.rollback(vault, root(1), 11, root(2000)).unwrap().outcome, Outcome::Success);
    let heads = log.heads(vault).unwrap();
    assert_eq!((heads.len(), heads[0].seq, heads[0].prev.clone()), (1, 11, Some(root(1010))));
    assert_eq!(log.append(vault, vec![root(3)], root(50), 12, root(3000), None, None, None).unwrap().outcome, Outcome::Success);
    assert_eq!(log.heads(vault).unwrap().len(), 2, "a commit on an older root forks the history");

    assert_eq!(deletions.epoch(vault).unwrap(), 0);
    let count = log.with_head_locked(vault, |count| Ok((count, deletions.append(vault, 3, 30)?))).unwrap();
    assert_eq!(count, (12, 1));
    assert_eq!(next(vault, 13), Outcome::DeleteEpochChanged);
    let parents = vec![log.head(vault).unwrap().unwrap().root_hash.clone()];
    let fixed = log.append(vault, parents, root(13), 13, root(1013), Some(&*deletions), Some(1), None).unwrap();
    assert_eq!(fixed.outcome, Outcome::Success);

    let pointers = stores.pointers.clone();
    let pointer = |covers_n| IndexPointer { version: 0, covers_n, covers_root: root(1), root_hash: root(2), seal: root(3) };
    assert!(pointers.get(vault, "files").unwrap().is_none());
    assert!(matches!(pointers.swap(vault, "files", 0, pointer(5)).unwrap(), SwapOutcome::Success(p) if p.version == 1));
    assert!(matches!(pointers.swap(vault, "files", 0, pointer(6)).unwrap(), SwapOutcome::VersionMismatch(Some(_))));
    assert!(matches!(pointers.swap(vault, "files", 1, pointer(4)).unwrap(), SwapOutcome::Regressed(Some(_))));
    assert!(matches!(pointers.swap(vault, "files", 1, pointer(6)).unwrap(), SwapOutcome::Success(p) if p.version == 2));
    assert_eq!(pointers.get(vault, "files").unwrap().unwrap().covers_n, 6);
    std::fs::remove_dir_all(dir).unwrap();
}

struct Unlimited;

impl Quota for Unlimited {
    fn try_reserve(&self, _: &str, _: i64) -> anyhow::Result<bool> {
        Ok(true)
    }
    fn release(&self, _: &str, _: i64) -> anyhow::Result<()> {
        Ok(())
    }
}

fn read(store: &Arc<BlobStore>, vault: &str, hash: &[u8; 32]) -> Option<Vec<u8>> {
    match store.open(vault, hash).unwrap()? {
        Blob::Bytes(b) => Some(b),
        Blob::File { mut file, .. } => {
            let mut out = Vec::new();
            std::io::Read::read_to_end(&mut file, &mut out).unwrap();
            Some(out)
        }
    }
}

#[test]
fn blobs_stage_pack_read_and_delete() {
    let dir = crate::db::tests::tempdir();
    let Some((_, storage, stores)) = opened(&dir) else { return };
    let store = BlobStore::new(&storage, Clock::default(), stores.pack_indexes.clone());
    let vault = fresh();
    let small: Vec<BlobBytes> = (0..3).map(|i| blob(&format!("small {i} {vault}"))).collect();
    assert_eq!(store.write_batch(&vault, small.clone(), Some(&Unlimited)).unwrap(), BatchResult::Stored { stored: 3, deduped: 0 });
    assert_eq!(store.header(&vault, &small[0].hash).unwrap(), None);
    let big = blob(&format!("{}{vault}", "x".repeat(100)));
    let more: Vec<BlobBytes> = (3..10).map(|i| blob(&format!("small {i} {vault}"))).chain([big.clone()]).collect();
    assert_eq!(store.write_batch(&vault, more.clone(), None).unwrap(), BatchResult::Stored { stored: 8, deduped: 0 });
    assert_eq!(store.write_batch(&vault, small.clone(), None).unwrap(), BatchResult::Stored { stored: 0, deduped: 3 });
    let all: Vec<[u8; 32]> = small.iter().chain(&more).map(|b| b.hash).collect();
    assert_eq!(store.existing(&vault, &all).unwrap().len(), all.len());
    for b in small.iter().chain(&more) {
        assert_eq!(read(&store, &vault, &b.hash).unwrap(), b.bytes.to_vec());
    }
    let mut seen = 0;
    assert!(store.open_each(&vault, &all, |_, blob| {
        seen += blob.is_some() as usize;
        Ok(true)
    })
    .unwrap());
    assert_eq!(seen, all.len());
    let headers = store.headers(&vault, &[big.hash, small[0].hash]).unwrap();
    assert_eq!(headers[0].as_deref(), Some(&big.bytes[..crate::blobs::HEADER_BYTES]));
    assert!(store.packed_bytes(&vault).unwrap() > 0);
    let (count, _) = store.delete(&vault, &[small[0].hash, big.hash], None).unwrap();
    assert_eq!(count, 2);
    assert!(read(&store, &vault, &small[0].hash).is_none());
    assert!(read(&store, &vault, &big.hash).is_none());
    assert_eq!(read(&store, &vault, &small[1].hash).unwrap(), small[1].bytes.to_vec());
    assert_eq!(store.existing(&vault, &all).unwrap().len(), all.len() - 2);

    let other = fresh();
    let early = blob(&format!("written before the index {other}"));
    let path = store.loose_path(&other, &early.hash);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, &early.bytes).unwrap();
    assert_eq!(store.backfill(&other).unwrap(), 1);
    let fresh_store = BlobStore::new(&storage, Clock::default(), stores.pack_indexes.clone());
    assert!(fresh_store.exists(&other, &early.hash).unwrap());
    std::fs::remove_dir_all(dir).unwrap();
}
