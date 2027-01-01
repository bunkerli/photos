//! Ported from the Flutter `photos/test/capture_time_test.dart`.

use bunkerli_photos::capture_time::*;

fn d(y: i32, mo: u32, da: u32, h: u32, mi: u32, s: u32) -> i64 {
    chrono::NaiveDate::from_ymd_opt(y, mo, da).unwrap().and_hms_opt(h, mi, s).unwrap().and_utc().timestamp_millis()
}


fn now() -> i64 {
    d(2026, 9, 22, 12, 0, 0)
}

#[test]
fn file_names_full_stamps_and_date_only() {
    assert_eq!(date_from_file_name("IMG_20240131_183005.jpg"), Some(d(2024, 1, 31, 18, 30, 5)));
    assert_eq!(date_from_file_name("PXL_20240131_183005123.jpg"), Some(d(2024, 1, 31, 18, 30, 5)));
    assert_eq!(date_from_file_name("Screenshot_2024-01-31-18-30-05.png"), Some(d(2024, 1, 31, 18, 30, 5)));
    assert_eq!(date_from_file_name("VID-20240131-183005.mp4"), Some(d(2024, 1, 31, 18, 30, 5)));
    assert_eq!(date_from_file_name("IMG-20240131-WA0001.jpg"), Some(d(2024, 1, 31, 12, 0, 0)));
    assert_eq!(date_from_file_name("IMG_0001.jpg"), None);
    assert_eq!(date_from_file_name("photo 1234567890123.jpg"), None);
    assert_eq!(date_from_file_name("IMG_20241341_183005.jpg"), None);
    assert_eq!(date_from_file_name("IMG_20240230_120000.jpg"), None);
}

#[test]
fn time_zones_read_offsets_and_skip_named_zones() {
    assert_eq!(offset_of_time_zone(Some("UTC+2")), Some(120));
    assert_eq!(offset_of_time_zone(Some("UTC-05:30")), Some(-330));
    assert_eq!(offset_of_time_zone(Some("+0100")), Some(60));
    assert_eq!(offset_of_time_zone(Some("Europe/Berlin")), None);
    assert_eq!(offset_of_time_zone(None), None);
    assert_eq!(offset_between(d(2026, 3, 1, 10, 0, 0), d(2026, 3, 1, 8, 0, 0)), Some(120));
    assert_eq!(offset_between(d(2026, 3, 1, 10, 7, 0), d(2026, 3, 1, 8, 0, 0)), None);
    assert_eq!(offset_between(d(2026, 3, 2, 10, 0, 0), d(2026, 3, 1, 8, 0, 0)), None);
}

#[test]
fn plausibility_rejects_the_placeholders_cameras_and_importers_write() {
    let n = Some(now());
    assert!(!is_plausible_capture_time(d(1970, 1, 1, 0, 0, 0), n));
    assert!(!is_plausible_capture_time(d(1904, 1, 1, 0, 0, 0), n));
    assert!(!is_plausible_capture_time(d(1850, 1, 1, 0, 0, 0), n));
    assert!(!is_plausible_capture_time(d(2030, 1, 1, 0, 0, 0), n));
    assert!(is_plausible_capture_time(d(1985, 6, 1, 0, 0, 0), n));
    assert!(is_plausible_capture_time(d(2026, 9, 23, 0, 0, 0), n));
}

#[test]
fn resolving_prefers_the_date_inside_the_file_then_immich_then_the_name() {
    let r = resolve_capture_time(&CaptureInputs {
        embedded: Some(d(2024, 5, 1, 9, 0, 0)), immich_local: Some(d(2024, 5, 1, 10, 0, 0)), immich_from_metadata: true,
        file_name: Some("IMG_20200101_000000.jpg"), now: Some(now()), ..Default::default()
    });
    assert_eq!((r.wall_ms, r.source), (d(2024, 5, 1, 9, 0, 0), DateSource::FileMetadata));

    let r = resolve_capture_time(&CaptureInputs {
        immich_local: Some(d(2026, 3, 1, 10, 0, 0)), immich_from_metadata: true, created_at: Some(d(2026, 3, 1, 8, 0, 0)), now: Some(now()), ..Default::default()
    });
    assert_eq!((r.source, r.wall_ms, r.offset_minutes), (DateSource::ImmichMetadata, d(2026, 3, 1, 10, 0, 0), Some(120)));

    let r = resolve_capture_time(&CaptureInputs {
        immich_local: Some(d(2025, 12, 31, 23, 30, 0)), immich_from_metadata: true, created_at: Some(d(2026, 1, 1, 4, 30, 0)), now: Some(now()), ..Default::default()
    });
    assert_eq!(r.wall_ms, d(2025, 12, 31, 23, 30, 0));

    let r = resolve_capture_time(&CaptureInputs {
        immich_local: Some(d(1970, 1, 1, 0, 0, 0)), immich_from_metadata: true, file_name: Some("PXL_20240131_183005123.jpg"),
        created_at: Some(d(1970, 1, 1, 0, 0, 0)), now: Some(now()), ..Default::default()
    });
    assert_eq!((r.source, r.wall_ms), (DateSource::FileName, d(2024, 1, 31, 18, 30, 5)));

    let r = resolve_capture_time(&CaptureInputs { immich_local: Some(d(2026, 9, 1, 0, 0, 0)), file_name: Some("IMG_20240131_183005.jpg"), now: Some(now()), ..Default::default() });
    assert_eq!(r.source, DateSource::FileName);
}

#[test]
fn resolving_falls_back_to_immich_file_times_then_created_then_modified_and_always_answers() {
    assert_eq!(resolve_capture_time(&CaptureInputs { immich_local: Some(d(2026, 9, 1, 0, 0, 0)), now: Some(now()), ..Default::default() }).source, DateSource::ImmichFileTime);
    let created = resolve_capture_time(&CaptureInputs { created_at: Some(d(2026, 9, 1, 10, 0, 0)), time_zone: Some("UTC+2"), now: Some(now()), ..Default::default() });
    assert_eq!((created.source, created.wall_ms), (DateSource::FileCreated, d(2026, 9, 1, 12, 0, 0)));
    let modified = resolve_capture_time(&CaptureInputs { modified: Some(d(2026, 9, 1, 10, 0, 0)), now: Some(now()), ..Default::default() });
    assert_eq!(modified.source, DateSource::FileModified);
    assert_eq!(resolve_capture_time(&CaptureInputs { now: Some(now()), ..Default::default() }).source, DateSource::FileModified);
}

#[test]
fn embedded_dates_exif_is_a_wall_clock_and_z_is_an_instant() {
    let e = parse_embedded_date(Some("2026:03:01 10:05:09"));
    assert_eq!((e.wall, e.instant), (Some(d(2026, 3, 1, 10, 5, 9)), None));
    assert_eq!(parse_embedded_date(Some("2026-03-01T10:05:09+0200")).wall, Some(d(2026, 3, 1, 10, 5, 9)));
    let u = parse_embedded_date(Some("2026-03-01T08:05:09Z"));
    assert_eq!((u.wall, u.instant), (None, Some(d(2026, 3, 1, 8, 5, 9))));
    assert_eq!(parse_embedded_date(None).wall, None);
    assert_eq!(parse_embedded_date(Some("yesterday")).wall, None);
    assert_eq!(parse_embedded_date(Some("2026:13:45 10:00:00")).wall, None);
}
