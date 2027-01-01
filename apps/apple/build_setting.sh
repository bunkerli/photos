#!/bin/sh
# Prints the build setting NAME (`./build_setting.sh NAME`): the environment variable of that name
# when set, else its value in Local.xcconfig (see Local.xcconfig.example) or Version.xcconfig, else nothing. The same
# settings reach the Xcode projects through Signing.xcconfig, which includes Local.xcconfig.
cd "$(dirname "$0")"
printenv "$1" && exit
for f in Local.xcconfig Version.xcconfig; do
  [ -f "$f" ] || continue
  v=$(sed -n "s/^[[:space:]]*$1[[:space:]]*=[[:space:]]*//p" "$f" | tail -1 | sed -e 's|[[:space:]]*//.*$||' -e 's/\$()//g' -e 's/[[:space:]]*$//')
  [ -z "$v" ] || { echo "$v"; exit; }
done
