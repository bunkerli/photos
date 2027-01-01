//! Notes: plain text, one file per note in the vault's `.notes` folder (`<id>.txt`), listed
//! pinned first, then newest first. A pin is an empty folder `.notes/pins/<id>`, so pins made on
//! two devices merge as separate entries; a lock is the same, an empty folder `.notes/locks/<id>`.
//! Typing is held as a draft the list shows at once and
//! saved as one version after [`SAVE_AFTER`] without typing, or at once by [`Notes::flush`].
//! Every saved note is also kept as a local copy, so it opens without a network.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bunkerli_app::listing::{BrowserItem, items_of};
use bunkerli_app::previews::PrepareOptions;
use bunkerli_app::uploads::{UploadOptions, UploadRequest};
use bunkerli_app::vault::VaultApp;
use bunkerli_core::blobs::runtime;
use bunkerli_core::vault::random_id;
use bunkerli_store::live::{DirListing, LiveQuery};
use bunkerli_store::{Error, Result, Subscription};

pub const NOTES_FOLDER: &str = ".notes";
pub const PINS_FOLDER: &str = "pins";
pub const LOCKS_FOLDER: &str = "locks";
/// How long typing must pause before a draft is saved.
pub const SAVE_AFTER: Duration = Duration::from_secs(3);
const TITLE_CHARS: usize = 120;

#[derive(Clone, Debug, PartialEq)]
pub struct NoteRow {
    pub id: String,
    /// The first line with text; none for an empty note.
    pub title: Option<String>,
    /// The next line with text; none for a locked note.
    pub preview: Option<String>,
    /// Unix ms of the last change, saved or not.
    pub modified: i64,
    pub pinned: bool,
    /// Opens only after the device owner confirms (a lock on the UI, not on the data).
    pub locked: bool,
    /// Its text is not on this device yet.
    pub loading: bool,
}

#[derive(Clone)]
struct Text {
    modified: i64,
    text: String,
}

#[derive(Clone)]
struct Draft {
    text: String,
    at: i64,
    generation: u64,
}

#[derive(Default)]
struct State {
    items: HashMap<String, BrowserItem>,
    pins: HashSet<String>,
    locks: HashSet<String>,
    texts: HashMap<String, Text>,
    drafts: HashMap<String, Draft>,
    loading: HashSet<String>,
    rows: Vec<NoteRow>,
    generation: u64,
}

#[derive(Default)]
struct ReloadState {
    running: bool,
    again: bool,
}

pub struct Notes {
    vault: Arc<VaultApp>,
    dir: PathBuf,
    state: Mutex<State>,
    reload: Mutex<ReloadState>,
    changed: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
    subs: Mutex<Vec<Subscription>>,
    saving: tokio::sync::Mutex<()>,
}

fn folder() -> Vec<String> {
    vec![NOTES_FOLDER.into()]
}

fn pins_folder() -> Vec<String> {
    vec![NOTES_FOLDER.into(), PINS_FOLDER.into()]
}

fn locks_folder() -> Vec<String> {
    vec![NOTES_FOLDER.into(), LOCKS_FOLDER.into()]
}

fn file_name(id: &str) -> String {
    format!("{id}.txt")
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn mtime_ms(path: &std::path::Path) -> Option<i64> {
    let m = std::fs::metadata(path).ok()?.modified().ok()?;
    m.duration_since(UNIX_EPOCH).ok().map(|d| d.as_millis() as i64)
}

fn write_at(path: &std::path::Path, text: &str, at: i64) -> std::io::Result<()> {
    std::fs::write(path, text)?;
    let file = std::fs::File::options().write(true).open(path)?;
    file.set_modified(UNIX_EPOCH + Duration::from_millis(at.max(0) as u64))
}

fn clip(line: &str) -> String {
    match line.char_indices().nth(TITLE_CHARS) {
        Some((i, _)) => line[..i].to_string(),
        None => line.to_string(),
    }
}

/// The title and preview lines of `text`.
pub fn summary(text: &str) -> (Option<String>, Option<String>) {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    (lines.next().map(clip), lines.next().map(clip))
}

impl State {
    fn rebuild(&mut self) {
        let ids: HashSet<&String> = self.items.keys().chain(self.drafts.keys()).collect();
        let mut rows: Vec<NoteRow> = ids
            .into_iter()
            .map(|id| {
                let draft = self.drafts.get(id);
                let saved = self.texts.get(id);
                let text = draft.map(|d| d.text.as_str()).or(saved.map(|t| t.text.as_str()));
                let (title, preview) = text.map(summary).unwrap_or((None, None));
                let locked = self.locks.contains(id);
                let preview = preview.filter(|_| !locked);
                let modified = draft.map(|d| d.at).or(self.items.get(id).and_then(|i| i.modified)).or(saved.map(|t| t.modified)).unwrap_or(0);
                NoteRow { id: id.clone(), title, preview, modified, pinned: self.pins.contains(id), locked, loading: text.is_none() }
            })
            .collect();
        rows.sort_by(|a, b| b.pinned.cmp(&a.pinned).then(b.modified.cmp(&a.modified)).then(a.id.cmp(&b.id)));
        self.rows = rows;
    }

    /// Notes whose text this device does not have for the version listed.
    fn stale(&self) -> Vec<(String, BrowserItem)> {
        self.items
            .iter()
            .filter(|(id, item)| !self.drafts.contains_key(*id) && !self.loading.contains(*id) && item.hash.is_some())
            .filter(|(id, item)| self.texts.get(*id).is_none_or(|t| item.modified.is_some_and(|m| m > t.modified)))
            .map(|(id, item)| (id.clone(), item.clone()))
            .collect()
    }
}

impl Notes {
    /// Follows `.notes` from now on; the local copies live in `<vault dir>/notes`.
    pub fn open(vault: Arc<VaultApp>) -> Arc<Notes> {
        let dir = vault.session.dir.join("notes");
        let notes = Arc::new(Notes {
            vault,
            dir,
            state: Mutex::new(State::default()),
            reload: Mutex::new(ReloadState::default()),
            changed: Mutex::new(None),
            subs: Mutex::new(Vec::new()),
            saving: tokio::sync::Mutex::new(()),
        });
        let mut deps = DirListing { root: "vault".into(), path: folder() }.deps();
        deps.extend(DirListing { root: "vault".into(), path: pins_folder() }.deps());
        deps.extend(DirListing { root: "vault".into(), path: locks_folder() }.deps());
        let weak = Arc::downgrade(&notes);
        let sub = notes.vault.store.subscribe(deps, move || {
            if let Some(notes) = weak.upgrade() {
                notes.kick();
            }
        });
        notes.subs.lock().unwrap().push(sub);
        notes.kick();
        notes
    }

    /// `changed` is called, on a worker thread, whenever [`rows`](Self::rows) may differ.
    pub fn watch(&self, changed: impl Fn() + Send + Sync + 'static) {
        *self.changed.lock().unwrap() = Some(Box::new(changed));
    }

    pub fn unwatch(&self) {
        self.changed.lock().unwrap().take();
    }

    fn notify(&self) {
        if let Some(changed) = self.changed.lock().unwrap().as_ref() {
            changed();
        }
    }

    pub fn rows(&self) -> Vec<NoteRow> {
        self.state.lock().unwrap().rows.clone()
    }

    fn kick(self: &Arc<Self>) {
        {
            let mut r = self.reload.lock().unwrap();
            if r.running {
                r.again = true;
                return;
            }
            r.running = true;
        }
        let notes = self.clone();
        runtime().spawn(async move {
            loop {
                if let Err(e) = notes.reload_once().await {
                    log::warn!("reading notes failed: {e}");
                }
                let mut r = notes.reload.lock().unwrap();
                if r.again {
                    r.again = false;
                    continue;
                }
                r.running = false;
                break;
            }
        });
    }

    pub async fn reload_once(self: &Arc<Self>) -> Result<()> {
        let cx = &self.vault.cx;
        let files = items_of(&DirListing { root: "vault".into(), path: folder() }.run(cx).await?);
        let pins = items_of(&DirListing { root: "vault".into(), path: pins_folder() }.run(cx).await?);
        let locks = items_of(&DirListing { root: "vault".into(), path: locks_folder() }.run(cx).await?);
        let stale = {
            let mut s = self.state.lock().unwrap();
            s.items = files.into_iter().filter(|i| !i.is_dir).filter_map(|i| Some((i.name.strip_suffix(".txt")?.to_string(), i))).collect();
            s.pins = pins.into_iter().filter(|i| i.is_dir).map(|i| i.name).collect();
            s.locks = locks.into_iter().filter(|i| i.is_dir).map(|i| i.name).collect();
            s.rebuild();
            let stale = s.stale();
            s.loading.extend(stale.iter().map(|(id, _)| id.clone()));
            stale
        };
        self.notify();
        if !stale.is_empty() {
            let weak = Arc::downgrade(self);
            tokio::task::spawn_blocking(move || load(weak, stale));
        }
        Ok(())
    }

    /// The note's text as saved on this device or, failing that, from the vault. Blocks on the
    /// network when this device has never read it: call off the UI thread.
    pub fn read(&self, id: &str, item: &BrowserItem) -> Result<String> {
        let local = self.dir.join(file_name(id));
        if mtime_ms(&local).is_some_and(|m| m >= item.modified.unwrap_or(0)) {
            if let Ok(text) = std::fs::read_to_string(&local) {
                return Ok(text);
            }
        }
        let fetched = item.hash.as_deref().ok_or_else(|| Error::NotUploaded("the note is not uploaded yet".into())).and_then(|hash| {
            let path = self.vault.previews.prepare_preview(hash, &item.name, &PrepareOptions::default()).map_err(|e| Error::Io(e.to_string()))?;
            std::fs::read(&path).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| Error::Io(e.to_string()))
        });
        match fetched {
            Ok(text) => {
                let _ = std::fs::create_dir_all(&self.dir);
                let _ = write_at(&local, &text, item.modified.unwrap_or_else(now_ms));
                Ok(text)
            }
            Err(e) => std::fs::read_to_string(&local).map_err(|_| e),
        }
    }

    /// What the editor opens with: the unsaved draft, else the note's text. Blocks like
    /// [`read`](Self::read).
    pub fn text(&self, id: &str) -> Result<String> {
        let item = {
            let s = self.state.lock().unwrap();
            if let Some(d) = s.drafts.get(id) {
                return Ok(d.text.clone());
            }
            let item = s.items.get(id).cloned();
            if let Some(t) = s.texts.get(id).filter(|t| item.as_ref().is_none_or(|i| i.modified.is_none_or(|m| m <= t.modified))) {
                return Ok(t.text.clone());
            }
            item
        };
        let Some(item) = item else { return Ok(String::new()) };
        let text = self.read(id, &item)?;
        let mut s = self.state.lock().unwrap();
        s.texts.insert(id.to_string(), Text { modified: item.modified.unwrap_or(0), text: text.clone() });
        s.rebuild();
        Ok(text)
    }

    /// A new empty note, shown at once; saved once it has text.
    pub fn create(&self) -> String {
        let id = random_id();
        {
            let mut s = self.state.lock().unwrap();
            s.generation += 1;
            let generation = s.generation;
            s.drafts.insert(id.clone(), Draft { text: String::new(), at: now_ms(), generation });
            s.rebuild();
        }
        self.notify();
        id
    }

    /// The editor's text after a change: the list shows it at once, and it is saved after
    /// [`SAVE_AFTER`] without another change.
    pub fn edit(self: &Arc<Self>, id: &str, text: String) {
        let generation = {
            let mut s = self.state.lock().unwrap();
            if s.drafts.get(id).is_some_and(|d| d.text == text) {
                return;
            }
            if s.drafts.get(id).is_none() && s.texts.get(id).is_some_and(|t| t.text == text) {
                return;
            }
            s.generation += 1;
            let generation = s.generation;
            s.drafts.insert(id.to_string(), Draft { text, at: now_ms(), generation });
            generation
        };
        let weak = Arc::downgrade(self);
        let id = id.to_string();
        runtime().spawn(async move {
            if let Some(notes) = weak.upgrade() {
                notes.state.lock().unwrap().rebuild();
                notes.notify();
            }
            tokio::time::sleep(SAVE_AFTER).await;
            let Some(notes) = weak.upgrade() else { return };
            if notes.state.lock().unwrap().drafts.get(&id).is_some_and(|d| d.generation == generation) {
                if let Err(e) = notes.save(&id, false).await {
                    log::warn!("saving note {id} failed: {e}");
                }
            }
        });
    }

    /// Saves the note's draft now (leaving the note, closing, going to the background). A note
    /// left empty is deleted.
    pub async fn flush(self: &Arc<Self>, id: &str) -> Result<()> {
        self.save(id, true).await
    }

    pub async fn flush_all(self: &Arc<Self>) -> Result<()> {
        let ids: Vec<String> = self.state.lock().unwrap().drafts.keys().cloned().collect();
        for id in ids {
            self.save(&id, true).await?;
        }
        Ok(())
    }

    async fn save(self: &Arc<Self>, id: &str, leaving: bool) -> Result<()> {
        let _saving = self.saving.lock().await;
        let Some(draft) = self.state.lock().unwrap().drafts.get(id).cloned() else { return Ok(()) };
        if draft.text.trim().is_empty() {
            if leaving {
                self.delete_now(id)?;
            }
            return Ok(());
        }
        let io = |e: std::io::Error| Error::Io(e.to_string());
        let staging = self.dir.join("upload");
        std::fs::create_dir_all(&staging).map_err(io)?;
        write_at(&self.dir.join(file_name(id)), &draft.text, draft.at).map_err(io)?;
        let source = staging.join(format!("{}.txt", random_id()));
        write_at(&source, &draft.text, draft.at).map_err(io)?;
        let upload = UploadRequest { parent_path: folder(), name: file_name(id), local_source_path: source.to_string_lossy().into_owned() };
        let failed = self.vault.add_uploads(&[upload], UploadOptions { consume_sources: true, ..Default::default() }, None).await?;
        if let Some(reason) = failed.first() {
            return Err(Error::Io(reason.clone()));
        }
        {
            let mut s = self.state.lock().unwrap();
            s.texts.insert(id.to_string(), Text { modified: draft.at, text: draft.text.clone() });
            if s.drafts.get(id).is_some_and(|d| d.generation == draft.generation) {
                s.drafts.remove(id);
            }
            s.rebuild();
        }
        self.notify();
        Ok(())
    }

    pub fn set_pinned(&self, id: &str, pinned: bool) -> Result<()> {
        if pinned {
            self.vault.create_folder(&pins_folder(), id)
        } else {
            self.vault.delete_items(&pins_folder(), &[id.to_string()])
        }
    }

    pub fn set_locked(&self, id: &str, locked: bool) -> Result<()> {
        if locked {
            self.vault.create_folder(&locks_folder(), id)
        } else {
            self.vault.delete_items(&locks_folder(), &[id.to_string()])
        }
    }

    /// Deletes the note, its pin and its lock as one change (it stays in History and Lost & found).
    /// Waits for a save in flight, so it cannot bring the note back: call off the runtime.
    pub fn delete(&self, id: &str) -> Result<()> {
        let _saving = self.saving.blocking_lock();
        self.delete_now(id)
    }

    fn delete_now(&self, id: &str) -> Result<()> {
        let (saved, pinned, locked) = {
            let mut s = self.state.lock().unwrap();
            s.drafts.remove(id);
            let found = (s.items.contains_key(id), s.pins.contains(id), s.locks.contains(id));
            s.items.remove(id);
            s.texts.remove(id);
            s.rebuild();
            found
        };
        self.notify();
        let _ = std::fs::remove_file(self.dir.join(file_name(id)));
        let mut groups = Vec::new();
        if saved {
            groups.push((folder(), vec![file_name(id)]));
        }
        if pinned {
            groups.push((pins_folder(), vec![id.to_string()]));
        }
        if locked {
            groups.push((locks_folder(), vec![id.to_string()]));
        }
        if groups.is_empty() {
            return Ok(());
        }
        self.vault.delete_across(&groups, &[]).map(|_| ())
    }
}

fn load(notes: Weak<Notes>, stale: Vec<(String, BrowserItem)>) {
    for (id, item) in stale {
        let Some(notes) = notes.upgrade() else { return };
        let text = notes.read(&id, &item);
        {
            let mut s = notes.state.lock().unwrap();
            s.loading.remove(&id);
            match text {
                Ok(text) => {
                    s.texts.insert(id.clone(), Text { modified: item.modified.unwrap_or(0), text });
                }
                Err(e) => log::warn!("reading note {id} failed: {e}"),
            }
            s.rebuild();
        }
        notes.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locked_note_lists_its_title_but_not_its_preview() {
        let mut s = State::default();
        for id in ["a", "b"] {
            s.drafts.insert(id.into(), Draft { text: "Title\nsecret".into(), at: 1, generation: 0 });
        }
        s.locks.insert("a".into());
        s.rebuild();
        let a = s.rows.iter().find(|r| r.id == "a").unwrap();
        let b = s.rows.iter().find(|r| r.id == "b").unwrap();
        assert_eq!((a.title.as_deref(), a.preview.as_deref(), a.locked), (Some("Title"), None, true));
        assert_eq!((b.preview.as_deref(), b.locked), (Some("secret"), false));
    }

    #[test]
    fn the_title_is_the_first_line_with_text_and_the_preview_the_next() {
        assert_eq!(summary("\n  Groceries \n\nmilk\neggs"), (Some("Groceries".into()), Some("milk".into())));
        assert_eq!(summary(" \n"), (None, None));
    }
}
