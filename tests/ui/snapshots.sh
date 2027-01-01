#!/usr/bin/env bash
# Runs the screenshot (golden) tests (tests/ui/screenshots, features.md "Native screenshot tests")
# on one platform or each in turn (iOS through Appium; macOS launches the app in the background), against the seeded test server behind
# scripts/snapshot_fixture.py; mock data only. Locally and in CI alike.
#   tests/ui/snapshots.sh [ios|android|macos|flutter_macos|flutter_linux|all] [--app photos[,keep]] [--record] [--only a,b] [--no-build] [--device <name>] [--os <version>]
# --record writes every capture as the golden (SNAPSHOT_RECORD=all); without it a missing golden
# is recorded and fails (SNAPSHOT_RECORD overrides: never in CI). Goldens go to
# tests/ui/goldens/<environment>/, results to build/snapshot-results/, failing captures and diffs
# to build/snapshot-failures/, each launch's app and core log to build/snapshot-logs/. --device
# and --os pick the simulator (booted for the run if it is not; default the booted iPhone, else
# iPhone 17 Pro on the newest iOS). --no-build uses the apps already built. macOS runs only in CI
# (it takes the Mac's focus): outside CI, all means ios and macos or flutter_macos is refused. flutter_macos is
# the Flutter app (apps/flutter) on the Mac, flutter_linux the same app on Linux (CI runs it under
# xvfb-run). A Windows or web platform adds a case here and a
# module in tests/ui/screenshots/platforms/.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
ui=$PWD
root=$(cd ../.. && pwd)
platforms=all record=${SNAPSHOT_RECORD:-missing} only= apps=photos build=1 device=${IOS_DEVICE:-} os=${IOS_VERSION:-}
args=("$@")
while (($#)); do
  case "$1" in
    ios|android|macos|flutter_macos|flutter_linux|all) platforms=$1; shift ;;
    --app) apps=$2; shift 2 ;;
    --record) record=all; shift ;;
    --only) only=$2; shift 2 ;;
    --no-build) build=0; shift ;;
    --device) device=$2; shift 2 ;;
    --os) os=$2; shift 2 ;;
    *) echo "unknown argument $1" >&2; exit 2 ;;
  esac
done
if [[ -z ${CI:-} ]]; then
  [[ $platforms == macos || $platforms == flutter_macos ]] && { echo "macOS screenshot runs happen in CI only (they take the Mac's focus); run the photos-snapshots job" >&2; exit 2; }
  [[ $platforms == all ]] && platforms=ios
fi
[[ $platforms == all ]] && platforms="ios macos"
export APPIUM_HOME="$ui/.appium" APPIUM_PORT="${APPIUM_PORT:-4723}"
log=$root/build/snapshot-build.log
mkdir -p "$root/build"

app_dir() { [[ ${platform:-} == android || ${platform:-} == flutter_* ]] && { echo "$root/apps/flutter"; return; }; case "$1" in photos) echo "$root/apps/apple" ;; keep) echo "$root/apps/apple/Keep" ;; *) echo "unknown app $1" >&2; exit 2 ;; esac; }
app_env() { (source "$(app_dir "$1")/ui-test.env" && eval "echo \"\$$2\""); }

if [[ -z ${BUNKERLI_FIXTURE:-} ]]; then
  [[ -d node_modules ]] || npm ci --silent
  if [[ $platforms == *ios* && ! -d $APPIUM_HOME/node_modules/appium-xcuitest-driver ]]; then
    npx appium driver install xcuitest@12.20.0 >/dev/null
  fi
  exec python3 "$root/scripts/snapshot_fixture.py" -- "$ui/snapshots.sh" ${args[@]+"${args[@]}"}
fi

udid= appearance= appium= android_booted=
cleanup() {
  local status=$?
  [[ -n $appium ]] && kill "$appium" 2>/dev/null || true
  if command -v adb >/dev/null && adb get-state >/dev/null 2>&1; then
    adb shell am broadcast -a com.android.systemui.demo -e command exit >/dev/null 2>&1 || true
    adb shell settings put global sysui_tuner_demo_on 0 >/dev/null 2>&1 || true
    if [[ -n $android_booted ]]; then adb emu kill >/dev/null 2>&1; adb wait-for-disconnect 2>/dev/null || true; fi
  fi
  if [[ -n $udid ]]; then
    xcrun simctl status_bar "$udid" clear || true
    xcrun simctl ui "$udid" appearance "${appearance:-light}" || true
  fi
  exit $status
}
trap cleanup EXIT

pick_simulator() {
  read -r udid os device < <(xcrun simctl list devices available -j | python3 -c '
import json, sys
want, os_ = sys.argv[1], sys.argv[2]
found = []
for runtime, devices in json.load(sys.stdin)["devices"].items():
    if "iOS-" not in runtime:
        continue
    version = runtime.rsplit("iOS-", 1)[-1].replace("-", ".")
    for d in devices:
        named = d["name"] == want if want else d["state"] == "Booted" and d["name"].startswith("iPhone")
        if named and (not os_ or version == os_):
            found.append((d["state"] != "Booted", [-int(p) for p in version.split(".")], d["udid"], version, d["name"]))
if found:
    f = sorted(found)[0]
    print(f[2], f[3], f[4])' "${device}" "$os") || true
  if [[ -z $udid && -z $device ]]; then device="iPhone 17 Pro"; pick_simulator; return; fi
  [[ -n $udid ]] || { echo "no simulator named $device${os:+ on iOS $os}; available:" >&2; xcrun simctl list devices available >&2; exit 1; }
  xcrun simctl bootstatus "$udid" -b >/dev/null
  appearance=$(xcrun simctl ui "$udid" appearance 2>/dev/null || echo light)
  xcrun simctl ui "$udid" appearance light
  xcrun simctl status_bar "$udid" override --time 9:41 --dataNetwork wifi --wifiMode active --wifiBars 3 \
    --cellularMode active --cellularBars 4 --batteryState charged --batteryLevel 100
}

# Android: the emulator already running, or ANDROID_AVD (default bunkerli_spike) booted for the run
# and shut down after; its clock and status icons pinned (System UI demo mode), the fixture's ports
# forwarded to the host.
boot_android() {
  local sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
  export PATH="$sdk/platform-tools:$sdk/emulator:$PATH" ANDROID_HOME="$sdk"
  export JAVA_HOME="${JAVA_HOME:-/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home}"
  if ! adb get-state >/dev/null 2>&1; then
    emulator -avd "${ANDROID_AVD:-bunkerli_spike}" -no-snapshot-save -no-boot-anim >"$root/build/emulator.log" 2>&1 &
    android_booted=1
    adb wait-for-device
  fi
  until [[ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == 1 ]]; do sleep 2; done
  export ANDROID_API=$(adb shell getprop ro.build.version.sdk | tr -d '\r')
  adb shell cmd uimode night no >/dev/null
  adb shell settings put global sysui_demo_allowed 1
  adb shell settings put global sysui_tuner_demo_on 1
  local demo=(adb shell am broadcast -a com.android.systemui.demo -e command)
  "${demo[@]}" enter >/dev/null
  "${demo[@]}" clock -e hhmm 0941 >/dev/null
  "${demo[@]}" battery -e level 100 -e plugged false >/dev/null
  "${demo[@]}" network -e wifi show -e level 4 -e mobile hide >/dev/null
  "${demo[@]}" notifications -e visible false >/dev/null
  for port in "${BUNKERLI_FIXTURE##*:}" 5182; do adb reverse "tcp:$port" "tcp:$port" >/dev/null; done
}

build_app() {
  local platform=$1 app=$2 dir
  dir=$(app_dir "$app")
  echo "building $app for ${platform}…" >&2
  if [[ $platform == android ]]; then
    (cd "$dir" && tool/build_rust.sh android && flutter build apk --debug --target-platform android-arm64 $(tool/models.sh)) >>"$log" 2>&1
  elif [[ $platform == flutter_macos ]]; then
    (cd "$dir" && tool/build_rust.sh macos && flutter build macos --debug $(tool/models.sh)) >>"$log" 2>&1
  elif [[ $platform == flutter_linux ]]; then
    (cd "$dir" && tool/build_rust.sh linux && flutter build linux --debug $(tool/models.sh)) >>"$log" 2>&1
  elif [[ $platform == macos ]]; then
    (cd "$dir" && ./build_kit.sh --mac --dev-run && swift build --product "$(app_env "$app" APP_NAME)" && ./make_app.sh debug) >>"$log" 2>&1
  else
    (cd "$dir" && ./build_kit.sh --sim --dev-run && xcodebuild -quiet -project "$(app_env "$app" XCODE_PROJECT)" -scheme "$(app_env "$app" XCODE_SCHEME)" \
      -destination "id=$udid" -derivedDataPath .build/iosapp ${XCODEBUILD_FLAGS:-} build) >>"$log" 2>&1
  fi || { grep -iE 'error|not found' "$log" | cut -c1-300 | tail -20 >&2; exit 1; }
}

specs() {
  local first=1 app dir
  printf '{'
  for app in ${apps//,/ }; do
    dir=$(app_dir "$app")
    ((first)) || printf ','
    first=0
    printf '"%s":{"id":"%s","apk":"%s","iosApp":"%s","macApp":"%s","flutterMacApp":"%s","flutterLinuxApp":"%s"}' "$app" "$(app_env "$app" APP_ID)" "$dir/$(app_env "$app" APK_PATH)" \
      "$dir/.build/iosapp/Build/Products/Debug-iphonesimulator/$(app_env "$app" APP_TITLE).app" "$dir/.build/$(app_env "$app" APP_NAME).app" \
      "$dir/build/macos/Build/Products/Debug/$(app_env "$app" APP_NAME).app" "$dir/build/linux/x64/debug/bundle/$(app_env "$app" APP_NAME)"
  done
  printf '}'
}

start_appium() {
  npx appium --address 127.0.0.1 --port "$APPIUM_PORT" --log-level error >"$root/build/appium.log" 2>&1 &
  appium=$!
  for _ in $(seq 60); do curl -sf "http://127.0.0.1:$APPIUM_PORT/status" >/dev/null && return; sleep 1; done
  echo "Appium did not start (build/appium.log)" >&2
  exit 1
}

: >"$log"
status=0
for platform in $platforms; do
  if [[ $platform == ios ]]; then pick_simulator; [[ -n $appium ]] || start_appium; fi
  [[ $platform == android ]] && boot_android
  if ((build)); then for app in ${apps//,/ }; do build_app "$platform" "$app"; done; fi
  # Appium keeps an installed copy with the same bundle version (always 1), so the built app is
  # installed here, or the run would test an older build.
  if [[ $platform == android ]]; then
    for app in ${apps//,/ }; do adb install -r "$(app_dir "$app")/$(app_env "$app" APK_PATH)" >/dev/null; done
  fi
  if [[ $platform == ios ]]; then
    for app in ${apps//,/ }; do
      xcrun simctl install "$udid" "$(app_dir "$app")/.build/iosapp/Build/Products/Debug-iphonesimulator/$(app_env "$app" APP_TITLE).app"
    done
  fi
  SNAPSHOT_PLATFORM=$platform SNAPSHOT_RECORD=$record SNAPSHOT_ONLY=$only SNAPSHOT_APPS=$apps SNAPSHOT_APP_SPECS=$(specs) \
    IOS_UDID=$udid IOS_DEVICE=$device IOS_VERSION=$os \
    node --test --test-concurrency=1 --test-reporter="${REPORTER:-spec}" screenshots/screenshots.test.mjs || status=1
done
echo "results: build/snapshot-results (scripts/screenshot-report.py shows them)" >&2
exit $status
