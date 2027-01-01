#!/bin/sh
# Prints the Apple development team the apps are signed for and their App Group and Keychain
# group are named after: BUNKERLI_TEAM, else DEVELOPMENT_TEAM in Local.xcconfig (see
# Local.xcconfig.example), else the team of this Mac's first Apple Development certificate.
# Prints nothing when there is none (the apps then keep their data outside an App Group).
cd "$(dirname "$0")"
if [ -n "$BUNKERLI_TEAM" ]; then echo "$BUNKERLI_TEAM"; exit; fi
if [ -f Local.xcconfig ]; then
  team=$(sed -n 's/^[[:space:]]*DEVELOPMENT_TEAM[[:space:]]*=[[:space:]]*\([A-Z0-9]*\).*/\1/p' Local.xcconfig | head -1)
  if [ -n "$team" ]; then echo "$team"; exit; fi
fi
identity=$(security find-identity -v -p codesigning 2>/dev/null | sed -n 's/.*"\(Apple Development:[^"]*\)".*/\1/p' | head -1)
[ -n "$identity" ] || exit 0
security find-certificate -c "$identity" -p 2>/dev/null | openssl x509 -noout -subject -nameopt multiline 2>/dev/null \
  | sed -n 's/^[[:space:]]*organizationalUnitName[[:space:]]*=[[:space:]]*//p' | head -1
