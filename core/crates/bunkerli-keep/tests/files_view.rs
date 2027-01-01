//! Keep's files domain: ported from the Dart app's `file_view_options_test.dart`,
//! `archive_warning_test.dart` and `import_conflicts_test.dart`, plus the folder view, the dwell,
//! and the file projections over the real engine.

#[path = "../../bunkerli-app/tests/common/mod.rs"]
mod common;

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::*;
use bunkerli_keep::files_view::archives::*;
use bunkerli_keep::files_view::conflicts::*;
use bunkerli_keep::files_view::contents::*;
use bunkerli_keep::files_view::drop::*;
use bunkerli_keep::files_view::dwell::Dwell;
use bunkerli_keep::files_view::folder::*;
use bunkerli_keep::files_view::options::*;
use bunkerli_app::listing::BrowserItem;
use bunkerli_app::settings::{LocalDeviceSettings, SettingsFile};
use bunkerli_app::thumbnailer::{NativeThumbnail, ThumbnailKind, Thumbnailer};
use bunkerli_core::vault::Op;
use bunkerli_store::live::{FileDuplicates, LiveQuery};
use bunkerli_store::ops::BoxFuture;
use bunkerli_store::Result;
use serde_json::{Value, json};

fn item(name: &str, is_dir: bool, size: Option<i64>, modified: Option<i64>) -> BrowserItem {
    BrowserItem {
        name: name.into(),
        is_dir,
        is_index: false,
        hash: None,
        id: None,
        size_bytes: size,
        child_count: None,
        pending_status: None,
        pending_error: None,
        op_id: None,
        pending_inside: 0,
        modified,
        created: None,
    }
}

fn file(name: &str, modified: Option<i64>) -> BrowserItem {
    item(name, false, None, modified)
}

fn names(items: &[BrowserItem]) -> Vec<&str> {
    items.iter().map(|i| i.name.as_str()).collect()
}

fn view(sort: FileSort, ascending: bool) -> FileViewOptions {
    FileViewOptions { sort, ascending, ..Default::default() }
}

#[test]
fn sorting_by_date_modified_puts_the_newest_first_by_default_undated_last() {
    let items = vec![file("old", Some(1000)), file("undated", None), file("new", Some(3000)), item("folder", true, None, None), file("mid", Some(2000))];
    assert!(!FileSort::Modified.ascending_by_default());
    assert_eq!(names(&sort_items(&items, &view(FileSort::Modified, false))), ["folder", "new", "mid", "old", "undated"]);
    assert_eq!(names(&sort_items(&items, &view(FileSort::Modified, true))), ["folder", "old", "mid", "new", "undated"]);
}

#[test]
fn folders_come_first_and_unknown_sizes_sort_after_known_by_name_either_way() {
    let items = vec![
        item("b.txt", false, Some(30), None),
        item("Zed", true, None, None),
        item("unknown-b", false, None, None),
        item("a.txt", false, Some(10), None),
        item("unknown-a", false, None, None),
        item("alpha", true, None, None),
        item("c.txt", false, Some(10), None),
    ];
    assert_eq!(names(&sort_items(&items, &view(FileSort::Size, true))), ["alpha", "Zed", "a.txt", "c.txt", "b.txt", "unknown-a", "unknown-b"]);
    assert_eq!(names(&sort_items(&items, &view(FileSort::Size, false))), ["alpha", "Zed", "b.txt", "a.txt", "c.txt", "unknown-a", "unknown-b"]);
    assert_eq!(names(&sort_items(&items, &view(FileSort::Name, false)))[..2], ["Zed", "alpha"]);
}

#[test]
fn kind_sorts_by_extension_then_name_and_name_ignores_case() {
    let items = vec![file("b.png", None), file("a.txt", None), file("C.png", None), file("noext", None), file("a.PNG", None)];
    assert_eq!(names(&sort_items(&items, &view(FileSort::Kind, true))), ["noext", "a.PNG", "b.png", "C.png", "a.txt"]);
    assert_eq!(names(&sort_items(&items, &view(FileSort::Kind, false))), ["a.txt", "a.PNG", "b.png", "C.png", "noext"]);
    assert_eq!(names(&sort_items(&items, &view(FileSort::Name, true))), ["a.PNG", "a.txt", "b.png", "C.png", "noext"]);
}

#[test]
fn the_file_view_setting_reads_back_what_it_stores_and_defaults_what_is_missing() {
    let options = FileViewOptions { sort: FileSort::Size, ascending: false, layout: FileLayout::Icons, density: FileDensity::Compact, show_thumbnails: false };
    let json = options.to_json();
    assert_eq!(json, json!({"sort": "size", "ascending": false, "layout": "icons", "density": "compact", "showThumbnails": false}));
    assert_eq!(FileViewOptions::from_json(json.as_object()), options);
    let partial = json!({"sort": "nonsense", "ascending": "yes", "density": "compact"});
    assert_eq!(FileViewOptions::from_json(partial.as_object()), FileViewOptions { density: FileDensity::Compact, ..Default::default() });
    let stored = options.store_in(&LocalDeviceSettings::default());
    assert_eq!(FileViewOptions::of_settings(&stored), options);
    assert_eq!(FileSort::Size.direction_label(false), "Size, largest first");
}

#[test]
fn file_lists_hide_indexes_app_folders_and_system_clutter() {
    let mut index = file("photos.v1", None);
    index.is_index = true;
    let all = [item(".thumbs", true, None, None), item(".settings", true, None, None), item(".Trashes", true, None, None), file(".DS_Store", None), file("._a.jpg", None), index, file("a.jpg", None), item(".hidden-but-mine", true, None, None)];
    let shown: Vec<BrowserItem> = all.into_iter().filter(is_shown).collect();
    assert_eq!(names(&shown), ["a.jpg", ".hidden-but-mine"]);
}

#[test]
fn archives_are_told_by_their_last_extension_in_any_case() {
    for name in ["a.zip", "a.ZIP", "b.7z", "c.tar.gz", "d.tgz", "e.zst", "f.tar.zst", "g.rar", "h.bz2"] {
        assert!(is_archive_name(name), "{name}");
    }
    for name in ["a.docx", "b.xlsx", "c.jar", "d.epub", "zip", ".gz", "notes.txt", "photo.heic", "archive"] {
        assert!(!is_archive_name(name), "{name}");
    }
}

#[test]
fn only_archives_big_enough_to_matter_are_asked_about_and_one_whose_size_is_unknown_is() {
    let sizes: HashMap<&str, i64> = [("/a/small.zip", 1024), ("/a/big.7z", ARCHIVE_WARN_BYTES), ("/a/huge.tar.gz", 5 * ARCHIVE_WARN_BYTES)].into();
    let files: Vec<(String, String)> = ["small.zip", "big.7z", "huge.tar.gz", "unknown.zst", "notes.txt"].iter().map(|n| (n.to_string(), format!("/a/{n}"))).collect();
    let found = archives_among_with(&files, |p| sizes.get(p).copied());
    assert_eq!(found.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["big.7z", "huge.tar.gz", "unknown.zst"]);
    assert_eq!(found.last().unwrap().bytes, None);

    let prompt = archive_prompt(&found, true).unwrap();
    assert_eq!(prompt.title, "Upload these archives?");
    assert_eq!((prompt.named.len(), prompt.more), (3, 0));
    assert!(archive_prompt(&found, false).is_none(), "not asked once turned off");
    assert_eq!(archives_left_out(&found, false).len(), 3);
    assert!(archives_left_out(&found, true).is_empty());
    let many: Vec<ArchiveFile> = (0..6).map(|i| ArchiveFile { name: format!("{i}.zip"), path: format!("/{i}"), bytes: None }).collect();
    assert_eq!(archive_prompt(&many, true).unwrap().more, 2);
    assert_eq!(archive_prompt(&many[..1], true).unwrap().title, "Upload this archive?");
}

#[test]
fn a_row_asks_only_after_staying_in_view_and_leaving_cancels() {
    let t0 = Instant::now();
    let ms = |n: u64| t0 + Duration::from_millis(n);
    let mut d: Dwell<&str> = Dwell::new(Duration::from_millis(150));
    assert!(d.show(["a", "b"], t0).is_empty());
    assert_eq!(d.next_due(), Some(ms(150)));
    assert!(d.due(ms(100)).is_empty(), "too soon");
    assert!(d.show(["b", "c"], ms(100)).is_empty(), "a left before it asked: nothing to cancel");
    let mut due = d.due(ms(150));
    due.sort();
    assert_eq!(due, ["b"], "c came later; a left");
    assert_eq!(d.next_due(), Some(ms(250)));
    assert_eq!(d.show(["c"], ms(200)), ["b"], "b started and left: cancel it");
    assert_eq!(d.due(ms(250)), ["c"]);
    assert!(d.due(ms(900)).is_empty(), "asked once");
}

#[test]
fn a_pdf_gets_a_thumbnail_kind_and_a_host_without_pdf_support_draws_none() {
    struct Images;
    impl Thumbnailer for Images {
        fn render(&self, _: &str, _: &str, video: bool, _: u32) -> Option<NativeThumbnail> {
            Some(NativeThumbnail { duration: video.then_some(1.0), ..Default::default() })
        }
    }
    assert_eq!(ThumbnailKind::for_name("Report.PDF"), Some(ThumbnailKind::Pdf));
    assert_eq!(ThumbnailKind::for_name("clip.mov"), Some(ThumbnailKind::Video));
    assert_eq!(ThumbnailKind::for_name("notes.txt"), None);
    assert!(Images.render_kind("a", "b", ThumbnailKind::Pdf, 128).is_none());
    assert_eq!(Images.render_kind("a", "b", ThumbnailKind::Video, 128).unwrap().duration, Some(1.0));
}

fn entry(name: &str, hash: &str, id: &str, size: Option<i64>, modified: Option<i64>) -> Value {
    let mut e = json!({"name": name, "hash": hash, "type": "file", "id": id});
    if let Some(s) = size {
        e["size"] = json!(s);
    }
    if let Some(m) = modified {
        e["modified"] = json!(m);
    }
    e
}

fn at(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| p.to_string()).collect()
}

async fn set(rig: &Rig, files: Vec<(Vec<String>, Value)>, step: i64) {
    let files: Vec<Value> = files.into_iter().map(|(path, entry)| json!({"path": path, "entry": entry})).collect();
    rig.change(vec![json!({"kind": "set_files", "files": files})], step).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_file_projections_count_the_users_files_and_group_identical_ones() {
    let rig = Rig::new();
    for p in file_projections() {
        rig.runner.register(p).await.unwrap();
    }
    let (a, b) = (fake_hash(1), fake_hash(2));
    set(
        &rig,
        vec![
            (at(&["Files", "x.txt"]), entry("x.txt", &a, "1", Some(5), None)),
            (at(&["Files", "Trip", "x copy.txt"]), entry("x copy.txt", &a, "2", Some(5), None)),
            (at(&["Files", "Trip", "y.txt"]), entry("y.txt", &b, "3", Some(9), None)),
            (at(&["Files", "Trip", "empty.txt"]), entry("empty.txt", &b, "4", Some(0), None)),
            (at(&["Files", ".thumbs", "1.jpg"]), entry("1.jpg", &a, "5", Some(5), None)),
            (at(&["Files", ".DS_Store"]), entry(".DS_Store", &a, "6", Some(5), None)),
            (at(&["Files", ".Trashes", "z.txt"]), entry("z.txt", &a, "7", Some(5), None)),
            (at(&["Photos", "p.jpg"]), entry("p.jpg", &a, "8", Some(5), None)),
        ],
        1,
    )
    .await;
    assert_eq!(file_count(&rig.store).unwrap(), 4, "x, x copy, y and the empty one");
    let dupes = FileDuplicates { limit: DUPLICATE_PAGE }.run(&rig.cx()).await.unwrap();
    assert_eq!(dupes["total"], 1);
    assert_eq!(dupes["groups"][0]["paths"], json!([["Trip", "x copy.txt"], ["x.txt"]]));

    let told = Arc::new(AtomicUsize::new(0));
    let t = told.clone();
    let _watch = watch_file_count(&rig.store, move || {
        t.fetch_add(1, Ordering::SeqCst);
    });
    rig.change(vec![json!({"kind": "remove", "paths": [["Files", "x.txt"]]})], 2).await;
    assert_eq!(file_count(&rig.store).unwrap(), 3);
    assert!(told.load(Ordering::SeqCst) >= 1);
    assert_eq!(FileDuplicates { limit: 50 }.run(&rig.cx()).await.unwrap()["total"], 0);
    assert_eq!(file_count_label(1), "1 file");
    assert_eq!(file_count_label(12345), "12,345 files");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_with_unresolved_versions_is_listed_until_it_is_resolved() {
    let rig = Rig::new();
    for p in file_projections() {
        rig.runner.register(p).await.unwrap();
    }
    let mut notes = entry("notes.txt", &fake_hash(1), "1", Some(5), Some(20));
    notes["conflicts"] = json!([{"hash": fake_hash(2), "size": 4, "modified": 10}]);
    set(&rig, vec![(at(&["Files", "Docs", "notes.txt"]), notes), (at(&["Files", "plain.txt"]), entry("plain.txt", &fake_hash(3), "2", Some(1), None))], 1).await;
    let listed = file_conflicts(&rig.store).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].path, at(&["Files", "Docs", "notes.txt"]));
    assert_eq!(listed[0].entry.conflicts[0].hash, fake_hash(2));

    let expected = serde_json::to_value(&listed[0].entry).unwrap();
    rig.change(vec![json!({"kind": "resolve_conflict", "path": ["Files", "Docs", "notes.txt"], "keep": fake_hash(2), "expected": expected})], 2).await;
    assert!(file_conflicts(&rig.store).unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn duplicates_are_read_fifty_at_a_time_with_load_more() {
    let rig = Rig::new();
    for p in file_projections() {
        rig.runner.register(p).await.unwrap();
    }
    let mut files = Vec::new();
    for g in 0..60u64 {
        for c in 0..2 {
            let name = format!("{g}-{c}.bin");
            files.push(json!({"path": ["Files", name.clone()], "entry": entry(&name, &fake_hash(100 + g), &format!("{g}-{c}"), Some(3), None)}));
        }
    }
    rig.change(vec![json!({"kind": "set_files", "files": files})], 1).await;
    let view = DuplicatesView::open(rig.cx(), || {}).await.unwrap();
    let page = view.page();
    assert_eq!((page.groups.len(), page.total, page.has_more()), (50, 60, true));
    assert_eq!(page.summary(), "50 identical copies");
    view.load_more().await.unwrap();
    assert_eq!((view.page().groups.len(), view.page().has_more()), (60, false));
}

fn settings() -> Arc<FileViewSettings> {
    FileViewSettings::new(SettingsFile::in_memory(LocalDeviceSettings::default()))
}

struct Fetches {
    sizes: Arc<Mutex<Vec<String>>>,
    thumbs: Arc<Mutex<Vec<String>>>,
}

fn views(rig: &Rig, settings: Arc<FileViewSettings>, dwell: Duration) -> (Arc<FolderViews>, Fetches) {
    let sizes = Arc::new(Mutex::new(Vec::new()));
    let thumbs = Arc::new(Mutex::new(Vec::new()));
    let (s, t) = (sizes.clone(), thumbs.clone());
    let views = FolderViews::with_fetchers(
        rig.cx(),
        settings,
        Arc::new(move |hash: &str, _op: &Arc<Op>| {
            s.lock().unwrap().push(hash.into());
            Ok("777".into())
        }),
        Arc::new(move |key: &str, _op: &Arc<Op>| {
            t.lock().unwrap().push(key.into());
            Ok(format!("/cache/{key}"))
        }),
        Arc::new(|hash: &str, _name: &str| (hash == fake_hash(50)).then(|| "/local/thumb.jpg".to_string())),
        dwell,
    );
    (views, Fetches { sizes, thumbs })
}

async fn wait_for(what: &str, check: impl Fn() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(start.elapsed() < Duration::from_secs(5), "{what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_view_sorts_filters_hides_and_answers_windows() {
    let rig = Rig::new();
    set(
        &rig,
        vec![
            (at(&["Files", "b.txt"]), entry("b.txt", &fake_hash(1), "b", Some(20), Some(2000))),
            (at(&["Files", "a.jpg"]), entry("a.jpg", &fake_hash(2), "a", Some(10), Some(1000))),
            (at(&["Files", "Docs", "inner.txt"]), entry("inner.txt", &fake_hash(3), "i", Some(1), None)),
            (at(&["Files", ".DS_Store"]), entry(".DS_Store", &fake_hash(4), "d", Some(1), None)),
            (at(&["Files", ".thumbs", "a.jpg"]), entry("a.jpg", &fake_hash(5), "t", Some(1), None)),
        ],
        1,
    )
    .await;
    let settings = settings();
    let (views, _) = views(&rig, settings.clone(), Duration::from_millis(20));
    let changes = Arc::new(AtomicUsize::new(0));
    let c = changes.clone();
    let folder = views.open(vec!["Files".into()], move || {
        c.fetch_add(1, Ordering::SeqCst);
    })
    .await
    .unwrap();
    let shown = |f: &FolderView| f.window(0, 100).into_iter().map(|r| r.item.name).collect::<Vec<_>>();
    assert_eq!(shown(&folder), ["Docs", "a.jpg", "b.txt"]);
    assert_eq!(folder.count(), 3);
    assert_eq!(folder.window(1, 1)[0].item.name, "a.jpg");
    assert!(folder.window(5, 10).is_empty());
    assert_eq!(folder.position_of("b.txt"), Some(2));
    assert_eq!(folder.position_of(".DS_Store"), None);

    folder.set_filter("TXT");
    assert_eq!(shown(&folder), ["b.txt"]);
    assert_eq!(folder.position_of("a.jpg"), None);
    folder.set_filter("");

    settings.set(FileViewOptions { sort: FileSort::Modified, ascending: false, ..Default::default() }).unwrap();
    assert_eq!(shown(&folder), ["Docs", "b.txt", "a.jpg"], "the setting re-sorts every open folder");

    let before = changes.load(Ordering::SeqCst);
    set(&rig, vec![(at(&["Files", "c.txt"]), entry("c.txt", &fake_hash(6), "c", Some(1), Some(3000)))], 2).await;
    wait_for("the folder follows the head", || folder.count() == 4).await;
    assert_eq!(shown(&folder), ["Docs", "c.txt", "b.txt", "a.jpg"]);
    assert!(changes.load(Ordering::SeqCst) > before);
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_sizes_and_thumbnails_are_fetched_only_for_rows_that_stay_in_view() {
    let rig = Rig::new();
    let mut files = vec![];
    for i in 0..40 {
        let name = format!("{i:02}.jpg");
        files.push((at(&["Files", &name]), entry(&name, &fake_hash(1000 + i), &format!("id{i:02}"), None, None)));
        let thumb = format!("id{i:02}.jpg");
        let hash = if i == 1 { fake_hash(50) } else { fake_hash(2000 + i) };
        files.push((at(&["Files", ".thumbs", &thumb]), entry(&thumb, &hash, &format!("t{i:02}"), Some(1), None)));
    }
    set(&rig, files, 1).await;
    let (views, fetched) = views(&rig, settings(), Duration::from_millis(80));
    let folder = views.open(vec!["Files".into()], || {}).await.unwrap();
    assert_eq!(folder.window(1, 1)[0].thumbnail.as_deref(), Some("/local/thumb.jpg"), "a thumbnail on this device shows at once");

    folder.set_visible(30, 40);
    tokio::time::sleep(Duration::from_millis(20)).await;
    folder.set_visible(0, 5);
    wait_for("the rows in view are fetched", || fetched.sizes.lock().unwrap().len() == 5 && fetched.thumbs.lock().unwrap().len() == 4).await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(fetched.sizes.lock().unwrap().len(), 5, "rows scrolled past before the dwell asked for nothing");
    let mut sizes = fetched.sizes.lock().unwrap().clone();
    sizes.sort();
    assert_eq!(sizes, (1000..1005).map(fake_hash).collect::<Vec<_>>());
    assert!(!fetched.thumbs.lock().unwrap().iter().any(|k| k.starts_with(&fake_hash(50))), "the local one is not fetched");
    wait_for("the answers fill the rows", || folder.window(0, 5).iter().all(|r| r.size_bytes == Some(777) && r.thumbnail.is_some())).await;
    assert_eq!(folder.window(0, 1)[0].thumbnail.as_deref(), Some(format!("/cache/{}/id00.jpg", fake_hash(2000)).as_str()));
    assert_eq!(folder.window(5, 1)[0].size_bytes, None);

    folder.set_visible(0, 5);
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(fetched.sizes.lock().unwrap().len(), 5, "an answer is kept");
}

#[tokio::test(flavor = "multi_thread")]
async fn turning_thumbnails_off_draws_and_fetches_none() {
    let rig = Rig::new();
    set(&rig, vec![(at(&["Files", "a.jpg"]), entry("a.jpg", &fake_hash(1), "a", Some(1), None)), (at(&["Files", ".thumbs", "a.jpg"]), entry("a.jpg", &fake_hash(50), "t", Some(1), None))], 1).await;
    let settings = settings();
    settings.set(FileViewOptions { show_thumbnails: false, ..Default::default() }).unwrap();
    let (views, fetched) = views(&rig, settings, Duration::from_millis(10));
    let folder = views.open(vec!["Files".into()], || {}).await.unwrap();
    folder.set_visible(0, 1);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(folder.window(0, 1)[0].thumbnail, None);
    assert!(fetched.thumbs.lock().unwrap().is_empty());
}

/// The vault's folders for the drop planner, from a map of path to (name, is folder).
struct Listings(HashMap<String, Vec<(String, bool)>>);

impl FolderLister for Listings {
    fn list<'a>(&'a self, path: &'a [String]) -> BoxFuture<'a, Result<Vec<BrowserItem>>> {
        let items = self.0.get(&path.join("/")).cloned().unwrap_or_default().into_iter().map(|(n, d)| item(&n, d, None, None)).collect();
        Box::pin(async move { Ok(items) })
    }
}

fn vault_with_trip() -> Listings {
    let mut m = HashMap::new();
    m.insert(String::new(), vec![("Trip".into(), true), ("doc.txt".into(), false)]);
    m.insert("Trip".into(), vec![("a.txt".into(), false), ("day1".into(), true)]);
    m.insert("Trip/day1".into(), vec![("b.txt".into(), false)]);
    Listings(m)
}

struct Disk(tempfile::TempDir);

impl Disk {
    fn new(files: &[&str]) -> Disk {
        let dir = tempfile::tempdir().unwrap();
        for f in files {
            let p = dir.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        }
        Disk(dir)
    }
    fn path(&self, p: &str) -> String {
        self.0.path().join(p).to_string_lossy().into_owned()
    }
}

/// Runs a drop, answering each question with `answer`; returns what was asked and how it ended.
async fn drop_into(lister: &Listings, planner: &mut DropPlanner, answer: impl Fn(&DropQuestion) -> (DropConflict, bool)) -> (Vec<String>, Option<DropPlan>) {
    let mut asked = Vec::new();
    let mut reply = None;
    loop {
        match planner.next(lister, reply.take()).await.unwrap() {
            DropStep::Ask(q) => {
                asked.push(format!("{}:{}", if q.is_folder { "folder" } else { "file" }, [q.place.clone(), vec![q.name.clone()]].concat().join("/")));
                reply = Some(answer(&q));
            }
            DropStep::Stopped => {
                asked.push("stopped".into());
                return (asked, None);
            }
            DropStep::Ready(plan) => return (asked, Some(plan)),
        }
    }
}

fn targets(plan: &DropPlan) -> Vec<String> {
    plan.files.iter().map(|f| [f.parent_path.clone(), vec![f.name.clone()]].concat().join("/")).collect()
}

#[tokio::test]
async fn stop_leaves_the_vault_and_the_queue_untouched() {
    let disk = Disk::new(&["Trip/a.txt", "Trip/day1/b.txt", "doc.txt"]);
    let mut planner = DropPlanner::new(vec![], vec![], vec![disk.path("Trip")]);
    let (asked, plan) = drop_into(&vault_with_trip(), &mut planner, |_| (DropConflict::Stop, false)).await;
    assert_eq!(asked, ["folder:Trip", "stopped"]);
    assert!(plan.is_none());
}

#[tokio::test]
async fn merge_adds_to_the_folder_and_asks_about_each_file_already_inside_it() {
    let disk = Disk::new(&["Trip/a.txt", "Trip/day1/b.txt", "Trip/new.txt", "Trip/.DS_Store", "Trip/.Trashes/x"]);
    let mut planner = DropPlanner::new(vec![], vec![], vec![disk.path("Trip")]);
    let (asked, plan) = drop_into(&vault_with_trip(), &mut planner, |q| (if q.is_folder { DropConflict::Merge } else { DropConflict::Skip }, false)).await;
    assert_eq!(asked, ["folder:Trip", "file:Trip/a.txt", "file:Trip/day1/b.txt"]);
    let plan = plan.unwrap();
    assert!(plan.replace.is_empty() && plan.folders.is_empty(), "nothing created over what is there");
    assert_eq!(targets(&plan), ["Trip/new.txt"]);
}

#[tokio::test]
async fn overwrite_replaces_the_folder_the_old_one_deleted_then_the_new_one_created_parents_first() {
    let disk = Disk::new(&["Trip/a.txt", "Trip/day1/b.txt", "Trip/only-in-the-new-one.txt"]);
    let mut planner = DropPlanner::new(vec![], vec![], vec![disk.path("Trip")]);
    let (asked, plan) = drop_into(&vault_with_trip(), &mut planner, |_| (DropConflict::Overwrite, false)).await;
    assert_eq!(asked, ["folder:Trip"]);
    let plan = plan.unwrap();
    assert_eq!(plan.replace, ["Trip"]);
    assert_eq!(plan.folders, [vec!["Trip".to_string()], vec!["Trip".into(), "day1".into()]]);
    assert_eq!(targets(&plan), ["Trip/a.txt", "Trip/day1/b.txt", "Trip/only-in-the-new-one.txt"]);
}

#[tokio::test]
async fn a_file_already_there_can_be_skipped_or_overwritten_and_for_all_answers_the_rest() {
    let disk = Disk::new(&["doc.txt", "Trip/a.txt", "Trip/day1/b.txt"]);
    let lister = vault_with_trip();
    let mut planner = DropPlanner::new(vec![], vec![("doc.txt".into(), disk.path("doc.txt"))], vec![]);
    let (asked, plan) = drop_into(&lister, &mut planner, |_| (DropConflict::Skip, false)).await;
    assert_eq!(asked, ["file:doc.txt"]);
    assert!(plan.unwrap().files.is_empty());

    let mut planner = DropPlanner::new(vec![], vec![("doc.txt".into(), disk.path("doc.txt"))], vec![disk.path("Trip")]);
    let (asked, plan) = drop_into(&lister, &mut planner, |q| (if q.is_folder { DropConflict::Merge } else { DropConflict::Overwrite }, !q.is_folder)).await;
    assert_eq!(asked, ["folder:Trip", "file:doc.txt"], "the files after the first are answered by its 'for all'");
    assert_eq!(targets(&plan.unwrap()), ["doc.txt", "Trip/a.txt", "Trip/day1/b.txt"]);
}

#[tokio::test]
async fn a_drop_into_a_new_place_asks_nothing_and_skipped_archives_are_left_out() {
    let disk = Disk::new(&["Album/x.jpg", "Album/sub/y.zip", "loose.txt"]);
    let mut planner = DropPlanner::new(vec!["Files".into(), "In".into()], vec![("loose.txt".into(), disk.path("loose.txt"))], vec![disk.path("Album")]);
    let (asked, plan) = drop_into(&Listings(HashMap::new()), &mut planner, |_| panic!("nothing collides")).await;
    assert!(asked.is_empty());
    let mut plan = plan.unwrap();
    assert_eq!(plan.folders, [vec!["Files".to_string(), "In".into(), "Album".into()], vec!["Files".into(), "In".into(), "Album".into(), "sub".into()]]);
    assert_eq!(targets(&plan), ["Files/In/loose.txt", "Files/In/Album/sub/y.zip", "Files/In/Album/x.jpg"], "loose files first, then each folder in path order");
    let archives = archives_among_with(&plan.sources(), |_| None);
    plan.leave_out(&archives_left_out(&archives, false));
    assert_eq!(targets(&plan), ["Files/In/loose.txt", "Files/In/Album/x.jpg"]);
    let q = DropQuestion { name: "a".into(), is_folder: true, existing_is_folder: false, place: vec![] };
    assert_eq!(q.message(), "A file with this name is already in this folder. Merge adds the new files to it; overwrite replaces it (earlier versions stay in history).");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_search_finds_what_is_in_every_subfolder() {
    let rig = Rig::new();
    for p in file_projections() {
        rig.runner.register(p).await.unwrap();
    }
    set(
        &rig,
        vec![
            (at(&["Files", "report.txt"]), entry("report.txt", &fake_hash(1), "r", Some(20), Some(3000))),
            (at(&["Files", "Work", "Report 2024.pdf"]), entry("Report 2024.pdf", &fake_hash(2), "w", Some(10), Some(2000))),
            (at(&["Files", "Work", "Old", "reports", "q1.txt"]), entry("q1.txt", &fake_hash(3), "q", Some(1), Some(1000))),
            (at(&["Files", "Work", "notes.txt"]), entry("notes.txt", &fake_hash(4), "n", Some(1), None)),
            (at(&["Files", ".thumbs", "report.jpg"]), entry("report.jpg", &fake_hash(5), "t", Some(1), None)),
            (at(&["Photos", "report.jpg"]), entry("report.jpg", &fake_hash(6), "p", Some(1), None)),
        ],
        1,
    )
    .await;
    let (views, _) = views(&rig, settings(), Duration::from_millis(20));
    let folder = views.open(vec!["Files".into()], || {}).await.unwrap();
    let shown = |f: &FolderView| f.window(0, 100).into_iter().map(|r| (r.parent.join("/"), r.item.name)).collect::<Vec<_>>();

    folder.set_filter("REPORT");
    wait_for("the subfolders' results arrive", || folder.count() == 3).await;
    assert_eq!(
        shown(&folder),
        [("Work/Old".to_string(), "reports".to_string()), ("Work".into(), "Report 2024.pdf".into()), ("".into(), "report.txt".into())],
        "folders first, then by name; nothing from .thumbs or outside Files"
    );
    assert_eq!(folder.names(0, 10), ["Work/Old/reports", "Work/Report 2024.pdf", "report.txt"]);
    assert_eq!(folder.position_of("Work/Report 2024.pdf"), Some(1));
    assert_eq!(folder.item("Work/Report 2024.pdf").unwrap().id.as_deref(), Some("w"));

    let work = views.open(vec!["Files".into(), "Work".into()], || {}).await.unwrap();
    work.set_filter("q1");
    wait_for("a subfolder searches below itself", || work.count() == 1).await;
    assert_eq!(shown(&work), [("Old/reports".to_string(), "q1.txt".to_string())]);

    set(&rig, vec![(at(&["Files", "Work", "Old", "report-final.txt"]), entry("report-final.txt", &fake_hash(7), "f", Some(1), None))], 2).await;
    wait_for("a new file below shows in the open search", || folder.count() == 4).await;

    folder.set_filter("");
    assert_eq!(folder.count(), 2, "no filter: only the folder's own items");
}
