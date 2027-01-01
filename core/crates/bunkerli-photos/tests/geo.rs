//! Ported from the map projection, buffering and cluster index groups of the Flutter `photos/test/geo_test.dart`.

use std::sync::Arc;

use bunkerli_app::listing::BrowserItem;
use bunkerli_photos::geo::*;
use bunkerli_photos::model::Photo;

fn at(name: &str, latitude: Option<f64>, longitude: Option<f64>) -> Arc<Photo> {
    let item = BrowserItem {
        name: name.into(), is_dir: false, is_index: false, hash: Some("h".into()), id: None, size_bytes: Some(10),
        child_count: None, pending_status: None, pending_error: None, op_id: None, pending_inside: 0, modified: None, created: None,
    };
    Arc::new(Photo { latitude, longitude, ..Photo::bare(item) })
}

const WORLD: GeoBounds = GeoBounds { south: -85.0, west: -180.0, north: 85.0, east: 180.0 };

fn close(a: f64, b: f64, eps: f64) {
    assert!((a - b).abs() <= eps, "{a} vs {b}");
}

#[test]
fn projection_north_is_up_and_the_equator_is_the_middle() {
    close(mercator_y(0.0), 0.5, 1e-12);
    assert!(mercator_y(60.0) < mercator_y(0.0));
    assert_eq!(mercator_x(-180.0), 0.0);
    assert_eq!(mercator_x(180.0), 1.0);
}

#[test]
fn bounds_know_when_they_cross_the_antimeridian() {
    let across = GeoBounds { south: -10.0, west: 170.0, north: 10.0, east: -170.0 };
    assert!(across.wraps());
    assert!(across.contains(0.0, 175.0) && across.contains(0.0, -175.0));
    assert!(!across.contains(0.0, 0.0));
}

#[test]
fn buffering_the_view() {
    let view = GeoBounds { south: 10.0, west: 30.0, north: 20.0, east: 50.0 };
    let grown = view.expanded(0.5);
    assert_eq!((grown.south, grown.north, grown.west, grown.east), (5.0, 25.0, 20.0, 60.0));
    let across = GeoBounds { south: -10.0, west: 170.0, north: 10.0, east: -170.0 };
    let grown = across.expanded(0.5);
    assert!(grown.wraps());
    assert_eq!((grown.west, grown.east), (160.0, -160.0));
    let wide = GeoBounds { south: -50.0, west: -170.0, north: 50.0, east: 170.0 }.expanded(0.5);
    assert_eq!((wide.west, wide.east), (-180.0, 180.0));
    assert_eq!(GeoBounds { south: 70.0, west: 0.0, north: 80.0, east: 10.0 }.expanded(1.0).north, 85.0);
    let inside = GeoBounds { south: 12.0, west: 35.0, north: 18.0, east: 45.0 };
    let partly = GeoBounds { south: 12.0, west: 35.0, north: 22.0, east: 45.0 };
    assert!(view.contains_bounds(&inside));
    assert!(!view.contains_bounds(&partly));
    assert!(!across.contains_bounds(&inside));
    assert!(!view.contains_bounds(&across));
}

fn index() -> GeoIndex {
    let photos = vec![
        at("t1", Some(43.6532), Some(-79.3832)),
        at("t2", Some(43.6540), Some(-79.3830)),
        at("t3", Some(43.6535), Some(-79.3825)),
        at("s1", Some(-33.8568), Some(151.2153)),
        at("none", None, None),
    ];
    GeoIndex::new(&photos)
}

#[test]
fn cluster_index() {
    let index = index();
    assert_eq!(index.located(), 4);

    let clusters = index.clusters_in(&WORLD, 3.0, 250);
    let mut counts: Vec<usize> = clusters.iter().map(|c| c.count).collect();
    counts.sort();
    assert_eq!(counts, [1, 3]);
    let big = clusters.iter().find(|c| c.count == 3).unwrap();
    assert_eq!(big.cover.name(), "t1");
    close(big.latitude, 43.6536, 0.001);
    assert!(big.photo().is_none());
    assert_eq!(clusters.iter().find(|c| c.count == 1).unwrap().photo().unwrap().name(), "s1");

    let around = GeoBounds { south: 43.65, west: -79.385, north: 43.656, east: -79.38 };
    let apart = index.clusters_in(&around, 20.0, 250);
    assert_eq!(apart.len(), 3);
    assert!(apart.iter().all(|c| c.count == 1));

    let near_sydney = GeoBounds { south: -35.0, west: 150.0, north: -33.0, east: 152.0 };
    let only = index.clusters_in(&near_sydney, 3.0, 250);
    assert_eq!(only.len(), 1);
    assert_eq!(only[0].photo().unwrap().name(), "s1");

    let in_toronto = index.photos_in(&GeoBounds { south: 43.0, west: -80.0, north: 44.0, east: -79.0 }, 2);
    assert_eq!(in_toronto.iter().map(|p| p.name()).collect::<Vec<_>>(), ["t1", "t2"]);

    let b = index.extent().unwrap();
    close(b.south, -33.8568, 1e-9);
    close(b.north, 43.654, 1e-9);
    close(b.west, -79.3832, 1e-9);
    close(b.east, 151.2153, 1e-9);
    let empty = GeoIndex::new(&[]);
    assert!(empty.extent().is_none() && empty.clusters_in(&WORLD, 3.0, 250).is_empty());

    assert_eq!((GeoIndex::level_for(0.0), GeoIndex::level_for(10.4), GeoIndex::level_for(40.0)), (2, 12, 24));
}

#[test]
fn a_view_across_the_antimeridian_finds_both_sides_and_the_limit_keeps_the_biggest() {
    let east = GeoIndex::new(&[at("a", Some(0.0), Some(175.0)), at("b", Some(0.0), Some(-175.0))]);
    let across = GeoBounds { south: -10.0, west: 170.0, north: 10.0, east: -170.0 };
    assert_eq!(east.clusters_in(&across, 4.0, 250).iter().map(|c| c.count).sum::<usize>(), 2);

    let mut photos: Vec<Arc<Photo>> = (0..20).map(|i| at(&format!("p{i}"), Some(10.0 + i as f64 * 3.0), Some(20.0))).collect();
    photos.push(at("q1", Some(60.0), Some(100.0)));
    photos.push(at("q2", Some(60.0), Some(100.0)));
    let many = GeoIndex::new(&photos);
    let clusters = many.clusters_in(&WORLD, 6.0, 5);
    assert_eq!(clusters.len(), 5);
    assert_eq!(clusters[0].count, 2);
}
