#!/usr/bin/env bash
# CI on this Mac (features.md "CI report"), for when GitHub Actions minutes run out: the steps of
# .github/workflows/ci.yml's jobs run here, one after another, and scripts/ci/report.py writes the
# same report from their logs to build/ci-local/report/summary.md (images beside it). Screenshots
# run on the iPhone simulator only: macOS screenshot runs happen in CI only (they take the Mac's
# focus). Mock data only, as in CI; the screenshot fixture stops its server when the run ends.
#   scripts/ci/local.sh [checks] [rust] [coverage] [server] [apple] [screenshots] [e2e] [--record]
# With no job named, every one runs. --record writes every screenshot as the golden. IOS_DEVICE and
# IOS_VERSION pick the simulator for screenshots and e2e (default iPhone 18 Pro on iOS 27.0, the goldens
# kept for this Mac).
# Exits non-zero when any step failed.
set -uo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
out=$root/build/ci-local
record=
wanted=()
for a in "$@"; do
  case "$a" in
    --record) record=--record ;;
    checks|rust|coverage|server|apple|screenshots|e2e) wanted+=("$a") ;;
    *) echo "unknown argument $a" >&2; exit 2 ;;
  esac
done
((${#wanted[@]})) || wanted=(checks rust coverage server apple screenshots e2e)
rm -rf "$out" && mkdir -p "$out/artifacts" "$out/logs"
: >"$out/jobs.jsonl"
failed=0

now() { date -u +%Y-%m-%dT%H:%M:%SZ; }

job_begin() {
  job=$1 job_started=$(now) step_names=() step_results=()
  echo "$job"
}

# step <name> <log> <command…>: runs the command from the repository root, its output in <log>.
step() {
  local name=$1 log=$2 rc
  shift 2
  mkdir -p "$(dirname "$log")"
  local started=$SECONDS
  printf '  %-45s running since %s (tail -f %s)\n' "$name" "$(date +%H:%M)" "${log#"$root"/}"
  (cd "$root" && "$@") >"$log" 2>&1
  rc=$?
  step_names+=("$name")
  if ((rc)); then step_results+=(failure) failed=1; else step_results+=(success); fi
  printf '  %-45s %s after %dm %02ds\n' "$name" "$( ((rc)) && echo "failed (${log#"$root"/})" || echo passed)" $(((SECONDS - started) / 60)) $(((SECONDS - started) % 60))
}

job_end() {
  local names results
  names=$(printf '%s\n' "${step_names[@]}")
  results=$(printf '%s\n' "${step_results[@]}")
  NAMES=$names RESULTS=$results JOB=$job STARTED=$job_started ENDED=$(now) python3 -c '
import json, os
names, results = os.environ["NAMES"].splitlines(), os.environ["RESULTS"].splitlines()
steps = [dict(name=n, conclusion=r, number=i + 1) for i, (n, r) in enumerate(zip(names, results))]
print(json.dumps(dict(name=os.environ["JOB"], conclusion="failure" if "failure" in results else "success",
                      started_at=os.environ["STARTED"], completed_at=os.environ["ENDED"], steps=steps)))' >>"$out/jobs.jsonl"
}

logs=$out/logs
for j in "${wanted[@]}"; do
  case "$j" in
    checks)
      job_begin Checks
      step "Secrets" "$logs/secrets.log" gitleaks git --redact --no-banner --config .gitleaks.toml .
      step "Third-party notices are current" "$logs/notices.log" scripts/generate-licenses.sh --check
      step "Licences, bans and advisories" "$logs/deny.log" bash -c 'cd core && cargo deny check'
      job_end ;;
    rust)
      job_begin "Rust core"
      a=$out/artifacts/ci-rust
      # A crate that cannot build for this Mac says so in its Cargo.toml:
      # [package.metadata.ci] skip-on-mac = true, with the reason.
      exclude=$(cd "$root/core" && cargo metadata --no-deps --format-version 1 --locked | python3 -c 'import json, sys; print(" ".join("--exclude " + p["name"] for p in json.load(sys.stdin)["packages"] if ((p.get("metadata") or {}).get("ci") or {}).get("skip-on-mac")))')
      step "Tests" "$a/rust.log" bash -c "cd core && cargo metadata --no-deps --format-version 1 --locked >'$a/rust-metadata.json' && cargo test --workspace $exclude --locked --no-fail-fast"
      job_end ;;
    coverage)
      job_begin Coverage
      a=$out/artifacts/ci-coverage
      step "Rust core line coverage" "$a/coverage.log" bash -c "cargo metadata --no-deps --format-version 1 --locked --manifest-path core/Cargo.toml >'$a/coverage-metadata.json' && scripts/coverage.sh"
      job_end ;;
    server)
      job_begin Server
      a=$out/artifacts/ci-server
      step "Tests" "$a/server.log" bash -c "cd backend/bunkerli-server && cargo metadata --no-deps --format-version 1 --locked >'$a/server-metadata.json' && cargo test --locked --no-fail-fast"
      job_end ;;
    apple)
      job_begin "Apple build"
      step "Rust core for macOS and the iOS simulator" "$logs/apple-kit.log" apps/apple/build_kit.sh --sim
      step "Bunkerli Photos for macOS" "$logs/apple-macos.log" bash -c 'cd apps/apple && swift build --product BunkerliPhotos'
      step "Swift logic tests" "$logs/apple-swift-test.log" bash -c 'cd apps/apple && swift test'
      step "Bunkerli Photos for the iOS simulator" "$logs/apple-ios.log" xcodebuild -quiet -project apps/apple/iOS/BunkerliPhotos.xcodeproj -scheme "BunkerliPhotos App" \
        -destination "generic/platform=iOS Simulator" -derivedDataPath build/ci-local/derived ARCHS=arm64 CODE_SIGNING_ALLOWED=NO build
      step "Drive's Rust core for macOS and the iOS simulator" "$logs/keep-kit.log" apps/apple/Keep/build_kit.sh --sim
      step "Bunkerli Drive for macOS" "$logs/keep-macos.log" bash -c 'cd apps/apple/Keep && swift build --product BunkerliDrive'
      step "Bunkerli Drive for the iOS simulator" "$logs/keep-ios.log" xcodebuild -quiet -project apps/apple/Keep/iOS/BunkerliDrive.xcodeproj -scheme "BunkerliDrive App" \
        -destination "generic/platform=iOS Simulator" -derivedDataPath build/ci-local/derived-keep ARCHS=arm64 CODE_SIGNING_ALLOWED=NO build
      job_end ;;
    screenshots)
      job_begin Screenshots
      rm -rf "$root/build/snapshot-results" "$root/build/snapshot-failures" "$root/build/snapshot-logs"
      step "Screenshot tests" "$logs/screenshots.log" tests/ui/snapshots.sh ios --app photos --device "${IOS_DEVICE:-iPhone 18 Pro}" --os "${IOS_VERSION:-27.0}" $record
      a=$out/artifacts/snapshot-results/build
      mkdir -p "$a"
      for d in snapshot-results snapshot-failures snapshot-logs; do
        if [ -d "$root/build/$d" ]; then cp -R "$root/build/$d" "$a/"; fi
      done
      job_end ;;
    e2e)
      job_begin End-to-end
      a=$out/artifacts/ci-e2e
      mkdir -p "$a"
      step "End-to-end tests" "$logs/e2e.log" env IOS_DEVICE="${IOS_DEVICE:-iPhone 18 Pro}" IOS_VERSION="${IOS_VERSION:-27.0}" REPORTER=spec JUNIT="$a/e2e.xml" tests/ui/run.sh ios
      step "Drive end-to-end tests" "$logs/e2e-keep.log" env APP_DIR=apps/apple/Keep IOS_DEVICE="${IOS_DEVICE:-iPhone 18 Pro}" IOS_VERSION="${IOS_VERSION:-27.0}" REPORTER=spec JUNIT="$a/e2e-keep.xml" tests/ui/run.sh ios
      job_end ;;
  esac
done

python3 "$root/scripts/ci/report.py" --jobs "$out/jobs.jsonl" --artifacts "$out/artifacts" --out "$out/report" \
  --sha "$(cd "$root" && (sl whereami 2>/dev/null || git rev-parse HEAD 2>/dev/null) | cut -c1-12)"
echo "Report: ${out#"$root"/}/report/summary.md"
exit $failed
