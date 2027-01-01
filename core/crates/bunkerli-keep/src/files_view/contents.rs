//! What the Files folder holds, kept by projections as the local head moves rather than found by
//! walking the tree: every file by content (`file_contents.dart`), read as the Duplicates screen's
//! groups, and the number of files Settings → Account shows (`countFiles`).

use std::sync::{Arc, Mutex};

use bunkerli_core::roots::placeholder::is_placeholder;
use bunkerli_store::{Dep, KeyRange};
use bunkerli_store::live::{FileDuplicates, LiveQuery, QueryCx};
use bunkerli_store::projections::kinds::{Grouped, GroupedProjection, Keyed, KeyedProjection};
use bunkerli_store::projections::{Projection, ProjectionSource, SourceItem};
use bunkerli_store::{Result, Store, Subscription};
use rusqlite::types::Value as Sql;
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;

use bunkerli_app::files::FILES_FOLDER;
use bunkerli_app::system::{THUMBS_FOLDER_NAME, is_system_file, is_system_folder};
use bunkerli_app::vault::VaultApp;

/// How many duplicate groups are read at first, and how many more each "Load more" adds.
pub const DUPLICATE_PAGE: i64 = 50;

pub const FILE_COUNT_TABLE: &str = "p_file_count_counts";

fn file_entry(item: &SourceItem) -> Option<(&Vec<String>, &Value)> {
    match item {
        SourceItem::Entry { path, entry } if entry["type"] == "file" => Some((path, entry)),
        _ => None,
    }
}

/// A file of the Files folder that is the user's: not system clutter, not in `.thumbs` or a
/// system folder.
fn users_file(path: &[String], name: &str) -> bool {
    !is_system_file(name) && !path.iter().skip(1).any(|p| p == THUMBS_FOLDER_NAME || is_system_folder(p))
}

/// Every non-empty, uploaded file of the Files folder by path, with its hash and size.
pub struct FileContents;

impl KeyedProjection for FileContents {
    fn name(&self) -> &str {
        "file_contents"
    }
    fn version(&self) -> i64 {
        1
    }
    fn source(&self) -> ProjectionSource {
        ProjectionSource::local(&[FILES_FOLDER])
    }
    fn table(&self) -> &str {
        "items"
    }
    fn columns(&self) -> Vec<(&str, &str)> {
        vec![("hash", "TEXT NOT NULL"), ("size", "INTEGER NOT NULL"), ("path", "TEXT NOT NULL")]
    }
    fn key(&self, item: &SourceItem) -> Option<String> {
        let (path, entry) = file_entry(item)?;
        let name = entry["name"].as_str().unwrap_or("");
        let hash = entry["hash"].as_str()?;
        if !users_file(path, name) || entry["size"].as_i64().unwrap_or(0) == 0 || is_placeholder(hash) {
            return None;
        }
        Some(path.join("/"))
    }
    fn row(&self, item: &SourceItem) -> Option<Vec<Sql>> {
        let (path, entry) = file_entry(item)?;
        Some(vec![
            Sql::Text(entry["hash"].as_str()?.into()),
            Sql::Integer(entry["size"].as_i64().unwrap_or(0)),
            Sql::Text(path.iter().skip(1).cloned().collect::<Vec<_>>().join("/")),
        ])
    }
    fn create_more(&self, db: &Connection) -> Result<()> {
        db.execute_batch("CREATE INDEX IF NOT EXISTS p_file_contents_hash ON p_file_contents_items(hash)")?;
        Ok(())
    }
}

/// How many of the user's files the Files folder holds, uploaded or not.
pub struct FileCount;

impl GroupedProjection for FileCount {
    fn name(&self) -> &str {
        "file_count"
    }
    fn version(&self) -> i64 {
        1
    }
    fn source(&self) -> ProjectionSource {
        ProjectionSource::local(&[FILES_FOLDER])
    }
    fn table(&self) -> &str {
        "counts"
    }
    fn group(&self, item: &SourceItem) -> Option<String> {
        let (path, entry) = file_entry(item)?;
        users_file(path, entry["name"].as_str().unwrap_or("")).then(|| "files".into())
    }
    fn reads_hash(&self) -> bool {
        false
    }
}

/// The projections Keep reads: register them with the vault's runner.
pub fn file_projections() -> Vec<Arc<dyn Projection>> {
    vec![Arc::new(Keyed(FileContents)), Arc::new(Grouped(FileCount)), Arc::new(Keyed(super::search::FileNames)), Arc::new(Keyed(super::conflicts::FileConflicts))]
}

/// The number of the user's files in the Files folder.
pub fn file_count(store: &Store) -> Result<i64> {
    store.read(|db| Ok(db.query_row(&format!("SELECT n FROM {FILE_COUNT_TABLE} WHERE grp = 'files'"), [], |r| r.get::<_, i64>(0)).optional()?.unwrap_or(0)))
}

/// Calls `changed` whenever the number of files may have changed.
pub fn watch_file_count(store: &Store, changed: impl Fn() + Send + Sync + 'static) -> Subscription {
    store.subscribe(vec![Dep::Table { table: FILE_COUNT_TABLE.into(), range: KeyRange::all() }], changed)
}

/// "1 file", "12,345 files".
pub fn file_count_label(n: i64) -> String {
    let digits = n.abs().to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    let sign = if n < 0 { "-" } else { "" };
    format!("{sign}{grouped} {}", if n == 1 { "file" } else { "files" })
}

/// Files with the same content, found more than once in the Files folder.
#[derive(Clone, Debug, PartialEq)]
pub struct DuplicateGroup {
    pub hash: String,
    pub size: i64,
    /// Each copy's path relative to the Files folder.
    pub paths: Vec<Vec<String>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DuplicatePage {
    pub groups: Vec<DuplicateGroup>,
    /// How many groups there are in all.
    pub total: i64,
}

impl DuplicatePage {
    pub fn has_more(&self) -> bool {
        self.total > self.groups.len() as i64
    }

    /// The copies beyond one per group, as the header says it.
    pub fn summary(&self) -> String {
        let extra: usize = self.groups.iter().map(|g| g.paths.len().saturating_sub(1)).sum();
        format!("{extra} identical {}", if extra == 1 { "copy" } else { "copies" })
    }
}

/// The Duplicates screen's groups, held live: the first 50, and 50 more for each `load_more`.
pub struct DuplicatesView {
    cx: QueryCx,
    limit: Mutex<i64>,
    page: Mutex<DuplicatePage>,
    _sub: Subscription,
}

impl DuplicatesView {
    pub async fn open(cx: QueryCx, changed: impl Fn() + Send + Sync + 'static) -> Result<Arc<DuplicatesView>> {
        let changed: Arc<dyn Fn() + Send + Sync> = Arc::new(changed);
        let view = Arc::new_cyclic(|weak: &std::sync::Weak<DuplicatesView>| {
            let weak = weak.clone();
            let tell = changed.clone();
            let sub = cx.store.subscribe(FileDuplicates { limit: 0 }.deps(), move || {
                let Some(view) = weak.upgrade() else { return };
                let tell = tell.clone();
                bunkerli_core::blobs::runtime().spawn(async move {
                    match view.reload().await {
                        Ok(()) => tell(),
                        Err(e) => log::warn!("reading duplicates failed: {e}"),
                    }
                });
            });
            DuplicatesView { cx: cx.clone(), limit: Mutex::new(DUPLICATE_PAGE), page: Mutex::new(DuplicatePage::default()), _sub: sub }
        });
        view.reload().await?;
        Ok(view)
    }

    async fn reload(&self) -> Result<()> {
        let limit = *self.limit.lock().unwrap();
        let v = FileDuplicates { limit }.run(&self.cx).await?;
        let groups = v["groups"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|g| DuplicateGroup {
                        hash: g["hash"].as_str().unwrap_or("").into(),
                        size: g["size"].as_i64().unwrap_or(0),
                        paths: g["paths"].as_array().map(|p| p.iter().map(|p| serde_json::from_value(p.clone()).unwrap_or_default()).collect()).unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        *self.page.lock().unwrap() = DuplicatePage { groups, total: v["total"].as_i64().unwrap_or(0) };
        Ok(())
    }

    pub fn page(&self) -> DuplicatePage {
        self.page.lock().unwrap().clone()
    }

    /// Reads 50 more groups.
    pub async fn load_more(&self) -> Result<()> {
        *self.limit.lock().unwrap() += DUPLICATE_PAGE;
        self.reload().await
    }
}

/// Keep's file projections and duplicates on the open vault.
#[allow(async_fn_in_trait)]
pub trait FileProjections {
    /// Adds the projections Keep reads (file contents, file count), built from the local head the
    /// first time and kept up to date with it after.
    async fn register_file_projections(&self) -> Result<()>;

    /// Deletes one copy of a duplicate, by its path relative to the Files folder: the normal
    /// delete, so it stays in History and Lost & found.
    fn delete_duplicate(&self, path: &[String]) -> Result<()>;
}

impl FileProjections for VaultApp {
    async fn register_file_projections(&self) -> Result<()> {
        for p in file_projections() {
            if self.projections.named(p.name()).is_none() {
                self.projections.register(p).await?;
            }
        }
        Ok(())
    }

    fn delete_duplicate(&self, path: &[String]) -> Result<()> {
        let Some((name, dir)) = path.split_last() else { return Ok(()) };
        let parent = [&[FILES_FOLDER.to_string()], dir].concat();
        self.delete_items(&parent, std::slice::from_ref(name))
    }
}
