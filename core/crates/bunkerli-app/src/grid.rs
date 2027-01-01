//! How the photo grid asks for thumbnails: which tiles come first, what is worth fetching while
//! the grid is being scrolled, and what to look at ahead of the viewport. A port of the Flutter
//! app's `scroll_forecast.dart` and the preload logic of `photo_grid.dart`, with the clock passed
//! in so a recorded scroll gives the same answers on every platform.

use crate::gate::Beside;

/// Ranks above every tile that is inside the viewport.
const OFFSCREEN_RANK: f64 = 1e6;

/// How soon a tile's thumbnail is wanted, as a number to sort by (lower first): tiles in the
/// viewport first, top row to bottom row and left to right within a row, then the ones outside
/// it, nearest first.
pub fn scroll_rank(content_top: f64, left: f64, height: f64, focus_top: f64, viewport: f64) -> f64 {
    let top = content_top - focus_top;
    if top + height < 0.0 {
        return OFFSCREEN_RANK - (top + height);
    }
    if top > viewport {
        return OFFSCREEN_RANK + (top - viewport);
    }
    top + left / 100_000.0
}

/// Which side of the viewport a tile `height` high at `content_top` is on, and how many rows from it,
/// or none while it is in the viewport (by [`scroll_rank`]'s bounds).
pub fn scroll_place(content_top: f64, height: f64, focus_top: f64, viewport: f64) -> Option<Beside> {
    let top = content_top - focus_top;
    let rows = |gap: f64| (gap.max(0.0) / height.max(1.0)).floor() as u64;
    if top + height < 0.0 {
        return Some(Beside { below: false, row: rows(-(top + height)) });
    }
    if top > viewport {
        return Some(Beside { below: true, row: rows(top - viewport) });
    }
    None
}

/// Viewport heights per second above which it is fast.
const FAST_SCREENS_PER_SECOND: f64 = 1.0;
/// Viewport heights per second below which `entering` says nothing.
const PROJECT_ABOVE_SCREENS_PER_SECOND: f64 = 0.4;

/// How fast, and which way, the grid is being scrolled. `fast` is true while the smoothed speed
/// is above about one viewport height per second: a tile on screen for less time than a fetch takes
/// has gone by before its picture arrives, so while it is set tiles show what is already on the
/// device and make no network requests. It ends when the speed halves, the scroll ends, or no
/// update has come for a moment (the host calls [`ScrollForecast::stop`]).
#[derive(Debug, Default)]
pub struct ScrollForecast {
    fast: bool,
    velocity: f64,
    last_micros: Option<i64>,
    pixels: f64,
    viewport: f64,
}

impl ScrollForecast {
    pub fn is_fast(&self) -> bool {
        self.fast
    }

    /// Signed pixels per second, smoothed: positive scrolling down the content.
    pub fn velocity(&self) -> f64 {
        self.velocity
    }

    pub fn pixels(&self) -> f64 {
        self.pixels
    }

    pub fn viewport(&self) -> f64 {
        self.viewport
    }

    /// The part of the content, as `(from, to)` with from < to, that will scroll into the
    /// viewport within `seconds` at the current velocity, or `None` if it is scrolling slowly or
    /// not at all.
    pub fn entering(&self, seconds: f64) -> Option<(f64, f64)> {
        if self.velocity.abs() < self.viewport * PROJECT_ABOVE_SCREENS_PER_SECOND {
            return None;
        }
        let distance = self.velocity.abs() * seconds;
        Some(if self.velocity > 0.0 {
            (self.pixels + self.viewport, self.pixels + self.viewport + distance)
        } else {
            (self.pixels - distance, self.pixels)
        })
    }

    /// A scroll update: the content is at `pixels` after moving by `delta`. Returns whether
    /// `fast` changed.
    pub fn on_scroll(&mut self, pixels: f64, viewport: f64, delta: f64, now_micros: i64) -> bool {
        self.pixels = pixels;
        self.viewport = viewport;
        let seconds = self.last_micros.map(|last| (now_micros - last) as f64 / 1e6).unwrap_or(f64::INFINITY);
        self.last_micros = Some(now_micros);
        if seconds > 0.1 {
            // The first update after a pause says nothing about speed yet.
            self.velocity = 0.0;
        } else {
            self.velocity = self.velocity * 0.6 + delta / seconds.max(0.004) * 0.4;
        }
        let limit = viewport * FAST_SCREENS_PER_SECOND;
        if !self.fast && self.velocity.abs() > limit {
            self.set(true)
        } else if self.fast && self.velocity.abs() < limit / 2.0 {
            self.set(false)
        } else {
            false
        }
    }

    /// The scroll ended, or no update has come for a moment. Returns whether `fast` changed.
    pub fn stop(&mut self) -> bool {
        self.velocity = 0.0;
        self.last_micros = None;
        self.set(false)
    }

    fn set(&mut self, fast: bool) -> bool {
        let changed = fast != self.fast;
        self.fast = fast;
        changed
    }
}

/// One dated run of a grouped grid: `len` tiles from `start`, under a header whose top is at `top`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub start: usize,
    pub len: usize,
    pub top: f64,
}

/// A grid of equal square cells: flat, or (with `bands`) each band under a header `header` high
/// and starting a new row.
#[derive(Clone, Debug, PartialEq)]
pub struct Geometry {
    pub columns: usize,
    pub cell: f64,
    pub header: f64,
    pub bands: Vec<Band>,
}

impl Geometry {
    pub fn flat(columns: usize, cell: f64) -> Geometry {
        Geometry { columns, cell, header: 0.0, bands: Vec::new() }
    }

    /// A grid of the runs `(start, len)`, in order, each under its own header.
    pub fn banded(columns: usize, cell: f64, header: f64, runs: impl IntoIterator<Item = (usize, usize)>) -> Geometry {
        let per_row = columns.max(1);
        let mut top = 0.0;
        let bands = runs
            .into_iter()
            .map(|(start, len)| {
                let band = Band { start, len, top };
                top += header + len.div_ceil(per_row) as f64 * cell;
                band
            })
            .collect();
        Geometry { columns, cell, header, bands }
    }

    pub fn rows(&self, count: usize) -> usize {
        count.div_ceil(self.columns.max(1))
    }

    /// The height of the whole content.
    pub fn height(&self, count: usize) -> f64 {
        match self.bands.last() {
            Some(last) => self.bottom_of(last),
            None => self.rows(count) as f64 * self.cell,
        }
    }

    fn bottom_of(&self, band: &Band) -> f64 {
        band.top + self.header + self.rows(band.len) as f64 * self.cell
    }

    fn band_of(&self, index: usize) -> Option<&Band> {
        self.bands.partition_point(|b| b.start <= index).checked_sub(1).map(|i| &self.bands[i])
    }

    pub fn top_of(&self, index: usize) -> f64 {
        let columns = self.columns.max(1);
        match self.band_of(index) {
            Some(band) => band.top + self.header + ((index - band.start) / columns) as f64 * self.cell,
            None => (index / columns) as f64 * self.cell,
        }
    }

    pub fn left_of(&self, index: usize) -> f64 {
        let within = index - self.band_of(index).map_or(0, |b| b.start);
        (within % self.columns.max(1)) as f64 * self.cell
    }

    /// The indices of the tiles that touch the content band `from..to`, top to bottom.
    pub fn indices_in(&self, count: usize, from: f64, to: f64) -> std::ops::Range<usize> {
        let columns = self.columns.max(1);
        if !self.bands.is_empty() {
            if to < 0.0 || to < from {
                return 0..0;
            }
            let first = self.bands.partition_point(|b| self.bottom_of(b) <= from);
            let last = self.bands.partition_point(|b| b.top <= to);
            if first >= last {
                return 0..0;
            }
            let rows_above = |band: &Band, y: f64| ((y - band.top - self.header) / self.cell).floor().max(0.0) as usize;
            let (a, b) = (&self.bands[first], &self.bands[last - 1]);
            let start = a.start + (rows_above(a, from) * columns).min(a.len);
            let end = if to < b.top + self.header { b.start } else { b.start + ((rows_above(b, to) + 1) * columns).min(b.len) };
            return start.min(count)..end.min(count).max(start.min(count));
        }
        let rows = self.rows(count);
        if rows == 0 || to < 0.0 || from > rows as f64 * self.cell {
            return 0..0;
        }
        let first_row = ((from / self.cell).floor().max(0.0)) as usize;
        let last_row = (((to / self.cell).floor()).max(0.0) as usize).min(rows - 1);
        if first_row > last_row {
            return 0..0;
        }
        (first_row * columns).min(count)..((last_row + 1) * columns).min(count)
    }
}

/// The dates beside the scrollbar of a grouped grid. `groups` are the month titles ("March 2026")
/// with the top of each in a content `height` high, scrolled in a viewport `viewport` high; the
/// scrollbar's knob is `knob` long on a track `track` long. Each label sits at the middle of the
/// knob as it is when its month starts at the top of the viewport, so the knob beside a date shows
/// that date's first photos. Each year is named where it begins, then the months ("Mar") that fit
/// at least `gap` away from every label already placed.
pub fn scrub_marks(groups: &[(&str, f64)], height: f64, viewport: f64, track: f64, knob: f64, gap: f64) -> Vec<(String, f64)> {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    if height <= 0.0 || track <= 0.0 {
        return Vec::new();
    }
    let knob = knob.clamp(0.0, track);
    let travel = height - viewport;
    let knob_at = |top: f64| knob / 2.0 + if travel > 0.0 { (top / travel).clamp(0.0, 1.0) } else { 0.0 } * (track - knob);
    let dated: Vec<(&str, &str, f64)> = groups
        .iter()
        .filter_map(|(title, top)| {
            let (month, year) = title.split_once(' ')?;
            (MONTHS.contains(&month) && year.parse::<i64>().is_ok()).then_some((month, year, knob_at(*top)))
        })
        .collect();
    let mut placed: Vec<(String, f64)> = Vec::new();
    let mut place = |label: String, at: f64| {
        let i = placed.partition_point(|(_, y)| *y < at);
        let clear = (i == 0 || at - placed[i - 1].1 >= gap) && (i == placed.len() || placed[i].1 - at >= gap);
        if clear {
            placed.insert(i, (label, at));
        }
    };
    let mut year_before = "";
    for (_, year, at) in &dated {
        if *year != year_before {
            place(year.to_string(), *at);
        }
        year_before = year;
    }
    let mut year_before = "";
    for (month, year, at) in &dated {
        if *year == year_before {
            place(month.chars().take(3).collect(), *at);
        }
        year_before = year;
    }
    placed
}

pub const PRELOAD_AHEAD_DESKTOP: f64 = 0.5;
pub const PRELOAD_AT_ONCE_DESKTOP: usize = 48;
pub const PRELOAD_LOOKS_PER_PASS_DESKTOP: usize = 96;
pub const PRELOAD_EVERY_MS_DESKTOP: i64 = 40;
const TRIED_LIMIT: usize = 4000;

/// What the grid does as it is scrolled: the forecast, the rank of each tile, and which tiles
/// ahead of the viewport are worth decoding from what is already on the device.
#[derive(Debug)]
pub struct Planner {
    pub geometry: Geometry,
    pub forecast: ScrollForecast,
    ahead: f64,
    looks_per_pass: usize,
    every_ms: i64,
    last_pass_ms: i64,
    tried: std::collections::HashSet<usize>,
}

impl Planner {
    pub fn desktop(geometry: Geometry) -> Planner {
        Planner {
            geometry,
            forecast: ScrollForecast::default(),
            ahead: PRELOAD_AHEAD_DESKTOP,
            looks_per_pass: PRELOAD_LOOKS_PER_PASS_DESKTOP,
            every_ms: PRELOAD_EVERY_MS_DESKTOP,
            last_pass_ms: i64::MIN / 2,
            tried: Default::default(),
        }
    }

    pub fn set_geometry(&mut self, geometry: Geometry) {
        if self.geometry != geometry {
            self.geometry = geometry;
            self.tried.clear();
        }
    }

    pub fn rank(&self, index: usize) -> f64 {
        scroll_rank(
            self.geometry.top_of(index),
            self.geometry.left_of(index),
            self.geometry.cell,
            self.forecast.pixels(),
            self.forecast.viewport(),
        )
    }

    pub fn place(&self, index: usize) -> Option<Beside> {
        scroll_place(self.geometry.top_of(index), self.geometry.cell, self.forecast.pixels(), self.forecast.viewport())
    }

    /// A scroll update. Returns whether `fast` changed, and, while it is fast, the tiles about to
    /// scroll into view that have not been looked at yet, nearest to the viewport first: the host
    /// decodes those that are already on the device.
    pub fn on_scroll(&mut self, pixels: f64, viewport: f64, delta: f64, now_micros: i64, count: usize) -> (bool, Vec<usize>) {
        let changed = self.forecast.on_scroll(pixels, viewport, delta, now_micros);
        if !self.forecast.is_fast() {
            self.tried.clear();
            return (changed, Vec::new());
        }
        let Some((from, to)) = self.forecast.entering(self.ahead) else { return (changed, Vec::new()) };
        let now_ms = now_micros / 1000;
        if now_ms - self.last_pass_ms < self.every_ms {
            return (changed, Vec::new());
        }
        self.last_pass_ms = now_ms;
        if self.tried.len() > TRIED_LIMIT {
            self.tried.clear();
        }
        let wanted: Vec<usize> = self.geometry.indices_in(count, from, to).collect();
        let ordered: Box<dyn Iterator<Item = usize>> = if self.forecast.velocity() > 0.0 { Box::new(wanted.into_iter()) } else { Box::new(wanted.into_iter().rev()) };
        let mut looked = Vec::new();
        for index in ordered {
            if looked.len() >= self.looks_per_pass {
                break;
            }
            if self.tried.insert(index) {
                looked.push(index);
            }
        }
        (changed, looked)
    }

    pub fn stop(&mut self) -> bool {
        self.tried.clear();
        self.forecast.stop()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geometry() -> Geometry {
        Geometry::flat(6, 200.0)
    }

    #[test]
    fn tiles_in_the_viewport_rank_before_those_outside_it_and_nearest_first() {
        let g = geometry();
        let rank = |index: usize, focus: f64| scroll_rank(g.top_of(index), g.left_of(index), g.cell, focus, 800.0);
        assert!(rank(0, 0.0) < rank(1, 0.0), "left to right within a row");
        assert!(rank(5, 0.0) < rank(6, 0.0), "top row before the next row");
        let visible_last = rank(23, 0.0);
        let below_near = rank(30, 0.0);
        let below_far = rank(300, 0.0);
        assert!(visible_last < below_near && below_near < below_far);
        let above = rank(0, 2000.0);
        assert!(above > visible_last, "outside the viewport above ranks after the viewport");
        assert!(rank(60, 2000.0) < above, "inside the viewport beats outside");
    }

    #[test]
    fn a_tile_beside_the_viewport_is_placed_by_side_and_rows_away() {
        let g = geometry();
        let place = |index: usize, focus: f64| scroll_place(g.top_of(index), g.cell, focus, 800.0);
        assert_eq!(place(0, 0.0), None, "in the viewport");
        let first_below = place(30, 0.0).unwrap();
        assert!(first_below.below);
        assert_eq!(place(31, 0.0), Some(first_below), "a row is placed together");
        assert_eq!(place(36, 0.0).unwrap().row, first_below.row + 1);
        assert!(!place(0, 2000.0).unwrap().below);
        assert!(place(0, 2000.0).unwrap().row > place(6, 2000.0).unwrap().row, "farther above is more rows away");
    }

    #[test]
    fn a_slow_scroll_is_not_fast_and_a_quick_flick_is_until_it_settles() {
        let mut f = ScrollForecast::default();
        let mut now = 0i64;
        let mut pixels = 0.0;
        // 60 fps at 200 px/s with an 800 px viewport: a quarter of a screen per second.
        for _ in 0..30 {
            now += 16_667;
            pixels += 3.3;
            f.on_scroll(pixels, 800.0, 3.3, now);
        }
        assert!(!f.is_fast());
        assert!(f.entering(0.5).is_none(), "slow scrolling projects nothing");
        // 3000 px/s is almost four screens a second.
        let mut changed_to_fast = false;
        for _ in 0..30 {
            now += 16_667;
            pixels += 50.0;
            changed_to_fast |= f.on_scroll(pixels, 800.0, 50.0, now);
        }
        assert!(changed_to_fast && f.is_fast());
        let (from, to) = f.entering(0.5).unwrap();
        assert!(from == pixels + 800.0 && to > from, "the band is below the viewport going down");
        assert!(f.stop());
        assert!(!f.is_fast() && f.velocity() == 0.0);
    }

    #[test]
    fn the_first_update_after_a_pause_says_nothing_about_speed() {
        let mut f = ScrollForecast::default();
        f.on_scroll(10_000.0, 800.0, 10_000.0, 1_000_000);
        assert!(!f.is_fast());
        f.on_scroll(10_050.0, 800.0, 50.0, 1_500_000);
        assert_eq!(f.velocity(), 0.0, "half a second later is a new gesture");
    }

    #[test]
    fn going_up_projects_above_and_preloads_nearest_first() {
        let mut p = Planner::desktop(geometry());
        let mut now = 0i64;
        let mut pixels = 20_000.0;
        let mut preload = Vec::new();
        for _ in 0..30 {
            now += 16_667;
            pixels -= 60.0;
            let (_, looked) = p.on_scroll(pixels, 800.0, -60.0, now, 10_000);
            preload.extend(looked);
        }
        assert!(p.forecast.is_fast());
        assert!(!preload.is_empty());
        let first_row = preload[0] / 6;
        let last_row = *preload.last().unwrap() / 6;
        assert!(first_row >= last_row, "going up, the rows nearest the viewport (the highest) come first");
        let unique: std::collections::HashSet<_> = preload.iter().collect();
        assert_eq!(unique.len(), preload.len(), "no tile is looked at twice in a gesture");
        assert!(p.stop());
        assert!(p.on_scroll(pixels, 800.0, -1.0, now + 1_000_000, 10_000).1.is_empty());
    }

    #[test]
    fn the_band_is_clamped_to_the_content() {
        let g = geometry();
        assert_eq!(g.indices_in(100, -500.0, -10.0), 0..0);
        assert_eq!(g.indices_in(100, 0.0, 190.0), 0..6);
        assert_eq!(g.indices_in(100, 3000.0, 100_000.0), 90..100);
        assert_eq!(g.indices_in(0, 0.0, 1000.0), 0..0);
    }

    #[test]
    fn each_band_starts_a_new_row_under_its_header() {
        let g = Geometry::banded(6, 200.0, 40.0, [(0, 7), (7, 3), (10, 12)]);
        assert_eq!(g.bands.iter().map(|b| b.top).collect::<Vec<_>>(), vec![0.0, 440.0, 680.0]);
        assert_eq!(g.height(22), 1120.0);
        assert_eq!((g.top_of(0), g.top_of(6), g.left_of(6)), (40.0, 240.0, 0.0));
        assert_eq!((g.top_of(7), g.left_of(8)), (480.0, 200.0));
        assert_eq!((g.top_of(21), g.left_of(21)), (920.0, 1000.0));
        assert_eq!(g.indices_in(22, 0.0, 30.0), 0..0, "only the first header");
        assert_eq!(g.indices_in(22, 0.0, 100.0), 0..6);
        assert_eq!(g.indices_in(22, 250.0, 450.0), 6..7, "the second band's header shows no tile of it");
        assert_eq!(g.indices_in(22, 250.0, 500.0), 6..10);
        assert_eq!(g.indices_in(22, 700.0, 5000.0), 10..22);
        assert_eq!(g.indices_in(22, 2000.0, 5000.0), 0..0);
    }

    #[test]
    fn scrub_marks_spread_dates_by_their_share_of_the_grid() {
        let groups = [("March 2026", 0.0), ("February 2026", 100.0), ("January 2026", 500.0), ("December 2025", 600.0), ("May 2024", 990.0), ("Undated", 995.0)];
        let marks = scrub_marks(&groups, 1000.0, 200.0, 500.0, 40.0, 20.0);
        let expect = [("2026", 20.0), ("Feb", 77.5), ("Jan", 307.5), ("2025", 365.0), ("2024", 480.0)];
        assert_eq!(marks, expect.map(|(l, y)| (l.to_string(), y)).to_vec(), "where the knob's middle is when the month reaches the top; the last screen's months at the end");
        let tight = scrub_marks(&groups, 1000.0, 200.0, 500.0, 40.0, 60.0);
        assert_eq!(tight.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), vec!["2026", "2025", "2024"], "a year keeps its place before a month does");
        assert!(scrub_marks(&groups, 0.0, 200.0, 500.0, 40.0, 20.0).is_empty());
        let short = scrub_marks(&groups, 150.0, 200.0, 500.0, 40.0, 20.0);
        assert_eq!(short, vec![("2026".to_string(), 20.0)], "nothing to scroll: everything is at the knob");
    }
}
