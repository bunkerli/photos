//! Repairing photos that have no thumbnail, against a throwaway local `bunkerli-server`. Opt-in (it
//! builds the server): `cargo test -p bunkerli-api --test thumbnails_api_live -- --ignored`

mod common;

use common::*;
use std::sync::Arc;
use bunkerli_api::*;
use bunkerli_app::uploads::{UploadOptions, UploadRequest};
use bunkerli_photos::model::LibraryRef;
use bunkerli_photos::record::set_field_op;
use serde_json::{Value, json};

fn until(app: &Arc<PhotosApp>, what: &str, mut ok: impl FnMut(&Arc<PhotosApp>) -> bool) {
    wait(what, || {
        app.clone().reload().wait().unwrap();
        ok(app)
    });
}

#[test]
#[ignore]
fn photos_without_a_thumbnail_get_one_made_from_their_original() {
    let server = Server::start();
    let app = server.photos("thumbs", "a");
    app.clone().add_sample_photos(2).wait().unwrap();
    until(&app, "the samples show", |a| a.count() == 2);
    let vault = app.core().vault_app().clone();

    let first = app.window(0, 1).remove(0);
    let edit = set_field_op(first.record_key.as_deref().unwrap(), "thumb", json!(first.thumb.clone().unwrap()), Value::Null);
    vault.edit_index(&LibraryRef::main().index(), vec![edit]).unwrap();
    until(&app, "the thumbnail is gone", |a| a.window(0, 2).iter().any(|p| p.thumb.is_none()));

    let sources = server.dir("sources");
    std::fs::create_dir_all(&sources).unwrap();
    let source = jpeg(std::path::Path::new(&sources), "loose.jpg", 7);
    let upload = UploadRequest { parent_path: LibraryRef::main().root.clone(), name: "loose.jpg".into(), local_source_path: source };
    bunkerli_core::blobs::runtime().block_on(vault.add_uploads(&[upload], UploadOptions::default(), None)).unwrap();
    until(&app, "the loose original shows", |a| a.count() == 3);
    until(&app, "the original is uploaded", |a| a.window(0, 3).iter().all(|p| !p.is_pending));

    assert_eq!(app.regenerate_missing_thumbnails().unwrap(), 2);
    until(&app, "every photo has a thumbnail", |a| a.window(0, 3).iter().all(|p| p.thumb.is_some() && p.record_key.is_some()));
    assert_eq!(app.regenerate_missing_thumbnails().unwrap(), 0);
}
