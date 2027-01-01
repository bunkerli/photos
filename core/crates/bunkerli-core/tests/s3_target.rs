//! The S3 target against a store in this process: reads, writes, listings, and how it handles
//! stores that differ from AWS or answer with errors.

mod s3;

use std::time::Duration;

use bunkerli_core::mirror::S3Config;
use bunkerli_core::mirror::s3::S3Target;
use bunkerli_core::mirror::target::MirrorTarget;
use s3::{Checksums, FakeS3};

const T: Duration = Duration::from_secs(10);

fn target(store: &FakeS3) -> S3Target {
    S3Target::new(S3Config { endpoint: format!("{}/", store.url), region: "eu".into(), bucket: "vault".into(), prefix: String::new(), access_key: "key".into(), secret_key: "secret".into() }).unwrap()
}

#[test]
fn objects_are_written_read_listed_and_deleted() {
    let store = FakeS3::start();
    let t = target(&store);
    assert!(!t.exists("a/one", T).unwrap());
    assert_eq!(t.get("a/one", T).unwrap(), None);
    t.put("a/one", b"0123456789", T).unwrap();
    t.put("a/two words&more", b"x", T).unwrap();
    t.put("b/three", b"y", T).unwrap();
    assert_eq!(t.write_checks(), (3, 0), "every write's checksum came back");
    assert!(t.exists("a/one", T).unwrap());
    assert_eq!(t.get("a/one", T).unwrap().unwrap(), b"0123456789");
    assert_eq!(t.get_range("a/one", 2, 3, T).unwrap().unwrap(), b"234");
    assert_eq!(t.get_range("a/one", 0, 0, T).unwrap().unwrap(), b"");
    assert_eq!(t.get_range("a/none", 0, 0, T).unwrap(), None);
    assert_eq!(t.get_range("a/none", 0, 4, T).unwrap(), None);
    assert_eq!(t.list("a/", T).unwrap(), vec!["a/one".to_string(), "a/two words&more".to_string()]);
    t.delete("a/one", T).unwrap();
    t.delete("a/one", T).unwrap();
    assert_eq!(t.list("a/", T).unwrap(), vec!["a/two words&more".to_string()]);
    assert!(store.keys().contains(&"vault/b/three".to_string()));
}

#[test]
fn a_store_that_ignores_ranges_still_gives_the_range_asked_for() {
    let store = FakeS3::start();
    store.with(|s| s.partial_ranges = false);
    let t = target(&store);
    t.put("k", b"0123456789", T).unwrap();
    assert_eq!(t.get_range("k", 8, 5, T).unwrap().unwrap(), b"89");
    assert_eq!(t.get_range("k", 20, 5, T).unwrap().unwrap(), b"");
}

#[test]
fn long_listings_are_read_page_by_page() {
    let store = FakeS3::start();
    store.with(|s| s.page = 2);
    let t = target(&store);
    for i in 0..5 {
        t.put(&format!("p/{i}"), b"x", T).unwrap();
    }
    assert_eq!(t.list("p/", T).unwrap().len(), 5);
    store.with(|s| s.truncate_without_token = true);
    let err = t.list("p/", T).unwrap_err().to_string();
    assert!(err.contains("no continuation token"), "{err}");
}

#[test]
fn a_store_without_checksums_is_asked_once_then_written_without() {
    let store = FakeS3::start();
    store.with(|s| s.checksums = Checksums::Refuse);
    let t = target(&store);
    t.put("k", b"one", T).unwrap();
    t.put("k", b"two", T).unwrap();
    assert_eq!(t.write_checks(), (0, 2));
    assert_eq!(store.with(|s| s.requests.iter().filter(|r| r.starts_with("PUT")).count()), 3);

    let quiet = FakeS3::start();
    quiet.with(|s| s.checksums = Checksums::Ignore);
    let t = target(&quiet);
    t.put("k", b"one", T).unwrap();
    assert_eq!(t.write_checks(), (0, 1), "a write whose checksum is not repeated is unchecked");
}

#[test]
fn a_damaged_write_is_an_error() {
    let store = FakeS3::start();
    store.with(|s| s.checksums = Checksums::Damaged);
    let err = target(&store).put("k", b"one", T).unwrap_err().to_string();
    assert!(err.contains("not what was sent"), "{err}");

    let other = FakeS3::start();
    other.with(|s| s.checksums = Checksums::EchoOther);
    let err = target(&other).put("k", b"one", T).unwrap_err().to_string();
    assert!(err.contains("is not the one sent"), "{err}");
}

#[test]
fn a_skewed_clock_is_corrected_from_the_stores_date() {
    let store = FakeS3::start();
    store.with(|s| {
        s.skewed_once = true;
        s.clock_offset = 3600;
    });
    let t = target(&store);
    t.put("k", b"one", T).unwrap();
    assert_eq!(t.get("k", T).unwrap().unwrap(), b"one");
}

#[test]
fn refusals_are_errors_with_the_stores_answer() {
    let store = FakeS3::start();
    let t = target(&store);
    store.with(|s| s.fail = Some((403, "<Error><Code>AccessDenied</Code></Error>".into())));
    for err in [t.exists("k", T).unwrap_err(), t.get("k", T).unwrap_err(), t.put("k", b"x", T).unwrap_err(), t.list("", T).unwrap_err(), t.delete("k", T).unwrap_err(), t.get_range("k", 0, 2, T).unwrap_err()] {
        assert!(matches!(err, bunkerli_core::Error::Http { status: 403, .. }), "{err}");
    }
    store.with(|s| s.fail = Some((500, "broken".into())));
    for err in [t.exists("k", T).unwrap_err(), t.get("k", T).unwrap_err(), t.put("k", b"x", T).unwrap_err(), t.delete("k", T).unwrap_err(), t.get_range("k", 0, 2, T).unwrap_err()] {
        assert!(matches!(err, bunkerli_core::Error::Http { status: 500, .. }), "{err}");
    }
    store.with(|s| {
        s.fail = None;
        s.skewed_once = true;
    });
    store.with(|s| s.fail = Some((403, "<Error><Code>RequestTimeTooSkewed</Code></Error>".into())));
    assert!(t.get("k", T).is_err(), "a store still skewed after a retry is refused");
}

#[test]
fn an_unreachable_store_is_a_network_error() {
    let t = S3Target::new(S3Config { endpoint: "http://127.0.0.1:1".into(), region: "eu".into(), bucket: "b".into(), prefix: String::new(), access_key: "k".into(), secret_key: "s".into() }).unwrap();
    assert!(matches!(t.get("k", T).unwrap_err(), bunkerli_core::Error::Network(_)));
}

#[test]
fn folders_are_listed_without_what_is_in_them() {
    let store = FakeS3::start();
    let t = target(&store);
    for key in ["p/a/1", "p/a/2", "p/b/c/3", "p/file", "q/d/4"] {
        t.put(key, b"x", T).unwrap();
    }
    store.with(|s| s.page = 1);
    assert_eq!(t.folders("p/", T).unwrap(), ["a", "b"]);
    assert_eq!(t.folders("", T).unwrap(), ["p", "q"]);
    assert!(t.folders("none/", T).unwrap().is_empty());
}
