//! Saving files and folders from disk into the vault (`local_import.dart`, `folder_import.dart`):
//! everything a drop would collide with is put to the user first, one question at a time, before
//! anything is queued, so stopping leaves the vault untouched. The host asks; the planner says
//! what to ask next and, at the end, what to do.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use bunkerli_core::tree::node::normalize_name;
use bunkerli_store::Result;
use bunkerli_store::ops::BoxFuture;

use bunkerli_app::listing::BrowserItem;
use bunkerli_app::system::{is_system_file, is_system_folder};
use bunkerli_app::uploads::UploadRequest;
use bunkerli_app::vault::VaultApp;

/// What to do about something a drop would collide with. Folders offer stop, merge or overwrite;
/// files skip or overwrite. Dismissing the dialog is `Stop`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropConflict {
    Stop,
    Merge,
    Overwrite,
    Skip,
}

/// One question for the user.
#[derive(Clone, Debug, PartialEq)]
pub struct DropQuestion {
    pub name: String,
    pub is_folder: bool,
    pub existing_is_folder: bool,
    /// The folder, from the vault root, the name is taken in.
    pub place: Vec<String>,
}

impl DropQuestion {
    pub fn title(&self) -> String {
        format!("\"{}\" already exists", self.name)
    }

    pub fn message(&self) -> String {
        let place = if self.place.is_empty() { "this folder".to_string() } else { format!("\"{}\"", self.place.join("/")) };
        let existing = if self.existing_is_folder { "folder" } else { "file" };
        if self.is_folder {
            format!("A {existing} with this name is already in {place}. Merge adds the new files to it; overwrite replaces it (earlier versions stay in history).")
        } else {
            format!("A {existing} with this name is already in {place}. Overwrite replaces it (earlier versions stay in history).")
        }
    }

    pub fn choices(&self) -> Vec<DropConflict> {
        if self.is_folder { vec![DropConflict::Stop, DropConflict::Merge, DropConflict::Overwrite] } else { vec![DropConflict::Skip, DropConflict::Overwrite] }
    }

    pub fn apply_all_label(&self) -> &'static str {
        if self.is_folder { "Do this for all folders" } else { "Do this for all files" }
    }
}

/// What a drop does once every question is answered.
#[derive(Clone, Debug, Default)]
pub struct DropPlan {
    pub parent_path: Vec<String>,
    /// Names in `parent_path` deleted first (a folder overwritten, or a file a folder replaces).
    pub replace: Vec<String>,
    /// Folders to create, from the vault root, parents before children.
    pub folders: Vec<Vec<String>>,
    pub files: Vec<UploadRequest>,
}

impl DropPlan {
    /// The files as (name, local path), for the archive check.
    pub fn sources(&self) -> Vec<(String, String)> {
        self.files.iter().map(|f| (f.name.clone(), f.local_source_path.clone())).collect()
    }

    /// Leaves out the files whose local path is in `paths` (the archives the user skipped).
    pub fn leave_out(&mut self, paths: &[String]) {
        let out: HashSet<&String> = paths.iter().collect();
        self.files.retain(|f| !out.contains(&f.local_source_path));
    }
}

#[derive(Clone, Debug)]
pub enum DropStep {
    Ask(DropQuestion),
    Stopped,
    Ready(DropPlan),
}

/// Lists a folder of the vault for the planner.
pub trait FolderLister: Send + Sync {
    fn list<'a>(&'a self, path: &'a [String]) -> BoxFuture<'a, Result<Vec<BrowserItem>>>;
}

impl FolderLister for VaultApp {
    fn list<'a>(&'a self, path: &'a [String]) -> BoxFuture<'a, Result<Vec<BrowserItem>>> {
        Box::pin(self.listing_for(path))
    }
}

/// A folder dropped from disk, read before any question: its folders and files in path order,
/// symlinks and system clutter left out.
#[derive(Clone, Debug)]
struct LocalDir {
    name: String,
    children: Vec<LocalChild>,
}

#[derive(Clone, Debug)]
enum LocalChild {
    Dir(LocalDir),
    File { name: String, path: String },
}

fn read_local(path: &Path, name: String) -> LocalDir {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(path).map(|r| r.filter_map(|e| e.ok().map(|e| e.path())).collect()).unwrap_or_default();
    entries.sort_by(|a, b| a.to_string_lossy().encode_utf16().cmp(b.to_string_lossy().encode_utf16()));
    let mut children = Vec::new();
    for child in entries {
        let Ok(meta) = std::fs::symlink_metadata(&child) else { continue };
        let name = normalize_name(&child.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).into_owned();
        if meta.is_dir() {
            if !is_system_folder(&name) {
                children.push(LocalChild::Dir(read_local(&child, name)));
            }
        } else if meta.is_file() && !is_system_file(&name) {
            children.push(LocalChild::File { name, path: child.to_string_lossy().into_owned() });
        }
    }
    LocalDir { name, children }
}

struct Candidate {
    dir: Vec<String>,
    name: String,
    source: String,
    in_new_folder: bool,
}

enum Phase {
    Folders(usize),
    Files(usize),
    Done,
}

/// Works out a drop into `parent_path`, asking about each collision in Flutter's order: the
/// dropped folders first, then each file (loose files, then those inside the folders) that would
/// replace one already there. An answer with "for all" is used for the rest of the drop's
/// questions of the same kind (folder or file).
pub struct DropPlanner {
    parent: Vec<String>,
    loose: Vec<(String, String)>,
    roots: Vec<LocalDir>,
    listings: HashMap<String, HashMap<String, bool>>,
    sticky: HashMap<bool, DropConflict>,
    replace: Vec<String>,
    folders: Vec<Vec<String>>,
    candidates: Vec<Candidate>,
    uploads: Vec<UploadRequest>,
    phase: Phase,
    asked: Option<DropQuestion>,
}

impl DropPlanner {
    /// `files` are loose files as (name, local path); `folders` are local folders dropped whole.
    pub fn new(parent_path: Vec<String>, files: Vec<(String, String)>, folders: Vec<String>) -> DropPlanner {
        let roots = folders
            .iter()
            .map(|f| {
                let path = Path::new(f);
                let name = normalize_name(&path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).into_owned();
                read_local(path, name)
            })
            .collect();
        DropPlanner {
            parent: parent_path,
            loose: files.into_iter().map(|(n, p)| (normalize_name(&n).into_owned(), p)).collect(),
            roots,
            listings: HashMap::new(),
            sticky: HashMap::new(),
            replace: Vec::new(),
            folders: Vec::new(),
            candidates: Vec::new(),
            uploads: Vec::new(),
            phase: Phase::Folders(0),
            asked: None,
        }
    }

    async fn names_in(&mut self, lister: &dyn FolderLister, path: &[String]) -> Result<&HashMap<String, bool>> {
        let key = path.join("/");
        if !self.listings.contains_key(&key) {
            let items = lister.list(path).await?;
            self.listings.insert(key.clone(), items.into_iter().map(|i| (i.name, i.is_dir)).collect());
        }
        Ok(&self.listings[&key])
    }

    /// The next step. `answer` answers the question the last step asked (`for_all` to use it for
    /// the rest of the drop's questions of that kind); none to start.
    pub async fn next(&mut self, lister: &dyn FolderLister, answer: Option<(DropConflict, bool)>) -> Result<DropStep> {
        if let Some(q) = self.asked.take() {
            let (choice, for_all) = answer.unwrap_or((DropConflict::Stop, false));
            if for_all {
                self.sticky.insert(q.is_folder, choice);
            }
            if !self.take(&q, choice) {
                self.phase = Phase::Done;
                return Ok(DropStep::Stopped);
            }
        }
        loop {
            match self.phase {
                Phase::Folders(i) if i < self.roots.len() => {
                    let name = self.roots[i].name.clone();
                    let parent = self.parent.clone();
                    let existing = self.names_in(lister, &parent).await?.get(&name).copied();
                    match existing {
                        None => self.phase = Phase::Folders(i + 1),
                        Some(existing_is_folder) => {
                            let q = DropQuestion { name, is_folder: true, existing_is_folder, place: parent };
                            if let Some(step) = self.ask(q) {
                                return Ok(step);
                            }
                        }
                    }
                }
                Phase::Folders(_) => {
                    self.plan_folders(lister).await?;
                    self.phase = Phase::Files(0);
                }
                Phase::Files(i) if i < self.candidates.len() => {
                    let c = &self.candidates[i];
                    let place = [self.parent.as_slice(), &c.dir].concat();
                    let name = c.name.clone();
                    let existing = if c.in_new_folder { None } else { self.names_in(lister, &place).await?.get(&name).copied() };
                    match existing {
                        None => {
                            self.queue_candidate(i);
                            self.phase = Phase::Files(i + 1);
                        }
                        Some(existing_is_folder) => {
                            let q = DropQuestion { name, is_folder: false, existing_is_folder, place };
                            if let Some(step) = self.ask(q) {
                                return Ok(step);
                            }
                        }
                    }
                }
                Phase::Files(_) => {
                    self.phase = Phase::Done;
                    return Ok(DropStep::Ready(DropPlan {
                        parent_path: self.parent.clone(),
                        replace: std::mem::take(&mut self.replace),
                        folders: std::mem::take(&mut self.folders),
                        files: std::mem::take(&mut self.uploads),
                    }));
                }
                Phase::Done => return Ok(DropStep::Stopped),
            }
        }
    }

    /// Asks `q`, or answers it at once with the "for all" choice. None when it was answered and
    /// the planner goes on.
    fn ask(&mut self, q: DropQuestion) -> Option<DropStep> {
        match self.sticky.get(&q.is_folder).copied() {
            Some(choice) => (!self.take(&q, choice)).then(|| {
                self.phase = Phase::Done;
                DropStep::Stopped
            }),
            None => {
                self.asked = Some(q.clone());
                Some(DropStep::Ask(q))
            }
        }
    }

    /// Applies `choice` to `q` and moves past it. False when the drop stops.
    fn take(&mut self, q: &DropQuestion, choice: DropConflict) -> bool {
        if choice == DropConflict::Stop {
            return false;
        }
        match self.phase {
            Phase::Folders(i) => {
                if choice == DropConflict::Overwrite || !q.existing_is_folder {
                    self.replace.push(q.name.clone());
                }
                self.phase = Phase::Folders(i + 1);
            }
            Phase::Files(i) => {
                if choice != DropConflict::Skip {
                    self.queue_candidate(i);
                }
                self.phase = Phase::Files(i + 1);
            }
            Phase::Done => {}
        }
        true
    }

    fn queue_candidate(&mut self, i: usize) {
        let c = &self.candidates[i];
        self.uploads.push(UploadRequest { parent_path: [self.parent.as_slice(), &c.dir].concat(), name: c.name.clone(), local_source_path: c.source.clone() });
    }

    /// The folders to create (a folder the vault already has is merged into, not created: creating
    /// it would replace it with an empty one) and every file to consider, loose files first.
    async fn plan_folders(&mut self, lister: &dyn FolderLister) -> Result<()> {
        let mut directories: Vec<Vec<String>> = Vec::new();
        let mut files: Vec<(Vec<String>, String, String)> = Vec::new();
        let roots = self.roots.clone();
        for root in &roots {
            let mut stack: Vec<(&LocalDir, Vec<String>, bool, usize)> = vec![(root, vec![root.name.clone()], false, usize::MAX)];
            while let Some((dir, path, parent_is_new, next)) = stack.pop() {
                let is_new = if next == usize::MAX {
                    let new = parent_is_new || !self.dir_exists(lister, &path).await?;
                    if new {
                        directories.push(path.clone());
                    }
                    new
                } else {
                    parent_is_new
                };
                let start = if next == usize::MAX { 0 } else { next };
                for (k, child) in dir.children.iter().enumerate().skip(start) {
                    match child {
                        LocalChild::File { name, path: source } => files.push((path.clone(), name.clone(), source.clone())),
                        LocalChild::Dir(sub) => {
                            stack.push((dir, path.clone(), is_new, k + 1));
                            let mut sub_path = path.clone();
                            sub_path.push(sub.name.clone());
                            stack.push((sub, sub_path, is_new, usize::MAX));
                            break;
                        }
                    }
                }
            }
        }
        let created: HashSet<String> = directories.iter().map(|d| d.join("/")).collect();
        self.candidates = self.loose.iter().map(|(name, source)| Candidate { dir: Vec::new(), name: name.clone(), source: source.clone(), in_new_folder: false }).collect();
        self.candidates.extend(files.into_iter().map(|(dir, name, source)| {
            let in_new_folder = created.contains(&dir.join("/"));
            Candidate { dir, name, source, in_new_folder }
        }));
        self.folders = directories.into_iter().map(|d| [self.parent.as_slice(), &d].concat()).collect();
        Ok(())
    }

    async fn dir_exists(&mut self, lister: &dyn FolderLister, path: &[String]) -> Result<bool> {
        if path.len() == 1 && self.replace.contains(&path[0]) {
            return Ok(false);
        }
        let siblings = [self.parent.as_slice(), &path[..path.len() - 1]].concat();
        Ok(self.names_in(lister, &siblings).await?.get(&path[path.len() - 1]) == Some(&true))
    }
}

/// How many files are queued at a time: each group shows as waiting as it is queued.
pub const UPLOAD_GROUP: usize = 100;

/// What an upload action did: the files that could not be read, with the reason.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UploadOutcome {
    pub failed: Vec<String>,
}

/// Uploads into Keep's folders: drops, picked files and what the share extension staged.
#[allow(async_fn_in_trait)]
pub trait DropUploads {
    /// Carries out a drop's plan as one action: what it replaces is deleted first, then one open
    /// batch takes the folders (parents first) and the files 100 at a time, each with its
    /// thumbnail made by the host beside it in the same batch, and is committed (one version)
    /// once everything is queued.
    async fn upload_plan(&self, plan: &DropPlan) -> Result<UploadOutcome>;

    /// Files picked or shared into one folder: one open batch, 100 at a time, with thumbnails.
    async fn upload_files(&self, parent_path: &[String], files: &[(String, String)]) -> Result<UploadOutcome>;

    /// [upload_files](Self::upload_files) of copies the app made for it (what the share
    /// extension staged): each is deleted once the core has its own copy.
    async fn upload_staged_files(&self, parent_path: &[String], files: &[(String, String)]) -> Result<UploadOutcome>;
}

impl DropUploads for VaultApp {
    async fn upload_plan(&self, plan: &DropPlan) -> Result<UploadOutcome> {
        if !plan.replace.is_empty() {
            self.delete_items(&plan.parent_path, &plan.replace)?;
        }
        log::info!("queued import: {} folder(s), {} file(s)", plan.folders.len(), plan.files.len());
        upload_in_groups(self, &plan.folders, &plan.files, false).await
    }

    async fn upload_files(&self, parent_path: &[String], files: &[(String, String)]) -> Result<UploadOutcome> {
        let uploads: Vec<UploadRequest> = files
            .iter()
            .map(|(name, source)| UploadRequest { parent_path: parent_path.to_vec(), name: normalize_name(name).into_owned(), local_source_path: source.clone() })
            .collect();
        upload_in_groups(self, &[], &uploads, false).await
    }

    async fn upload_staged_files(&self, parent_path: &[String], files: &[(String, String)]) -> Result<UploadOutcome> {
        let uploads: Vec<UploadRequest> = files
            .iter()
            .map(|(name, source)| UploadRequest { parent_path: parent_path.to_vec(), name: normalize_name(name).into_owned(), local_source_path: source.clone() })
            .collect();
        upload_in_groups(self, &[], &uploads, true).await
    }
}

async fn upload_in_groups(app: &VaultApp, folders: &[Vec<String>], files: &[UploadRequest], consume: bool) -> Result<UploadOutcome> {
    use bunkerli_app::system::in_system_folder;
    let folders: Vec<Vec<String>> = folders.iter().filter(|f| !in_system_folder(f)).cloned().collect();
    let files: Vec<UploadRequest> = files.iter().filter(|f| !is_system_file(&f.name) && !in_system_folder(&f.parent_path)).cloned().collect();
    if folders.is_empty() && files.is_empty() {
        return Ok(UploadOutcome::default());
    }
    let batch = app.open_upload_batch(None, None)?;
    let result = async {
        let mut failed = Vec::new();
        if !folders.is_empty() {
            failed.extend(app.queue_uploads(&[], bunkerli_app::uploads::UploadOptions { folders: folders.clone(), ..Default::default() }, Some(&batch)).await?);
        }
        for group in files.chunks(UPLOAD_GROUP) {
            failed.extend(app.queue_uploads(group, bunkerli_app::uploads::UploadOptions { thumbnails: true, consume_sources: consume, ..Default::default() }, Some(&batch)).await?);
        }
        Ok::<_, bunkerli_store::Error>(failed)
    }
    .await;
    app.close_batch(&batch)?;
    Ok(UploadOutcome { failed: result? })
}
