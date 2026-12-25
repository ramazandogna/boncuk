#!/bin/sh
# Builds the test app bundle. macOS ties permissions to the signature, and an
# ad-hoc signature changes with every build. The explicit requirement names only
# the bundle identifier, so permissions should survive a rebuild. For local tests
# only: it lets any app that claims this identifier use them.
set -eu
cd "$(dirname "$0")"
cargo build
app="target/Boncuk Proof.app"
mkdir -p "$app/Contents/MacOS"
cp Info.plist "$app/Contents/Info.plist"
cp target/debug/capture-proof "$app/Contents/MacOS/capture-proof"
codesign --force --sign - \
  -r='designated => identifier "com.ramazandogna.boncuk.proof"' "$app"
codesign --verify --strict "$app"
echo "$PWD/$app"
