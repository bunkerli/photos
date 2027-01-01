#!/bin/sh
# Builds Keep's Rust core (bunkerli-keep-api, which carries bunkerli-api) as lib/BunkerliDriveCore.xcframework
# and generates its Swift bindings: BunkerliKit's through ../build_kit.sh, Keep's own into
# BunkerliDriveKit with their C header in bunkerli_keep_apiFFI. Takes ../build_kit.sh's options.
set -e
cd "$(dirname "$0")"
OUT=$(mktemp -d)
KIT_CRATE=bunkerli-keep-api KIT_FRAMEWORK=Keep/lib/BunkerliDriveCore.xcframework KIT_OUT="$OUT" ../build_kit.sh "$@"
# UniFFI writes each crate's bindings for one Swift module; Keep's live in their own, beside BunkerliKit.
mkdir -p Sources/BunkerliDriveKit Sources/bunkerli_keep_apiFFI/include
awk '{ print } /^import Foundation$/ && !done { print "import BunkerliKit"; done = 1 }' "$OUT/bunkerli_keep_api.swift" >Sources/BunkerliDriveKit/bunkerli_keep_api.swift
cp "$OUT/bunkerli_keep_apiFFI.h" Sources/bunkerli_keep_apiFFI/include/bunkerli_keep_apiFFI.h
rm -rf "$OUT"
