//! Gets what a library's photos look like and plays (`photo_media.dart`): grid thumbnails (with
//! their load gates and a memory of the last one drawn), originals for the viewer and for sharing,
//! and the clips of live photos. The library keeps the photos themselves; everything fetched for
//! them is here.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bunkerli_core::network::Priority;
use bunkerli_core::vault::Op;
use bunkerli_store::{Error, Result};

use super::clip_stream::{ClipServer, ClipSession, ClipSource};
use super::library::PhotoLibrary;
use super::model::*;
use bunkerli_app::gate::{LifoGate, LoadPriority, RankedGate, RowGate, TileWait};
use bunkerli_app::previews::PrepareOptions;

/// A thumbnail on this device, to draw for a photo tile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhotoImage {
    pub path: String,
}

/// Answers whether the grid asking is being scrolled fast.
pub type FastCheck = Arc<dyn Fn() -> bool + Send + Sync>;

/// Where a tile request stands when it comes back.
#[derive(Debug, PartialEq, Eq)]
pub enum TileOutcome {
    Image(PhotoImage),
    /// Nothing could be had right now (no thumbnail record, a failed fetch, cancelled).
    Missing,
    /// Left alone while the grid is scrolled fast: ask again once the scroll settles.
    Deferred,
    /// In the Hidden library now, asked for from another: the tile keeps its placeholder.
    Withheld,
}

pub struct PhotoMedia {
    pub library: Arc<PhotoLibrary>,
    thumb_gate: RankedGate,
    row_gate: RowGate,
    viewer_gate: LifoGate,
    manifest_gate: LifoGate,
    manifests_asked: Mutex<(HashSet<String>, VecDeque<String>)>,
    neighbour_holds: Mutex<usize>,
    neighbours_may_load: tokio::sync::Notify,
    /// Whether the grid is scrolled fast (`ScrollForecast.isFast`).
    pub is_fast: Mutex<Arc<dyn Fn() -> bool + Send + Sync>>,
    clip_server: ClipServer,
    clips: Mutex<HashMap<String, Arc<ClipSession>>>,
    hidden: Mutex<Option<(Vec<(String, Option<String>)>, Arc<HashSet<String>>)>>,
}

impl PhotoMedia {
    pub fn new(library: Arc<PhotoLibrary>) -> Arc<PhotoMedia> {
        Arc::new(PhotoMedia {
            library,
            thumb_gate: RankedGate::new(48),
            row_gate: RowGate::new(),
            viewer_gate: LifoGate::new(2),
            manifest_gate: LifoGate::new(4),
            manifests_asked: Mutex::new((HashSet::new(), VecDeque::new())),
            neighbour_holds: Mutex::new(0),
            neighbours_may_load: tokio::sync::Notify::new(),
            is_fast: Mutex::new(Arc::new(|| false)),
            clip_server: ClipServer::default(),
            clips: Mutex::new(HashMap::new()),
            hidden: Mutex::new(None),
        })
    }

    fn previews(&self) -> &bunkerli_app::previews::Previews {
        &self.library.app.previews
    }

    /// The content hashes that say which photo `photo` is: its original's and its thumbnail's.
    fn content_hashes(photo: &Photo) -> Vec<&str> {
        [photo.hash(), photo.thumb.as_ref().and_then(|t| t.hash.as_deref())].into_iter().flatten().collect()
    }

    /// Whether `photo` is kept from this library's screens: its content is in the Hidden library
    /// now and this is another library (an album copy, say). Every load a screen asks for checks
    /// this; jobs reading originals (thumbnail repair) go to [Self::original_file] directly.
    /// What is in Hidden is read from the projections, never the tree, so no tile waits on the network.
    fn withheld(&self, photo: &Photo) -> bool {
        if self.library.lib.is_hidden() {
            return false;
        }
        let hashes = Self::content_hashes(photo);
        if hashes.is_empty() {
            return false;
        }
        match self.hidden_hashes() {
            Ok(hidden) => hashes.iter().any(|h| hidden.contains(*h)),
            Err(e) => {
                log::warn!("{}: could not read what is in Hidden, so it is not shown: {e}", photo.name());
                true
            }
        }
    }

    fn hidden_hashes(&self) -> Result<Arc<HashSet<String>>> {
        self.library.app.store.read(|db| {
            let at = super::projections::hidden_hashes_position(db)?;
            if let Some((_, hashes)) = self.hidden.lock().unwrap().as_ref().filter(|(seen, _)| *seen == at) {
                return Ok(hashes.clone());
            }
            let hashes = Arc::new(super::projections::hidden_hashes(db)?);
            *self.hidden.lock().unwrap() = Some((at, hashes.clone()));
            Ok(hashes)
        })
    }

    /// Where `photo`'s thumbnail is on this device (still waiting to upload, or fetched before), or
    /// none if it is not: never asks the network. For loading ahead of a fast scroll.
    pub fn cached_thumbnail(&self, photo: &Photo) -> Option<String> {
        if self.withheld(photo) {
            return None;
        }
        let thumb = photo.thumb.as_ref()?;
        let hash = thumb.hash.as_ref()?;
        let path = self.previews().preview_path_for(hash, &thumb.name, false);
        self.previews().preview_cached(&path).then(|| path.to_string_lossy().into_owned())
    }

    /// What to draw for `photo`'s tile, cheapest source first: a thumbnail still waiting to upload
    /// (already on this device), then the synced thumbnail. Never the original: a photo with no
    /// thumbnail record keeps its placeholder.
    ///
    /// A tile asked for at low priority waits by `wait`: ranked against the others (`RankedGate`,
    /// background traffic), or, for a grid's tile, one row at a time on each side of the viewport
    /// (`RowGate`, medium traffic, ahead of background work). A thumbnail that is already on this device is returned at once, without
    /// queueing behind fetches. With `defer_when_fast`, one that is not is left alone while the grid
    /// is scrolled fast, whether the request has yet to queue or is queued and comes up for its turn.
    pub async fn tile_image(
        self: &Arc<Self>,
        photo: Arc<Photo>,
        priority: LoadPriority,
        wait: Option<TileWait>,
        cancel: Option<Arc<Op>>,
        defer_when_fast: Option<FastCheck>,
        browse: bool,
    ) -> TileOutcome {
        if self.withheld(&photo) {
            return TileOutcome::Withheld;
        }
        self.load_tile_image(&photo, priority, wait, cancel, defer_when_fast, browse).await
    }

    async fn load_tile_image(
        self: &Arc<Self>,
        photo: &Photo,
        priority: LoadPriority,
        wait: Option<TileWait>,
        cancel: Option<Arc<Op>>,
        defer_when_fast: Option<FastCheck>,
        browse: bool,
    ) -> TileOutcome {
        let Some(thumb) = photo.thumb.clone() else { return TileOutcome::Missing };
        let Some(hash) = thumb.hash.clone() else { return TileOutcome::Missing };
        let timeline_copy = self.previews().preview_path_for(&hash, &thumb.name, false);
        if browse && self.previews().preview_cached(&timeline_copy) {
            return TileOutcome::Image(PhotoImage { path: timeline_copy.to_string_lossy().into_owned() });
        }
        let on_device = if browse { self.previews().preview_path_for(&hash, &thumb.name, true) } else { timeline_copy };
        if self.previews().preview_cached(&on_device) {
            return TileOutcome::Image(PhotoImage { path: on_device.to_string_lossy().into_owned() });
        }
        let fast = |check: &Option<FastCheck>| check.as_ref().is_some_and(|f| f());
        if fast(&defer_when_fast) {
            return TileOutcome::Deferred;
        }
        let me = self.clone();
        let name = thumb.name.clone();
        let fetch_cancel = cancel.clone();
        let network = match (priority, &wait) {
            (LoadPriority::High, _) => Priority::High,
            (LoadPriority::Low, Some(TileWait::Rows(_))) => Priority::Medium,
            (LoadPriority::Low, _) => Priority::Low,
        };
        let fetch = move || {
            let me = me.clone();
            let defer_when_fast = defer_when_fast.clone();
            let (hash, name, cancel) = (hash.clone(), name.clone(), fetch_cancel.clone());
            async move {
                if fast(&defer_when_fast) {
                    return Err(Error::Busy("deferred".into()));
                }
                let m = me.clone();
                tokio::task::spawn_blocking(move || {
                    m.library.app.previews.prepare_preview(
                        &hash,
                        &name,
                        &PrepareOptions {
                            cancel,
                            small: true,
                            browse,
                            priority: Some(network),
                        },
                    )
                })
                .await
                .unwrap_or_else(|e| Err(Error::Io(e.to_string())))
            }
        };
        let result = match (priority, wait) {
            (LoadPriority::High, _) => Some(fetch().await),
            (LoadPriority::Low, Some(TileWait::Rows(place))) => self.row_gate.run(fetch, place, cancel).await,
            (LoadPriority::Low, Some(TileWait::Ranked(rank))) => self.thumb_gate.run(fetch, rank, cancel).await,
            (LoadPriority::Low, None) => self.thumb_gate.run(fetch, Arc::new(|| 1e6), cancel).await,
        };
        match result {
            None => TileOutcome::Missing,
            Some(Ok(path)) => TileOutcome::Image(PhotoImage { path: path.to_string_lossy().into_owned() }),
            Some(Err(Error::Busy(m))) if m == "deferred" => TileOutcome::Deferred,
            Some(Err(Error::Cancelled)) => TileOutcome::Missing,
            Some(Err(e)) => {
                log::warn!("tile load failed: {e}");
                TileOutcome::Missing
            }
        }
    }

    /// The hash of `photo`'s original: its own once listed, else that of the same item as it is
    /// listed now. A page of the viewer holds the photo it was opened with, which can predate the
    /// upload.
    fn hash_of(&self, photo: &Photo) -> Option<String> {
        if let Some(own) = photo.hash() {
            return Some(own.to_string());
        }
        let id = photo.original.id.as_ref()?;
        self.library.view().photos.iter().find(|o| o.original.id.as_ref() == Some(id)).and_then(|o| o.hash().map(String::from))
    }

    /// Whether `original_file` would answer without downloading anything.
    pub fn has_original_locally(&self, photo: &Photo) -> bool {
        self.hash_of(photo).is_some_and(|h| self.previews().preview_cached(&self.previews().preview_path_for(&h, photo.name(), false)))
    }

    /// Asks the engine, ahead of time, for where the chunks of `photo`'s original are, so that
    /// opening it in the viewer starts on the first chunk instead of first fetching that list.
    /// Nothing is done for an original this device already has, or one already asked for this
    /// session. A failure is only logged.
    pub async fn warm_original(self: &Arc<Self>, photo: &Photo, cancel: Option<Arc<Op>>, background: bool) {
        let Some(hash) = photo.hash().map(String::from) else { return };
        if self.library.is_disposed() || self.library.app.read_only || self.has_original_locally(photo) || self.withheld(photo) {
            return;
        }
        if background && bunkerli_core::power::parallelism(2) < 2 {
            return;
        }
        {
            let mut asked = self.manifests_asked.lock().unwrap();
            if !asked.0.insert(hash.clone()) {
                return;
            }
            asked.1.push_back(hash.clone());
            if asked.1.len() > 20000 {
                if let Some(old) = asked.1.pop_front() {
                    asked.0.remove(&old);
                }
            }
        }
        let me = self.clone();
        let h = hash.clone();
        let done = self
            .manifest_gate
            .run(
                move || async move {
                    let m = me.clone();
                    tokio::task::spawn_blocking(move || m.library.app.previews.prefetch_manifest(&h)).await.unwrap_or_else(|e| Err(Error::Io(e.to_string())))
                },
                LoadPriority::Low,
                cancel,
            )
            .await;
        match done {
            None => {
                self.manifests_asked.lock().unwrap().0.remove(&hash);
            }
            Some(Err(e)) => {
                self.manifests_asked.lock().unwrap().0.remove(&hash);
                log::debug!("could not prefetch the manifest of {}: {e}", photo.name());
            }
            Some(Ok(())) => {}
        }
    }

    /// The decrypted original, downloading it if this device does not have it yet. A video the
    /// viewer is streaming is finished from the chunks it already has instead of fetched again.
    /// [Self::original_file] for a screen (Share, Open with): [Error::Withheld] for a photo in
    /// Hidden asked for from another library.
    pub async fn original_to_show(self: &Arc<Self>, photo: &Photo) -> Result<PathBuf> {
        if self.withheld(photo) {
            return Err(Error::Withheld);
        }
        let (me, photo) = (self.clone(), photo.clone());
        tokio::task::spawn_blocking(move || me.original_file(&photo)).await.unwrap_or_else(|e| Err(Error::Io(e.to_string())))
    }

    pub fn original_file(&self, photo: &Photo) -> Result<PathBuf> {
        let hash = self.hash_of(photo).ok_or_else(|| Error::Format(format!("{} has not finished uploading", photo.name())))?;
        let streaming = self.clips.lock().unwrap().get(&format!("{hash}/{}", photo.name())).cloned();
        if let Some(clip) = streaming {
            match clip.finish() {
                Ok(path) => return Ok(path),
                Err(e) => log::debug!("{}: could not finish the streamed copy, downloading it whole: {e}", photo.name()),
            }
        }
        self.previews().prepare_preview(&hash, photo.name(), &PrepareOptions { priority: Some(Priority::High), ..Default::default() })
    }

    /// Keeps the viewer's neighbouring pages from starting a download (see `viewer_original`) until
    /// the returned function is called: the page on screen holds while its own original loads.
    pub fn hold_neighbours(self: &Arc<Self>) -> impl FnOnce() + Send + 'static {
        *self.neighbour_holds.lock().unwrap() += 1;
        let me = self.clone();
        move || {
            let mut holds = me.neighbour_holds.lock().unwrap();
            *holds -= 1;
            if *holds == 0 {
                me.neighbours_may_load.notify_waiters();
            }
        }
    }

    async fn until_neighbours_may_load(&self, cancel: &Arc<Op>) -> Result<()> {
        loop {
            if *self.neighbour_holds.lock().unwrap() == 0 {
                break;
            }
            if cancel.check().is_err() {
                break;
            }
            let notified = self.neighbours_may_load.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if *self.neighbour_holds.lock().unwrap() == 0 {
                break;
            }
            tokio::select! {
                _ = &mut notified => {}
                _ = tokio::time::sleep(std::time::Duration::from_millis(100)) => {}
            }
        }
        cancel.check()
    }

    /// `original_file` for the viewer's pages: at most two downloads at once, and a page that is
    /// left behind cancels its request through `cancel` instead of finishing it for nobody. A low
    /// priority request (a neighbour of the page on screen) does not begin until every
    /// `hold_neighbours` is released, so the photo being looked at has the connection to itself;
    /// one already under way carries on. `on_start` is called when the download actually begins.
    pub async fn viewer_original(self: &Arc<Self>, photo: &Photo, cancel: Arc<Op>, priority: LoadPriority, on_start: Option<Arc<dyn Fn() + Send + Sync>>) -> Result<PathBuf> {
        if self.withheld(photo) {
            return Err(Error::Withheld);
        }
        let hash = self.hash_of(photo).ok_or_else(|| Error::Format(format!("{} has not finished uploading", photo.name())))?;
        let cached = self.previews().preview_path_for(&hash, photo.name(), false);
        if self.previews().preview_cached(&cached) {
            return Ok(cached);
        }
        if priority == LoadPriority::Low {
            let me = self.clone();
            let (p, c) = (photo.clone(), cancel.clone());
            tokio::spawn(async move { me.warm_original(&p, Some(c), false).await });
            self.until_neighbours_may_load(&cancel).await?;
        }
        let name = photo.name().to_string();
        let me = self.clone();
        let c = cancel.clone();
        let fetch = move || {
            let (me, hash, name, cancel, on_start) = (me.clone(), hash.clone(), name.clone(), c.clone(), on_start.clone());
            async move {
                cancel.check()?;
                if let Some(f) = &on_start {
                    f();
                }
                tokio::task::spawn_blocking(move || {
                    me.library.app.previews.prepare_preview(
                        &hash,
                        &name,
                        &PrepareOptions { cancel: Some(cancel), priority: Some(if priority == LoadPriority::High { Priority::High } else { Priority::Low }), ..Default::default() },
                    )
                })
                .await
                .unwrap_or_else(|e| Err(Error::Io(e.to_string())))
            }
        };
        if priority == LoadPriority::High {
            fetch().await
        } else {
            self.viewer_gate.run(fetch, priority, Some(cancel)).await.unwrap_or(Err(Error::Cancelled))
        }
    }

    /// How much of `photo`'s original `viewer_original` has fetched, 0 to 1; none when it has not
    /// finished uploading or nothing is being fetched.
    pub fn original_progress(&self, photo: &Photo) -> Option<f64> {
        let hash = self.hash_of(photo)?;
        self.previews().progress(&hash, photo.name())
    }

    /// Moves the download `viewer_original` has under way for `photo` to `priority`: low when its
    /// page is left, high again if it is swiped back to. Nothing happens if none is running.
    pub fn set_original_priority(&self, photo: &Photo, priority: Priority) {
        let Some(hash) = self.hash_of(photo) else { return };
        if self.library.is_disposed() {
            return;
        }
        self.previews().set_preview_priority(&hash, photo.name(), priority);
    }

    async fn live_clip_item(&self, photo: &Photo) -> Result<Option<bunkerli_app::listing::BrowserItem>> {
        let id = photo.record_id().map(String::from);
        for item in self.library.app.listing_for(&self.library.lib.live()).await? {
            if photo_id_of_live_clip(&item.name) == id {
                return Ok(Some(item));
            }
        }
        Ok(None)
    }

    fn clip_session(&self, hash: &str, name: &str) -> Arc<ClipSession> {
        let final_path = self.previews().preview_path_for(hash, name, false);
        self.clips
            .lock()
            .unwrap()
            .entry(format!("{hash}/{name}"))
            .or_insert_with(|| ClipSession::new(self.library.app.previews.clone(), hash.to_string(), name.to_string(), final_path))
            .clone()
    }

    /// Starts fetching a clip's first chunk and the chunk(s) holding its index, so it can play the
    /// moment it is asked for (see [ClipSession]), and carries on with the rest until
    /// [stop_clip](Self::stop_clip). Returns whether the clip is now ready to play; a failure is
    /// only logged. Blocks: call off the main thread.
    pub fn prefetch_clip(&self, hash: &str, name: &str) -> bool {
        if self.previews().preview_cached(&self.previews().preview_path_for(hash, name, false)) {
            return true;
        }
        match self.clip_session(hash, name).prime() {
            Ok(()) => true,
            Err(e) => {
                log::debug!("could not prefetch {name}: {e}");
                false
            }
        }
    }

    /// Stops [prefetch_clip](Self::prefetch_clip)'s fetching for a page that has been left.
    pub fn stop_clip(&self, hash: &str, name: &str) {
        let clip = self.clips.lock().unwrap().get(&format!("{hash}/{name}")).cloned();
        if let Some(clip) = clip {
            clip.stop();
        }
    }

    /// Where to play a clip from: the file if this device has it whole, otherwise a local address
    /// that answers as chunks arrive. Returns once the first chunk and the index are here. Fails
    /// if the chunks can't be read, in which case the caller falls back to downloading the whole
    /// file. Blocks: call off the main thread.
    pub fn clip_source(&self, hash: &str, name: &str) -> Result<ClipSource> {
        let local = self.previews().preview_path_for(hash, name, false);
        if self.previews().preview_cached(&local) {
            return Ok(ClipSource::File(local.to_string_lossy().into_owned()));
        }
        let clip = self.clip_session(hash, name);
        clip.prime()?;
        Ok(ClipSource::Url(self.clip_server.url_for(&clip)?))
    }

    /// [clip_source](Self::clip_source) for a video in the library. `NotUploaded` when it has not
    /// finished uploading.
    pub fn video_source(&self, photo: &Photo) -> Result<ClipSource> {
        if self.withheld(photo) {
            return Err(Error::Withheld);
        }
        let hash = self.hash_of(photo).ok_or_else(|| Error::NotUploaded(format!("{} has not finished uploading", photo.name())))?;
        self.clip_source(&hash, photo.name())
    }

    pub fn prefetch_video(&self, photo: &Photo) {
        if self.library.app.read_only || self.withheld(photo) {
            return;
        }
        if let Some(hash) = self.hash_of(photo) {
            self.prefetch_clip(&hash, photo.name());
        }
    }

    pub fn stop_video(&self, photo: &Photo) {
        if let Some(hash) = self.hash_of(photo) {
            self.stop_clip(&hash, photo.name());
        }
    }

    /// Stops what is still fetching and closes the clip server.
    pub fn dispose(&self) {
        for clip in self.clips.lock().unwrap().values() {
            clip.stop();
        }
        self.clip_server.close();
    }

    /// The decrypted motion clip of a live photo, or none if it has none (or it isn't on the server
    /// yet).
    /// Asked for by someone waiting (Share, a hold on the photo), so the lookup of the clip runs at
    /// High: at Low it gets no network while the viewer fetches anything.
    pub async fn live_clip_file(self: &Arc<Self>, photo: &Photo) -> Result<Option<PathBuf>> {
        if self.withheld(photo) {
            return Ok(None);
        }
        let started = std::time::Instant::now();
        let found = bunkerli_core::network::scope(bunkerli_core::network::context(None, Priority::High), self.live_clip_item(photo)).await?;
        log::debug!("live clip of {}: found in {} ms", photo.name(), started.elapsed().as_millis());
        let Some(item) = found else { return Ok(None) };
        let Some(hash) = item.hash.clone() else { return Ok(None) };
        let me = self.clone();
        let name = item.name.clone();
        let path = tokio::task::spawn_blocking(move || me.previews().prepare_preview(&hash, &name, &PrepareOptions { priority: Some(Priority::High), ..Default::default() }))
            .await
            .unwrap_or_else(|e| Err(Error::Io(e.to_string())))?;
        log::debug!("live clip of {}: ready after {} ms", photo.name(), started.elapsed().as_millis());
        Ok(Some(path))
    }
}
