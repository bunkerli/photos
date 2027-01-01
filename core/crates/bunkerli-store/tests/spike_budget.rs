use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use bunkerli_store::{Dep, KeyRange, OpenOptions, Store};

fn percentile(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p) as usize]
}

/// Spike D budgets: a 60-row window read p50 < 2 ms; a commit in one handle reaches a
/// subscription in another within 50 ms. Run with `--ignored --nocapture` to see the numbers.
#[test]
#[ignore]
fn budgets() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store.sqlite3");
    let a = Store::open(&path, OpenOptions::default()).unwrap();
    a.write(|tx| {
        tx.execute_batch("CREATE TABLE photo (id INTEGER PRIMARY KEY, taken INTEGER NOT NULL, name TEXT NOT NULL, meta TEXT NOT NULL); CREATE INDEX photo_taken ON photo (taken DESC);")?;
        let mut insert = tx.prepare("INSERT INTO photo (taken, name, meta) VALUES (?1, ?2, ?3)")?;
        for i in 0..100_000i64 {
            insert.execute((i * 37 % 1_000_003, format!("IMG_{i:06}.jpg"), "{\"w\":4032,\"h\":3024,\"fav\":false,\"loc\":[52.1,4.3]}"))?;
        }
        Ok(())
    }).unwrap();

    let b = Store::open(&path, OpenOptions::default()).unwrap();
    let mut reads = Vec::new();
    for i in 0..500 {
        let start = Instant::now();
        let n = b.read(|db| {
            let mut stmt = db.prepare_cached("SELECT id, taken, name, meta FROM photo ORDER BY taken DESC LIMIT 60 OFFSET ?1")?;
            let rows = stmt.query_map([(i * 97) % 90_000], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(2)?)))?;
            Ok(rows.count())
        }).unwrap();
        assert_eq!(n, 60);
        reads.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    println!("window(60) read ms: p50 {:.3} p99 {:.3}", percentile(&mut reads.clone(), 0.5), percentile(&mut reads, 0.99));

    let heard = Arc::new(AtomicU64::new(0));
    let h = heard.clone();
    let epoch = Instant::now();
    let _sub = b.subscribe(vec![Dep::Table { table: "photo".into(), range: KeyRange::all() }], move || {
        h.store(epoch.elapsed().as_micros() as u64, Ordering::SeqCst);
    });
    let watcher = b.clone();
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let s = stop.clone();
    let thread = std::thread::spawn(move || {
        let mut last = watcher.data_version().unwrap_or(0);
        while !s.load(Ordering::SeqCst) {
            let now = watcher.data_version().unwrap_or(last);
            if now != last {
                last = now;
                watcher.catch_up().unwrap();
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    });
    let mut lags = Vec::new();
    for i in 0..100 {
        heard.store(0, Ordering::SeqCst);
        let sent = epoch.elapsed().as_micros() as u64;
        a.write(|tx| {
            tx.execute("INSERT INTO photo (taken, name, meta) VALUES (?1, 'new', '{}')", [2_000_000 + i])?;
            tx.table("photo", KeyRange::key("new"));
            Ok(())
        }).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while heard.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_micros(100));
        }
        lags.push((heard.load(Ordering::SeqCst).saturating_sub(sent)) as f64 / 1000.0);
    }
    stop.store(true, Ordering::SeqCst);
    thread.join().unwrap();
    let (p50, p99) = (percentile(&mut lags.clone(), 0.5), percentile(&mut lags, 0.99));
    println!("commit to other handle's subscription ms (1 ms data_version poll): p50 {p50:.2} p99 {p99:.2}");
}
