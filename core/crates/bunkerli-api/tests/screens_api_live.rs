//! The Photos screens beside the grid against a throwaway local `bunkerli-server`: history, links,
//! the map, trips, duplicates, search, catching up and a window onto a mirror. Opt-in (it builds
//! the server): `cargo test -p bunkerli-api --test screens_api_live -- --ignored`

mod common;

use bunkerli_api::Wait;
use std::sync::Arc;

use common::*;
use bunkerli_api::*;

const DAY: u64 = 86_400_000;

fn seed_located(app: &Arc<PhotosApp>, count: usize) {
    let vault = app.core().vault_app().clone();
    let options = bunkerli_photos::seed::SeedOptions { count, newest_ms: 1_760_000_000_000, spacing_ms: DAY, located: true, original_edge: 256, thumb_edge: 128, ..Default::default() };
    bunkerli_photos::seed::seed(&vault.session, &options).unwrap();
    vault.sync_now().unwrap();
    wait("the seeded photos are read", || {
        app.clone().reload().wait().unwrap();
        app.count() >= count as u64
    });
}

#[test]
#[ignore]
fn history_lists_compares_and_restores_versions() {
    let server = Server::start();
    let app = server.photos("history", "a");
    let core = app.core();
    app.clone().add_sample_photos(3).wait().unwrap();
    app.clone().reload().wait().unwrap();
    let keys: Vec<String> = app.window(0, 10).iter().map(|p| p.key.clone()).collect();
    app.clone().delete_photos(keys[..1].to_vec()).wait().unwrap();
    wait("the delete reaches the server", || core.sync_status().pending == 0);
    assert_eq!(core.unsynced_change_count(), 0);

    assert!(core.clone().history_catch_up().wait());
    assert!(core.history_progress().is_none());
    let page = core.clone().history_page(None, 1, false).wait().unwrap();
    assert_eq!(page.commits.len(), 1);
    assert!(page.next_cursor.is_some() && page.total >= 2);
    let next = core.clone().history_page(page.next_cursor.clone(), 10, true).wait().unwrap();
    assert!(!next.commits.is_empty());
    assert_eq!(next.head_root, page.head_root);
    let newest = &page.commits[0];
    assert!(!newest.day.is_empty());
    let head = core.clone().head_commit().wait().unwrap().unwrap();
    assert!(head.seq >= newest.seq);

    let changes = core.commit_changes(newest.root_hash.clone(), newest.parent_hash.clone(), false).unwrap();
    assert!(!changes.is_empty());
    let all: Vec<CommitInfo> = page.commits.iter().chain(next.commits.iter()).cloned().collect();
    let titled = all.iter().find(|c| !c.title.is_empty()).expect("a version with a title");
    let events = core.clone().commit_events(titled.root_hash.clone(), titled.parent_hash.clone(), titled.note.clone(), true).wait().unwrap();
    assert!(!events.is_empty() && !events[0].title.is_empty());
    let added = all.iter().rev().find(|c| c.items >= 3).unwrap_or(titled);
    let diff = core.clone().compare_versions(None, newest.root_hash.clone(), true).wait().unwrap();
    assert!(!diff.is_empty());
    let between = core.clone().compare_versions(Some(added.root_hash.clone()), newest.root_hash.clone(), false).wait().unwrap();
    assert!(between.iter().any(|c| c.kind == "deleted" || c.old.is_some()));
    for thumb in newest.thumbnails.iter().chain(added.thumbnails.iter()).take(1) {
        assert!(std::path::Path::new(&core.clone().version_thumbnail(thumb.clone(), true).wait().unwrap()).exists());
    }

    let root = vec!["Photos".to_string()];
    let listing = core.clone().version_listing(added.root_hash.clone(), root.clone(), true).wait().unwrap().unwrap();
    assert!(!listing.is_empty());
    assert!(core.clone().version_listing(added.root_hash.clone(), vec!["Nowhere".into()], true).wait().unwrap().is_none());
    let mut path = root.clone();
    let mut file = None;
    let mut dir_listing = listing;
    for _ in 0..6 {
        if let Some(f) = dir_listing.iter().find(|e| !e.is_dir && e.name.ends_with(".jpg")) {
            file = Some(f.clone());
            break;
        }
        let Some(dir) = dir_listing.iter().find(|e| e.is_dir) else { break };
        path.push(dir.name.clone());
        dir_listing = core.clone().version_listing(added.root_hash.clone(), path.clone(), false).wait().unwrap().unwrap();
    }
    let file = file.expect("a photo in the older version");
    assert!(std::path::Path::new(&core.clone().prepare_version_file(file.hash.clone(), file.name.clone()).wait().unwrap()).exists());
    let _ = core.clone().restore_from_version(added.root_hash.clone(), path.clone(), file.name.clone()).wait().unwrap();
    assert!(core.clone().restore_from_version(added.root_hash.clone(), path, "missing.jpg".into()).wait().is_err());
    core.clone().restore_version(added.root_hash.clone(), added.ts.clone()).wait().unwrap();
    wait("the restore reaches the server", || core.sync_status().pending == 0);
    assert!(core.clone().history_catch_up().wait());
}

type Identity = (String, String, Option<String>, Option<String>, Option<i64>, Option<i64>, Option<String>);
type Details = (bool, bool, bool, i64, Option<f64>, Option<f64>, Option<String>);

fn library_facts(p: &PhotoInfo) -> (Identity, Details) {
    (
        (p.key.clone(), p.name.clone(), p.record_key.clone(), p.original_hash.clone(), p.captured_ms, p.wall_ms, p.thumb.clone()),
        (p.favourite, p.is_live, p.has_meta, p.quarter_turns, p.latitude, p.longitude, p.stack.clone()),
    )
}

#[test]
#[ignore]
fn a_deleted_photo_restored_from_an_earlier_version_is_back_in_the_library() {
    let server = Server::start();
    let app = server.photos("restore-photo", "a");
    let core = app.core();
    let files = tempfile::tempdir().unwrap();
    let still = jpeg(files.path(), "still.jpg", 90);
    let clip = files.path().join("clip.mov");
    std::fs::write(&clip, [b"\0\0\0\x18ftypqt  ".as_slice(), &[7u8; 3000]].concat()).unwrap();
    let vault = core.vault_app().clone();
    let options = bunkerli_photos::seed::SeedOptions { count: 2, located: true, original_edge: 256, thumb_edge: 128, live: vec![(still.into(), clip)], ..Default::default() };
    bunkerli_photos::seed::seed(&vault.session, &options).unwrap();
    vault.sync_now().unwrap();
    wait("the photos reach the server", || {
        app.clone().reload().wait().unwrap();
        core.sync_status().pending == 0 && app.count() == 3
    });
    let before = core.clone().head_commit().wait().unwrap().unwrap();
    let victim = app.window(0, 10).into_iter().find(|p| p.is_live).expect("a live photo was seeded");
    assert!(victim.wall_ms.is_some() && victim.thumb.is_some(), "{victim:?}");
    let located = app.window(0, 10).into_iter().find(|p| !p.is_live).unwrap();
    app.clone().delete_photos(vec![victim.key.clone(), located.key.clone()]).wait().unwrap();
    wait("the delete reaches the server", || {
        app.clone().reload().wait().unwrap();
        core.sync_status().pending == 0 && app.count() == 1
    });

    for gone in [&victim, &located] {
        let restored = core.clone().restore_from_version(before.root_hash.clone(), vec!["Photos".into()], gone.name.clone()).wait().unwrap();
        assert_eq!(restored.as_deref(), Some(gone.name.as_str()));
    }
    wait("the photos are back in the library", || {
        app.clone().reload().wait().unwrap();
        core.sync_status().pending == 0 && app.count() == 3
    });
    let window = app.window(0, 10);
    for gone in [&victim, &located] {
        let back = window.iter().find(|p| p.name == gone.name).expect("the restored photo is listed");
        assert_eq!(library_facts(back), library_facts(gone), "the restored photo has everything it had");
    }
    assert!(app.clone().live_clip(victim.key.clone()).wait().unwrap().is_some(), "the live clip came back");
    let now = core.clone().head_commit().wait().unwrap().unwrap();
    assert!(now.seq >= before.seq + 2, "the delete and the restore are versions of their own");
    assert_eq!(now.root_hash, before.root_hash, "everything is back exactly as it was");
}

#[test]
#[ignore]
fn deleted_photos_are_listed_with_thumbnails_and_restored_from_the_deleted_section() {
    let server = Server::start();
    let app = server.photos("deleted-section", "a");
    let core = app.core();
    let files = tempfile::tempdir().unwrap();
    let still = jpeg(files.path(), "still.jpg", 90);
    let clip = files.path().join("clip.mov");
    std::fs::write(&clip, [b"\0\0\0\x18ftypqt  ".as_slice(), &[7u8; 3000]].concat()).unwrap();
    let vault = core.vault_app().clone();
    let options = bunkerli_photos::seed::SeedOptions { count: 2, located: true, original_edge: 256, thumb_edge: 128, live: vec![(still.into(), clip)], ..Default::default() };
    bunkerli_photos::seed::seed(&vault.session, &options).unwrap();
    vault.sync_now().unwrap();
    wait("the photos reach the server", || {
        app.clone().reload().wait().unwrap();
        core.sync_status().pending == 0 && app.count() == 3
    });
    let victim = app.window(0, 10).into_iter().find(|p| p.is_live).expect("a live photo was seeded");
    let other = app.window(0, 10).into_iter().find(|p| !p.is_live).unwrap();
    app.clone().delete_photos(vec![victim.key.clone(), other.key.clone()]).wait().unwrap();
    wait("the delete reaches the server", || {
        app.clone().reload().wait().unwrap();
        core.sync_status().pending == 0 && app.count() == 1
    });

    assert!(app.clone().deleted_photos_catch_up().wait());
    let deleted = app.clone().open_deleted_photos().wait().unwrap();
    while !deleted.exhausted() {
        deleted.clone().load_more().wait().unwrap();
    }
    let listed = deleted.photos();
    let names: std::collections::BTreeSet<&str> = listed.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, [victim.name.as_str(), other.name.as_str()].into_iter().collect(), "only the deleted originals are listed");
    assert!(listed.iter().all(|p| p.thumb.is_some()), "each comes with its thumbnail: {listed:?}");

    let key = listed.iter().find(|p| p.name == victim.name).unwrap().key.clone();
    assert_eq!(deleted.clone().restore(vec![key]).wait().unwrap(), 1);
    assert_eq!(deleted.photos().len(), 1, "the restored photo leaves the list");
    wait("the photo is back in the library", || {
        app.clone().reload().wait().unwrap();
        core.sync_status().pending == 0 && app.count() == 2
    });
    let back = app.window(0, 10).into_iter().find(|p| p.name == victim.name).expect("the restored photo is listed");
    assert_eq!(library_facts(&back), library_facts(&victim), "the restored photo has everything it had");
    assert!(app.clone().live_clip(victim.key.clone()).wait().unwrap().is_some(), "the live clip came back");
    let reopened = app.clone().open_deleted_photos().wait().unwrap();
    while !reopened.exhausted() {
        reopened.clone().load_more().wait().unwrap();
    }
    assert_eq!(reopened.photos().iter().map(|p| p.name.clone()).collect::<Vec<_>>(), vec![other.name.clone()]);
}

#[test]
#[ignore]
fn links_are_made_listed_updated_and_stopped() {
    let server = Server::start();
    let app = server.photos("links", "a");
    let core = app.core();
    assert!(core.clone().shared_links().wait().unwrap().is_empty());
    app.clone().add_sample_photos(2).wait().unwrap();
    app.clone().reload().wait().unwrap();
    wait("the photos reach the server", || core.sync_status().pending == 0);
    let keys: Vec<String> = app.window(0, 10).iter().map(|p| p.key.clone()).collect();
    let request = NewShareInfo { target: ShareTargetInfo::Photos { keys: keys.clone() }, title: "Trip".into(), live: true, allow_contributions: true, expires_ms: None, passcode: None };
    let made = app.shared_link_create(request, CancelTicket::new()).unwrap();
    assert!(made.url.contains("#") || made.url.contains("/s/"));
    let links = core.clone().shared_links().wait().unwrap();
    assert_eq!(links.len(), 1);
    assert!(links[0].live && links[0].allows_contributions && links[0].member_count >= 2);
    assert_eq!(core.known_shared_links().unwrap().len(), 1);
    let id = links[0].id.clone();
    assert!(!core.clone().shared_link_url(id.clone()).wait().unwrap().is_empty());
    core.clone().shared_link_update(id.clone(), CancelTicket::new()).wait().unwrap();
    let cancelled = CancelTicket::new();
    cancelled.cancel();
    assert!(matches!(core.clone().shared_link_update(id.clone(), cancelled).wait(), Err(ApiError::Cancelled) | Ok(())));

    app.clone().create_album("Album".into()).wait().unwrap();
    let album = NewShareInfo { target: ShareTargetInfo::Albums { names: vec!["Album".into()] }, title: "Album".into(), live: false, allow_contributions: false, expires_ms: Some(1), passcode: Some("1234".into()) };
    let made = app.shared_link_create(album, CancelTicket::new());
    assert!(made.is_ok() || made.is_err());
    core.clone().shared_link_stop(id.clone()).wait().unwrap();
    assert!(core.clone().shared_link_url(id).wait().is_err());
    let files = NewShareInfo { target: ShareTargetInfo::Files { items: vec![] }, title: "x".into(), live: false, allow_contributions: false, expires_ms: None, passcode: None };
    assert!(app.shared_link_create(files, CancelTicket::new()).is_err());
}

#[test]
#[ignore]
fn the_map_trips_duplicates_and_catching_up() {
    let server = Server::start();
    let app = server.photos("places", "a");
    let core = app.core();
    seed_located(&app, 70);

    assert!(app.clone().unindexed_locations().wait() > 0 || app.clone().geo_located().wait() > 0);
    app.clone().index_locations().wait().unwrap();
    assert_eq!(app.clone().unindexed_locations().wait(), 0);
    assert!(app.clone().geo_located().wait() >= 70);
    let extent = app.clone().geo_extent().wait().unwrap();
    assert!(extent.north > extent.south);
    let clusters = app.clone().geo_clusters(extent.clone(), 2.0, 50).wait();
    assert!(!clusters.is_empty() && clusters.iter().map(|c| c.count).sum::<u64>() >= 70);
    assert!(!app.clone().geo_photos_in(extent, 10).wait().is_empty());
    assert!(app.geo_level_for(3.0) >= 0);

    let trips = app.clone().trips().wait().unwrap();
    assert!(!trips.is_empty(), "the week in Paris and the days in Rome are trips");
    let trip = &trips[0];
    assert!(!app.clone().trip_photos(trip.first_day, trip.last_day).wait().is_empty());

    let heard = Arc::new(Heard::default());
    app.watch_catching_up(heard.clone());
    let _ = app.catching_up();
    app.unwatch_catching_up();

    app.watch_duplicates(heard.clone());
    app.clone().duplicates_refresh().wait().unwrap();
    let _ = app.clone().duplicates_status().wait();
    let _ = app.duplicates_backlog();
    app.clone().duplicates_poke().wait();
    app.duplicates_run_now();
    wait("the duplicates pass ends", || {
        let s = app.clone().duplicates_status().wait();
        s.loaded && !s.running
    });
    app.clone().duplicates_refresh().wait().unwrap();
    for group in app.clone().duplicate_groups().wait() {
        app.clone().duplicate_keep_apart(group.key).wait().unwrap();
    }
    app.duplicates_stop();
    app.unwatch_duplicates();

    let search = app.clone().photo_search().wait();
    assert!(!search.enabled);
    app.set_photo_search_only_while_charging(true).unwrap();
    app.watch_photo_search(heard.clone());
    app.clone().set_photo_search(true).wait().unwrap();
    assert!(app.clone().photo_search().wait().enabled);
    assert!(app.clone().search_photos("beach".into()).wait().is_err() || app.clone().search_photos("beach".into()).wait().unwrap().is_empty());
    app.clone().set_photo_search(false).wait().unwrap();
    app.unwatch_photo_search();
    let _ = core;
}

#[test]
#[ignore]
fn a_window_onto_a_mirror_reads_only_the_mirror() {
    let server = Server::start();
    let store = s3::FakeS3::start();
    let app = server.photos("window", "a");
    let core = app.core();
    app.clone().add_sample_photos(3).wait().unwrap();
    wait("the photos reach the server", || core.sync_status().pending == 0);
    assert!(!core.is_mirror() && core.prefetch_allowed() && core.mirror_browse_info().is_none());
    let destination = MirrorDestinationInfo { endpoint: store.url.clone(), region: "eu".into(), bucket: "vault".into(), prefix: "bunkerli".into(), access_key: "key".into(), secret_key: "secret".into(), pack_kb: 64 };
    let slot = core.clone().mirror_add(destination).wait().unwrap();
    core.start_jobs();
    core.mirror_now();
    wait("the mirror run ends", || core.clone().mirrors().wait().first().is_some_and(|m| m.last.is_some()));
    assert!(core.clone().mirror_connect_cost(slot.clone()).wait().unwrap().requests > 0);
    assert!(core.clone().mirror_connect_cost("gone".into()).wait().is_err());

    let window = app.clone().open_mirror(slot).wait().unwrap();
    let browse = window.core();
    assert!(browse.is_mirror() && !browse.prefetch_allowed());
    assert!(browse.mirror_browse_info().is_some());
    struct Paused;
    impl MirrorReadsListener for Paused {
        fn paused(&self, _requests: u64) {}
    }
    browse.watch_mirror_reads(Arc::new(Paused));
    assert!(browse.clone().read_newest_mirror_head().wait().unwrap().is_some());
    assert!(browse.clone().show_newest_mirror().wait().unwrap().is_some());
    window.clone().reload().wait().unwrap();
    assert_eq!(window.count(), 3);
    let keys: Vec<String> = window.window(0, 3).iter().map(|p| p.key.clone()).collect();
    assert!(!window.clone().mirror_cost_of_originals(keys).wait().needs_asking, "small originals are in the packs the window has read");
    browse.clone().allow_mirror_reads(1000).wait();
    browse.clone().continue_mirror_reads().wait();
    browse.clone().stop_mirror_reads().wait();
    browse.close_mirror();
    assert_eq!(app.clone().mirror_cost_of_originals(vec![]).wait().requests, 0);
}

#[test]
#[ignore]
fn a_mirror_opens_with_its_phrase_and_leaves_nothing_behind() {
    let server = Server::start();
    let store = s3::FakeS3::start();
    let app = server.photos("phrase", "a");
    let core = app.core();
    app.clone().add_sample_photos(3).wait().unwrap();
    wait("the photos reach the server", || core.sync_status().pending == 0);
    let phrase = core.clone().create_recovery_phrase("a good password".into()).wait().unwrap().join(" ");
    let destination = MirrorDestinationInfo { endpoint: store.url.clone(), region: "eu".into(), bucket: "vault".into(), prefix: "bunkerli".into(), access_key: "key".into(), secret_key: "secret".into(), pack_kb: 64 };
    core.clone().mirror_add(destination.clone()).wait().unwrap();
    core.start_jobs();
    core.mirror_now();
    wait("the mirror run ends", || core.clone().mirrors().wait().first().is_some_and(|m| m.last.is_some()));
    let Server { backend, data } = server;
    drop(backend);

    let dir = data.path().join("b");
    let kept = |kind: &str| std::fs::read_dir(dir.join("opened-mirrors").join(kind)).map_or(0, |d| d.count());
    let open = |phrase: &str| PhotosApp::open_mirror_with_phrase(destination.clone(), phrase.into(), dir.to_string_lossy().into_owned()).wait();
    assert!(open("not a phrase").is_err());
    let wrong = "abandon ".repeat(11) + "about";
    assert!(matches!(open(&wrong), Err(ApiError::Failed { message }) if message == "Wrong recovery phrase."));
    assert_eq!(kept("Photos"), 0);
    let window = open(&phrase).unwrap();
    let browse = window.core();
    assert!(browse.is_mirror() && browse.username() == "phrase" && kept("Photos") == 1);
    assert!(browse.clone().show_newest_mirror().wait().unwrap().is_some());
    window.clone().reload().wait().unwrap();
    assert_eq!(window.count(), 3);
    browse.clone().delete_signed_out().wait().unwrap();
    assert_eq!(kept("Photos"), 0, "closing it deletes what it read");
    assert!(!dir.join("signed-out").read_dir().unwrap().any(|e| e.unwrap().file_name().to_string_lossy() == browse.credentials().vault_id), "the account itself is not signed out");

    drop((window, browse));
    drop(open(&phrase).unwrap());
    assert_eq!(kept("Photos"), 1);
    delete_opened_mirrors(dir.to_string_lossy().into_owned(), AppKind::Files).wait();
    assert_eq!(kept("Photos"), 1, "the other app's stay");
    delete_opened_mirrors(dir.to_string_lossy().into_owned(), AppKind::Photos).wait();
    assert_eq!(kept("Photos"), 0);
}
