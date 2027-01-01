//! Ported from the Flutter `photos/test/photo_projections_test.dart` (the projection half).

use bunkerli_photos::projections::{photo_order, photo_projections};
use bunkerli_photos::*;
use bunkerli_store::projections::{Changed, SourceChange, SourceItem};
use bunkerli_store::{OpenOptions, Store};
use serde_json::{Value, json};

fn file(id: &str, name: &str, path: &[&str]) -> SourceItem {
    SourceItem::Entry {
        path: path.iter().map(|s| s.to_string()).collect(),
        entry: json!({"name": name, "hash": "a".repeat(64), "type": "file", "id": id}),
    }
}

fn day(d: i64) -> i64 {
    chrono::NaiveDate::from_ymd_opt(2026, 9, d as u32).unwrap().and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp_millis()
}

fn record(id: &str, time: i64, flags: i64, stack: Option<&str>) -> SourceItem {
    let mut r = json!({"key": photo_record_key(time, id), "flags": flags});
    if let Some(s) = stack {
        r["stack"] = json!(s);
    }
    SourceItem::Record { index: vec![PHOTOS_FOLDER.into(), INDEX_NAME.into()], record: r }
}

fn change(old: Option<&SourceItem>, now: Option<&SourceItem>) -> SourceChange {
    serde_json::from_value(json!({"old": old.map(|i| serde_json::to_value(i).unwrap()), "new": now.map(|i| serde_json::to_value(i).unwrap())})).unwrap()
}

fn strings(store: &Store, sql: &str) -> Vec<String> {
    store
        .read(|db| {
            let mut stmt = db.prepare(sql)?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .unwrap()
}

#[test]
fn records_files_stacks_favourites_and_months_match_a_rebuild() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("s.db"), OpenOptions::default()).unwrap();
    let projections = photo_projections();
    let apply = |c: &SourceChange| {
        store
            .write(|tx| {
                for p in &projections {
                    p.apply(tx, c, &mut Changed::default())?;
                }
                Ok(())
            })
            .unwrap()
    };
    store
        .write(|tx| {
            for p in &projections {
                p.create(tx)?;
            }
            Ok(())
        })
        .unwrap();

    let first = file("first", "one.jpg", &["Photos", "one.jpg"]);
    let second = file("second", "two.jpg", &["Photos", "two.jpg"]);
    let older = file("older", "old.jpg", &["Photos", "old.jpg"]);
    let album_copy = file("album-copy", "one.jpg", &["Photos", "Albums", "Summer", "one.jpg"]);
    let r1 = record("first", day(20), flag::FAVOURITE | flag::STACK_PRIMARY, Some("s"));
    let r2 = record("second", day(21), flag::FAVOURITE, Some("s"));
    let r3 = SourceItem::Record {
        index: vec![PHOTOS_FOLDER.into(), INDEX_NAME.into()],
        record: json!({"key": photo_record_key(chrono::NaiveDate::from_ymd_opt(2026, 8, 1).unwrap().and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp_millis(), "older")}),
    };
    let changes = vec![
        change(None, Some(&first)),
        change(None, Some(&second)),
        change(None, Some(&older)),
        change(None, Some(&album_copy)),
        change(None, Some(&r1)),
        change(None, Some(&r2)),
        change(None, Some(&r3)),
    ];
    let keys = || strings(&store, "SELECT item_key FROM p_photo_timeline_order ORDER BY sort_key, item_key");
    for c in &changes {
        apply(c);
    }
    assert_eq!(keys(), ["Photos\0first", "Photos\0older"]);
    let months: Vec<i64> = store
        .read(|db| {
            let mut stmt = db.prepare("SELECT n FROM p_photo_timeline_months")?;
            Ok(stmt.query_map([], |r| r.get(0))?.collect::<Result<Vec<_>, _>>()?)
        })
        .unwrap();
    assert_eq!(months, [1, 1]);
    assert_eq!(strings(&store, "SELECT item_key FROM p_photo_timeline_favorites"), ["Photos\0first"]);
    assert_eq!(strings(&store, "SELECT key FROM p_album_photos_items"), ["Photos/Albums/Summer\0album-copy"]);

    let unstarred = record("first", day(20), flag::STACK_PRIMARY, Some("s"));
    apply(&change(Some(&r1), Some(&unstarred)));
    assert_eq!(strings(&store, "SELECT item_key FROM p_photo_timeline_favorites"), ["Photos\0second"]);
    apply(&change(Some(&first), None));
    assert_eq!(keys(), ["Photos\0second", "Photos\0older"]);

    let incremental = keys();
    store
        .write(|tx| {
            for p in &projections {
                p.clear(tx)?;
            }
            Ok(())
        })
        .unwrap();
    for c in changes.iter().skip(1).chain(std::iter::once(&change(Some(&r1), Some(&unstarred)))) {
        apply(c);
    }
    assert_eq!(keys(), incremental);
    let _: Value = json!(null);
}

#[test]
fn a_photos_record_and_original_with_unresolved_values_are_one_photo_until_resolved() {
    use bunkerli_photos::photo_conflicts::{PhotoConflicts, photo_conflicts};
    use bunkerli_store::projections::Projection;
    use bunkerli_store::projections::kinds::Keyed;
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("s.db"), OpenOptions::default()).unwrap();
    let p = Keyed(PhotoConflicts);
    store.write(|tx| p.create(tx)).unwrap();
    let apply = |c: &SourceChange| store.write(|tx| p.apply(tx, c, &mut Changed::default())).unwrap();
    let plain = record("x", day(3), 0, Some("a"));
    let SourceItem::Record { index, record: mut r } = plain.clone() else { unreachable!() };
    r["conflicts"] = json!({"stack": {"shown": {"value": "a", "at": 20}, "others": [{"value": "b", "at": 10}]}});
    let conflicted = SourceItem::Record { index, record: r };
    apply(&change(None, Some(&plain)));
    assert!(photo_conflicts(&store).unwrap().is_empty());
    apply(&change(Some(&plain), Some(&conflicted)));
    let listed = photo_conflicts(&store).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].record.as_ref().unwrap()["conflicts"]["stack"]["others"][0]["value"], "b");
    assert_eq!((listed[0].id.as_str(), listed[0].library.clone()), ("x", vec![PHOTOS_FOLDER.to_string()]));
    let mut original = file("x", "x.jpg", &["Photos", "x.jpg"]);
    if let SourceItem::Entry { entry, .. } = &mut original {
        entry["conflicts"] = json!([{"hash": "b".repeat(64)}]);
    }
    apply(&change(None, Some(&original)));
    let listed = photo_conflicts(&store).unwrap();
    assert_eq!(listed.len(), 1, "the record and the original are one photo");
    assert_eq!(listed[0].image.as_ref().unwrap().1.conflicts[0].hash, "b".repeat(64));
    apply(&change(Some(&conflicted), Some(&plain)));
    let listed = photo_conflicts(&store).unwrap();
    assert!(listed[0].record.is_none() && listed[0].image.is_some(), "the record is resolved, the image is not");
    apply(&change(Some(&original), Some(&file("x", "x.jpg", &["Photos", "x.jpg"]))));
    assert!(photo_conflicts(&store).unwrap().is_empty());
}

#[test]
fn the_order_read_for_the_grid_is_the_views_own() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("s.db"), OpenOptions::default()).unwrap();
    let projections = photo_projections();
    store
        .write(|tx| {
            for p in &projections {
                p.create(tx)?;
            }
            // Same times, names that sort differently from their ids, stacks with one, several and
            // no primary photos, photos without a record, and another library.
            for i in 0..400i64 {
                let id = format!("id{:03}", i * 7919 % 400);
                let name = format!("{}{}.jpg", ["b", "a", "Ä", "c d"][(i % 4) as usize], i % 9);
                let folder: &[&str] = if i % 11 == 0 { &["Photos", LIBRARIES_FOLDER, "Archived"] } else { &["Photos"] };
                let path: Vec<&str> = folder.iter().copied().chain([name.as_str()]).collect();
                let mut changes = vec![change(None, Some(&file(&id, &name, &path)))];
                if i % 13 != 0 {
                    let flags = if i % 3 == 0 { flag::FAVOURITE } else { 0 } | if i % 5 == 0 { flag::STACK_PRIMARY } else { 0 };
                    let stack = (i % 4 == 0).then(|| format!("s{}", i % 17));
                    let SourceItem::Record { record, .. } = record(&id, day(1 + i % 6), flags, stack.as_deref()) else { unreachable!() };
                    let index = folder.iter().map(|s| s.to_string()).chain([INDEX_NAME.to_string()]).collect();
                    changes.push(change(None, Some(&SourceItem::Record { index, record })));
                }
                for c in &changes {
                    for p in &projections {
                        p.apply(tx, c, &mut Changed::default())?;
                    }
                }
            }
            Ok(())
        })
        .unwrap();
    for root in [vec!["Photos".to_string()], vec!["Photos".into(), LIBRARIES_FOLDER.into(), "Archived".into()]] {
        let lib = root.join("/");
        let of = |view: &str| -> Vec<String> {
            strings(&store, &format!("SELECT item_key FROM {view} WHERE lib = '{lib}' ORDER BY sort_key, item_key")).iter().map(|k| k[lib.len() + 1..].to_string()).collect()
        };
        let order = store.read(|db| photo_order(db, &root)).unwrap();
        assert!(order.timeline.len() > 20 && order.favorites.len() > 5 && order.timeline.len() > order.favorites.len(), "{lib}: {} and {}", order.timeline.len(), order.favorites.len());
        assert_eq!(order.timeline, of("p_photo_timeline_order"));
        assert_eq!(order.favorites, of("p_photo_timeline_favorites"));
    }
}
