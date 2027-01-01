#!/usr/bin/env bash
set -euo pipefail

# Builds the native engine for this machine, for `flutter test` and local runs.
# The app targets (iOS, macOS) build it through Xcode; see ios/ and macos/.
cd "$(dirname "${BASH_SOURCE[0]}")"
cargo build --release
echo "core/target/release/libbunkerli_core.dylib"
