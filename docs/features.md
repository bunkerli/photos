# Features

Bunkerli Photos and Bunkerli Drive in screenshots, taken on an iPhone simulator and a Mac with made-up data.

## Photos

| Timeline | One photo | Duplicates |
| --- | --- | --- |
| ![The photo timeline on an iPhone](images/photos-timeline.jpg) | ![A photo open in the viewer](images/photos-viewer.jpg) | ![Two copies of one photo, with a button to merge them](images/photos-duplicates.jpg) |

Photos, videos and live photos in one timeline, on macOS 14+ and iOS 17+. The iPhone app can upload the phone's own photo library. Exact copies, likely duplicates and bursts of similar shots are looked for on the device.

| Timeline on a Mac | One photo on a Mac |
| --- | --- |
| ![The photo timeline in a Mac window](images/photos-timeline-desktop.jpg) | ![A photo open in a Mac window](images/photos-viewer-desktop.jpg) |

Details can be edited: description, rating, tags and rotation. Edits to the same photo on two devices are merged detail by detail.

### Albums, trips and places

| Albums | Map |
| --- | --- |
| ![Three albums with their covers](images/photos-albums-desktop.jpg) | ![Photos grouped on a map of the Atlantic](images/photos-map-desktop.jpg) |

| Trips | One trip |
| --- | --- |
| ![Trips to Paris and Rome, with their dates](images/photos-trips-desktop.jpg) | ![The seven photos of the trip to Paris](images/photos-trip-desktop.jpg) |

Trips are worked out on the device from where and when photos were taken. The map itself comes from Apple Maps, and the app asks before using it.

### Also in Photos

- Favourites, and stacks of similar shots with suggestions.
- Archive and Hidden, two libraries apart from the main one. Hidden can be locked with the device's own screen lock.
- Deleted photos, which can be restored or removed for good.
- People (face recognition) and search by description, both on the device. They are left out unless you [turn them on when building](building.md).

## Drive

| Files | Moving files | Adding a mirror |
| --- | --- | --- |
| ![The list of files and folders on an iPhone](images/files-list.jpg) | ![Choosing a folder to move two items to](images/files-move.jpg) | ![The form for adding a mirror in a storage bucket](images/files-mirror.jpg) |

The files also appear in Finder on a Mac and in the Files app on an iPhone, and chosen ones can be kept offline.

| Files on a Mac | Versions of a file |
| --- | --- |
| ![The list of files and folders on a Mac](images/files-list-desktop.jpg) | ![Three versions of one file, with their dates](images/files-versions-desktop.jpg) |

Earlier versions of a file can be restored, and deleted files wait in Lost & found. There are also plain-text notes and a check for duplicate files.

## In both apps

| History | Importing |
| --- | --- |
| ![A list of changes to the library: albums made and photos added](images/photos-history-desktop.jpg) | ![The form for importing from an Immich server](images/photos-import.jpg) |

- **History** lists the changes, and an earlier version of the whole library can be restored.
- **Imports** from Immich, Google Takeout and Apple Photos into Photos, and from Nextcloud into the files app.
- **Encryption on the device**, before files are uploaded. It has not been independently reviewed; the [security design](security.md) describes it.
- **Mirrors**: a second encrypted copy in an S3-compatible bucket, which can be browsed read-only.
- **Working offline**, with changes merged later.
- **A recovery phrase**, for getting back in without the password.

Shared links can't be used yet: the web page that would open them isn't part of this repository.

## Other platforms

![The photo timeline of the Flutter app on Linux](images/photos-linux-desktop.jpg)

An experimental Flutter version of Photos aims at Android, Windows and Linux. The server runs in Docker on Linux.

---

Bunkerli is provided as is, without warranty. None of it is considered finished, and this page describes the intended design, which the code may not match everywhere. See [Status and disclaimer](disclaimer.md).
