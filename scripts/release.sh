#!/bin/sh
# Makes everything that a release on GitHub needs, in target/release-files.
#   release.sh                     builds the app and packs it
#   release.sh <app> <out> <url>   only packs an app that is already built, for trials
#
# The three files go into a release with the tag v<version>. The app looks for
# latest.json in the newest release and installs the archive only when its signature
# fits the public key in src-tauri/tauri.conf.json. The private key is
# ~/.tauri/boncuk.key, or $BONCUK_KEY. It is never part of the repository, and without
# it no copy of Boncuk that is already out there can be updated.
set -eu
cd "$(dirname "$0")/.."
PATH="$HOME/.cargo/bin:$PATH"
key="${BONCUK_KEY:-$HOME/.tauri/boncuk.key}"
[ -f "$key" ] || { echo "The signing key is missing: $key" >&2; exit 1; }
app="${1:-}" out="${2:-target/release-files}"
if [ -z "$app" ]; then
  pnpm exec tauri build --bundles app
  app=target/release/bundle/macos/Boncuk.app
fi
read_plist() { /usr/libexec/PlistBuddy -c "Print :$1" "$app/Contents/Info.plist"; }
version=$(read_plist CFBundleShortVersionString)
id=$(read_plist CFBundleIdentifier)
url="${3:-https://github.com/ramazandogna/boncuk/releases/download/v$version}"

# macOS ties permissions to the signature. This one stays the same with every version,
# so an update does not ask for the screen and the microphone again.
codesign --force --sign - -r="designated => identifier \"$id\"" "$app"
codesign --verify --strict "$app"

mkdir -p "$out"
archive="Boncuk_${version}_aarch64.app.tar.gz"
image="Boncuk_${version}_aarch64.dmg"
rm -f "$out/$archive" "$out/$archive.sig" "$out/$image" "$out/latest.json"
COPYFILE_DISABLE=1 tar --no-xattrs -czf "$out/$archive" -C "$(dirname "$app")" "$(basename "$app")"
# The version is part of what is signed: an old archive cannot be passed off as new.
pnpm exec tauri signer sign -f "$key" -p "${BONCUK_KEY_PASSWORD:-}" --app-version "$version" "$out/$archive" > /dev/null
cat > "$out/latest.json" <<JSON
{
  "version": "$version",
  "pub_date": "$(date -u +%Y-%m-%dT%H:%M:%SZ)",
  "platforms": {
    "darwin-aarch64": { "signature": "$(cat "$out/$archive.sig")", "url": "$url/$archive" }
  }
}
JSON

folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
ditto "$app" "$folder/Boncuk.app"
ln -s /Applications "$folder/Applications"
hdiutil create -quiet -volname Boncuk -srcfolder "$folder" -format UDZO "$out/$image"
rm "$out/$archive.sig"
ls -l "$out"
