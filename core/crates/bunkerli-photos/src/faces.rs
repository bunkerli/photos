//! The people feature's stored data and how faces are grouped into people (`faces.dart`,
//! `people_clustering.dart`). Face files and person files are byte-compatible with the Flutter
//! apps'.

use std::collections::{HashMap, HashSet};

use base64::Engine as _;
use serde_json::{Value, json};

pub use super::model::{FACES_FOLDER, PEOPLE_FOLDER};

/// The name of a photo's face file in `<library>/.faces` (the older layout), by the photo's id.
pub fn face_file_name_for(photo_id: &str) -> String {
    format!("{photo_id}.faces")
}

pub fn photo_id_of_face_file(name: &str) -> Option<&str> {
    name.strip_suffix(".faces")
}

/// A random version-4 UUID (`Uuid().v4()`).
pub fn uuid_v4() -> String {
    let mut b = [0u8; 16];
    bunkerli_crypto::rng::fill(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = hex::encode(b);
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

/// A JSON object written in the given key order, as `jsonEncode` of a Dart map literal does.
fn ordered(entries: Vec<(&str, Value)>) -> String {
    let fields: Vec<String> = entries.into_iter().map(|(k, v)| format!("{}:{}", Value::from(k), v)).collect();
    format!("{{{}}}", fields.join(","))
}

/// `(v * 10^digits).round() / 10^digits`, rounding halves away from zero like Dart.
fn round_to(v: f64, factor: f64) -> f64 {
    (v * factor).round() / factor
}

/// A face's place in a picture, as fractions of its width and height with the origin at the top
/// left, so it means the same for a thumbnail and for the original.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceBox {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl FaceBox {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> FaceBox {
        FaceBox { x, y, w, h }
    }

    pub fn center_x(&self) -> f64 {
        self.x + self.w / 2.0
    }

    pub fn center_y(&self) -> f64 {
        self.y + self.h / 2.0
    }

    /// Face size relative to the picture, for choosing the best face to show.
    pub fn size(&self) -> f64 {
        (self.w * self.h).sqrt()
    }

    pub fn to_json(&self) -> Value {
        json!([round_to(self.x, 1e4), round_to(self.y, 1e4), round_to(self.w, 1e4), round_to(self.h, 1e4)])
    }

    pub fn from_json(v: &Value) -> Option<FaceBox> {
        let a = v.as_array()?;
        Some(FaceBox::new(a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?, a.get(3)?.as_f64()?))
    }
}

/// A face vector stored as signed bytes and one scale, so a face costs about a kilobyte in the
/// vault instead of four. Returns the base64 bytes and the scale.
pub fn encode_embedding(vector: &[f32]) -> (String, f64) {
    let largest = vector.iter().fold(0.0f64, |m, v| m.max((*v as f64).abs()));
    if largest == 0.0 {
        return (base64::engine::general_purpose::STANDARD.encode(vec![0u8; vector.len()]), 0.0);
    }
    let bytes: Vec<u8> = vector.iter().map(|v| ((*v as f64) / largest * 127.0).round().clamp(-127.0, 127.0) as i8 as u8).collect();
    (base64::engine::general_purpose::STANDARD.encode(bytes), largest)
}

/// The unit-length vector [encode_embedding] made.
pub fn decode_embedding(data: &str, scale: f64) -> Option<Vec<f32>> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).ok()?;
    let mut out = Vec::with_capacity(bytes.len());
    let mut sum = 0.0f64;
    for b in bytes {
        let v = ((b as i8) as f64 * scale / 127.0) as f32;
        sum += (v as f64) * (v as f64);
        out.push(v);
    }
    normalize_with(&mut out, sum);
    Some(out)
}

/// `vector` scaled to length one, in place.
pub fn normalize(vector: &mut [f32]) {
    let sum = vector.iter().map(|v| (*v as f64) * (*v as f64)).sum();
    normalize_with(vector, sum);
}

fn normalize_with(vector: &mut [f32], sum: f64) {
    if sum == 0.0 {
        return;
    }
    let length = sum.sqrt();
    for v in vector.iter_mut() {
        *v = ((*v as f64) / length) as f32;
    }
}

pub fn dot(a: &[f32], b: &[f32]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (*x as f64) * (*y as f64)).sum()
}

/// One face found in one photo. `person_id` is none until the face has been matched to a person.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceRecord {
    pub face_box: FaceBox,
    /// Vision's capture-quality score, 0 to 1, when it gave one.
    pub quality: Option<f64>,
    pub embedding: Vec<f32>,
    pub person_id: Option<String>,
}

impl FaceRecord {
    pub fn with_person(&self, person_id: Option<String>) -> FaceRecord {
        FaceRecord { person_id, ..self.clone() }
    }
}

/// Every face found in one photo. A photo with no faces still has a file (an empty list), which is
/// how a scan knows it has been done. The vectors belong to `model`; ones from different models
/// are never compared. People someone attributed the photo to without a face are entries with only
/// a person (`{"p":…}`), after the faces; a file a scan has not made yet has the source `none`.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceFile {
    pub model: String,
    pub width: i64,
    pub height: i64,
    /// What was analysed: `thumb` (the 512 px thumbnail) or `original` (at import).
    pub source: String,
    pub faces: Vec<FaceRecord>,
    /// The people attributed to the photo without a face of theirs.
    pub attributed: Vec<String>,
}

impl FaceFile {
    pub const VERSION: i64 = 1;
    pub const NOT_ANALYSED: &str = "none";

    /// A file that only holds people attributed to a photo nobody has analysed yet.
    pub fn attributions(attributed: Vec<String>) -> FaceFile {
        FaceFile { model: String::new(), width: 0, height: 0, source: Self::NOT_ANALYSED.into(), faces: Vec::new(), attributed }
    }

    pub fn analysed(&self) -> bool {
        self.source != Self::NOT_ANALYSED
    }

    pub fn has_unassigned(&self) -> bool {
        self.faces.iter().any(|f| f.person_id.is_none())
    }

    pub fn encode(&self) -> String {
        let faces: Vec<String> = self
            .faces
            .iter()
            .map(|face| {
                let (data, scale) = encode_embedding(&face.embedding);
                let mut entries = vec![("b", face.face_box.to_json())];
                if let Some(q) = face.quality {
                    entries.push(("q", json!(round_to(q, 1000.0))));
                }
                entries.push(("e", json!(data)));
                entries.push(("k", json!(scale)));
                if let Some(p) = &face.person_id {
                    entries.push(("p", json!(p)));
                }
                ordered(entries)
            })
            .chain(self.attributed.iter().map(|p| ordered(vec![("p", json!(p))])))
            .collect();
        let head = ordered(vec![("v", json!(Self::VERSION)), ("m", json!(self.model)), ("w", json!(self.width)), ("h", json!(self.height)), ("s", json!(self.source))]);
        format!("{},\"f\":[{}]}}", &head[..head.len() - 1], faces.join(","))
    }

    pub fn encode_bytes(&self) -> Vec<u8> {
        self.encode().into_bytes()
    }

    pub fn try_decode_bytes(bytes: &[u8]) -> Option<FaceFile> {
        FaceFile::try_decode(std::str::from_utf8(bytes).ok()?)
    }

    /// None for anything that is not a face file of a version this build can read.
    pub fn try_decode(text: &str) -> Option<FaceFile> {
        let json: Value = serde_json::from_str(text).ok()?;
        if json["v"].as_i64() != Some(Self::VERSION) {
            return None;
        }
        let mut faces = Vec::new();
        let mut attributed = Vec::new();
        for f in json["f"].as_array()? {
            if f.get("b").is_none() {
                attributed.push(f["p"].as_str()?.to_string());
                continue;
            }
            faces.push(FaceRecord {
                face_box: FaceBox::from_json(&f["b"])?,
                quality: f["q"].as_f64(),
                embedding: decode_embedding(f["e"].as_str()?, f["k"].as_f64()?)?,
                person_id: f["p"].as_str().map(String::from),
            });
        }
        Some(FaceFile {
            model: json["m"].as_str()?.into(),
            width: json["w"].as_f64()? as i64,
            height: json["h"].as_f64()? as i64,
            source: json["s"].as_str().unwrap_or("thumb").into(),
            faces,
            attributed,
        })
    }
}

/// The face chosen to stand for a person: which face of which photo (`photo` is the photo's id).
/// `chosen` when someone picked it ("Make person cover photo"); otherwise People shows
/// `newest_cover` instead.
#[derive(Clone, Debug, PartialEq)]
pub struct PersonCover {
    pub photo: String,
    pub face: i64,
    pub score: f64,
    pub chosen: bool,
}

impl PersonCover {
    /// Bigger, better-captured faces make better covers.
    pub fn score_of(face_box: &FaceBox, quality: Option<f64>) -> f64 {
        quality.unwrap_or(0.5) * face_box.size()
    }

    fn encode(&self) -> String {
        let mut entries = vec![("p", json!(self.photo)), ("i", json!(self.face)), ("s", json!(round_to(self.score, 1e4)))];
        if self.chosen {
            entries.push(("c", json!(1)));
        }
        ordered(entries)
    }

    fn from_json(v: &Value) -> Option<PersonCover> {
        Some(PersonCover { photo: v["p"].as_str()?.into(), face: v["i"].as_f64()? as i64, score: v["s"].as_f64().unwrap_or(0.0), chosen: v["c"].as_i64() == Some(1) })
    }
}

/// The face People shows for someone with no chosen cover, from their faces and how new each
/// photo is (lower is newer): their face in the newest photo where it is at least half as good as
/// their best, so a face far in the background of a recent photo does not stand for them.
pub fn newest_cover(candidates: &[(usize, PersonCover)]) -> Option<PersonCover> {
    let best = candidates.iter().map(|(_, c)| c.score).fold(0.0, f64::max);
    candidates
        .iter()
        .filter(|(_, c)| c.score >= best * 0.5)
        .min_by(|a, b| a.0.cmp(&b.0).then(b.1.score.total_cmp(&a.1.score)).then(a.1.face.cmp(&b.1.face)))
        .map(|(_, c)| c.clone())
}

/// One person of a library: a record of `<library>/.people.v1` (before it, the file
/// `<library>/.people/<id>.json`). What identifies them is the running average (`centroid`) of the
/// faces matched to them; a new face joins the person whose centroid it is closest to, within the
/// model's threshold.
///
/// Merging two people leaves the smaller as a stub with `merged_into` set, so every face that
/// still names the old id keeps resolving, and the record is never removed.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub id: String,
    pub name: Option<String>,
    pub hidden: bool,
    pub shown: bool,
    pub merged_into: Option<String>,
    pub model: String,
    pub centroid: Vec<f32>,
    pub count: i64,
    pub cover: Option<PersonCover>,
}

impl Person {
    pub const VERSION: i64 = 1;

    pub fn new(id: impl Into<String>, model: impl Into<String>, centroid: Vec<f32>) -> Person {
        Person { id: id.into(), name: None, hidden: false, shown: false, merged_into: None, model: model.into(), centroid, count: 1, cover: None }
    }

    pub fn is_merged(&self) -> bool {
        self.merged_into.is_some()
    }

    pub fn is_named(&self) -> bool {
        self.name.as_deref().is_some_and(|n| !n.is_empty())
    }

    pub fn encode(&self) -> String {
        let (data, scale) = encode_embedding(&self.centroid);
        let mut entries = vec![("v", json!(Self::VERSION)), ("id", json!(self.id))];
        if let Some(n) = &self.name {
            entries.push(("n", json!(n)));
        }
        if self.hidden {
            entries.push(("x", json!(true)));
        }
        if self.shown {
            entries.push(("shown", json!(true)));
        }
        if let Some(into) = &self.merged_into {
            entries.push(("into", json!(into)));
        }
        entries.push(("m", json!(self.model)));
        entries.push(("c", json!(data)));
        entries.push(("k", json!(scale)));
        entries.push(("cnt", json!(self.count)));
        let text = ordered(entries);
        match &self.cover {
            Some(cover) => format!("{},\"cv\":{}}}", &text[..text.len() - 1], cover.encode()),
            None => text,
        }
    }

    pub fn try_decode(text: &str) -> Option<Person> {
        let json: Value = serde_json::from_str(text).ok()?;
        if json["v"].as_i64() != Some(Self::VERSION) {
            return None;
        }
        Some(Person {
            id: json["id"].as_str()?.into(),
            name: json["n"].as_str().map(String::from),
            hidden: json["x"].as_bool().unwrap_or(false),
            shown: json["shown"].as_bool().unwrap_or(false),
            merged_into: json["into"].as_str().map(String::from),
            model: json["m"].as_str()?.into(),
            centroid: decode_embedding(json["c"].as_str()?, json["k"].as_f64()?)?,
            count: json["cnt"].as_f64().map(|c| c as i64).unwrap_or(1),
            cover: if json["cv"].is_null() { None } else { Some(PersonCover::from_json(&json["cv"])?) },
        })
    }

    fn visibility(&self) -> Option<u64> {
        if self.hidden {
            Some(1)
        } else if self.shown {
            Some(2)
        } else {
            None
        }
    }

    /// The `cover` field: the cover someone chose, if any.
    fn chosen_cover(&self) -> Option<String> {
        self.cover.as_ref().filter(|c| c.chosen).map(|c| hex::encode(c.encode()))
    }

    /// The `cluster` field: what matching keeps, and the best face unless one was chosen.
    fn cluster(&self) -> String {
        let (data, scale) = encode_embedding(&self.centroid);
        let text = ordered(vec![("c", json!(data)), ("k", json!(scale)), ("cnt", json!(self.count))]);
        let text = match self.cover.as_ref().filter(|c| !c.chosen) {
            Some(cover) => format!("{},\"cv\":{}}}", &text[..text.len() - 1], cover.encode()),
            None => text,
        };
        hex::encode(text)
    }

    /// The fields a device sets one by one, by their names in the people index.
    fn fields(&self) -> [(&'static str, Value); 5] {
        [
            ("name", json!(self.name)),
            ("vis", json!(self.visibility())),
            ("into", json!(self.merged_into)),
            ("cover", json!(self.chosen_cover())),
            ("cluster", json!(self.cluster())),
        ]
    }

    /// The person a `.people.v1` record holds, as `record_to_json` writes it.
    pub fn from_record(record: &Value) -> Option<Person> {
        let text = |name: &str| record[name].as_str().and_then(|h| hex::decode(h).ok()).and_then(|b| String::from_utf8(b).ok());
        let cluster: Value = serde_json::from_str(&text("cluster")?).ok()?;
        let chosen = text("cover").and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| PersonCover::from_json(&v)).map(|c| PersonCover { chosen: true, ..c });
        let auto = if cluster["cv"].is_null() { None } else { PersonCover::from_json(&cluster["cv"]) };
        let visibility = record["vis"].as_u64();
        Some(Person {
            id: record["key"].as_str()?.into(),
            name: record["name"].as_str().map(String::from),
            hidden: visibility == Some(1),
            shown: visibility == Some(2),
            merged_into: record["into"].as_str().map(String::from),
            model: record["model"].as_str()?.into(),
            centroid: decode_embedding(cluster["c"].as_str()?, cluster["k"].as_f64()?)?,
            count: cluster["cnt"].as_f64().map(|c| c as i64).unwrap_or(1),
            cover: chosen.or(auto),
        })
    }
}

/// The `.people.v1` edit that adds `person` with every field they have. It does nothing if the
/// person is there already.
pub fn create_person_op(person: &Person) -> Value {
    let mut record = serde_json::Map::new();
    record.insert("key".into(), json!(person.id));
    record.insert("model".into(), json!(person.model));
    for (name, value) in person.fields() {
        if !value.is_null() {
            record.insert(name.into(), value);
        }
    }
    json!({"op": "create", "record": record})
}

/// The `.people.v1` edits that turn `before` into `after`: one `set` for each field that differs,
/// made at `at` (Unix ms). Merging keeps each field's latest change, so a scan updating someone's
/// faces and a rename on another device both stand.
pub fn person_ops(before: &Person, after: &Person, at: u64) -> Vec<Value> {
    before
        .fields()
        .into_iter()
        .zip(after.fields())
        .filter(|((_, from), (_, to))| from != to)
        .map(|((name, from), (_, to))| json!({"op": "set", "key": after.id, "field": name, "from": from, "to": to, "at": at}))
        .collect()
}

/// How faces of one embedder are judged. The thresholds are the cosine similarity a face needs to
/// join an existing person.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceModelProfile {
    /// Nearest person at or above this joins; anything below starts a new person.
    pub match_threshold: f64,
    /// Faces Vision scores below this are not used (blurred, turned away).
    pub min_quality: f64,
    /// Faces whose box is narrower than this fraction of the picture are not used.
    pub min_face_width: f64,
}

impl FaceModelProfile {
    pub fn of(model: &str) -> FaceModelProfile {
        let profile = |match_threshold, min_quality, min_face_width| FaceModelProfile { match_threshold, min_quality, min_face_width };
        if model.starts_with("onnx-sface") {
            profile(0.42, 0.2, 0.05)
        } else if model.starts_with("onnx-") {
            profile(0.45, 0.2, 0.05)
        } else if model.starts_with("coreml") {
            profile(0.55, 0.2, 0.05)
        } else {
            profile(0.80, 0.25, 0.06)
        }
    }
}

/// Where a face went: its person, how near the nearest person was, and whether it started one.
pub struct FaceAssignment {
    pub person: String,
    pub similarity: f64,
    pub created: bool,
}

const MAX_WEIGHT: i64 = 64;
pub const HISTOGRAM_BUCKETS: usize = 20;

/// Matches faces to people: each goes to the person whose centroid is nearest if it is close
/// enough, otherwise it starts a new person. A person's centroid is the running mean of their
/// faces, weighted so it keeps following how they look rather than freezing after the first few.
/// It only considers people of the same embedder `model` that have not been merged away;
/// `touched` are the people that changed or were created and so need writing back.
pub struct FaceClusterer<'a> {
    pub people: &'a mut HashMap<String, Person>,
    pub model: String,
    pub threshold: f64,
    new_id: Box<dyn FnMut() -> String + 'a>,
    pub touched: HashSet<String>,
    /// How many faces had their nearest person at each 0.05 of similarity, whether or not they
    /// joined it.
    pub similarity_histogram: [usize; HISTOGRAM_BUCKETS],
}

impl<'a> FaceClusterer<'a> {
    pub fn new(people: &'a mut HashMap<String, Person>, model: &str) -> FaceClusterer<'a> {
        let threshold = FaceModelProfile::of(model).match_threshold;
        FaceClusterer::with(people, model, threshold, Box::new(|| uuid_v4().replace('-', "")))
    }

    pub fn with(people: &'a mut HashMap<String, Person>, model: &str, threshold: f64, new_id: Box<dyn FnMut() -> String + 'a>) -> FaceClusterer<'a> {
        FaceClusterer { people, model: model.into(), threshold, new_id, touched: HashSet::new(), similarity_histogram: [0; HISTOGRAM_BUCKETS] }
    }

    pub fn assign(&mut self, embedding: &[f32], cover: PersonCover) -> FaceAssignment {
        let mut best: Option<String> = None;
        let mut best_similarity = -1.0;
        for person in self.people.values() {
            if person.is_merged() || person.model != self.model {
                continue;
            }
            let similarity = dot(&person.centroid, embedding);
            if similarity > best_similarity {
                best_similarity = similarity;
                best = Some(person.id.clone());
            }
        }
        if best.is_some() {
            let bucket = (best_similarity.clamp(0.0, 1.0) * HISTOGRAM_BUCKETS as f64).floor() as usize;
            self.similarity_histogram[bucket.min(HISTOGRAM_BUCKETS - 1)] += 1;
        }
        if let Some(id) = best.filter(|_| best_similarity >= self.threshold) {
            let person = self.people.get_mut(&id).expect("the nearest person is known");
            let weight = person.count.min(MAX_WEIGHT) as f32;
            for (c, e) in person.centroid.iter_mut().zip(embedding) {
                *c = *c * weight + *e;
            }
            normalize(&mut person.centroid);
            person.count += 1;
            if person.cover.as_ref().is_none_or(|c| !c.chosen && cover.score > c.score * 1.15) {
                person.cover = Some(cover);
            }
            self.touched.insert(id.clone());
            return FaceAssignment { person: id, similarity: best_similarity, created: false };
        }
        let id = (self.new_id)();
        let mut person = Person::new(id.clone(), self.model.clone(), embedding.to_vec());
        person.cover = Some(cover);
        self.people.insert(id.clone(), person);
        self.touched.insert(id.clone());
        FaceAssignment { person: id, similarity: best_similarity, created: true }
    }
}

/// Folds `from` into `into`: `from` becomes a stub pointing at `into`, whose centroid takes in
/// `from`'s weighted by how many faces each has, and which keeps `from`'s name if it had none.
/// Returns false, changing nothing, for people that cannot merge.
pub fn merge_people(from: &mut Person, into: &mut Person) -> bool {
    if from.id == into.id || from.model != into.model || from.is_merged() {
        return false;
    }
    let (fc, ic) = (from.count as f32, into.count as f32);
    for (i, f) in into.centroid.iter_mut().zip(&from.centroid) {
        *i = *i * ic + *f * fc;
    }
    normalize(&mut into.centroid);
    into.count += from.count;
    let chosen = |p: &Person| p.cover.as_ref().is_some_and(|c| c.chosen);
    if !chosen(into) && (chosen(from) || from.cover.as_ref().map_or(0.0, |c| c.score) > into.cover.as_ref().map_or(0.0, |c| c.score)) {
        into.cover = from.cover.clone();
    }
    if !into.is_named() && from.is_named() {
        into.name = from.name.clone();
    }
    from.merged_into = Some(into.id.clone());
    true
}

/// The person `id` ended up as after following merge links. An unknown id resolves to itself, and
/// so does a cycle (two devices merging each other's people at once), which leaves both visible
/// instead of losing either.
pub fn resolve_person(id: &str, people: &HashMap<String, Person>) -> String {
    let mut seen = HashSet::new();
    let mut current = id.to_string();
    while seen.insert(current.clone()) {
        match people.get(&current).and_then(|p| p.merged_into.clone()) {
            None => return current,
            Some(next) => current = next,
        }
    }
    id.to_string()
}
