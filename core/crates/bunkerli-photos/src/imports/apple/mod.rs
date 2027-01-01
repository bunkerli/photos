//! Imports the Apple Photos library on this Mac (through PhotoKit) into Photos
//! (`apple_photos_source.dart`, `apple_photos_import_controller.dart`). A run cut short by a quit is
//! carried on at the next launch as one version; whatever is already in the vault is skipped.
//! Originals get the same item ids the device backup gives them, so the two never import one photo
//! twice.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Map, Value, json};

use super::photo_import::PhotoImport;
use super::photo_importer::{AlbumPlan, PhotoImportPlan, PhotoSource, PreparedFacts, SourceItem};
use crate::device_backup::{DeviceAlbum, DeviceAsset, DeviceAuthStatus, DeviceLibrarySlot, DevicePhotoLibrary, DeviceResource, item_id_from_local_identifier};
use crate::importer::{FaceImportHook, SemanticImportHook};
use crate::model::{DEFAULT_HIDDEN_LIBRARY_NAME, LibraryRef};
use crate::xmp::SidecarData;
use bunkerli_app::vault::VaultApp;

pub const OWNER: &str = "applephotos";

#[derive(Clone)]
struct AppleRef {
    asset: DeviceAsset,
    edited: bool,
}

/// Photos' own library, read through PhotoKit.
pub struct ApplePhotosSource {
    pub library: Arc<dyn DevicePhotoLibrary>,
}

impl PhotoSource for ApplePhotosSource {
    fn source_name(&self) -> String {
        "apple-photos".into()
    }

    fn fetch(&self, item: &SourceItem, dest: &Path, _on_bytes: &(dyn Fn(u64) + Sync)) -> Result<(), String> {
        let reference = item.reference.downcast_ref::<AppleRef>().ok_or("not an Apple Photos item")?;
        let resource = if reference.edited { DeviceResource::Edited } else { DeviceResource::Original };
        if self.library.materialize(&reference.asset.id, &dest.to_string_lossy(), resource) {
            Ok(())
        } else {
            Err("could not read the file from the Photos library".into())
        }
    }

    fn fetch_clip(&self, item: &SourceItem, dest: &Path) -> Result<bool, String> {
        let reference = item.reference.downcast_ref::<AppleRef>().ok_or("not an Apple Photos item")?;
        Ok(self.library.materialize(&reference.asset.id, &dest.to_string_lossy(), DeviceResource::LiveClip))
    }
}

pub fn sidecar_from_apple(asset: &DeviceAsset, facts: &PreparedFacts, imported_at_ms: i64) -> SidecarData {
    SidecarData {
        rating: asset.favorite.then_some(5),
        wall_ms: Some(facts.resolved.wall_ms),
        offset_minutes: facts.resolved.offset_minutes,
        latitude: facts.latitude,
        longitude: facts.longitude,
        source: "apple-photos".into(),
        date_source: Some(facts.resolved.source.label().into()),
        imported_at_utc_ms: Some(imported_at_ms),
        created_at_utc_ms: Some((asset.created_seconds * 1000.0) as i64),
        original_file_name: Some(asset.file_name.clone()),
        device_asset_id: Some(asset.id.clone()),
        visibility: Some(if asset.hidden { "hidden" } else { "timeline" }.into()),
        duration_seconds: asset.duration_seconds.or(facts.duration_seconds),
        ..Default::default()
    }
}

pub fn edited_name_of(asset: &DeviceAsset) -> String {
    let extension = Path::new(asset.edited_file_name.as_deref().unwrap_or(&asset.file_name)).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let stem = Path::new(&asset.file_name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    format!("{stem}-edited{}", if extension.is_empty() { ".jpg" } else { &extension })
}

/// What to import from a read library: every asset (the hidden ones into the hidden library), each
/// edited version too when `include_edited`, and the albums that hold any of them.
pub fn apple_plan(assets: &[DeviceAsset], albums: &[(DeviceAlbum, Vec<String>)], include_edited: bool, import_albums: bool) -> PhotoImportPlan {
    let imported_at = chrono::Utc::now().timestamp_millis();
    let mut items = Vec::new();
    let mut keys = std::collections::HashSet::new();
    for asset in assets {
        let library = if asset.hidden { LibraryRef::named(DEFAULT_HIDDEN_LIBRARY_NAME) } else { LibraryRef::main() };
        keys.insert(asset.id.clone());
        let created_at = Some((asset.created_seconds * 1000.0) as i64);
        let shared = asset.clone();
        items.push(SourceItem {
            key: asset.id.clone(),
            file_name: asset.file_name.clone(),
            size: None,
            library: library.clone(),
            item_id: Some(item_id_from_local_identifier(&asset.id)),
            content_key: None,
            is_video: asset.is_video,
            favorite: asset.favorite,
            has_clip: asset.is_live_photo && !asset.is_video,
            clip_extension: ".mov".into(),
            created_at,
            latitude: asset.latitude,
            longitude: asset.longitude,
            reference: Arc::new(AppleRef { asset: asset.clone(), edited: false }),
            sidecar: Arc::new(move |facts| sidecar_from_apple(&shared, facts, imported_at)),
        });
        if include_edited && asset.edited_file_name.is_some() {
            let shared = asset.clone();
            items.push(SourceItem {
                key: format!("{}#edited", asset.id),
                file_name: edited_name_of(asset),
                size: None,
                library,
                item_id: Some(item_id_from_local_identifier(&format!("{}#edited", asset.id))),
                content_key: None,
                is_video: asset.is_video,
                favorite: asset.favorite,
                has_clip: false,
                clip_extension: ".mov".into(),
                created_at,
                latitude: asset.latitude,
                longitude: asset.longitude,
                reference: Arc::new(AppleRef { asset: asset.clone(), edited: true }),
                sidecar: Arc::new(move |facts| sidecar_from_apple(&shared, facts, imported_at)),
            });
        }
    }
    let hidden: std::collections::HashSet<&String> = assets.iter().filter(|a| a.hidden).map(|a| &a.id).collect();
    PhotoImportPlan {
        items,
        albums: if import_albums {
            albums
                .iter()
                .filter_map(|(album, ids)| {
                    let members: Vec<String> = ids.iter().filter(|id| keys.contains(*id) && !hidden.contains(id)).cloned().collect();
                    (!members.is_empty()).then(|| AlbumPlan { name: album.title.clone(), item_keys: members, details: json!({"localIdentifier": album.id}), ..Default::default() })
                })
                .collect()
        } else {
            Vec::new()
        },
        problems: Vec::new(),
    }
}

pub struct ApplePhotosImport {
    pub import: Arc<PhotoImport>,
    app: Arc<VaultApp>,
    library: Arc<DeviceLibrarySlot>,
}

impl ApplePhotosImport {
    pub fn new(app: Arc<VaultApp>, library: Arc<DeviceLibrarySlot>, faces: Option<Arc<dyn FaceImportHook>>, semantic: Option<Arc<dyn SemanticImportHook>>, duplicates_enabled: Arc<dyn Fn() -> bool + Send + Sync>) -> Arc<ApplePhotosImport> {
        Arc::new(ApplePhotosImport { import: PhotoImport::new(app.clone(), OWNER, "Apple Photos", "Apple Photos library", faces, semantic, duplicates_enabled), app, library })
    }

    /// Carries on a run that was under way when the app last stopped, if there was one.
    pub fn resume(self: &Arc<Self>) {
        if self.import.is_running() {
            return;
        }
        let c = &self.import.controller;
        let Some(job) = self.import.jobs().load().filter(|j| j["vaultId"].as_str() == Some(self.app.session.vault_id.as_str())) else { return c.nothing_to_resume() };
        if let Some(workers) = job["workers"].as_u64() {
            c.set_workers(workers as usize);
        }
        let (hidden, edited, albums, batch_id) = (job["hidden"] != Value::Bool(false), job["edited"] == Value::Bool(true), job["albums"] != Value::Bool(false), job["batchId"].as_str().unwrap_or_default().to_string());
        let me = self.clone();
        self.import.spawn_run(true, move |_| Box::pin(async move { me.run(hidden, edited, albums, batch_id).await }));
    }

    pub fn begin(self: &Arc<Self>, include_hidden: bool, include_edited: bool, import_albums: bool, workers: usize) {
        if self.import.is_running() {
            return;
        }
        self.import.controller.set_workers(workers);
        let batch_id = self.import.controller.new_batch_id();
        let me = self.clone();
        self.import.spawn_run(false, move |_| {
            Box::pin(async move {
                let job: Map<String, Value> = Map::from_iter([
                    ("vaultId".to_string(), json!(me.app.session.vault_id)),
                    ("batchId".to_string(), json!(batch_id)),
                    ("workers".to_string(), json!(me.import.controller.workers())),
                    ("hidden".to_string(), json!(include_hidden)),
                    ("edited".to_string(), json!(include_edited)),
                    ("albums".to_string(), json!(import_albums)),
                ]);
                me.import.jobs().save(&job);
                me.run(include_hidden, include_edited, import_albums, batch_id).await
            })
        });
    }

    async fn run(self: Arc<Self>, include_hidden: bool, include_edited: bool, import_albums: bool, batch_id: String) -> Result<(), String> {
        let import = self.import.clone();
        let cancelled = import.controller.cancel_token();
        import.discover("Asking for access to Photos", None);
        let library = self.library.get().ok_or("The Photos library is not available here.")?;
        let asking = library.clone();
        let status = tokio::task::spawn_blocking(move || asking.authorization(true)).await.map_err(|e| e.to_string())?;
        if !matches!(status, DeviceAuthStatus::Authorized | DeviceAuthStatus::Limited) {
            return Err(if status == DeviceAuthStatus::Unavailable { "The Photos library is not available here." } else { "Bunkerli Photos has no access to your Photos library. Allow it in System Settings > Privacy & Security > Photos." }.into());
        }
        if cancelled.is_cancelled() {
            return Ok(import.stopped_early());
        }
        import.discover("Reading the library", None);
        let reading = library.clone();
        let assets = tokio::task::spawn_blocking(move || reading.all_assets(include_hidden)).await.map_err(|e| e.to_string())?;
        let mut albums: Vec<(DeviceAlbum, Vec<String>)> = Vec::new();
        if import_albums {
            let listing = library.clone();
            let listed = tokio::task::spawn_blocking(move || listing.albums()).await.map_err(|e| e.to_string())?;
            for (i, album) in listed.iter().enumerate() {
                if cancelled.is_cancelled() {
                    return Ok(import.stopped_early());
                }
                import.discover(&format!("Reading albums ({} of {})", i + 1, listed.len()), None);
                let (reading, id) = (library.clone(), album.id.clone());
                albums.push((album.clone(), tokio::task::spawn_blocking(move || reading.album_asset_ids(&id)).await.map_err(|e| e.to_string())?));
            }
        }
        if cancelled.is_cancelled() {
            return Ok(import.stopped_early());
        }
        let mut plan = apple_plan(&assets, &albums, include_edited, import_albums);
        if assets.is_empty() {
            plan.problems.push("No photos were found in the library.".into());
        }
        if status == DeviceAuthStatus::Limited {
            plan.problems.push("Bunkerli Photos can only see the part of the library you chose to share with it.".into());
        }
        import.execute(plan, Arc::new(ApplePhotosSource { library }), None, import_albums, batch_id, "applephotos").await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(id: &str, name: &str) -> DeviceAsset {
        DeviceAsset { id: id.into(), file_name: name.into(), created_seconds: 1_700_000_000.0, is_video: false, is_live_photo: false, favorite: false, latitude: None, longitude: None, duration_seconds: None, hidden: false, edited_file_name: None }
    }

    #[test]
    fn the_plan_follows_the_library() {
        let mut live = asset("L", "IMG_2.HEIC");
        live.is_live_photo = true;
        let mut hidden = asset("H", "IMG_3.jpg");
        hidden.hidden = true;
        let mut edited = asset("E", "IMG_4.jpg");
        edited.edited_file_name = Some("FullSizeRender.jpg".into());
        let assets = vec![asset("A", "IMG_1.jpg"), live, hidden, edited];
        let album = DeviceAlbum { id: "al".into(), title: "Trip".into() };
        let plan = apple_plan(&assets, &[(album, vec!["A".into(), "H".into(), "missing".into()])], true, true);
        assert_eq!(plan.items.len(), 5, "the edited version is a second item");
        assert_eq!(plan.items[0].item_id.as_deref(), Some(item_id_from_local_identifier("A").as_str()), "the same id the device backup gives");
        assert!(plan.items[1].has_clip && !plan.items[0].has_clip);
        assert_eq!(plan.items[2].library, LibraryRef::named("Hidden"));
        assert_eq!(plan.items[4].file_name, "IMG_4-edited.jpg");
        assert_eq!(plan.items[4].key, "E#edited");
        assert_eq!(plan.albums.len(), 1);
        assert_eq!(plan.albums[0].item_keys, ["A"], "hidden and unknown assets are not in albums");
        assert!(apple_plan(&assets, &[], false, false).items.len() == 4);
    }
}
