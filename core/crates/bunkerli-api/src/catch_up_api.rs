//! Which screens are showing data that is still catching up, for the spinner beside a sidebar row
//! and the line under the phone's header.

use std::sync::Arc;

use bunkerli_app::jobs::activity::{ActivityKind, ActivityProgress, ActivityRow, ActivityState};
use bunkerli_photos::duplicates::DUPLICATES_JOB;
use bunkerli_photos::people::FACES_JOB;

use crate::{IndexProgress, LibraryListener, PhotosApp};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum CatchUpScreen {
    Library,
    Favorites,
    Albums,
    Map,
    Trips,
    People,
    Duplicates,
    History,
}

/// A screen that is catching up; `progress` is None while how far it has got cannot be told.
#[derive(Clone, Debug, uniffi::Record)]
pub struct ScreenCatchUp {
    pub screen: CatchUpScreen,
    pub progress: Option<IndexProgress>,
}

/// What the store holds: every screen that reads it waits on another device's changes.
const FROM_STORE: [CatchUpScreen; 7] =
    [CatchUpScreen::Library, CatchUpScreen::Favorites, CatchUpScreen::Albums, CatchUpScreen::Map, CatchUpScreen::Trips, CatchUpScreen::People, CatchUpScreen::Duplicates];

fn counted(row: &ActivityRow) -> Option<IndexProgress> {
    match row.progress {
        ActivityProgress::Count { done, total, .. } if total > 0 => Some(IndexProgress { done, total }),
        _ => None,
    }
}

fn screens_catching_up(rows: &[ActivityRow], library: &str) -> Vec<ScreenCatchUp> {
    let mut out: Vec<ScreenCatchUp> = Vec::new();
    let mut put = |screen: CatchUpScreen, progress: Option<IndexProgress>| match out.iter_mut().find(|s| s.screen == screen) {
        Some(s) => s.progress = s.progress.take().or(progress),
        None => out.push(ScreenCatchUp { screen, progress }),
    };
    let faces = format!("job:{FACES_JOB}:{library}");
    let duplicates = format!("job:{DUPLICATES_JOB}:{library}");
    let history = format!("job:{}:vault", bunkerli_app::history::HISTORY_JOB);
    for row in rows.iter().filter(|r| r.state == ActivityState::Running) {
        if row.kind == ActivityKind::SyncDownload {
            FROM_STORE.iter().for_each(|s| put(*s, None));
        } else if row.id == faces {
            put(CatchUpScreen::People, counted(row));
        } else if row.id == duplicates {
            put(CatchUpScreen::Duplicates, counted(row));
        } else if row.id == bunkerli_app::history::ACTIVITY || row.id == history {
            put(CatchUpScreen::History, counted(row));
        }
    }
    out
}

#[uniffi::export]
impl PhotosApp {
    pub fn catching_up(&self) -> Vec<ScreenCatchUp> {
        screens_catching_up(&self.vault_app().activities.all(), &self.current_library().id)
    }

    /// Calls `listener` whenever what [catching_up](Self::catching_up) says may have changed.
    pub fn watch_catching_up(&self, listener: Arc<dyn LibraryListener>) {
        *self.catch_up_watch.lock().unwrap() = Some(self.vault_app().activities.listen(Arc::new(move || listener.changed())));
    }

    pub fn unwatch_catching_up(&self) {
        self.catch_up_watch.lock().unwrap().take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, kind: ActivityKind, progress: ActivityProgress) -> ActivityRow {
        ActivityRow { id: id.into(), kind, description: String::new(), state: ActivityState::Running, waiting_for: None, error: None, progress, can_run_now: false, can_stop: false }
    }

    #[test]
    fn a_job_with_a_count_wins_over_the_download() {
        let rows = vec![
            row("sync:download", ActivityKind::SyncDownload, ActivityProgress::Indeterminate),
            row("job:faces:main", ActivityKind::Job, ActivityProgress::Count { done: 3, total: 10, unit: "photo".into() }),
            row("job:faces:other", ActivityKind::Job, ActivityProgress::Count { done: 1, total: 2, unit: "photo".into() }),
        ];
        let out = screens_catching_up(&rows, "main");
        assert_eq!(out.len(), 7);
        let people = out.iter().find(|s| s.screen == CatchUpScreen::People).unwrap();
        assert_eq!(people.progress.as_ref().map(|p| (p.done, p.total)), Some((3, 10)));
        assert!(out.iter().find(|s| s.screen == CatchUpScreen::Library).unwrap().progress.is_none());
    }

    #[test]
    fn nothing_running_is_nothing_catching_up() {
        let mut queued = row("job:faces:main", ActivityKind::Job, ActivityProgress::None);
        queued.state = ActivityState::Queued;
        assert!(screens_catching_up(&[queued], "main").is_empty());
    }
}
