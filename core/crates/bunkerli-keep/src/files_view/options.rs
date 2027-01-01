//! How a folder is shown: the per-device `fileView` setting, the sort with folders first, the
//! search filter and what a file list never shows (`file_view_options.dart`, `_shown` and
//! `_visibleItems` in `browse_screen.dart`).

use std::cmp::Ordering;

use serde_json::{Map, Value, json};

use bunkerli_app::listing::BrowserItem;
use bunkerli_app::settings::LocalDeviceSettings;
use bunkerli_app::system::{THUMBS_FOLDER_NAME, is_system_file, is_system_folder};

/// The folder the synced settings live in, which file lists never show.
pub const SYNCED_SETTINGS_FOLDER: &str = ".settings";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileSort {
    Name,
    Kind,
    Size,
    Modified,
}

impl FileSort {
    pub const ALL: [FileSort; 4] = [FileSort::Name, FileSort::Kind, FileSort::Size, FileSort::Modified];

    pub fn name(self) -> &'static str {
        match self {
            FileSort::Name => "name",
            FileSort::Kind => "kind",
            FileSort::Size => "size",
            FileSort::Modified => "modified",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FileSort::Name => "Name",
            FileSort::Kind => "Kind",
            FileSort::Size => "Size",
            FileSort::Modified => "Date modified",
        }
    }

    pub fn direction_label(self, ascending: bool) -> &'static str {
        match (self, ascending) {
            (FileSort::Name, true) => "Name, A–Z",
            (FileSort::Name, false) => "Name, Z–A",
            (FileSort::Kind, true) => "Kind, A–Z",
            (FileSort::Kind, false) => "Kind, Z–A",
            (FileSort::Size, true) => "Size, smallest first",
            (FileSort::Size, false) => "Size, largest first",
            (FileSort::Modified, true) => "Date modified, oldest first",
            (FileSort::Modified, false) => "Date modified, newest first",
        }
    }

    /// Size and date start with the largest and newest.
    pub fn ascending_by_default(self) -> bool {
        !matches!(self, FileSort::Size | FileSort::Modified)
    }

    fn parse(text: &str) -> Option<FileSort> {
        FileSort::ALL.into_iter().find(|s| s.name() == text)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileLayout {
    List,
    Icons,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileDensity {
    Comfortable,
    Compact,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileViewOptions {
    pub sort: FileSort,
    pub ascending: bool,
    pub layout: FileLayout,
    pub density: FileDensity,
    pub show_thumbnails: bool,
}

impl Default for FileViewOptions {
    fn default() -> Self {
        FileViewOptions { sort: FileSort::Name, ascending: true, layout: FileLayout::List, density: FileDensity::Comfortable, show_thumbnails: true }
    }
}

impl FileViewOptions {
    /// Reads the `fileView` object of the device settings; a missing or wrong field keeps its
    /// default.
    pub fn from_json(json: Option<&Map<String, Value>>) -> FileViewOptions {
        let d = FileViewOptions::default();
        let Some(m) = json else { return d };
        let text = |k: &str| m.get(k).and_then(Value::as_str);
        let flag = |k: &str, fallback: bool| m.get(k).and_then(Value::as_bool).unwrap_or(fallback);
        FileViewOptions {
            sort: text("sort").and_then(FileSort::parse).unwrap_or(d.sort),
            ascending: flag("ascending", d.ascending),
            layout: match text("layout") {
                Some("list") => FileLayout::List,
                Some("icons") => FileLayout::Icons,
                _ => d.layout,
            },
            density: match text("density") {
                Some("comfortable") => FileDensity::Comfortable,
                Some("compact") => FileDensity::Compact,
                _ => d.density,
            },
            show_thumbnails: flag("showThumbnails", d.show_thumbnails),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "sort": self.sort.name(),
            "ascending": self.ascending,
            "layout": match self.layout { FileLayout::List => "list", FileLayout::Icons => "icons" },
            "density": match self.density { FileDensity::Comfortable => "comfortable", FileDensity::Compact => "compact" },
            "showThumbnails": self.show_thumbnails,
        })
    }

    pub fn of_settings(settings: &LocalDeviceSettings) -> FileViewOptions {
        FileViewOptions::from_json(settings.file_view.as_ref().and_then(Value::as_object))
    }

    /// `settings` with these options stored as its `fileView`.
    pub fn store_in(&self, settings: &LocalDeviceSettings) -> LocalDeviceSettings {
        LocalDeviceSettings { file_view: Some(self.to_json()), ..settings.clone() }
    }
}

fn extension_of(name: &str) -> String {
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[dot + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// Dart's `String.compareTo`: UTF-16 code units.
fn utf16_cmp(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// The order of two items: folders before files; items without a known size (a folder, or a file
/// whose size has not been read) after every sized one, whichever the direction, and the same for
/// items without a modified time; ties by name.
pub fn compare_items(a: &BrowserItem, b: &BrowserItem, options: &FileViewOptions) -> Ordering {
    if a.is_dir != b.is_dir {
        return if a.is_dir { Ordering::Less } else { Ordering::Greater };
    }
    let by_name = || utf16_cmp(&a.name.to_lowercase(), &b.name.to_lowercase());
    let directed = |o: Ordering| if options.ascending { o } else { o.reverse() };
    let unknown_last = |x: Option<i64>, y: Option<i64>| match (x, y) {
        (Some(x), Some(y)) => match x.cmp(&y) {
            Ordering::Equal => by_name(),
            o => directed(o),
        },
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => by_name(),
    };
    match options.sort {
        FileSort::Name => directed(by_name()),
        FileSort::Kind => {
            let kind = |i: &BrowserItem| if i.is_dir { String::new() } else { extension_of(&i.name) };
            match utf16_cmp(&kind(a), &kind(b)) {
                Ordering::Equal => by_name(),
                o => directed(o),
            }
        }
        FileSort::Size => {
            let size = |i: &BrowserItem| if i.is_dir || i.is_index { None } else { i.size_bytes };
            unknown_last(size(a), size(b))
        }
        FileSort::Modified => unknown_last(a.modified, b.modified),
    }
}

/// `items` in the order `options` gives, stable for equal items.
pub fn sort_items(items: &[BrowserItem], options: &FileViewOptions) -> Vec<BrowserItem> {
    let mut sorted = items.to_vec();
    sorted.sort_by(|a, b| compare_items(a, b, options));
    sorted
}

/// Whether a file list shows `item`: not an index, not the thumbnails or synced settings folder,
/// not system clutter.
pub fn is_shown(item: &BrowserItem) -> bool {
    if item.is_index {
        return false;
    }
    if item.is_dir {
        item.name != THUMBS_FOLDER_NAME && item.name != SYNCED_SETTINGS_FOLDER && !is_system_folder(&item.name)
    } else {
        !is_system_file(&item.name)
    }
}

/// Whether `item` matches the search text: its name contains it, in any case.
pub fn matches_filter(item: &BrowserItem, needle_lower: &str) -> bool {
    needle_lower.is_empty() || item.name.to_lowercase().contains(needle_lower)
}
