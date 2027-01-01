#!/bin/sh
# Puts the search model in the app's assets when BUNKERLI_SEMANTIC_SEARCH is YES (the environment or
# apps/apple/Local.xcconfig), takes it out otherwise, and prints the flags to build with:
#   flutter build macos $(tool/models.sh)
# Without it there is no face recognition and no photo search.
set -e
cd "$(dirname "$0")/.."
on() { case "$(sh ../apple/build_setting.sh "$1")" in YES|yes|true|1) return 0 ;; esac; return 1; }
for f in image.onnx text.onnx tokenizer.json; do
  rm -f "assets/semantic/$f"
  ! on BUNKERLI_SEMANTIC_SEARCH || cp "../../models/semantic/$f" "assets/semantic/$f"
done
! on BUNKERLI_FACE_RECOGNITION || printf '%s ' --dart-define=BUNKERLI_FACE_RECOGNITION=true
! on BUNKERLI_SEMANTIC_SEARCH || printf '%s ' --dart-define=BUNKERLI_SEMANTIC_SEARCH=true
