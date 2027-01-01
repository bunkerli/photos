#!/usr/bin/env bash
# Fails when a tree about to be published holds personal data, code outside the release's scope or
# secrets. Looks at file contents (binaries too), file paths, media tags, commits and any --text
# given. A hit is reported by file, line and pattern number only, so a public CI log never repeats
# what it found.
#   scripts/check-public.sh [--deny FILE] [--text STRING]... [--rev REV] <dir>
# --rev checks the commits REV reaches instead of every ref's (the pre-push hook: what is pushed).
# In a git repository the files are the ones git tracks or would add; elsewhere every file.
# Patterns (ripgrep regexes) come from --deny, $BUNKERLI_DENY_FILE or $BUNKERLI_DENY_PATTERNS (the
# file's text, for a CI secret): [personal] ones match in any case anywhere; [scope] ones match as
# written and fail outside Markdown, warn in it; [scope-paths] ones fail on file paths only. Media
# listed in scripts/public-media-allow.txt may carry camera, author and location tags. Needs
# ripgrep, exiftool and gitleaks (BUNKERLI_SKIP_SECRETS=1 goes without gitleaks).
set -euo pipefail

deny_file=${BUNKERLI_DENY_FILE:-}
texts=()
rev=
while [ $# -gt 0 ]; do
  case "$1" in
    --deny) deny_file=$2; shift 2 ;;
    --text) texts+=("$2"); shift 2 ;;
    --rev) rev=$2; shift 2 ;;
    -*) echo "unknown option $1" >&2; exit 2 ;;
    *) break ;;
  esac
done
[ $# -eq 1 ] || { echo 'usage: scripts/check-public.sh [--deny FILE] [--text STRING]... [--rev REV] <dir>' >&2; exit 2; }
dir=$(cd "$1" && pwd -P)
for tool in rg exiftool; do
  command -v "$tool" >/dev/null || { echo "$tool is not installed" >&2; exit 2; }
done

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [ -n "$deny_file" ]; then cat "$deny_file" >"$work/deny"
elif [ -n "${BUNKERLI_DENY_PATTERNS:-}" ]; then printf '%s\n' "$BUNKERLI_DENY_PATTERNS" >"$work/deny"
else echo 'no patterns: pass --deny FILE or set BUNKERLI_DENY_FILE or BUNKERLI_DENY_PATTERNS' >&2; exit 2
fi
section() { awk -v want="[$1]" '{ sub(/\r$/, "") } /^\[/ { on = ($0 == want); next } on && NF && !/^#/' "$work/deny"; }
section personal >"$work/personal"
section scope >"$work/scope"
section scope-paths >"$work/scope-paths"
[ -s "$work/personal" ] || { echo 'the patterns have no [personal] section' >&2; exit 2; }

cd "$dir"
in_git=0
if [ "$(git rev-parse --show-toplevel 2>/dev/null)" = "$dir" ]; then
  in_git=1
  git ls-files -z -co --exclude-standard | while IFS= read -r -d '' f; do
    if [ -f "$f" ]; then printf '%s\0' "$f"; fi
  done >"$work/listed"
else
  find . \( -type f -o -type l \) ! -path './.git/*' -print0 >"$work/listed"
fi
tr '\0' '\n' <"$work/listed" >"$work/paths"
# Contents are read from regular files only: git publishes a symlink as its target path, not the
# file it points to (the paths above still include it).
while IFS= read -r -d '' f; do
  if [ ! -L "$f" ]; then printf '%s\0' "$f"; fi
done <"$work/listed" >"$work/files"
echo "Checking $(wc -l <"$work/paths" | tr -d ' ') files in $dir"

fail=0
problem() { echo "  $*"; fail=1; }

# "file:line" for every line of the listed files that matches $2 (rg flags in $1).
hits() {
  xargs -0 rg $1 -a -n -o --no-heading --with-filename --no-messages -e "$2" -- <"$work/files" \
    | cut -d: -f1,2 | sort -u || true
}
# Turns "file:line" pairs into one line per file and prints them under $2; $1 is fail or warn.
report() {
  awk -F: '{ n[$1]++; if (n[$1] <= 5) l[$1] = l[$1] (n[$1] > 1 ? "," : "") $2 }
    END { for (f in n) printf "%s: line %s%s\n", f, l[f], (n[f] > 5 ? " and " n[f] - 5 " more" : "") }' \
    | sort >"$work/out"
  if [ -s "$work/out" ]; then
    if [ "$1" = fail ]; then fail=1; fi
    awk -v p="  $2: " '{ print p $0 }' "$work/out"
  fi
}

echo 'Personal data in contents and paths'
i=0
while IFS= read -r pat; do
  i=$((i + 1))
  hits -i "$pat" >"$work/raw"
  report fail "personal #$i" <"$work/raw"
  rg -i -N -r '***' -e "$pat" "$work/paths" >"$work/out" || true
  if [ -s "$work/out" ]; then fail=1; awk -v p="  personal #$i in path: " '{ print p $0 }' "$work/out"; fi
done <"$work/personal"

echo 'Media tags'
grep -iE '\.(jpe?g|png|gif|webp|heic|heif|avif|tiff?|dng|cr2|nef|arw|mov|mp4|m4v|webm|avi|mkv|pdf)$' "$work/paths" >"$work/media" || true
if [ -s "$work/media" ]; then
  sed 's|^\./||' "$work/media" >"$work/media-rel"
  grep -v '^#' scripts/public-media-allow.txt 2>/dev/null | grep . >"$work/allow" || true
  tags='Make GPSLatitude Artist Creator Author XPAuthor OwnerName CameraOwnerName SerialNumber InternalSerialNumber BodySerialNumber LensSerialNumber Copyright Rights By-line'
  set -f
  args=()
  for t in $tags; do args+=("-$t"); done
  set +f
  exiftool -q -q -m -T -Directory -FileName "${args[@]}" -@ "$work/media" >"$work/tags" 2>/dev/null || true
  awk -F'\t' -v allow="$work/allow" -v names="$tags" '
    BEGIN { while ((getline l < allow) > 0) ok[l] = 1; split(names, name, " ") }
    { path = $1 "/" $2; sub(/^\.\//, "", path); if (path in ok) next
      found = ""; for (i = 3; i <= NF; i++) if ($i != "-" && $i != "") found = found " " name[i - 2]
      if (found != "") print path ":" found }' "$work/tags" >"$work/out"
  if [ -s "$work/out" ]; then fail=1; awk '{ print "  identifying tags in " $0 }' "$work/out"; fi
  exiftool -q -q -m -a -s -G1 -@ "$work/media" 2>/dev/null \
    | awk -v first="$(head -n 1 "$work/media-rel")" 'BEGIN { f = first } /^======== / { f = substr($0, 10); sub(/^\.\//, "", f); next } { print f "\t" $0 }' \
      >"$work/alltags" || true
  i=0
  while IFS= read -r pat; do
    i=$((i + 1))
    rg -i -e "$pat" "$work/alltags" | cut -f1 | sort -u >"$work/out" || true
    if [ -s "$work/out" ]; then fail=1; awk -v p="  personal #$i in the tags of " '{ print p $0 }' "$work/out"; fi
  done <"$work/personal"
fi

echo 'Commits and given text'
if [ "$in_git" = 1 ] && git rev-parse -q --verify HEAD >/dev/null; then
  if [ -n "$rev" ]; then
    git rev-list "$rev" >"$work/commits"
    : >"$work/tags-refs"
  else
    git rev-list --all >"$work/commits"
    git for-each-ref --format='%(refname)' refs/tags >"$work/tags-refs"
  fi
  i=0
  while IFS= read -r pat; do
    i=$((i + 1))
    while IFS= read -r c; do
      if git show -s --format='%an%n%ae%n%cn%n%ce%n%B' "$c" | rg -qi -e "$pat"; then problem "personal #$i in commit $c"; fi
    done <"$work/commits"
    while IFS= read -r t; do
      if git for-each-ref --format='%(taggername)%0a%(taggeremail)%0a%(contents)' "$t" | rg -qi -e "$pat"; then problem "personal #$i in tag $t"; fi
    done <"$work/tags-refs"
  done <"$work/personal"
fi
k=0
for t in ${texts[@]+"${texts[@]}"}; do
  k=$((k + 1))
  i=0
  while IFS= read -r pat; do
    i=$((i + 1))
    if printf '%s' "$t" | rg -qi -e "$pat"; then problem "personal #$i in --text #$k"; fi
  done <"$work/personal"
done

echo 'Out of scope'
i=0
while IFS= read -r pat; do
  i=$((i + 1))
  hits '' "$pat" >"$work/scope-hits"
  grep -v '\.md:' "$work/scope-hits" >"$work/raw" || true
  report fail "scope #$i" <"$work/raw"
  grep '\.md:' "$work/scope-hits" >"$work/raw" || true
  report warn "scope #$i (warning, Markdown)" <"$work/raw"
  rg -N -e "$pat" "$work/paths" >"$work/out" || true
  if [ -s "$work/out" ]; then fail=1; awk -v p="  scope #$i in path: " '{ print p $0 }' "$work/out"; fi
done <"$work/scope"
i=0
while IFS= read -r pat; do
  i=$((i + 1))
  rg -N -e "$pat" "$work/paths" >"$work/out" || true
  if [ -s "$work/out" ]; then fail=1; awk -v p="  scope path #$i: " '{ print p $0 }' "$work/out"; fi
done <"$work/scope-paths"

echo 'Secrets'
if command -v gitleaks >/dev/null; then
  if gitleaks dir --help >/dev/null 2>&1; then
    gitleaks dir --redact --no-banner --exit-code 1 "$dir" || problem 'gitleaks found secrets in the files'
  else
    gitleaks detect --no-git --redact --no-banner --exit-code 1 --source "$dir" || problem 'gitleaks found secrets in the files'
  fi
  if [ "$in_git" = 1 ] && git rev-parse -q --verify HEAD >/dev/null; then
    gitleaks git --redact --no-banner --exit-code 1 "$dir" 2>/dev/null \
      || gitleaks detect --redact --no-banner --exit-code 1 --source "$dir" \
      || problem 'gitleaks found secrets in the history'
  fi
elif [ "${BUNKERLI_SKIP_SECRETS:-}" = 1 ]; then
  echo '  WARNING: gitleaks is not installed; secrets were not checked'
else
  problem 'gitleaks is not installed (brew install gitleaks); BUNKERLI_SKIP_SECRETS=1 goes without it'
fi

if [ "$fail" = 0 ]; then echo 'Clean.'; else echo 'Not safe to publish.'; exit 1; fi
