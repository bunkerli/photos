//! Naming a library's originals by id, through the real backend.
//! Opt-in: `cargo test -p bunkerli-photos --test original_names_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use image::codecs::jpeg::JpegEncoder;
use bunkerli_app::jobs::CancelToken;
use bunkerli_app::session::VaultSession;
use bunkerli_app::uploads::{UploadOptions, UploadRequest};
use bunkerli_app::vault::{VaultApp, futures_block};
use bunkerli_photos::hub::Domain;
use bunkerli_photos::importer::ImportSource;
use bunkerli_photos::model::{LibraryRef, meta_name_for, original_name_for};
use bunkerli_photos::seed::picture;
use bunkerli_photos::sidecars::read_sidecar_xml;
use bunkerli_photos::xmp::parse_xmp_summary;

fn settle(app: &Arc<VaultApp>) {
    bunkerli_core::blobs::runtime().block_on(async { tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.unwrap() });
}

fn sidecar_name(app: &Arc<VaultApp>, id: &str) -> Option<String> {
    parse_xmp_summary(&read_sidecar_xml(app, &LibraryRef::main(), id).unwrap().unwrap()).unwrap().original_file_name
}

#[test]
#[ignore]
fn originals_named_by_name_are_renamed_to_their_ids() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let (dir, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let app = bunkerli_photos::projections::open_photos(VaultSession::register(&backend.url, "original-names", "a good password", None, dir.path()).unwrap()).unwrap();
    app.create_folder(&[], "Photos").unwrap();
    let sources: Vec<ImportSource> = (1..=3)
        .map(|n| {
            let path = files.path().join(format!("{n}.jpg"));
            let mut bytes = Vec::new();
            JpegEncoder::new_with_quality(&mut bytes, 90).encode_image(&picture(n, 160, 120)).unwrap();
            std::fs::write(&path, bytes).unwrap();
            ImportSource { name: "IMG_1234.jpg".into(), path: path.to_string_lossy().into_owned() }
        })
        .collect();
    let d = Domain::new(&app, LibraryRef::main(), None, None);
    d.importer.import_photos(&sources, &|| false).unwrap();
    settle(&app);
    d.library.reload().unwrap();
    let mut photos = d.library.view().photos.clone();
    photos.sort_by_key(|p| p.original.id.clone());
    let ids: Vec<String> = photos.iter().map(|p| p.original.id.clone().unwrap()).collect();
    assert!(photos.iter().zip(&ids).all(|(p, id)| p.name() == original_name_for(id, "IMG_1234.jpg")), "imported by id");

    // The layout before: names made unique, one sidecar without the name, two in an album.
    let lib = LibraryRef::main();
    let legacy = ["IMG_1234.jpg", "IMG_1234 (2).jpg", "IMG_1234 (3).jpg"];
    let renames: Vec<(String, String)> = photos.iter().zip(legacy).map(|(p, l)| (p.name().to_string(), l.to_string())).collect();
    app.rename_items(&lib.root, &renames).unwrap();
    let xml = read_sidecar_xml(&app, &lib, &ids[2]).unwrap().unwrap();
    let start = xml.find("<bunkerli:OriginalFileName>").unwrap();
    let end = xml.find("</bunkerli:OriginalFileName>").unwrap() + "</bunkerli:OriginalFileName>".len();
    let stripped = files.path().join("stripped.xmp");
    std::fs::write(&stripped, format!("{}{}", &xml[..start], &xml[end..])).unwrap();
    futures_block(app.add_uploads(&[UploadRequest { parent_path: lib.meta(), name: meta_name_for(&ids[2]), local_source_path: stripped.to_string_lossy().into_owned() }], UploadOptions::default(), None)).unwrap();
    settle(&app);
    d.library.reload().unwrap();
    d.albums.create_album("Trip").unwrap();
    settle(&app);
    d.library.reload().unwrap();
    let view = d.library.view();
    let members: Vec<_> = view.photos.iter().filter(|p| p.name() == legacy[0] || p.name() == legacy[2]).cloned().collect();
    assert_eq!(d.albums.add_to_album("Trip", &members).unwrap(), 2);
    settle(&app);
    d.library.reload().unwrap();
    assert_eq!(sidecar_name(&app, &ids[2]), None);

    assert_eq!(d.names.name_by_id(&|| false).unwrap(), 3);
    settle(&app);
    d.library.reload().unwrap();

    let main = futures_block(app.listing_for(&lib.root)).unwrap();
    let named: BTreeSet<(String, String)> = main.iter().filter(|i| !i.is_dir && !i.name.starts_with('.')).map(|i| (i.id.clone().unwrap(), i.name.clone())).collect();
    let expected: BTreeSet<(String, String)> = ids.iter().map(|id| (id.clone(), original_name_for(id, "x.jpg"))).collect();
    assert_eq!(named, expected, "same ids, named by id");
    let trip: BTreeSet<String> = futures_block(app.listing_for(&lib.album_path("Trip"))).unwrap().into_iter().map(|i| i.name).collect();
    assert_eq!(trip, BTreeSet::from([original_name_for(&ids[0], "x.jpg"), original_name_for(&ids[2], "x.jpg")]), "album entries follow");
    assert!(d.library.photos_in_album("Trip").unwrap().iter().all(|p| p.record.is_some()), "album entries find their records by id");
    assert_eq!(sidecar_name(&app, &ids[0]).as_deref(), Some("IMG_1234.jpg"));
    assert_eq!(sidecar_name(&app, &ids[1]).as_deref(), Some("IMG_1234.jpg"), "the sidecar's name, not \"IMG_1234 (2).jpg\"");
    assert_eq!(sidecar_name(&app, &ids[2]).as_deref(), Some("IMG_1234 (3).jpg"), "a sidecar without the name keeps the one it had");
    assert_eq!(d.names.name_by_id(&|| false).unwrap(), 0, "nothing left to do");
}
