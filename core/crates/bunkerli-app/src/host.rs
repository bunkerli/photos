//! The steps only the host can run: the thumbnail of a file, drawn by the host's decoders from the
//! staged copy. The host is told; it answers with `Ops::step_done` or `Ops::step_failed`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bunkerli_store::ops::{HostSteps, Ops};
use serde_json::{Value, json};

use crate::thumbnailer::{ThumbnailKind, Thumbnailer, render_thumbnail_kind};

/// Longest side of a Files thumbnail: enough for the 40 pt row icon at 3x.
pub const FILE_THUMBNAIL_MAX_SIDE: u32 = 128;

pub struct AppHost {
    dir: PathBuf,
    pub thumbnailer: Mutex<Option<Arc<dyn Thumbnailer>>>,
    ops: Mutex<Option<Ops>>,
}

impl AppHost {
    pub fn new(dir: PathBuf) -> Arc<AppHost> {
        Arc::new(AppHost { dir, thumbnailer: Mutex::new(None), ops: Mutex::new(None) })
    }

    pub fn attach(&self, ops: Ops) {
        *self.ops.lock().unwrap() = Some(ops);
    }

    pub fn set_thumbnailer(&self, thumbnailer: Option<Arc<dyn Thumbnailer>>) {
        *self.thumbnailer.lock().unwrap() = thumbnailer;
    }
}

impl HostSteps for AppHost {
    fn run(&self, op: &str, step: i64, step_type: &str, input: Value, _optional: bool) {
        let Some(ops) = self.ops.lock().unwrap().clone() else { return };
        let (op, thumbnailer, dir) = (op.to_string(), self.thumbnailer.lock().unwrap().clone(), self.dir.clone());
        if step_type != "make_thumbnail" {
            let _ = ops.step_failed(&op, step, &format!("the host cannot run {step_type}"), false);
            return;
        }
        std::thread::spawn(move || {
            let source = input["source"].as_str().unwrap_or("").to_string();
            let kind = input["kind"].as_str().and_then(ThumbnailKind::parse).unwrap_or(ThumbnailKind::Image);
            let _ = std::fs::create_dir_all(&dir);
            let output = dir.join(format!("{op}-{step}.jpg"));
            let result = render_thumbnail_kind(thumbnailer.as_ref(), &source, &output.to_string_lossy(), kind, FILE_THUMBNAIL_MAX_SIDE);
            let out = match result.path {
                Some(path) => json!({"thumb": path}),
                None => json!({}),
            };
            let _ = ops.step_done(&op, step, out.as_object().unwrap());
        });
    }
}
