//! How long Photos and Keep take to show their grid on a vault of many commits, through the real
//! server. Opt-in (the account is generated on first run, which takes minutes):
//! `cargo test --release -p bunkerli-bench --test load -- --ignored --test-threads 1 --nocapture`
//! Results: `core/target/bench/<name>.json`, one line per run in `history.jsonl`. The asserts are
//! on request counts, which are the same on every machine; times are reported, normalized by
//! `calibration_ms` so machines can be compared.

use bunkerli_api::Wait;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bunkerli_api::{LibraryListener, PhotosApp, TileSink};
use bunkerli_app::session::VaultSession;
use bunkerli_bench::history::{FILES_FOLDER, Writer};
use bunkerli_bench::{PASSWORD, Report, Running, SEED, USERNAME, timed, until};
use bunkerli_keep_api::KeepApp;

struct Quiet;

impl LibraryListener for Quiet {
    fn changed(&self) {}
}

#[derive(Default)]
struct Tiles {
    loaded: AtomicUsize,
    failed: AtomicUsize,
}

impl TileSink for Tiles {
    fn loaded(&self, _hash: String, _path: String) {
        self.loaded.fetch_add(1, Ordering::SeqCst);
    }
    fn deferred(&self) {}
    fn failed(&self, _hash: String, _message: String) {
        self.failed.fetch_add(1, Ordering::SeqCst);
    }
}

const SCREEN: u64 = 60;
const LIMIT: Duration = Duration::from_secs(300);

fn expected_photos(run: &Running) -> u64 {
    run.fixture.info["photos"].as_u64().unwrap()
}

/// Sign in, follow the server's head, read the grid's first screen, then load its thumbnails:
/// what `PhotosModel.vaultOpened` does on a device that has never seen the vault.
#[test]
#[ignore]
fn photos_first_open() {
    let run = Running::start();
    let mut report = Report::new("photos_first_open");
    report.note("account", run.fixture.info.clone());
    let dir = run.device_dir("photos");
    let started = Instant::now();
    let (app, took, traffic) = timed(&run.proxy, || PhotosApp::sign_in(run.url(), USERNAME.into(), PASSWORD.into(), dir).wait().unwrap());
    report.phase("sign in and open", took, Some(traffic));
    let (_, took, traffic) = timed(&run.proxy, || app.clone().reload().wait().unwrap());
    report.phase("first read (nothing yet)", took, Some(traffic));
    let (_, took, traffic) = timed(&run.proxy, || app.clone().refresh().wait().unwrap());
    assert!(traffic.requests() <= 20, "the first sync takes a handful of requests: {}", traffic.requests());
    report.phase("refresh (first sync)", took, Some(traffic));
    let (window, took, traffic) = timed(&run.proxy, || (app.count(), app.window(0, SCREEN)));
    report.phase("grid window", took, Some(traffic));
    report.note("grid populated ms", started.elapsed().as_secs_f64() * 1000.0);
    assert_eq!(window.0, expected_photos(&run), "every photo is in the grid");
    assert_eq!(window.1.len() as u64, SCREEN);

    let tiles = Arc::new(Tiles::default());
    let (_, took, traffic) = timed(&run.proxy, || {
        let tickets: Vec<_> = (0..SCREEN).map(|i| app.request_thumbnail(i, true, tiles.clone())).collect();
        until(LIMIT, "the first screen's thumbnails", || tiles.loaded.load(Ordering::SeqCst) + tiles.failed.load(Ordering::SeqCst) == SCREEN as usize);
        drop(tickets);
    });
    assert!(traffic.route("GET /vault/*/blob/*").count <= 2 * SCREEN, "a thumbnail is at most two reads");
    report.phase("first screen of thumbnails", took, Some(traffic));
    report.note("thumbnails shown ms", started.elapsed().as_secs_f64() * 1000.0);
    assert_eq!(tiles.failed.load(Ordering::SeqCst), 0);
    report.finish();
    app.core().vault.close();
}

/// Opens a device that already synced, from its remembered credentials, and reads the grid in the
/// order `VaultLifecycle.open` and `PhotosModel.vaultOpened` do. Nothing on that path waits on the
/// server; requests counted in a phase come from background jobs started by the reload.
#[test]
#[ignore]
fn photos_reopen() {
    use bunkerli_api::GridKind;
    let run = Running::start();
    let mut report = Report::new("photos_reopen");
    report.note("account", run.fixture.info.clone());
    let dir = run.device_dir("photos");
    let credentials = {
        let app = PhotosApp::sign_in(run.url(), USERNAME.into(), PASSWORD.into(), dir.clone()).wait().unwrap();
        app.clone().refresh().wait().unwrap();
        let c = app.core().credentials();
        app.core().vault.close();
        c
    };
    let started = Instant::now();
    let (app, took, traffic) = timed(&run.proxy, || PhotosApp::resume(credentials, dir).wait().unwrap());
    report.phase("resume", took, Some(traffic));
    let (_, took, traffic) = timed(&run.proxy, || {
        let core = app.core();
        let _ = (core.credentials(), core.device_settings());
        for g in [GridKind::Timeline, GridKind::Trips, GridKind::People, GridKind::Albums] {
            app.grid_zoom(g);
        }
        let _ = (app.libraries(), app.current_library(), app.album_sort(), app.album_layout());
        app.watch(Arc::new(Quiet));
    });
    report.phase("main-thread reads before reload", took, Some(traffic));
    let (_, took, traffic) = timed(&run.proxy, || app.clone().reload().wait().unwrap());
    report.phase("reload", took, Some(traffic));
    let (window, took, traffic) = timed(&run.proxy, || (app.count(), app.albums(), app.window(0, SCREEN)));
    report.phase("absorb and grid window", took, Some(traffic));
    report.note("grid populated ms", started.elapsed().as_secs_f64() * 1000.0);
    assert_eq!(window.0, expected_photos(&run));
    let (_, took, traffic) = timed(&run.proxy, || {
        app.watch_photo_search(Arc::new(Quiet));
        app.core().start_jobs();
    });
    report.phase("main-thread calls after absorb", took, Some(traffic));
    let (_, took, traffic) = timed(&run.proxy, || app.clone().photo_search().wait());
    report.phase("photo_search (detached)", took, Some(traffic));
    report.finish();
    app.core().vault.close();
}

/// Sign in, follow the server's head and show the top of `Files`: Keep's first open.
#[test]
#[ignore]
fn keep_first_open() {
    let run = Running::start();
    let mut report = Report::new("keep_first_open");
    report.note("account", run.fixture.info.clone());
    let dir = run.device_dir("keep");
    let started = Instant::now();
    let (app, took, traffic) = timed(&run.proxy, || KeepApp::sign_in(run.url(), USERNAME.into(), PASSWORD.into(), dir).wait().unwrap());
    report.phase("sign in and open", took, Some(traffic));
    let (_, took, traffic) = timed(&run.proxy, || app.clone().refresh().wait().unwrap());
    assert!(traffic.requests() <= 20, "the first sync takes a handful of requests: {}", traffic.requests());
    report.phase("refresh (first sync)", took, Some(traffic));
    let (rows, took, traffic) = timed(&run.proxy, || {
        let folder = app.clone().open_folder(app.root(), Arc::new(Quiet)).wait().unwrap();
        until(LIMIT, "the folder's rows", || folder.count() > 0);
        (folder.count(), folder.window(0, SCREEN), folder)
    });
    report.phase("open Files", took, Some(traffic));
    report.note("grid populated ms", started.elapsed().as_secs_f64() * 1000.0);
    assert!(rows.0 > 0 && !rows.1.is_empty());
    report.note("rows", rows.0);
    report.finish();
    app.core().vault.close();
}

fn writer_session(run: &Running) -> VaultSession {
    VaultSession::sign_in(&run.server.url, USERNAME, PASSWORD, std::path::Path::new(&run.device_dir("writer"))).unwrap()
}

/// A device that is up to date sees another device's commits: one import of 3 photos, then 100
/// commits of everyday activity. Timed from the commits landing to the grid showing them, with the
/// app looking at once (`refresh`, as on coming to the foreground).
#[test]
#[ignore]
fn photos_remote_change() {
    let run = Running::start();
    let mut report = Report::new("photos_remote_change");
    let app = PhotosApp::sign_in(run.url(), USERNAME.into(), PASSWORD.into(), run.device_dir("photos")).wait().unwrap();
    app.clone().refresh().wait().unwrap();
    let before = app.count();
    assert_eq!(before, expected_photos(&run));
    std::thread::sleep(Duration::from_secs(1));
    run.proxy.take();
    let (_, took, traffic) = timed(&run.proxy, || app.clone().refresh().wait().unwrap());
    report.phase("refresh, nothing new", took, Some(traffic));

    let session = writer_session(&run);
    let mut writer = Writer::new(&session, SEED + 1, Some(run.fixture.clock_ms())).unwrap();
    let keys = writer.import_photos(3).unwrap();
    let (_, took, traffic) = timed(&run.proxy, || {
        app.clone().refresh().wait().unwrap();
        until(LIMIT, "the new photos", || app.count() == before + 3);
        app.window(0, SCREEN)
    });
    assert!(traffic.requests() <= 25, "one commit is a few requests: {}", traffic.requests());
    report.phase("1 commit behind (3 photos)", took, Some(traffic));
    let newest = app.window(0, 3);
    assert!(newest.iter().all(|p| p.record_key.as_ref().is_some_and(|k| keys.contains(k))), "the new photos are first");

    let photos_before = writer.totals.photos;
    // The app's own pass every 5 s would take some of the commits in before the measured refresh.
    app.core().vault.sync.stop();
    for _ in 0..100 {
        writer.random_step().unwrap();
    }
    let expected = app.count() + (writer.totals.photos - photos_before) as u64;
    let (_, took, traffic) = timed(&run.proxy, || {
        app.clone().refresh().wait().unwrap();
        until(LIMIT, "100 commits' photos", || app.count() == expected);
        app.window(0, SCREEN)
    });
    // The nodes a page of commits changes are read ahead a level at a time before stepping through
    // it: 8 requests in all (2026-11-10), where reading each commit on its own took about 465.
    assert!(traffic.requests() <= 100, "100 commits take at most a request each: {} ({:?})", traffic.requests(), traffic.0.iter().map(|(k, r)| (k, r.count)).collect::<Vec<_>>());
    report.phase("100 commits behind", took, Some(traffic));
    report.finish();
    app.core().vault.close();
}

/// The same for Keep, with `Files` open: one upload of 2 files to it, then 100 commits.
#[test]
#[ignore]
fn keep_remote_change() {
    let run = Running::start();
    let mut report = Report::new("keep_remote_change");
    let app = KeepApp::sign_in(run.url(), USERNAME.into(), PASSWORD.into(), run.device_dir("keep")).wait().unwrap();
    app.clone().refresh().wait().unwrap();
    let folder = app.clone().open_folder(app.root(), Arc::new(Quiet)).wait().unwrap();
    until(LIMIT, "the folder's rows", || folder.count() > 0);
    std::thread::sleep(Duration::from_secs(1));
    let (_, took, traffic) = timed(&run.proxy, || app.clone().refresh().wait().unwrap());
    report.phase("refresh, nothing new", took, Some(traffic));

    let session = writer_session(&run);
    let mut writer = Writer::new(&session, SEED + 2, Some(run.fixture.clock_ms())).unwrap();
    let before = folder.count();
    writer.add_files(2, Some(vec![FILES_FOLDER.to_string()])).unwrap();
    let (_, took, traffic) = timed(&run.proxy, || {
        app.clone().refresh().wait().unwrap();
        until(LIMIT, "the new files", || folder.count() == before + 2);
        folder.window(0, SCREEN)
    });
    assert!(traffic.requests() <= 10, "one commit is a few requests: {}", traffic.requests());
    report.phase("1 commit behind (2 files)", took, Some(traffic));

    // The app's own pass every 5 s would take some of the commits in before the measured refresh.
    app.core().vault.sync.stop();
    for _ in 0..99 {
        writer.random_step().unwrap();
    }
    // The 99 steps may add or delete files in this folder too, so the last file is looked for by name.
    let last = writer.add_files(1, Some(vec![FILES_FOLDER.to_string()])).unwrap().remove(0).pop().unwrap();
    let (_, took, traffic) = timed(&run.proxy, || {
        app.clone().refresh().wait().unwrap();
        until(LIMIT, "the last file", || folder.position_of(last.clone()).is_some());
        folder.window(0, SCREEN)
    });
    // As in photos_remote_change: the page's changed nodes are read ahead in a few batched requests.
    assert!(traffic.requests() <= 100, "100 commits take at most a request each: {} ({:?})", traffic.requests(), traffic.0.iter().map(|(k, r)| (k, r.count)).collect::<Vec<_>>());
    report.phase("100 commits behind", took, Some(traffic));
    report.finish();
    app.core().vault.close();
}

/// The server's answers on a log of many commits: the calls every sync pass makes (head, heads),
/// history pages near and far, the ordered commit list, and appending a commit. The first call
/// of each is on a server that has not read the log yet.
#[test]
#[ignore]
fn server_serve() {
    use bunkerli_client::{Client, ReqwestHttp};
    let run = Running::start();
    let mut report = Report::new("server_serve");
    let session = VaultSession::sign_in(&run.url(), USERNAME, PASSWORD, std::path::Path::new(&run.device_dir("server"))).unwrap();
    let client = Client::new(&run.url(), Arc::new(ReqwestHttp::new().unwrap()));
    client.set_token(session.token());
    let vault = session.vault_id.clone();
    let commits = run.fixture.info["commits"].as_u64().unwrap();
    const REPEATS: usize = 50;
    let mut measure = |name: &str, call: &dyn Fn()| {
        let (_, took, traffic) = timed(&run.proxy, call);
        report.phase(&format!("{name}, first"), took, Some(traffic));
        let (_, took, traffic) = timed(&run.proxy, || (0..REPEATS).for_each(|_| call()));
        report.phase(&format!("{name} × {REPEATS}"), took, Some(traffic));
    };
    fn block<T>(f: impl std::future::Future<Output = T>) -> T {
        bunkerli_core::blobs::runtime().block_on(f)
    }
    measure("GET heads", &|| block(async { client.get_heads(&vault).await.map(|_| ()) }).unwrap());
    measure("GET head", &|| block(async { client.get_head(&vault).await.map(|_| ()) }).unwrap());
    measure("GET history (newest 100)", &|| block(async { client.history(&vault, 0, 100).await.map(|_| ()) }).unwrap());
    measure("GET history (middle 100)", &|| block(async { client.history(&vault, commits / 2, 100).await.map(|_| ()) }).unwrap());
    measure("GET commits (oldest 500)", &|| block(async { client.commits_after(&vault, 0, 500).await.map(|_| ()) }).unwrap());
    measure("GET commits (newest 500)", &|| block(async { client.commits_after(&vault, commits.saturating_sub(500), 500).await.map(|_| ()) }).unwrap());

    // Blob reads, as the grid's thumbnails make them: one at a time, then a screenful at once.
    let roots: Vec<String> = block(client.history(&vault, 0, 100)).unwrap().commits.into_iter().map(|c| c.root_hash).collect();
    let http = reqwest::Client::new();
    let token = session.token().unwrap();
    let get = |hash: String| {
        let request = http.get(format!("{}/vault/{vault}/blob/{hash}", run.url())).bearer_auth(&token);
        async move { assert!(request.send().await.unwrap().bytes().await.is_ok()) }
    };
    let (_, took, traffic) = timed(&run.proxy, || block(async { for h in &roots { get(h.clone()).await } }));
    report.phase(&format!("{} blob reads, one at a time", roots.len()), took, Some(traffic));
    let (_, took, traffic) = timed(&run.proxy, || {
        block(async {
            let mut all = tokio::task::JoinSet::new();
            for h in &roots {
                all.spawn(get(h.clone()));
            }
            all.join_all().await;
        })
    });
    report.phase(&format!("{} blob reads, all at once", roots.len()), took, Some(traffic));

    let writer_session =VaultSession::sign_in(&run.url(), USERNAME, PASSWORD, std::path::Path::new(&run.device_dir("writer"))).unwrap();
    let mut writer = Writer::new(&writer_session, SEED + 3, Some(run.fixture.clock_ms())).unwrap();
    writer.import_photos(1).unwrap();
    let (_, took, traffic) = timed(&run.proxy, || {
        for _ in 0..20 {
            writer.toggle_favourites(1).unwrap();
        }
    });
    report.phase("20 commits (favourites)", took, Some(traffic));
    report.finish();
}
