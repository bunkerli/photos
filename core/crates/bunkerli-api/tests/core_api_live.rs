//! What both apps share (`VaultCore`) against a throwaway local `bunkerli-server` and an S3 store in
//! this process: status, settings, usage, the cache, jobs, activity and mirrors. Opt-in (it builds
//! the server): `cargo test -p bunkerli-api --test core_api_live -- --ignored`

mod common;

use bunkerli_api::Wait;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use common::*;
use bunkerli_api::*;

fn destination(store: &s3::FakeS3, prefix: &str) -> MirrorDestinationInfo {
    MirrorDestinationInfo { endpoint: format!(" {}/ ", store.url), region: "eu".into(), bucket: "vault".into(), prefix: prefix.into(), access_key: "key".into(), secret_key: "secret".into(), pack_kb: 64 }
}

#[test]
#[ignore]
fn status_settings_usage_and_the_cache() {
    let server = Server::start();
    let app = server.photos("core", "a");
    let core = app.core();
    assert_eq!(core.kind(), AppKind::Photos);
    assert_eq!(core.username(), "core");
    let credentials = core.credentials();
    assert_eq!(credentials.server_url, server.url());
    assert_eq!(credentials.vault_key_hex.len(), 64);
    assert!(!credentials.token.is_empty());
    assert!(core.local_data_dir().starts_with(&server.dir("a")));

    app.clone().add_sample_photos(2).wait().unwrap();
    wait("the photos reach the server", || core.sync_status().pending == 0);
    let status = core.sync_status();
    assert_eq!(status.failed, 0);
    assert!(status.online);
    core.set_connection(Some(false), Some(false));
    assert!(!core.sync_status().online && !core.sync_status().uploads_allowed);
    core.set_connection(Some(true), Some(true));
    assert!(core.sync_status().online);
    let sections = core.clone().store_diagnostics().wait().unwrap();
    assert!(!sections.is_empty());
    assert_eq!(core.clone().take_merge_notice().wait(), None);
    assert!(core.take_index_conflicts().is_empty());

    let mut settings = core.device_settings();
    settings.preview_cache_limit = 123;
    settings.conserve_on_battery = !settings.conserve_on_battery;
    settings.welcomed_photos = true;
    core.set_device_settings(settings.clone());
    assert_eq!(core.device_settings().preview_cache_limit, 123);
    assert!(!core.clone().reload_device_settings().wait(), "nothing changed on disk since");
    let other = server.photos("core-other", "a");
    let mut changed = other.core().device_settings();
    changed.preview_cache_limit = 456;
    other.core().set_device_settings(changed);
    assert!(core.clone().reload_device_settings().wait(), "the other account on this device changed the shared settings");
    assert_eq!(device_settings_at(server.dir("a")).wait().preview_cache_limit, 456);
    drop(other);

    let usage = core.clone().account_usage().wait().unwrap();
    assert!(usage.storage_used > 0 && usage.storage_limit > usage.storage_used);
    app.clone().reload().wait().unwrap();
    let (tile, rx) = Sink::new();
    app.request_thumbnail(0, true, tile);
    assert!(matches!(answer(&rx), Tile::Loaded(..)));
    assert!(core.clone().cache_usage().wait().files > 0);
    core.clone().clear_cache().wait().unwrap();
    assert_eq!(core.clone().cache_usage().wait().files, 0);

    core.set_power_state(true, true);
    core.set_power_state(false, false);
    core.set_network_state(false, false);
    core.network_woke();

    core.clone().change_password("a good password".into(), "a better password".into()).wait().unwrap();
    assert!(core.clone().change_password("wrong".into(), "x".into()).wait().is_err());
}

#[test]
#[ignore]
fn jobs_and_activity_are_followed() {
    let server = Server::start();
    let app = server.photos("jobs", "a");
    let core = app.core();
    app.clone().add_sample_photos(2).wait().unwrap();
    let heard = Arc::new(Heard::default());
    core.watch_activities(heard.clone());
    core.start_jobs();
    let passes = Arc::new(Passes::default());
    let watch = core.watch_job(BackgroundJob::History, passes.clone());
    core.clone().run_job_now(BackgroundJob::History, CancelTicket::new()).wait();
    wait("a history pass ends", || passes.ended.load(Ordering::SeqCst) > 0);
    watch.close();
    let ticket = CancelTicket::new();
    ticket.cancel();
    core.clone().run_job_now(BackgroundJob::Duplicates, ticket).wait();
    wait("activity is heard", || heard.count() > 0);
    let activities = core.clone().activities().wait();
    assert!(!activities.is_empty());
    let first = activities[0].clone();
    core.activity_run_now(first.id.clone());
    core.activity_stop(first.id);
    core.unwatch_activities();

    let second = PhotosApp::sign_in(server.url(), "jobs".into(), "a good password".into(), server.dir("b")).wait().unwrap();
    let caught = Arc::new(Passes::default());
    let catch_up = second.core().watch_catch_up(caught.clone());
    app.clone().add_sample_photos(3).wait().unwrap();
    wait("the second device takes the new commits in", || {
        second.clone().reload().wait().unwrap();
        second.count() >= 5
    });
    catch_up.close();
}

#[test]
#[ignore]
fn a_mirror_is_added_run_changed_and_removed() {
    let server = Server::start();
    let store = s3::FakeS3::start();
    let app = server.photos("mirrors", "a");
    let core = app.core();
    app.clone().add_sample_photos(2).wait().unwrap();
    wait("the photos reach the server", || core.sync_status().pending == 0);

    let empty = MirrorDestinationInfo { endpoint: "".into(), region: "".into(), bucket: "".into(), prefix: "".into(), access_key: "".into(), secret_key: "".into(), pack_kb: 64 };
    assert!(mirror_missing(empty).contains(&"endpoint".to_string()));
    assert_eq!(mirror_normalize_endpoint("s3.example.com/".into()), "https://s3.example.com");
    assert!(mirror_missing(destination(&store, "bunkerli")).is_empty());

    assert_eq!(core.clone().mirror_test(destination(&store, "bunkerli")).wait().unwrap(), 0);
    let heard = Arc::new(Heard::default());
    core.watch_mirrors(heard.clone());
    let slot = core.clone().mirror_add(destination(&store, "bunkerli")).wait().unwrap();
    core.start_jobs();
    core.mirror_now();
    assert!(core.mirror_exists(destination(&store, "bunkerli"), None));
    assert!(!core.mirror_exists(destination(&store, "bunkerli"), Some(slot.clone())));
    wait("the first run ends", || core.clone().mirrors().wait()[0].last.is_some());
    assert!(heard.count() > 0);
    let mirror = &core.clone().mirrors().wait()[0];
    assert_eq!(mirror.slot, slot);
    assert_eq!(mirror.label.as_deref(), Some("vault/bunkerli on 127.0.0.1"));
    assert!(mirror.last.as_ref().unwrap().blobs > 0);
    assert!(!store.keys().is_empty());
    core.clone().mirror_check_behind(slot.clone()).wait();
    assert!(core.clone().mirrors().wait()[0].behind.as_ref().is_some_and(|b| b.current));
    core.clone().mirrors_refresh().wait();

    core.clone().mirror_pause(slot.clone()).wait().unwrap();
    assert!(core.clone().mirrors().wait()[0].paused);
    core.clone().mirror_resume(slot.clone()).wait().unwrap();
    assert!(!core.clone().mirrors().wait()[0].paused);
    app.clone().add_sample_photos(1).wait().unwrap();
    wait("the new photo reaches the server", || core.sync_status().pending == 0);
    core.mirror_now();
    core.mirror_stop();

    core.clone().mirror_change(slot.clone(), destination(&store, "other")).wait().unwrap();
    assert_eq!(core.clone().mirrors().wait()[0].destination.as_ref().unwrap().prefix, "other");
    core.clone().mirror_remove(slot.clone()).wait().unwrap();
    assert!(core.clone().mirrors().wait().is_empty());
    core.unwatch_mirrors();
    for err in [core.clone().mirror_pause("gone".into()).wait(), core.clone().mirror_resume("gone".into()).wait(), core.clone().mirror_remove("gone".into()).wait(), core.clone().mirror_change("gone".into(), destination(&store, "x")).wait()] {
        assert!(err.is_err());
    }
    core.clone().mirror_check_behind("gone".into()).wait();

    store.with(|s| s.fail = Some((403, "<Error><Code>AccessDenied</Code></Error>".into())));
    assert!(core.clone().mirror_test(destination(&store, "bunkerli")).wait().is_err());
}

#[test]
#[ignore]
fn signing_out_deletes_the_vaults_data_here_and_signing_in_brings_it_back() {
    let server = Server::start();
    let app = server.photos("leaving", "a");
    app.clone().add_sample_photos(2).wait().unwrap();
    let core = app.core();
    wait("the photos reach the server", || core.sync_status().pending == 0);
    let (dir, root) = (core.local_data_dir(), server.dir("a"));
    assert!(std::path::Path::new(&dir).exists() && !core.clone().signed_out().wait());

    let credentials = core.credentials();
    core.clone().delete_signed_out().wait().unwrap();
    let left: Vec<_> = walk(&dir);
    assert!(left.is_empty(), "left behind: {left:?}");
    assert!(core.clone().signed_out().wait());
    drop((core, app));
    let stale = bunkerli_client::Client::new(&credentials.server_url, Arc::new(bunkerli_client::ReqwestHttp::new().unwrap()));
    stale.set_token(Some(credentials.token));
    let refused = tokio::runtime::Runtime::new().unwrap().block_on(stale.account()).err().unwrap().to_string();
    assert!(refused.contains("401"), "{refused}");
    std::fs::create_dir_all(format!("{dir}/previews")).unwrap();
    bunkerli_api::delete_signed_out_leftovers(root.clone()).wait();
    assert!(!std::path::Path::new(&dir).exists());

    let again = PhotosApp::sign_in(server.url(), "leaving".into(), "a good password".into(), root).wait().unwrap();
    again.clone().refresh().wait().unwrap();
    wait("the photos come back", || again.count() == 2);
    assert!(!again.core().signed_out().wait());
}

fn walk(dir: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut dirs = vec![std::path::PathBuf::from(dir)];
    while let Some(next) = dirs.pop() {
        for entry in std::fs::read_dir(next).into_iter().flatten().flatten() {
            if entry.path().is_dir() { dirs.push(entry.path()) } else { out.push(entry.path().to_string_lossy().into_owned()) }
        }
    }
    out
}
