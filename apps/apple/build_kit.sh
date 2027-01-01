#!/bin/sh
# Builds the Rust core for macOS, iOS and the iOS simulator as one XCFramework of the static
# library (lib/BunkerliCore.xcframework) and generates its Swift bindings into BunkerliKit, with their
# C header in bunkerli_apiFFI. `--mac` builds the macOS slice only and `--sim` the macOS and
# simulator slices, for a quicker turn while trying the apps; `--dev-run` builds with the `dev-run`
# Cargo profile (optimised, but incremental and on all cores) instead of release.
# Another app's API crate, which carries bunkerli-api, builds through this too: KIT_CRATE names it,
# KIT_FRAMEWORK the XCFramework to write, and KIT_OUT a folder that gets every crate's bindings.
set -e
# The macOS minimum goes to the C code built for the app only: MACOSX_DEPLOYMENT_TARGET would
# reach the host's proc macros too, and with it this linker makes dylibs macOS will not load
# ("mis-aligned LINKEDIT string pool"). Rust's own code defaults to an older minimum.
export CFLAGS_aarch64_apple_darwin="-mmacosx-version-min=14.0"
export IPHONEOS_DEPLOYMENT_TARGET=17.0
cd "$(dirname "$0")"
CORE=../../core
../../scripts/fetch-assets.sh
CRATE=${KIT_CRATE:-bunkerli-api}
LIB=lib$(echo "$CRATE" | tr - _)
FRAMEWORK=${KIT_FRAMEWORK:-lib/BunkerliCore.xcframework}
TARGETS="aarch64-apple-darwin aarch64-apple-ios aarch64-apple-ios-sim"
PROFILE=release
for arg in "$@"; do
  case "$arg" in
    --mac) TARGETS="aarch64-apple-darwin" ;;
    --sim) TARGETS="aarch64-apple-darwin aarch64-apple-ios-sim" ;;
    --dev-run) PROFILE=dev-run ;;
  esac
done
for target in $TARGETS; do
  (cd $CORE && cargo build --profile "$PROFILE" -p "$CRATE" --target "$target")
done

# The bindings come from the macOS slice's own library: every set of targets has it.
OUT=$(mktemp -d)
(cd $CORE && cargo run -q --release -p uniffi-bindgen -- generate --library "target/aarch64-apple-darwin/$PROFILE/$LIB.dylib" --language swift --out-dir "$OUT")
# Every call made on the main thread is timed in dev runs (FfiTiming.swift).
for f in "$OUT"/*.swift; do perl time_ffi_calls.pl "$f" || exit 1; done
mkdir -p Sources/BunkerliKit
cp "$OUT/bunkerli_api.swift" Sources/BunkerliKit/bunkerli_api.swift
mkdir -p Sources/bunkerli_apiFFI/include
cp "$OUT/bunkerli_apiFFI.h" Sources/bunkerli_apiFFI/include/bunkerli_apiFFI.h
[ -z "$KIT_OUT" ] || cp "$OUT"/*.swift "$OUT"/*.h "$KIT_OUT/"

ARGS=""
for target in $TARGETS; do
  ARGS="$ARGS -library $CORE/target/$target/$PROFILE/$LIB.a"
done
rm -rf "$FRAMEWORK"
mkdir -p "$(dirname "$FRAMEWORK")"
xcodebuild -create-xcframework $ARGS -output "$FRAMEWORK" >/dev/null
# Xcode rejects an unsigned XCFramework; KIT_SIGN_IDENTITY overrides the first local signing identity.
IDENTITY=${KIT_SIGN_IDENTITY:-$(security find-identity -v -p codesigning | awk -F'"' 'NR==1 && /"/ { print $2 }')}
codesign --force --timestamp=none --sign "${IDENTITY:--}" "$FRAMEWORK"
rm -rf "$OUT"
echo "built $(basename "$FRAMEWORK"): $(du -sh "$FRAMEWORK" | cut -f1)"
