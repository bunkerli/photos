//! Merging of the settings every device shares (`SyncedVaultSettings`).

use bunkerli_app::synced_settings::AlbumSort;
use bunkerli_app::settings::SettingsValue;
use bunkerli_app::synced_settings::*;

fn stamped<T>(value: T, at: i64, by: &str) -> Stamped<T> {
    Stamped { value, at, by: by.into() }
}

#[test]
fn the_later_choice_wins_and_a_tie_goes_to_the_larger_device_id() {
    let a = SyncedVaultSettings { album_order: Some(stamped(AlbumOrder { sort: AlbumSort::Name, ascending: true }, 5, "a")), ..Default::default() };
    let b = SyncedVaultSettings { album_order: Some(stamped(AlbumOrder { sort: AlbumSort::Count, ascending: false }, 9, "b")), ..Default::default() };
    assert_eq!(a.merge(&b).album_order.unwrap().value.sort, AlbumSort::Count);
    assert_eq!(b.merge(&a).album_order.unwrap().value.sort, AlbumSort::Count);
    let tie_a = SyncedVaultSettings { album_order: Some(stamped(AlbumOrder { sort: AlbumSort::Name, ascending: true }, 5, "a")), ..Default::default() };
    let tie_b = SyncedVaultSettings { album_order: Some(stamped(AlbumOrder { sort: AlbumSort::Count, ascending: true }, 5, "b")), ..Default::default() };
    assert_eq!(tie_a.merge(&tie_b).album_order.unwrap().by, "b");
    assert_eq!(tie_b.merge(&tie_a).album_order.unwrap().by, "b");
}

#[test]
fn devices_changing_different_settings_keep_both_and_unknown_ones_survive_a_round_trip() {
    let a = SyncedVaultSettings { people_enabled: Some(stamped(true, 3, "a")), ..Default::default() };
    let b = SyncedVaultSettings { face_model: Some(stamped("x".to_string(), 4, "b")), ..Default::default() };
    let m = a.merge(&b);
    assert!(m.people_enabled.is_some() && m.face_model.is_some());
    let json = serde_json::json!({"futureThing": {"at": 7, "by": "z", "value": {"k": 1}}, "peopleMinimumAppearances": {"photos": {"at": 1, "by": "a", "value": 3}}});
    let parsed = SyncedVaultSettings::from_json(json.as_object().unwrap());
    assert_eq!(parsed.people_minimum_appearances["photos"].value, 3);
    assert_eq!(parsed.latest_at(), 7);
    let again = SyncedVaultSettings::from_json(parsed.to_json().as_object().unwrap());
    assert_eq!(again, parsed);
    assert!(again.unknown.contains_key("futureThing"));
}
