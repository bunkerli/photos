#!/usr/bin/env bash
set -euo pipefail

# Xcode Run Script phase: builds the native engine as a static library for the
# platform and every architecture being built, combines them, and puts the
# result where the Runner target links it from
# ($SRCROOT/Rust/<platform>/libbunkerli_core.a, or $BUNKERLI_RUST_OUT when set — each
# target keeps its own copy so their build steps never declare the same output). Cargo only rebuilds what changed.
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
CORE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PLATFORM="${PLATFORM_NAME:-macosx}"

libs=()
for arch in ${ARCHS:-arm64}; do
  case "$PLATFORM/$arch" in
    iphoneos/arm64) target="aarch64-apple-ios" ;;
    iphonesimulator/arm64) target="aarch64-apple-ios-sim" ;;
    iphonesimulator/x86_64) target="x86_64-apple-ios" ;;
    macosx/arm64) target="aarch64-apple-darwin" ;;
    macosx/x86_64) target="x86_64-apple-darwin" ;;
    *) echo "error: unsupported platform/architecture $PLATFORM/$arch" >&2; exit 1 ;;
  esac
  cargo build --release --manifest-path "$CORE_DIR/Cargo.toml" --target "$target" -p bunkerli-core
  libs+=("$CORE_DIR/target/$target/release/libbunkerli_core.a")
done

OUT="${BUNKERLI_RUST_OUT:-${SRCROOT}/Rust/${PLATFORM}}"
mkdir -p "$OUT"
if [ "${#libs[@]}" -eq 1 ]; then
  cp "${libs[0]}" "$OUT/libbunkerli_core.a"
else
  lipo -create "${libs[@]}" -output "$OUT/libbunkerli_core.a"
fi
