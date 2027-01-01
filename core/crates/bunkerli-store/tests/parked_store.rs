use bunkerli_store::{OpenOptions, Store};

fn set(store: &Store, key: &str, value: &str) {
    store
        .write(|tx| {
            tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", [key, value])?;
            Ok(())
        })
        .unwrap();
}

#[test]
fn a_parked_store_keeps_no_connection_between_calls_and_still_works() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("store.sqlite3"), OpenOptions::default()).unwrap();
    let shm = dir.path().join("store.sqlite3-shm");
    set(&store, "a", "1");
    assert_eq!(store.meta("a").unwrap().as_deref(), Some("1"));
    assert!(shm.exists(), "an open WAL connection keeps the -shm file");

    bunkerli_store::park_all();
    assert!(!shm.exists(), "SQLite removes the -shm file when the last connection closes");
    set(&store, "b", "2");
    assert_eq!(store.meta("b").unwrap().as_deref(), Some("2"));
    assert!(!shm.exists(), "each call closes the connection it opened");
    let late = Store::open(&dir.path().join("late.sqlite3"), OpenOptions::default()).unwrap();
    set(&late, "c", "3");
    assert!(!dir.path().join("late.sqlite3-shm").exists(), "a store opened while parked starts parked");

    bunkerli_store::unpark_all();
    set(&store, "d", "4");
    assert!(shm.exists(), "connections are kept again");
}
