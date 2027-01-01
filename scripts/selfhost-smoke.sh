#!/usr/bin/env bash
# Builds the image and starts backend/selfhost's compose file as a new user would (no .env, no
# pepper, no invite code), then checks: it becomes healthy and warns about the pepper it made,
# plain HTTP works on localhost and is refused for any other host, it warns that registration is
# open, and an account signs up without a code and uploads. Removes everything after.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
port="${BUNKERLI_SMOKE_PORT:-18080}"
url="http://localhost:$port"
compose=(docker compose --project-name bunkerli-smoke --project-directory "$root/backend/selfhost" -f "$root/backend/selfhost/docker-compose.yml")
export BUNKERLI_IMAGE=bunkerli-server:smoke BUNKERLI_CONTAINER=bunkerli-smoke BUNKERLI_PORT="127.0.0.1:$port"

cleanup() {
  "${compose[@]}" logs bunkerli >"${SMOKE_LOG:-/dev/null}" 2>&1 || true
  "${compose[@]}" down -v --remove-orphans >/dev/null 2>&1 || true
}
trap cleanup EXIT

healthy() {
  for _ in $(seq 60); do
    [ "$(docker inspect -f '{{.State.Health.Status}}' bunkerli-smoke 2>/dev/null)" = healthy ] && return 0
    curl -sf "$url/healthz" >/dev/null && return 0
    sleep 2
  done
  echo "the server did not become healthy" >&2
  "${compose[@]}" logs bunkerli >&2
  exit 1
}

# Reads the whole log first: with pipefail, `logs | grep -q` fails when grep stops reading early.
logged() {
  local log
  log="$("${compose[@]}" logs bunkerli 2>&1)"
  grep -q "$1" <<<"$log"
}

"${compose[@]}" up -d --build
healthy
logged 'No pepper is configured' || { echo "no warning about the generated pepper" >&2; exit 1; }
logged 'Registration is open' || { echo "no warning about open registration" >&2; exit 1; }

status="$(curl -s -o /dev/null -w '%{http_code}' -H 'Host: bunkerli.example.com' "$url/account")"
[ "$status" = 403 ] || { echo "plain HTTP for another host gave $status, not 403" >&2; exit 1; }

BUNKERLI_SELFHOST_URL="$url" \
  cargo test -q --manifest-path "$root/core/Cargo.toml" -p bunkerli-core --test selfhost -- --ignored

"${compose[@]}" restart bunkerli
healthy
logged 'is using the one it generated' || { echo "the pepper was not reused after a restart" >&2; exit 1; }
echo "self-hosting smoke test passed"
