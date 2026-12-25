#!/bin/sh
# run.sh <example> <arguments>: runs an example as an app bundle, so that macOS
# remembers its permissions. It shares the identity of experiments/capture-proof.
set -eu
cd "$(dirname "$0")/../../.."
name=$1; shift
cargo build -q -p boncuk-mac --example "$name"
app="$PWD/target/example-$name.app" log=$(mktemp)
mkdir -p "$app/Contents/MacOS"
sed "s/capture-proof</$name</" experiments/capture-proof/Info.plist > "$app/Contents/Info.plist"
cp "target/debug/examples/$name" "$app/Contents/MacOS/$name"
codesign --force --sign - -r='designated => identifier "com.ramazandogna.boncuk.proof"' "$app" 2>/dev/null
open -n -W --stdout "$log" --stderr "$log" "$app" --args "$@" || true
cat "$log"
