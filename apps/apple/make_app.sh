#!/bin/sh
# Wraps a built executable in an app bundle (.build/<App>.app), which is how macOS decides an app
# gets the current system look. `./make_app.sh [config]`.
set -e
cd "$(dirname "$0")"
CONFIG=${1:-debug}
# The team names the App Group the apps share; without one the app keeps its data to itself.
TEAM=$(./team.sh)
# What this build carries (Local.xcconfig, or the environment; `BuildFlags.swift`).
FACES=$(./build_setting.sh BUNKERLI_FACE_RECOGNITION)
SEARCH=$(./build_setting.sh BUNKERLI_SEMANTIC_SEARCH)
SHARES=$(./build_setting.sh BUNKERLI_SHARE_LINKS)
SERVER=$(./build_setting.sh BUNKERLI_DEFAULT_SERVER)
VERSION=$(./build_setting.sh MARKETING_VERSION)
BUILD=$(./build_setting.sh CURRENT_PROJECT_VERSION)
COMMIT=$(./build_setting.sh BUNKERLI_COMMIT)
on() { case "$1" in YES|yes|true|1) return 0 ;; esac; return 1; }
NONEXEMPT="<true/>"; [ "$(./build_setting.sh INFOPLIST_KEY_ITSAppUsesNonExemptEncryption)" != NO ] || NONEXEMPT="<false/>"
APP_GROUP=""
[ -z "$TEAM" ] || APP_GROUP="<key>com.apple.security.application-groups</key><array><string>$TEAM.com.bunkerli</string></array>"
../../scripts/fetch-assets.sh
NAME=BunkerliPhotos
APP=.build/$NAME.app
BUNDLE=com.bunkerli.photos; TITLE="Bunkerli Photos"; ICON="$PWD/AppIcon.icon"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp ".build/$CONFIG/$NAME" "$APP/Contents/MacOS/$NAME"
# The face model (SFace, Apache-2.0) and the photo search models, only in builds that carry them.
! on "$FACES" || cp ../../models/face_recognition_sface_2021dec.onnx "$APP/Contents/Resources/"
! on "$SEARCH" || cp -R ../../models/semantic "$APP/Contents/Resources/semantic"
# Settings → Acknowledgements (scripts/generate-licenses.sh).
cp ../../THIRD_PARTY_NOTICES.md "$APP/Contents/Resources/" && rm -rf "$APP/Contents/Resources/licenses" && cp -R ../../licenses "$APP/Contents/Resources/licenses"
ICONTMP=$(mktemp -d)
xcrun actool "$ICON" --compile "$PWD/$APP/Contents/Resources" --output-format human-readable-text --notices --warnings --errors --output-partial-info-plist "$ICONTMP/icon.plist" --app-icon AppIcon --include-all-app-icons --enable-on-demand-resources NO --development-region en --target-device mac --minimum-deployment-target 14.0 --platform macosx >/dev/null
cat > "$ICONTMP/app.entitlements" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
$APP_GROUP
</dict></plist>
PLIST
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>$NAME</string>
<key>CFBundleIdentifier</key><string>$BUNDLE</string>
<key>CFBundleIconFile</key><string>AppIcon</string>
<key>CFBundleIconName</key><string>AppIcon</string>
<key>CFBundleName</key><string>$TITLE</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$VERSION</string>
<key>CFBundleVersion</key><string>$BUILD</string>
<key>ITSAppUsesNonExemptEncryption</key>$NONEXEMPT
<key>LSMinimumSystemVersion</key><string>14.0</string>
<key>NSPrincipalClass</key><string>NSApplication</string>
<key>NSHighResolutionCapable</key><true/>
<key>BunkerliTeam</key><string>$TEAM</string>
<key>BunkerliFaceRecognition</key><string>$FACES</string>
<key>BunkerliSemanticSearch</key><string>$SEARCH</string>
<key>BunkerliShareLinks</key><string>$SHARES</string>
<key>BunkerliCommit</key><string>$COMMIT</string>
<key>BunkerliDefaultServer</key><string>$SERVER</string>
</dict></plist>
PLIST
# A stable signing identity keeps the Keychain item's owner the same across builds; an ad-hoc
# signature changes every build and macOS then asks for the login password each time. The App
# Group (team-prefixed, so it needs no provisioning profile) is the folder the apps share.
IDENTITY=$(security find-identity -v -p codesigning | sed -n 's/.*"\(Apple Development:[^"]*\)".*/\1/p' | head -1)
codesign --force --sign "${IDENTITY:--}" --entitlements "$ICONTMP/app.entitlements" "$APP" >/dev/null 2>&1 || codesign --force --sign - "$APP" >/dev/null 2>&1 || true
rm -rf "$ICONTMP"
echo "$APP"
