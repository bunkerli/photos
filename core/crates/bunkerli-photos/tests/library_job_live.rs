//! Ported from `photos/test/library_job_test.dart`, through the real backend. Opt-in:
//! `cargo test -p bunkerli-app --test library_job_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
mod backend;

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bunkerli_app::jobs::gate::PowerPolicy;
use bunkerli_app::jobs::{BoxFuture, CancelToken, Heads, Job, JobRun, WorkUnit};
use bunkerli_photos::library::PhotoLibrary;
use bunkerli_photos::library_job::{LibraryJob, LibraryWork};
use bunkerli_photos::model::LibraryRef;
use bunkerli_photos::record::create_dupe_op;
use bunkerli_photos::seed::{SeedOptions, seed};
use bunkerli_app::session::VaultSession;
use bunkerli_app::settings::JobSettings;
use bunkerli_app::vault::VaultApp;

type During = Arc<dyn Fn(Arc<PhotoLibrary>, JobRun) -> BoxFuture<'static, ()> + Send + Sync>;

#[derive(Default)]
struct Probe {
    scanned: Mutex<Vec<String>>,
    during: Mutex<Option<During>>,
    coverage: AtomicI64,
}

impl LibraryWork for Probe {
    fn name(&self) -> String {
        "test".into()
    }

    fn describe(&self, unit: &WorkUnit) -> String {
        format!("Testing {}", unit.label)
    }

    fn coverage_backlog<'a>(&'a self, _lib: &'a LibraryRef, _library: &'a Arc<PhotoLibrary>, _cancel: &'a Arc<CancelToken>) -> BoxFuture<'a, Result<Option<i64>, String>> {
        Box::pin(async move {
            let c = self.coverage.load(Ordering::SeqCst);
            Ok((c >= 0).then_some(c))
        })
    }

    fn scan<'a>(&'a self, lib: &'a LibraryRef, library: &'a Arc<PhotoLibrary>, run: JobRun) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.scanned.lock().unwrap().push(lib.id.clone());
            let during = self.during.lock().unwrap().clone();
            if let Some(during) = during {
                during(library.clone(), run).await;
            }
            Ok(())
        })
    }
}

fn run_with(should_continue: bool) -> JobRun {
    JobRun::new(CancelToken::new(), Arc::new(move || should_continue))
}

async fn drained(app: &VaultApp) {
    app.sync.kick();
    tokio::time::timeout(Duration::from_secs(60), app.wait_for_sync_idle(&CancelToken::new())).await.expect("the changes are sent");
}

fn heads(app: &VaultApp) -> Heads {
    Heads { confirmed: app.ops.queue_confirmed().unwrap(), local: app.local_root().unwrap() }
}

#[test]
#[ignore]
fn a_library_is_behind_until_a_pass_has_finished_over_its_photo_index() {
    let runtime = bunkerli_core::blobs::runtime();
    let backend = runtime.block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let session = VaultSession::register(&backend.url, "jobs-user", "a good password", None, dir.path()).unwrap();
    seed(&session, &SeedOptions { count: 1, original_edge: 64, thumb_edge: 32, ..Default::default() }).unwrap();
    let app = bunkerli_photos::projections::open_photos(session).unwrap();
    app.sync_now().unwrap();
    runtime.block_on(async {
        drained(&app).await;
        let probe = Arc::new(Probe { coverage: AtomicI64::new(-1), ..Default::default() });
        let job = LibraryJob::new(app.clone(), probe.clone(), Arc::new(|| JobSettings { enabled: true, ..Default::default() }), PowerPolicy::new());
        let main = LibraryRef::main();
        let ids = |units: Vec<WorkUnit>| units.into_iter().map(|u| u.id).collect::<Vec<_>>();

        assert_eq!(ids(job.needs_run(&heads(&app), false).await.unwrap()), [main.id.clone()]);
        let units = job.needs_run(&heads(&app), false).await.unwrap();
        job.run(run_with(true), units).await.unwrap();
        assert_eq!(*probe.scanned.lock().unwrap(), [main.id.clone()]);
        assert!(job.needs_run(&heads(&app), false).await.unwrap().is_empty());

        drained(&app).await;
        assert!(job.needs_run(&heads(&app), false).await.unwrap().is_empty(), "pushing the pending changes moves only the confirmed head");

        app.edit_index(&main.dupes(), vec![create_dupe_op("first", Some("ab"), None, None)]).unwrap();
        drained(&app).await;
        assert!(job.needs_run(&heads(&app), false).await.unwrap().is_empty(), "the duplicates index is the job's own output");

        let library = PhotoLibrary::new(app.clone(), main.clone());
        let loading = library.clone();
        tokio::task::spawn_blocking(move || loading.reload()).await.unwrap().unwrap();
        let key = library.view().photos[0].record.as_ref().unwrap().key.clone();
        bunkerli_photos::library_view::flag_photos(&app, std::slice::from_ref(&key), 1, false).unwrap();
        drained(&app).await;
        assert_eq!(job.needs_run(&heads(&app), false).await.unwrap().len(), 1);

        let stopped = job.needs_run(&heads(&app), false).await.unwrap();
        job.run(run_with(false), stopped).await.unwrap();
        assert_eq!(job.needs_run(&heads(&app), false).await.unwrap().len(), 1, "a pass that was stopped records nothing");

        assert_eq!(job.needs_run(&heads(&app), true).await.unwrap().len(), 1);
        {
            let app = app.clone();
            let lib = main.clone();
            *probe.during.lock().unwrap() = Some(Arc::new(move |library, run| {
                let (app, lib) = (app.clone(), lib.clone());
                Box::pin(async move {
                    let snapshot = library.view();
                    app.edit_index(&lib.dupes(), vec![create_dupe_op("first", Some("cd"), None, None)]).unwrap();
                    drained(&app).await;
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    assert!(!run.cancel.is_cancelled());
                    assert!(Arc::ptr_eq(&library.view(), &snapshot));
                })
            }));
        }
        let units = job.needs_run(&heads(&app), true).await.unwrap();
        job.run(run_with(true), units).await.unwrap();
        assert!(job.needs_run(&heads(&app), false).await.unwrap().is_empty());

        {
            let (app, key) = (app.clone(), key.clone());
            *probe.during.lock().unwrap() = Some(Arc::new(move |library, run| {
                let (app, key) = (app.clone(), key.clone());
                Box::pin(async move {
                    let snapshot = library.view();
                    bunkerli_photos::library_view::flag_photos(&app, std::slice::from_ref(&key), 1, true).unwrap();
                    drained(&app).await;
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    assert!(run.cancel.is_cancelled());
                    assert!(!run.should_continue());
                    assert!(Arc::ptr_eq(&library.view(), &snapshot));
                })
            }));
        }
        let units = job.needs_run(&heads(&app), true).await.unwrap();
        job.run(run_with(true), units).await.unwrap();
        assert_eq!(job.needs_run(&heads(&app), false).await.unwrap().len(), 1, "a changed snapshot does not mark the new input as scanned");

        let before = probe.scanned.lock().unwrap().len();
        probe.coverage.store(0, Ordering::SeqCst);
        let units = job.needs_run(&heads(&app), false).await.unwrap();
        job.run(run_with(true), units).await.unwrap();
        assert_eq!(probe.scanned.lock().unwrap().len(), before);
        assert!(job.needs_run(&heads(&app), false).await.unwrap().is_empty(), "inline output already covers the changed photo index");
    });
}
