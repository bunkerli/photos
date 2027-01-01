//! What each version did, as structured events (`{k, n, …}`) the history index stores, and the
//! sentence shown for them, written when it is read so the wording can change without a rebuild.

use std::collections::HashMap;

use bunkerli_core::tree::node::EntryKind;
use bunkerli_core::vault::{ChangeKind, TreeChange};
use serde::{Deserialize, Serialize};

use crate::history::within;
use crate::layout::{HIDDEN_LIBRARY, LIBRARIES_FOLDER, PHOTOS_FOLDER};
use crate::media_file::is_media_file;

const ALBUMS_FOLDER: &str = "Albums";
const SAMPLES: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Restored,
    Imported,
    BackedUp,
    #[default]
    Added,
    AlbumCreated,
    AlbumAdded,
    Moved,
    Renamed,
    Edited,
    AlbumRemoved,
    Deleted,
    AlbumDeleted,
}

/// Why a commit was made, when the device that made it said (sealed into the commit).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum CommitNote {
    /// `source` is the import's batch owner (`immich`, `applephotos`, `takeout`, `nextcloud`).
    Import { source: String },
    Backup { device: Option<String> },
    Restore { ts: String },
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HistoryEvent {
    pub k: EventKind,
    pub n: u64,
    /// How many of the `n` are folders.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub d: u64,
    /// The item's name, when there is one item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_name: Option<String>,
    /// The folder (inside the app; a library in Photos) every item was in, when they shared one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Vec<String>>,
    /// The folder every item ended up in, when they shared one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    /// The import's provider or the backed-up device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// When the restored version was made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ts: Option<String>,
    /// Vault paths of the first few items (where they are after the change), for thumbnails.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub samples: Vec<String>,
    /// Some item was, or now is, in the Hidden library.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub h: bool,
    /// The thumbnails of the `samples` that have one (their content hashes), filled in by the index.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub t: Vec<String>,
    /// Which of the summarized changes are this event's (where an item is after a move); not stored.
    #[serde(skip)]
    pub members: Vec<usize>,
}

struct Side<'a> {
    rel: Vec<String>,
    path: &'a str,
    entry_dir: bool,
    index: usize,
}

impl Side<'_> {
    fn hidden(&self) -> bool {
        self.rel.len() > 2 && self.rel[0] == LIBRARIES_FOLDER && self.rel[1] == HIDDEN_LIBRARY
    }

    fn name(&self) -> String {
        self.rel.last().cloned().unwrap_or_default()
    }

    fn parent(&self) -> Vec<String> {
        self.rel[..self.rel.len() - 1].to_vec()
    }
}

/// Where a path sits among the photos: a photo in a library (that library's folder), a photo in
/// an album, an album's folder, or none of those.
enum PhotoPlace {
    Library(Vec<String>),
    InAlbum(String),
    Album(String),
}

fn photo_place(side: &Side) -> Option<PhotoPlace> {
    let rel = &side.rel;
    let at = if rel.first().map(String::as_str) == Some(LIBRARIES_FOLDER) { 2 } else { 0 };
    if rel.get(at).map(String::as_str) == Some(ALBUMS_FOLDER) {
        return match rel.len() - at {
            2 if side.entry_dir => Some(PhotoPlace::Album(rel[at + 1].clone())),
            3 if !side.entry_dir && is_media_file(&rel[at + 2]) => Some(PhotoPlace::InAlbum(rel[at + 1].clone())),
            _ => None,
        };
    }
    (!side.entry_dir && rel.len() == at + 1 && is_media_file(&rel[at])).then(|| PhotoPlace::Library(rel[..at].to_vec()))
}

#[derive(Default)]
struct Acc {
    event: HistoryEvent,
    from_mixed: bool,
    to_mixed: bool,
}

fn common(slot: &mut Option<Vec<String>>, mixed: &mut bool, first: bool, value: Vec<String>) {
    if first {
        *slot = Some(value);
    } else if slot.as_ref() != Some(&value) {
        *slot = None;
        *mixed = true;
    }
}

#[derive(Default)]
struct Events(HashMap<(EventKind, Option<String>, bool), Acc>);

impl Events {
    fn add(&mut self, k: EventKind, album: Option<String>, item: &Side, renamed: Option<String>, from: Option<Vec<String>>, to: Option<Vec<String>>, hidden: bool) {
        let acc = self.0.entry((k, album.clone(), hidden)).or_insert_with(|| Acc { event: HistoryEvent { k, album, ..Default::default() }, ..Default::default() });
        let first = acc.event.n == 0;
        let e = &mut acc.event;
        e.n += 1;
        e.d += item.entry_dir as u64;
        e.h |= hidden;
        if first {
            e.name = Some(item.name());
            e.new_name = renamed;
        } else {
            e.name = None;
            e.new_name = None;
        }
        if let Some(from) = from {
            if !acc.from_mixed {
                common(&mut e.from, &mut acc.from_mixed, first, from);
            }
        }
        if let Some(to) = to {
            if !acc.to_mixed {
                common(&mut e.to, &mut acc.to_mixed, first, to);
            }
        }
        if e.samples.len() < SAMPLES {
            e.samples.push(item.path.to_string());
        }
        e.members.push(item.index);
    }

    fn done(self) -> Vec<HistoryEvent> {
        let mut out: Vec<HistoryEvent> = self.0.into_values().map(|a| a.event).collect();
        out.sort_by(|a, b| a.k.cmp(&b.k).then_with(|| a.album.cmp(&b.album)).then_with(|| a.h.cmp(&b.h)));
        out
    }
}

fn side<'a>(c: &'a TreeChange, index: usize, entry: Option<&bunkerli_core::tree::node::TreeEntry>, app_root: &[String]) -> Option<Side<'a>> {
    let entry = entry?;
    let parts: Vec<String> = c.path.split('/').map(String::from).collect();
    let rel = within(&parts, app_root)?.to_vec();
    (!rel.is_empty()).then_some(Side { rel, path: &c.path, entry_dir: entry.kind == EntryKind::Dir, index })
}

/// The events in one commit's `changes` (as [`crate::history::changes_for`] lists them).
pub fn summarize(changes: &[TreeChange], app_root: &[String], note: Option<&CommitNote>) -> Vec<HistoryEvent> {
    if let Some(CommitNote::Restore { ts }) = note {
        return vec![HistoryEvent { k: EventKind::Restored, n: changes.len() as u64, ts: Some(ts.clone()), members: (0..changes.len()).collect(), ..Default::default() }];
    }
    let photos = app_root == [PHOTOS_FOLDER];
    let mut removed_by_id: HashMap<&str, usize> = HashMap::new();
    for (i, c) in changes.iter().enumerate() {
        if let (ChangeKind::Removed, Some(id)) = (c.kind, c.old.as_ref().and_then(|e| e.id.as_deref())) {
            removed_by_id.insert(id, i);
        }
    }
    let mut paired = vec![false; changes.len()];
    let mut events = Events::default();
    for (at, c) in changes.iter().enumerate() {
        if c.kind != ChangeKind::Added {
            continue;
        }
        let Some(new) = side(c, at, c.new.as_ref(), app_root) else { continue };
        let old = c.new.as_ref().and_then(|e| e.id.as_deref()).and_then(|id| removed_by_id.get(id)).filter(|&&i| !paired[i]).map(|&i| (i, &changes[i]));
        if let Some((i, gone)) = old {
            let Some(old) = side(gone, i, gone.old.as_ref(), app_root) else { continue };
            paired[i] = true;
            if photos {
                if let (Some(PhotoPlace::Library(from)), Some(PhotoPlace::Library(to))) = (photo_place(&old), photo_place(&new)) {
                    if from != to {
                        let hidden = old.hidden() || new.hidden();
                        events.add(EventKind::Moved, None, &new, None, Some(from), Some(to), hidden);
                    }
                }
                continue;
            }
            let renamed = (old.name() != new.name()).then(|| new.name());
            if old.parent() == new.parent() {
                let mut item = old;
                item.index = new.index;
                events.add(EventKind::Renamed, None, &item, renamed, Some(item.parent()), None, false);
            } else {
                let mut item = old;
                item.path = new.path;
                item.index = new.index;
                events.add(EventKind::Moved, None, &item, renamed, Some(item.parent()), Some(new.parent()), false);
            }
            continue;
        }
        add_one(&mut events, photos, EventKind::Added, &new);
    }
    for (i, c) in changes.iter().enumerate() {
        match c.kind {
            ChangeKind::Removed if !paired[i] => {
                if let Some(old) = side(c, i, c.old.as_ref(), app_root) {
                    add_one(&mut events, photos, EventKind::Deleted, &old);
                }
            }
            ChangeKind::Modified => {
                if let Some(new) = side(c, i, c.new.as_ref(), app_root) {
                    add_one(&mut events, photos, EventKind::Edited, &new);
                }
            }
            _ => {}
        }
    }
    let mut out = events.done();
    if let Some(note) = note {
        let (kind, source) = match note {
            CommitNote::Import { source } => (EventKind::Imported, Some(source)),
            CommitNote::Backup { device } => (EventKind::BackedUp, device.as_ref()),
            CommitNote::Restore { .. } => unreachable!("handled above"),
        };
        for e in out.iter_mut().filter(|e| e.k == EventKind::Added) {
            e.k = kind;
            e.source = source.cloned();
        }
        out.sort_by(|a, b| a.k.cmp(&b.k).then_with(|| a.album.cmp(&b.album)));
    }
    out
}

fn add_one(events: &mut Events, photos: bool, kind: EventKind, item: &Side) {
    let parent = Some(item.parent());
    let (from, to) = if kind == EventKind::Added { (None, parent) } else { (parent, None) };
    if !photos {
        events.add(kind, None, item, None, from, to, false);
        return;
    }
    let hidden = item.hidden();
    match (photo_place(item), kind) {
        (Some(PhotoPlace::Library(lib)), _) => {
            let (from, to) = if kind == EventKind::Added { (None, Some(lib)) } else { (Some(lib), None) };
            events.add(kind, None, item, None, from, to, hidden);
        }
        (Some(PhotoPlace::InAlbum(album)), EventKind::Added) => events.add(EventKind::AlbumAdded, Some(album), item, None, None, None, hidden),
        (Some(PhotoPlace::InAlbum(album)), EventKind::Deleted) => events.add(EventKind::AlbumRemoved, Some(album), item, None, None, None, hidden),
        (Some(PhotoPlace::Album(album)), EventKind::Added) => events.add(EventKind::AlbumCreated, Some(album), item, None, None, None, hidden),
        (Some(PhotoPlace::Album(album)), EventKind::Deleted) => events.add(EventKind::AlbumDeleted, Some(album), item, None, None, None, hidden),
        _ => {}
    }
}

// ---- the copy

fn count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn place(folder: &[String], app_root: &[String], photos: bool) -> String {
    match folder {
        [] => app_root.last().cloned().unwrap_or_default(),
        [libraries, name] if photos && libraries == LIBRARIES_FOLDER => name.clone(),
        _ => folder.join("/"),
    }
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

fn local(ts: &str) -> Option<chrono::DateTime<chrono::Local>> {
    Some(chrono::DateTime::parse_from_rfc3339(ts).ok()?.with_timezone(&chrono::Local))
}

fn date(t: &chrono::DateTime<chrono::Local>) -> String {
    use chrono::Datelike;
    let month = MONTHS[t.month0() as usize];
    if t.year() == chrono::Local::now().year() { format!("{month} {}", t.day()) } else { format!("{month} {}, {}", t.day(), t.year()) }
}

/// "3:42 PM" in local time.
pub fn clock(ts: &str) -> String {
    use chrono::Timelike;
    let Some(t) = local(ts) else { return String::new() };
    let hour = t.hour() % 12;
    format!("{}:{:02} {}", if hour == 0 { 12 } else { hour }, t.minute(), if t.hour() < 12 { "AM" } else { "PM" })
}

/// The day a version was made, for the heading above it: "Today", "Yesterday", the weekday in
/// the last week, else "Sep 18" (with the year when it is not this one).
pub fn day_label(ts: &str) -> String {
    let Some(t) = local(ts) else { return String::new() };
    let days = (chrono::Local::now().date_naive() - t.date_naive()).num_days();
    match days {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => t.format("%A").to_string(),
        _ => date(&t),
    }
}

/// "Sep 18, 3:42 PM" in local time, with the year when it is not this one (as the apps'
/// `formatShortDateTime`).
fn when(ts: &str) -> Option<String> {
    let t = local(ts)?;
    Some(format!("{}, {}", date(&t), clock(ts)))
}

fn source_name(source: &str) -> &str {
    match source {
        "immich" => "Immich",
        "applephotos" => "Apple Photos",
        "takeout" => "Google Photos",
        "nextcloud" => "Nextcloud",
        other => other,
    }
}

fn counted(e: &HistoryEvent, photos: bool) -> String {
    if photos {
        return if e.n == 1 { "a photo".into() } else { format!("{} photos", count(e.n)) };
    }
    let noun = if e.d == 0 { "file" } else if e.d == e.n { "folder" } else { "item" };
    format!("{} {noun}{}", count(e.n), if e.n == 1 { "" } else { "s" })
}

/// The one item by name, else how many.
fn items(e: &HistoryEvent, photos: bool) -> String {
    match (&e.name, photos, e.n) {
        (Some(name), false, 1) if e.d == 1 => format!("folder {name}"),
        (Some(name), false, 1) => name.clone(),
        _ => counted(e, photos),
    }
}

fn phrase(e: &HistoryEvent, app_root: &[String], photos: bool) -> String {
    let in_folder = |folder: &Option<Vec<String>>, word: &str| match folder {
        Some(f) if !f.is_empty() && e.n > 1 => format!(" {word} {}", place(f, app_root, photos)),
        _ => String::new(),
    };
    let album = e.album.clone().unwrap_or_default();
    let from_source = match &e.source {
        Some(s) => format!(" from {}", source_name(s)),
        None => String::new(),
    };
    match e.k {
        EventKind::Added => format!("added {}{}", items(e, photos), in_folder(&e.to, "to")),
        EventKind::Deleted => format!("deleted {}{}", items(e, photos), in_folder(&e.from, "in")),
        EventKind::Edited => format!("edited {}{}", items(e, photos), in_folder(&e.from, "in")),
        EventKind::Renamed => match (&e.name, &e.new_name) {
            (Some(old), Some(new)) => format!("renamed {old} to {new}"),
            _ => format!("renamed {}{}", counted(e, photos), in_folder(&e.from, "in")),
        },
        EventKind::Moved if photos => format!("moved {} to {}", items(e, photos), place(e.to.as_deref().unwrap_or_default(), app_root, photos)),
        EventKind::Moved => {
            let mut s = format!("moved {}", items(e, photos));
            match (&e.from, &e.to) {
                (Some(from), Some(to)) => s += &format!(" from {} to {}", place(from, app_root, photos), place(to, app_root, photos)),
                (None, Some(to)) => s += &format!(" to {}", place(to, app_root, photos)),
                _ => {}
            }
            s
        }
        EventKind::AlbumAdded => format!("added {} to {album}", counted(e, true)),
        EventKind::AlbumRemoved => format!("removed {} from {album}", counted(e, true)),
        EventKind::AlbumCreated => format!("created album {album}"),
        EventKind::AlbumDeleted => format!("deleted album {album}"),
        EventKind::Imported => format!("imported {}{from_source}", counted(e, photos)),
        EventKind::BackedUp => format!("backed up {}{from_source}", counted(e, photos)),
        EventKind::Restored => match e.ts.as_deref().and_then(when) {
            Some(at) => format!("restored the version from {at}"),
            None => "restored an earlier version".into(),
        },
    }
}

/// The events of a version as they are shown: those split only by whether they touch Hidden
/// joined back together.
pub fn shown(events: &[HistoryEvent]) -> Vec<HistoryEvent> {
    merged(events)
}

/// The name an event's kind is stored under (`moved`, `album_added`, …).
pub fn kind_name(k: EventKind) -> String {
    serde_json::to_value(k).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default()
}

/// One event's sentence ("Moved 4 photos to Hidden").
pub fn describe_event(e: &HistoryEvent, app_root: &[String]) -> String {
    capitalized(phrase(e, app_root, app_root == [PHOTOS_FOLDER]))
}

/// The events with those split only by whether they touch Hidden joined back together.
fn merged(events: &[HistoryEvent]) -> Vec<HistoryEvent> {
    let mut out: Vec<HistoryEvent> = Vec::new();
    for e in events {
        match out.last_mut() {
            Some(last) if last.k == e.k && last.album == e.album => {
                last.n += e.n;
                last.d += e.d;
                last.h |= e.h;
                last.name = None;
                last.new_name = None;
                if last.from != e.from {
                    last.from = None;
                }
                if last.to != e.to {
                    last.to = None;
                }
                last.samples.extend(e.samples.iter().cloned());
                last.samples.truncate(SAMPLES);
                last.t.extend(e.t.iter().cloned());
                last.t.truncate(SAMPLES);
                last.members.extend(e.members.iter().copied());
            }
            _ => out.push(e.clone()),
        }
    }
    out
}

/// A version's title: its first two events, then how many more.
pub fn describe(events: &[HistoryEvent], app_root: &[String]) -> String {
    let photos = app_root == [PHOTOS_FOLDER];
    let phrases: Vec<String> = merged(events).iter().map(|e| phrase(e, app_root, photos)).collect();
    let text = match phrases.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a} and {b}"),
        [a, b, rest @ ..] => format!("{a}, {b} and {} more {}", rest.len(), if rest.len() == 1 { "change" } else { "changes" }),
    };
    capitalized(text)
}

fn capitalized(s: String) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bunkerli_core::tree::node::TreeEntry;

    fn entry(path: &str, id: Option<&str>, dir: bool) -> TreeEntry {
        TreeEntry {
            name: path.rsplit('/').next().unwrap().into(),
            hash: format!("h-{path}"),
            kind: if dir { EntryKind::Dir } else { EntryKind::File },
            size: Some(1),
            count: None,
            id: id.map(String::from),
            modified: None,
            created: None,
            conflicts: Vec::new(),
            extra: Default::default(),
        }
    }

    fn added(path: &str, id: Option<&str>) -> TreeChange {
        TreeChange { path: path.into(), kind: ChangeKind::Added, old: None, new: Some(entry(path, id, false)) }
    }

    fn removed(path: &str, id: Option<&str>) -> TreeChange {
        TreeChange { path: path.into(), kind: ChangeKind::Removed, old: Some(entry(path, id, false)), new: None }
    }

    fn modified(path: &str) -> TreeChange {
        TreeChange { path: path.into(), kind: ChangeKind::Modified, old: Some(entry(path, None, false)), new: Some(entry(path, None, false)) }
    }

    fn dir(path: &str, kind: ChangeKind) -> TreeChange {
        let e = Some(entry(path, Some("d"), true));
        match kind {
            ChangeKind::Added => TreeChange { path: path.into(), kind, old: None, new: e },
            _ => TreeChange { path: path.into(), kind, old: e, new: None },
        }
    }

    fn files() -> Vec<String> {
        vec!["Files".into()]
    }

    fn photos() -> Vec<String> {
        vec![PHOTOS_FOLDER.into()]
    }

    fn title(changes: &[TreeChange], root: &[String], note: Option<&CommitNote>) -> String {
        describe(&summarize(changes, root, note), root)
    }

    #[test]
    fn a_rename_keeps_its_folder() {
        let c = [removed("Files/Docs/Q3 notes.txt", Some("a")), added("Files/Docs/Q3 review.txt", Some("a"))];
        assert_eq!(title(&c, &files(), None), "Renamed Q3 notes.txt to Q3 review.txt");
    }

    #[test]
    fn a_move_names_both_folders() {
        let c = [added("Files/Archive/2025/budget.xlsx", Some("a")), removed("Files/Finance/budget.xlsx", Some("a"))];
        let events = summarize(&c, &files(), None);
        assert_eq!(events[0].samples, vec!["Files/Archive/2025/budget.xlsx".to_string()]);
        assert_eq!(describe(&events, &files()), "Moved budget.xlsx from Finance to Archive/2025");
    }

    #[test]
    fn a_move_out_of_the_root_names_the_app_folder() {
        let c = [removed("Files/a.txt", Some("a")), added("Files/Old/a.txt", Some("a"))];
        assert_eq!(title(&c, &files(), None), "Moved a.txt from Files to Old");
    }

    #[test]
    fn deletes_in_one_folder_name_it() {
        let c = [removed("Files/Drafts/a", None), removed("Files/Drafts/b", None), removed("Files/Drafts/c", None)];
        assert_eq!(title(&c, &files(), None), "Deleted 3 files in Drafts");
    }

    #[test]
    fn adds_across_folders_only_count() {
        let c = [added("Files/A/a", Some("1")), added("Files/B/b", Some("2"))];
        assert_eq!(title(&c, &files(), None), "Added 2 files");
    }

    #[test]
    fn mixed_changes_list_two_then_count() {
        let c = [modified("Files/Docs/plan.md"), removed("Files/Docs/old-plan.md", None)];
        assert_eq!(title(&c, &files(), None), "Edited plan.md and deleted old-plan.md");
        let c = [modified("Files/a"), removed("Files/b", None), added("Files/c", None), removed("Files/d", Some("x")), added("Files/e/d", Some("x"))];
        assert_eq!(title(&c, &files(), None), "Added c, moved d from Files to e and 2 more changes");
    }

    #[test]
    fn each_event_knows_its_changes() {
        let c = [modified("Files/Docs/plan.md"), removed("Files/a.txt", Some("x")), added("Files/Old/a.txt", Some("x"))];
        let events = summarize(&c, &files(), None);
        let members: Vec<(EventKind, Vec<usize>)> = events.iter().map(|e| (e.k, e.members.clone())).collect();
        assert_eq!(members, [(EventKind::Moved, vec![2]), (EventKind::Edited, vec![0])]);
        assert_eq!(kind_name(EventKind::AlbumAdded), "album_added");
    }

    #[test]
    fn a_folder_added_whole_is_one_folder() {
        assert_eq!(title(&[dir("Files/Taxes", ChangeKind::Added)], &files(), None), "Added folder Taxes");
    }

    #[test]
    fn entries_without_ids_stay_a_delete_and_an_add() {
        let c = [removed("Files/a.txt", None), added("Files/b.txt", None)];
        assert_eq!(title(&c, &files(), None), "Added b.txt and deleted a.txt");
    }

    #[test]
    fn photos_moved_to_hidden() {
        let c: Vec<TreeChange> = (0..4)
            .flat_map(|i| {
                let id = format!("p{i}");
                [removed(&format!("Photos/IMG_{i}.jpg"), Some(&id)), added(&format!("Photos/Libraries/Hidden/IMG_{i}.jpg"), Some(&id))]
            })
            .collect();
        let events = summarize(&c, &photos(), None);
        assert!(events[0].h);
        assert_eq!(describe(&events, &photos()), "Moved 4 photos to Hidden");
    }

    #[test]
    fn hidden_items_mark_their_event_and_albums_there_stay_apart() {
        let c = [
            added("Photos/IMG_1.jpg", Some("1")),
            added("Photos/Libraries/Hidden/IMG_2.jpg", Some("2")),
            added("Photos/Albums/Trip/IMG_1.jpg", Some("c1")),
            added("Photos/Libraries/Hidden/Albums/Trip/IMG_2.jpg", Some("c2")),
        ];
        let events = summarize(&c, &photos(), None);
        let flags: Vec<(EventKind, u64, bool)> = events.iter().map(|e| (e.k, e.n, e.h)).collect();
        assert_eq!(flags, [(EventKind::Added, 1, false), (EventKind::Added, 1, true), (EventKind::AlbumAdded, 1, false), (EventKind::AlbumAdded, 1, true)]);
        assert_eq!(describe(&events, &photos()), "Added 2 photos and added 2 photos to Trip");
        let shown: Vec<HistoryEvent> = events.into_iter().filter(|e| !e.h).collect();
        assert_eq!(describe(&shown, &photos()), "Added a photo and added a photo to Trip");
        assert!(!summarize(&[added("Files/Libraries/Hidden/x", None)], &files(), None)[0].h);
    }

    #[test]
    fn photos_count_originals_and_album_copies_separately() {
        let c = [
            added("Photos/IMG_1.jpg", Some("1")),
            added("Photos/IMG_2.jpg", Some("2")),
            added("Photos/.thumbs/IMG_1.thumb", Some("t")),
            added("Photos/Albums/Lisbon 2026/IMG_1.jpg", Some("c1")),
            added("Photos/Albums/Lisbon 2026/.album.json", None),
        ];
        assert_eq!(title(&c, &photos(), None), "Added 2 photos and added a photo to Lisbon 2026");
    }

    #[test]
    fn a_new_album_folder_is_a_created_album() {
        assert_eq!(title(&[dir("Photos/Libraries/Archived/Albums/Trip", ChangeKind::Added)], &photos(), None), "Created album Trip");
    }

    #[test]
    fn an_import_note_names_the_provider() {
        let c: Vec<TreeChange> = (0..1240).map(|i| added(&format!("Photos/IMG_{i}.jpg"), Some(&i.to_string()))).collect();
        let note = CommitNote::Import { source: "immich".into() };
        let events = summarize(&c, &photos(), Some(&note));
        assert_eq!(events[0].samples.len(), SAMPLES);
        assert_eq!(describe(&events, &photos()), "Imported 1,240 photos from Immich");
        let c = [added("Files/Nextcloud/a", None), added("Files/Nextcloud/b", None)];
        assert_eq!(title(&c, &files(), Some(&note)), "Imported 2 files from Immich");
        let backup = CommitNote::Backup { device: Some("Alex's iPhone".into()) };
        assert_eq!(title(&[added("Photos/IMG_9.heic", None)], &photos(), Some(&backup)), "Backed up a photo from Alex's iPhone");
        assert_eq!(title(&[added("Photos/IMG_9.heic", None)], &photos(), Some(&CommitNote::Backup { device: None })), "Backed up a photo");
    }

    #[test]
    fn notes_round_trip_as_tagged_json() {
        let note = CommitNote::Import { source: "nextcloud".into() };
        let json = serde_json::to_value(&note).unwrap();
        assert_eq!(json, serde_json::json!({"op": "import", "source": "nextcloud"}));
        assert_eq!(serde_json::from_value::<CommitNote>(json).unwrap(), note);
    }

    #[test]
    fn days_read_as_people_say_them() {
        let now = chrono::Local::now();
        assert_eq!(day_label(&now.to_rfc3339()), "Today");
        assert_eq!(day_label(&(now - chrono::Duration::days(1)).to_rfc3339()), "Yesterday");
        assert_eq!(day_label("2020-03-05T12:00:00Z").starts_with("Mar "), true);
        assert!(clock("2020-03-05T12:00:00Z").ends_with('M'));
        assert_eq!(day_label("not a time"), "");
    }

    #[test]
    fn a_restore_is_one_event() {
        let note = CommitNote::Restore { ts: "2026-10-18T16:20:00Z".into() };
        assert!(title(&[modified("Files/a"), removed("Files/b", None)], &files(), Some(&note)).starts_with("Restored the version from Oct 18, "));
        let bad = CommitNote::Restore { ts: "yesterday".into() };
        assert_eq!(title(&[modified("Files/a")], &files(), Some(&bad)), "Restored an earlier version");
    }

    #[test]
    fn events_round_trip_without_english() {
        let c = [removed("Files/Finance/budget.xlsx", Some("a")), added("Files/Archive/budget.xlsx", Some("a"))];
        let json = serde_json::to_value(summarize(&c, &files(), None)).unwrap();
        assert_eq!(json, serde_json::json!([{"k": "moved", "n": 1, "name": "budget.xlsx", "from": ["Finance"], "to": ["Archive"], "samples": ["Files/Archive/budget.xlsx"]}]));
        let back: Vec<HistoryEvent> = serde_json::from_value(json).unwrap();
        assert_eq!(back[0].k, EventKind::Moved);
    }
}
