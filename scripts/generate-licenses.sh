#!/usr/bin/env bash
set -euo pipefail

# Regenerates THIRD_PARTY_NOTICES.md and licenses/rust.txt: the Rust crates bunkerli-api links into
# Bunkerli Photos (cargo-about, core/about.toml) and the ones bunkerli-server links
# (backend/bunkerli-server/about.toml), the ones only the Flutter app adds through bunkerli_dart
# (apps/flutter/rust/about.toml), the Swift pins in apps/apple/Package.resolved and the models
# and data in licenses/assets.toml.
#   scripts/generate-licenses.sh          write them
#   scripts/generate-licenses.sh --check  fail when they are out of date (CI, export-public.sh)
# Needs cargo-about (`cargo install --locked cargo-about --features cli`) and python3.
cd "$(dirname "${BASH_SOURCE[0]}")/.."
check=0
[[ ${1:-} == --check ]] && check=1
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

(cd core && cargo fetch --locked -q \
  && cargo about generate --format json --offline --locked --fail -m crates/bunkerli-api/Cargo.toml -o "$work/rust.json" 2>"$work/about.log") \
  || { cat "$work/about.log" >&2; exit 1; }
(cd backend/bunkerli-server && cargo fetch --locked -q \
  && cargo about generate --format json --offline --locked --fail -o "$work/server.json" 2>"$work/about.log") \
  || { cat "$work/about.log" >&2; exit 1; }
(cd apps/flutter/rust && cargo fetch --locked -q \
  && cargo about generate --format json --offline --locked --fail -o "$work/flutter.json" 2>"$work/about.log") \
  || { cat "$work/about.log" >&2; exit 1; }
python3 -I scripts/render-notices.py --root . --rust "$work/rust.json" --server "$work/server.json" \
  --flutter "$work/flutter.json" --out "$work/out"

stale=0
for f in THIRD_PARTY_NOTICES.md licenses/rust.txt; do
  if [[ $check == 1 ]]; then
    cmp -s "$f" "$work/out/$f" || { echo "$f is out of date: run scripts/generate-licenses.sh" >&2; stale=1; }
  else
    cp "$work/out/$f" "$f"
  fi
done
exit "$stale"
