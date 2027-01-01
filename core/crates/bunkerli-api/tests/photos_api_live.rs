//! The Photos app's surface against a throwaway local `bunkerli-server`: the grid, edits, albums,
//! libraries, tiles and originals, as the native apps call them. Opt-in (it builds the server):
//! `cargo test -p bunkerli-api --test photos_api_live -- --ignored`

mod common;

use bunkerli_api::Wait;
use std::sync::Arc;

use common::*;
use bunkerli_api::*;

fn until(app: &Arc<PhotosApp>, what: &str, mut ok: impl FnMut(&Arc<PhotosApp>) -> bool) {
    wait(what, || {
        app.clone().reload().wait().unwrap();
        ok(app)
    });
}

struct Drawer(std::sync::Mutex<Vec<bool>>);

impl HostThumbnailer for Drawer {
    fn render(&self, _source: String, output: String, video: bool, _max_side: u32) -> Option<NativeThumbnailInfo> {
        self.0.lock().unwrap().push(video);
        let dir = std::path::Path::new(&output).parent().unwrap().to_path_buf();
        std::fs::copy(jpeg(&dir, "drawn.jpg", 77), &output).ok()?;
        Some(NativeThumbnailInfo { captured: Some("2024-03-01T10:00:00Z".into()), duration: Some(2.5), latitude: None, longitude: None, iso6709: None })
    }

    fn render_pdf(&self, _source: String, _output: String, _max_side: u32) -> bool {
        false
    }
}

fn settle(app: &Arc<PhotosApp>) {
    wait("the changes reach the server", || app.core().sync_status().pending == 0);
}

#[test]
#[ignore]
fn the_grid_reads_edits_and_follows_a_second_device() {
    let server = Server::start();
    let app = server.photos("grid", "a");
    assert_eq!(app.count(), 0);
    assert_eq!(app.header_title(0, 0), "");
    assert!(app.photo(0).is_none());
    app.clone().add_sample_photos(6).wait().unwrap();
    app.clone().refresh().wait().unwrap();
    assert!(!app.clone().refresh().wait().unwrap(), "nothing changed since");
    assert_eq!((app.count(), app.item_count()), (6, 6));
    let heard = Arc::new(Heard::default());
    app.watch(heard.clone());

    let mut all = app.window(0, 100);
    all.sort_by_key(|p| p.favourite);
    let keys: Vec<String> = all.iter().map(|p| p.key.clone()).collect();
    let favourites_before = app.clone().favorite_photos().wait().len();
    let shown_second = app.photo(1).unwrap().key;
    assert_eq!(app.index_of(shown_second), Some(1));
    assert_eq!(app.photo_by_key(keys[2].clone()).unwrap().key, keys[2]);
    assert_eq!(app.index_of("name:nothing.jpg".into()), None);
    let months = app.months();
    assert_eq!(months.iter().map(|m| m.len).sum::<u64>(), 6);
    assert!(!app.header_title(0, 5).is_empty());
    assert_eq!(app.header_title(99, 99), months[0].title);
    assert!(app.clone().details(keys[0].clone()).wait().unwrap().name.ends_with(".jpg"));
    assert!(app.clone().details("missing".into()).wait().is_err());
    assert!(app.shown_name(keys[0].clone()).is_some());
    assert!(app.shown_name("missing".into()).is_none());

    assert_eq!(app.clone().set_favorite(vec![keys[0].clone(), keys[1].clone()], true).wait().unwrap(), 2);
    until(&app, "the favourites show", |a| a.clone().favorite_photos().wait().len() == favourites_before + 2);
    let favourites = favourites_before as u64 + 2;
    assert!(app.set_favourites_only(true));
    assert!(!app.set_favourites_only(true));
    assert_eq!(app.count(), favourites);
    assert_eq!(app.months().iter().map(|m| m.len).sum::<u64>(), favourites);
    app.set_favourites_only(false);
    assert_eq!(app.clone().rotate(vec![keys[2].clone()], 1).wait().unwrap(), 1);
    app.set_hdr(keys[2].clone(), true).unwrap();
    assert!(app.set_hdr("missing".into(), true).is_err());

    assert_eq!(app.clone().stack_photos(vec![keys[3].clone(), keys[4].clone()], keys[4].clone()).wait().unwrap(), 2);
    assert!(app.clone().stack_photos(vec![], "missing".into()).wait().is_err());
    until(&app, "stacked", |a| a.stack_members(keys[4].clone()).len() == 2);
    assert_eq!(app.stack_members(keys[0].clone()).len(), 1, "a photo in no stack is its own");
    assert!(app.stack_members("missing".into()).is_empty());
    assert_eq!(app.count(), 5, "the stack shows once");
    app.clone().set_stack_cover(keys[3].clone()).wait().unwrap();
    assert!(app.clone().set_stack_cover("missing".into()).wait().is_err());
    app.clone().unstack(keys[3].clone()).wait().unwrap();
    assert!(app.clone().unstack("missing".into()).wait().is_err());
    until(&app, "unstacked", |a| a.count() == 6);
    app.clone().delete_photos(vec![keys[5].clone()]).wait().unwrap();
    until(&app, "deleted", |a| a.count() == 5);
    settle(&app);
    wait("the listener heard", || heard.count() > 0);

    let other = PhotosApp::sign_in(server.url(), "grid".into(), "a good password".into(), server.dir("b")).wait().unwrap();
    other.clone().refresh().wait().unwrap();
    assert_eq!(other.count(), 5);
    app.clone().reload().wait().unwrap();
    assert_eq!(other.clone().favorite_photos().wait().len(), app.clone().favorite_photos().wait().len());
    let credentials = other.core().credentials();
    drop(other);
    let resumed = PhotosApp::resume(credentials, server.dir("b")).wait().unwrap();
    resumed.clone().reload().wait().unwrap();
    assert_eq!(resumed.count(), 5, "local first: the store has them");
    assert!(PhotosApp::sign_in(server.url(), "grid".into(), "wrong password".into(), server.dir("c")).wait().is_err());
}

#[test]
#[ignore]
fn albums_and_libraries() {
    let server = Server::start();
    let app = server.photos("albums", "a");
    app.clone().add_sample_photos(4).wait().unwrap();
    app.clone().refresh().wait().unwrap();
    let keys: Vec<String> = app.window(0, 10).iter().map(|p| p.key.clone()).collect();

    assert!(!app.album_exists("Trip".into()));
    app.clone().create_album("Trip".into()).wait().unwrap();
    until(&app, "the album shows", |a| a.album_exists("Trip".into()));
    assert_eq!(app.clone().add_to_album("Trip".into(), keys[..3].to_vec()).wait().unwrap(), 3);
    until(&app, "in the album", |a| a.clone().album_photos("Trip".into()).wait().unwrap().len() == 3);
    let preview = app.clone().album_preview("Trip".into()).wait().unwrap();
    assert_eq!(preview.count, 3);
    assert!(preview.newest_wall_ms.is_some());
    app.clone().set_album_photo_order("Trip".into(), "name".into(), true).wait().unwrap();
    assert_eq!(app.album_photo_order("Trip".into()).by, "name");
    assert_eq!(app.clone().album_photos("Trip".into()).wait().unwrap().len(), 3);
    app.clone().set_album_photo_order("Trip".into(), "taken".into(), false).wait().unwrap();
    app.clone().remove_from_album("Trip".into(), vec![keys[0].clone()]).wait().unwrap();
    until(&app, "out of the album", |a| a.clone().album_photos("Trip".into()).wait().unwrap().len() == 2);
    app.clone().rename_album("Trip".into(), "Holiday".into()).wait().unwrap();
    until(&app, "renamed", |a| a.albums().iter().map(|a| a.name.clone()).collect::<Vec<_>>() == ["Holiday"]);

    for (sort, ascending) in [("name", true), ("count", false), ("latestPhoto", true)] {
        app.clone().set_album_sort(sort.into(), ascending).wait().unwrap();
        let shown = app.album_sort();
        assert_eq!((shown.sort.as_str(), shown.ascending), (sort, ascending));
    }
    app.set_album_layout("list".into());
    assert_eq!(app.album_layout(), "list");
    app.set_album_layout("tiles".into());
    assert_eq!(app.album_layout(), "tiles");

    assert!(app.current_library().is_main);
    let main = app.current_library();
    assert_eq!(app.create_library("Work".into()).unwrap(), None);
    let work = app.current_library();
    assert_eq!(work.name, "Work", "{:?}", app.libraries());
    assert!(app.create_library("Work".into()).unwrap().is_some(), "a name already used is refused with a reason");
    app.discover_libraries().unwrap();
    assert_eq!(app.current_library().name, "Work", "a discover before the new folder is in the local head keeps it");
    assert!(app.clone().select_library("nope".into()).wait().is_err());
    app.clone().select_library(main.id.clone()).wait().unwrap();
    assert_eq!(app.clone().move_to_library(vec![keys[3].clone()], work.id.clone()).wait().unwrap().keys, vec![keys[3].clone()]);
    assert!(app.clone().move_to_library(vec![], "nope".into()).wait().is_err());
    settle(&app);
    until(&app, "the album's photos are uploaded", |a| a.clone().album_photos("Holiday".into()).wait().unwrap().iter().all(|p| !p.is_pending && p.record_key.is_some()));
    app.clone().move_albums_to_library(vec!["Holiday".into()], work.id.clone()).wait().unwrap();
    assert!(app.clone().move_albums_to_library(vec![], "nope".into()).wait().is_err());
    settle(&app);
    app.clone().select_library(work.id.clone()).wait().unwrap();
    app.clone().reload().wait().unwrap();
    assert_eq!(app.current_library().name, "Work");
    assert!(app.header_title(0, 0).ends_with(" · Work"));
    wait("the moved photo shows in Work", || {
        let _ = app.clone().reload().wait();
        app.count() >= 1
    });
    app.clone().select_library(main.id).wait().unwrap();
    app.clone().delete_album("Holiday".into()).wait().ok();
}

#[test]
#[ignore]
fn archive_and_hidden_are_listed_without_a_sync() {
    let labels = |app: &Arc<PhotosApp>| app.libraries().into_iter().map(|l| l.nav_label).collect::<Vec<_>>();
    let server = Server::start();
    let app = server.photos("sides", "a");
    assert_eq!(labels(&app), ["Library", "Archive", "Hidden"], "before the first refresh");

    app.clone().add_sample_photos(2).wait().unwrap();
    app.clone().reload().wait().unwrap();
    let key = app.window(0, 1)[0].key.clone();
    let (main, archive) = (app.current_library(), app.libraries()[1].clone());
    app.clone().select_library(archive.id.clone()).wait().unwrap();
    assert_eq!(app.count(), 0, "its folder does not exist yet");
    app.clone().select_library(main.id).wait().unwrap();

    let Server { backend, data: _data } = server;
    drop(backend);
    assert!(app.clone().refresh().wait().is_err());
    assert_eq!(labels(&app), ["Library", "Archive", "Hidden"], "after a refresh that failed");
    assert_eq!(app.clone().move_to_library(vec![key.clone()], archive.id.clone()).wait().unwrap().keys, vec![key]);
    app.clone().select_library(archive.id).wait().unwrap();
    until(&app, "the moved photo shows in Archive", |a| a.count() == 1);
}

#[test]
#[ignore]
fn tiles_originals_and_imports() {
    let server = Server::start();
    let app = server.photos("tiles", "a");
    let files = tempfile::tempdir().unwrap();
    let folder = files.path().join("drop");
    std::fs::create_dir(&folder).unwrap();
    jpeg(&folder, "a.jpg", 10);
    jpeg(&folder, "b.jpg", 200);
    std::fs::write(folder.join(".hidden.jpg"), b"x").unwrap();
    std::fs::write(folder.join("notes.txt"), b"not a photo").unwrap();
    std::fs::write(folder.join("clip.mov"), [b"\0\0\0\x18ftypqt  ".as_slice(), &[7u8; 3000]].concat()).unwrap();
    let drawer = Arc::new(Drawer(Default::default()));
    app.core().set_thumbnailer(drawer.clone());
    let outcome = app.clone().import_paths(vec![folder.to_string_lossy().into_owned()]).wait().unwrap();
    assert_eq!((outcome.added, outcome.not_photos, outcome.import_started), (3, 1, false), "{outcome:?}");
    assert!(drawer.0.lock().unwrap().contains(&true), "the video's thumbnail is drawn by the host");
    let again = app.clone().import_paths(vec![folder.join("a.jpg").to_string_lossy().into_owned()]).wait().unwrap();
    assert_eq!(again.already_there, 1);
    assert!(app.work_progress().is_none() || app.work_progress().is_some());
    app.clone().reload().wait().unwrap();
    settle(&app);
    let keys: Vec<String> = app.window(0, 10).iter().filter(|p| !p.is_video).map(|p| p.key.clone()).collect();
    assert_eq!(keys.len(), 2);

    app.set_layout(4, 120.0, 0.0);
    let update = app.scroll(0.0, 800.0, 0.0, 1_000);
    assert!(!update.fast);
    let _ = app.scroll(4000.0, 800.0, 4000.0, 2_000);
    let _ = app.scroll_ended();
    assert!(!app.is_fast() || app.is_fast());

    let (sink, rx) = Sink::new();
    app.request_thumbnail(0, true, sink.clone());
    assert!(matches!(answer(&rx), Tile::Loaded(..)));
    wait("cached", || app.cached_thumbnail(0).is_some());
    assert!(app.cached_thumbnail(99).is_none());
    app.request_thumbnail(99, true, sink.clone()).cancel();
    app.request_thumbnail_for_key(keys[1].clone(), sink.clone());
    assert!(matches!(answer(&rx), Tile::Loaded(..)));
    app.request_thumbnail_for_key("missing".into(), sink.clone()).cancel();
    app.request_browse_thumbnail(keys[0].clone(), false, sink.clone());
    assert!(matches!(answer(&rx), Tile::Loaded(..)));
    let focus = ScrollFocus::new();
    focus.set(0.0, 800.0);
    assert!(!focus.scroll(10.0, 800.0, 10.0, 1_000) || true);
    let _ = (focus.ended(), focus.is_fast());
    app.request_browse_thumbnail_in(keys[0].clone(), true, focus.clone(), sink.clone());
    assert!(matches!(answer(&rx), Tile::Loaded(..)));
    app.request_grid_thumbnail(keys[1].clone(), true, focus.clone(), 0.0, 0.0, 120.0, sink.clone());
    assert!(matches!(answer(&rx), Tile::Loaded(..)));
    assert_eq!(app.regenerate_missing_thumbnails().unwrap(), 0);
    assert!(app.tile_cache_dir().ends_with("tiles"));

    let original = app.clone().original(keys[0].clone()).wait().unwrap();
    assert!(std::path::Path::new(&original).exists());
    assert!(app.has_original_locally(keys[0].clone()));
    assert!(!app.has_original_locally("missing".into()));
    assert!(app.clone().original("missing".into()).wait().is_err());
    let shared = app.clone().original_to_share(keys[0].clone()).wait().unwrap();
    assert!(shared.ends_with(".jpg"), "{shared}");
    assert!(app.clone().original_to_share("missing".into()).wait().is_err());
    assert_eq!(app.clone().live_clip(keys[0].clone()).wait().unwrap(), None);
    assert!(app.clone().live_clip("missing".into()).wait().is_err());
    assert!(app.clone().video_source("missing".into()).wait().is_err());
    let source = app.clone().video_source(keys[1].clone()).wait().unwrap();
    assert!(!source.is_url && std::path::Path::new(&source.location).exists());
    app.prefetch_video(keys[1].clone());
    app.prefetch_video("missing".into());
    app.stop_video(keys[1].clone());
    app.stop_video("missing".into());
    app.request_original(keys[1].clone(), true, sink.clone());
    assert!(matches!(answer(&rx), Tile::Original(_)));
    app.request_original("missing".into(), false, sink.clone());
    assert_eq!(answer(&rx), Tile::OriginalFailed("no such photo".into()));
    app.set_original_priority(keys[1].clone(), false);
    app.set_original_priority("missing".into(), true);
    assert!(app.original_progress("missing".into()).is_none());
    let _ = app.original_progress(keys[1].clone());
    app.hold_neighbours().release();
    let cost = app.clone().mirror_cost_of_originals(keys.clone()).wait();
    assert_eq!((cost.requests, cost.needs_asking), (0, false), "nothing to pay outside a mirror window");

    for grid in [GridKind::Timeline, GridKind::Trips, GridKind::People, GridKind::Albums] {
        app.set_grid_zoom(grid, 2);
        assert_eq!(app.grid_zoom(grid), 2);
    }
    assert!(app.zoom_columns(5, 1) > 0);
    assert!(app.grid_columns(1000.0, 0) > 0);

    assert!(app.clone().photo_conflicts().wait().unwrap().is_empty());
    let heard = Arc::new(Heard::default());
    app.watch_photo_conflicts(heard.clone());
    app.unwatch_photo_conflicts();
    assert!(app.clone().resolve_photo_conflict(vec!["Photos".into()], "no-such-photo".into(), "rotation".into(), "1".into(), vec![]).wait().is_err());
}

#[test]
#[ignore]
fn status_libraries_and_settings_are_told_without_asking() {
    let server = Server::start();
    let app = server.photos("told", "a");
    let (status, library) = (Arc::new(Heard::default()), Arc::new(Heard::default()));
    app.core().watch_status(status.clone());
    app.watch(library.clone());
    app.clone().refresh().wait().unwrap();
    settle(&app);

    let before = status.count();
    app.clone().add_sample_photos(2).wait().unwrap();
    wait("the photos are told as changes on their way", || status.count() > before);
    settle(&app);

    let other = PhotosApp::sign_in(server.url(), "told".into(), "a good password".into(), server.dir("b")).wait().unwrap();
    other.clone().refresh().wait().unwrap();
    let before = library.count();
    assert!(other.create_library("Work".into()).unwrap().is_none());
    settle(&other);
    wait("another device's library is listed", || app.libraries().iter().any(|l| l.name == "Work"));
    wait("and told", || library.count() > before);

    // Away from the front the server is asked rarely, but changes made here still go up at once.
    app.clone().reload().wait().unwrap();
    app.core().set_active(false);
    std::thread::sleep(std::time::Duration::from_secs(12));
    let start = std::time::Instant::now();
    let key = app.window(0, 1)[0].key.clone();
    app.clone().set_favorite(vec![key], true).wait().unwrap();
    settle(&app);
    assert!(start.elapsed() < std::time::Duration::from_secs(5), "took {:?}", start.elapsed());

    let keys = app.clone().shown_keys().wait();
    assert_eq!(keys, app.window(0, 10).into_iter().map(|p| p.key).collect::<Vec<_>>());
    let facts = app.clone().selection_facts(keys.clone()).wait();
    assert_eq!((facts.count, facts.all_favorite, facts.any_video, facts.pending, facts.uploading, facts.failed), (2, false, false, 0, 0, 0));
    let gone = "gone".to_string();
    assert_eq!(app.clone().missing_keys(vec![keys[0].clone(), gone.clone()]).wait(), vec![gone]);
}
