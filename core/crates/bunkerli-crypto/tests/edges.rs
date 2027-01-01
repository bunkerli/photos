use bunkerli_crypto::cbor::{self, Value};
use bunkerli_crypto::chunker::Chunker;
use bunkerli_crypto::crypto::{self, BLOB_FORMAT};
use bunkerli_crypto::kdf::{self, DeviceClass};
use bunkerli_crypto::{Error, seals};

const KEY: [u8; 32] = [7; 32];

#[test]
fn every_error_has_a_kind_and_a_message() {
    let all = [
        (Error::Auth, "auth", "authentication failed (wrong key or damaged data)"),
        (Error::NotFound("h".into()), "not_found", "blob not found: h"),
        (Error::Network("m".into()), "network", "network error: m"),
        (Error::Http { status: 500, message: "m".into() }, "http", "server error 500: m"),
        (Error::Format("m".into()), "format", "format error: m"),
        (Error::Cancelled, "cancelled", "cancelled"),
        (Error::Io("m".into()), "io", "io error: m"),
        (Error::Lease("m".into()), "lease", "mirror lease: m"),
        (Error::NotUploaded("h".into()), "not_uploaded", "not uploaded yet: h"),
        (Error::Busy("m".into()), "busy", "busy: m"),
        (Error::Tampered("m".into()), "tampered", "commit log tampered: m"),
        (Error::Withheld, "withheld", "in the Hidden library"),
    ];
    for (error, kind, message) in all {
        assert_eq!((error.kind(), error.to_string()), (kind, message.to_string()));
    }
    let io: Error = std::io::Error::other("disk").into();
    assert_eq!(io.to_string(), "io error: disk");
    let json: Error = serde_json::from_str::<u8>("x").unwrap_err().into();
    assert_eq!(json.kind(), "format");
}

#[test]
fn cbor_integers_maps_and_simple_values() {
    assert_eq!(Value::int(-5).as_i64(), Some(-5));
    assert_eq!(Value::Nint(u64::MAX).as_i64(), None);
    assert_eq!(Value::Null.as_i64(), None);
    assert_eq!(Value::Text("x".into()).as_u64(), None);
    let map = Value::map([(Value::Text("a".into()), Value::Uint(1)), (Value::Text("a".into()), Value::Uint(2))]);
    assert_eq!(map, Value::Map(vec![(Value::Text("a".into()), Value::Uint(2))]), "a repeated key keeps the last value");
    for value in [Value::Bool(false), Value::Bool(true), Value::Null] {
        assert_eq!(cbor::decode(&cbor::encode(&value)).unwrap(), value);
    }
    let deep = [vec![0x81u8; 40], vec![0xF6]].concat();
    assert!(matches!(cbor::decode(&deep), Err(Error::Format(m)) if m.contains("nested too deeply")));
}

#[test]
fn the_chunker_waits_for_more_until_it_can_decide() {
    let chunker = Chunker::for_vault(&KEY);
    assert_eq!(chunker.next_len(&[], true), None);
    assert_eq!(chunker.next_len(&[0u8; 100], false), None, "too short to have a boundary and more is coming");
    assert_eq!(chunker.next_len(&[0u8; 100], true), Some(100));
}

#[test]
fn short_or_unknown_blobs_are_refused() {
    assert!(matches!(crypto::open(&KEY, &[0; 10]), Err(Error::Auth)));
    assert!(matches!(crypto::open_with_chunk_key(&[BLOB_FORMAT; 10], &KEY), Err(Error::Auth)));
    let header = vec![0u8; 24 + 32 + 16];
    let blob = |body: &[u8]| [vec![BLOB_FORMAT], header.clone(), crypto::seal(&KEY, &[1; 24], body)].concat();
    assert!(matches!(crypto::open_with_chunk_key(&blob(&[9, 1]), &KEY), Err(Error::Format(m)) if m == "unknown blob codec 9"));
    assert!(matches!(crypto::open_with_chunk_key(&blob(&[]), &KEY), Err(Error::Format(m)) if m == "a blob has no codec"));
}

#[test]
fn device_classes_parse_and_desktop_derives_its_own_key() {
    assert!(matches!(DeviceClass::parse("tablet"), Err(Error::Format(m)) if m == "unknown device class tablet"));
    let desktop = kdf::derive_kek("pw", &[1; 16], DeviceClass::parse("desktop").unwrap()).unwrap();
    let mobile = kdf::derive_kek("pw", &[1; 16], DeviceClass::parse("mobile").unwrap()).unwrap();
    assert_ne!(desktop, mobile);
}

#[test]
fn seals_refuse_short_hashes_short_boxes_and_damaged_contributions() {
    let key = seals::chain_key(&KEY);
    assert!(matches!(seals::commit_seal(&key, 1, Some("abcd"), &[], &"00".repeat(32), None), Err(Error::Format(m)) if m.contains("not a 32-byte hash")));
    assert!(matches!(seals::open_with_aad(&KEY, &[0; 30], b"aad"), Err(Error::Auth)));
    let sealed = seals::seal_contribution(&KEY, "a.jpg", b"bytes");
    let mut plain = vec![0, 0, 0, 200];
    plain.extend_from_slice(b"short");
    let contribution_key = crypto::hkdf_sha256(&KEY, seals::labels::SHARE_CONTRIBUTION_KEY);
    let damaged = crypto::seal(&contribution_key, &[2; 24], &plain);
    assert_eq!(seals::open_contribution(&KEY, &sealed).unwrap(), ("a.jpg".to_string(), b"bytes".to_vec()));
    assert!(matches!(seals::open_contribution(&KEY, &damaged), Err(Error::Format(m)) if m == "a contribution is damaged"));
}
