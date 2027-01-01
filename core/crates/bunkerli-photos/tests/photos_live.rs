//! A vault seeded with photos, opened by a second sign-in: the grid's data and its thumbnails,
//! through the real backend. Opt-in: `cargo test -p bunkerli-app --test photos_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bunkerli_photos::library_view::{Library, ThumbnailStore};
use bunkerli_app::loader::{Loader, ThumbSink};
use bunkerli_photos::seed::{SeedOptions, seed};
use bunkerli_app::session::VaultSession;

struct Collect(Mutex<Vec<(String, Result<String, String>)>>);

impl ThumbSink for Collect {
    fn loaded(&self, hash: &str, path: &str) {
        self.0.lock().unwrap().push((hash.into(), Ok(path.into())));
    }
    fn failed(&self, hash: &str, message: &str) {
        self.0.lock().unwrap().push((hash.into(), Err(message.into())));
    }
}

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore]
fn a_seeded_vault_opens_with_its_photos_and_thumbnails_on_another_device() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let backend = runtime.block_on(backend::Backend::start());
    let dir_a = tempfile::tempdir().unwrap();
    let dir_b = tempfile::tempdir().unwrap();

    let owner = VaultSession::register(&backend.url, "grid-user", "a good password", None, dir_a.path()).unwrap();
    seed(&owner, &SeedOptions { count: 40, original_edge: 640, thumb_edge: 160, ..Default::default() }).unwrap();

    let wrong = VaultSession::sign_in(&backend.url, "grid-user", "not it", dir_b.path());
    assert!(wrong.is_err());
    let app = bunkerli_photos::projections::open_photos(VaultSession::sign_in(&backend.url, "grid-user", "a good password", dir_b.path()).unwrap()).unwrap();
    let device = app.session.clone();
    assert_eq!(device.vault_key, owner.vault_key);
    app.sync_now().unwrap();

    let library = Library::new(app.store.clone());
    assert!(library.reload().unwrap());
    assert!(!library.reload().unwrap(), "the same photos are not a change");
    assert_eq!(library.count(), 40);
    let first = library.window(0, 5);
    assert!(first.windows(2).all(|w| w[0].captured_ms > w[1].captured_ms), "newest first");
    assert!(first[0].favourite && first[0].thumb.is_some());

    let store = Arc::new(ThumbnailStore::new(device.engine(), dir_b.path().join("thumbs")));
    let loader = Loader::new(store.clone(), 4);
    let sink = Arc::new(Collect(Mutex::new(Vec::new())));
    let items = library.window(0, 40);
    let tickets: Vec<_> = items.iter().enumerate().map(|(i, p)| loader.request(p.thumb.as_ref().unwrap(), i as f64, sink.clone())).collect();
    wait("all thumbnails", || sink.0.lock().unwrap().len() == 40);
    let results = sink.0.lock().unwrap().clone();
    assert!(results.iter().all(|(_, r)| r.is_ok()), "{results:?}");
    for (_, path) in results.iter().map(|(h, r)| (h, r.clone().unwrap())) {
        let img = image::open(&path).unwrap();
        assert_eq!(img.width().max(img.height()), 160);
    }
    drop(tickets);

    // The original opens too.
    let (hash, name) = (items[3].original_hash.clone(), items[3].name.clone());
    assert!(bunkerli_photos::model::photo_id_of_original(&name).is_some(), "{name} is not named by id");
    let target = dir_b.path().join("original.jpg");
    device.engine().read_file_to(&hash, &target, &bunkerli_core::vault::Op::default()).unwrap();
    assert_eq!(image::open(&target).unwrap().width().max(1), 640);

    // A cancelled request is never answered.
    let late = Arc::new(Collect(Mutex::new(Vec::new())));
    let cold = Arc::new(ThumbnailStore::new(device.engine(), dir_b.path().join("cold")));
    let cold_loader = Loader::new(cold, 1);
    let tickets: Vec<_> = items.iter().map(|p| cold_loader.request(p.thumb.as_ref().unwrap(), 0.0, late.clone())).collect();
    for t in &tickets[5..] {
        t.cancel();
    }
    std::thread::sleep(Duration::from_secs(2));
    assert!(late.0.lock().unwrap().len() <= 10, "only the ones not cancelled (and a few already running) were answered: {}", late.0.lock().unwrap().len());
}
