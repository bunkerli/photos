//! The device's photos that the vault does not hold yet, shown in the timeline at once as pending
//! photos (the backup pass uploads them later). They carry the item id the pass will give them,
//! so each turns into the real photo without moving.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use bunkerli_app::jobs::{Callback, Listeners, Listening};
use bunkerli_app::listing::BrowserItem;

use super::device_backup::{item_id_from_local_identifier, DeviceAsset};
use super::model::Photo;

/// When it was taken by the clock on the wall where it was taken (the device's own, as the
/// timeline orders real photos), from the instant Photos gives.
fn wall_ms(created_seconds: f64) -> i64 {
    use chrono::{Local, Offset, TimeZone};
    let instant = (created_seconds * 1000.0).round() as i64;
    let offset = Local.timestamp_millis_opt(instant).single().map_or(0, |t| t.offset().fix().local_minus_utc() as i64);
    instant + offset * 1000
}

#[derive(Default)]
struct Found {
    assets: Vec<DeviceAsset>,
    asset_of_item: HashMap<String, String>,
}

#[derive(Default)]
pub struct DeviceOverlay {
    found: Mutex<Found>,
    listeners: Arc<Listeners>,
}

impl DeviceOverlay {
    pub fn new() -> Arc<DeviceOverlay> {
        Arc::new(DeviceOverlay::default())
    }

    pub fn listen(&self, f: Callback) -> Listening {
        self.listeners.add(f)
    }

    /// Replaces what the device has that may not be backed up yet. Tells listeners when the set
    /// of photos changed.
    pub fn set(&self, assets: Vec<DeviceAsset>) {
        let assets: Vec<DeviceAsset> = assets.into_iter().filter(|a| !a.hidden).collect();
        {
            let mut found = self.found.lock().unwrap();
            let same = found.assets.len() == assets.len() && found.assets.iter().zip(&assets).all(|(a, b)| a.id == b.id && a.favorite == b.favorite);
            if same {
                return;
            }
            found.asset_of_item = assets.iter().map(|a| (item_id_from_local_identifier(&a.id), a.id.clone())).collect();
            log::debug!("device photos: {} not backed up yet", assets.len());
            found.assets = assets;
        }
        self.listeners.notify();
    }

    pub fn clear(&self) {
        self.set(Vec::new());
    }

    /// The item ids the device's photos not backed up yet would have.
    pub fn item_ids(&self) -> Vec<String> {
        self.found.lock().unwrap().asset_of_item.keys().cloned().collect()
    }

    /// The device asset behind a pending photo's item id.
    pub fn asset_id(&self, item_id: &str) -> Option<String> {
        self.found.lock().unwrap().asset_of_item.get(item_id).cloned()
    }

    /// Pending photos for the assets whose item id `held` says the library does not have, newest
    /// first.
    pub fn photos(&self, held: impl Fn(&str) -> bool) -> Vec<Photo> {
        let found = self.found.lock().unwrap();
        let mut out: Vec<Photo> = found
            .assets
            .iter()
            .rev()
            .filter_map(|a| {
                let id = item_id_from_local_identifier(&a.id);
                if held(&id) {
                    return None;
                }
                let mut photo = Photo::bare(BrowserItem {
                    name: a.file_name.clone(),
                    is_dir: false,
                    is_index: false,
                    hash: None,
                    id: Some(id),
                    size_bytes: None,
                    child_count: None,
                    pending_status: Some("pending".into()),
                    pending_error: None,
                    op_id: None,
                    pending_inside: 0,
                    modified: None,
                    created: None,
                });
                photo.captured_ms = Some(wall_ms(a.created_seconds));
                photo.wall_clock = true;
                photo.favorite = a.favorite;
                photo.live = a.is_live_photo;
                photo.latitude = a.latitude;
                photo.longitude = a.longitude;
                Some(photo)
            })
            .collect();
        out.sort_by_key(|p| std::cmp::Reverse(p.captured_ms));
        out
    }
}
