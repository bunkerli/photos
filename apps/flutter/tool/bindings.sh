#!/bin/sh
# Regenerates the Dart bindings of bunkerli-api after the core's API changes, and the Kotlin
# bindings of bunkerli-keep-api the Android Files provider uses.
set -e
cd "$(dirname "$0")/.."
(cd ../../core && cargo build -q --release -p bunkerli-keep-api --lib \
  && cargo run -q --release -p uniffi-bindgen -- generate --library target/release/libbunkerli_keep_api.$( [ "$(uname)" = Darwin ] && echo dylib || echo so) \
    --language kotlin --no-format --out-dir ../apps/flutter/android/app/src/main/kotlin)
(cd rust && cargo run -q -p bunkerli-bindgen -- ../../../core/crates/bunkerli-api/src src bindgen/sync.txt)
flutter_rust_bridge_codegen generate 2>&1 | grep -E 'ERROR|panicked' || true
