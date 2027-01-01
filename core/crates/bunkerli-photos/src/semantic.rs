//! Search vectors (`models/semantic_vector.dart`, `clip_tokenizer.dart`,
//! `semantic_image_preprocessor.dart`): a library's `.search.v1` index holds one record per photo,
//! keyed like the photo's own record, with the thumbnail's content hash and the encoded vector;
//! the query side turns text into the model's tokens.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Mutex;

use image::{DynamicImage, ImageDecoder, ImageReader, imageops::FilterType};
use serde_json::{Value, json};
use unicode_normalization::UnicodeNormalization;

/// The model the vectors come from: TinyCLIP, its text and image towers, 512 values each.
pub const MODEL_ID: &str = "tinyclip-vit-8m16-text-3m-yfcc15m-int8-9463a9c-pse1";
pub const DIMENSIONS: usize = 512;
pub const IMAGE_SIDE: u32 = 224;
pub const IMAGE_VALUES: usize = 3 * (IMAGE_SIDE as usize) * (IMAGE_SIDE as usize);

/// The edit that adds the search vector of the photo with record key `key`, made from its
/// thumbnail `thumb_hash`.
pub fn create_semantic_op(key: &str, thumb_hash: &str, payload: &[u8]) -> Value {
    json!({"op": "create", "record": {"key": key, "thumb": thumb_hash, "vec": hex::encode(payload)}})
}

pub fn delete_semantic_op(key: &str) -> Value {
    json!({"op": "delete", "key": key})
}

const MAGIC: [u8; 4] = [0x50, 0x53, 0x45, 0x31];
const HEADER: usize = 16;

/// One photo's vector, quantized to signed bytes with one scale (`SemanticVectorFile`).
#[derive(Clone, Debug, PartialEq)]
pub struct SemanticVectorFile {
    pub model: String,
    pub content_hash: String,
    pub scale: f32,
    pub values: Vec<u8>,
}

impl SemanticVectorFile {
    pub fn dimensions(&self) -> usize {
        self.values.len()
    }

    pub fn quantize(model: &str, content_hash: &str, embedding: &[f32]) -> Option<SemanticVectorFile> {
        if model.is_empty() || content_hash.is_empty() || embedding.is_empty() || embedding.len() > 0xffff {
            return None;
        }
        let mut squared = 0.0f64;
        for v in embedding {
            if !v.is_finite() {
                return None;
            }
            squared += (*v as f64) * (*v as f64);
        }
        let norm = squared.sqrt();
        if !norm.is_finite() || norm == 0.0 {
            return None;
        }
        let max_abs = embedding.iter().map(|v| (*v as f64 / norm).abs()).fold(0.0, f64::max);
        let scale = max_abs / 127.0;
        let values = embedding.iter().map(|v| ((*v as f64 / norm / scale).round().clamp(-127.0, 127.0) as i64 & 0xff) as u8).collect();
        Some(SemanticVectorFile { model: model.into(), content_hash: content_hash.into(), scale: scale as f32, values })
    }

    pub fn encode(&self) -> Vec<u8> {
        let (model, hash) = (self.model.as_bytes(), self.content_hash.as_bytes());
        let mut out = Vec::with_capacity(HEADER + model.len() + hash.len() + self.values.len());
        out.extend_from_slice(&MAGIC);
        out.push(1);
        out.push(0);
        out.extend_from_slice(&(self.values.len() as u16).to_le_bytes());
        out.extend_from_slice(&(model.len() as u16).to_le_bytes());
        out.extend_from_slice(&(hash.len() as u16).to_le_bytes());
        out.extend_from_slice(&self.scale.to_le_bytes());
        out.extend_from_slice(model);
        out.extend_from_slice(hash);
        out.extend_from_slice(&self.values);
        out
    }

    pub fn try_decode(encoded: &[u8]) -> Option<SemanticVectorFile> {
        if encoded.len() < HEADER || encoded[..4] != MAGIC || encoded[4] != 1 || encoded[5] != 0 {
            return None;
        }
        let u16_at = |i: usize| u16::from_le_bytes([encoded[i], encoded[i + 1]]) as usize;
        let (dimensions, model_len, hash_len) = (u16_at(6), u16_at(8), u16_at(10));
        let scale = f32::from_le_bytes([encoded[12], encoded[13], encoded[14], encoded[15]]);
        if dimensions == 0 || model_len == 0 || hash_len == 0 || encoded.len() != HEADER + model_len + hash_len + dimensions || !scale.is_finite() || scale <= 0.0 {
            return None;
        }
        let model = std::str::from_utf8(&encoded[HEADER..HEADER + model_len]).ok()?.to_string();
        let content_hash = std::str::from_utf8(&encoded[HEADER + model_len..HEADER + model_len + hash_len]).ok()?.to_string();
        let values = encoded[HEADER + model_len + hash_len..].to_vec();
        if values.iter().all(|v| *v == 0) {
            return None;
        }
        Some(SemanticVectorFile { model, content_hash, scale, values })
    }
}

/// Scales `values` to unit length; none when they are empty, not finite or all zero.
pub fn normalized(values: &[f32]) -> Option<Vec<f32>> {
    let mut squared = 0.0f64;
    for v in values {
        if !v.is_finite() {
            return None;
        }
        squared += (*v as f64) * (*v as f64);
    }
    let norm = squared.sqrt();
    if !norm.is_finite() || norm == 0.0 {
        return None;
    }
    Some(values.iter().map(|v| (*v as f64 / norm) as f32).collect())
}

/// CLIP's byte-level BPE tokenizer (`ClipTokenizer`), read from the model's `tokenizer.json`.
pub struct ClipTokenizer {
    vocabulary: HashMap<String, i32>,
    merge_ranks: HashMap<(String, String), usize>,
    byte_encoder: HashMap<u8, char>,
    pieces: fancy_regex::Regex,
    cache: Mutex<HashMap<String, Vec<String>>>,
}

pub const BOS: i32 = 49406;
pub const EOS: i32 = 49407;
pub const SEQUENCE_LENGTH: usize = 77;

impl ClipTokenizer {
    pub fn from_json(source: &str) -> Result<ClipTokenizer, String> {
        let decoded: Value = serde_json::from_str(source).map_err(|e| e.to_string())?;
        let model = decoded.get("model").and_then(Value::as_object).ok_or("Invalid CLIP tokenizer")?;
        let raw_vocabulary = model.get("vocab").and_then(Value::as_object).ok_or("Invalid CLIP tokenizer model")?;
        let raw_merges = model.get("merges").and_then(Value::as_array).ok_or("Invalid CLIP tokenizer model")?;
        let mut vocabulary = HashMap::with_capacity(raw_vocabulary.len());
        for (k, v) in raw_vocabulary {
            vocabulary.insert(k.clone(), v.as_i64().ok_or("Invalid CLIP vocabulary")? as i32);
        }
        if vocabulary.get("<|startoftext|>") != Some(&BOS) || vocabulary.get("<|endoftext|>") != Some(&EOS) {
            return Err("Unexpected CLIP special tokens".into());
        }
        let mut merge_ranks = HashMap::with_capacity(raw_merges.len());
        for (rank, raw) in raw_merges.iter().enumerate() {
            let pair = match raw {
                Value::Array(a) if a.len() == 2 && a.iter().all(Value::is_string) => (a[0].as_str().unwrap().to_string(), a[1].as_str().unwrap().to_string()),
                Value::String(s) => {
                    let parts: Vec<&str> = s.split(' ').collect();
                    if parts.len() != 2 {
                        return Err("Invalid CLIP merge".into());
                    }
                    (parts[0].to_string(), parts[1].to_string())
                }
                _ => return Err("Invalid CLIP merge".into()),
            };
            merge_ranks.insert(pair, rank);
        }
        let pieces = fancy_regex::Regex::new(r"(?i)<\|startoftext\|>|<\|endoftext\|>|'s|'t|'re|'ve|'m|'ll|'d|\p{L}+|\p{N}|[^\s\p{L}\p{N}]+").map_err(|e| e.to_string())?;
        Ok(ClipTokenizer { vocabulary, merge_ranks, byte_encoder: byte_encoder(), pieces, cache: Mutex::new(HashMap::new()) })
    }

    /// The token ids and attention mask of `text`, padded with the end token to 77.
    pub fn encode(&self, text: &str) -> Result<(Vec<i32>, Vec<i32>), String> {
        let collapsed: String = text.nfc().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        let mut ids = vec![BOS];
        'pieces: for found in self.pieces.find_iter(&collapsed) {
            let piece = found.map_err(|e| e.to_string())?.as_str();
            let encoded: String = piece.bytes().map(|b| self.byte_encoder[&b]).collect();
            for token in self.bpe(&encoded) {
                let id = *self.vocabulary.get(&token).ok_or_else(|| format!("Unknown CLIP token: {token}"))?;
                ids.push(id);
                if ids.len() == SEQUENCE_LENGTH - 1 {
                    break 'pieces;
                }
            }
        }
        ids.push(EOS);
        let used = ids.len();
        ids.resize(SEQUENCE_LENGTH, EOS);
        let mut mask = vec![1; used];
        mask.resize(SEQUENCE_LENGTH, 0);
        Ok((ids, mask))
    }

    fn bpe(&self, token: &str) -> Vec<String> {
        if let Some(hit) = self.cache.lock().unwrap().get(token) {
            return hit.clone();
        }
        let mut word: Vec<String> = token.chars().map(String::from).collect();
        if let Some(last) = word.last_mut() {
            last.push_str("</w>");
        }
        while word.len() > 1 {
            let mut best: Option<(usize, usize)> = None;
            for i in 0..word.len() - 1 {
                if let Some(rank) = self.merge_ranks.get(&(word[i].clone(), word[i + 1].clone())) {
                    if best.is_none_or(|(_, r)| *rank < r) {
                        best = Some((i, *rank));
                    }
                }
            }
            let Some((at, _)) = best else { break };
            let (a, b) = (word[at].clone(), word[at + 1].clone());
            let mut merged = Vec::with_capacity(word.len());
            let mut i = 0;
            while i < word.len() {
                if i < word.len() - 1 && word[i] == a && word[i + 1] == b {
                    merged.push(format!("{a}{b}"));
                    i += 2;
                } else {
                    merged.push(word[i].clone());
                    i += 1;
                }
            }
            word = merged;
        }
        self.cache.lock().unwrap().insert(token.to_string(), word.clone());
        word
    }
}

fn byte_encoder() -> HashMap<u8, char> {
    let mut bytes: Vec<u32> = (33..=126).chain(161..=172).chain(174..=255).collect();
    let mut characters = bytes.clone();
    let mut extra = 0;
    for value in 0..256u32 {
        if bytes.contains(&value) {
            continue;
        }
        bytes.push(value);
        characters.push(256 + extra);
        extra += 1;
    }
    bytes.into_iter().zip(characters).map(|(b, c)| (b as u8, char::from_u32(c).unwrap())).collect()
}

const MEAN: [f32; 3] = [0.481_454_66, 0.457_827_5, 0.408_210_73];
const STANDARD_DEVIATION: [f32; 3] = [0.268_629_54, 0.261_302_58, 0.275_777_11];

/// The image model's input from an encoded picture (`semanticImageTensor`): turned upright, the
/// short side scaled to 224 with a cubic filter, the middle 224 square, normalized per channel,
/// planar RGB.
pub fn semantic_image_tensor(encoded: &[u8]) -> Result<Vec<f32>, String> {
    let unsupported = || "Unsupported semantic-search image".to_string();
    let mut decoder = ImageReader::new(Cursor::new(encoded)).with_guessed_format().map_err(|_| unsupported())?.into_decoder().map_err(|_| unsupported())?;
    let orientation = decoder.orientation().ok();
    let mut decoded = DynamicImage::from_decoder(decoder).map_err(|_| unsupported())?;
    if let Some(orientation) = orientation {
        decoded.apply_orientation(orientation);
    }
    let (w, h) = (decoded.width(), decoded.height());
    if w == 0 || h == 0 {
        return Err(unsupported());
    }
    let width = if w <= h { IMAGE_SIDE } else { (w as f64 * IMAGE_SIDE as f64 / h as f64).floor() as u32 };
    let height = if h <= w { IMAGE_SIDE } else { (h as f64 * IMAGE_SIDE as f64 / w as f64).floor() as u32 };
    let resized = decoded.resize_exact(width, height, FilterType::CatmullRom).to_rgb8();
    let (left, top) = ((resized.width() - IMAGE_SIDE) / 2, (resized.height() - IMAGE_SIDE) / 2);
    let side = IMAGE_SIDE as usize;
    let plane = side * side;
    let mut out = vec![0f32; IMAGE_VALUES];
    for y in 0..side {
        for x in 0..side {
            let pixel = resized.get_pixel(left + x as u32, top + y as u32);
            let offset = y * side + x;
            for c in 0..3 {
                out[c * plane + offset] = (pixel[c] as f32 / 255.0 - MEAN[c]) / STANDARD_DEVIATION[c];
            }
        }
    }
    Ok(out)
}
