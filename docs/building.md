# Building from source

## Requirements

- Rust (stable) with `rustup target add aarch64-apple-darwin aarch64-apple-ios aarch64-apple-ios-sim`
- Xcode with the macOS and iOS SDKs (Apple silicon Mac)
- Docker, only to run the server in a container ([Self-hosting](self-hosting.md))
- Python 3.11+ (the list of places and the license notices)

## Data and models

The list of places is not in this repository either. `scripts/fetch-assets.sh` downloads about 3.5 MB from [GeoNames](https://www.geonames.org) (CC BY 4.0) and builds the list from it with `scripts/prepare-gazetteer.py`. It changes daily, so there is no checksum to compare it with, and two builds can differ slightly. `build_kit.sh` and `make_app.sh` run the script for you; run it yourself before building or testing the core. If you give your build to anyone, GeoNames' license asks you to credit them.

The models for face recognition and photo search are not part of Bunkerli. They are not in this repository or its releases. If you turn one of those features on (below), the same script downloads its model from whoever publishes it:

| Feature | Model | Publisher | Its license |
| --- | --- | --- | --- |
| Face recognition | SFace | [OpenCV Zoo](https://github.com/opencv/opencv_zoo/tree/main/models/face_recognition_sface) | Apache-2.0 |
| Photo search | TinyCLIP | [onnx-community on Hugging Face](https://huggingface.co/onnx-community/TinyCLIP-ViT-8M-16-Text-3M-YFCC15M-ONNX) | MIT |

They were trained on photo collections that have terms of their own, some limited to noncommercial research, and it is unsettled what that means for the models. Whether you may use them is for you to decide. Photo search also needs Python's `onnx` package, to prepare its model.

## Core and server

```sh
scripts/fetch-assets.sh
cd core && cargo test --workspace
cd backend/bunkerli-server && cargo test
```

Three tests in `bunkerli-photos` (`--test semantic`) read the photo search model's tokenizer, and are skipped when it hasn't been downloaded.

## Bunkerli Photos

Signing uses your Apple development team: copy `apps/apple/Local.xcconfig.example` to `Local.xcconfig` and fill it in. The apps' identifiers start with `com.bunkerli`. To sign them for a device with your own team, change them to a name your team can register.

The same file decides what the build carries. Left empty, the app has no face recognition and no photo search, and the sign-in screen always asks for the server's address. `BUNKERLI_FACE_RECOGNITION = YES` and `BUNKERLI_SEMANTIC_SEARCH = YES` turn the features on and add their models to the build; `BUNKERLI_DEFAULT_SERVER = your.server.example` makes that server the default, with the address field behind a button.

```sh
cd apps/apple
./build_kit.sh            # builds the core for every slice and generates the Swift bindings
swift build && ./make_app.sh
open .build/BunkerliPhotos.app
```

For iOS, open `apps/apple/iOS/BunkerliPhotos.xcodeproj` and run the **BunkerliPhotos App** scheme on a simulator or a connected iPhone.

## Bunkerli Drive

The files app is built the same way, from its own folder. Its core carries the shared one, so run both kit scripts:

```sh
(cd apps/apple && ./build_kit.sh)
cd apps/apple/Keep
./build_kit.sh
swift build --product BunkerliDrive && ./make_app.sh
open .build/BunkerliDrive.app
```

For iOS, open `apps/apple/Keep/iOS/BunkerliDrive.xcodeproj` and run the **BunkerliDrive App** scheme. [Bunkerli Drive](files.md) describes the app.

The location in Finder and the Files app appears only in a release build signed with your team: `swift build -c release --product BunkerliDrive && ./make_app.sh release` on the Mac, or the Release configuration in Xcode.

## Trying it locally

`scripts/test-server.sh` starts a throwaway server on temporary storage with an account filled with synthetic photos, and stops it when you do. Point the app at the address it prints.

## License notices

`scripts/generate-licenses.sh` regenerates `THIRD_PARTY_NOTICES.md` and `licenses/` (needs `cargo install --locked cargo-about --features cli`); `--check` fails when they are out of date.

---

Bunkerli is provided as is, without warranty. This page describes the intended design, which the code may not match everywhere. See [Status and disclaimer](disclaimer.md).
