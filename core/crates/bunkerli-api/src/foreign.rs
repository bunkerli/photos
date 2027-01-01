//! The traits the host app implements (Swift on Apple) and hands to the core. Uniffi generates
//! the glue that calls into a foreign implementation; it runs only from the host, so this file is
//! outside the coverage gate (features.md, "Rust core test coverage").

use crate::*;

/// Hears a background job's passes, from a background thread.
#[uniffi::export(with_foreign)]
pub trait JobListener: Send + Sync {
    /// The running pass has done `done` of the `total` things it found to do (counted within this
    /// pass: the new commits, the photos still to read).
    fn progressed(&self, done: u64, total: u64);
    /// A pass ended.
    fn ended(&self);
}

/// The device's own photo library (PhotoKit on Apple). Called from background threads; each call
/// may wait (an iCloud-only original downloads in `materialize`).
#[uniffi::export(with_foreign)]
pub trait DevicePhotosHost: Send + Sync {
    /// Everything created on or after `cursor_seconds` (all of it for none), oldest first.
    fn changes_since(&self, cursor_seconds: Option<f64>) -> Vec<DeviceAssetInfo>;
    /// Every photo and video, oldest first; with `include_hidden` the Hidden album's too.
    fn all_assets(&self, include_hidden: bool) -> Vec<DeviceAssetInfo>;
    /// Writes the asset's `resource` ("original", "liveClip" or "edited") to `destination`.
    fn materialize(&self, id: String, destination: String, resource: String) -> bool;
    /// Writes a small JPEG of the asset to `destination` from what is on the device. False when
    /// there is none.
    fn thumbnail(&self, id: String, destination: String) -> bool;
    /// "authorized", "limited", "denied", "notDetermined" or "unavailable"; with `ask`, the
    /// system prompt is shown first if it has not been answered.
    fn authorization(&self, ask: bool) -> String;
    /// The albums the person made.
    fn albums(&self) -> Vec<DeviceAlbumInfo>;
    /// The ids of the assets in album `id`.
    fn album_asset_ids(&self, id: String) -> Vec<String>;
    /// What the person calls this device, for the history; empty when unknown.
    fn device_name(&self) -> String;
}

/// The platform's keychain item for the importers: one string, kept by the app.
#[uniffi::export(with_foreign)]
pub trait SecretVault: Send + Sync {
    fn read(&self) -> Option<String>;
    /// Writes the item; none deletes it.
    fn write(&self, value: Option<String>);
}

/// Called each time a change meets what a live query depends on, from whichever thread made or
/// noticed the change. The listener fetches its result again; nothing is pushed.
#[uniffi::export(with_foreign)]
pub trait ChangeListener: Send + Sync {
    fn changed(&self);
}

/// Hears when the window has made as many requests as it may without asking.
#[uniffi::export(with_foreign)]
pub trait MirrorReadsListener: Send + Sync {
    fn paused(&self, requests: u64);
}

/// The host's face finder (Vision and the face model, on Apple). Called from a background
/// thread, one picture at a time.
#[uniffi::export(with_foreign)]
pub trait FaceAnalyzerHost: Send + Sync {
    /// The embedder in use, or none when this device cannot analyse faces.
    fn model(&self) -> Option<String>;
    /// The faces in the picture at `path`, or in the encoded picture `bytes` when given.
    fn analyze(&self, path: Option<String>, bytes: Option<Vec<u8>>, max_side: u32) -> Option<FaceAnalysisInfo>;
}

/// Told, from a background thread, how a thumbnail request ended.
#[uniffi::export(with_foreign)]
pub trait TileSink: Send + Sync {
    fn loaded(&self, hash: String, path: String);
    /// The grid is scrolling fast: ask again once it settles.
    fn deferred(&self);
    fn failed(&self, hash: String, message: String);
}

/// Told, from a background thread, how a viewer original ends.
#[uniffi::export(with_foreign)]
pub trait OriginalSink: Send + Sync {
    /// The download began, as opposed to waiting its turn.
    fn started(&self);
    fn loaded(&self, path: String);
    fn failed(&self, message: String);
    /// The photo is in the Hidden library now and this is another: show a placeholder.
    fn withheld(&self);
}

/// Called, from a background thread, whenever the library's photos may have changed: call `reload`.
#[uniffi::export(with_foreign)]
pub trait LibraryListener: Send + Sync {
    fn changed(&self);
}

/// The host's own decoders (ImageIO and AVFoundation on Apple): draws a JPEG thumbnail of a file.
#[uniffi::export(with_foreign)]
pub trait HostThumbnailer: Send + Sync {
    /// Returns what the file says about itself, or none if it could not be drawn.
    fn render(&self, source: String, output: String, video: bool, max_side: u32) -> Option<NativeThumbnailInfo>;
    /// Draws the first page of a PDF on white; false if it could not.
    fn render_pdf(&self, source: String, output: String, max_side: u32) -> bool;
}

/// The host's two halves of the search model (ONNX Runtime on Apple). Called from background
/// threads, one at a time.
#[uniffi::export(with_foreign)]
pub trait SemanticEncoderHost: Send + Sync {
    /// The image model's raw output (512 values) for a 3×224×224 planar RGB tensor.
    fn encode_image(&self, pixels: Vec<f32>) -> Option<Vec<f32>>;
    /// The text model's raw output (512 values) for 77 token ids and their attention mask.
    fn encode_text(&self, input_ids: Vec<i32>, attention_mask: Vec<i32>) -> Option<Vec<f32>>;
    /// The tokenizer's `tokenizer.json`.
    fn tokenizer(&self) -> Option<String>;
}
