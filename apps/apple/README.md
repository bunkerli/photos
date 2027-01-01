# Bunkerli Photos for macOS and iOS

Experimental, and provided without warranty; see [Status and disclaimer](../../docs/disclaimer.md).

SwiftUI shell, AppKit collection-view grid, Rust core through UniFFI bindings.

The data the app needs is not in git: `scripts/fetch-assets.sh` puts it in place (`build_kit.sh` and `make_app.sh` run it), with the models of any feature `Local.xcconfig` turns on ([Building from source](../../docs/building.md)). Signing uses your Apple development team: copy `Local.xcconfig.example` to `Local.xcconfig` and fill it in, or let `team.sh` take it from your Apple Development certificate.

```sh
./build_kit.sh          # builds the Rust core (release, every slice) and generates BunkerliKit's Swift bindings
./build_kit.sh --mac --dev-run   # only the macOS slice, with the incremental `dev-run` profile
swift build && ./make_app.sh     # builds the app and wraps it in .build/BunkerliPhotos.app
.build/BunkerliPhotos.app/Contents/MacOS/BunkerliPhotos   # runs it with its log in this terminal
```

Try it against a local server (see `backend/`), with synthetic photos:

```sh
# 1. a server on :5080 (storage in a temp folder); scripts/test-server.sh does 1 and 2 on :5181 and stops the server when you stop it
cd backend/bunkerli-server && cargo build --release && BUNKERLI_ENVIRONMENT=Development BUNKERLI_LISTEN=127.0.0.1:5080 BUNKERLI_STORAGE_ROOT=/tmp/bunkerli BUNKERLI_BLOB_ROOT=/tmp/bunkerli Accounts__AcceptAnyInviteCode=true RateLimits__Enabled=false target/release/bunkerli-server
# 2. an account with 2500 photos
cd core && cargo run --release -p bunkerli-photos --bin bunkerli_seed -- http://127.0.0.1:5080 demo demo-password-1 2500
# 2b. an account whose photos have places (home and two trips), for Trips and the Map
cd core && cargo run --release -p bunkerli-photos --bin bunkerli_seed -- http://127.0.0.1:5080 trips trips-password-1 2500 --located
# 2c. an account (one seeded photo) for device backup on the iOS simulator (add photos with `xcrun simctl addmedia booted <files>`)
cd core && cargo run --release -p bunkerli-photos --bin bunkerli_seed -- http://127.0.0.1:5080 backup backup-password-060419 1
# 2d. add a live photo (still + the .mov of the same name beside it) or a video to an account
cd core && cargo run --release -p bunkerli-photos --bin bunkerli_seed -- http://127.0.0.1:5080 demo demo-password-1 0 --live /path/IMG.jpg --video /path/clip.mp4
# 3. the app
cd apps/apple && swift build && ./make_app.sh && BUNKERLI_DEV="--auto http://127.0.0.1:5080 demo demo-password-1" .build/BunkerliPhotos.app/Contents/MacOS/BunkerliPhotos
```

On your iPhone: run `./build_kit.sh` (it builds the core's device slice), open `iOS/BunkerliPhotos.xcodeproj`, and run the **BunkerliPhotos App** scheme on the connected iPhone with your team. The first install needs the device unlocked, Developer Mode on, and the developer profile trusted in Settings → General → VPN & Device Management.

On this Mac: `./build_kit.sh --mac && swift build -c release --product BunkerliPhotos && ./make_app.sh release` makes a Release app and prints its path; copy it to `/Applications/Bunkerli Photos.app`.

Checks without a screen: `--selftest <server> <user> <pass>` (headless, exits non-zero on failure) and
`--snapshot out.png [seconds] [scroll px]` (renders the window to a PNG).
Double-click a photo to open it (arrow keys move, Esc closes); the slider sets the photo size.

## Testing end to end from the window

Launch `.build/debug/BunkerliPhotos` (no arguments), choose **Create account** (server defaults to
`http://127.0.0.1:5080`). Signing out and signing back in with the same password opens the same library.
`--register` with `--auto` or `--selftest` does the same from the command line.


Dev options (`--auto`, `--snapshot`, `--selftest`, `--history`, `--scrollers` …) work on the command line too: macOS takes bare words there as files to open and then opens no window, so the app restarts itself with them moved into the `BUNKERLI_DEV` environment variable. Run the app from the bundle `make_app.sh` makes so it is drawn in the current system style (the build links against the real SDK, see `Package.swift`).

A run with dev options (`--auto`, `--snapshot`, `--selftest` …) uses its own data folder (`Bunkerli Photos Dev`) and its own Keychain item, so signing in as any account there never replaces the session of the app you use.
