//! Ported from `photos/test/people_test.dart`.

use std::collections::HashMap;

use bunkerli_photos::faces::*;

fn unit(values: &[f32]) -> Vec<f32> {
    let mut v = values.to_vec();
    normalize(&mut v);
    v
}

/// A vector pointing at `degrees` in the first two dimensions of a 16-dimensional space.
fn angled(degrees: f64) -> Vec<f32> {
    let mut v = vec![0f32; 16];
    let r = degrees.to_radians();
    v[0] = r.cos() as f32;
    v[1] = r.sin() as f32;
    normalize(&mut v);
    v
}

fn cover(photo: &str, score: f64) -> PersonCover {
    PersonCover { photo: photo.into(), face: 0, score, chosen: false }
}

fn close(a: f64, b: f64, within: f64) -> bool {
    (a - b).abs() <= within
}

#[test]
fn the_embedding_codec_round_trips_within_quantisation_error_and_stays_unit_length() {
    let v = unit(&[0.3, -0.8, 0.1, 0.5, -0.05, 0.02, 0.9, -0.4]);
    let (data, scale) = encode_embedding(&v);
    let back = decode_embedding(&data, scale).unwrap();
    assert_eq!(back.len(), v.len());
    assert!(close(dot(&v, &back), 1.0, 1e-3));
    assert!(close(dot(&back, &back), 1.0, 1e-5));
}

#[test]
fn a_zero_vector_survives() {
    let (data, scale) = encode_embedding(&[0.0; 4]);
    assert!(decode_embedding(&data, scale).unwrap().iter().all(|v| *v == 0.0));
}

#[test]
fn face_files_round_trip_boxes_quality_vectors_and_assignments() {
    let file = FaceFile {
        model: "vision-featureprint-r1".into(),
        width: 512,
        height: 384,
        source: "thumb".into(),
        faces: vec![
            FaceRecord { face_box: FaceBox::new(0.1, 0.2, 0.3, 0.4), quality: Some(0.75), embedding: angled(10.0), person_id: Some("abc".into()) },
            FaceRecord { face_box: FaceBox::new(0.5, 0.5, 0.1, 0.1), quality: None, embedding: angled(80.0), person_id: None },
        ],
        attributed: vec![],
    };
    let back = FaceFile::try_decode(&file.encode()).unwrap();
    assert_eq!(back.model, file.model);
    assert_eq!(back.width, 512);
    assert_eq!(back.faces.len(), 2);
    assert_eq!(back.faces[0].face_box, FaceBox::new(0.1, 0.2, 0.3, 0.4));
    assert_eq!(back.faces[0].quality, Some(0.75));
    assert_eq!(back.faces[0].person_id.as_deref(), Some("abc"));
    assert_eq!(back.faces[1].person_id, None);
    assert!(back.has_unassigned());
    assert!(close(dot(&back.faces[0].embedding, &file.faces[0].embedding), 1.0, 1e-3));
}

#[test]
fn a_photo_with_no_faces_is_still_a_readable_file() {
    let file = FaceFile { model: "m".into(), width: 10, height: 10, source: "original".into(), faces: vec![], attributed: vec![] };
    assert_eq!(file.encode(), r#"{"v":1,"m":"m","w":10,"h":10,"s":"original","f":[]}"#);
    assert!(FaceFile::try_decode(&file.encode()).unwrap().faces.is_empty());
}

#[test]
fn attributions_are_entries_with_only_a_person_after_the_faces() {
    let face = FaceRecord { face_box: FaceBox::new(0.1, 0.2, 0.3, 0.4), quality: None, embedding: angled(10.0), person_id: Some("abc".into()) };
    let file = FaceFile { model: "m".into(), width: 10, height: 10, source: "thumb".into(), faces: vec![face], attributed: vec!["def".into()] };
    assert!(file.encode().ends_with(r#""p":"abc"},{"p":"def"}]}"#));
    let back = FaceFile::try_decode(&file.encode()).unwrap();
    assert_eq!(back.faces.len(), 1);
    assert_eq!(back.attributed, vec!["def".to_string()]);
    assert!(back.analysed());

    let only = FaceFile::attributions(vec!["def".into()]);
    assert_eq!(only.encode(), r#"{"v":1,"m":"","w":0,"h":0,"s":"none","f":[{"p":"def"}]}"#);
    assert!(!FaceFile::try_decode(&only.encode()).unwrap().analysed());
}

#[test]
fn garbage_and_other_versions_read_as_none() {
    assert!(FaceFile::try_decode("not json").is_none());
    assert!(FaceFile::try_decode(r#"{"v":99}"#).is_none());
    assert!(Person::try_decode(r#"{"v":99}"#).is_none());
}

#[test]
fn file_names_go_both_ways() {
    assert_eq!(face_file_name_for("abc123"), "abc123.faces");
    assert_eq!(photo_id_of_face_file("abc123.faces"), Some("abc123"));
    assert_eq!(photo_id_of_face_file("abc123.xmp"), None);
}

#[test]
fn an_explicit_show_survives_serialization_and_old_files_remain_automatic() {
    let mut person = Person::new("visible", "m", angled(0.0));
    assert!(!Person::try_decode(&person.encode()).unwrap().shown);
    person.shown = true;
    let restored = Person::try_decode(&person.encode()).unwrap();
    assert!(restored.shown);
    assert!(!restored.hidden);
}

#[test]
fn people_round_trip_name_hidden_merge_target_and_cover() {
    let mut person = Person::new("p1", "m", angled(30.0));
    person.count = 7;
    person.name = Some("Ada".into());
    person.hidden = true;
    person.merged_into = Some("p2".into());
    person.cover = Some(cover("a.jpg", 0.4));
    let back = Person::try_decode(&person.encode()).unwrap();
    assert_eq!(back.id, "p1");
    assert_eq!(back.name.as_deref(), Some("Ada"));
    assert!(back.hidden);
    assert_eq!(back.merged_into.as_deref(), Some("p2"));
    assert_eq!(back.count, 7);
    assert_eq!(back.cover.unwrap().photo, "a.jpg");
    assert!(close(dot(&back.centroid, &person.centroid), 1.0, 1e-3));
}

#[test]
fn an_unnamed_person_has_no_name_key_at_all() {
    let person = Person::new("p", "m", angled(0.0));
    assert!(!person.encode().contains("\"n\""));
    assert!(!person.is_named());
}

fn clusterer<'a>(people: &'a mut HashMap<String, Person>, threshold: f64) -> FaceClusterer<'a> {
    let mut ids = 0;
    FaceClusterer::with(
        people,
        "m",
        threshold,
        Box::new(move || {
            ids += 1;
            format!("p{}", ids - 1)
        }),
    )
}

#[test]
fn the_first_face_starts_a_person() {
    let mut people = HashMap::new();
    let result = clusterer(&mut people, 0.9).assign(&angled(0.0), cover("a", 0.1));
    assert!(result.created);
    assert_eq!(people.keys().collect::<Vec<_>>(), ["p0"]);
    assert_eq!(people["p0"].count, 1);
}

#[test]
fn a_close_face_joins_and_a_far_one_starts_another() {
    let mut people = HashMap::new();
    let mut c = clusterer(&mut people, 0.9);
    let first = c.assign(&angled(0.0), cover("a", 0.1));
    let near = c.assign(&angled(8.0), cover("b", 0.1));
    let far = c.assign(&angled(90.0), cover("c", 0.1));
    assert!(!near.created);
    assert_eq!(near.person, first.person);
    assert!(far.created);
    let touched = c.touched.clone();
    drop(c);
    assert_eq!(touched, ["p0".to_string(), "p1".to_string()].into_iter().collect());
    assert_eq!(people["p0"].count, 2);
    assert_eq!(people.len(), 2);
}

#[test]
fn the_centroid_moves_towards_the_faces_that_join() {
    let mut people = HashMap::new();
    let mut c = clusterer(&mut people, 0.8);
    c.assign(&angled(0.0), cover("a", 0.1));
    c.assign(&angled(20.0), cover("b", 0.1));
    drop(c);
    let centroid = &people["p0"].centroid;
    assert!(dot(centroid, &angled(10.0)) > dot(centroid, &angled(0.0)));
    assert!(close(dot(centroid, centroid), 1.0, 1e-5));
}

#[test]
fn a_better_cover_replaces_the_current_one_and_a_marginal_one_does_not() {
    let mut people = HashMap::new();
    {
        let mut c = clusterer(&mut people, 0.5);
        c.assign(&angled(0.0), cover("a", 0.10));
        c.assign(&angled(1.0), cover("b", 0.11));
    }
    assert_eq!(people["p0"].cover.as_ref().unwrap().photo, "a");
    {
        let mut c = clusterer(&mut people, 0.5);
        c.assign(&angled(2.0), cover("c", 0.30));
    }
    assert_eq!(people["p0"].cover.as_ref().unwrap().photo, "c");
}

#[test]
fn people_of_another_model_and_merged_stubs_are_ignored() {
    let other = Person::new("x", "other", angled(0.0));
    let mut stub = Person::new("y", "m", angled(0.0));
    stub.merged_into = Some("z".into());
    let mut people: HashMap<String, Person> = [("x".to_string(), other), ("y".to_string(), stub)].into_iter().collect();
    assert!(clusterer(&mut people, 0.9).assign(&angled(0.0), cover("a", 0.1)).created);
}

#[test]
fn the_histogram_counts_the_nearest_similarity_of_every_face_after_the_first() {
    let mut people = HashMap::new();
    let mut c = clusterer(&mut people, 0.9);
    c.assign(&angled(0.0), cover("a", 0.1));
    assert!(c.similarity_histogram.iter().all(|n| *n == 0));
    c.assign(&angled(0.0), cover("b", 0.1));
    assert_eq!(*c.similarity_histogram.last().unwrap(), 1);
}

#[test]
fn merging_folds_the_smaller_into_the_larger_and_keeps_a_name() {
    let mut a = Person::new("a", "m", angled(0.0));
    a.count = 3;
    a.name = Some("Ada".into());
    let mut b = Person::new("b", "m", angled(30.0));
    assert!(merge_people(&mut a, &mut b));
    assert_eq!(a.merged_into.as_deref(), Some("b"));
    assert_eq!(b.count, 4);
    assert_eq!(b.name.as_deref(), Some("Ada"));
    assert!(close(dot(&b.centroid, &b.centroid), 1.0, 1e-5));
}

#[test]
fn merging_refuses_the_same_person_other_models_and_stubs() {
    let mut a = Person::new("a", "m", angled(0.0));
    let mut same = a.clone();
    let mut b = Person::new("b", "n", angled(0.0));
    assert!(!merge_people(&mut a, &mut same));
    assert!(!merge_people(&mut a, &mut b));
    let mut stub = Person::new("s", "m", angled(0.0));
    stub.merged_into = Some("a".into());
    assert!(!merge_people(&mut stub, &mut a));
}

#[test]
fn ids_resolve_through_chains_and_a_cycle_resolves_to_itself() {
    let person = |id: &str, into: Option<&str>| {
        let mut p = Person::new(id, "m", angled(0.0));
        p.merged_into = into.map(String::from);
        (id.to_string(), p)
    };
    let people: HashMap<String, Person> = [person("a", Some("b")), person("b", Some("c")), person("c", None), person("x", Some("y")), person("y", Some("x"))].into_iter().collect();
    assert_eq!(resolve_person("a", &people), "c");
    assert_eq!(resolve_person("c", &people), "c");
    assert_eq!(resolve_person("unknown", &people), "unknown");
    assert_eq!(resolve_person("x", &people), "x");
}

#[test]
fn a_core_ml_model_is_held_to_a_different_scale_than_a_feature_print() {
    assert!(FaceModelProfile::of("coreml-face-v1").match_threshold < FaceModelProfile::of("vision-featureprint-r1").match_threshold);
}

#[test]
fn the_newest_good_enough_face_is_shown() {
    let candidates = vec![(5, cover("old-best", 0.40)), (0, cover("newest-tiny", 0.05)), (2, cover("recent", 0.25)), (3, cover("older", 0.30))];
    assert_eq!(newest_cover(&candidates).unwrap().photo, "recent");
    assert!(newest_cover(&[]).is_none());
}

#[test]
fn a_chosen_cover_survives_better_faces_and_round_trips() {
    let mut people = HashMap::new();
    {
        let mut c = clusterer(&mut people, 0.5);
        c.assign(&angled(0.0), cover("a", 0.10));
    }
    people.get_mut("p0").unwrap().cover.as_mut().unwrap().chosen = true;
    {
        let mut c = clusterer(&mut people, 0.5);
        c.assign(&angled(1.0), cover("b", 0.90));
    }
    let person = &people["p0"];
    assert_eq!(person.cover.as_ref().unwrap().photo, "a");
    assert!(Person::try_decode(&person.encode()).unwrap().cover.unwrap().chosen);
}

fn stored(op: &serde_json::Value) -> bunkerli_core::tree::photo_index::PhotoRecord {
    match bunkerli_core::tree::photo_index::op_from_json(op).unwrap() {
        bunkerli_core::tree::photo_index::PhotoOp::Create(record) => record,
        _ => panic!("not a create"),
    }
}

fn applied(record: &bunkerli_core::tree::photo_index::PhotoRecord, ops: &[serde_json::Value]) -> bunkerli_core::tree::photo_index::PhotoRecord {
    let ops = ops.iter().map(|op| bunkerli_core::tree::photo_index::op_from_json(op).unwrap()).collect();
    let (changed, _) = bunkerli_core::tree::photo_index::apply_ops(ops, |_| Ok(Some(record.clone()))).unwrap();
    changed.into_iter().next().and_then(|(_, r)| r).unwrap_or_else(|| record.clone())
}

fn read_back(record: &bunkerli_core::tree::photo_index::PhotoRecord) -> Person {
    Person::from_record(&bunkerli_core::tree::photo_index::record_to_json(record)).unwrap()
}

#[test]
fn a_person_round_trips_through_the_people_index() {
    let mut person = Person::new("p1", "m", unit(&[0.6, 0.8]));
    person.name = Some("Ada".into());
    person.hidden = true;
    person.merged_into = Some("p2".into());
    person.count = 7;
    person.cover = Some(PersonCover { photo: "x".into(), face: 1, score: 0.25, chosen: true });
    let back = read_back(&stored(&create_person_op(&person)));
    assert_eq!((back.id.as_str(), back.name.as_deref(), back.hidden, back.shown), ("p1", Some("Ada"), true, false));
    assert_eq!((back.merged_into.as_deref(), back.model.as_str(), back.count), (Some("p2"), "m", 7));
    assert_eq!(back.cover, person.cover);
    assert!(close(dot(&back.centroid, &person.centroid), 1.0, 1e-3));

    let mut plain = Person::new("p3", "m", unit(&[1.0, 0.0]));
    plain.shown = true;
    plain.cover = Some(cover("y", 0.5));
    let back = read_back(&stored(&create_person_op(&plain)));
    assert_eq!((back.name, back.hidden, back.shown, back.merged_into), (None, false, true, None));
    assert_eq!(back.cover, plain.cover, "a cover nobody chose rides in the cluster");
}

#[test]
fn an_edit_sets_only_the_fields_it_changed() {
    let before = Person::new("p1", "m", unit(&[1.0, 0.0]));
    let mut renamed = before.clone();
    renamed.name = Some("Ada".into());
    let ops = person_ops(&before, &renamed, 5);
    assert_eq!(ops.len(), 1, "{ops:?}");
    assert_eq!((ops[0]["field"].as_str(), ops[0]["to"].as_str(), ops[0]["at"].as_u64()), (Some("name"), Some("Ada"), Some(5)));
    assert!(person_ops(&before, &before, 5).is_empty());
    let mut grown = before.clone();
    grown.count += 1;
    let ops = person_ops(&before, &grown, 5);
    assert_eq!(ops.iter().map(|op| op["field"].as_str().unwrap()).collect::<Vec<_>>(), ["cluster"]);
}

/// The bug this layout fixes: one device renames someone while another's scan adds faces to
/// them. Each sets only its own field, so both stand whichever reaches the server first.
#[test]
fn a_rename_and_a_scan_on_two_devices_both_stand_after_merging() {
    let ancestor = Person::new("p1", "m", unit(&[1.0, 0.0]));
    let record = stored(&create_person_op(&ancestor));
    let mut renamed = ancestor.clone();
    renamed.name = Some("Ada".into());
    let mut scanned = ancestor.clone();
    scanned.count = 40;
    let named = applied(&record, &person_ops(&ancestor, &renamed, 20));
    let grown = applied(&record, &person_ops(&ancestor, &scanned, 10));
    for (keep, other) in [(&named, &grown), (&grown, &named)] {
        let (fields, clashes) = bunkerli_core::conflict::record::merge_fields(Some(&record), keep, other);
        let merged = read_back(&bunkerli_core::tree::photo_index::PhotoRecord { key: "p1".into(), fields });
        assert!(clashes.is_empty());
        assert_eq!((merged.name.as_deref(), merged.count), (Some("Ada"), 40));
    }
    let mut merged_away = ancestor.clone();
    merged_away.merged_into = Some("p2".into());
    let both = applied(&applied(&record, &person_ops(&ancestor, &merged_away, 30)), &person_ops(&ancestor, &scanned, 40));
    assert_eq!(read_back(&both).merged_into.as_deref(), Some("p2"), "a later scan of a stale copy keeps the merge");
}
