//! The search model run in the core (`onnx` feature): TinyCLIP's image and text graphs from a
//! folder (`image.onnx`, `text.onnx`, `tokenizer.json`, as `models/semantic/`), on ONNX Runtime
//! loaded at run time, on the CPU, one at a time. The same runtime as the Apple apps' host
//! encoder, so a vector made on one device matches a query encoded on another.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use ort::environment::Environment;
use ort::session::Session;
use ort::value::Tensor;

use crate::semantic_search::SemanticEncoder;

pub struct OnnxSemanticEncoder {
    environment: &'static Environment,
    dir: PathBuf,
    image: Mutex<Option<Session>>,
    text: Mutex<Option<Session>>,
}

static ENVIRONMENT: OnceLock<Result<Environment, String>> = OnceLock::new();

/// ONNX Runtime, started the first time. Android loads it from `library` (a file name the system
/// finds, or a path); elsewhere it is linked in and `library` is unused.
fn environment(library: &str) -> Result<&'static Environment, String> {
    ENVIRONMENT
        .get_or_init(|| {
            #[cfg(any(target_os = "android", target_os = "linux", target_os = "windows"))]
            let builder = ort::init_from(library).map_err(|e| format!("ONNX Runtime did not load: {e}"));
            #[cfg(not(any(target_os = "android", target_os = "linux", target_os = "windows")))]
            let builder: Result<_, String> = {
                let _ = library;
                Ok(ort::init())
            };
            builder.and_then(|b| b.build().map_err(|e| format!("ONNX Runtime did not start: {e}")))
        })
        .as_ref()
        .map_err(Clone::clone)
}

impl OnnxSemanticEncoder {
    /// The models in `dir`, run on the ONNX Runtime library `library` (on Android
    /// `libonnxruntime.so`, which the app ships). Fails when a file is missing.
    pub fn new(dir: &Path, library: &str) -> Result<OnnxSemanticEncoder, String> {
        for name in ["image.onnx", "text.onnx", "tokenizer.json"] {
            if !dir.join(name).is_file() {
                return Err(format!("the search model's {name} is not in this build"));
            }
        }
        let environment = environment(library)?;
        Ok(OnnxSemanticEncoder { environment, dir: dir.to_path_buf(), image: Mutex::new(None), text: Mutex::new(None) })
    }

    fn session(&self, name: &str, inputs: &[&str], output: &str) -> Result<Session, String> {
        let builder = Session::builder(self.environment).map_err(|e| e.to_string())?;
        let mut builder = builder.with_intra_threads(2).map_err(|e| e.to_string())?;
        let session = builder.commit_from_file(self.dir.join(format!("{name}.onnx"))).map_err(|e| e.to_string())?;
        let mut names: Vec<&str> = session.inputs().iter().map(|i| i.name()).collect();
        names.sort_unstable();
        let mut wanted = inputs.to_vec();
        wanted.sort_unstable();
        if names != wanted || !session.outputs().iter().any(|o| o.name() == output) {
            return Err(format!("unexpected semantic {name} model contract"));
        }
        Ok(session)
    }

    fn run(
        &self,
        slot: &Mutex<Option<Session>>,
        name: &str,
        output: &str,
        inputs: Vec<(&'static str, ort::value::DynValue)>,
    ) -> Result<Vec<f32>, String> {
        let mut slot = slot.lock().unwrap();
        if slot.is_none() {
            let names: Vec<&str> = inputs.iter().map(|(n, _)| *n).collect();
            *slot = Some(self.session(name, &names, output)?);
        }
        let session = slot.as_mut().unwrap();
        let outputs = session.run(inputs).map_err(|e| e.to_string())?;
        let (_, values) = outputs[output].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
        Ok(values.to_vec())
    }
}

impl SemanticEncoder for OnnxSemanticEncoder {
    fn encode_image(&self, pixels: Vec<f32>) -> Option<Vec<f32>> {
        let result = Tensor::from_array(([1usize, 3, 224, 224], pixels))
            .map_err(|e| e.to_string())
            .and_then(|t| self.run(&self.image, "image", "image_embeds", vec![("pixel_values", t.into_dyn())]));
        result.map_err(|e| log::warn!("search image model: {e}")).ok()
    }

    fn encode_text(&self, input_ids: Vec<i32>, attention_mask: Vec<i32>) -> Option<Vec<f32>> {
        let n = input_ids.len();
        let result = Tensor::from_array(([1usize, n], input_ids))
            .and_then(|ids| Tensor::from_array(([1usize, n], attention_mask)).map(|mask| (ids, mask)))
            .map_err(|e| e.to_string())
            .and_then(|(ids, mask)| {
                self.run(&self.text, "text", "text_embeds", vec![("input_ids", ids.into_dyn()), ("attention_mask", mask.into_dyn())])
            });
        result.map_err(|e| log::warn!("search text model: {e}")).ok()
    }

    fn tokenizer(&self) -> Option<String> {
        std::fs::read_to_string(self.dir.join("tokenizer.json")).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_models_encode_text_and_an_image() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../models/semantic");
        let runtime = std::env::var("ORT_DYLIB_PATH").unwrap_or_default();
        let encoder = OnnxSemanticEncoder::new(&dir, &runtime).unwrap();
        let image = encoder.encode_image(vec![0.0; 3 * 224 * 224]).unwrap();
        let text = encoder.encode_text(vec![49406, 1929, 49407], vec![1, 1, 1]).unwrap();
        assert_eq!(image.len(), text.len());
        assert!(!image.is_empty());
    }
}
