#!/bin/sh
# Makes everything that a release on GitHub needs, in target/release-files.
#   release.sh                     builds the app and packs it
#   release.sh <app> <out> <url>   only packs an app that is already built, for trials
#
# Boncuk for Windows is built by .github/workflows/windows.yml. Put its installer,
# Boncuk_<version>_x64-setup.exe, into the folder first (or name it in $BONCUK_EXE), and
# it is signed with the same key and becomes part of latest.json.
#
# The files go into a release with the tag v<version>. The app looks for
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
  # One app for Apple silicon and for Intel, so nobody has to know which Mac they have.
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  pnpm exec tauri build --bundles app --target universal-apple-darwin
  app=target/universal-apple-darwin/release/bundle/macos/Boncuk.app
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
archive="Boncuk_${version}_universal.app.tar.gz"
image="Boncuk_${version}_universal.dmg"
rm -f "$out/$archive" "$out/$archive.sig" "$out/$image" "$out/latest.json"
COPYFILE_DISABLE=1 tar --no-xattrs -czf "$out/$archive" -C "$(dirname "$app")" "$(basename "$app")"
# The version is part of what is signed: an old archive cannot be passed off as new.
pnpm exec tauri signer sign -f "$key" -p "${BONCUK_KEY_PASSWORD:-}" --app-version "$version" "$out/$archive" > /dev/null
signature=$(cat "$out/$archive.sig")
setup="Boncuk_${version}_x64-setup.exe"
if [ -n "${BONCUK_EXE:-}" ]; then cp "$BONCUK_EXE" "$out/$setup"; fi
windows=""
if [ -f "$out/$setup" ]; then
  pnpm exec tauri signer sign -f "$key" -p "${BONCUK_KEY_PASSWORD:-}" --app-version "$version" "$out/$setup" > /dev/null
  windows=",
    \"windows-x86_64\": { \"signature\": \"$(cat "$out/$setup.sig")\", \"url\": \"$url/$setup\" }"
  rm "$out/$setup.sig"
else
  echo "There is no $setup, so this release is for the Mac only." >&2
fi
cat > "$out/latest.json" <<JSON
{
  "version": "$version",
  "pub_date": "$(date -u +%Y-%m-%dT%H:%M:%SZ)",
  "platforms": {
    "darwin-aarch64": { "signature": "$signature", "url": "$url/$archive" },
    "darwin-x86_64": { "signature": "$signature", "url": "$url/$archive" }$windows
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
