//! Device backup through the real backend, with a stand-in for the device's photo library.
//! Opt-in: `cargo test -p bunkerli-app --test device_backup_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use bunkerli_app::jobs::{CancelToken, JobRun};
use bunkerli_photos::PHOTOS_FOLDER;
use bunkerli_photos::device_backup::*;
use bunkerli_photos::model::LibraryRef;
use bunkerli_app::session::VaultSession;
use bunkerli_app::settings::{LocalDeviceSettings, LocalVaultSettings, SettingsFile};

struct FakeLibrary {
    assets: Vec<(DeviceAsset, PathBuf)>,
}

impl DevicePhotoLibrary for FakeLibrary {
    fn changes_since(&self, cursor_seconds: Option<f64>) -> Vec<DeviceAsset> {
        self.assets.iter().map(|(a, _)| a.clone()).filter(|a| cursor_seconds.is_none_or(|c| a.created_seconds >= c)).collect()
    }

    fn all_assets(&self, _include_hidden: bool) -> Vec<DeviceAsset> {
        self.assets.iter().map(|(a, _)| a.clone()).collect()
    }

    fn materialize(&self, id: &str, destination: &str, resource: DeviceResource) -> bool {
        if resource != DeviceResource::Original {
            return false;
        }
        let Some((_, path)) = self.assets.iter().find(|(a, _)| a.id == id) else { return false };
        std::fs::copy(path, destination).is_ok()
    }
}

fn asset(id: &str, name: &str, created_seconds: f64) -> DeviceAsset {
    DeviceAsset {
        id: id.into(),
        file_name: name.into(),
        created_seconds,
        is_video: false,
        is_live_photo: false,
        favorite: id.ends_with('2'),
        latitude: None,
        longitude: None,
        duration_seconds: None,
        hidden: false,
        edited_file_name: None,
    }
}

#[test]
#[ignore]
fn a_pass_backs_up_new_device_photos_once() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "device-backup", "a good password", None, dir.path()).unwrap()).unwrap();
    let source = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../test-assets/kitchen-sink.jpg")).unwrap();
    let mut assets = Vec::new();
    for i in 1..=3 {
        let path = dir.path().join(format!("asset{i}.jpg"));
        let mut bytes = source.clone();
        bytes.extend(std::iter::repeat_n(0u8, i));
        std::fs::write(&path, bytes).unwrap();
        assets.push((asset(&format!("ASSET-{i}"), &format!("IMG_000{i}.JPG"), 1_700_000_000.0 + i as f64 * 60.0), path));
    }
    let ids: Vec<String> = assets.iter().map(|(a, _)| item_id_from_local_identifier(&a.id)).collect();
    runtime.block_on(async {
        app.create_folder(&[], PHOTOS_FOLDER).unwrap();
        app.sync.kick();
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();

        let local = SettingsFile::in_memory(LocalVaultSettings::default());
        let device = SettingsFile::in_memory(LocalDeviceSettings::default());
        let backup = DeviceBackupController::new(app.clone(), local.clone(), device, None, None);
        backup.library.set(Arc::new(FakeLibrary { assets }));
        backup.init(DeviceAuthStatus::Authorized);
        backup.set_enabled(true, DeviceAuthStatus::Authorized).await.unwrap();
        assert!(local.value().device_backup);
        assert!(backup.has_work());

        let run = JobRun::new(CancelToken::new(), Arc::new(|| true));
        backup.run_pass(&run).await.unwrap();
        let first = backup.snapshot();
        assert_eq!((first.found, first.imported, first.skipped, first.failed), (3, 3, 0, 0), "{:?}", first.error);
        assert!(!backup.has_work());

        let listed = app.listing_for(&LibraryRef::main().root).await.unwrap();
        let mut names: Vec<_> = listed.iter().filter(|i| !i.is_dir && !i.name.starts_with('.')).map(|i| (i.name.clone(), i.id.clone().unwrap_or_default())).collect();
        names.sort();
        let mut expected: Vec<_> = ids.iter().map(|id| (format!("{id}.JPG"), id.clone())).collect();
        expected.sort();
        assert_eq!(names, expected);

        app.sync.kick();
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();
        let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(app.session.dir.join("device_backup.json")).unwrap()).unwrap();
        assert_eq!(saved["cursorSeconds"].as_f64(), Some(1_700_000_180.0));

        backup.library_changed();
        assert!(backup.has_work());
        backup.run_pass(&run).await.unwrap();
        let second = backup.snapshot();
        assert_eq!((second.found, second.imported, second.skipped), (1, 0, 1), "the boundary photo is seen again and skipped");
        assert_eq!(backup.find_clean_up_assets().await.len(), 3, "every device photo is in the vault for good");
    });
}

#[test]
#[ignore]
fn a_photo_deleted_from_the_vault_is_not_backed_up_again() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "device-backup-deleted", "a good password", None, dir.path()).unwrap()).unwrap();
    let source = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../test-assets/kitchen-sink.jpg")).unwrap();
    let mut assets = Vec::new();
    for i in 1..=3 {
        let path = dir.path().join(format!("asset{i}.jpg"));
        let mut bytes = source.clone();
        bytes.extend(std::iter::repeat_n(0u8, i));
        std::fs::write(&path, bytes).unwrap();
        assets.push((asset(&format!("ASSET-{i}"), &format!("IMG_000{i}.JPG"), 1_700_000_000.0 + i as f64 * 60.0), path));
    }
    let ids: Vec<String> = assets.iter().map(|(a, _)| item_id_from_local_identifier(&a.id)).collect();
    runtime.block_on(async {
        let idle = || async {
            app.sync.kick();
            tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();
        };
        app.create_folder(&[], PHOTOS_FOLDER).unwrap();
        idle().await;

        let local = SettingsFile::in_memory(LocalVaultSettings::default());
        let device = SettingsFile::in_memory(LocalDeviceSettings::default());
        let backup = DeviceBackupController::new(app.clone(), local.clone(), device, None, None);
        backup.library.set(Arc::new(FakeLibrary { assets }));
        backup.init(DeviceAuthStatus::Authorized);
        backup.set_enabled(true, DeviceAuthStatus::Authorized).await.unwrap();
        let run = JobRun::new(CancelToken::new(), Arc::new(|| true));
        backup.run_pass(&run).await.unwrap();
        assert_eq!(backup.snapshot().imported, 3);
        idle().await;

        let (deleting, doomed_name) = (app.clone(), format!("{}.JPG", ids[1]));
        tokio::task::spawn_blocking(move || {
            let library = bunkerli_photos::library::PhotoLibrary::new(deleting, LibraryRef::main());
            library.reload().unwrap();
            let media = bunkerli_photos::media::PhotoMedia::new(library.clone());
            let sidecars = Arc::new(bunkerli_photos::sidecars::PhotoSidecars::new(library.clone()));
            let importer = Arc::new(bunkerli_photos::importer::LibraryImporter::new(library.clone()));
            let editor = bunkerli_photos::editor::PhotoEditor::new(library.clone(), sidecars, importer, media);
            let doomed = library.view().timeline.iter().find(|p| p.name() == doomed_name).unwrap().clone();
            editor.delete_photos(&[doomed]).unwrap();
        })
        .await
        .unwrap();
        idle().await;

        backup.set_enabled(false, DeviceAuthStatus::Authorized).await.unwrap();
        backup.set_enabled(true, DeviceAuthStatus::Authorized).await.unwrap();
        backup.run_pass(&run).await.unwrap();
        let again = backup.snapshot();
        assert_eq!((again.found, again.imported, again.skipped, again.failed), (3, 0, 3, 0), "{:?}", again.error);
        let listed = app.listing_for(&LibraryRef::main().root).await.unwrap();
        let mut names: Vec<_> = listed.iter().filter(|i| !i.is_dir && !i.name.starts_with('.')).map(|i| i.name.clone()).collect();
        names.sort();
        let mut expected = vec![format!("{}.JPG", ids[0]), format!("{}.JPG", ids[2])];
        expected.sort();
        assert_eq!(names, expected);
    });
}

#[test]
#[ignore]
fn a_backed_up_photo_moved_to_hidden_does_not_come_back_as_waiting() {
    use bunkerli_photos::editor::PhotoEditor;
    use bunkerli_photos::importer::LibraryImporter;
    use bunkerli_photos::library::PhotoLibrary;
    use bunkerli_photos::media::PhotoMedia;
    use bunkerli_photos::model::DEFAULT_HIDDEN_LIBRARY_NAME;
    use bunkerli_photos::sidecars::PhotoSidecars;

    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "backup-hide", "a good password", None, dir.path()).unwrap()).unwrap();
    let source = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../test-assets/kitchen-sink.jpg")).unwrap();
    let mut assets = Vec::new();
    for i in 1..=3 {
        let path = dir.path().join(format!("asset{i}.jpg"));
        let mut bytes = source.clone();
        bytes.extend(std::iter::repeat_n(0u8, i));
        std::fs::write(&path, bytes).unwrap();
        assets.push((asset(&format!("ASSET-{i}"), &format!("IMG_000{i}.JPG"), 1_700_000_000.0 + i as f64 * 60.0), path));
    }
    let newest = item_id_from_local_identifier("ASSET-3");
    let backup = runtime.block_on(async {
        app.create_folder(&[], PHOTOS_FOLDER).unwrap();
        app.sync.kick();
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();
        let local = SettingsFile::in_memory(LocalVaultSettings::default());
        let device = SettingsFile::in_memory(LocalDeviceSettings::default());
        let backup = DeviceBackupController::new(app.clone(), local, device, None, None);
        backup.library.set(Arc::new(FakeLibrary { assets }));
        backup.init(DeviceAuthStatus::Authorized);
        backup.set_enabled(true, DeviceAuthStatus::Authorized).await.unwrap();
        backup.run_pass(&JobRun::new(CancelToken::new(), Arc::new(|| true))).await.unwrap();
        app.sync.kick();
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();
        backup.refresh_overlay();
        backup
    });
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while !backup.overlay.item_ids().contains(&newest) {
        assert!(std::time::Instant::now() < deadline, "the boundary photo is never in the overlay");
        std::thread::sleep(Duration::from_millis(50));
    }

    let library = PhotoLibrary::new(app.clone(), LibraryRef::main());
    library.set_overlay(backup.overlay.clone());
    let media = PhotoMedia::new(library.clone());
    let importer = Arc::new(LibraryImporter::new(library.clone()));
    let editor = PhotoEditor::new(library.clone(), Arc::new(PhotoSidecars::new(library.clone())), importer, media);
    library.reload().unwrap();
    assert_eq!(library.view().timeline.len(), 3);
    let photo = library.photo_by_key(&newest).expect("the newest backed-up photo");
    assert!(!photo.is_pending());

    let hidden = LibraryRef::named(DEFAULT_HIDDEN_LIBRARY_NAME);
    assert_eq!(editor.move_to_library(&[photo], &hidden, vec![], &std::collections::BTreeSet::new()).unwrap().0.len(), 1);
    app.sync.kick();
    runtime.block_on(async { tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap() });
    library.reload().unwrap();
    assert!(library.photo_by_key(&newest).is_none(), "moved to Hidden, it is not shown as waiting to upload");
    assert_eq!(library.view().timeline.len(), 2);
}

#[test]
#[ignore]
fn backed_up_photos_are_offered_for_clean_up_where_the_device_does_that() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "clean-up", "a good password", None, dir.path()).unwrap()).unwrap();
    let source = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../test-assets/kitchen-sink.jpg")).unwrap();
    let mut assets = Vec::new();
    for i in 1..=6 {
        let path = dir.path().join(format!("asset{i}.jpg"));
        let mut bytes = source.clone();
        bytes.resize(20_000_000 + i, 0);
        std::fs::write(&path, bytes).unwrap();
        assets.push((asset(&format!("ASSET-{i}"), &format!("IMG_000{i}.JPG"), 1_700_000_000.0 + i as f64 * 60.0), path));
    }
    let settled = |app: &std::sync::Arc<bunkerli_app::vault::VaultApp>| {
        app.sync.kick();
        let app = app.clone();
        async move {
            tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();
            app.sync.remote_head_moved().await.unwrap();
            while app.sync_idle.is_sending() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    };
    runtime.block_on(async {
        app.create_folder(&[], PHOTOS_FOLDER).unwrap();
        settled(&app).await;
        let local = SettingsFile::in_memory(LocalVaultSettings::default());
        let device = SettingsFile::in_memory(LocalDeviceSettings::default());
        let backup = DeviceBackupController::new(app.clone(), local.clone(), device.clone(), None, None);
        let photos = vec![("unknown".to_string(), Some("nothing".to_string()))];
        assert!(backup.device_assets_for(&photos, |_| None).is_empty(), "nothing before backup is on");
        backup.offers_clean_up.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(backup.device_assets_for(&photos, |_| None).is_empty(), "nothing before backup is on");
        backup.library.set(Arc::new(FakeLibrary { assets: assets[..4].to_vec() }));
        backup.init(DeviceAuthStatus::Authorized);
        backup.set_enabled(true, DeviceAuthStatus::Authorized).await.unwrap();
        backup.set_ask_to_clean_up(true).unwrap();
        assert!(!backup.clean_up_due(), "nothing is backed up yet");

        let run = JobRun::new(CancelToken::new(), Arc::new(|| true));
        backup.run_pass(&run).await.unwrap();
        settled(&app).await;
        backup.run_pass(&run).await.unwrap();
        settled(&app).await;
        assert_eq!(backup.clean_up_assets().len(), 4);
        assert!(!backup.clean_up_due(), "80 MB is too little to ask about");

        backup.library.set(Arc::new(FakeLibrary { assets: assets.clone() }));
        backup.run_pass(&run).await.unwrap();
        settled(&app).await;
        backup.run_pass(&run).await.unwrap();
        settled(&app).await;
        assert_eq!(backup.clean_up_assets().len(), 6);
        assert!(backup.clean_up_due(), "120 MB is worth asking about");

        let ids: Vec<(String, Option<String>)> = assets.iter().map(|(a, _)| (format!("key-{}", a.id), Some(item_id_from_local_identifier(&a.id)))).collect();
        assert_eq!(backup.device_assets_for(&ids, |_| None).len(), 6);
        let by_sidecar = backup.device_assets_for(&[("k".into(), None)], |_| Some("ASSET-2".into()));
        assert_eq!(by_sidecar, vec![("k".to_string(), "ASSET-2".to_string())]);
        assert!(backup.device_assets_for(&[("k".into(), None)], |_| Some("GONE".into())).is_empty());

        backup.mark_clean_up_dismissed().unwrap();
        assert!(!backup.clean_up_due(), "not again within a day");
        device.update(|s| LocalDeviceSettings { clean_up_dismissed_at: 0, ..s.clone() }).unwrap();
        backup.set_ask_to_clean_up(false).unwrap();
        assert!(!backup.clean_up_due());
        backup.run_pass(&run).await.unwrap();
    });
}

/// Gives every asset the same picture; the ones named `missing` can't be read.
struct SamePicture {
    assets: Vec<DeviceAsset>,
    picture: PathBuf,
}

impl DevicePhotoLibrary for SamePicture {
    fn changes_since(&self, cursor_seconds: Option<f64>) -> Vec<DeviceAsset> {
        self.assets.iter().filter(|a| cursor_seconds.is_none_or(|c| a.created_seconds >= c)).cloned().collect()
    }

    fn all_assets(&self, _include_hidden: bool) -> Vec<DeviceAsset> {
        self.assets.clone()
    }

    fn materialize(&self, id: &str, destination: &str, resource: DeviceResource) -> bool {
        resource == DeviceResource::Original && !id.starts_with("missing") && std::fs::copy(&self.picture, destination).is_ok()
    }
}

#[test]
#[ignore]
fn saved_state_copies_and_unreadable_photos() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "device-backup-edges", "a good password", None, dir.path()).unwrap()).unwrap();
    let picture = dir.path().join("picture.jpg");
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../test-assets/kitchen-sink.jpg"), &picture).unwrap();
    let state = app.session.dir.join("device_backup.json");
    let controller = || DeviceBackupController::new(app.clone(), SettingsFile::in_memory(LocalVaultSettings::default()), SettingsFile::in_memory(LocalDeviceSettings::default()), None, None);
    runtime.block_on(async {
        app.create_folder(&[], PHOTOS_FOLDER).unwrap();
        app.sync.kick();
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();

        for broken in [true, false] {
            if broken {
                std::fs::write(&state, "not json").unwrap();
            } else {
                std::fs::remove_file(&state).unwrap();
                std::fs::create_dir_all(&state).unwrap();
            }
            let backup = controller();
            backup.init(DeviceAuthStatus::Authorized);
            backup.init(DeviceAuthStatus::Authorized);
            assert!(backup.snapshot().conflicts.is_empty(), "a state that can't be read is left alone");
            backup.dispose();
        }
        std::fs::remove_dir(&state).unwrap();
        std::fs::write(&state, serde_json::json!({"conflicts": [{"assetId": "A", "message": "kept", "at": 1}, {"assetId": "B"}], "cursorSeconds": 1e12}).to_string()).unwrap();
        let backup = controller();
        backup.init(DeviceAuthStatus::Authorized);
        assert_eq!(backup.snapshot().conflicts.len(), 1, "what was found before is read back");
        backup.dismiss_conflicts();
        assert!(backup.snapshot().conflicts.is_empty());

        let run = JobRun::new(CancelToken::new(), Arc::new(|| true));
        backup.run_pass(&run).await.unwrap();
        assert_eq!(backup.snapshot().found, 0, "off: no pass");
        backup.set_enabled(true, DeviceAuthStatus::Denied).await.unwrap();
        assert!(!backup.snapshot().enabled, "without access it stays off");
        backup.set_enabled(false, DeviceAuthStatus::Authorized).await.unwrap();
        backup.set_auth(DeviceAuthStatus::Authorized);
        backup.set_enabled(true, DeviceAuthStatus::Authorized).await.unwrap();
        assert!(backup.run_pass(&run).await.is_err(), "no device library handed over yet");
        assert!(backup.snapshot().error.is_some());

        let mut original = asset("ASSET-1", "IMG_0001.JPG", 1_700_000_000.0);
        (original.latitude, original.longitude) = (Some(10.0), Some(20.0));
        let first = vec![original];
        backup.library.set(Arc::new(SamePicture { assets: first.clone(), picture: picture.clone() }));
        backup.run_pass(&run).await.unwrap();
        assert_eq!(backup.snapshot().imported, 1);
        app.sync.kick();
        tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap();

        let mut assets = first;
        let mut copy = asset("ASSET-2", "IMG_0001.JPG", 1_700_000_000.0);
        (copy.favorite, copy.latitude, copy.longitude) = (false, Some(10.0), Some(20.0));
        assets.push(copy);
        let mut changed = asset("ASSET-3", "IMG_0001.JPG", 1_700_000_000.0);
        (changed.latitude, changed.longitude) = (Some(50.0), Some(60.0));
        assets.push(changed);
        for i in 0..26 {
            assets.push(asset(&format!("missing-{i}"), &format!("IMG_1{i:03}.JPG"), 1_700_000_100.0 + i as f64));
        }
        backup.library.set(Arc::new(SamePicture { assets, picture: picture.clone() }));
        bunkerli_core::power::set_conserve(true);
        let passed = backup.run_pass(&run).await;
        bunkerli_core::power::set_conserve(false);
        passed.unwrap();
        let s = backup.snapshot();
        assert_eq!((s.found, s.imported, s.skipped, s.failed), (29, 0, 2, 26), "the one already backed up and its copy are skipped: {s:?}");
        assert_eq!(s.conflicts.len(), 1, "the same picture with other details is reported: {s:?}");
        let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&state).unwrap()).unwrap();
        assert_eq!(saved["conflicts"].as_array().unwrap().len(), 1);
        assert!(saved["cursorSeconds"].as_f64().unwrap() <= 1_700_000_100.0, "kept before the first photo that failed");
        backup.dispose();
    });
}
