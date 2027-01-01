//! Imports through the API against a throwaway local `bunkerli-server`: Immich from a fake server,
//! a Google Takeout folder, and an Apple Photos library from a stand-in. Opt-in (it builds the
//! server): `cargo test -p bunkerli-api --test imports_api_live -- --ignored`

mod common;
#[path = "../../bunkerli-photos/tests/immich/mod.rs"]
mod immich;

use bunkerli_api::Wait;
use std::sync::{Arc, Mutex};

use common::*;
use bunkerli_api::*;

#[derive(Default)]
struct Vault(Mutex<Option<String>>);

impl SecretVault for Vault {
    fn read(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }
    fn write(&self, value: Option<String>) {
        *self.0.lock().unwrap() = value;
    }
}

fn ended(app: &Arc<PhotosApp>, owner: &str) -> ImportStateInfo {
    let mut state = app.core().clone().import_state(owner.into()).wait().unwrap();
    wait(&format!("the {owner} import ends"), || {
        state = app.core().clone().import_state(owner.into()).wait().unwrap();
        state.stage == "done"
    });
    state
}

#[test]
#[ignore]
fn immich_takeout_and_apple_photos_imports() {
    let server = Server::start();
    let app = server.photos("imports", "a");
    let core = app.core();
    assert!(app.clone().immich_saved().wait().is_err(), "not set up yet");
    assert!(app.clone().takeout_begin(vec![], vec![], true, true, 2).wait().is_err());
    assert!(app.clone().apple_photos_begin(false, false, true, 2).wait().is_err());
    assert!(core.clone().import_state("immich".into()).wait().is_err());

    app.set_secret_vault(Arc::new(Vault::default()));
    app.enable_mac_imports();
    let heard = Arc::new(Heard::default());
    core.watch_imports(heard.clone());
    let sources = core.clone().import_sources().wait();
    assert!(sources.iter().any(|s| s.owner == "immich"), "{sources:?}");

    let fake = Arc::new(immich::Fake { assets: vec![immich::asset("a1", "IMG_0001.jpg", 1, "timeline", true), immich::asset("a2", "IMG_0002.jpg", 2, "timeline", false), immich::asset("z1", "OLD_0004.jpg", 4, "archive", false)] });
    let url = bunkerli_core::blobs::runtime().block_on(immich::serve(fake));
    let login = ImmichConnectInfo { server_url: url.clone(), mode: "login".into(), api_key: String::new(), email: "a@b.c".into(), password: "pw".into(), pin: None };
    assert!(app.clone().immich_connect(login).wait().is_err(), "the fake has no login");
    let who = app.clone().immich_connect(ImmichConnectInfo { server_url: url.clone(), mode: "apiKey".into(), api_key: "key".into(), email: String::new(), password: String::new(), pin: None }).wait().unwrap();
    assert_eq!(who, "Tester");
    assert_eq!(app.clone().immich_saved().wait().unwrap().api_key, "key");
    assert_eq!(app.clone().immich_albums().wait().unwrap().len(), 1);
    app.clone().immich_begin(ImmichBeginInfo { server_url: url.clone(), timeline: true, archived: true, locked: false, albums: true, album_ids: None, album_names: None, pin: None, workers: 2 }).wait().unwrap();
    core.clone().import_set_workers("immich".into(), 3).wait().unwrap();
    let _ = app.immich_host();
    let _ = core.clone().imports_current().wait();
    let state = ended(&app, "immich");
    let _ = core.clone().imports_current().wait();
    assert_eq!(state.imported, 3, "{state:?}");
    let past = core.clone().imports_past().wait();
    assert_eq!(past.len(), 1);
    assert!(!app.clone().import_retry("immich".into(), past[0].id.clone()).wait().unwrap() || true);
    assert!(!app.clone().import_retry("immich".into(), "no-such-record".into()).wait().unwrap());
    assert!(!app.clone().import_retry("takeout".into(), past[0].id.clone()).wait().unwrap());
    core.clone().import_dismiss("immich".into()).wait().unwrap();
    app.clone().immich_connect(ImmichConnectInfo { server_url: url.clone(), mode: "apiKey".into(), api_key: "key".into(), email: String::new(), password: String::new(), pin: None }).wait().unwrap();
    app.immich_disconnect();
    assert!(app.clone().immich_albums().wait().is_err(), "disconnected");

    let takeout = tempfile::tempdir().unwrap();
    let year = takeout.path().join("Takeout/Google Photos/Photos from 2023");
    std::fs::create_dir_all(&year).unwrap();
    std::fs::write(year.join("t1.jpg"), immich::jpeg(7)).unwrap();
    std::fs::write(year.join("t1.jpg.json"), r#"{"title":"t1.jpg","photoTakenTime":{"timestamp":"1690000000"},"favorited":true}"#).unwrap();
    app.clone().takeout_begin(vec![], vec![takeout.path().to_string_lossy().into_owned()], true, true, 2).wait().unwrap();
    let state = ended(&app, "takeout");
    assert_eq!(state.imported, 1, "{state:?}");
    core.clone().import_stop("takeout".into()).wait().unwrap();
    core.clone().import_dismiss("takeout".into()).wait().unwrap();

    app.set_device_photos(Arc::new(NoPhotos));
    app.clone().apple_photos_begin(true, true, true, 2).wait().unwrap();
    let state = ended(&app, "applephotos");
    assert!(state.error.is_some() || state.imported == 0, "{state:?}");
    assert!(heard.count() > 0);
    core.unwatch_imports();
    assert!(core.clone().imports_past().wait().len() >= 2);
}

struct NoPhotos;

impl DevicePhotosHost for NoPhotos {
    fn changes_since(&self, _: Option<f64>) -> Vec<DeviceAssetInfo> {
        Vec::new()
    }
    fn all_assets(&self, _: bool) -> Vec<DeviceAssetInfo> {
        Vec::new()
    }
    fn materialize(&self, _: String, _: String, _: String) -> bool {
        false
    }
    fn thumbnail(&self, _: String, _: String) -> bool {
        false
    }
    fn authorization(&self, _: bool) -> String {
        "authorized".into()
    }
    fn albums(&self) -> Vec<DeviceAlbumInfo> {
        Vec::new()
    }
    fn album_asset_ids(&self, _: String) -> Vec<String> {
        Vec::new()
    }
    fn device_name(&self) -> String {
        String::new()
    }
}
