#!/bin/sh
# Publishes the version in Cargo.toml, but only what Windows, Apple silicon and Intel have
# passed: publish.sh [--dry-run]
#   1. GitHub builds the apps, tests them on the three systems and records with them.
#   2. When every job is green, those same apps come here and are signed with the key for
#      updates, which stays on this computer (scripts/release.sh).
#   3. The release appears on GitHub. From then on every copy of Boncuk installs it.
# With --dry-run it stops before the third.
set -eu
cd "$(dirname "$0")/.."
repo=ramazandogna/boncuk
stop() { echo "$1" >&2; exit 1; }
case "${1:-}" in '') dry= ;; --dry-run) dry=yes ;; *) stop "Only --dry-run is known, not $1" ;; esac

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
commit=$(git rev-parse HEAD)
[ -f "${BONCUK_KEY:-$HOME/.tauri/boncuk.key}" ] || stop "The signing key is missing."
[ -z "$(git status --porcelain)" ] || stop "Commit or remove what git status shows first."
[ "$commit" = "$(git ls-remote origin refs/heads/main | cut -f1)" ] || stop "This is not main on GitHub. Push it first."
[ -n "$dry" ] || [ -z "$(git ls-remote --tags origin "refs/tags/v$version")" ] || stop "v$version is out already. Raise the version in Cargo.toml."
notes=$(mktemp)
awk -v v="$version" '/^## /{ on = index($0, "## " v " ") == 1; next } on' CHANGELOG.md > "$notes"
grep -q '[^[:space:]]' "$notes" || stop "CHANGELOG.md says nothing about $version."

run=$(gh workflow run release.yml -R "$repo" --ref main | grep -oE 'runs/[0-9]+' | cut -d/ -f2)
echo "Testing $version on Windows, Apple silicon and Intel: https://github.com/$repo/actions/runs/$run"
tries=0
until gh run watch "$run" -R "$repo" --compact --interval 30 --exit-status > /dev/null; do
  jobs="repos/$repo/actions/runs/$run/jobs?per_page=100"
  # GitHub gives up after 15 minutes without a free Mac. Such a job never ran anywhere.
  waited=$(gh api "$jobs" -q '[.jobs[] | select(.conclusion == "cancelled" and .runner_name == "")] | length')
  failed=$(gh api "$jobs" -q '[.jobs[] | select(.conclusion == "failure" or .conclusion == "timed_out")] | length')
  if [ "$waited" = 0 ] || [ "$failed" != 0 ] || [ $tries = 4 ]; then
    gh run view "$run" -R "$repo" >&2 || true
    stop "Not published: not every system has passed."
  fi
  tries=$((tries + 1))
  echo "GitHub had no Mac free. Asking again ($tries of 4)."
  gh run rerun "$run" --failed -R "$repo"
  sleep 10
done
[ "$(gh run view "$run" -R "$repo" --json headSha -q .headSha)" = "$commit" ] || stop "main moved while it was tested. Start again."

folder=$(mktemp -d)
gh run download "$run" -R "$repo" -n Boncuk-mac -n Boncuk-windows -D "$folder"
tar -xzf "$folder/Boncuk-mac/Boncuk-mac.tar.gz" -C "$folder"
setup=$(find "$folder/Boncuk-windows" -name "Boncuk_${version}_x64-setup.exe")
[ -n "$setup" ] || stop "There is no Windows installer for $version."
out="$folder/files"
BONCUK_EXE="$setup" scripts/release.sh "$folder/Boncuk.app" "$out"
grep -q "\"version\": \"$version\"" "$out/latest.json" || stop "The Mac app is not $version."
grep -q windows-x86_64 "$out/latest.json" || stop "latest.json has no Windows."

files="https://github.com/$repo/releases/download/v$version"
{
  echo "<h3 align=\"center\"><a href=\"$files/Boncuk_${version}_universal.dmg\">⬇ Download for Mac</a> &nbsp; · &nbsp; <a href=\"$files/Boncuk_${version}_x64-setup.exe\">⬇ Download for Windows</a></h3>"
  echo "<p align=\"center\"><sub>macOS 14 or later, Apple silicon and Intel · Windows 10 or 11, 64-bit, beta<br>Both systems stop the first start once. <a href=\"https://github.com/$repo#install\">How to allow it</a></sub></p>"
  printf '\n## What is new\n\n'
  cat "$notes"
  printf '\n<sub>You need only one of the two downloads above. The other files are for the updates that Boncuk installs by itself, and GitHub adds the source code to every release.</sub>\n'
} > "$folder/notes.md"
if [ -n "$dry" ]; then echo "All passed. Nothing was published: $folder"; exit; fi
gh release create "v$version" -R "$repo" --target "$commit" --title "Boncuk $version" --notes-file "$folder/notes.md" "$out"/*
