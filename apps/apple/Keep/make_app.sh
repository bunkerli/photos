#!/bin/sh
# Wraps a built executable in an app bundle (.build/<App>.app), which is how macOS decides an app
# gets the current system look. `./make_app.sh [config]`. SWIFT_FLAGS goes to the extensions' builds,
# so they share the app's build of the common modules.
set -e
cd "$(dirname "$0")"
CONFIG=${1:-debug}
# The team names the App Group the apps share; without one the app keeps its data to itself.
TEAM=$(../team.sh)
SERVER=$(../build_setting.sh BUNKERLI_DEFAULT_SERVER)
VERSION=$(../build_setting.sh MARKETING_VERSION)
BUILD=$(../build_setting.sh CURRENT_PROJECT_VERSION)
COMMIT=$(../build_setting.sh BUNKERLI_COMMIT)
NONEXEMPT="<true/>"; [ "$(../build_setting.sh INFOPLIST_KEY_ITSAppUsesNonExemptEncryption)" != NO ] || NONEXEMPT="<false/>"
APP_GROUP=""
[ -z "$TEAM" ] || APP_GROUP="<key>com.apple.security.application-groups</key><array><string>$TEAM.com.bunkerli</string></array>"
NAME=BunkerliDrive
APP=.build/$NAME.app
BUNDLE=com.bunkerli.drive; TITLE="Bunkerli Drive"; ICON="$PWD/AppIcon.icon"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp ".build/$CONFIG/$NAME" "$APP/Contents/MacOS/$NAME"
# Settings → Acknowledgements (scripts/generate-licenses.sh).
cp ../../../THIRD_PARTY_NOTICES.md "$APP/Contents/Resources/" && rm -rf "$APP/Contents/Resources/licenses" && cp -R ../../../licenses "$APP/Contents/Resources/licenses"
# "Open Bunkerli Drive" from Finder's error UI.
URLTYPES="<key>CFBundleURLTypes</key><array><dict><key>CFBundleURLName</key><string>$BUNDLE</string><key>CFBundleURLSchemes</key><array><string>bunkerli-keep</string></array></dict></array>"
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
<key>BunkerliCommit</key><string>$COMMIT</string>
<key>BunkerliDefaultServer</key><string>$SERVER</string>
$URLTYPES
</dict></plist>
PLIST
# A stable signing identity keeps the Keychain item's owner the same across builds; an ad-hoc
# signature changes every build and macOS then asks for the login password each time. The App
# Group (team-prefixed, so it needs no provisioning profile) is the folder Keep shares with Photos.
IDENTITY=$(security find-identity -v -p codesigning | sed -n 's/.*"\(Apple Development:[^"]*\)".*/\1/p' | head -1)
# The File Provider extension (Finder, opened by the system whether or not Keep runs) and its
# error UI, as app extensions inside the app; sandboxed, in the same App Group.
swift build -c "$CONFIG" --product BunkerliDriveFinder $SWIFT_FLAGS >/dev/null
swift build -c "$CONFIG" --product BunkerliDriveFinderUI $SWIFT_FLAGS >/dev/null
cat > "$ICONTMP/appex.entitlements" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>com.apple.security.app-sandbox</key><true/>
$APP_GROUP
<key>com.apple.security.network.client</key><true/>
</dict></plist>
PLIST
EXT_TITLE="Bunkerli Drive"; [ "$CONFIG" = debug ] && EXT_TITLE="Bunkerli Drive Debug"
appex() { # name, bundle suffix, extension point, principal class, extra NSExtension keys
  X="$APP/Contents/PlugIns/$1.appex"
  mkdir -p "$X/Contents/MacOS"
  cp ".build/$CONFIG/$1" "$X/Contents/MacOS/$1"
  cat > "$X/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleDisplayName</key><string>$EXT_TITLE</string>
<key>CFBundleExecutable</key><string>$1</string>
<key>CFBundleIdentifier</key><string>$BUNDLE.$2</string>
<key>CFBundleName</key><string>$1</string>
<key>CFBundlePackageType</key><string>XPC!</string>
<key>CFBundleShortVersionString</key><string>$VERSION</string>
<key>CFBundleVersion</key><string>$BUILD</string>
<key>ITSAppUsesNonExemptEncryption</key>$NONEXEMPT
<key>LSMinimumSystemVersion</key><string>14.0</string>
<key>BunkerliTeam</key><string>$TEAM</string>
<key>NSExtension</key><dict>
<key>NSExtensionPointIdentifier</key><string>$3</string>
<key>NSExtensionPrincipalClass</key><string>$4</string>
$5
</dict>
</dict></plist>
PLIST
  codesign --force --sign "${IDENTITY:--}" --entitlements "$ICONTMP/appex.entitlements" "$X" >/dev/null 2>&1 || codesign --force --sign - --entitlements "$ICONTMP/appex.entitlements" "$X" >/dev/null 2>&1 || true
}
appex BunkerliDriveFinder finder com.apple.fileprovider-nonui BunkerliFinder.FileProviderExtension "<key>NSExtensionFileProviderDocumentGroup</key><string>$TEAM.com.bunkerli</string><key>NSExtensionFileProviderSupportsEnumeration</key><true/><key>NSFileProviderDecorations</key><array><dict><key>Identifier</key><string>com.bunkerli.drive.finder.conflicted</string><key>BadgeImageType</key><string>com.apple.icon-decoration.badge.warning</string><key>Category</key><string>Badge</string><key>Label</key><string>Conflicted copy</string></dict><dict><key>Identifier</key><string>com.bunkerli.drive.finder.offline</string><key>BadgeImageType</key><string>com.apple.icon-decoration.badge.pinned</string><key>Category</key><string>Badge</string><key>Label</key><string>Available offline</string></dict></array><key>NSExtensionFileProviderActions</key><array><dict><key>NSExtensionFileProviderActionIdentifier</key><string>com.bunkerli.drive.finder.keepDownloaded</string><key>NSExtensionFileProviderActionName</key><string>Keep Downloaded</string><key>NSExtensionFileProviderActionActivationRule</key><string>SUBQUERY ( fileproviderItems, \$fileproviderItem, \$fileproviderItem.userInfo.pinned == NO ).@count &gt; 0</string></dict><dict><key>NSExtensionFileProviderActionIdentifier</key><string>com.bunkerli.drive.finder.removeDownload</string><key>NSExtensionFileProviderActionName</key><string>Remove Local Copy</string><key>NSExtensionFileProviderActionActivationRule</key><string>SUBQUERY ( fileproviderItems, \$fileproviderItem, \$fileproviderItem.userInfo.pinned == YES ).@count &gt; 0</string></dict></array>"
appex BunkerliDriveFinderUI finder-ui com.apple.fileprovider-actionsui BunkerliDriveFinderUI.FinderErrorController "<key>NSExtensionFileProviderActions</key><array/>"
codesign --force --sign "${IDENTITY:--}" --entitlements "$ICONTMP/app.entitlements" "$APP" >/dev/null 2>&1 || codesign --force --sign - "$APP" >/dev/null 2>&1 || true
rm -rf "$ICONTMP"
# The system finds app extensions through LaunchServices; a bundle built here is not installed.
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$APP" >/dev/null 2>&1 || true
pluginkit -a "$APP/Contents/PlugIns/BunkerliDriveFinder.appex" >/dev/null 2>&1 || true
pluginkit -a "$APP/Contents/PlugIns/BunkerliDriveFinderUI.appex" >/dev/null 2>&1 || true
echo "$APP"
