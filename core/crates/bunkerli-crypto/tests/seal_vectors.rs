//! The seals match what the Dart engine made, byte for byte (`tool/gen_seal_fixtures.dart`).

use bunkerli_crypto::crypto::Key;
use bunkerli_crypto::seals::*;
use serde_json::Value;

fn vectors() -> Value {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/seal_vectors.json");
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn key_of(v: &Value) -> Key {
    hex::decode(v.as_str().unwrap()).unwrap().try_into().unwrap()
}

fn bytes(v: &Value) -> Vec<u8> {
    hex::decode(v.as_str().unwrap()).unwrap()
}

#[test]
fn commit_seals_match_dart() {
    let v = vectors();
    let key = chain_key(&key_of(&v["vault_key"]));
    for c in v["commits"].as_array().unwrap() {
        let parents: Vec<String> = c["parents"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect();
        let seal = commit_seal(&key, c["seq"].as_u64().unwrap(), c["prev"].as_str(), &parents, c["root"].as_str().unwrap(), None).unwrap();
        assert_eq!(seal, c["seal"].as_str().unwrap(), "seq {}", c["seq"]);
    }
}

#[test]
fn index_pointer_seals_match_dart() {
    let v = vectors();
    let key = index_pointer_key(&key_of(&v["vault_key"]));
    for c in v["indexes"].as_array().unwrap() {
        let seal = index_pointer_seal(
            &key,
            c["name"].as_str().unwrap(),
            c["covers_n"].as_u64().unwrap(),
            c["covers_root"].as_str().unwrap(),
            c["root_hash"].as_str().unwrap(),
        )
        .unwrap();
        assert_eq!(seal, c["seal"].as_str().unwrap(), "{}", c["name"]);
    }
}

#[test]
fn lease_tokens_match_dart() {
    let v = vectors();
    let key = lease_token_key(&key_of(&v["vault_key"]));
    for c in v["leases"]["lease"].as_array().unwrap() {
        assert_eq!(lease(&key, c["value"].as_str().unwrap()), c["token"].as_str().unwrap());
    }
    for c in v["leases"]["holder"].as_array().unwrap() {
        assert_eq!(holder(&key, c["value"].as_str().unwrap()), c["token"].as_str().unwrap());
    }
    let r = &v["leases"]["revision"][0];
    assert_eq!(revision(&key, r["lease"].as_str().unwrap(), r["revision"].as_str().unwrap()), r["token"].as_str().unwrap());
}

#[test]
fn account_keys_match_dart() {
    let a = &vectors()["account"];
    let keys = account_keys(&key_of(&a["master"]));
    assert_eq!(keys.login_key.to_vec(), bytes(&a["login_key"]));
    assert_eq!(keys.kek.to_vec(), bytes(&a["kek"]));
    assert_ne!(keys.login_key, keys.kek);
    assert_eq!(public_key_of(&key_of(&a["private_key"])).to_vec(), bytes(&a["public_key"]));
    let fresh = account_key_pair();
    assert_eq!(public_key_of(&fresh.private_key), fresh.public_key);
}

#[test]
fn shares_sealed_by_dart_open_here_and_back() {
    let v = vectors();
    let vault_key = key_of(&v["vault_key"]);
    let s = &v["shares"];
    let share_key = key_of(&s["share_key"]);

    assert_eq!(open_owner_notes(&vault_key, &bytes(&s["owner_notes"]["sealed"])).unwrap(), s["owner_notes"]["plain"]);
    let (name, file) = open_contribution(&share_key, &bytes(&s["contribution"]["sealed"])).unwrap();
    assert_eq!(name, s["contribution"]["name"].as_str().unwrap());
    assert_eq!(file, bytes(&s["contribution"]["bytes"]));
    let note = open_contribution_note(&share_key, &bytes(&s["note"]["sealed"])).unwrap();
    assert_eq!((note["name"].as_str(), note["size"].as_u64()), (s["note"]["name"].as_str(), Some(1000)));
    assert_eq!(contribute_token(&share_key).to_vec(), bytes(&s["contribute_token"]));

    let again = seal_contribution(&share_key, &name, &file);
    assert_ne!(again, bytes(&s["contribution"]["sealed"]), "a fresh nonce each time");
    assert_eq!(open_contribution(&share_key, &again).unwrap(), (name, file));
    assert_eq!(open_owner_notes(&vault_key, &seal_owner_notes(&vault_key, &s["owner_notes"]["plain"]).unwrap()).unwrap(), s["owner_notes"]["plain"]);
    assert!(open_contribution(&vault_key, &again).is_err(), "a different key does not open it");
}
