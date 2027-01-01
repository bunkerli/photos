use bunkerli_core::store::Store;

#[test]
fn a_parked_core_store_keeps_no_connection_between_calls_and_still_works() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("core.sqlite3")).unwrap();
    let shm = dir.path().join("core.sqlite3-shm");
    let set = |key: &str| store.write(|tx| Ok(tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, '1')", [key])?)).unwrap();
    let has = |key: &str| store.read(|db| Ok(db.query_row("SELECT count(*) FROM meta WHERE key = ?1", [key], |r| r.get::<_, i64>(0))?)).unwrap();
    set("a");
    assert_eq!(has("a"), 1);
    assert!(shm.exists(), "an open WAL connection keeps the -shm file");

    bunkerli_core::store::park_all();
    assert!(!shm.exists(), "SQLite removes the -shm file when the last connection closes");
    set("b");
    assert_eq!(has("b"), 1);
    assert!(!shm.exists(), "each call closes the connection it opened");

    bunkerli_core::store::unpark_all();
    set("c");
    assert!(shm.exists(), "connections are kept again");
}
