//! Photo search (`SearchScreen`, `PhotoSearchButton`, `PhotoSearchSettingsGroup`): the switches,
//! whether the index is still being built, the search itself, and the models the host runs.

use crate::foreign::*;
use std::sync::Arc;

use bunkerli_app::jobs::CancelToken;
use bunkerli_photos::semantic_search::SemanticEncoder;

use crate::{ApiError, LibraryListener, PhotoInfo, PhotosApp};

struct HostEncoder(Arc<dyn SemanticEncoderHost>);

impl SemanticEncoder for HostEncoder {
    fn encode_image(&self, pixels: Vec<f32>) -> Option<Vec<f32>> {
        self.0.encode_image(pixels)
    }

    fn encode_text(&self, input_ids: Vec<i32>, attention_mask: Vec<i32>) -> Option<Vec<f32>> {
        self.0.encode_text(input_ids, attention_mask)
    }

    fn tokenizer(&self) -> Option<String> {
        self.0.tokenizer()
    }
}

/// Where photo search stands, for its button, screen and Settings group.
#[derive(Clone, Debug, uniffi::Record)]
pub struct PhotoSearchInfo {
    pub enabled: bool,
    pub only_while_charging: bool,
    /// Most of the current library's vectors are still to be made.
    pub rebuilding: bool,
    pub scan_done: Option<u64>,
    pub scan_total: Option<u64>,
    pub model_error: Option<String>,
}

fn failed(message: String) -> ApiError {
    ApiError::Failed { message }
}

#[uniffi::export]
impl PhotosApp {
    /// Hands over the search models. Call before `start_jobs`.
    pub fn set_search_encoder(&self, encoder: Arc<dyn SemanticEncoderHost>) {
        self.search.encoder.set(Arc::new(HostEncoder(encoder)));
    }

    /// Runs the search models in the core: `dir` holds `image.onnx`, `text.onnx` and
    /// `tokenizer.json`, and `runtime` is the ONNX Runtime library to load (`libonnxruntime.so` on
    /// Android). Fails in builds without the `onnx` feature, or when a model file is missing.
    /// Call before `start_jobs`.
    pub fn set_search_models(&self, dir: String, runtime: String) -> Result<(), ApiError> {
        #[cfg(feature = "onnx")]
        {
            let encoder = bunkerli_photos::semantic_onnx::OnnxSemanticEncoder::new(std::path::Path::new(&dir), &runtime).map_err(failed)?;
            self.search.encoder.set(Arc::new(encoder));
            Ok(())
        }
        #[cfg(not(feature = "onnx"))]
        {
            let _ = (dir, runtime);
            Err(failed("this build runs the search models on the host".into()))
        }
    }

    pub async fn photo_search(self: Arc<Self>) -> PhotoSearchInfo {
        crate::blocking(move || {
            let domain = self.domain_now();
            let controller = self.search.controller_for(&domain.library.lib);
            let progress = controller.scan_progress();
            let photos = domain.library.view().photos.clone();
            PhotoSearchInfo {
                enabled: self.search.enabled(),
                only_while_charging: self.search.only_while_charging(),
                rebuilding: self.search.enabled() && controller.is_rebuilding(&photos),
                scan_done: progress.map(|p| p.done as u64),
                scan_total: progress.map(|p| p.total as u64),
                model_error: self.search.model_error(),
            }
        })
        .await
    }

    pub async fn set_photo_search(self: Arc<Self>, enabled: bool) -> Result<(), ApiError> {
        crate::blocking(move || {
            self.search.set_enabled(enabled).map_err(failed)
        })
        .await
    }

    pub fn set_photo_search_only_while_charging(&self, on: bool) -> Result<(), ApiError> {
        self.search.set_only_while_charging(on).map_err(failed)
    }

    /// Calls `listener` whenever search's switches, its model or the index of the current library
    /// change.
    pub fn watch_photo_search(&self, listener: Arc<dyn LibraryListener>) {
        let controller = self.search.controller_for(&self.domain_now().library.lib);
        let (a, b) = (listener.clone(), listener);
        *self.search_watch.lock().unwrap() = vec![self.search.listen(Arc::new(move || a.changed())), controller.listen(Arc::new(move || b.changed()))];
    }

    pub fn unwatch_photo_search(&self) {
        self.search_watch.lock().unwrap().clear();
    }

    /// The photos of the current library that best match `query`, best first (slow: call off the
    /// main thread).
    pub async fn search_photos(self: Arc<Self>, query: String) -> Result<Vec<PhotoInfo>, ApiError> {
        crate::blocking(move || {
            let domain = self.domain_now();
            let ids = self.search.search(&domain.library.lib, &query, &CancelToken::new()).map_err(failed)?;
            let photos: Vec<_> = ids.iter().filter_map(|id| domain.library.photo_of_record(id)).collect();
            Ok(self.infos_of(&photos))
        })
        .await
    }
}
