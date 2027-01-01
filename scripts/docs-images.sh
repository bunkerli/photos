#!/usr/bin/env bash
# Turns the showcase screenshots (tests/ui/showcase, written to build/showcase) into the pictures in
# docs/images: JPEGs without metadata, 600 px wide from the phone, as captured from the Mac.
#   scripts/docs-images.sh [name...]
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
names=("$@")
if ((!${#names[@]})); then for f in build/showcase/*.png; do names+=("$(basename "$f" .png)"); done; fi
for name in "${names[@]}"; do
  [[ $name == *-desktop ]] && size=() || size=(--resampleWidth 600)
  sips -s format jpeg -s formatOptions 80 --matchTo '/System/Library/ColorSync/Profiles/sRGB Profile.icc' ${size[@]+"${size[@]}"} "build/showcase/$name.png" --out "docs/images/$name.jpg" >/dev/null
  exiftool -q -overwrite_original -all= "docs/images/$name.jpg"
done
