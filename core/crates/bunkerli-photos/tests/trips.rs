//! Ported from the Flutter `photos/test/{trips,gazetteer,trip_labels,trip_cells_projection}_test.dart`.

use std::sync::Arc;

use bunkerli_app::listing::BrowserItem;
use bunkerli_photos::gazetteer::Gazetteer;
use bunkerli_photos::model::*;
use bunkerli_photos::record::*;
use bunkerli_photos::trip_cells_projection::*;
use bunkerli_photos::trip_labels::*;
use bunkerli_photos::trips::*;
use bunkerli_photos::*;
use bunkerli_store::projections::{Changed, Projection, SourceChange, SourceItem};
use bunkerli_store::{OpenOptions, Store};
use serde_json::json;

const TORONTO: (f64, f64) = (43.65, -79.38);
const NIAGARA: (f64, f64) = (43.09, -79.08);
const PARIS: (f64, f64) = (48.85, 2.35);
const ROME: (f64, f64) = (41.9, 12.5);

fn d(y: i64, m: i64, day: i64) -> i64 {
    day_number(y, m, day)
}

fn stay_with(from: i64, to: i64, at: (f64, f64), every: i64, per_day: i64) -> Vec<TripPoint> {
    let mut out = Vec::new();
    let mut day = from;
    while day <= to {
        for i in 0..per_day {
            out.push(TripPoint { day, latitude: at.0 + i as f64 * 0.001, longitude: at.1 + i as f64 * 0.001 });
        }
        day += every;
    }
    out
}

fn stay(from: i64, to: i64, at: (f64, f64)) -> Vec<TripPoint> {
    stay_with(from, to, at, 1, 2)
}

fn build(points: impl IntoIterator<Item = TripPoint>) -> TripAggregate {
    let mut aggregate = TripAggregate::new();
    for p in points {
        aggregate.add(p);
    }
    aggregate
}

fn summary(result: &TripResult) -> Vec<String> {
    result
        .trips
        .iter()
        .map(|t| format!("{}-{}:{}:{}", t.first_day, t.last_day, t.photos, t.stops.iter().map(|s| s.cell.to_string()).collect::<Vec<_>>().join("/")))
        .collect()
}

fn cat(parts: Vec<Vec<TripPoint>>) -> Vec<TripPoint> {
    parts.into_iter().flatten().collect()
}

#[test]
fn day_numbers_and_quarters() {
    assert_eq!(day_number(1970, 1, 1), 0);
    assert_eq!(day_number(2024, 3, 1) - day_number(2024, 2, 1), 29);
    assert_eq!(quarter_of_day(d(2024, 3, 31)) + 1, quarter_of_day(d(2024, 4, 1)));
    assert_eq!(quarter_of_day(d(2024, 12, 31)) + 1, quarter_of_day(d(2025, 1, 1)));
    assert_eq!(quarter_start_day(quarter_of_day(d(2024, 5, 17))), d(2024, 4, 1));
}

#[test]
fn a_week_away_from_home_is_one_trip() {
    let result = build(cat(vec![stay(d(2024, 1, 1), d(2024, 2, 9), TORONTO), stay(d(2024, 2, 10), d(2024, 2, 16), PARIS), stay(d(2024, 2, 17), d(2024, 3, 31), TORONTO)])).derive();
    assert_eq!(result.trips.len(), 1);
    let trip = &result.trips[0];
    assert_eq!((trip.first_day, trip.last_day), (d(2024, 2, 10), d(2024, 2, 16)));
    assert_eq!(trip.days(), 7);
    assert_eq!(trip.photos, 14);
    assert_eq!(trip.stops.len(), 1);
    assert!((trip.stops[0].latitude - 48.85).abs() < 0.01);
    assert_eq!(result.homes.len(), 1);
    assert_eq!(result.homes[0].cell, trip_cell_of(43.65, -79.38));
}

#[test]
fn a_day_out_or_a_trip_that_stays_near_home_is_not_a_trip() {
    let result = build(cat(vec![stay(d(2024, 1, 1), d(2024, 3, 31), TORONTO), stay(d(2024, 2, 10), d(2024, 2, 10), PARIS), stay(d(2024, 3, 5), d(2024, 3, 6), NIAGARA)])).derive();
    assert!(result.trips.is_empty());
}

#[test]
fn stops_one_after_another_are_one_trip_with_several_stops() {
    let result = build(cat(vec![
        stay(d(2024, 1, 1), d(2024, 2, 9), TORONTO),
        stay(d(2024, 2, 10), d(2024, 2, 12), PARIS),
        stay(d(2024, 2, 13), d(2024, 2, 15), ROME),
        stay(d(2024, 2, 16), d(2024, 3, 31), TORONTO),
    ]))
    .derive();
    assert_eq!(result.trips.len(), 1);
    assert_eq!(result.trips[0].stops.len(), 2);
}

#[test]
fn a_short_stop_at_home_joins_two_legs_a_long_one_splits_them() {
    let legs = |home_days: i64| {
        cat(vec![
            stay(d(2024, 1, 1), d(2024, 2, 9), TORONTO),
            stay(d(2024, 2, 10), d(2024, 2, 12), PARIS),
            stay(d(2024, 2, 13), d(2024, 2, 12) + home_days, TORONTO),
            stay(d(2024, 2, 13) + home_days, d(2024, 2, 15) + home_days, PARIS),
            stay(d(2024, 2, 16) + home_days, d(2024, 3, 31), TORONTO),
        ])
    };
    assert_eq!(build(legs(2)).derive().trips.len(), 1);
    assert_eq!(build(legs(8)).derive().trips.len(), 2);
}

#[test]
fn trips_are_newest_first() {
    let result = build(cat(vec![
        stay_with(d(2024, 1, 1), d(2024, 12, 31), TORONTO, 2, 2),
        stay_with(d(2024, 2, 10), d(2024, 2, 14), PARIS, 1, 4),
        stay_with(d(2024, 9, 10), d(2024, 9, 14), ROME, 1, 4),
    ]))
    .derive();
    assert_eq!(result.trips.iter().map(|t| t.first_day).collect::<Vec<_>>(), vec![d(2024, 9, 10), d(2024, 2, 10)]);
}

#[test]
fn moving_house_changes_home_and_is_not_a_trip() {
    let result = build(cat(vec![
        stay_with(d(2023, 1, 1), d(2023, 12, 31), TORONTO, 2, 2),
        stay_with(d(2024, 1, 1), d(2024, 12, 31), PARIS, 2, 2),
        stay_with(d(2024, 6, 1), d(2024, 6, 6), ROME, 1, 4),
    ]))
    .derive();
    assert_eq!(result.homes.iter().map(|h| h.cell).collect::<Vec<_>>(), vec![trip_cell_of(43.65, -79.38), trip_cell_of(48.85, 2.35)]);
    assert_eq!(result.trips.len(), 1);
    assert_eq!(result.trips[0].first_day, d(2024, 6, 1));
}

#[test]
fn how_many_photos_a_day_has_does_not_change_the_trips() {
    let life = |per_day: i64| {
        cat(vec![
            stay_with(d(2024, 1, 1), d(2024, 2, 9), TORONTO, 1, per_day),
            stay_with(d(2024, 2, 10), d(2024, 2, 16), PARIS, 1, per_day),
            stay_with(d(2024, 2, 17), d(2024, 3, 31), TORONTO, 1, per_day),
        ])
    };
    let few = summary(&build(life(1)).derive());
    let many = summary(&build(life(40)).derive());
    assert_eq!(few.len(), 1);
    assert_eq!(many.len(), 1);
    assert_eq!(few[0].split(':').last(), many[0].split(':').last());
}

fn life() -> Vec<TripPoint> {
    cat(vec![
        stay_with(d(2022, 1, 1), d(2024, 12, 31), TORONTO, 2, 2),
        stay_with(d(2022, 7, 1), d(2022, 7, 9), PARIS, 1, 4),
        stay_with(d(2023, 3, 3), d(2023, 3, 12), ROME, 1, 4),
        stay_with(d(2024, 8, 1), d(2024, 8, 5), PARIS, 1, 4),
    ])
}

#[test]
fn adding_one_photo_does_not_walk_the_library_again() {
    let mut aggregate = build(life());
    aggregate.derive();
    let full = aggregate.days_walked;
    assert!(full > 1000);
    aggregate.add(TripPoint { day: d(2023, 5, 15), latitude: 43.65, longitude: -79.38 });
    aggregate.derive();
    assert!(aggregate.days_walked - full < 400);
    let again = aggregate.days_walked;
    aggregate.derive();
    assert_eq!(aggregate.days_walked, again);
}

#[test]
fn folding_in_changes_gives_what_a_rebuild_gives() {
    let extra = cat(vec![
        stay_with(d(2023, 10, 5), d(2023, 10, 12), ROME, 1, 4),
        vec![TripPoint { day: d(2022, 7, 10), latitude: PARIS.0, longitude: PARIS.1 }],
        stay_with(d(2025, 2, 1), d(2025, 2, 8), PARIS, 1, 4),
    ]);
    let mut incremental = build(life());
    incremental.derive();
    for p in &extra {
        incremental.add(*p);
        incremental.derive();
    }
    let rebuilt = build(cat(vec![life(), extra])).derive();
    let folded = incremental.derive();
    assert_eq!(summary(&folded), summary(&rebuilt));
    assert_eq!(folded.homes.len(), rebuilt.homes.len());
}

#[test]
fn taking_photos_back_gives_what_never_adding_them_gives() {
    let trip = stay_with(d(2023, 10, 5), d(2023, 10, 12), ROME, 1, 4);
    let mut aggregate = build(cat(vec![life(), trip.clone()]));
    aggregate.derive();
    assert_eq!(aggregate.derive().trips.len(), 4);
    for p in trip {
        aggregate.remove(p);
    }
    assert_eq!(summary(&aggregate.derive()), summary(&build(life()).derive()));
}

#[test]
fn a_saved_aggregate_carries_on_without_walking() {
    let mut aggregate = build(life());
    let before = summary(&aggregate.derive());
    let saved = serde_json::to_string(&aggregate.to_json()).unwrap();
    let mut restored = TripAggregate::from_json(&serde_json::from_str(&saved).unwrap());
    assert_eq!(summary(&restored.derive()), before);
    assert_eq!(restored.days_walked, 0);
    restored.add(TripPoint { day: d(2024, 11, 1), latitude: ROME.0, longitude: ROME.1 });
    restored.derive();
    assert!(restored.days_walked < 400);
}

#[test]
fn to_json_includes_pending_changes() {
    let mut aggregate = build(life());
    aggregate.derive();
    aggregate.add(TripPoint { day: d(2023, 10, 5), latitude: ROME.0, longitude: ROME.1 });
    aggregate.add(TripPoint { day: d(2023, 10, 6), latitude: ROME.0, longitude: ROME.1 });
    let mut restored = TripAggregate::from_json(&aggregate.to_json());
    assert_eq!(summary(&restored.derive()), summary(&aggregate.derive()));
}

// gazetteer_test.dart

fn gazetteer() -> &'static Gazetteer {
    Gazetteer::bundled()
}

#[test]
fn names_well_known_places() {
    let g = gazetteer();
    assert_eq!(g.nearest(35.0116, 135.7681).unwrap().label(false), "Kyoto, Japan");
    assert_eq!(g.nearest(45.5152, -122.6784).unwrap().label(true), "Portland, Oregon, United States");
    assert_eq!(g.nearest(-33.8688, 151.2093).unwrap().city, "Sydney");
    assert_eq!(g.nearest(47.3769, 8.5417).unwrap().city, "Zürich");
}

#[test]
fn a_point_beside_a_big_city_is_named_for_it_not_its_suburb() {
    assert_eq!(gazetteer().nearest(40.7484, -73.9857).unwrap().city, "New York City");
}

#[test]
fn nothing_within_range_is_none() {
    assert!(gazetteer().nearest(-45.0, -140.0).is_none());
}

#[test]
fn longitude_wraps_at_the_antimeridian() {
    let place = gazetteer().nearest(-16.43, -179.9).unwrap();
    assert_eq!(place.city, "Labasa");
    assert!(place.distance_km < Gazetteer::MAX_DISTANCE_KM);
}

#[test]
fn rejects_a_file_that_is_not_a_gazetteer() {
    assert!(Gazetteer::parse(b"[package]\nname = \"bunkerli\"\n".to_vec()).is_err());
}

// trip_labels_test.dart

fn trip(stops: &[(f64, f64)], home: (f64, f64)) -> Trip {
    Trip {
        first_day: d(2024, 2, 10),
        last_day: d(2024, 2, 16),
        photos: 10,
        home_cell: trip_cell_of(home.0, home.1),
        qualifies: true,
        stops: stops
            .iter()
            .enumerate()
            .map(|(i, s)| TripStop { cell: trip_cell_of(s.0, s.1), latitude: s.0, longitude: s.1, first_day: d(2024, 2, 10) + i as i64, last_day: d(2024, 2, 10) + i as i64, photos: 2 })
            .collect(),
    }
}

#[test]
fn dates_read_as_a_range() {
    assert_eq!(trip_dates_label(d(2024, 2, 10), d(2024, 2, 16)), "Feb 10–16, 2024");
    assert_eq!(trip_dates_label(d(2024, 2, 28), d(2024, 3, 3)), "Feb 28 – Mar 3, 2024");
    assert_eq!(trip_dates_label(d(2023, 12, 28), d(2024, 1, 3)), "Dec 28, 2023 – Jan 3, 2024");
    assert_eq!(trip_dates_label(d(2024, 2, 10), d(2024, 2, 10)), "Feb 10, 2024");
}

#[test]
fn civil_dates_round_trip() {
    for day in [-800_000, -1, 0, 1, 19_000, 20_000, 2_000_000] {
        let (y, m, dd) = civil_from_day(day);
        assert_eq!(day_number(y, m, dd), day);
    }
}

#[test]
fn titles() {
    let g = Some(gazetteer());
    assert_eq!(trip_title(&trip(&[PARIS], TORONTO), g), "Paris, France");
    assert_eq!(trip_title(&trip(&[(45.5, -73.57)], TORONTO), g), "Montréal");
    assert_eq!(trip_title(&trip(&[PARIS, (43.3, 5.37)], TORONTO), g), "Paris → Marseille, France");
    assert_eq!(trip_title(&trip(&[PARIS, ROME], TORONTO), g), "Paris, France → Rome, Italy");
    assert_eq!(trip_title(&trip(&[PARIS], TORONTO), None), "Trip");
    assert_eq!(trip_title(&trip(&[(-45.0, -140.0)], TORONTO), g), "Trip");
}

fn library(times: &[i64], undated: bool) -> Vec<Arc<Photo>> {
    let item = |name: &str, id: &str| BrowserItem {
        name: name.into(), is_dir: false, is_index: false, hash: Some(format!("h{id}")), id: Some(id.into()), size_bytes: Some(10),
        child_count: None, pending_status: None, pending_error: None, op_id: None, pending_inside: 0, modified: None, created: None,
    };
    let mut originals: Vec<BrowserItem> = (0..times.len()).map(|i| item(&format!("p{i}.jpg"), &format!("p{i}"))).collect();
    if undated {
        originals.push(item("none.jpg", "none"));
    }
    let records = times
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let id = format!("p{i}");
            let record = PhotoRecord { key: photo_record_key(*t, &id), flags: flag::WALL_CLOCK | flag::GEO_CHECKED, thumb: Some("aa".into()), lat_e4: Some(488500), lon_e4: Some(23500), stack: None };
            (id, record)
        })
        .collect();
    build_photos(&originals, &RecordIndex::new(records)).into_iter().map(Arc::new).collect()
}

fn utc(y: i32, m: u32, day: u32) -> i64 {
    chrono::NaiveDate::from_ymd_opt(y, m, day).unwrap().and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp_millis()
}

fn day_of(p: &Photo) -> i64 {
    p.captured_wall().unwrap().div_euclid(86_400_000)
}

#[test]
fn a_trips_photos_are_the_ones_on_its_days_in_a_newest_first_library() {
    let photos = library(&(1..=28).map(|dd| utc(2024, 2, dd)).collect::<Vec<_>>(), true);
    let first = photos.iter().find(|p| p.name() == "p9.jpg").unwrap();
    let last = photos.iter().find(|p| p.name() == "p15.jpg").unwrap();
    let t = trip(&[PARIS], TORONTO);
    let fitted = Trip { first_day: day_of(first), last_day: day_of(last), photos: 7, ..t };
    let inside = photos_of_trip(&photos, &fitted);
    let mut names: Vec<String> = inside.iter().map(|p| p.name().to_string()).collect();
    names.sort();
    let mut expected: Vec<String> = (9..=15).map(|i| format!("p{i}.jpg")).collect();
    expected.sort();
    assert_eq!(names, expected);
    assert!(inside.iter().all(|p| (fitted.first_day..=fitted.last_day).contains(&day_of(p))));
    let cover = trip_cover(&photos, &fitted).unwrap();
    assert!(names.contains(&cover.name().to_string()));
}

#[test]
fn a_trips_photos_are_none_when_nothing_was_taken_on_its_days() {
    let photos = library(&[utc(2020, 1, 1)], true);
    assert!(photos_of_trip(&photos, &trip(&[PARIS], TORONTO)).is_empty());
    assert!(trip_cover(&photos, &trip(&[PARIS], TORONTO)).is_none());
}

#[test]
fn rows_from_the_projection_become_trips() {
    let home = trip_cell_of(43.65, -79.38);
    let away = trip_cell_of(48.85, 2.35);
    let rows: Vec<[i64; 5]> = (d(2024, 1, 1)..=d(2024, 3, 31))
        .map(|day| if (d(2024, 2, 10)..=d(2024, 2, 16)).contains(&day) { [day, away, 4, 488500 * 4, 23500 * 4] } else { [day, home, 2, 436500 * 2, -793800 * 2] })
        .collect();
    let result = derive_trip_rows(&rows);
    assert_eq!(result.trips.len(), 1);
    assert_eq!(result.trips[0].first_day, d(2024, 2, 10));
    assert_eq!(result.trips[0].photos, 28);
}

// trip_cells_projection_test.dart

fn record(id: &str, wall: i64, loc: Option<[i64; 2]>, lib: &str, flags: i64) -> SourceItem {
    let mut r = json!({"key": photo_record_key(wall, id), "flags": flags});
    if let Some(loc) = loc {
        r["loc"] = json!(loc);
    }
    SourceItem::Record { index: vec![lib.into(), INDEX_NAME.into()], record: r }
}

fn located(id: &str, wall: i64, loc: [i64; 2]) -> SourceItem {
    record(id, wall, Some(loc), PHOTOS_FOLDER, flag::WALL_CLOCK)
}

fn change(old: Option<&SourceItem>, now: Option<&SourceItem>) -> SourceChange {
    serde_json::from_value(json!({"old": old.map(|i| serde_json::to_value(i).unwrap()), "new": now.map(|i| serde_json::to_value(i).unwrap())})).unwrap()
}

struct Fixture {
    _dir: tempfile::TempDir,
    store: Store,
}

impl Fixture {
    fn new() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("s.db"), OpenOptions::default()).unwrap();
        store.write(|db| TripCells.create(db)).unwrap();
        Fixture { _dir: dir, store }
    }

    fn apply(&self, old: Option<&SourceItem>, now: Option<&SourceItem>) -> Changed {
        let c = change(old, now);
        self.store
            .write(|db| {
                let mut out = Changed::default();
                TripCells.apply(db, &c, &mut out)?;
                Ok(out)
            })
            .unwrap()
    }

    fn rows(&self) -> Vec<[i64; 5]> {
        self.store
            .read(|db| {
                let mut stmt = db.prepare(&format!("SELECT day, cell, n, lat_e4, lon_e4 FROM {TRIP_CELLS_TABLE} ORDER BY key"))?;
                let rows = stmt.query_map([], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?]))?.collect::<Result<Vec<_>, _>>()?;
                Ok(rows)
            })
            .unwrap()
    }
}

#[test]
fn a_located_photo_adds_to_its_day_and_cell_and_takes_back_out() {
    let f = Fixture::new();
    let at = chrono::NaiveDate::from_ymd_opt(2024, 2, 10).unwrap().and_hms_opt(14, 0, 0).unwrap().and_utc().timestamp_millis();
    let a = located("a", at, [486000, 23000]);
    let b = located("b", at + 3_600_000, [486100, 23100]);
    f.apply(None, Some(&a));
    f.apply(None, Some(&b));
    assert_eq!(f.rows(), vec![[d(2024, 2, 10), trip_cell_of(48.6, 2.3), 2, 972100, 46100]]);
    f.apply(Some(&b), None);
    assert_eq!(f.rows()[0][2], 1);
    f.apply(Some(&a), None);
    assert!(f.rows().is_empty());
}

#[test]
fn photos_without_a_location_or_off_the_photo_index_add_nothing() {
    let f = Fixture::new();
    let at = utc(2024, 2, 10);
    f.apply(None, Some(&record("a", at, None, PHOTOS_FOLDER, flag::WALL_CLOCK)));
    f.apply(None, Some(&located("b", at, [0, 0])));
    let other = SourceItem::Record { index: vec![PHOTOS_FOLDER.into(), "other.v1".into()], record: json!({"key": photo_record_key(at, "c"), "loc": [486000, 23000]}) };
    f.apply(None, Some(&other));
    assert!(f.rows().is_empty());
}

#[test]
fn a_change_that_only_touches_flags_writes_nothing() {
    let f = Fixture::new();
    let at = utc(2024, 2, 10);
    let a = located("a", at, [486000, 23000]);
    f.apply(None, Some(&a));
    let favourite = record("a", at, Some([486000, 23000]), PHOTOS_FOLDER, flag::WALL_CLOCK | flag::FAVOURITE);
    let changed = f.apply(Some(&a), Some(&favourite));
    assert!(changed.ranges.is_empty());
    assert_eq!(f.rows()[0][2], 1);
}

#[test]
fn moving_a_photo_to_another_day_or_place_moves_its_row() {
    let f = Fixture::new();
    let a = located("a", utc(2024, 2, 10), [486000, 23000]);
    let moved = located("a", utc(2024, 2, 11), [419000, 125000]);
    f.apply(None, Some(&a));
    f.apply(Some(&a), Some(&moved));
    let rows = f.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0][0], d(2024, 2, 11));
    assert_eq!(rows[0][1], trip_cell_of(41.9, 12.5));
}

#[test]
fn libraries_are_kept_apart() {
    let f = Fixture::new();
    f.apply(None, Some(&located("a", utc(2024, 2, 10), [486000, 23000])));
    f.apply(None, Some(&record("b", utc(2024, 2, 10), Some([486000, 23000]), "Archive", flag::WALL_CLOCK)));
    assert_eq!(f.rows().len(), 2);
}
