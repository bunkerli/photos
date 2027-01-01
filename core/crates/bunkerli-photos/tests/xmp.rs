//! Ported from the Flutter `photos/test/xmp_test.dart` (the writer and `withRating` groups) and the
//! XMP part of `geo_test.dart`.

use bunkerli_photos::xmp::*;

fn ms(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> i64 {
    chrono::NaiveDate::from_ymd_opt(y, mo, d).unwrap().and_hms_opt(h, mi, s).unwrap().and_utc().timestamp_millis()
}

#[test]
fn produces_well_formed_xmp_with_the_standard_properties() {
    let xml = build_xmp(&SidecarData {
        description: Some("A \"quoted\" <day> & more".into()),
        rating: Some(5),
        tags: vec!["Events/Party".into(), "Solo".into()],
        wall_ms: Some(ms(2026, 3, 1, 10, 5, 9)),
        offset_minutes: Some(120),
        latitude: Some(52.5),
        longitude: Some(-13.25),
        city: Some("Berlin".into()),
        country: Some("Germany".into()),
        make: Some("Apple".into()),
        model: Some("iPhone 15".into()),
        f_number: Some(1.8),
        focal_length: Some(6.86),
        iso: Some(64),
        exposure_time: Some("1/250".into()),
        orientation: Some(1),
        ..Default::default()
    });
    assert_eq!(element_text(&xml, "xmp:Rating").unwrap(), "5");
    assert_eq!(element_text(&xml, "xmp:CreateDate").unwrap(), "2026-03-01T10:05:09+02:00");
    assert_eq!(element_text(&xml, "exif:GPSLatitude").unwrap(), "52,30.0000N");
    assert_eq!(element_text(&xml, "exif:GPSLongitude").unwrap(), "13,15.0000W");
    assert_eq!(element_text(&xml, "exif:FNumber").unwrap(), "180/100");
    assert_eq!(element_text(&xml, "exif:ISOSpeedRatings").unwrap().trim(), "64");
    assert_eq!(element_text(&xml, "photoshop:City").unwrap(), "Berlin");
    assert_eq!(parse_xmp_summary(&xml).unwrap().tags, ["Party", "Solo"]);
    assert!(element_text(&xml, "lr:hierarchicalSubject").unwrap().contains("Events|Party"));
    assert!(element_text(&xml, "dc:description").unwrap().contains("A \"quoted\" <day> & more"));
}

#[test]
fn writes_dates_without_an_offset_when_unknown_and_z_for_utc() {
    assert_eq!(xmp_date(ms(2026, 3, 1, 10, 0, 0), None), "2026-03-01T10:00:00");
    assert_eq!(xmp_date(ms(2026, 3, 1, 10, 0, 0), Some(0)), "2026-03-01T10:00:00Z");
    assert_eq!(xmp_date(ms(2026, 3, 1, 10, 0, 0), Some(-330)), "2026-03-01T10:00:00-05:30");
}

#[test]
fn writes_gps_in_xmp_notation() {
    assert_eq!(xmp_coordinate(-33.8568, true), "33,51.4080S");
    assert_eq!(xmp_coordinate(151.2153, false), "151,12.9180E");
}

#[test]
fn reads_xmp_coordinates() {
    assert_eq!(parse_xmp_coordinate(Some("52,30.0000N")), Some(52.5));
    assert_eq!(parse_xmp_coordinate(Some("13,15.0000W")), Some(-13.25));
    assert!((parse_xmp_coordinate(Some("33,51.4080S")).unwrap() + 33.8568).abs() < 1e-6);
    assert_eq!(parse_xmp_coordinate(Some("bad")), None);
}

#[test]
fn keeps_people_as_mwg_face_regions() {
    let xml = build_xmp(&SidecarData {
        people: vec![
            XmpPerson { name: Some("Ana".into()), person_id: Some("p1".into()), center_x: 0.375, center_y: 0.375, width: 0.25, height: 0.25 },
            XmpPerson { center_x: 0.5, center_y: 0.5, width: 0.1, height: 0.2, ..Default::default() },
        ],
        regions_width: Some(4000),
        regions_height: Some(3000),
        ..Default::default()
    });
    assert_eq!(element_count(&xml, "mwg-rs:Area"), 2);
    assert_eq!(element_attr(&xml, "mwg-rs:Area", "stArea:x").unwrap(), "0.375");
    assert_eq!(element_attr(&xml, "mwg-rs:Area", "stArea:unit").unwrap(), "normalized");
    assert_eq!(element_attr(&xml, "mwg-rs:AppliedToDimensions", "stDim:w").unwrap(), "4000");
    assert_eq!(parse_xmp_summary(&xml).unwrap().people, ["Ana"]);
}

#[test]
fn drops_characters_xml_cannot_hold_and_survives_markup_in_text() {
    let xml = build_xmp(&SidecarData { description: Some("a\u{0}b\u{7}c".into()), raw_json: Some("{\"k\":\"</bunkerli:ImmichJson>\"}".into()), ..Default::default() });
    assert_eq!(parse_xmp_summary(&xml).unwrap().description.unwrap(), "abc");
    assert_eq!(element_text(&xml, "bunkerli:ImmichJson").unwrap(), "{\"k\":\"</bunkerli:ImmichJson>\"}");
}

#[test]
fn with_rating_replaces_an_existing_rating_leaving_everything_else_untouched() {
    let original = build_xmp(&SidecarData { description: Some("A day out".into()), rating: Some(3), ..Default::default() });
    let patched = with_rating(&original, Some(5)).unwrap();
    assert_eq!(element_text(&patched, "xmp:Rating").unwrap(), "5");
    assert_eq!(element_text(&patched, "dc:description").unwrap().trim(), "A day out");
    assert_eq!(element_text(&patched, "bunkerli:Source").unwrap(), "import");
}

#[test]
fn with_rating_adds_a_rating_where_there_was_none_and_null_removes_it() {
    let original = build_xmp(&SidecarData::default());
    assert_eq!(element_text(&with_rating(&original, Some(5)).unwrap(), "xmp:Rating").unwrap(), "5");
    let original = build_xmp(&SidecarData { rating: Some(4), ..Default::default() });
    assert_eq!(element_count(&with_rating(&original, None).unwrap(), "xmp:Rating"), 0);
}

#[test]
fn stack_and_rotation_rewrites_keep_the_rest() {
    let original = build_xmp(&SidecarData { description: Some("d".into()), stack_id: Some("old".into()), stack_primary: Some(true), ..Default::default() });
    let stacked = with_stack(&original, Some("s1"), false).unwrap();
    assert_eq!(element_text(&stacked, "GCamera:BurstID").unwrap(), "s1");
    assert_eq!(element_text(&stacked, "GCamera:BurstPrimary").unwrap(), "0");
    assert_eq!(element_count(&stacked, "GCamera:BurstID"), 1);
    assert_eq!(element_text(&stacked, "dc:description").unwrap().trim(), "d");
    let unstacked = with_stack(&stacked, None, false).unwrap();
    assert_eq!(element_count(&unstacked, "GCamera:BurstID"), 0);
    let turned = with_rotation(&unstacked, 3).unwrap();
    assert_eq!(element_text(&turned, "bunkerli:Rotation").unwrap(), "270");
    assert_eq!(element_count(&with_rotation(&turned, 0).unwrap(), "bunkerli:Rotation"), 0);
    let summary = parse_xmp_summary(&stacked).unwrap();
    assert_eq!(summary.stack_id.as_deref(), Some("s1"));
    assert!(!summary.stack_primary);
}

#[test]
fn with_missing_adds_only_what_the_sidecar_lacks() {
    let ours = build_xmp(&SidecarData { description: Some("Ours".into()), wall_ms: Some(ms(2024, 1, 2, 3, 4, 5)), source: "device".into(), ..Default::default() });
    let theirs = build_xmp(&SidecarData {
        description: Some("Theirs".into()),
        rating: Some(5),
        tags: vec!["Trip".into()],
        latitude: Some(48.85),
        longitude: Some(2.35),
        stack_id: Some("s1".into()),
        stack_primary: Some(true),
        immich_id: Some("a1".into()),
        source: "immich".into(),
        ..Default::default()
    });
    let merged = with_missing(&ours, &theirs).unwrap();
    let summary = parse_xmp_summary(&merged).unwrap();
    assert_eq!((summary.description.as_deref(), summary.rating, summary.tags.as_slice()), (Some("Ours"), Some(5), ["Trip".to_string()].as_slice()));
    assert_eq!((summary.latitude, summary.stack_id.as_deref(), summary.stack_primary), (Some(48.85), Some("s1"), true));
    assert_eq!((element_text(&merged, "bunkerli:Source").as_deref(), element_text(&merged, "bunkerli:ImmichId").as_deref()), (Some("device"), Some("a1")));
    assert_eq!(element_count(&merged, "xmp:CreateDate"), 1);
    assert!(with_missing(&merged, &theirs).is_none(), "nothing is left to add");
}
