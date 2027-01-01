#!/usr/bin/env bash
set -euo pipefail

# Starts a throwaway local server for trying or testing the apps: a Development backend on
# temporary storage and an account made and filled with synthetic photos by `bunkerli-seed` (the
# real core). Never touches a real vault or server.
#   scripts/test-server.sh [--run <command...>]
# Without --run it serves until stopped. With --run it runs the command (API_URL, WEB_USER and
# WEB_PASSWORD in its environment) and stops the server after it. API_PORT (5181) and PHOTOS
# (3000) change the port and how many photos the account gets, SEED_SPACING_HOURS (1) how far
# apart they are. The seeded storage is kept per photo
# count and seed revision (a hash of the seed's sources, so a changed seed seeds again) in
# ~/Library/Caches/bunkerli-test-server and cloned into each run, so only the first run seeds;
# FRESH=1 seeds again (after a change to the server's storage).
cd "$(dirname "${BASH_SOURCE[0]}")/.."
command=()
if [[ "${1:-}" == "--run" ]]; then shift; command=("$@"); fi
api_port="${API_PORT:-5181}"
photos="${PHOTOS:-3000}"
spacing="${SEED_SPACING_HOURS:-1}"
export WEB_USER=demo WEB_PASSWORD=demo-password-1
work="$(mktemp -d)"
seed_rev="$(cat core/crates/bunkerli-photos/src/seed.rs core/crates/bunkerli-photos/src/seed/*.rs core/crates/bunkerli-photos/src/bin/bunkerli_seed.rs scripts/test-server.sh | shasum | cut -c1-10)"
# SEED_ARGS adds bunkerli-seed arguments (`--video <file>`, `--live <still>`); they key the snapshot too.
[[ -n ${SEED_ARGS:-} ]] && seed_rev="$seed_rev-$(echo "$SEED_ARGS" | shasum | cut -c1-6)"
snapshot="${XDG_CACHE_HOME:-$HOME/Library/Caches}/bunkerli-test-server/photos-$photos-h$spacing-$seed_rev"
server=
cleanup() { [[ -z $server ]] || kill "$server" 2>/dev/null || true; rm -rf "$work"; }
trap cleanup EXIT

[[ -z ${FRESH:-} ]] || rm -rf "$snapshot"
if [[ -d $snapshot ]]; then
  cp -Rc "$snapshot" "$work/data" 2>/dev/null || cp -R "$snapshot" "$work/data"
else
  (cd core && cargo build -q --release -p bunkerli-photos --bin bunkerli_seed)
fi

(cd backend/bunkerli-server && cargo build -q --release)

start_server() {
  ASPNETCORE_URLS="http://127.0.0.1:$api_port" Storage__Root="$work/data" Storage__BlobRoot="$work/data" \
    Accounts__AcceptAnyInviteCode=true ASPNETCORE_ENVIRONMENT=Development RateLimits__Enabled=false \
    backend/bunkerli-server/target/release/bunkerli-server >"$work/server.log" 2>&1 &
  server=$!
  for _ in $(seq 90); do
    curl -sf "http://127.0.0.1:$api_port/healthz" >/dev/null && break
    sleep 1
  done
  curl -sf "http://127.0.0.1:$api_port/healthz" >/dev/null || { echo "the server did not start; see $work/server.log" >&2; cat "$work/server.log" >&2; exit 1; }
}
start_server

if [[ ! -d $snapshot ]]; then
  core/target/release/bunkerli_seed "http://127.0.0.1:$api_port" "$WEB_USER" "$WEB_PASSWORD" "$photos" "$work/seed" --located --duplicates --spacing-hours "$spacing" ${SEED_ARGS:-} >&2
  kill "$server"; wait "$server" 2>/dev/null || true; server=
  mkdir -p "$(dirname "$snapshot")"; rm -rf "$snapshot.tmp" "$(dirname "$snapshot")/photos-$photos-h$spacing"-*
  cp -Rc "$work/data" "$snapshot.tmp" 2>/dev/null || cp -R "$work/data" "$snapshot.tmp"
  mv "$snapshot.tmp" "$snapshot"
  start_server
fi

export API_URL="http://127.0.0.1:$api_port"
echo "Server on $API_URL (account $WEB_USER / $WEB_PASSWORD, $photos photos)" >&2
if ((${#command[@]})); then "${command[@]}"; else wait; fi
