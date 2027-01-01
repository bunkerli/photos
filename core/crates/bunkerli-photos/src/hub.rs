//! The libraries of the open vault and the one on screen (`library_hub.dart`). The default library
//! always exists; the others are the folders of `Libraries/`. Libraries already visited keep their
//! loaded photos, but only the current one watches for changes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use bunkerli_store::{Dep, Result, Subscription};

use super::albums::AlbumEditor;
use super::duplicate_check::discover_libraries;
use super::editor::PhotoEditor;
use super::importer::{FaceImportHook, LibraryImporter, SemanticImportHook};
use super::library::{PhotoLibrary, futures_block};
use super::media::PhotoMedia;
use super::model::*;
use super::original_names::OriginalNames;
use super::sidecars::PhotoSidecars;
use super::{LIBRARIES_FOLDER, PHOTOS_FOLDER};
use bunkerli_app::synced_settings::{SYNCED_SETTINGS_FOLDER, SyncedSettings};
use bunkerli_app::vault::VaultApp;

/// One library with everything that works on it.
pub struct Domain {
    pub library: Arc<PhotoLibrary>,
    pub media: Arc<PhotoMedia>,
    pub sidecars: Arc<PhotoSidecars>,
    pub importer: Arc<LibraryImporter>,
    pub editor: Arc<PhotoEditor>,
    pub albums: Arc<AlbumEditor>,
    pub names: Arc<OriginalNames>,
    /// Set by the first caller that wires the domain to its app (`bunkerli-api`'s `PhotosApp`), so
    /// reads after that skip it.
    pub wired: std::sync::atomic::AtomicBool,
}

impl Domain {
    pub fn new(app: &Arc<VaultApp>, lib: LibraryRef, faces: Option<Arc<dyn FaceImportHook>>, semantic: Option<Arc<dyn SemanticImportHook>>) -> Arc<Domain> {
        let library = PhotoLibrary::new(app.clone(), lib);
        let media = PhotoMedia::new(library.clone());
        let sidecars = Arc::new(PhotoSidecars::new(library.clone()));
        let mut importer = LibraryImporter::new(library.clone());
        importer.faces = faces;
        importer.semantic = semantic;
        let importer = Arc::new(importer);
        let editor = Arc::new(PhotoEditor::new(library.clone(), sidecars.clone(), importer.clone(), media.clone()));
        let albums = Arc::new(AlbumEditor::new(library.clone(), editor.clone()));
        let names = OriginalNames::new(sidecars.clone());
        Arc::new(Domain { library, media, sidecars, importer, editor, albums, names, wired: Default::default() })
    }
}

struct HubState {
    libraries: Vec<LibraryRef>,
    current: LibraryRef,
    visited: HashMap<String, Arc<Domain>>,
    ensured_defaults: bool,
    /// Libraries made here whose folder a discover has not found yet: their creation may still be
    /// on its way to the local head.
    created: Vec<String>,
}

pub struct LibraryHub {
    app: Arc<VaultApp>,
    state: Mutex<HubState>,
    faces: Option<Arc<dyn FaceImportHook>>,
    semantic: Option<Arc<dyn SemanticImportHook>>,
}

impl LibraryHub {
    pub fn new(app: Arc<VaultApp>, faces: Option<Arc<dyn FaceImportHook>>, semantic: Option<Arc<dyn SemanticImportHook>>) -> Arc<LibraryHub> {
        let main = LibraryRef::main();
        let mut visited = HashMap::new();
        visited.insert(main.id.clone(), Domain::new(&app, main.clone(), faces.clone(), semantic.clone()));
        let libraries = vec![main.clone(), LibraryRef::named(DEFAULT_ARCHIVED_LIBRARY_NAME), LibraryRef::named(DEFAULT_HIDDEN_LIBRARY_NAME)];
        Arc::new(LibraryHub { app, state: Mutex::new(HubState { libraries, current: main, visited, ensured_defaults: false, created: Vec::new() }), faces, semantic })
    }

    pub fn libraries(&self) -> Vec<LibraryRef> {
        self.state.lock().unwrap().libraries.clone()
    }

    pub fn current_ref(&self) -> LibraryRef {
        self.state.lock().unwrap().current.clone()
    }

    pub fn current(&self) -> Arc<Domain> {
        let s = self.state.lock().unwrap();
        s.visited[&s.current.id].clone()
    }

    /// The main library, whichever one is open.
    pub fn main(&self) -> Arc<Domain> {
        self.state.lock().unwrap().visited[&LibraryRef::main().id].clone()
    }

    pub fn domain_of(&self, lib: &LibraryRef) -> Arc<Domain> {
        let mut s = self.state.lock().unwrap();
        s.visited.entry(lib.id.clone()).or_insert_with(|| Domain::new(&self.app, lib.clone(), self.faces.clone(), self.semantic.clone())).clone()
    }

    /// The libraries as navigation lists them: the others, then Archive and Hidden.
    pub fn navigation_order(&self, wants_hidden: bool) -> Vec<LibraryRef> {
        let libs = self.libraries();
        let mut out: Vec<LibraryRef> = libs.iter().filter(|r| !r.is_side()).cloned().collect();
        let mut sides = vec![DEFAULT_ARCHIVED_LIBRARY_NAME];
        if wants_hidden {
            sides.push(DEFAULT_HIDDEN_LIBRARY_NAME);
        }
        for name in sides {
            out.extend(libs.iter().filter(|l| l.name == name).cloned());
        }
        out
    }

    /// Reads `Photos/Libraries/` and updates the list. Archived and Hidden always exist: the first
    /// listing that lacks either creates it, and they are listed from the start, before any listing
    /// or sync. Returns whether the list changed.
    pub fn discover(&self) -> Result<bool> {
        let found = self.with_created(futures_block(discover_libraries(&self.app))?);
        let next = self.with_defaults(found)?;
        let mut s = self.state.lock().unwrap();
        if s.libraries.iter().map(|r| &r.id).eq(next.iter().map(|r| &r.id)) {
            return Ok(false);
        }
        s.libraries = next.clone();
        if !s.libraries.contains(&s.current) {
            let main = LibraryRef::main();
            s.current = main;
        }
        let current = s.current.id.clone();
        s.visited.retain(|id, d| {
            if *id == current || next.iter().any(|r| r.id == *id) {
                true
            } else {
                d.library.dispose();
                d.media.dispose();
                false
            }
        });
        Ok(true)
    }

    /// Reads the libraries and the settings shared between the devices again when their folders
    /// change, once for however many changes come while the last read runs, and calls `changed`
    /// when either did.
    pub fn watch_lists(self: &Arc<Self>, synced: Arc<SyncedSettings>, changed: impl Fn() + Send + Sync + 'static) -> Subscription {
        let folder = |path: &[&str]| Dep::Tree { root: "vault".into(), path: path.iter().map(|p| p.to_string()).collect() };
        let deps = vec![folder(&[PHOTOS_FOLDER, LIBRARIES_FOLDER]), folder(&[SYNCED_SETTINGS_FOLDER])];
        let (hub, synced, changed) = (Arc::downgrade(self), Arc::downgrade(&synced), Arc::new(changed));
        let (touched, mut heard) = tokio::sync::mpsc::channel::<()>(1);
        bunkerli_core::blobs::runtime().spawn(async move {
            while heard.recv().await.is_some() {
                let (hub, synced, changed) = (hub.clone(), synced.clone(), changed.clone());
                let _ = tokio::task::spawn_blocking(move || {
                    let (Some(hub), Some(synced)) = (hub.upgrade(), synced.upgrade()) else { return };
                    let before = synced.settings.value();
                    if let Err(e) = synced.refresh() {
                        log::warn!("could not read the shared settings: {e}");
                    }
                    let libraries = hub.discover().unwrap_or_else(|e| {
                        log::warn!("could not list the libraries: {e}");
                        false
                    });
                    if libraries || synced.settings.value() != before {
                        changed();
                    }
                })
                .await;
            }
        });
        self.app.store.subscribe(deps, move || {
            let _ = touched.try_send(());
        })
    }

    fn with_created(&self, mut found: Vec<LibraryRef>) -> Vec<LibraryRef> {
        let mut s = self.state.lock().unwrap();
        s.created.retain(|name| !found.iter().any(|l| l.name == *name));
        if !s.created.is_empty() {
            found.extend(s.created.iter().map(|n| LibraryRef::named(n)));
            found[1..].sort_by(|a, b| compare_names(&a.name.to_lowercase(), &b.name.to_lowercase()));
        }
        found
    }

    fn with_defaults(&self, found: Vec<LibraryRef>) -> Result<Vec<LibraryRef>> {
        let ensured = self.state.lock().unwrap().ensured_defaults;
        let missing: Vec<&str> = [DEFAULT_ARCHIVED_LIBRARY_NAME, DEFAULT_HIDDEN_LIBRARY_NAME].into_iter().filter(|n| !found.iter().any(|l| l.name == *n)).collect();
        if missing.is_empty() {
            self.state.lock().unwrap().ensured_defaults = true;
            return Ok(found);
        }
        if !ensured {
            for name in &missing {
                self.app.create_folder(&[PHOTOS_FOLDER.to_string(), LIBRARIES_FOLDER.to_string()], name)?;
            }
            self.state.lock().unwrap().ensured_defaults = true;
        }
        let mut all = found;
        all.extend(missing.iter().map(|n| LibraryRef::named(n)));
        let first = all.remove(0);
        all.sort_by(|a, b| compare_names(&a.name.to_lowercase(), &b.name.to_lowercase()));
        all.insert(0, first);
        Ok(all)
    }

    /// Switches to `lib`. The library that was on screen keeps what it loaded.
    pub fn select(&self, lib: &LibraryRef) -> Arc<Domain> {
        {
            let mut s = self.state.lock().unwrap();
            if s.current == *lib {
                return s.visited[&lib.id].clone();
            }
            s.current = lib.clone();
        }
        self.domain_of(lib)
    }

    /// Makes a new, empty library and switches to it. Returns an error message, or none.
    pub fn create(&self, name: &str) -> Result<Option<String>> {
        let clean = name.trim();
        if clean.is_empty() {
            return Ok(Some("Give the library a name.".into()));
        }
        if clean.contains('/') || clean.starts_with('.') {
            return Ok(Some("A library name can't contain \"/\" or start with a dot.".into()));
        }
        if self.libraries().iter().any(|l| l.name.to_lowercase() == clean.to_lowercase()) {
            return Ok(Some(format!("There is already a library called \"{clean}\".")));
        }
        self.app.create_folder(&[PHOTOS_FOLDER.to_string(), LIBRARIES_FOLDER.to_string()], clean)?;
        let lib = LibraryRef::named(clean);
        {
            let mut s = self.state.lock().unwrap();
            s.libraries.push(lib.clone());
            s.created.push(clean.to_string());
        }
        self.select(&lib);
        Ok(None)
    }
}
