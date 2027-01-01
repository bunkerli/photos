//! The world's cities of 15,000 people or more (GeoNames, CC BY 4.0), for naming places
//! (`gazetteer.dart`). Cities are sorted by latitude, so a lookup is a binary search and a scan
//! of the narrow latitude band around the point.

use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub city: String,
    pub region: Option<String>,
    pub country: String,
    pub distance_km: f64,
}

impl Place {
    /// "Kyoto, Japan"; with `with_region`, "Portland, Oregon, United States".
    pub fn label(&self, with_region: bool) -> String {
        let mut parts = vec![self.city.as_str()];
        if let Some(region) = self.region.as_deref().filter(|r| with_region && *r != self.city) {
            parts.push(region);
        }
        parts.push(&self.country);
        parts.join(", ")
    }
}

pub struct Gazetteer {
    bytes: Vec<u8>,
    count: usize,
    countries_at: usize,
    regions_at: usize,
    cities_at: usize,
    strings_at: usize,
}

const RECORD_SIZE: usize = 16;
const NO_REGION: u16 = 0xFFFF;
const SUBURB_SLACK_KM: f64 = 10.0;

static BUNDLED: &[u8] = include_bytes!("../assets/gazetteer/cities.bin");

impl Gazetteer {
    pub const MAX_DISTANCE_KM: f64 = 100.0;

    /// The gazetteer the app ships with, read once.
    pub fn bundled() -> &'static Gazetteer {
        static ONCE: OnceLock<Gazetteer> = OnceLock::new();
        ONCE.get_or_init(|| Gazetteer::parse(BUNDLED.to_vec()).expect("the bundled gazetteer"))
    }

    pub fn parse(bytes: Vec<u8>) -> Result<Gazetteer, String> {
        if bytes.len() < 16 || &bytes[0..4] != b"PGZ1" {
            return Err("not a gazetteer file".into());
        }
        let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize;
        let cities = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        let countries = u16_at(8);
        let regions = u16_at(10);
        let countries_at = 16;
        let regions_at = countries_at + countries * 4;
        let cities_at = regions_at + regions * 6;
        let strings_at = cities_at + cities * RECORD_SIZE;
        if strings_at > bytes.len() {
            return Err("gazetteer file is truncated".into());
        }
        Ok(Gazetteer { bytes, count: cities, countries_at, regions_at, cities_at, strings_at })
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    fn u16(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.bytes[at], self.bytes[at + 1]])
    }

    fn u32(&self, at: usize) -> u32 {
        u32::from_le_bytes(self.bytes[at..at + 4].try_into().unwrap())
    }

    fn lat(&self, i: usize) -> u16 {
        self.u16(self.cities_at + i * RECORD_SIZE)
    }

    fn latitude(&self, i: usize) -> f64 {
        self.lat(i) as f64 * 180.0 / 65535.0 - 90.0
    }

    fn longitude(&self, i: usize) -> f64 {
        self.u16(self.cities_at + i * RECORD_SIZE + 2) as f64 * 360.0 / 65535.0 - 180.0
    }

    fn population(&self, i: usize) -> u32 {
        self.u32(self.cities_at + i * RECORD_SIZE + 4)
    }

    fn string(&self, offset: u32) -> String {
        let start = self.strings_at + offset as usize;
        let end = start + self.bytes[start..].iter().position(|&b| b == 0).unwrap_or(0);
        String::from_utf8_lossy(&self.bytes[start..end]).into_owned()
    }

    /// The city a photo taken at the point is best described by, or none if none is within
    /// `MAX_DISTANCE_KM`. That is the nearest city, unless a bigger one is within a few
    /// kilometres more, so a suburb is named for the city beside it.
    pub fn nearest(&self, latitude: f64, longitude: f64) -> Option<Place> {
        if self.count == 0 {
            return None;
        }
        let band = Self::MAX_DISTANCE_KM / 111.0;
        let low = self.first_at_or_above(latitude - band);
        let cos_lat = (latitude * std::f64::consts::PI / 180.0).cos();
        let mut found: Vec<(usize, f64)> = Vec::new();
        let mut nearest_km = f64::INFINITY;
        let mut i = low;
        while i < self.count && self.latitude(i) <= latitude + band {
            let d_lat = (self.latitude(i) - latitude) * 111.0;
            let mut d_lon = (self.longitude(i) - longitude).abs();
            if d_lon > 180.0 {
                d_lon = 360.0 - d_lon;
            }
            let km = (d_lat * d_lat + (d_lon * 111.0 * cos_lat).powi(2)).sqrt();
            if km <= Self::MAX_DISTANCE_KM {
                found.push((i, km));
                nearest_km = nearest_km.min(km);
            }
            i += 1;
        }
        let mut best = *found.first()?;
        let mut best_population: i64 = -1;
        for &candidate in &found {
            if candidate.1 > nearest_km + SUBURB_SLACK_KM {
                continue;
            }
            let population = self.population(candidate.0) as i64;
            if population > best_population {
                best = candidate;
                best_population = population;
            }
        }
        Some(self.place(best.0, best.1))
    }

    fn first_at_or_above(&self, latitude: f64) -> usize {
        let target = ((latitude + 90.0) * 65535.0 / 180.0).floor() as i64;
        let (mut low, mut high) = (0, self.count);
        while low < high {
            let mid = (low + high) >> 1;
            if (self.lat(mid) as i64) < target {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        low
    }

    fn place(&self, i: usize, km: f64) -> Place {
        let at = self.cities_at + i * RECORD_SIZE;
        let country = self.u16(at + 8) as usize;
        let region = self.u16(at + 10);
        let name = self.u32(at + 12);
        Place {
            city: self.string(name),
            region: (region != NO_REGION).then(|| self.string(self.u32(self.regions_at + region as usize * 6 + 2))),
            country: self.string(self.u32(self.countries_at + country * 4)),
            distance_km: km,
        }
    }
}
