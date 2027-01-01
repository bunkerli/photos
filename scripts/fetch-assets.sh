#!/usr/bin/env bash
set -euo pipefail

# Puts the files the build needs but git does not hold (scripts/assets.txt) in place, checking each
# against its sha256 if it has one; files already there and matching are kept. Everything comes from
# its publisher: no release of ours carries any of it. Place names are built from GeoNames' dump
# (scripts/prepare-gazetteer.py; delete cities.bin to build it from today's). The face and search
# models are fetched only when BUNKERLI_FACE_RECOGNITION or BUNKERLI_SEMANTIC_SEARCH is YES (the
# environment or apps/apple/Local.xcconfig). The search model needs Python with the `onnx` package
# (BUNKERLI_PYTHON picks the Python).
# Sources and licences: THIRD_PARTY_NOTICES.md.
cd "$(dirname "${BASH_SOURCE[0]}")/.."
PYTHON=${BUNKERLI_PYTHON:-python3}
sha() { if command -v shasum >/dev/null; then shasum -a 256 "$1"; else sha256sum "$1"; fi | cut -d' ' -f1; }
here() { [[ -f $1 ]] && [[ $2 == - || $(sha "$1") == "$2" ]]; }
on() { case "$(sh apps/apple/build_setting.sh "$1")" in YES|yes|true|1) return 0 ;; esac; return 1; }
download() {
  mkdir -p "$(dirname "$3")"
  curl -fsSL "$1" -o "$3.part"
  local got
  got=$(sha "$3.part")
  [[ $got == "$2" ]] || { rm -f "$3.part"; echo "$1: expected sha256 $2, got $got" >&2; exit 1; }
  mv "$3.part" "$3"
  echo "fetched $3"
}
prepare() {
  "$PYTHON" -c 'import onnx' 2>/dev/null || {
    echo "BUNKERLI_SEMANTIC_SEARCH needs Python's onnx package to prepare the search model: $PYTHON -m pip install onnx" >&2
    exit 1
  }
  "$PYTHON" scripts/prepare-semantic-model.py models/semantic --runtime-bundle
}
while read -r want path from setting; do
  [[ -z $want || $want == \#* ]] && continue
  [[ $setting == - ]] || on "$setting" || continue
  here "$path" "$want" && continue
  case "$from" in
    geonames) "$PYTHON" scripts/prepare-gazetteer.py ;;
    prepare)
      prepare
      here "$path" "$want" || { echo "$path: the prepared file does not match its sha256" >&2; exit 1; } ;;
    *) download "$from" "$want" "$path" ;;
  esac
done <scripts/assets.txt
