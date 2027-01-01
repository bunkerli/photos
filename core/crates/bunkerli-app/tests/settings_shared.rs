use bunkerli_app::settings::{LocalDeviceSettings, SettingsFile};

#[test]
fn two_apps_on_one_settings_file_see_and_keep_each_others_changes() {
    let dir = std::env::temp_dir().join(format!("bunkerli-settings-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings.json");
    let photos = SettingsFile::load(&path, LocalDeviceSettings::default());
    let keep = SettingsFile::load(&path, LocalDeviceSettings::default());

    photos.update(|s| LocalDeviceSettings { upload_only_on_wifi: !s.upload_only_on_wifi, ..s.clone() }).unwrap();
    assert!(keep.reload());
    assert_eq!(keep.value().upload_only_on_wifi, photos.value().upload_only_on_wifi);
    assert!(!keep.reload());

    photos.update(|s| LocalDeviceSettings { conserve_on_battery: !s.conserve_on_battery, ..s.clone() }).unwrap();
    keep.update(|s| LocalDeviceSettings { warn_about_archives: !s.warn_about_archives, ..s.clone() }).unwrap();
    assert!(photos.reload());
    assert_eq!(photos.value(), keep.value());
    std::fs::remove_dir_all(dir).ok();
}
