//! Backing up a device's photo library against a throwaway local `bunkerli-server`, with a library
//! in memory standing in for PhotoKit. Opt-in (it builds the server):
//! `cargo test -p bunkerli-api --test device_backup_api_live -- --ignored`

mod common;

use std::sync::{Arc, Mutex};

use common::*;
use bunkerli_api::*;

struct Library {
    dir: std::path::PathBuf,
    assets: Mutex<Vec<DeviceAssetInfo>>,
    auth: Mutex<String>,
}

fn asset(n: u32, video: bool, live: bool, edited: bool) -> DeviceAssetInfo {
    DeviceAssetInfo {
        id: format!("asset-{n}"),
        file_name: if video { format!("VID_{n}.MOV") } else { format!("IMG_{n}.JPG") },
        created_seconds: 1_700_000_000.0 + n as f64 * 3600.0,
        is_video: video,
        is_live_photo: live,
        favorite: n % 2 == 0,
        latitude: Some(43.65),
        longitude: Some(-79.38),
        duration_seconds: video.then_some(2.0),
        hidden: n == 5,
        edited_file_name: edited.then(|| format!("IMG_{n}_edited.JPG")),
    }
}

impl DevicePhotosHost for Library {
    fn changes_since(&self, cursor_seconds: Option<f64>) -> Vec<DeviceAssetInfo> {
        self.assets.lock().unwrap().iter().filter(|a| cursor_seconds.is_none_or(|c| a.created_seconds >= c) && !a.hidden).cloned().collect()
    }

    fn all_assets(&self, include_hidden: bool) -> Vec<DeviceAssetInfo> {
        self.assets.lock().unwrap().iter().filter(|a| include_hidden || !a.hidden).cloned().collect()
    }

    fn materialize(&self, id: String, destination: String, resource: String) -> bool {
        let n: u32 = id.trim_start_matches("asset-").parse().unwrap();
        if n == 9 || n == 11 {
            return false;
        }
        match resource.as_str() {
            "liveClip" | "original" if self.assets.lock().unwrap().iter().any(|a| a.id == id && a.is_video) || resource == "liveClip" => {
                std::fs::write(&destination, [b"\0\0\0\x18ftypqt  ".as_slice(), &vec![n as u8; 2000]].concat()).is_ok()
            }
            _ => {
                let made = jpeg(&self.dir, &format!("{id}-{resource}.jpg"), (n * 20 + if resource == "edited" { 7 } else { 0 }) as u8);
                std::fs::copy(made, destination).is_ok()
            }
        }
    }

    fn thumbnail(&self, id: String, destination: String) -> bool {
        if id == "asset-9" {
            return false;
        }
        let made = jpeg(&self.dir, &format!("{id}-thumb.jpg"), 99);
        std::fs::copy(made, destination).is_ok()
    }

    fn authorization(&self, _ask: bool) -> String {
        self.auth.lock().unwrap().clone()
    }

    fn albums(&self) -> Vec<DeviceAlbumInfo> {
        vec![DeviceAlbumInfo { id: "album-1".into(), title: "Holiday".into() }]
    }

    fn album_asset_ids(&self, _id: String) -> Vec<String> {
        vec!["asset-1".into(), "asset-2".into()]
    }

    fn device_name(&self) -> String {
        "Test iPhone".into()
    }
}

#[test]
#[ignore]
fn the_device_library_is_backed_up_and_offered_for_clean_up() {
    let server = Server::start();
    let app = server.photos("backup", "a");
    let dir = tempfile::tempdir().unwrap();
    let library = Arc::new(Library {
        dir: dir.path().to_path_buf(),
        assets: Mutex::new(vec![asset(1, false, false, false), asset(2, false, true, false), asset(3, true, false, false), asset(4, false, false, true), asset(5, false, false, false), asset(9, false, false, false), asset(11, false, false, false)]),
        auth: Mutex::new("authorized".into()),
    });
    app.clone().start_device_backup(library.clone(), "authorized".into()).wait();
    let before = app.clone().device_backup().wait();
    assert!(!before.enabled && before.status == "off" && before.auth == "authorized");
    let heard = Arc::new(Heard::default());
    app.watch_device_backup(heard.clone());
    app.core().start_jobs();
    app.clone().set_device_backup(true, "authorized".into()).wait().unwrap();
    app.clone().check_device_backup().wait();
    // The counts are the latest pass's: a pass that retries assets 9 and 11, which cannot be read,
    // may already have started, so what was backed up is read from the vault.
    wait("the backed-up photos show", || {
        app.clone().reload().wait().unwrap();
        app.count() >= 4
    });
    let state = wait_until("the pass to finish", || app.clone().device_backup().wait(), |b| b.status != "syncing" && b.found > 0);
    assert!(state.enabled && state.failed >= 1, "asset 9 cannot be read: {state:?}");
    assert!(heard.count() > 0);

    let shown = app.count();
    library.assets.lock().unwrap().push(asset(10, false, false, false));
    app.device_library_changed();
    wait("the new photo is backed up", || {
        app.clone().reload().wait().unwrap();
        app.count() > shown
    });

    let keys: Vec<String> = app.window(0, 20).iter().map(|p| p.key.clone()).collect();
    let (sink, rx) = Sink::new();
    let mut answers = Vec::new();
    for key in &keys {
        app.request_browse_thumbnail(key.clone(), true, sink.clone());
        answers.push(answer(&rx));
        app.request_thumbnail_for_key(key.clone(), sink.clone());
        answers.push(answer(&rx));
    }
    assert!(answers.iter().any(|a| matches!(a, Tile::Loaded(hash, _) if hash == "device:asset-11")), "a photo still on the device is drawn from it: {answers:?}");
    assert!(answers.contains(&Tile::Failed(String::new(), "this photo has no thumbnail yet".into())), "{answers:?}");
    app.request_browse_thumbnail("missing".into(), true, sink.clone());
    assert_eq!(answer(&rx), Tile::Failed(String::new(), "this photo is not known".into()));
    assert!(app.clone().device_assets_for(keys).wait().is_empty(), "deleting from the device is offered on the iPhone only");

    app.set_ask_to_clean_up(true).unwrap();
    assert!(app.clone().device_backup().wait().ask_to_clean_up);
    let _ = app.clone().find_clean_up_assets().wait();
    app.clone().mark_clean_up_dismissed().wait().unwrap();
    app.clone().dismiss_backup_conflicts().wait();

    *library.auth.lock().unwrap() = "denied".into();
    app.clone().set_device_access("denied".into()).wait();
    wait("backup needs permission", || app.clone().device_backup().wait().status == "needsPermission");
    for auth in ["limited", "notDetermined", "unavailable", "authorized"] {
        *library.auth.lock().unwrap() = auth.into();
        app.clone().set_device_access(auth.into()).wait();
        assert_eq!(app.clone().device_backup().wait().auth, auth);
    }
    app.set_device_photos(library.clone());
    app.clone().set_device_backup(false, "authorized".into()).wait().unwrap();
    assert_eq!(app.clone().device_backup().wait().status, "off");
    app.unwatch_device_backup();
}
