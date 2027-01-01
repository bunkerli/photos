//! Merging a group of duplicate photos into the copy kept (features.md "Duplicate photos
//! (perceptual)"): the others' albums, favorite, live clip, record and sidecar fields and faces go
//! to the keeper, and the others are deleted, all as one bundle of one commit. Several groups go
//! into one upload batch: one version.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bunkerli_app::kinds::{EntrySpec, MoveSpec, RestoreSpec, SetFile, Step, generic, hash_var, size_var, staged_var};
use bunkerli_app::listing::BrowserItem;
use bunkerli_core::vault::random_id;
use bunkerli_store::{Error, Result};
use serde_json::{Value, json};

use super::capture_time::DateSource;
use super::duplicates::{DupeRecord, DuplicateCluster, DuplicateKind};
use super::editor::PhotoEditor;
use super::faces::{FaceBox, FaceFile};
use super::faces_projection::face_payload_rows;
use super::flag;
use super::library::futures_block;
use super::model::*;
use super::record::*;
use super::semantic::{SemanticVectorFile, create_semantic_op};
use super::semantic_projection::embedding_vectors;
use super::xmp::{element_text, property_names, with_missing_except, with_rating, with_replaced, with_stack, without};

/// A kind of metadata the keeper gains (the screen words it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MergeField {
    Date,
    Location,
    Caption,
    Keywords,
    People,
    Camera,
    Rating,
    OriginalName,
    Stack,
}

/// What merging a group adds to the keeper, and how many copies it deletes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MergeAdds {
    /// The albums the keeper is put in.
    pub albums: Vec<String>,
    pub favorite: bool,
    pub live_clip: bool,
    /// People the keeper's faces or attributions gain.
    pub people: usize,
    pub fields: Vec<MergeField>,
    pub deleted: usize,
}

const DATE_PROPERTIES: [&str; 4] = ["xmp:CreateDate", "exif:DateTimeOriginal", "photoshop:DateCreated", "bunkerli:DateSource"];

fn field_of(property: &str) -> Option<MergeField> {
    Some(match property {
        "xmp:CreateDate" | "exif:DateTimeOriginal" | "photoshop:DateCreated" => MergeField::Date,
        "exif:GPSLatitude" | "exif:GPSLongitude" | "photoshop:City" | "photoshop:State" | "photoshop:Country" => MergeField::Location,
        "dc:description" | "dc:title" => MergeField::Caption,
        "dc:subject" | "lr:hierarchicalSubject" => MergeField::Keywords,
        "mwg-rs:Regions" => MergeField::People,
        "tiff:Make" | "tiff:Model" | "exifEX:LensModel" | "exif:FNumber" | "exif:FocalLength" | "exif:ExposureTime" | "exif:ISOSpeedRatings" => MergeField::Camera,
        "xmp:Rating" => MergeField::Rating,
        "bunkerli:OriginalFileName" => MergeField::OriginalName,
        "GCamera:BurstID" | "bunkerli:StackId" => MergeField::Stack,
        _ => return None,
    })
}

/// One copy of a photo as a merge reads it: its record and its sidecar, if it has one.
pub struct MergeCopy<'a> {
    pub record: &'a PhotoRecord,
    pub sidecar: Option<&'a str>,
}

/// The keeper's record and sidecar once the other copies are merged in.
#[derive(Clone, Debug, PartialEq)]
pub struct MergedMetadata {
    /// Its key changes when its date does (the key holds the capture time).
    pub record: PhotoRecord,
    /// The new sidecar; none when it does not change.
    pub sidecar: Option<String>,
    pub fields: BTreeSet<MergeField>,
}

fn date_source(xml: Option<&str>) -> Option<DateSource> {
    xml.and_then(|x| element_text(x, "bunkerli:DateSource")).and_then(|l| DateSource::from_label(&l))
}

fn same_date(a: &PhotoRecord, b: &PhotoRecord) -> bool {
    a.captured_ms() == b.captured_ms() && a.has(flag::WALL_CLOCK) == b.has(flag::WALL_CLOCK)
}

fn set_flag(record: &mut PhotoRecord, bit: i64, on: bool) {
    record.flags = if on { record.flags | bit } else { record.flags & !bit };
}

/// What the keeper's record and sidecar become with `others` (best first) merged in. What the
/// keeper lacks is filled from the first copy that has it; where both have a value the keeper's
/// stays, except its date when that was guessed (its sidecar's `bunkerli:DateSource` is not the
/// picture's metadata) and another copy's was read from the picture. Favorite if any copy is.
pub fn merge_metadata(keeper: &MergeCopy, others: &[MergeCopy]) -> MergedMetadata {
    let mut record = keeper.record.clone();
    let mut fields = BTreeSet::new();
    if others.iter().any(|o| o.record.has(flag::FAVOURITE)) {
        set_flag(&mut record, flag::FAVOURITE, true);
    }
    if record.location().is_none() {
        if let Some(o) = others.iter().find(|o| o.record.location().is_some()) {
            record.lat_e4 = o.record.lat_e4;
            record.lon_e4 = o.record.lon_e4;
            fields.insert(MergeField::Location);
        }
    }
    match &record.stack {
        None => {
            if let Some(o) = others.iter().find(|o| o.record.stack.is_some()) {
                record.stack = o.record.stack.clone();
                set_flag(&mut record, flag::STACK_PRIMARY, o.record.has(flag::STACK_PRIMARY));
                fields.insert(MergeField::Stack);
            }
        }
        Some(stack) => {
            if others.iter().any(|o| o.record.stack.as_ref() == Some(stack) && o.record.has(flag::STACK_PRIMARY)) {
                set_flag(&mut record, flag::STACK_PRIMARY, true);
            }
        }
    }
    let keeper_guessed = date_source(keeper.sidecar).is_some_and(DateSource::is_guess);
    let date_from = if keeper_guessed { others.iter().position(|o| date_source(o.sidecar).is_some_and(|s| !s.is_guess())) } else { None };
    if let Some(i) = date_from {
        let o = others[i].record;
        if !same_date(&record, o) {
            record.key = photo_record_key(o.captured_ms(), keeper.record.id());
            set_flag(&mut record, flag::WALL_CLOCK, o.has(flag::WALL_CLOCK));
            fields.insert(MergeField::Date);
        }
    }

    let mut xml: Option<String> = keeper.sidecar.map(String::from);
    for (i, o) in others.iter().enumerate() {
        let Some(theirs) = o.sidecar else { continue };
        let dated = date_from == Some(i) || same_date(&record, o.record);
        let before = xml.as_deref().map(property_names).unwrap_or_default();
        let next = match &xml {
            None if dated => Some(theirs.to_string()),
            None => without(theirs, &DATE_PROPERTIES),
            Some(ours) => with_missing_except(ours, theirs, if dated { &[] } else { &DATE_PROPERTIES }),
        };
        let Some(next) = next else { continue };
        fields.extend(property_names(&next).difference(&before).filter_map(|p| field_of(p)));
        xml = Some(next);
    }
    if let (Some(i), Some(ours)) = (date_from, &xml) {
        if let Some(replaced) = with_replaced(ours, others[i].sidecar.unwrap(), &DATE_PROPERTIES) {
            xml = Some(replaced);
        }
    }
    if record.has(flag::FAVOURITE) && !keeper.record.has(flag::FAVOURITE) {
        xml = xml.map(|x| with_rating(&x, Some(5)).unwrap_or(x));
    }
    if record.stack != keeper.record.stack || record.has(flag::STACK_PRIMARY) != keeper.record.has(flag::STACK_PRIMARY) {
        xml = xml.map(|x| with_stack(&x, record.stack.as_deref(), record.has(flag::STACK_PRIMARY)).unwrap_or(x));
    }
    let sidecar = xml.filter(|x| Some(x.as_str()) != keeper.sidecar);
    MergedMetadata { record, sidecar, fields }
}

fn overlap(a: &FaceBox, b: &FaceBox) -> f64 {
    let w = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    let h = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    if w <= 0.0 || h <= 0.0 {
        return 0.0;
    }
    let inter = w * h;
    inter / (a.w * a.h + b.w * b.h - inter)
}

fn people_of(file: &FaceFile) -> HashSet<String> {
    file.faces.iter().filter_map(|f| f.person_id.clone()).chain(file.attributed.iter().cloned()).collect()
}

/// The keeper's face file with the other copies' (best first) faces pointed at it: a keeper never
/// analysed takes the first analysed copy's faces; then each person on another copy's face goes to
/// the keeper's face in the same place (the boxes mostly overlap) when that face has no person
/// yet, or is attributed to the keeper when it has no face there. A face that already has a person
/// keeps it. People attributed to any copy are attributed to the keeper. None when nothing changes.
pub fn merge_faces(keeper: Option<&FaceFile>, others: &[Option<&FaceFile>]) -> Option<FaceFile> {
    let analysed = keeper.filter(|k| k.analysed());
    let taken = if analysed.is_none() { others.iter().position(|o| o.is_some_and(FaceFile::analysed)) } else { None };
    let mut merged = match (analysed, taken) {
        (Some(k), _) => k.clone(),
        (None, Some(i)) => FaceFile { attributed: keeper.map(|k| k.attributed.clone()).unwrap_or_default(), ..others[i].unwrap().clone() },
        (None, None) => keeper.cloned().unwrap_or_else(|| FaceFile::attributions(Vec::new())),
    };
    let mut attribute = Vec::new();
    for (i, other) in others.iter().enumerate() {
        let Some(other) = other else { continue };
        if taken != Some(i) {
            for face in &other.faces {
                let Some(person) = &face.person_id else { continue };
                let place = merged.faces.iter().enumerate().map(|(j, f)| (overlap(&f.face_box, &face.face_box), j)).filter(|(o, _)| *o >= 0.5).max_by(|a, b| a.0.total_cmp(&b.0));
                match place {
                    Some((_, j)) => {
                        if merged.faces[j].person_id.is_none() && !merged.faces.iter().any(|f| f.person_id.as_ref() == Some(person)) {
                            merged.faces[j].person_id = Some(person.clone());
                        }
                    }
                    None => attribute.push(person.clone()),
                }
            }
        }
        attribute.extend(other.attributed.iter().cloned());
    }
    for person in attribute {
        if !merged.attributed.contains(&person) {
            merged.attributed.push(person);
        }
    }
    let on_faces: HashSet<String> = merged.faces.iter().filter_map(|f| f.person_id.clone()).collect();
    merged.attributed.retain(|p| !on_faces.contains(p));
    let unchanged = match keeper {
        Some(k) => *k == merged,
        None => !merged.analysed() && merged.attributed.is_empty(),
    };
    (!unchanged).then_some(merged)
}

/// People `merged` names that `keeper` did not.
pub fn people_gained(keeper: Option<&FaceFile>, merged: &FaceFile) -> usize {
    let before = keeper.map(people_of).unwrap_or_default();
    people_of(merged).difference(&before).count()
}

/// One group's merge, read and worked out, ready to be queued.
pub struct MergeBundle {
    pub group: String,
    /// The kept photo's key.
    pub keeper: String,
    pub adds: MergeAdds,
    steps: Vec<Step>,
    undo: Vec<Step>,
    scratch: PathBuf,
}

impl MergeBundle {
    /// The local files the bundle uploads (its new sidecar), until it is queued.
    pub fn uploads(&self) -> Vec<PathBuf> {
        self.steps
            .iter()
            .filter_map(|s| match s {
                Step::StageFile { source: Some(source), .. } => Some(PathBuf::from(source)),
                _ => None,
            })
            .collect()
    }
}

/// What a merge of several groups did: the groups merged, those that could not be with why, and
/// the token that undoes the merged ones.
#[derive(Clone, Debug, Default)]
pub struct MergeOutcome {
    pub merged: Vec<String>,
    pub failed: Vec<(String, String)>,
    pub undo: Option<String>,
}

/// Merges kept for Undo while the app runs: by token, each group's operation and the steps that
/// put it back.
#[derive(Default)]
pub struct MergeUndos(Mutex<HashMap<String, Vec<(String, Vec<Step>)>>>);

fn path(parent: &[String], name: &str) -> Vec<String> {
    [parent, std::slice::from_ref(&name.to_string())].concat()
}

fn album_entry_of(entry: &BrowserItem, photo: &Photo) -> bool {
    entry.name == photo.name() || photo.original.id.as_deref().is_some_and(|id| photo_id_of_original(&entry.name) == Some(id))
}

fn record_diff_ops(before: &PhotoRecord, after: &PhotoRecord) -> Vec<Value> {
    let key = &before.key;
    let mut ops = Vec::new();
    for bit in [flag::FAVOURITE, flag::LIVE, flag::XMP, flag::WALL_CLOCK, flag::STACK_PRIMARY] {
        if before.has(bit) != after.has(bit) {
            ops.push(flag_op(key, bit, after.has(bit)));
        }
    }
    if before.location() != after.location() {
        ops.push(set_field_op(key, "loc", before.location().map_or(Value::Null, |l| json!(l)), after.location().map_or(Value::Null, |l| json!(l))));
    }
    if before.stack != after.stack {
        ops.push(set_field_op(key, "stack", before.stack.clone().map_or(Value::Null, Value::String), after.stack.clone().map_or(Value::Null, Value::String)));
    }
    ops
}

fn edits(index_path: Vec<String>, ops: Vec<Value>) -> Option<Step> {
    (!ops.is_empty()).then(|| Step::EditRecords { index_path, ops, ordered: true, follow: None })
}

impl PhotoEditor {
    /// Reads what merging `cluster` into the photo `keeper` (its key) takes: the copies' records,
    /// sidecars, faces, search vectors, live clips and album entries, and works out the bundle.
    /// Slow: sidecars may be downloaded. Fails, leaving the group as it is, when a sidecar or
    /// folder that matters cannot be read now; similar photos are stacked instead.
    pub fn prepare_merge(&self, cluster: &DuplicateCluster, keeper: &str) -> Result<MergeBundle> {
        if cluster.kind == DuplicateKind::Similar {
            return Err(Error::Format("similar photos are stacked, not merged".into()));
        }
        let app = &self.library.app;
        let lib = self.library.lib.clone();
        let members: Vec<(Arc<Photo>, DupeRecord)> =
            cluster.members.iter().map(|m| (self.library.photo_by_key(&m.photo.key()).unwrap_or_else(|| m.photo.clone()), m.record.clone())).collect();
        let k = members.iter().position(|(p, _)| p.key() == keeper).ok_or_else(|| Error::Format("the photo to keep is not in the group".into()))?;
        if members.len() < 2 || members.iter().any(|(p, _)| p.record.is_none() || p.is_pending()) {
            return Err(Error::Format("a photo of the group is still uploading".into()));
        }
        let kept = members[k].0.clone();
        let others: Vec<(Arc<Photo>, DupeRecord)> = members.iter().enumerate().filter(|(i, _)| *i != k).map(|(_, m)| m.clone()).collect();
        let kept_record = kept.record.clone().unwrap();
        let kid = kept_record.id().to_string();

        let sidecar_of = |p: &Photo| -> Result<Option<String>> {
            if !p.has_meta {
                return Ok(None);
            }
            self.sidecars.read_raw(p)?.map(Some).ok_or_else(|| Error::Format(format!("the sidecar of {} is not on the server yet", p.name())))
        };
        let kept_sidecar = sidecar_of(&kept)?;
        let other_sidecars: Vec<Option<String>> = others.iter().map(|(p, _)| sidecar_of(p)).collect::<Result<_>>()?;
        let other_records: Vec<PhotoRecord> = others.iter().map(|(p, _)| p.record.clone().unwrap()).collect();

        let ids: Vec<String> = members.iter().map(|(p, _)| p.record_id().unwrap().to_string()).collect();
        let lib_key = lib.root.join("/");
        let face_rows = app.store.read(|db| face_payload_rows(db, &lib_key, &ids))?;
        let vectors = app.store.read(|db| embedding_vectors(db, &lib_key, &ids))?;
        let faces: HashMap<String, FaceFile> = face_rows.iter().filter_map(|(id, (_, _, payload))| Some((id.clone(), FaceFile::try_decode_bytes(payload)?))).collect();

        let mut merged = merge_metadata(
            &MergeCopy { record: &kept_record, sidecar: kept_sidecar.as_deref() },
            &other_records.iter().zip(&other_sidecars).map(|(record, s)| MergeCopy { record, sidecar: s.as_deref() }).collect::<Vec<_>>(),
        );

        let live_items = if members.iter().any(|(p, _)| p.live) { futures_block(app.listing_for(&lib.live()))? } else { Vec::new() };
        let clip_of = |id: &str| live_items.iter().find(|i| photo_id_of_live_clip(&i.name).as_deref() == Some(id)).map(|i| i.name.clone());
        let moved_clip: Option<(String, String)> = if kept_record.has(flag::LIVE) || clip_of(&kid).is_some() {
            None
        } else {
            others.iter().filter(|(p, _)| p.live).find_map(|(p, _)| clip_of(p.record_id().unwrap())).map(|name| {
                let id = photo_id_of_live_clip(&name).unwrap();
                let to = live_name_for(&kid, &name[id.len()..]);
                (name, to)
            })
        };
        if moved_clip.is_some() {
            set_flag(&mut merged.record, flag::LIVE, true);
        }

        let mut album_adds: Vec<(String, RestoreSpec)> = Vec::new();
        let mut album_removals: Vec<Vec<String>> = Vec::new();
        for album in self.library.view().albums.iter() {
            let folder = lib.album_path(&album.name);
            let entries = futures_block(app.listing_for(&folder))?;
            let theirs: Vec<&BrowserItem> = entries.iter().filter(|e| !e.is_dir && others.iter().any(|(p, _)| album_entry_of(e, p))).collect();
            if theirs.is_empty() {
                continue;
            }
            album_removals.extend(theirs.iter().map(|e| path(&folder, &e.name)));
            if entries.iter().any(|e| !e.is_dir && album_entry_of(e, &kept)) {
                continue;
            }
            let Some(hash) = kept.hash() else { continue };
            let name = original_name_for(&kid, kept.name());
            let mut entry = json!({"name": name, "hash": hash, "type": "file", "id": random_id()});
            if let Some(size) = kept.size_bytes() {
                entry["size"] = json!(size);
            }
            if let Some(m) = kept.original.modified {
                entry["modified"] = json!(m);
            }
            if let Some(c) = kept.original.created {
                entry["created"] = json!(c);
            }
            album_adds.push((album.name.clone(), RestoreSpec { parent: folder, name, entry }));
        }

        let kept_faces = faces.get(&kid);
        let merged_faces = merge_faces(kept_faces, &others.iter().map(|(p, _)| faces.get(p.record_id().unwrap())).collect::<Vec<_>>());

        let scratch = self.library.scratch_directory()?;
        let meta_path = path(&lib.meta(), &meta_name_for(&kid));
        let kept_meta_entry = if kept.has_meta { futures_block(app.lookup_local(&meta_path))? } else { None };
        let mut steps: Vec<Step> = Vec::new();
        let mut undo: Vec<Step> = Vec::new();
        if let Some(xml) = &merged.sidecar {
            let file = scratch.join(meta_name_for(&kid));
            std::fs::write(&file, xml)?;
            let (modified, created) = bunkerli_app::uploads::file_times(&file.to_string_lossy());
            let item_id = random_id();
            steps.push(Step::StageFile { source: Some(file.to_string_lossy().into_owned()), source_var: None, out_var: staged_var(0), consume: true });
            steps.push(Step::Encrypt { staged_var: staged_var(0), hash_var: hash_var(0), size_var: size_var(0), keep_staged: false });
            steps.push(Step::CreateEntry { path: meta_path.clone(), size: xml.len() as i64, modified, created, item_id: item_id.clone() });
            steps.push(Step::SetEntries {
                entries: vec![EntrySpec { path: meta_path.clone(), hash_var: hash_var(0), size_var: size_var(0), modified, created, item_id, optional: false }],
            });
            set_flag(&mut merged.record, flag::XMP, true);
            match &kept_meta_entry {
                Some(entry) => undo.push(Step::SetFiles { files: vec![SetFile { path: meta_path.clone(), entry: entry.clone() }] }),
                None => undo.push(Step::Remove { paths: vec![meta_path.clone()] }),
            }
        }
        if let Some((from, to)) = &moved_clip {
            steps.push(Step::Move { moves: vec![MoveSpec { source: path(&lib.live(), from), destination: lib.live(), name: to.clone() }] });
            undo.push(Step::Move { moves: vec![MoveSpec { source: path(&lib.live(), to), destination: lib.live(), name: from.clone() }] });
        }
        if !album_adds.is_empty() {
            steps.push(Step::Restore { entries: album_adds.iter().map(|(_, r)| r.clone()).collect() });
            undo.push(Step::Remove { paths: album_adds.iter().map(|(_, r)| path(&r.parent, &r.name)).collect() });
        }

        let mut removed: Vec<Vec<String>> = Vec::new();
        for (p, _) in &others {
            let record = p.record.as_ref().unwrap();
            removed.push(path(&lib.root, p.name()));
            removed.push(path(&lib.thumbs(), &record.thumb_name()));
            if p.has_meta {
                removed.push(path(&lib.meta(), &meta_name_for(record.id())));
            }
            if p.live {
                if let Some(name) = clip_of(record.id()).filter(|n| moved_clip.as_ref().map(|(from, _)| from) != Some(n)) {
                    removed.push(path(&lib.live(), &name));
                }
            }
        }
        removed.extend(album_removals);
        let mut seen = HashSet::new();
        removed.retain(|p| seen.insert(p.clone()));
        let mut restores: Vec<RestoreSpec> = Vec::new();
        let mut present: Vec<Vec<String>> = Vec::new();
        for p in removed {
            if let Some(entry) = futures_block(app.lookup_local(&p))? {
                let (parent, name) = (p[..p.len() - 1].to_vec(), p.last().unwrap().clone());
                restores.push(RestoreSpec { parent, name, entry });
                present.push(p);
            }
        }
        if !present.is_empty() {
            steps.push(Step::Remove { paths: present });
            undo.push(Step::Restore { entries: restores });
        }

        let rekeyed = merged.record.key != kept_record.key;
        let new_key = merged.record.key.clone();
        let mut index_ops = if rekeyed { vec![delete_record_op(&kept_record.key), create_record_op(&merged.record, None)] } else { record_diff_ops(&kept_record, &merged.record) };
        let mut index_undo = if index_ops.is_empty() { Vec::new() } else { vec![delete_record_op(&new_key), create_record_op(&kept_record, None)] };
        let (mut dupe_ops, mut dupe_undo, mut search_ops, mut search_undo, mut face_ops, mut face_undo) = (vec![], vec![], vec![], vec![], vec![], vec![]);
        for ((_, dupe), record) in others.iter().zip(&other_records) {
            let id = record.id();
            index_ops.push(delete_record_op(&record.key));
            index_undo.push(create_record_op(record, None));
            dupe_ops.push(delete_dupe_op(id));
            dupe_undo.push(dupe.create_op());
            search_ops.push(delete_semantic_op(&record.key));
            if let Some(file) = vectors.get(id).and_then(|v| SemanticVectorFile::try_decode(v).map(|f| (f, v))) {
                search_undo.push(create_semantic_op(&record.key, &file.0.content_hash, file.1));
            }
            face_ops.push(delete_faces_op(&record.key));
            if let Some((rkey, _, payload)) = face_rows.get(id) {
                if *rkey != record.key {
                    face_ops.push(delete_faces_op(rkey));
                }
                face_undo.push(create_faces_op(rkey, payload));
            }
        }
        if rekeyed {
            if let Some(file) = vectors.get(&kid).and_then(|v| SemanticVectorFile::try_decode(v).map(|f| (f, v))) {
                search_ops.extend([delete_semantic_op(&kept_record.key), delete_semantic_op(&new_key), create_semantic_op(&new_key, &file.0.content_hash, file.1)]);
                search_undo.extend([delete_semantic_op(&new_key), create_semantic_op(&kept_record.key, &file.0.content_hash, file.1)]);
            }
        }
        let kept_face_row = face_rows.get(&kid);
        let keeper_faces = merged_faces.as_ref().map(FaceFile::encode_bytes).or_else(|| rekeyed.then(|| kept_face_row.map(|(_, _, p)| p.clone())).flatten());
        if let Some(payload) = &keeper_faces {
            if let Some((rkey, _, _)) = kept_face_row.filter(|(rkey, _, _)| *rkey != new_key) {
                face_ops.push(delete_faces_op(rkey));
            }
            face_ops.extend([delete_faces_op(&new_key), create_faces_op(&new_key, payload)]);
            face_undo.push(delete_faces_op(&new_key));
            if let Some((rkey, _, payload)) = kept_face_row {
                face_undo.extend([delete_faces_op(rkey), create_faces_op(rkey, payload)]);
            }
        }
        steps.extend([edits(lib.index(), index_ops), edits(lib.dupes(), dupe_ops), edits(lib.search(), search_ops), edits(lib.faces_index(), face_ops)].into_iter().flatten());
        undo.extend([edits(lib.index(), index_undo), edits(lib.dupes(), dupe_undo), edits(lib.search(), search_undo), edits(lib.faces_index(), face_undo)].into_iter().flatten());

        let people = merged_faces.as_ref().map_or(0, |f| people_gained(kept_faces, f));
        let mut fields = merged.fields.clone();
        if people > 0 {
            fields.insert(MergeField::People);
        }
        let adds = MergeAdds {
            albums: album_adds.into_iter().map(|(name, _)| name).collect(),
            favorite: merged.record.has(flag::FAVOURITE) && !kept_record.has(flag::FAVOURITE),
            live_clip: moved_clip.is_some(),
            people,
            fields: fields.into_iter().collect(),
            deleted: others.len(),
        };
        Ok(MergeBundle { group: cluster.key(), keeper: keeper.to_string(), adds, steps, undo, scratch })
    }

    /// Throws away a bundle that is not going to be queued (a preview).
    pub fn discard_merge(&self, bundle: MergeBundle) {
        self.library.discard(&bundle.scratch);
    }

    /// Queues `bundles` into one upload batch, each group one operation (its sidecar, clip move,
    /// album entries, deletes and record edits land together or not at all), and commits the
    /// batch once: one version. Each group shows at once; returns when every group's changes are
    /// on this device (or failed), with the token that undoes the merged ones.
    pub fn merge_duplicates(&self, bundles: Vec<MergeBundle>, undos: &MergeUndos) -> Result<MergeOutcome> {
        let mut outcome = MergeOutcome::default();
        if bundles.is_empty() {
            return Ok(outcome);
        }
        let app = &self.library.app;
        let batch = app.open_upload_batch(None, None)?;
        let mut started: Vec<(String, String, Vec<Step>)> = Vec::new();
        let mut queued = Ok(());
        for bundle in &bundles {
            match app.queue.start(&generic("merge_duplicates", bundle.steps.clone()), Some(&batch.op)) {
                Ok(op) => started.push((bundle.group.clone(), op, bundle.undo.clone())),
                Err(e) => {
                    queued = Err(e);
                    break;
                }
            }
        }
        let closed = app.close_batch(&batch);
        let ops: Vec<String> = started.iter().map(|(_, op, _)| op.clone()).collect();
        let errors = futures_block(app.await_operations(&ops, None, None));
        for bundle in &bundles {
            self.library.discard(&bundle.scratch);
        }
        queued?;
        closed?;
        let errors = errors?;
        let mut kept = Vec::new();
        for (group, op, undo) in started {
            match errors.get(&op) {
                Some(message) => outcome.failed.push((group, message.clone())),
                None => {
                    outcome.merged.push(group);
                    kept.push((op, undo));
                }
            }
        }
        if !kept.is_empty() {
            let token = random_id();
            undos.0.lock().unwrap().insert(token.clone(), kept);
            outcome.undo = Some(token);
        }
        Ok(outcome)
    }

    /// Puts back what the merge `token` names did, as one operation and one commit: the deleted
    /// copies with their records, faces, search vectors and album entries, and the keeper's
    /// record, sidecar, clip and albums as they were. Groups whose merge failed are left out.
    /// Returns how many groups were put back (0 for a token not known, or already used).
    pub fn undo_merge(&self, token: &str, undos: &MergeUndos) -> Result<usize> {
        let Some(groups) = undos.0.lock().unwrap().remove(token) else { return Ok(0) };
        let app = &self.library.app;
        let mut steps = Vec::new();
        let mut count = 0;
        for (op, undo) in groups {
            let state: Option<String> = app.store.read(|db| {
                use rusqlite::OptionalExtension;
                Ok(db.query_row("SELECT state FROM operations WHERE id = ?1", [&op], |r| r.get(0)).optional()?)
            })?;
            if matches!(state.as_deref(), Some("failed" | "discarded")) {
                continue;
            }
            steps.extend(undo);
            count += 1;
        }
        if steps.is_empty() {
            return Ok(0);
        }
        steps.push(Step::Push {});
        app.queue.start(&generic("undo_merge_duplicates", steps), None)?;
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::FaceRecord;
    use crate::xmp::{SidecarData, build_xmp, parse_xmp_summary};

    const DAY: i64 = 86_400_000;

    fn record(captured: i64, id: &str, flags: i64) -> PhotoRecord {
        PhotoRecord { flags: flags | flag::WALL_CLOCK, ..PhotoRecord::new(&photo_record_key(captured, id)) }
    }

    fn sidecar(description: Option<&str>, wall: i64, source: DateSource, place: Option<(f64, f64)>) -> String {
        build_xmp(&SidecarData {
            description: description.map(String::from),
            wall_ms: Some(wall),
            date_source: Some(source.label().into()),
            latitude: place.map(|p| p.0),
            longitude: place.map(|p| p.1),
            ..Default::default()
        })
    }

    #[test]
    fn a_guessed_date_gives_way_to_one_read_from_the_picture() {
        let (k, o) = (record(10 * DAY, "keeper", 0), record(3 * DAY, "other", flag::FAVOURITE));
        let ks = sidecar(Some("Mine"), 10 * DAY, DateSource::FileModified, None);
        let os = sidecar(Some("Theirs"), 3 * DAY, DateSource::FileMetadata, Some((46.5, 8.0)));
        let m = merge_metadata(&MergeCopy { record: &k, sidecar: Some(&ks) }, &[MergeCopy { record: &o, sidecar: Some(&os) }]);
        assert_eq!(m.record.key, photo_record_key(3 * DAY, "keeper"), "the record moves to the read date, under the keeper's id");
        assert!(m.record.has(flag::FAVOURITE));
        let xml = m.sidecar.expect("the sidecar changes");
        let summary = parse_xmp_summary(&xml).unwrap();
        assert_eq!(summary.description.as_deref(), Some("Mine"), "both have a caption: the keeper's stays");
        assert_eq!(summary.date_source.as_deref(), Some("file-metadata"));
        assert_eq!(summary.rating, Some(5), "a favorite reads back as five stars");
        assert!(summary.latitude.is_some());
        assert_eq!(element_text(&xml, "xmp:CreateDate"), element_text(&os, "xmp:CreateDate"));
        assert_eq!(m.fields, BTreeSet::from([MergeField::Date, MergeField::Location]), "the favorite is told apart, not as a rating");
    }

    #[test]
    fn a_date_read_from_the_picture_stays_against_a_guess() {
        let (k, o) = (record(10 * DAY, "keeper", 0), record(3 * DAY, "other", 0));
        let ks = sidecar(None, 10 * DAY, DateSource::FileMetadata, None);
        let os = sidecar(Some("Lake"), 3 * DAY, DateSource::FileName, None);
        let m = merge_metadata(&MergeCopy { record: &k, sidecar: Some(&ks) }, &[MergeCopy { record: &o, sidecar: Some(&os) }]);
        assert_eq!(m.record.key, k.key);
        let xml = m.sidecar.unwrap();
        assert_eq!(element_text(&xml, "xmp:CreateDate"), element_text(&ks, "xmp:CreateDate"));
        assert_eq!(parse_xmp_summary(&xml).unwrap().description.as_deref(), Some("Lake"), "what the keeper lacks is filled in");
        assert_eq!(m.fields, BTreeSet::from([MergeField::Caption]));
    }

    #[test]
    fn a_keeper_with_no_sidecar_takes_one_without_a_date_that_disagrees() {
        let mut o = record(3 * DAY, "other", 0);
        o.lat_e4 = Some(465_000);
        o.lon_e4 = Some(80_000);
        let k = record(10 * DAY, "keeper", 0);
        let os = sidecar(Some("Lake"), 3 * DAY, DateSource::FileMetadata, None);
        let m = merge_metadata(&MergeCopy { record: &k, sidecar: None }, &[MergeCopy { record: &o, sidecar: Some(&os) }]);
        assert_eq!(m.record.key, k.key, "a date nobody recorded the source of is not a guess");
        assert_eq!(m.record.location(), Some([465_000, 80_000]));
        let xml = m.sidecar.unwrap();
        assert!(element_text(&xml, "xmp:CreateDate").is_none() && element_text(&xml, "bunkerli:DateSource").is_none(), "the sidecar must not contradict the record's date");
        assert_eq!(m.fields, BTreeSet::from([MergeField::Location, MergeField::Caption]));
        let same = merge_metadata(&MergeCopy { record: &k, sidecar: None }, &[MergeCopy { record: &k, sidecar: None }]);
        assert_eq!((same.record, same.sidecar, same.fields.is_empty()), (k.clone(), None, true), "nothing to add changes nothing");
    }

    fn face(x: f64, person: Option<&str>) -> FaceRecord {
        FaceRecord { face_box: FaceBox::new(x, 0.1, 0.2, 0.2), quality: None, embedding: vec![1.0, 0.0], person_id: person.map(String::from) }
    }

    fn faces(list: Vec<FaceRecord>, attributed: &[&str]) -> FaceFile {
        FaceFile { model: "m".into(), width: 512, height: 384, source: "thumb".into(), faces: list, attributed: attributed.iter().map(|s| s.to_string()).collect() }
    }

    #[test]
    fn faces_are_pointed_at_the_keeper() {
        let theirs = faces(vec![face(0.1, Some("ann")), face(0.6, Some("bob"))], &["cat"]);
        let taken = merge_faces(None, &[Some(&theirs)]).unwrap();
        assert_eq!(taken, theirs, "a keeper never analysed takes the copy's faces");
        assert_eq!(people_gained(None, &taken), 3);

        let mine = faces(vec![face(0.11, None), face(0.6, Some("dan"))], &[]);
        let merged = merge_faces(Some(&mine), &[Some(&faces(vec![face(0.1, Some("ann")), face(0.6, Some("bob")), face(0.35, Some("eve"))], &["cat"]))]).unwrap();
        assert_eq!(merged.faces[0].person_id.as_deref(), Some("ann"), "the same face takes the copy's person");
        assert_eq!(merged.faces[1].person_id.as_deref(), Some("dan"), "a face with a person keeps it");
        assert_eq!(merged.attributed, vec!["eve".to_string(), "cat".to_string()], "a face the keeper has no face for, and attributions, are attributed");
        assert_eq!(people_gained(Some(&mine), &merged), 3);
        assert!(merge_faces(Some(&mine), &[None]).is_none());
    }
}
