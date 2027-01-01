//! The recovery phrase through the real backend: made with an open vault, it sets a new password
//! and opens the vault, keeps working after password changes, and a wrong or replaced phrase is
//! refused. Opt-in: `cargo test -p bunkerli-app --test recovery_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use bunkerli_app::session::VaultSession;
use bunkerli_crypto::recovery::{PhraseError, RecoveryPhrase};

fn refused<T>(result: bunkerli_crypto::Result<T>) -> String {
    match result {
        Ok(_) => panic!("expected a refusal"),
        Err(e) => e.to_string(),
    }
}

#[test]
#[ignore]
fn the_phrase_sets_a_new_password_and_outlives_password_changes() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let (url, dir) = (backend.url.clone(), tempfile::tempdir().unwrap());
    let at = |name: &str| dir.path().join(name);

    let first = VaultSession::register(&url, "rescue", "first password", None, &at("a")).unwrap();
    assert!(refused(first.create_recovery_phrase("not the password")).contains("password is wrong"));
    assert_eq!(runtime.block_on(first.client.account()).unwrap().recovery_created_at, None);
    let words = first.create_recovery_phrase("first password").unwrap();
    assert_eq!(words.len(), 12);
    assert!(runtime.block_on(first.client.account()).unwrap().recovery_created_at.is_some());
    let phrase = words.join(" ");

    first.change_password("first password", "second password").unwrap();
    let recovered = VaultSession::recover(&url, "rescue", &phrase, "third password", &at("b")).unwrap();
    assert_eq!(recovered.vault_key, first.vault_key);
    assert_eq!(recovered.vault_id, first.vault_id);
    assert!(runtime.block_on(first.client.account()).is_err(), "recovering ends the other sessions");

    assert!(refused(VaultSession::sign_in(&url, "rescue", "second password", &at("c"))).contains("Wrong username or password"));
    assert!(refused(VaultSession::sign_in(&url, "rescue", "first password", &at("c"))).contains("Wrong username or password"));
    let signed_in = VaultSession::sign_in(&url, "rescue", "third password", &at("c")).unwrap();
    assert_eq!(signed_in.vault_key, first.vault_key);

    signed_in.change_password("third password", "fourth password").unwrap();
    let again = VaultSession::recover(&url, "rescue", &phrase, "fifth password", &at("d")).unwrap();
    assert_eq!(again.vault_key, first.vault_key);

    let typo = ["zoo", "zone", "zero", "young", "wrist", "word", "wolf", "wise"]
        .iter()
        .map(|w| {
            let mut typo = words.clone();
            typo[3] = w.to_string();
            typo
        })
        .find(|typo| RecoveryPhrase::parse(&typo.join(" ")).err() == Some(PhraseError::Checksum))
        .unwrap();
    assert!(refused(VaultSession::recover(&url, "rescue", &typo.join(" "), "x password", &at("e"))).contains("not a recovery phrase"));
    let mut misspelt = words.clone();
    misspelt[0] = "notaword".into();
    assert!(refused(VaultSession::recover(&url, "rescue", &misspelt.join(" "), "x password", &at("e"))).contains("word 1"));
    let other = RecoveryPhrase::generate().words().join(" ");
    assert!(refused(VaultSession::recover(&url, "rescue", &other, "x password", &at("e"))).contains("Wrong username or recovery phrase"));
    assert!(refused(VaultSession::recover(&url, "nobody-here", &phrase, "x password", &at("e"))).contains("Wrong username or recovery phrase"));

    let replaced = again.create_recovery_phrase("fifth password").unwrap();
    assert!(refused(VaultSession::recover(&url, "rescue", &phrase, "x password", &at("e"))).contains("Wrong username or recovery phrase"));
    let last = VaultSession::recover(&url, "rescue", &replaced.join(" "), "sixth password", &at("f")).unwrap();
    assert_eq!(last.vault_key, first.vault_key);
    VaultSession::sign_in(&url, "rescue", "sixth password", &at("g")).unwrap();
}
