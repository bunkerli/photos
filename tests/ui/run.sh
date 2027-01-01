#!/usr/bin/env bash
set -euo pipefail

# Runs the UI tests (one spec per feature in features/) on one platform against a throwaway
# local server and a seeded account (scripts/test-server.sh, or scripts/run-web-native.sh for the
# web app); never a real vault.
#   tests/ui/run.sh web|ios|mac|android [spec...]
# IOS_DEVICE and IOS_VERSION pick the simulator (booted if it is not); JUNIT=<file> also writes
# JUnit XML for scripts/ci/report.py.
# Native runs build the debug app first and start Appium beside it. APP_DIR picks the app's folder
# (default apps/apple; apps/flutter for android), whose ui-test.env names its product, bundle and
# Xcode scheme or APK. Android runs on the emulator already running, or boots ANDROID_AVD (default
# bunkerli_spike); JAVA_HOME defaults to Homebrew's openjdk@21.
cd "$(dirname "${BASH_SOURCE[0]}")"
# The seeded photos are a day apart, so 60 reach back two months and the seed's trip 20 to 26
# days back is a trip.
export PLATFORM="${1:?usage: run.sh web|ios|mac|android [spec...]}" PHOTOS="${PHOTOS:-60}" SEED_SPACING_HOURS="${SEED_SPACING_HOURS:-24}"
root="$(cd ../.. && pwd)"
[[ $PLATFORM == android ]] && default_app=apps/flutter || default_app=apps/apple
app_dir="$root/${APP_DIR:-$default_app}"
# shellcheck source=/dev/null
source "$app_dir/ui-test.env"
# The Apple apps leave out face recognition, photo search and share links unless Local.xcconfig
# turns them on (GitHub builds); their specs skip on a build without them.
excluded=()
if [[ $app_dir == */apps/apple ]]; then
  for pair in faceRecognition:BUNKERLI_FACE_RECOGNITION semanticSearch:BUNKERLI_SEMANTIC_SEARCH shareLinks:BUNKERLI_SHARE_LINKS; do
    grep -qE "^${pair#*:} *= *YES" "$app_dir/Local.xcconfig" 2>/dev/null || excluded+=("${pair%%:*}")
  done
fi
if [[ $app_dir == */apps/flutter ]]; then
  for pair in faceRecognition:BUNKERLI_FACE_RECOGNITION semanticSearch:BUNKERLI_SEMANTIC_SEARCH; do
    [[ $("$root/apps/apple/build_setting.sh" "${pair#*:}") == YES ]] || excluded+=("${pair%%:*}")
  done
fi
export EXCLUDED_FEATURES="${excluded[*]:-}"
export APP_ID APP_ANDROID_PATH="$app_dir/${APK_PATH:-}" APP_IOS_PATH="$app_dir/.build/iosapp/Build/Products/Debug-iphonesimulator/$APP_TITLE.app" APP_MAC_PATH="$app_dir/.build/$APP_NAME.app"
shift
specs=("$@")
# An app's ui-test.env may name its own folder of specs (Keep: SPECS=keep).
((${#specs[@]})) || specs=("${SPECS:-features}"/*.test.mjs)
export APPIUM_HOME="$PWD/.appium" APPIUM_PORT="${APPIUM_PORT:-4723}"
[[ -d node_modules ]] || npm ci >/dev/null
log="$APPIUM_HOME/build.log"; mkdir -p "$APPIUM_HOME"

case "$PLATFORM" in
  web) ;;
  ios)
    read -r IOS_UDID IOS_VERSION < <(xcrun simctl list devices available -j | IOS_DEVICE="${IOS_DEVICE:-iPhone 17 Pro}" node -e '
      const found = [];
      for (const [runtime, list] of Object.entries(JSON.parse(require("fs").readFileSync(0)).devices)) {
        if (!runtime.includes("iOS-")) continue;
        const version = runtime.split("iOS-")[1].replace(/-/g, ".");
        for (const d of list) if (d.name === process.env.IOS_DEVICE && (!process.env.IOS_VERSION || version === process.env.IOS_VERSION)) found.push([d.state !== "Booted", version, d.udid]);
      }
      found.sort((a, b) => a[0] - b[0] || b[1].localeCompare(a[1], undefined, { numeric: true }));
      if (found.length) console.log(found[0][2], found[0][1]);') || true
    export IOS_UDID IOS_VERSION
    [[ -n $IOS_UDID ]] || { echo "no ${IOS_DEVICE:-iPhone 17 Pro} simulator${IOS_VERSION:+ on iOS $IOS_VERSION}" >&2; exit 1; }
    xcrun simctl bootstatus "$IOS_UDID" -b >/dev/null
    # Locally every slice, so the XCFramework still builds the Mac app afterwards; CI only needs these.
    (cd "$app_dir" && ./build_kit.sh ${CI:+--sim} --dev-run >"$log" 2>&1 && xcodebuild -project "$XCODE_PROJECT" \
      -scheme "$XCODE_SCHEME" -destination "id=$IOS_UDID" \
      -derivedDataPath .build/iosapp ${XCODEBUILD_FLAGS:-} build >"$log" 2>&1) || { grep -E 'error' "$log" | cut -c1-300; exit 1; }
    # Appium keeps an installed copy with the same bundle version (always 1): install the new build,
    # and forget an earlier run's answer to the Photos prompt, as on CI's new simulator.
    xcrun simctl install "$IOS_UDID" "$APP_IOS_PATH"
    xcrun simctl privacy "$IOS_UDID" reset photos "$APP_ID" ;;
  mac)
    (cd "$app_dir" && ./build_kit.sh ${CI:+--mac} --dev-run >"$log" 2>&1 && swift build --product "$APP_NAME" >"$log" 2>&1 && ./make_app.sh debug >"$log" 2>&1) \
      || { grep -E 'error' "$log" | cut -c1-300; exit 1; } ;;
  android)
    sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
    export PATH="$sdk/platform-tools:$sdk/emulator:$PATH" ANDROID_HOME="$sdk"
    export JAVA_HOME="${JAVA_HOME:-/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home}"
    if ! adb get-state >/dev/null 2>&1; then
      emulator -avd "${ANDROID_AVD:-bunkerli_spike}" -no-snapshot-save -no-boot-anim >"$APPIUM_HOME/emulator.log" 2>&1 &
      adb wait-for-device
    fi
    until [[ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == 1 ]]; do sleep 2; done
    (cd "$app_dir" && tool/build_rust.sh android >"$log" 2>&1 && flutter build apk --debug --target-platform android-arm64 $(tool/models.sh) >"$log" 2>&1) \
      || { grep -E 'error' "$log" | cut -c1-300; exit 1; }
    # Appium keeps an installed copy with the same version: install the new build.
    adb install -r "$APP_ANDROID_PATH" >/dev/null
    # The app reaches the throwaway server at the host's localhost.
    adb reverse "tcp:${API_PORT:-5181}" "tcp:${API_PORT:-5181}" >/dev/null
    [[ -d $APPIUM_HOME/node_modules/appium-uiautomator2-driver ]] || npx appium driver install uiautomator2@8.7.3 >/dev/null ;;
  *) echo "unknown platform $PLATFORM" >&2; exit 2 ;;
esac

if [[ $PLATFORM == ios && ! -d $APPIUM_HOME/node_modules/appium-xcuitest-driver ]]; then
  npx appium driver install xcuitest@12.20.0 >/dev/null
fi
if [[ $PLATFORM != web ]]; then
  npx appium --port "$APPIUM_PORT" --log-level error >"$APPIUM_HOME/appium.log" 2>&1 &
  appium=$!
  trap 'kill $appium 2>/dev/null || true' EXIT
  for _ in $(seq 30); do curl -sf "http://127.0.0.1:$APPIUM_PORT/status" >/dev/null && break; sleep 1; done
fi

if [[ $PLATFORM == web ]]; then server=("$root/scripts/run-web-native.sh"); else server=("$root/scripts/test-server.sh"); fi
[[ -x ${server[0]} ]] || { echo "${server[0]} is not in this tree" >&2; exit 2; }
reporters=(--test-reporter="${REPORTER:-dot}" --test-reporter-destination=stdout)
[[ -z ${JUNIT:-} ]] || reporters+=(--test-reporter=junit --test-reporter-destination="$JUNIT")
"${server[@]}" --run node --test --test-concurrency=1 "${reporters[@]}" "${specs[@]/#/$PWD/}"
