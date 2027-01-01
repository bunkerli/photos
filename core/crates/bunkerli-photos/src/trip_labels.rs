//! A trip's title, dates, photos and cover (`trip_labels.dart`).

use std::sync::Arc;

use super::gazetteer::{Gazetteer, Place};
use super::model::Photo;
use super::trips::{civil_from_day, trip_cell_center, Trip};

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// "Feb 10–16, 2024", "Feb 28 – Mar 3, 2024" or "Dec 28, 2023 – Jan 3, 2024".
pub fn trip_dates_label(first_day: i64, last_day: i64) -> String {
    let (ay, am, ad) = civil_from_day(first_day);
    let (by, bm, bd) = civil_from_day(last_day);
    let start = format!("{} {}", MONTHS[am as usize - 1], ad);
    let end = format!("{} {}", MONTHS[bm as usize - 1], bd);
    if first_day == last_day {
        format!("{start}, {ay}")
    } else if ay != by {
        format!("{start}, {ay} – {end}, {by}")
    } else if am == bm {
        format!("{start}–{bd}, {ay}")
    } else {
        format!("{start} – {end}, {ay}")
    }
}

/// The title of a trip: the city it went to, "A → B" for a trip through several, with the
/// country added when it is not the home country. "Trip" when no city is near any stop.
pub fn trip_title(trip: &Trip, gazetteer: Option<&Gazetteer>) -> String {
    let Some(gazetteer) = gazetteer else { return "Trip".into() };
    let mut seen = std::collections::HashSet::new();
    let mut places: Vec<Place> = Vec::new();
    for stop in &trip.stops {
        if let Some(place) = gazetteer.nearest(stop.latitude, stop.longitude) {
            if seen.insert(format!("{}|{}", place.city, place.country)) {
                places.push(place);
            }
        }
    }
    let (Some(first), Some(last)) = (places.first(), places.last()) else { return "Trip".into() };
    let (lat, lon) = trip_cell_center(trip.home_cell);
    let home_country = gazetteer.nearest(lat, lon).map(|p| p.country);
    if places.len() == 1 {
        return if Some(&first.country) == home_country.as_ref() { first.city.clone() } else { format!("{}, {}", first.city, first.country) };
    }
    if first.country != last.country {
        return format!("{}, {} → {}, {}", first.city, first.country, last.city, last.country);
    }
    let abroad = Some(&first.country) != home_country.as_ref();
    format!("{} → {}{}", first.city, last.city, if abroad { format!(", {}", first.country) } else { String::new() })
}

fn day_of(photo: &Photo) -> Option<i64> {
    photo.captured_wall().map(|ms| ms.div_euclid(86_400_000))
}

/// Where the photos taken on the days of `trip` are in `photos` (newest first, undated last,
/// as the library keeps them): found by two binary searches.
pub fn trip_photo_range(photos: &[Arc<Photo>], trip: &Trip) -> (usize, usize) {
    let start = photos.partition_point(|p| !day_of(p).is_none_or(|d| d <= trip.last_day));
    let end = photos.partition_point(|p| !day_of(p).is_none_or(|d| d < trip.first_day));
    if start >= end { (0, 0) } else { (start, end) }
}

pub fn photos_of_trip(photos: &[Arc<Photo>], trip: &Trip) -> Vec<Arc<Photo>> {
    let (start, end) = trip_photo_range(photos, trip);
    photos[start..end].to_vec()
}

/// The photo that stands for `trip`: the first located picture among its photos, else the
/// first photo.
pub fn trip_cover(photos: &[Arc<Photo>], trip: &Trip) -> Option<Arc<Photo>> {
    let (start, end) = trip_photo_range(photos, trip);
    photos[start..end].iter().find(|p| p.has_location() && !p.is_video()).or_else(|| photos[start..end].first()).cloned()
}
