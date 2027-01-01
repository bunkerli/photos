//! The People section against a throwaway local `bunkerli-server`, with a face finder that sees one
//! of two faces in every photo. Opt-in (it builds the server):
//! `cargo test -p bunkerli-api --test people_api_live -- --ignored`

mod common;

use bunkerli_api::Wait;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::*;
use bunkerli_api::*;

#[derive(Default)]
struct TwoFaces {
    seen: AtomicUsize,
}

impl FaceAnalyzerHost for TwoFaces {
    fn model(&self) -> Option<String> {
        Some("test-model".into())
    }

    fn analyze(&self, path: Option<String>, bytes: Option<Vec<u8>>, _max_side: u32) -> Option<FaceAnalysisInfo> {
        let n = self.seen.fetch_add(1, Ordering::SeqCst);
        let len = match (path, bytes) {
            (_, Some(b)) => b.len(),
            (Some(p), None) => std::fs::metadata(p).ok()?.len() as usize,
            _ => return None,
        };
        let mut embedding = vec![0.0f32; 128];
        embedding[len % 2] = 1.0;
        embedding[2 + n % 3] = 0.05;
        let face = DetectedFaceInfo { x: 0.3, y: 0.3, w: 0.3, h: 0.3, quality: Some(0.9), yaw: Some(0.0), embedding };
        Some(FaceAnalysisInfo { model: "test-model".into(), width: 256, height: 256, faces: vec![face] })
    }
}

#[test]
#[ignore]
fn people_are_found_named_merged_and_reassigned() {
    let server = Server::start();
    let app = server.photos("people", "a");
    app.clone().add_sample_photos(8).wait().unwrap();
    app.clone().reload().wait().unwrap();
    let heard = Arc::new(Heard::default());
    app.watch_people(heard.clone());
    let status = app.clone().people_status().wait();
    assert!(!status.enabled && status.state == "off");
    app.clone().people_sync().wait();

    app.people_set_only_while_charging(false).unwrap();
    app.people_set_background(true).unwrap();
    app.clone().people_set_enabled(true).wait().unwrap();
    app.clone().people_set_minimum_appearances(1).wait().unwrap();
    let analyzer = Arc::new(TwoFaces::default());
    app.start_jobs(analyzer.clone());
    app.people_poke();
    app.clone().people_run_now().wait();
    wait("the photos are analysed", || app.clone().people_backlog().wait() == 0 && !app.clone().people_status().wait().running);
    assert!(analyzer.seen.load(Ordering::SeqCst) >= 8);
    wait("people are shown", || !app.clone().people().wait().is_empty());
    let status = app.clone().people_status().wait();
    assert!(status.enabled && status.loaded && !status.status_line.is_empty());
    assert_eq!(status.minimum_appearances, 1);
    assert!(heard.count() > 0);
    app.clone().people_sync().wait();

    let people = app.clone().people().wait();
    let first = people[0].clone();
    assert_eq!(app.person(first.id.clone()).unwrap().id, first.id);
    assert!(app.person("nobody".into()).is_none());
    let photos = app.clone().person_photos(first.id.clone()).wait();
    assert!(!photos.is_empty());
    let keys: Vec<String> = photos.iter().map(|p| p.key.clone()).collect();
    assert!(app.clone().people_in_photos(vec![keys[0].clone()]).wait().contains(&first.id));

    app.clone().person_rename(first.id.clone(), "Ada".into()).wait().unwrap();
    assert_eq!(app.person(first.id.clone()).unwrap().name.as_deref(), Some("Ada"));
    assert!(app.clone().person_set_cover(first.id.clone(), keys[keys.len() - 1].clone()).wait().unwrap());
    assert!(!app.clone().person_set_cover(first.id.clone(), "missing".into()).wait().unwrap());
    app.clone().person_set_hidden(first.id.clone(), true).wait().unwrap();
    assert!(app.clone().hidden_people().wait().iter().any(|p| p.id == first.id));
    app.clone().person_set_hidden(first.id.clone(), false).wait().unwrap();

    let all: Vec<String> = app.window(0, 100).iter().map(|p| p.key.clone()).collect();
    if let Some(second) = app.clone().people().wait().into_iter().find(|p| p.id != first.id) {
        let moved = app.clone().person_reassign(second.id.clone(), app.clone().person_photos(second.id.clone()).wait().iter().take(1).map(|p| p.key.clone()).collect(), Some(first.id.clone())).wait().unwrap();
        assert_eq!(moved, 1);
        assert!(app.clone().person_merge(second.id.clone(), first.id.clone()).wait().unwrap());
    }
    assert!(app.clone().person_attribute(first.id.clone(), all.clone()).wait().unwrap() <= all.len() as u64);
    assert_eq!(app.clone().person_reassign(first.id.clone(), vec![keys[0].clone()], None).wait().unwrap(), 1);

    app.people_reanalyse();
    app.people_stop();
    app.clone().people_set_enabled(false).wait().unwrap();
    app.unwatch_people();
}
