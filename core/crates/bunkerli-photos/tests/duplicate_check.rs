//! Ported from the Flutter `photos/test/duplicate_check_test.dart` (the comparison half; the Immich
//! ledger and device backup parts come with those importers).

use bunkerli_photos::duplicate_check::*;
use bunkerli_photos::model::LibraryRef;

const NOON: i64 = 1_714_564_800_000;

fn meta(captured: Option<i64>, from_metadata: bool) -> PhotoMetadata {
    PhotoMetadata { captured, captured_from_metadata: from_metadata, ..Default::default() }
}

#[test]
fn a_field_set_on_one_side_only_is_not_a_conflict() {
    let existing = meta(Some(NOON), true);
    let incoming = PhotoMetadata { latitude: Some(51.5), longitude: Some(-0.1), description: Some("Kew".into()), rating: Some(5), tags: vec!["garden".into()], ..Default::default() };
    assert!(conflicting_fields(&existing, &incoming).is_empty());
}

#[test]
fn capture_times_within_two_seconds_agree_and_further_apart_conflict_when_both_are_from_the_file() {
    assert!(conflicting_fields(&meta(Some(NOON), true), &meta(Some(NOON + 1000), true)).is_empty());
    assert_eq!(conflicting_fields(&meta(Some(NOON), true), &meta(Some(NOON + 3_600_000), true)), ["capture time"]);
}

#[test]
fn a_guessed_capture_time_never_conflicts() {
    let a = meta(Some(NOON), true);
    let b = meta(Some(NOON + 3 * 86_400_000), false);
    assert!(conflicting_fields(&a, &b).is_empty());
    assert!(conflicting_fields(&b, &a).is_empty());
}

#[test]
fn locations_must_be_about_the_same_place() {
    let at = |la, lo| PhotoMetadata { latitude: Some(la), longitude: Some(lo), ..Default::default() };
    let a = at(51.5007, -0.1246);
    assert!(conflicting_fields(&a, &at(51.5008, -0.1246)).is_empty());
    assert_eq!(conflicting_fields(&a, &at(48.8584, 2.2945)), ["location"]);
}

#[test]
fn descriptions_ratings_and_tags_conflict_only_when_both_are_set() {
    let a = PhotoMetadata { description: Some("Kew".into()), rating: Some(5), tags: vec!["garden".into(), "spring".into()], ..Default::default() };
    let same = PhotoMetadata { description: Some(" Kew ".into()), rating: Some(5), tags: vec!["spring".into(), "garden".into()], ..Default::default() };
    let other = PhotoMetadata { description: Some("Richmond".into()), rating: Some(3), tags: vec!["river".into()], ..Default::default() };
    assert!(conflicting_fields(&a, &same).is_empty());
    assert_eq!(conflicting_fields(&a, &other), ["description", "rating", "tags"]);
}

#[test]
fn a_conflict_says_what_differs() {
    let known = KnownPhoto::for_test(LibraryRef::main(), "IMG_1.jpg");
    assert_eq!(
        describe_conflict(&known, &["capture time".into(), "location".into()], "IMG_2.jpg"),
        "IMG_2.jpg is already in the vault as Photos/IMG_1.jpg, with different capture time and location."
    );
}

#[test]
fn only_the_hidden_library_is_hidden() {
    assert!(LibraryRef::named("Hidden").is_hidden());
    assert!(!LibraryRef::named("Archived").is_hidden());
    assert!(!LibraryRef::main().is_hidden());
}
