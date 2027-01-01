# Bunkerli Drive

The file side of Bunkerli: a native app for macOS 14+ and iOS 17+ that aims to encrypt files on the device before they go to a server you run. It also adds a location to Finder and to the iOS Files app. It has had less use than Photos, so please try it with test files only. [Features](features.md) has more screenshots.

| Your files | Moving files | Adding a mirror |
| --- | --- | --- |
| ![The list of files and folders on an iPhone](images/files-list.jpg) | ![Choosing a folder to move two items to](images/files-move.jpg) | ![The form for adding a mirror in a storage bucket](images/files-mirror.jpg) |
| ![The list of files and folders on a Mac](images/files-list-desktop.jpg) | ![Choosing a folder to move two items to, on a Mac](images/files-move-desktop.jpg) | |

*Screenshots from the automated tests, with made-up files. Top: an iPhone simulator. Bottom: a Mac; the move dialog there is from an earlier build.*

## Getting it

There are no public builds. Build it yourself: [Building from source](building.md).

## First run

1. Enter your server's domain (a bare name is reached over HTTPS).
2. Sign in with the account you use for Photos, or choose **Create account** (with the invite code, if your server sets one). Both apps open the same vault.
3. Your files should appear under **Files**, and in a signed release build as a location in Finder or the Files app.

Your keys come from your password. Without it, or a recovery phrase made beforehand, your data is expected to be unrecoverable.

## Where things are

- **macOS:** a sidebar with Files, Notes, Available offline, Lost & found, Duplicates, Imports, Shared links, Sync, History and Settings.
- **iPhone:** Files, Notes, Offline and More tabs; everything else is under More.

**Shared links** isn't usable yet: the web page that would open a link isn't part of this repository.

## Files

- **Adding:** use the menu in Files to upload files or make a folder. On the Mac you can also drop files and folders on the window, or press ⌘O. On iPhone, the share sheet of other apps can save to Bunkerli Drive.
- **Name clashes:** if a name is taken, the app asks what to do before it uploads.
- **Large archives:** it asks before uploading big zip files and similar, because they store poorly. You can turn this off in Settings.
- **Looking around:** sort by name, kind, size or date, switch between a list and icons, and filter by name, subfolders included.
- **Each file's menu** has Download, Share, Make available offline, Version history, Rename and Delete.

## In Finder and the Files app

Only a release build signed with your Apple development team adds this location. A debug build leaves it out.

- Open, save, rename, move and drag files as you would anywhere else. The app isn't meant to need to be open.
- Files are downloaded when you open them. Pictures, videos and PDFs can show a thumbnail without that.
- Each file shows its state, such as uploading, or a warning when it is in conflict.
- What you do in one go is meant to become one version, saved a few seconds after Finder has finished writing.
- **Show in Finder** (or **Show in Files**) in Settings turns the location off and on.

If it doesn't appear on the Mac, check System Settings → General → Login Items & Extensions → File Providers. **Reset Finder location** in Settings removes it and adds it again.

## Offline files

**Make available offline** on a file or folder keeps a copy on the device and updates it when it changes. **Available offline** lists what you've chosen and how much space it takes. The copies are stored encrypted.

## Versions, deletions and conflicts

- **Version history** on a file lists its earlier versions. You can open one, download it, or choose **Restore this version**.
- **History** lists the changes to your files over time. Open one to browse the files as they were, compare them with now, or choose **Restore this version** to take all of them back. Photos are left alone: they have their own History in the Photos app.
- **Lost & found** holds deleted files and folders. **Restore** puts them back where they were. **Delete** removes them from the server for good, if its owner allows that (`BUNKERLI_ALLOW_PERMANENT_DELETE` in [Self-hosting](self-hosting.md)).
- **Conflicts:** if a file changes on two devices at once, the app tries to keep both versions and lets you choose under Sync.

Deleting a file doesn't free space on the server by itself, because earlier versions still refer to it.

## Notes

Plain-text notes, saved as you type. You can pin a note to the top of the list. **Lock note** asks for Face ID, Touch ID or the device password before opening it. It is a lock on the screen only: the note isn't encrypted separately, and it can still be found through History.

There is no search, formatting or attachments in notes. An open note doesn't pick up a change from another device until you reopen it.

## Duplicates

Lists files with exactly the same content stored in more than one place. Identical content is meant to be stored once on the server, so deleting a copy mostly tidies your folders. Check which copy is marked to keep before you delete the others.

## Importing from Nextcloud

1. Open **Imports**, press **+** and enter your Nextcloud address.
2. Allow access in the browser. Nextcloud gives the app its own password, which you can revoke there; the app isn't meant to see yours.
3. Choose a folder, or import everything.

Files are copied into `Files/Nextcloud`, keeping their folders. Files others shared with you, old versions, the trash, shared links and empty folders are not copied. An interrupted import should carry on where it stopped. Keep your Nextcloud until you have checked the result.

## Mirrors

**Sync** can keep a second encrypted copy of the vault in an S3-compatible bucket you own, photos included. It also keeps your keys, sealed under your password and your recovery phrase. It is made by the same software, so it doesn't replace an independent backup.

## Signing out

**Sign out** signs this device out of both apps and deletes what they keep of the vault on it, offline files included. It isn't meant to change anything on the server. It warns you first if some changes haven't been sent yet, because those would be lost.

---

Bunkerli is provided as is, without warranty. This page describes the intended design, which the code may not match everywhere. See [Status and disclaimer](disclaimer.md).
