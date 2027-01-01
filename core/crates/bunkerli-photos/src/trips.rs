//! Trips away from home, worked out from where and when photos were taken (`trips.dart`).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::{json, Value};

/// One located, dated photo, reduced to what trip detection needs.
#[derive(Clone, Copy, Debug)]
pub struct TripPoint {
    pub day: i64,
    pub latitude: f64,
    pub longitude: f64,
}

/// Days since 1970-01-01 of a wall-clock date.
pub fn day_number(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// `(year, month, day)` of a day number.
pub fn civil_from_day(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    (year, month, doy - (153 * mp + 2) / 5 + 1)
}

/// Consecutive integers for consecutive calendar quarters.
pub fn quarter_of_day(day: i64) -> i64 {
    let (year, month, _) = civil_from_day(day);
    year * 4 + (month - 1) / 3
}

pub fn quarter_start_day(quarter: i64) -> i64 {
    day_number(quarter.div_euclid(4), quarter.rem_euclid(4) * 3 + 1, 1)
}

const CELL_DEGREES: f64 = 0.25;
const LAT_CELLS: i64 = 720;
const LON_CELLS: i64 = 1440;
const CELL_STRIDE: i64 = 4096;

/// The grid cell (0.25° square, about 28 km) of a coordinate, as one integer.
pub fn trip_cell_of(latitude: f64, longitude: f64) -> i64 {
    let row = (((latitude + 90.0) / CELL_DEGREES).floor() as i64).clamp(0, LAT_CELLS - 1);
    let column = (((longitude + 180.0) / CELL_DEGREES).floor() as i64).rem_euclid(LON_CELLS);
    row * CELL_STRIDE + column
}

pub fn trip_cell_center(cell: i64) -> (f64, f64) {
    ((cell.div_euclid(CELL_STRIDE) as f64 + 0.5) * CELL_DEGREES - 90.0, (cell.rem_euclid(CELL_STRIDE) as f64 + 0.5) * CELL_DEGREES - 180.0)
}

fn with_neighbours(cell: i64) -> impl Iterator<Item = i64> {
    let row = cell / CELL_STRIDE;
    let column = cell % CELL_STRIDE;
    (-1..=1).flat_map(move |dr| {
        let r = row + dr;
        let rows = if (0..LAT_CELLS).contains(&r) { -1..=1 } else { 1..=0 };
        rows.map(move |dc| r * CELL_STRIDE + (column + dc + LON_CELLS) % LON_CELLS)
    })
}

fn adjacent(a: i64, b: i64) -> bool {
    let rows = (a / CELL_STRIDE - b / CELL_STRIDE).abs();
    let mut columns = (a % CELL_STRIDE - b % CELL_STRIDE).abs();
    if columns > LON_CELLS / 2 {
        columns = LON_CELLS - columns;
    }
    rows <= 1 && columns <= 1
}

pub fn distance_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let to_radians = std::f64::consts::PI / 180.0;
    let d_lat = (lat2 - lat1) * to_radians;
    let mut d_lon = (lon2 - lon1).abs();
    if d_lon > 180.0 {
        d_lon = 360.0 - d_lon;
    }
    d_lon *= to_radians;
    let a = (d_lat / 2.0).sin().powi(2) + (lat1 * to_radians).cos() * (lat2 * to_radians).cos() * (d_lon / 2.0).sin().powi(2);
    12742.0 * a.sqrt().asin()
}

#[derive(Clone, Copy, Default, Debug)]
struct DayCell {
    count: i64,
    sum_latitude: f64,
    sum_longitude: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TripStop {
    pub cell: i64,
    pub latitude: f64,
    pub longitude: f64,
    pub first_day: i64,
    pub last_day: i64,
    pub photos: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trip {
    pub first_day: i64,
    pub last_day: i64,
    pub photos: i64,
    pub stops: Vec<TripStop>,
    pub home_cell: i64,
    /// Whether it is long enough and far enough to count as a trip; the streaks that are not are
    /// kept so a later change can join them to the days beside them.
    pub qualifies: bool,
}

impl Trip {
    pub fn days(&self) -> i64 {
        self.last_day - self.first_day + 1
    }
}

/// Where home was over a run of quarters.
#[derive(Clone, Debug, PartialEq)]
pub struct HomeEra {
    pub first_quarter: i64,
    pub last_quarter: i64,
    pub cell: i64,
}

impl HomeEra {
    pub fn center(&self) -> (f64, f64) {
        trip_cell_center(self.cell)
    }
}

#[derive(Clone, Debug, Default)]
pub struct TripResult {
    /// Newest first.
    pub trips: Vec<Trip>,
    /// Oldest first.
    pub homes: Vec<HomeEra>,
}

#[derive(Clone)]
struct Home {
    top: i64,
    cells: BTreeSet<i64>,
}

/// What trip detection keeps of a library: for each day, the photos' count and position sum
/// in each grid cell they were taken in, for each quarter the days spent in each cell, and
/// the away-from-home streaks found so far.
///
/// Folding in a change never rescans the library. `add` and `remove` cost O(1) per photo and
/// mark the photo's quarter as changed. `derive` then redoes only the days of the changed
/// quarters and the quarter on each side (home depends on no more than that), widened to the
/// edges of any streak that touches them, plus a pass over the streaks and quarters to build
/// the answer; it never reads a photo. The first `derive` of an aggregate without a saved
/// result walks every day once, O(days between the first and last photo).
///
/// Home, per quarter, is the cell with the most days (with the cells that have at least a
/// quarter of its days, and all their neighbours, counted as home too, so a city wider than
/// one cell is not a trip); a quarter with under `SPARSE_DAYS` days borrows the quarter on
/// each side. A trip is a run of days whose photos were taken away from home, joined across
/// up to `GAP_DAYS` days at home (or `QUIET_DAYS` without photos), and counts only if it spans
/// at least `MIN_DAYS` days and reached `MIN_DISTANCE_KM` from home.
#[derive(Default)]
pub struct TripAggregate {
    days: HashMap<i64, BTreeMap<i64, DayCell>>,
    quarters: HashMap<i64, BTreeMap<i64, i64>>,
    tops: BTreeMap<i64, i64>,
    homes: HashMap<i64, Option<Home>>,
    candidates: Option<Vec<Trip>>,
    first_day: Option<i64>,
    last_day: Option<i64>,
    dirty_from: Option<i64>,
    dirty_to: Option<i64>,
    /// Days looked at by `derive` so far, for tests of how much a change costs.
    pub days_walked: u64,
}

impl TripAggregate {
    pub const GAP_DAYS: i64 = 3;
    pub const QUIET_DAYS: i64 = 14;
    pub const MIN_DAYS: i64 = 2;
    pub const MIN_DISTANCE_KM: f64 = 80.0;
    const SPARSE_DAYS: i64 = 10;
    const HOME_SHARE: f64 = 0.25;
    const HOME_MIN_DAYS: i64 = 3;

    pub fn new() -> TripAggregate {
        TripAggregate::default()
    }

    pub fn is_empty(&self) -> bool {
        self.days.is_empty()
    }

    fn touch(&mut self, day: i64) {
        let quarter = quarter_of_day(day);
        self.dirty_from = Some(self.dirty_from.map_or(quarter, |q| q.min(quarter)));
        self.dirty_to = Some(self.dirty_to.map_or(quarter, |q| q.max(quarter)));
    }

    fn widen(&mut self, day: i64) {
        self.first_day = Some(self.first_day.map_or(day, |d| d.min(day)));
        self.last_day = Some(self.last_day.map_or(day, |d| d.max(day)));
    }

    fn entry(&mut self, day: i64, cell: i64) -> &mut DayCell {
        let entry = self.days.entry(day).or_default().entry(cell).or_default();
        if entry.count == 0 {
            *self.quarters.entry(quarter_of_day(day)).or_default().entry(cell).or_insert(0) += 1;
        }
        self.days.get_mut(&day).unwrap().get_mut(&cell).unwrap()
    }

    pub fn add(&mut self, point: TripPoint) {
        let cell = trip_cell_of(point.latitude, point.longitude);
        let entry = self.entry(point.day, cell);
        entry.count += 1;
        entry.sum_latitude += point.latitude;
        entry.sum_longitude += point.longitude;
        self.widen(point.day);
        self.touch(point.day);
    }

    /// Sets one day's photos in one cell as stored by the trip projection: how many, and the sums
    /// of their latitudes and longitudes. Use on an aggregate being built from those rows.
    pub fn add_cell(&mut self, day: i64, cell: i64, count: i64, sum_lat: f64, sum_lon: f64) {
        if count <= 0 {
            return;
        }
        let entry = self.entry(day, cell);
        entry.count += count;
        entry.sum_latitude += sum_lat;
        entry.sum_longitude += sum_lon;
        self.widen(day);
        self.touch(day);
    }

    /// Takes back a photo `add`ed earlier; one that was never added is ignored.
    pub fn remove(&mut self, point: TripPoint) {
        let cell = trip_cell_of(point.latitude, point.longitude);
        let Some(entry) = self.days.get_mut(&point.day).and_then(|cells| cells.get_mut(&cell)) else { return };
        entry.count -= 1;
        entry.sum_latitude -= point.latitude;
        entry.sum_longitude -= point.longitude;
        let left = entry.count;
        self.touch(point.day);
        if left > 0 {
            return;
        }
        let cells = self.days.get_mut(&point.day).unwrap();
        cells.remove(&cell);
        if cells.is_empty() {
            self.days.remove(&point.day);
        }
        let quarter = quarter_of_day(point.day);
        if let Some(in_quarter) = self.quarters.get_mut(&quarter) {
            let left = in_quarter.get(&cell).copied().unwrap_or(1) - 1;
            if left <= 0 {
                in_quarter.remove(&cell);
                if in_quarter.is_empty() {
                    self.quarters.remove(&quarter);
                }
            } else {
                in_quarter.insert(cell, left);
            }
        }
        if self.days.is_empty() {
            self.first_day = None;
            self.last_day = None;
        }
    }

    pub fn to_json(&mut self) -> Value {
        if self.candidates.is_some() && self.dirty_from.is_some() {
            self.derive();
        }
        let mut days = serde_json::Map::new();
        for (day, cells) in &self.days {
            days.insert(day.to_string(), Value::Array(cells.iter().map(|(cell, e)| json!([cell, e.count, e.sum_latitude, e.sum_longitude])).collect()));
        }
        let mut out = json!({ "v": 2, "days": days });
        if let Some(candidates) = &self.candidates {
            out["tops"] = Value::Object(self.tops.iter().map(|(q, c)| (q.to_string(), json!(c))).collect());
            out["streaks"] = Value::Array(
                candidates
                    .iter()
                    .map(|t| {
                        let stops: Vec<Value> = t.stops.iter().map(|s| json!([s.cell, s.latitude, s.longitude, s.first_day, s.last_day, s.photos])).collect();
                        json!([t.first_day, t.last_day, t.photos, t.home_cell, if t.qualifies { 1 } else { 0 }, stops])
                    })
                    .collect(),
            );
        }
        out
    }

    pub fn from_json(json: &Value) -> TripAggregate {
        let mut aggregate = TripAggregate::new();
        if json["v"] != 2 {
            return aggregate;
        }
        let Some(days) = json["days"].as_object() else { return aggregate };
        for (key, cells) in days {
            let (Ok(day), Some(cells)) = (key.parse::<i64>(), cells.as_array()) else { continue };
            for raw in cells {
                let Some(raw) = raw.as_array().filter(|r| r.len() == 4) else { continue };
                let cell = raw[0].as_i64().unwrap_or(0);
                let entry = aggregate.days.entry(day).or_default().entry(cell).or_default();
                entry.count = raw[1].as_i64().unwrap_or(0);
                entry.sum_latitude = raw[2].as_f64().unwrap_or(0.0);
                entry.sum_longitude = raw[3].as_f64().unwrap_or(0.0);
                *aggregate.quarters.entry(quarter_of_day(day)).or_default().entry(cell).or_insert(0) += 1;
                aggregate.widen(day);
            }
        }
        if let (Some(tops), Some(streaks)) = (json["tops"].as_object(), json["streaks"].as_array()) {
            for (key, cell) in tops {
                if let (Ok(quarter), Some(cell)) = (key.parse::<i64>(), cell.as_i64()) {
                    aggregate.tops.insert(quarter, cell);
                }
            }
            let int = |v: &Value| v.as_i64().unwrap_or(0);
            aggregate.candidates = Some(
                streaks
                    .iter()
                    .filter_map(|raw| {
                        let raw = raw.as_array()?;
                        Some(Trip {
                            first_day: int(&raw[0]),
                            last_day: int(&raw[1]),
                            photos: int(&raw[2]),
                            home_cell: int(&raw[3]),
                            qualifies: int(&raw[4]) == 1,
                            stops: raw[5]
                                .as_array()?
                                .iter()
                                .filter_map(|s| {
                                    let s = s.as_array()?;
                                    Some(TripStop {
                                        cell: int(&s[0]),
                                        latitude: s[1].as_f64()?,
                                        longitude: s[2].as_f64()?,
                                        first_day: int(&s[3]),
                                        last_day: int(&s[4]),
                                        photos: int(&s[5]),
                                    })
                                })
                                .collect(),
                        })
                    })
                    .collect(),
            );
        }
        aggregate
    }

    fn window(&self, quarter: i64) -> BTreeMap<i64, i64> {
        let own = self.quarters.get(&quarter).cloned().unwrap_or_default();
        let total: i64 = own.values().sum();
        if total >= Self::SPARSE_DAYS {
            return own;
        }
        let mut merged = BTreeMap::new();
        for q in quarter - 1..=quarter + 1 {
            for (cell, days) in self.quarters.get(&q).into_iter().flatten() {
                *merged.entry(*cell).or_insert(0) += days;
            }
        }
        merged
    }

    fn home_of(&mut self, quarter: i64) -> Option<Home> {
        if let Some(home) = self.homes.get(&quarter) {
            return home.clone();
        }
        let scores = self.window(quarter);
        let mut top: Option<i64> = None;
        let mut best = 0;
        for (&cell, &days) in &scores {
            if days > best || (days == best && top.is_some_and(|t| cell < t)) {
                top = Some(cell);
                best = days;
            }
        }
        let home = top.map(|top| {
            let threshold = (Self::HOME_MIN_DAYS as f64).max(best as f64 * Self::HOME_SHARE);
            let mut cells = BTreeSet::new();
            for (&cell, &days) in &scores {
                if cell == top || days as f64 >= threshold {
                    cells.extend(with_neighbours(cell));
                }
            }
            Home { top, cells }
        });
        self.homes.insert(quarter, home.clone());
        home
    }

    fn refresh_home(&mut self, quarter: i64) {
        self.homes.remove(&quarter);
        match self.home_of(quarter) {
            Some(home) if self.quarters.contains_key(&quarter) => {
                self.tops.insert(quarter, home.top);
            }
            _ => {
                self.tops.remove(&quarter);
            }
        }
    }

    pub fn derive(&mut self) -> TripResult {
        let (Some(first), Some(last)) = (self.first_day, self.last_day) else {
            self.candidates = Some(Vec::new());
            self.tops.clear();
            self.homes.clear();
            self.dirty_from = None;
            self.dirty_to = None;
            return TripResult::default();
        };
        let streaks = match self.candidates.take() {
            None => {
                self.homes.clear();
                self.tops.clear();
                for q in quarter_of_day(first)..=quarter_of_day(last) {
                    self.refresh_home(q);
                }
                self.walk(first, last).0
            }
            Some(streaks) => match (self.dirty_from, self.dirty_to) {
                (Some(dirty_from), Some(dirty_to)) => {
                    let from = dirty_from - 1;
                    let to = dirty_to + 1;
                    for q in from..=to {
                        self.refresh_home(q);
                    }
                    let region_start = quarter_start_day(from);
                    let region_end = quarter_start_day(to + 1) - 1;
                    let i = first_ending_at_or_after(&streaks, region_start - Self::QUIET_DAYS - 1);
                    let start = if i < streaks.len() { region_start.min(streaks[i].first_day) } else { region_start };
                    let (found, stopped_at) = self.walk(start, region_end);
                    let mut j = i;
                    while j < streaks.len() && streaks[j].first_day < stopped_at {
                        j += 1;
                    }
                    let mut next = streaks[..i].to_vec();
                    next.extend(found);
                    next.extend_from_slice(&streaks[j..]);
                    next
                }
                _ => streaks,
            },
        };
        self.dirty_from = None;
        self.dirty_to = None;

        let mut eras: Vec<HomeEra> = Vec::new();
        for (&q, &top) in &self.tops {
            match eras.last_mut() {
                Some(era) if era.cell == top => era.last_quarter = q,
                _ => eras.push(HomeEra { first_quarter: q, last_quarter: q, cell: top }),
            }
        }
        let trips = streaks.iter().rev().filter(|t| t.qualifies).cloned().collect();
        self.candidates = Some(streaks);
        TripResult { trips, homes: eras }
    }

    fn walk(&mut self, from: i64, stop_after: i64) -> (Vec<Trip>, i64) {
        let last = self.last_day.unwrap();
        let mut found = Vec::new();
        let mut open: Option<OpenTrip> = None;
        let mut last_home_day = from - 1;
        let mut quarter = quarter_of_day(from);
        let mut quarter_ends = quarter_start_day(quarter + 1);
        let mut day = from;
        while day <= last {
            if day > stop_after && open.is_none() {
                break;
            }
            if let Some(current) = &open {
                let since = day - current.last_away_day;
                if since > Self::QUIET_DAYS || (last_home_day > current.last_away_day && since > Self::GAP_DAYS) {
                    found.push(open.take().unwrap().finish());
                }
            }
            if day > stop_after && open.is_none() {
                break;
            }
            if self.days.contains_key(&day) {
                if day >= quarter_ends {
                    quarter = quarter_of_day(day);
                    quarter_ends = quarter_start_day(quarter + 1);
                }
                if let Some(home) = self.home_of(quarter) {
                    let cells = &self.days[&day];
                    let mut dominant = -1;
                    let mut most = 0;
                    let mut photos = 0;
                    for (&cell, entry) in cells {
                        photos += entry.count;
                        if entry.count > most || (entry.count == most && cell < dominant) {
                            dominant = cell;
                            most = entry.count;
                        }
                    }
                    if home.cells.contains(&dominant) {
                        last_home_day = day;
                    } else {
                        let entry = cells[&dominant];
                        let trip = open.get_or_insert_with(|| OpenTrip::new(day, home.top));
                        trip.add_day(day, dominant, entry.sum_latitude / entry.count as f64, entry.sum_longitude / entry.count as f64, photos);
                    }
                }
            }
            day += 1;
            self.days_walked += 1;
        }
        if let Some(done) = open {
            found.push(done.finish());
        }
        (found, day)
    }
}

fn first_ending_at_or_after(streaks: &[Trip], day: i64) -> usize {
    streaks.partition_point(|t| t.last_day < day)
}

struct OpenTrip {
    first_day: i64,
    home_cell: i64,
    stops: Vec<TripStop>,
    last_away_day: i64,
    photos: i64,
}

impl OpenTrip {
    fn new(first_day: i64, home_cell: i64) -> OpenTrip {
        OpenTrip { first_day, home_cell, stops: Vec::new(), last_away_day: first_day, photos: 0 }
    }

    fn add_day(&mut self, day: i64, cell: i64, lat: f64, lon: f64, day_photos: i64) {
        self.last_away_day = day;
        self.photos += day_photos;
        match self.stops.last_mut() {
            Some(stop) if adjacent(stop.cell, cell) => {
                let total = stop.photos + day_photos;
                stop.latitude = (stop.latitude * stop.photos as f64 + lat * day_photos as f64) / total as f64;
                stop.longitude = (stop.longitude * stop.photos as f64 + lon * day_photos as f64) / total as f64;
                stop.last_day = day;
                stop.photos = total;
            }
            _ => self.stops.push(TripStop { cell, latitude: lat, longitude: lon, first_day: day, last_day: day, photos: day_photos }),
        }
    }

    fn finish(self) -> Trip {
        let (home_lat, home_lon) = trip_cell_center(self.home_cell);
        let far = self.stops.iter().any(|s| distance_km(home_lat, home_lon, s.latitude, s.longitude) >= TripAggregate::MIN_DISTANCE_KM);
        let qualifies = far && self.last_away_day - self.first_day + 1 >= TripAggregate::MIN_DAYS;
        Trip { first_day: self.first_day, last_day: self.last_away_day, photos: self.photos, stops: self.stops, home_cell: self.home_cell, qualifies }
    }
}

/// The trips of the trip projection's rows, `[day, cell, count, latitude sum e4, longitude sum e4]`.
pub fn derive_trip_rows(rows: &[[i64; 5]]) -> TripResult {
    let mut aggregate = TripAggregate::new();
    for row in rows {
        aggregate.add_cell(row[0], row[1], row[2], row[3] as f64 / 10000.0, row[4] as f64 / 10000.0);
    }
    aggregate.derive()
}
