//! Keep's notes: plain text in the vault's `.notes` folder, pinned first, then newest first.
//! Everything that blocks (reading a note from the vault, saving) must be called off the UI thread.

use std::sync::Arc;

use bunkerli_core::blobs::runtime;
use bunkerli_keep::notes::{NoteRow, Notes};

use bunkerli_api::{failed, ApiError, LibraryListener};

use crate::keep::KeepApp;

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct NoteRowInfo {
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

fn row_info(r: NoteRow) -> NoteRowInfo {
    NoteRowInfo { id: r.id, title: r.title, preview: r.preview, modified: r.modified, pinned: r.pinned, locked: r.locked, loading: r.loading }
}

impl KeepApp {
    fn notes(&self) -> &Arc<Notes> {
        self.notes.get_or_init(|| {
            let notes = Notes::open(self.vault().clone());
            if let Err(e) = runtime().block_on(notes.reload_once()) {
                log::warn!("reading notes failed: {e}");
            }
            notes
        })
    }
}

#[uniffi::export]
impl KeepApp {
    /// Every note, pinned first, then the most recently changed first.
    pub async fn note_rows(self: Arc<Self>) -> Vec<NoteRowInfo> {
        bunkerli_api::blocking(move || {
            self.notes().rows().into_iter().map(row_info).collect()
        })
        .await
    }

    /// Calls `listener` whenever `note_rows` may differ.
    pub async fn watch_notes(self: Arc<Self>, listener: Arc<dyn LibraryListener>) {
        bunkerli_api::blocking(move || {
            self.notes().watch(move || listener.changed());
        })
        .await
    }

    pub fn unwatch_notes(&self) {
        self.notes().unwatch();
    }

    /// The text the editor opens with (its unsaved draft, else the note). Reads from the vault the
    /// first time this device sees a version.
    pub async fn note_text(self: Arc<Self>, id: String) -> Result<String, ApiError> {
        bunkerli_api::blocking(move || {
            self.notes().text(&id).map_err(failed)
        })
        .await
    }

    /// A new empty note at the top of the list; returns its id. Saved once it has text.
    pub async fn new_note(self: Arc<Self>) -> String {
        bunkerli_api::blocking(move || {
            self.notes().create()
        })
        .await
    }

    /// The editor's text after a change: listed at once, saved after a pause in typing.
    pub fn edit_note(&self, id: String, text: String) {
        self.notes().edit(&id, text);
    }

    /// Saves the note's draft now (leaving it); an empty note is deleted.
    pub async fn flush_note(self: Arc<Self>, id: String) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            let notes = self.notes().clone();
            runtime().block_on(async move { notes.flush(&id).await }).map_err(failed)
        })
        .await
    }

    /// Saves every draft now (closing, going to the background).
    pub async fn flush_notes(self: Arc<Self>) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            let notes = self.notes().clone();
            runtime().block_on(async move { notes.flush_all().await }).map_err(failed)
        })
        .await
    }

    pub async fn set_note_pinned(self: Arc<Self>, id: String, pinned: bool) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            self.notes().set_pinned(&id, pinned).map_err(failed)
        })
        .await
    }

    pub async fn set_note_locked(self: Arc<Self>, id: String, locked: bool) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            self.notes().set_locked(&id, locked).map_err(failed)
        })
        .await
    }

    /// Deletes the note (it stays in History and Lost & found).
    pub async fn delete_note(self: Arc<Self>, id: String) -> Result<(), ApiError> {
        bunkerli_api::blocking(move || {
            self.notes().delete(&id).map_err(failed)
        })
        .await
    }
}
