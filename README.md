# Bunkerli

Bunkerli is a self-hosted photo library (Bunkerli Photos) and file store (Bunkerli Drive) for macOS and iOS. Files are encrypted on your own devices before they are uploaded, and the server is designed to store data it can't read.

Native SwiftUI apps share one Rust core, which handles encryption, content-defined chunking, sync and the local indexes. The server is a small Rust service in a single container.

## Why I'm building it

I'm a homelab enthusiast, and I've used Nextcloud, Immich and Borg, which are all fantastic. Although I'm hardly the first person to have this idea, with how powerful our devices are, we should be able to have most of the features of these apps without requiring much server power.

## Features

In screenshots: [Features](docs/features.md).

- **Encryption on the device.** The server is meant to hold only data it can't read, plus some metadata it does see: usernames, sizes, times and how much you transfer. See [what the server is designed to see](docs/security.md).
- **Simple server**: just hosts blobs and has sqlite to look up the blobs efficiently.
- **Native apps** in SwiftUI over a shared Rust core.
- **Working offline**, with changes saved on the device and synced later.
- **Keeping history**, so that earlier versions can be restored and conflicting edits aren't silently dropped.
- **Mirrors**: a second encrypted copy in an S3-compatible bucket.
- **Automatic deduplication**: every file added is checked for duplicates, so storing it again costs little.

| Photos: timeline | Photos: one photo | Files |
| --- | --- | --- |
| ![The photo timeline on an iPhone](docs/images/photos-timeline.jpg) | ![A photo open in the viewer](docs/images/photos-viewer.jpg) | ![The list of files and folders on an iPhone](docs/images/files-list.jpg) |
| ![The photo timeline in a desktop window](docs/images/photos-timeline-desktop.jpg) | ![A photo open in a desktop window](docs/images/photos-viewer-desktop.jpg) | ![The list of files and folders on a Mac](docs/images/files-list-desktop.jpg) |

*Screenshots from the automated tests, with made-up data. Top: an iPhone simulator. Bottom: a Mac.*

**Photos**: uploading a phone's photo library, albums, stacks, a map, finding duplicates, separate Archive and Hidden libraries, and optional face recognition and search that run on the device. Those last two are left out unless you turn them on when building: they need models made by others, which [the build then downloads](docs/building.md). [More about Photos](docs/photos.md).

**Drive**: a location in Finder and the iOS Files app, version history, storing identical content once, and keeping chosen files offline. [More about the files app](docs/files.md).

There is also an experimental Flutter version of Photos (`apps/flutter`) aimed at Android, Windows and Linux. It has had even less testing.

## How it works

Files are split into chunks, encrypted and stored on the server as blobs. The server keeps its metadata in SQLite or PostgreSQL; the apps keep local SQLite indexes so they can draw quickly. Photos fetches ahead aggressively, so it uses a lot of data.

The encryption uses established primitives (Argon2id, XChaCha20-Poly1305, HKDF, X25519, BLAKE3) from existing Rust crates. How they are combined is my own design and has not been independently audited. The [security design](docs/security.md), [stored formats](docs/formats.md) and [server records](docs/server-records.md) describe the intent in detail.

The photo grid keeps its metadata in memory, so very large libraries are untested and will probably be slow.

More documentation is in [docs](docs/index.md).

## Trying it

This is source code only: you build the apps and the server yourself. Start with test data, and keep a separate copy of anything important ([Status and disclaimer](docs/disclaimer.md)).

You need Docker for the server:

```sh
cd backend/selfhost
cp .env.example .env
docker compose up -d --build
```

It should answer on `http://localhost:8080`. **Anyone who can reach it can create an account** until you set `BUNKERLI_INVITE_CODE` or `BUNKERLI_ALLOW_REGISTRATION=false` in `.env`. I'd advise against putting it on the open internet. [Self-hosting](docs/self-hosting.md) has more. For the apps, see [Building from source](docs/building.md).

I don't run a Bunkerli service for anyone else. If you run a server, you are responsible for it and for whatever is stored on it.

## License

Source-available under the [PolyForm Noncommercial License 1.0.0](LICENSE): you may use, change and share Bunkerli for any noncommercial purpose. Commercial use isn't allowed. The LICENSE is what counts, not this summary. The apps also show an [end-user agreement](core/crates/bunkerli-core/eula.md). Third-party components keep their own licenses: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Required Notice: Copyright bunkerli (https://github.com/bunkerli/photos)

Bunkerli is not affiliated with, endorsed by or sponsored by any company or project named in this repository. Their names and trademarks belong to their owners.

## Status and disclaimer

Bunkerli is a personal project under active development. It was developed with AI tools and has not been independently audited, including its encryption. It may lose, corrupt or expose data, and stored formats may change, so it does not replace a backup. There is no commitment to support or fixes.

It is provided as is, without any warranty, and you use it at your own risk. As far as the law allows, the author isn't liable for any damages arising from it. Please read the full [Status and disclaimer](docs/disclaimer.md) before using it.
