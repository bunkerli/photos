//! The Map tab's clusters.

use std::sync::Arc;

use bunkerli_photos::geo::{GeoBounds, GeoIndex};

use crate::{ApiError, PhotoInfo, PhotosApp};

#[derive(Clone, Copy, Debug, uniffi::Record)]
pub struct GeoBoundsInfo {
    pub south: f64,
    pub west: f64,
    pub north: f64,
    pub east: f64,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct GeoClusterInfo {
    pub count: u64,
    pub latitude: f64,
    pub longitude: f64,
    pub cover: PhotoInfo,
}

fn bounds(b: GeoBoundsInfo) -> GeoBounds {
    GeoBounds { south: b.south, west: b.west, north: b.north, east: b.east }
}

fn info(b: GeoBounds) -> GeoBoundsInfo {
    GeoBoundsInfo { south: b.south, west: b.west, north: b.north, east: b.east }
}

impl PhotosApp {
    fn geo_index(&self) -> Arc<GeoIndex> {
        let view = self.domain_now().library.view();
        let mut held = self.geo.lock().unwrap();
        if let Some((seen, index)) = held.as_ref() {
            if Arc::ptr_eq(seen, &view) {
                return index.clone();
            }
        }
        let index = Arc::new(GeoIndex::new(view.photos.iter()));
        *held = Some((view, index.clone()));
        index
    }
}

#[uniffi::export]
impl PhotosApp {
    /// How many photos of the library have a place.
    pub async fn geo_located(self: Arc<Self>) -> u64 {
        crate::blocking(move || self.geo_index().located() as u64).await
    }

    pub async fn geo_extent(self: Arc<Self>) -> Option<GeoBoundsInfo> {
        crate::blocking(move || self.geo_index().extent().map(info)).await
    }

    /// The clusters inside `view` for a map at `zoom`, at most `limit`.
    pub async fn geo_clusters(self: Arc<Self>, view: GeoBoundsInfo, zoom: f64, limit: u32) -> Vec<GeoClusterInfo> {
        crate::blocking(move || {
            let clusters = self.geo_index().clusters_in(&bounds(view), zoom, limit as usize);
            let covers: Vec<_> = clusters.iter().map(|c| c.cover.clone()).collect();
            let infos = self.infos_of(&covers);
            clusters.iter().zip(infos).map(|(c, cover)| GeoClusterInfo { count: c.count as u64, latitude: c.latitude, longitude: c.longitude, cover }).collect()
        })
        .await
    }

    /// Up to `limit` photos inside `view`, newest first.
    pub async fn geo_photos_in(self: Arc<Self>, view: GeoBoundsInfo, limit: u32) -> Vec<PhotoInfo> {
        crate::blocking(move || {
            let photos = self.geo_index().photos_in(&bounds(view), limit as usize);
            self.infos_of(&photos)
        })
        .await
    }

    pub fn geo_level_for(&self, zoom: f64) -> i32 {
        GeoIndex::level_for(zoom)
    }

    /// How many photos have not been looked at for a place.
    pub async fn unindexed_locations(self: Arc<Self>) -> u64 {
        crate::blocking(move || self.domain_now().sidecars.unindexed_locations() as u64).await
    }

    /// Reads the places from the photos' sidecars (slow); how many were found.
    pub async fn index_locations(self: Arc<Self>) -> Result<u64, ApiError> {
        crate::blocking(move || {
            self.domain_now().sidecars.index_details(&|| false).map(|n| n as u64).map_err(ApiError::from)
        })
        .await
    }
}
