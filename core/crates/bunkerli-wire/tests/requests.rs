use bunkerli_wire::endpoints::{Commit, Contribute, DeleteMirrorConfig, GetBlob, PutBlobBatch};
use bunkerli_wire::{Method, Wire};

#[test]
fn json_fields_skip_none_and_route_fields_fill_the_path() {
    let parents = vec!["aa".to_string()];
    let parts = Commit { vault_id: "v1", parents: &parents, root_hash: "bb", seq: 3, seal: "cc", note: None, delete_epoch: Some(2) }.into_request().unwrap().into_parts();
    assert_eq!(parts.method, Method::Post);
    assert_eq!(parts.path_and_query, "/vault/v1/commit");
    let (content_type, body) = parts.body.unwrap();
    assert_eq!(content_type, "application/json");
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json, serde_json::json!({"parents": ["aa"], "root_hash": "bb", "seq": 3, "seal": "cc", "delete_epoch": 2}));
}

#[test]
fn query_headers_and_raw_bodies() {
    let parts = DeleteMirrorConfig { slot: "s", expected_version: 4 }.into_request().unwrap().into_parts();
    assert_eq!(parts.path_and_query, "/account/mirrors/s?expectedVersion=4");
    assert!(parts.body.is_none());

    let parts = Contribute { share_id: "sh", hash: "ab", token_hex: "00ff".into(), note_base64: "bm90ZQ".into(), sealed_file: vec![1, 2] }.into_request().unwrap().into_parts();
    assert_eq!(parts.headers, vec![("x-share-token", "00ff".to_string()), ("x-share-meta", "bm90ZQ".to_string())]);
    assert_eq!(parts.body, Some(("application/octet-stream", vec![1, 2])));
}

#[test]
fn unsafe_path_segments_and_bad_hashes_are_refused() {
    assert!(GetBlob { vault_id: "v", hash: "../x" }.into_request().is_err());
    let item = ("zz".to_string(), vec![1]);
    let err = PutBlobBatch { vault_id: "v", items: &[&item] }.into_request().unwrap_err();
    assert_eq!(err.0, "not a blob hash: zz");
}
