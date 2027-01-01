# Bunkerli Photos

A native app for macOS 14+ and iOS 17+, written in SwiftUI over the Rust core. Files and notes have their own app, [Bunkerli Drive](files.md).

| Timeline | One photo | History |
| --- | --- | --- |
| ![The photo timeline on an iPhone](images/photos-timeline.jpg) | ![A photo open in the viewer](images/photos-viewer.jpg) | ![The list of changes to the library](images/photos-history.jpg) |
| ![The photo timeline in a desktop window](images/photos-timeline-desktop.jpg) | ![A photo open in a desktop window](images/photos-viewer-desktop.jpg) | ![The list of changes in a desktop window](images/photos-history-desktop.jpg) |

*Screenshots from the automated tests, with drawn pictures instead of real photos. Top: an iPhone simulator. Bottom: a Mac.*

## Getting it

There are no public builds yet. Build it yourself: [Building from source](building.md).

## First run

1. Enter your server's domain (a bare name is reached over HTTPS).
2. Choose **Create account** (with the invite code, if your server sets one), or sign in.
3. On iOS, turn on **Back up this device** in Settings to upload your camera roll. Don't treat it as your only backup.

Your keys come from your password. Without it, or a recovery phrase made beforehand, your data is expected to be unrecoverable.

## Where things are

- **macOS:** a sidebar with the libraries and sections (Library, Favourites, Albums, People, Trips, Map, Duplicates), then Imports, Sync, History and Settings.
- **iOS:** Library, Albums, Map and People tabs; everything else under More.
- **Sync** shows what is uploading or waiting, conflicts to resolve, and mirrors.
- **History** lists changes by device and time, and can restore earlier versions.
- **Settings → More → Acknowledgements** lists the third-party software and models the app includes.

## Duplicates

Duplicates groups copies of the same photo and marks one to keep; merging gives it the others' albums and metadata, then deletes them. The suggestion can be wrong, so check before merging. How that copy is chosen: [Choosing which duplicate to keep](duplicates.md).

---

Bunkerli is provided as is, without warranty. This page describes the intended design, which the code may not match everywhere. See [Status and disclaimer](disclaimer.md).
