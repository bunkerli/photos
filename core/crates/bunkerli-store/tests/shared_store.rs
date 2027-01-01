use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bunkerli_store::{Dep, KeyRange, OpenOptions, SCHEMA_VERSION, Store, VaultLock};

fn counter() -> (Arc<AtomicUsize>, impl Fn() + Send + Sync + 'static) {
    let n = Arc::new(AtomicUsize::new(0));
    let c = n.clone();
    (n, move || {
        c.fetch_add(1, Ordering::SeqCst);
    })
}

fn open(dir: &std::path::Path) -> Store {
    Store::open(&dir.join("store.sqlite3"), OpenOptions::default()).unwrap()
}

fn photos_dep() -> Vec<Dep> {
    vec![Dep::Table { table: "photos".into(), range: KeyRange::all() }]
}

#[test]
fn a_commit_calls_matching_subscriptions_at_once_and_each_commit_calls_again() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path());
    let (hits, cb) = counter();
    let _sub = store.subscribe(photos_dep(), cb);
    let (other, cb) = counter();
    let _unrelated = store.subscribe(vec![Dep::Head { root: "library".into() }], cb);

    for _ in 0..5 {
        store.write(|tx| {
            tx.table("photos", KeyRange::key("a"));
            Ok(())
        }).unwrap();
    }
    assert_eq!(hits.load(Ordering::SeqCst), 5, "one call per commit, none gathered");
    assert_eq!(other.load(Ordering::SeqCst), 0);
}

#[test]
fn a_rolled_back_transaction_notifies_nobody() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path());
    let (hits, cb) = counter();
    let _sub = store.subscribe(photos_dep(), cb);
    let failed: bunkerli_store::Result<()> = store.write(|tx| {
        tx.table("photos", KeyRange::all());
        Err(bunkerli_store::Error::Cancelled)
    });
    assert!(failed.is_err());
    assert_eq!(hits.load(Ordering::SeqCst), 0);
    assert_eq!(store.catch_up().unwrap(), 0);
}

#[test]
fn a_dropped_subscription_is_not_called() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path());
    let (hits, cb) = counter();
    drop(store.subscribe(photos_dep(), cb));
    assert_eq!(store.subscriptions(), 0);
    store.write(|tx| {
        tx.table("photos", KeyRange::all());
        Ok(())
    }).unwrap();
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}

#[test]
fn another_handle_on_the_file_hears_of_a_commit_after_catching_up_and_not_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path());
    let b = open(dir.path());
    let (hits_b, cb) = counter();
    let _sub = b.subscribe(photos_dep(), cb);
    let (hits_a, cb) = counter();
    let _sub_a = a.subscribe(photos_dep(), cb);

    a.write(|tx| {
        tx.table("photos", KeyRange::key("x"));
        Ok(())
    }).unwrap();
    assert_eq!(hits_a.load(Ordering::SeqCst), 1);
    assert_eq!(hits_b.load(Ordering::SeqCst), 0, "nothing until the other handle looks");

    assert_eq!(b.catch_up().unwrap(), 1);
    assert_eq!(hits_b.load(Ordering::SeqCst), 1);
    assert_eq!(a.catch_up().unwrap(), 0, "a's own commit is not news to a");
    assert_eq!(hits_a.load(Ordering::SeqCst), 1);
}

#[test]
fn a_handle_that_fell_behind_the_pruned_log_treats_everything_as_changed() {
    let dir = tempfile::tempdir().unwrap();
    let options = OpenOptions { keep_changes: 4, ..Default::default() };
    let path = dir.path().join("store.sqlite3");
    let a = Store::open(&path, options.clone()).unwrap();
    a.write(|tx| {
        tx.summary();
        Ok(())
    }).unwrap();
    let b = Store::open(&path, options).unwrap();
    let (hits, cb) = counter();
    let _sub = b.subscribe(vec![Dep::Head { root: "unrelated".into() }], cb);
    for _ in 0..600 {
        a.write(|tx| {
            tx.summary();
            Ok(())
        }).unwrap();
    }
    b.catch_up().unwrap();
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}

#[test]
fn the_signal_runs_after_each_commit() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path());
    let (signals, cb) = counter();
    store.on_commit_signal(cb);
    store.write(|tx| {
        tx.summary();
        Ok(())
    }).unwrap();
    store.write(|_| Ok(())).unwrap();
    assert_eq!(signals.load(Ordering::SeqCst), 1, "a transaction that changed nothing signals nothing");
}

#[test]
fn a_store_from_a_newer_app_is_read_only_or_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store.sqlite3");
    drop(Store::open(&path, OpenOptions::default()).unwrap());
    let set = |key: &str, value: u32| {
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute("UPDATE meta SET value = ?1 WHERE key = ?2", (value.to_string(), key)).unwrap();
    };

    set("schema_version", SCHEMA_VERSION + 1);
    set("min_reader", SCHEMA_VERSION);
    let newer = Store::open(&path, OpenOptions::default()).unwrap();
    assert!(newer.read_only());
    assert!(newer.write(|_| Ok(())).is_err());
    assert!(newer.read(|db| Ok(db.query_row("SELECT count(*) FROM roots", [], |r| r.get::<_, i64>(0))?)).is_ok());

    set("min_reader", SCHEMA_VERSION + 1);
    assert!(Store::open(&path, OpenOptions::default()).is_err());
}

#[test]
fn a_store_made_by_the_dart_apps_is_migrated_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store.sqlite3");
    {
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL)").unwrap();
        db.execute_batch("CREATE TABLE roots (name TEXT PRIMARY KEY, kind TEXT NOT NULL, confirmed TEXT, local TEXT)").unwrap();
        db.execute("INSERT INTO roots VALUES ('library', 'photos', NULL, 'h1')", []).unwrap();
        db.execute_batch(
            "CREATE TABLE operations (id TEXT PRIMARY KEY, kind TEXT NOT NULL, spec TEXT NOT NULL, parent TEXT,
                                      user_level INTEGER NOT NULL, priority INTEGER NOT NULL, state TEXT NOT NULL,
                                      closed INTEGER NOT NULL, created_at INTEGER NOT NULL, finished_seq INTEGER, error TEXT);
             CREATE TABLE edits (seq INTEGER PRIMARY KEY AUTOINCREMENT, op TEXT NOT NULL, step INTEGER NOT NULL,
                                 root TEXT NOT NULL, target TEXT NOT NULL, before TEXT, after TEXT, pushed INTEGER NOT NULL DEFAULT 0);",
        )
        .unwrap();
        db.execute("INSERT INTO meta VALUES ('schema_version', '6')", []).unwrap();
    }
    let store = open(dir.path());
    assert_eq!(store.meta("schema_version").unwrap().unwrap(), SCHEMA_VERSION.to_string());
    let local: String = store.read(|db| Ok(db.query_row("SELECT local FROM roots", [], |r| r.get(0))?)).unwrap();
    assert_eq!(local, "h1");
    assert!(store.write(|tx| { tx.summary(); Ok(()) }).is_ok());
}

#[test]
fn a_lock_has_one_holder_and_is_free_when_released() {
    let dir = tempfile::tempdir().unwrap();
    let locks = VaultLock::new(dir.path()).unwrap();
    let held = locks.try_acquire("sync").unwrap().expect("free");
    let again = VaultLock::new(dir.path()).unwrap();
    assert!(again.try_acquire("sync").unwrap().is_none());
    assert!(again.try_acquire("mirror").unwrap().is_some(), "kinds are independent");
    drop(held);
    assert!(again.try_acquire("sync").unwrap().is_some());
}

#[test]
fn another_process_writes_and_this_one_hears_of_it() {
    if let Ok(dir) = std::env::var("BUNKERLI_TEST_CHILD_DIR") {
        let store = open(std::path::Path::new(&dir));
        for i in 0..200 {
            store.write(|tx| {
                tx.table("photos", KeyRange::key(&format!("{i:04}")));
                tx.execute("INSERT OR REPLACE INTO vars (op, name, value) VALUES ('o', ?1, 'v')", [format!("n{i}")])?;
                Ok(())
            }).unwrap();
        }
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path());
    let (hits, cb) = counter();
    let _sub = store.subscribe(photos_dep(), cb);
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["another_process_writes_and_this_one_hears_of_it", "--exact", "--nocapture"])
        .env("BUNKERLI_TEST_CHILD_DIR", dir.path())
        .spawn()
        .unwrap();
    let started = Instant::now();
    let mut writes_while_polling = 0;
    loop {
        store.catch_up().unwrap();
        if store.write(|tx| {
            tx.execute("INSERT OR REPLACE INTO vars (op, name, value) VALUES ('mine', ?1, 'v')", [writes_while_polling.to_string()])?;
            Ok(())
        }).is_ok() {
            writes_while_polling += 1;
        }
        if child.try_wait().unwrap().is_some() {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "child hung");
        std::thread::sleep(Duration::from_millis(2));
    }
    store.catch_up().unwrap();
    assert_eq!(hits.load(Ordering::SeqCst), 200, "every commit of the other process was heard of, none lost");
    assert!(writes_while_polling > 0);
    let rows: i64 = store.read(|db| Ok(db.query_row("SELECT count(*) FROM vars WHERE op = 'o'", [], |r| r.get(0))?)).unwrap();
    assert_eq!(rows, 200);
}

#[test]
fn work_queued_before_scopes_goes_to_the_folder_its_changes_are_in() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store.sqlite3");
    {
        let store = open(dir.path());
        drop(store);
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch(
            "ALTER TABLE operations DROP COLUMN scope;
             UPDATE meta SET value = '7' WHERE key IN ('schema_version');
             UPDATE meta SET value = '7' WHERE key = 'min_writer';
             INSERT INTO operations (id, kind, spec, parent, user_level, priority, state, closed, created_at) VALUES
               ('batch', 'upload_batch', '{}', NULL, 1, 2, 'open', 0, 1),
               ('child', 'add_file', '{}', 'batch', 0, 2, 'finished', 1, 1),
               ('photo', 'add_file', '{}', NULL, 1, 2, 'open', 1, 1),
               ('loose', 'purge', '{}', NULL, 1, 2, 'open', 1, 1);
             INSERT INTO edits (op, step, root, target) VALUES
               ('child', 0, 'vault', '{\"t\":\"path\",\"v\":[\"Files\",\"Nextcloud\",\"a.pdf\"]}'),
               ('photo', 0, 'vault', '{\"t\":\"path\",\"v\":[\"Photos\",\"a.jpg\"]}');",
        )
        .unwrap();
    }
    let store = open(dir.path());
    let scope = |op: &str| -> Option<String> { store.read(|db| Ok(db.query_row("SELECT scope FROM operations WHERE id = ?1", [op], |r| r.get(0))?)).unwrap() };
    assert_eq!(scope("child").as_deref(), Some("Files"));
    assert_eq!(scope("batch").as_deref(), Some("Files"), "a batch takes its children's folder");
    assert_eq!(scope("photo").as_deref(), Some("Photos"));
    assert_eq!(scope("loose"), None, "claimed by the first app to lead");
}
