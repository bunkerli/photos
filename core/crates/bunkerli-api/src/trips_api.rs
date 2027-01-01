//! The Trips section (`trips_controller.dart`): a library's trips, newest first, worked out from
//! the trip projection's rows and named from the gazetteer.

use std::sync::Arc;
use bunkerli_photos::gazetteer::Gazetteer;
use bunkerli_photos::trip_cells_projection::trip_rows;
use bunkerli_photos::trip_labels::{photos_of_trip, trip_cover, trip_dates_label, trip_title};
use bunkerli_photos::trips::{civil_from_day, derive_trip_rows, Trip};

use crate::{ApiError, PhotoInfo, PhotosApp};

#[derive(Clone, Debug, uniffi::Record)]
pub struct TripInfo {
    pub first_day: i64,
    pub last_day: i64,
    pub title: String,
    pub dates: String,
    pub year: i64,
    pub photos: u64,
    pub cover: Option<PhotoInfo>,
}

fn trip_of(first_day: i64, last_day: i64) -> Trip {
    Trip { first_day, last_day, photos: 0, stops: Vec::new(), home_cell: 0, qualifies: true }
}

#[uniffi::export]
impl PhotosApp {
    /// The current library's trips, newest first. Reads the projection's rows (a few hundred a
    /// year) and works the trips out from them; call it off the main thread.
    pub async fn trips(self: Arc<Self>) -> Result<Vec<TripInfo>, ApiError> {
        crate::blocking(move || {
            let d = self.domain_now();
            let lib = d.library.lib.root.join("/");
            let rows = d.library.app.store.read(|db| trip_rows(db, &lib)).map_err(|e| ApiError::Failed { message: e.to_string() })?;
            let result = derive_trip_rows(&rows);
            let gazetteer = Gazetteer::bundled();
            let timeline = d.library.view().timeline.clone();
            Ok(result
                .trips
                .iter()
                .map(|trip| {
                    let cover = trip_cover(&timeline, trip);
                    TripInfo {
                        first_day: trip.first_day,
                        last_day: trip.last_day,
                        title: trip_title(trip, Some(gazetteer)),
                        dates: trip_dates_label(trip.first_day, trip.last_day),
                        year: civil_from_day(trip.first_day).0,
                        photos: trip.photos as u64,
                        cover: cover.map(|c| self.infos_of(&[c]).remove(0)),
                    }
                })
                .collect())
        })
        .await
    }

    /// The photos taken on a trip's days, in the order the library shows them.
    pub async fn trip_photos(self: Arc<Self>, first_day: i64, last_day: i64) -> Vec<PhotoInfo> {
        crate::blocking(move || {
            let timeline = self.domain_now().library.view().timeline.clone();
            self.infos_of(&photos_of_trip(&timeline, &trip_of(first_day, last_day)))
        })
        .await
    }
}
