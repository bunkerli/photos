//! Ported from `photos/test/clip_tokenizer_test.dart` and `semantic_vector_test.dart`, against
//! the shipped tokenizer, and a small made-up one for when that is not there.

use bunkerli_photos::semantic::*;

/// None, and the test is skipped, when `scripts/fetch-assets.sh` has not fetched the search model.
fn tokenizer() -> Option<ClipTokenizer> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../models/semantic/tokenizer.json");
    if !std::path::Path::new(path).exists() {
        eprintln!("skipped: no search model (BUNKERLI_SEMANTIC_SEARCH=YES scripts/fetch-assets.sh)");
        return None;
    }
    Some(ClipTokenizer::from_json(&std::fs::read_to_string(path).unwrap()).unwrap())
}

#[test]
fn matches_reference_tinyclip_tokens_and_padding() {
    let Some(t) = tokenizer() else { return };
    let (ids, mask) = t.encode("a dog running through snow").unwrap();
    assert_eq!(&ids[..7], &[49406, 320, 1929, 2761, 1417, 2583, 49407]);
    assert_eq!(ids.len(), 77);
    assert!(ids[7..].iter().all(|i| *i == 49407));
    assert!(mask[..7].iter().all(|m| *m == 1) && mask[7..].iter().all(|m| *m == 0));
}

#[test]
fn normalizes_unicode_case_whitespace_and_punctuation() {
    let Some(t) = tokenizer() else { return };
    assert_eq!(&t.encode("SUNSET over_the-sea").unwrap().0[..8], &[49406, 3424, 962, 318, 518, 268, 2102, 49407]);
    let (ids, _) = t.encode("Cafe\u{0301}  DE\u{0301}JA\u{0300}   vu!").unwrap();
    assert_eq!(ids[0], 49406);
    assert!(ids.contains(&49407));
}

#[test]
fn truncates_content_while_keeping_the_end_token() {
    let Some(t) = tokenizer() else { return };
    let (ids, mask) = t.encode(&vec!["dog"; 100].join(" ")).unwrap();
    assert_eq!(ids.len(), 77);
    assert_eq!(ids[0], 49406);
    assert!(ids[1..76].iter().all(|i| *i == 1929));
    assert_eq!(ids[76], 49407);
    assert!(mask.iter().all(|m| *m == 1));
}

fn small(merges: serde_json::Value) -> Result<ClipTokenizer, String> {
    let vocab = serde_json::json!({
        "d": 1, "o": 2, "g</w>": 3, "do": 4, "dog</w>": 5, "g": 6, "!</w>": 7, "\u{c3}": 8, "\u{a9}</w>": 9,
        "<|startoftext|>": 49406, "<|endoftext|>": 49407
    });
    ClipTokenizer::from_json(&serde_json::json!({"model": {"vocab": vocab, "merges": merges}}).to_string())
}

#[test]
fn letters_merge_by_rank_and_both_ways_of_writing_a_merge_are_read() {
    for merges in [serde_json::json!(["d o", "do g</w>"]), serde_json::json!([["d", "o"], ["do", "g</w>"]])] {
        let t = small(merges).unwrap();
        let (ids, mask) = t.encode("  DOG!  dog e\u{301}").unwrap();
        assert_eq!(&ids[..8], &[49406, 5, 7, 5, 8, 9, 49407, 49407]);
        assert_eq!((ids.len(), mask.iter().sum::<i32>()), (77, 7));
        let (ids, mask) = t.encode(&vec!["dog"; 100].join(" ")).unwrap();
        assert!(ids[1..76].iter().all(|i| *i == 5) && ids[76] == 49407 && mask.iter().all(|m| *m == 1));
        assert!(t.encode("cat").is_err(), "a letter it does not know");
    }
    assert_eq!(&small(serde_json::json!([])).unwrap().encode("dog").unwrap().0[..5], &[49406, 1, 2, 3, 49407]);
}

#[test]
fn a_file_that_is_no_clip_tokenizer_is_refused() {
    assert!(small(serde_json::json!(["d o g"])).is_err());
    assert!(small(serde_json::json!([5])).is_err());
    for source in ["", "{}", r#"{"model": {}}"#, r#"{"model": {"vocab": {"a": 1}, "merges": []}}"#] {
        assert!(ClipTokenizer::from_json(source).is_err(), "{source}");
    }
}

#[test]
fn a_vector_round_trips_and_keeps_its_direction() {
    let embedding: Vec<f32> = (0..512).map(|i| ((i as f32) * 0.37).sin()).collect();
    let file = SemanticVectorFile::quantize(MODEL_ID, "abc", &embedding).unwrap();
    let decoded = SemanticVectorFile::try_decode(&file.encode()).unwrap();
    assert_eq!(decoded, file);
    let unit = normalized(&embedding).unwrap();
    let dot: f64 = decoded.values.iter().zip(&unit).map(|(b, q)| *b as i8 as f64 * decoded.scale as f64 * *q as f64).sum();
    let norm: f64 = decoded.values.iter().map(|b| (*b as i8 as f64 * decoded.scale as f64).powi(2)).sum::<f64>().sqrt();
    assert!(dot / norm > 0.999);
}
