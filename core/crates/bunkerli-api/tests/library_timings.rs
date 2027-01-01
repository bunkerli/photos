//! Timings of what the Photos app reads from a large library, against a server that is already
//! running with a seeded account (`PHOTOS=15000 API_PORT=5191 scripts/test-server.sh`):
//! `TIMINGS_URL=http://127.0.0.1:5191 cargo test --release -p bunkerli-api --test library_timings -- --ignored --nocapture`

use std::time::Instant;

use bunkerli_api::{Credentials, GeoBoundsInfo, PhotosApp, Wait};

fn time<T>(what: &str, runs: usize, mut work: impl FnMut() -> T) -> T {
    let mut taken = Vec::new();
    let mut last = None;
    for _ in 0..runs {
        let start = Instant::now();
        last = Some(work());
        taken.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    taken.sort_by(f64::total_cmp);
    println!("{what:<44} median {:>8.2} ms   worst {:>8.2} ms", taken[runs / 2], taken[runs - 1]);
    last.unwrap()
}

#[test]
#[ignore]
fn library_timings() {
    let url = std::env::var("TIMINGS_URL").expect("TIMINGS_URL");
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().to_string_lossy().into_owned();
    let app = PhotosApp::sign_in(url, "demo".into(), "demo-password-1".into(), data.clone()).wait().unwrap();
    app.clone().refresh().wait().unwrap();
    let count = app.count();
    println!("{count} photos");

    let credentials: Credentials = app.core().credentials();
    drop(app);
    for _ in 0..3 {
        let app = PhotosApp::resume(credentials.clone(), data.clone()).wait().unwrap();
        time("first reload after opening", 1, || app.clone().reload().wait().unwrap());
    }

    let app = PhotosApp::resume(credentials, data).wait().unwrap();
    app.clone().reload().wait().unwrap();
    time("geo_located, first after a change", 1, || app.clone().geo_located().wait());
    let extent = time("geo_extent", 9, || app.clone().geo_extent().wait()).unwrap();
    time("unindexed_locations", 9, || app.clone().unindexed_locations().wait());
    let view = GeoBoundsInfo { ..extent };
    time("geo_clusters, whole extent", 9, || app.clone().geo_clusters(view, 3.0, 400).wait());
    time("geo_photos_in 60", 9, || app.clone().geo_photos_in(view, 60).wait());
    let all = time("window of everything", 9, || app.window(0, count));
    let keys: Vec<String> = all.into_iter().map(|p| p.key).collect();
    time("photo_by_key for each photo", 9, || keys.iter().filter(|k| app.photo_by_key((*k).clone()).is_some()).count());
    time("shown_keys", 9, || app.clone().shown_keys().wait());
    time("missing_keys of everything", 9, || app.clone().missing_keys(keys.clone()).wait());
    time("index_of, last photo", 9, || app.index_of(keys.last().unwrap().clone()));
    time("sync_status", 9, || app.core().sync_status());
    time("refresh, reading everything again", 9, || app.clone().refresh().wait().unwrap());
}
