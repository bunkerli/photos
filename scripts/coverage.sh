#!/usr/bin/env bash
set -euo pipefail

# The Rust core's coverage gate: runs every test of the core workspace instrumented, the opt-in
# ones against a throwaway local bunkerli-server included, and fails below the line coverage floor in
# core/coverage-floor (a ratchet: raise it as coverage rises; the goal is 100).
# Needs cargo-llvm-cov and the llvm-tools-preview component. `--html` also writes
# core/target/llvm-cov/html. What is excluded and why: features.md, "Rust core test coverage".
cd "$(dirname "${BASH_SOURCE[0]}")/../core"

# The load benchmarks run on a small generated account: their asserts are request counts, which
# hold at any size, and the account is made in seconds rather than minutes.
export BUNKERLI_BENCH_COMMITS="${BUNKERLI_BENCH_COMMITS:-120}"
# Made afresh each run, so the generator is covered too.
rm -rf "target/bench/fixture-v"*"-$BUNKERLI_BENCH_COMMITS"

skip=(
  # A timing budget: it measures speed, which instrumentation distorts.
  budgets
  # Measures a large library on a server that is already running.
  library_timings
  # Asks the production server; tests/upgrade.rs covers the same against a local stand-in.
  plain_http_server_that_redirects_is_used_over_https
  # Behaviour the Dart engine had that the core does not have yet (ignored, known to fail).
  a_commit_that_failed_goes_back_in_the_queue_when_asked
  a_commit_this_device_cannot_reconcile_is_logged_as_fatal
)
args=()
for name in "${skip[@]}"; do
  args+=(--skip "$name")
done

report=(--summary-only --show-missing-lines)
[[ "${1:-}" == --html ]] && report=(--html)

# Test binaries left by older builds have no profiles and would count as uncovered code.
cargo llvm-cov clean --workspace

# Crates outside the measure say so, with the reason, in their Cargo.toml: [package.metadata.coverage] skip = true.
exclude=()
while read -r name; do exclude+=(--exclude "$name"); done < <(cargo metadata --no-deps --format-version 1 --locked |
  python3 -c 'import json, sys; [print(p["name"]) for p in json.load(sys.stdin)["packages"] if ((p.get("metadata") or {}).get("coverage") or {}).get("skip")]')

cargo llvm-cov --workspace ${exclude[@]+"${exclude[@]}"} \
  --ignore-filename-regex 'bunkerli-(keep-)?api/src/foreign\.rs$' \
  --no-fail-fast --fail-under-lines "$(cat coverage-floor)" "${report[@]}" \
  -- --include-ignored "${args[@]}"
