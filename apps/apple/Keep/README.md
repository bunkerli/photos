# Bunkerli Drive for macOS and iOS

Experimental, and provided without warranty; see [Status and disclaimer](../../../docs/disclaimer.md).

Drive is its own Swift package over BunkerliKit and BunkerliUI from `..`, and links its own core: `bunkerli-keep-api`, which carries `bunkerli-api` (`build_kit.sh` builds `lib/BunkerliDriveCore.xcframework` and generates `Sources/BunkerliDriveKit`). Photos' README covers the rest, and [the guide](../../../docs/files.md) describes the app.

- Run: `./build_kit.sh --mac --dev-run && swift build --product BunkerliDrive && ./make_app.sh`, then `.build/BunkerliDrive.app/Contents/MacOS/BunkerliDrive` for its log in the terminal. `make_app.sh` wraps the Finder extension and its error UI into the bundle and registers them.
- iPhone: `./build_kit.sh`, then the **BunkerliDrive App** scheme of `iOS/BunkerliDrive.xcodeproj` in Xcode.
- UI tests: `APP_DIR=apps/apple/Keep tests/ui/run.sh ios|mac` (`ui-test.env`).
