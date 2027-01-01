//! Ported from the Flutter `photos/test/photo_model_test.dart` and `geo_test.dart`'s record part.

use std::collections::HashMap;

use bunkerli_app::listing::BrowserItem;
use bunkerli_photos::model::*;
use bunkerli_photos::record::*;
use bunkerli_photos::*;

fn utc(y: i32, mo: u32, d: u32, h: u32) -> i64 {
    chrono::NaiveDate::from_ymd_opt(y, mo, d).unwrap().and_hms_opt(h, 0, 0).unwrap().and_utc().timestamp_millis()
}

fn utc_hm(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> i64 {
    chrono::NaiveDate::from_ymd_opt(y, mo, d).unwrap().and_hms_opt(h, mi, 0).unwrap().and_utc().timestamp_millis()
}

fn id_of(name: &str) -> String {
    name.chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

fn item(name: &str, hash: Option<&str>, id: Option<&str>, dir: bool) -> BrowserItem {
    BrowserItem {
        name: name.into(), is_dir: dir, is_index: false, hash: hash.map(String::from), id: id.map(String::from), size_bytes: if dir { None } else { Some(10) },
        child_count: None, pending_status: None, pending_error: None, op_id: None, pending_inside: 0, modified: None, created: None,
    }
}

fn file(name: &str) -> BrowserItem {
    item(name, Some("aa"), Some(&id_of(name)), false)
}

fn file_with(name: &str, hash: &str, id: &str) -> BrowserItem {
    item(name, Some(hash), Some(id), false)
}

#[derive(Clone, Default)]
struct Thumb {
    name: String,
    id: Option<String>,
    captured: i64,
    favorite: bool,
    live: bool,
    has_meta: bool,
    wall_clock: bool,
    geo_checked: bool,
    location: Option<(f64, f64)>,
}

fn thumb(name: &str, captured: i64) -> Thumb {
    Thumb { name: name.into(), id: Some(id_of(name)), captured, ..Default::default() }
}

fn from_thumbs(originals: &[BrowserItem], thumbs: &[Thumb]) -> RecordIndex {
    let by_id: HashMap<&String, &Thumb> = thumbs.iter().filter_map(|t| t.id.as_ref().map(|i| (i, t))).collect();
    let mut records = HashMap::new();
    for original in originals {
        let Some(id) = &original.id else { continue };
        let Some(t) = by_id.get(id) else { continue };
        if original.is_dir {
            continue;
        }
        let located = t.location.is_some_and(|(la, lo)| (-90.0..=90.0).contains(&la) && (-180.0..=180.0).contains(&lo) && !(la == 0.0 && lo == 0.0));
        let flags = (if t.favorite { flag::FAVOURITE } else { 0 })
            | (if t.live { flag::LIVE } else { 0 })
            | (if t.has_meta { flag::XMP } else { 0 })
            | (if t.wall_clock { flag::WALL_CLOCK } else { 0 })
            | (if t.geo_checked || located { flag::GEO_CHECKED } else { 0 });
        records.insert(
            id.clone(),
            PhotoRecord {
                key: photo_record_key(t.captured, id),
                flags,
                thumb: Some("aa".into()),
                lat_e4: if located { t.location.map(|l| to_e4(l.0)) } else { None },
                lon_e4: if located { t.location.map(|l| to_e4(l.1)) } else { None },
                stack: None,
            },
        );
    }
    RecordIndex::new(records)
}

fn names(photos: &[Photo]) -> Vec<String> {
    photos.iter().map(|p| p.name().to_string()).collect()
}

#[test]
fn two_originals_with_one_name_each_get_their_own_thumbnail() {
    let originals = vec![file_with("IMG_1.jpg", "h1", "aaa"), file_with("IMG_1.jpg", "h2", "bbb")];
    let photos = build_photos(
        &originals,
        &from_thumbs(&originals, &[Thumb { id: Some("aaa".into()), ..thumb("IMG_1.jpg", utc(2020, 1, 1, 0)) }, Thumb { id: Some("bbb".into()), ..thumb("IMG_1.jpg", utc(2021, 1, 1, 0)) }]),
    );
    let by_hash: HashMap<_, _> = photos.iter().map(|p| (p.hash().unwrap().to_string(), p)).collect();
    assert_eq!(by_hash["h1"].captured_ms, Some(utc(2020, 1, 1, 0)));
    assert_eq!(by_hash["h2"].captured_ms, Some(utc(2021, 1, 1, 0)));
}

#[test]
fn a_record_with_an_id_is_not_matched_to_another_file_by_its_name() {
    let original = file_with("a.jpg", "aa", "other");
    let photo = photo_for(&original, &from_thumbs(&[original.clone()], &[Thumb { id: Some("x".into()), ..thumb("a.jpg", utc(2020, 1, 1, 0)) }]));
    assert!(photo.thumb.is_none());
}

#[test]
fn a_record_without_an_id_is_never_matched_by_name() {
    let original = file_with("a.jpg", "aa", "x");
    let photo = photo_for(&original, &from_thumbs(&[original.clone()], &[Thumb { id: None, ..thumb("a.jpg", utc(2020, 1, 1, 0)) }]));
    assert!(photo.record.is_none() && photo.thumb.is_none());
}

#[test]
fn an_album_entry_with_an_id_of_its_own_finds_its_originals() {
    let original = file_with("a.jpg", "h", "x");
    let mut records = from_thumbs(&[original.clone()], &[Thumb { id: Some("x".into()), ..thumb("a.jpg", utc(2020, 1, 1, 0)) }]);
    let library = build_photos(&[original], &records);
    records.learn(&library);
    let in_album = photo_for(&file_with("a.jpg", "h", "copy"), &records);
    assert_eq!(in_album.captured_ms, Some(utc(2020, 1, 1, 0)));
}

#[test]
fn keys_sort_newest_first_and_give_the_capture_time_back() {
    let older = photo_record_key(utc(2020, 1, 1, 0), "a");
    let newer = photo_record_key(utc(2026, 1, 1, 0), "b");
    assert!(newer < older);
    let record = PhotoRecord::new(&older);
    assert_eq!(record.id(), "a");
    assert_eq!(record.captured_ms(), utc(2020, 1, 1, 0));
}

#[test]
fn queued_edits_apply_as_the_core_will_apply_them() {
    let key = photo_record_key(utc(2026, 1, 1, 0), "x");
    let mut record = apply_record_op(None, &create_record_op(&PhotoRecord { flags: flag::XMP, ..PhotoRecord::new(&key) }, Some(&["Photos".into(), ".thumbs".into(), "x.thumb".into()])));
    assert!(record.as_ref().unwrap().thumb.is_none(), "filled in when committed");
    record = apply_record_op(record, &flag_op(&key, flag::FAVOURITE, true));
    record = apply_record_op(record, &set_field_op(&key, "loc", serde_json::Value::Null, serde_json::json!([436532, -793832])));
    let r = record.clone().unwrap();
    assert!(r.has(flag::FAVOURITE) && r.has(flag::XMP));
    assert_eq!(r.latitude(), Some(43.6532));
    assert!(apply_record_op(record, &delete_record_op(&key)).is_none());
}

#[test]
fn live_clip_names_are_the_photo_id_plus_the_clip_extension() {
    let name = live_name_for("abc123", ".mov");
    assert_eq!(name, "abc123.mov");
    assert_eq!(photo_id_of_live_clip(&name).as_deref(), Some("abc123"));
    assert_eq!(live_name_for("abc123", "mp4"), "abc123.mp4");
    assert_eq!(photo_id_of_live_clip("a.jpg"), None);
    assert_eq!(photo_id_of_live_clip(".mov"), None);
}

#[test]
fn media_kinds_tell_photos_from_videos_in_any_case() {
    assert!(is_image_file("a.JPG") && is_image_file("a.heic") && !is_image_file("a.mp4"));
    assert!(is_video_file("a.MOV"));
    assert!(!is_media_file("a.pdf") && !is_media_file("mp4") && !is_media_file("a."));
}

#[test]
fn a_photo_stays_in_the_month_it_was_taken_whatever_the_viewer_zone() {
    let originals = vec![file("nye.jpg"), file("day.jpg")];
    let photos = build_photos(
        &originals,
        &from_thumbs(
            &originals,
            &[Thumb { wall_clock: true, ..thumb("nye.jpg", utc_hm(2025, 12, 31, 23, 30)) }, Thumb { wall_clock: true, ..thumb("day.jpg", utc_hm(2026, 1, 1, 0, 30)) }],
        ),
    );
    assert_eq!(names(&photos), ["day.jpg", "nye.jpg"]);
    let titles: Vec<String> = group_by_month(&photos).into_iter().map(|g| g.title).collect();
    assert_eq!(titles, ["January 2026", "December 2025"]);
    assert_eq!(photos.last().unwrap().captured_wall(), Some(utc_hm(2025, 12, 31, 23, 30)));
}

#[test]
fn an_older_utc_instant_record_is_shown_on_this_device_clock() {
    let instant = utc(2026, 3, 1, 10);
    let originals = vec![file("old.jpg")];
    let photo = build_photos(&originals, &from_thumbs(&originals, &[thumb("old.jpg", instant)])).remove(0);
    assert!(!photo.wall_clock);
    assert_eq!(photo.captured_wall(), Some(wall_ms_of(instant, false)));
}

#[test]
fn the_sidecar_name_follows_the_photo_and_libraries_have_their_layout() {
    assert_eq!(meta_name_for("abc123"), "abc123.xmp");
    assert_eq!(album_details_name_for("Trip"), "Trip.json");
    assert_eq!(LibraryRef::main().meta(), ["Photos", ".meta"]);
    assert_eq!(LibraryRef::named("Hidden").album_details(), ["Photos", "Libraries", "Hidden", ".meta", ".albums"]);
    assert_eq!(LibraryRef::main().root, ["Photos"]);
    assert_eq!(LibraryRef::main().thumbs(), ["Photos", ".thumbs"]);
    let hidden = LibraryRef::named("Hidden");
    assert_eq!(hidden.root, ["Photos", "Libraries", "Hidden"]);
    assert_eq!(hidden.live(), ["Photos", "Libraries", "Hidden", ".live"]);
    assert_eq!(hidden.album_path("Trip"), ["Photos", "Libraries", "Hidden", "Albums", "Trip"]);
    assert_eq!(hidden, LibraryRef::named("Hidden"));
    assert_ne!(hidden, LibraryRef::main());
}

#[test]
fn build_photos_sorts_newest_first_with_undated_files_last_by_name() {
    let originals = vec![file("zzz.jpg"), file("old.jpg"), file("aaa.jpg"), file("new.mp4"), file("notes.txt")];
    let photos = build_photos(&originals, &from_thumbs(&originals, &[thumb("old.jpg", utc(2020, 1, 1, 0)), thumb("new.mp4", utc(2026, 1, 1, 0))]));
    assert_eq!(names(&photos), ["new.mp4", "old.jpg", "aaa.jpg", "zzz.jpg"]);
    assert!(photos[0].is_video());
}

#[test]
fn build_photos_reads_favorite_and_live_from_the_record() {
    let originals = vec![file("a.heic"), file("b.jpg")];
    let photos = build_photos(&originals, &from_thumbs(&originals, &[Thumb { favorite: true, live: true, ..thumb("a.heic", utc(2026, 1, 1, 0)) }, thumb("b.jpg", utc(2025, 1, 1, 0))]));
    assert!(photos[0].favorite && photos[0].live && !photos[1].favorite);
}

#[test]
fn build_photos_ignores_folders_and_thumbnails_of_files_that_are_gone() {
    let originals = vec![item("Albums", None, None, true), file("here.jpg")];
    let photos = build_photos(&originals, &from_thumbs(&originals, &[thumb("gone.jpg", utc(2020, 1, 1, 0))]));
    assert_eq!(names(&photos), ["here.jpg"]);
    assert!(photos[0].thumb.is_none());
}

#[test]
fn group_by_month_cuts_the_timeline_into_months_with_a_trailing_undated_group() {
    let originals = vec![file("a.jpg"), file("b.jpg"), file("c.jpg"), file("d.jpg")];
    let photos = build_photos(
        &originals,
        &from_thumbs(&originals, &[thumb("a.jpg", utc(2026, 3, 15, 12)), thumb("b.jpg", utc(2026, 3, 10, 12)), thumb("c.jpg", utc(2026, 1, 15, 12))]),
    );
    let groups = group_by_month(&photos);
    assert_eq!(groups.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), ["March 2026", "January 2026", "Undated"]);
    assert_eq!(groups.iter().map(|g| g.photos.len()).collect::<Vec<_>>(), [2, 1, 1]);
    assert!(group_by_month(&[]).is_empty());
}

#[test]
fn group_range_titles_follow_the_header_rules() {
    assert_eq!(group_range_title("March 2026", "March 2026"), "March 2026");
    assert_eq!(group_range_title("April 2026", "March 2026"), "April – March 2026");
    assert_eq!(group_range_title("January 2026", "January 2024"), "Jan 2026 – Jan 2024");
    assert_eq!(group_range_title("Undated", "March 2026"), "Undated");
    assert_eq!(group_range_title("April 2026", "Undated"), "April 2026");
}

#[test]
fn album_previews_keep_the_four_newest_photos_newest_first_and_count_all_media() {
    let mut items: Vec<BrowserItem> = (1..=6).map(|i| file(&format!("p{i}.jpg"))).collect();
    items.push(file("notes.txt"));
    let records = from_thumbs(&items, &(1..=6).map(|i| Thumb { wall_clock: true, ..thumb(&format!("p{i}.jpg"), utc(2026, i, 1, 0)) }).collect::<Vec<_>>());
    let preview = preview_album(&items, &records);
    assert_eq!(preview.count, 6);
    assert_eq!(names(&preview.covers), ["p6.jpg", "p5.jpg", "p4.jpg", "p3.jpg"]);
    assert_eq!(preview.newest(), Some(utc(2026, 6, 1, 0)));
    let empty = preview_album(&[], &RecordIndex::new(HashMap::new()));
    assert_eq!(empty.count, 0);
    assert!(empty.covers.is_empty() && empty.newest().is_none());
}

#[test]
fn sort_albums_orders_by_date_name_and_count_with_unread_albums_last() {
    let preview_of = |count: usize, newest: Option<i64>| AlbumPreview {
        count,
        covers: newest.map(|n| Photo { captured_ms: Some(n), wall_clock: true, ..Photo::bare(file("x.jpg")) }).into_iter().collect(),
    };
    let albums = vec![
        AlbumSummary { name: "Beach".into(), count: Some(3) },
        AlbumSummary { name: "alps".into(), count: Some(9) },
        AlbumSummary { name: "Cats".into(), count: Some(1) },
        AlbumSummary { name: "Unread".into(), count: None },
    ];
    let previews: HashMap<&str, AlbumPreview> = HashMap::from([
        ("Beach", preview_of(3, Some(utc(2026, 2, 1, 0)))),
        ("alps", preview_of(9, Some(utc(2026, 5, 1, 0)))),
        ("Cats", preview_of(1, Some(utc(2025, 12, 1, 0)))),
    ]);
    let names_for = |sort, ascending| -> Vec<String> { sort_albums(&albums, &|n| previews.get(n).cloned(), sort, ascending).into_iter().map(|a| a.name).collect() };
    assert_eq!(names_for(AlbumSort::LatestPhoto, false), ["alps", "Beach", "Cats", "Unread"]);
    assert_eq!(names_for(AlbumSort::LatestPhoto, true), ["Cats", "Beach", "alps", "Unread"]);
    assert_eq!(names_for(AlbumSort::Name, true), ["alps", "Beach", "Cats", "Unread"]);
    assert_eq!(names_for(AlbumSort::Name, false), ["Unread", "Cats", "Beach", "alps"]);
    assert_eq!(names_for(AlbumSort::Count, false), ["alps", "Beach", "Cats", "Unread"]);
    assert_eq!(names_for(AlbumSort::Count, true), ["Cats", "Beach", "alps", "Unread"]);
}

#[test]
fn originals_are_named_by_id_and_albums_sort_by_the_name_they_came_with() {
    let (a, b) = ("0123456789abcdef0123456789abcdef", "fedcba9876543210fedcba9876543210");
    assert_eq!(original_name_for(a, "IMG_1234.JPG"), format!("{a}.JPG"));
    assert_eq!(original_name_for(a, "noext"), a);
    assert_eq!(photo_id_of_original(&format!("{a}.JPG")), Some(a));
    assert_eq!(photo_id_of_original("IMG_1234.jpg"), None);

    let records = RecordIndex::new(HashMap::from([(a.to_string(), PhotoRecord::new(&photo_record_key(utc(2024, 1, 1, 12), a)))]));
    let entry = file_with(&format!("{a}.jpg"), "aa", "albumentry");
    assert_eq!(records.lookup(&entry).map(|r| r.id().to_string()), Some(a.to_string()), "an album entry finds its record by the id in its name");

    let photos = vec![Photo::bare(file_with(&format!("{a}.jpg"), "aa", a)), Photo::bare(file_with(&format!("{b}.jpg"), "bb", b))];
    let shown = HashMap::from([(a.to_string(), "zebra.jpg".to_string()), (b.to_string(), "apple.jpg".to_string())]);
    let sorted = sort_album_photos(&photos, AlbumPhotoSort::Name, true, &shown);
    assert_eq!(sorted.iter().map(|p| p.key()).collect::<Vec<_>>(), [b, a]);
}
