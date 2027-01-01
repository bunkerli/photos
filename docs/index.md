# Reference

Technical notes on Bunkerli: how it is meant to work, the security design, the protocol and the stored formats. Only source code is published: to try it, you [build the apps](building.md) and [the server](self-hosting.md) yourself.

Bunkerli Photos aims to be a photo library for macOS and iOS that encrypts on the device, backed by a server you run yourself. The server is designed to hold encrypted blobs and a log of versions, and not to need to read photos, file names, dates or faces. Bunkerli Drive aims to do the same for files and notes.

## Guides

- [Bunkerli Photos](photos.md)
- [Bunkerli Drive](files.md), the files app
- [Self-hosting](self-hosting.md) and [Building from source](building.md)
- [Features](features.md), in screenshots

## Goals

- **Private:** keys are derived from your password on the device. See [Security design](security.md), including what the server does see.
- **Versioned:** changes are recorded as commits, so that earlier states can be restored.
- **Local:** faces, search by description, trips and duplicates are worked out on your devices.
- **Simple to host:** one container, with Caddy or Tailscale in front for HTTPS. See [Self-hosting](self-hosting.md).

## Parts

| Part | Where | What |
| --- | --- | --- |
| Core | `core/` | Rust: encryption, chunking, trees, sync, the local store, photo features |
| Server | `backend/` | Rust API (`bunkerli-server`): accounts, blobs, commit log |
| Bunkerli Photos, Bunkerli Drive | `apps/apple/` | SwiftUI apps for macOS 14+ and iOS 17+, on the core through UniFFI |
| Bunkerli Photos in Flutter | `apps/flutter/` | An experimental version for Android, Windows and Linux |
| UI tests | `tests/ui/` | Appium specs run against the apps |

## License

Source-available under the PolyForm Noncommercial License 1.0.0: you may use, change and share it for noncommercial purposes. No warranty. Third-party components keep their own licenses (`THIRD_PARTY_NOTICES.md`).

---

Bunkerli is provided as is, without warranty. This page describes the intended design, which the code may not match everywhere. See [Status and disclaimer](disclaimer.md).
