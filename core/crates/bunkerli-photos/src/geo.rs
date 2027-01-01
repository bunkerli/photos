//! The located photos of a library as clusters at any zoom (`models/geo.dart`): the "sum tree"
//! of the map, kept in memory.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::model::Photo;

const MAX_MERCATOR_LATITUDE: f64 = 85.05112878;
const MAX_CACHED_LEVELS: usize = 6;
const DEEPEST_LEVEL: i32 = 24;

pub fn mercator_x(longitude: f64) -> f64 {
    (longitude + 180.0) / 360.0
}

pub fn mercator_y(latitude: f64) -> f64 {
    let clamped = latitude.clamp(-MAX_MERCATOR_LATITUDE, MAX_MERCATOR_LATITUDE);
    let radians = clamped * std::f64::consts::PI / 180.0;
    0.5 - (std::f64::consts::FRAC_PI_4 + radians / 2.0).tan().ln() / (2.0 * std::f64::consts::PI)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeoBounds {
    pub south: f64,
    pub west: f64,
    pub north: f64,
    pub east: f64,
}

impl GeoBounds {
    /// A view that crosses the antimeridian has its west edge east of its east edge.
    pub fn wraps(&self) -> bool {
        self.west > self.east
    }

    fn lon_span(&self) -> f64 {
        if self.wraps() { self.east - self.west + 360.0 } else { self.east - self.west }
    }

    /// Grown by `fraction` of its own size on every side.
    pub fn expanded(&self, fraction: f64) -> GeoBounds {
        let lat = (self.north - self.south) * fraction;
        let lon = self.lon_span() * fraction;
        let s = (self.south - lat).clamp(-85.0, 85.0);
        let n = (self.north + lat).clamp(-85.0, 85.0);
        if self.lon_span() + 2.0 * lon >= 360.0 {
            return GeoBounds { south: s, west: -180.0, north: n, east: 180.0 };
        }
        let mut w = self.west - lon;
        let mut e = self.east + lon;
        if w < -180.0 {
            w += 360.0;
        }
        if e > 180.0 {
            e -= 360.0;
        }
        GeoBounds { south: s, west: w, north: n, east: e }
    }

    /// Whether `other` lies wholly inside; a box across the antimeridian never contains anything.
    pub fn contains_bounds(&self, other: &GeoBounds) -> bool {
        if self.wraps() || other.wraps() {
            return false;
        }
        self.south <= other.south && self.north >= other.north && self.west <= other.west && self.east >= other.east
    }

    pub fn contains(&self, latitude: f64, longitude: f64) -> bool {
        if latitude < self.south || latitude > self.north {
            return false;
        }
        if self.wraps() { longitude >= self.west || longitude <= self.east } else { longitude >= self.west && longitude <= self.east }
    }
}

/// A group of nearby photos as one marker: how many, where their average is, and the newest as
/// its cover.
#[derive(Clone)]
pub struct GeoCluster {
    pub count: usize,
    pub latitude: f64,
    pub longitude: f64,
    pub cover: Arc<Photo>,
}

impl GeoCluster {
    pub fn photo(&self) -> Option<&Arc<Photo>> {
        (self.count == 1).then_some(&self.cover)
    }
}

struct Cell {
    count: usize,
    sum_latitude: f64,
    sum_longitude: f64,
    cover: Arc<Photo>,
}

#[derive(Default)]
struct Levels {
    cells: HashMap<i32, Arc<HashMap<i64, Cell>>>,
    order: Vec<i32>,
}

/// `photos` should be newest first: the first photo in a cell is its cover.
pub struct GeoIndex {
    points: Vec<Arc<Photo>>,
    levels: Mutex<Levels>,
}

impl GeoIndex {
    pub fn new<'a>(photos: impl IntoIterator<Item = &'a Arc<Photo>>) -> GeoIndex {
        GeoIndex { points: photos.into_iter().filter(|p| p.has_location()).cloned().collect(), levels: Mutex::default() }
    }

    pub fn located(&self) -> usize {
        self.points.len()
    }

    pub fn level_for(zoom: f64) -> i32 {
        Self::level_for_cell(zoom, 64)
    }

    pub fn level_for_cell(zoom: f64, cell_pixels: i32) -> i32 {
        let extra = ((256.0 / cell_pixels as f64).ln() / std::f64::consts::LN_2).round() as i32;
        (zoom.round() as i32 + extra).clamp(0, DEEPEST_LEVEL)
    }

    fn level(&self, level: i32) -> Arc<HashMap<i64, Cell>> {
        let mut levels = self.levels.lock().unwrap();
        if let Some(cached) = levels.cells.get(&level) {
            return cached.clone();
        }
        let size = 1i64 << level;
        let mut cells: HashMap<i64, Cell> = HashMap::new();
        for photo in &self.points {
            let (lat, lon) = (photo.latitude.unwrap(), photo.longitude.unwrap());
            let x = ((mercator_x(lon) * size as f64).floor() as i64).clamp(0, size - 1);
            let y = ((mercator_y(lat) * size as f64).floor() as i64).clamp(0, size - 1);
            let cell = cells.entry(x * size + y).or_insert_with(|| Cell { count: 0, sum_latitude: 0.0, sum_longitude: 0.0, cover: photo.clone() });
            cell.count += 1;
            cell.sum_latitude += lat;
            cell.sum_longitude += lon;
        }
        let cells = Arc::new(cells);
        levels.cells.insert(level, cells.clone());
        levels.order.push(level);
        if levels.order.len() > MAX_CACHED_LEVELS {
            let oldest = levels.order.remove(0);
            levels.cells.remove(&oldest);
        }
        cells
    }

    /// The clusters inside `bounds` for a map at `zoom` (256-pixel tiles), at most `limit` of
    /// them, the biggest first if it has to cut.
    pub fn clusters_in(&self, bounds: &GeoBounds, zoom: f64, limit: usize) -> Vec<GeoCluster> {
        if self.points.is_empty() {
            return Vec::new();
        }
        let level = Self::level_for(zoom);
        let cells = self.level(level);
        let size = 1i64 << level;
        let x_of = |lon: f64| ((mercator_x(lon) * size as f64).floor() as i64).clamp(0, size - 1);
        let mut ranges = Vec::new();
        if bounds.wraps() {
            ranges.push((x_of(bounds.west), size - 1));
            ranges.push((0, x_of(bounds.east)));
        } else {
            ranges.push((x_of(bounds.west), x_of(bounds.east)));
        }
        let y_top = ((mercator_y(bounds.north) * size as f64).floor() as i64).clamp(0, size - 1);
        let y_bottom = ((mercator_y(bounds.south) * size as f64).floor() as i64).clamp(0, size - 1);
        let mut found = Vec::new();
        for (x0, x1) in ranges {
            for x in (x0 - 1).max(0)..=(x1 + 1).min(size - 1) {
                for y in (y_top - 1).max(0)..=(y_bottom + 1).min(size - 1) {
                    if let Some(cell) = cells.get(&(x * size + y)) {
                        found.push(GeoCluster {
                            count: cell.count,
                            latitude: cell.sum_latitude / cell.count as f64,
                            longitude: cell.sum_longitude / cell.count as f64,
                            cover: cell.cover.clone(),
                        });
                    }
                }
            }
        }
        if found.len() > limit {
            found.sort_by(|a, b| b.count.cmp(&a.count));
            found.truncate(limit);
        }
        found
    }

    /// Up to `limit` photos inside `bounds`, newest first.
    pub fn photos_in(&self, bounds: &GeoBounds, limit: usize) -> Vec<Arc<Photo>> {
        let mut result = Vec::new();
        for photo in &self.points {
            if bounds.contains(photo.latitude.unwrap(), photo.longitude.unwrap()) {
                result.push(photo.clone());
                if result.len() >= limit {
                    break;
                }
            }
        }
        result
    }

    /// The smallest box holding every located photo.
    pub fn extent(&self) -> Option<GeoBounds> {
        if self.points.is_empty() {
            return None;
        }
        let (mut south, mut north, mut west, mut east) = (90.0f64, -90.0f64, 180.0f64, -180.0f64);
        for p in &self.points {
            let (lat, lon) = (p.latitude.unwrap(), p.longitude.unwrap());
            south = south.min(lat);
            north = north.max(lat);
            west = west.min(lon);
            east = east.max(lon);
        }
        Some(GeoBounds { south, west, north, east })
    }
}
