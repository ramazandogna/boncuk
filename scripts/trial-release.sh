#!/bin/bash
# Uses the finished app on a Mac where nobody sits: starts it, records the screen with its
# shortcut and looks at the video. For the machines of GitHub: it presses keys and writes
# the settings of Boncuk.   trial-release.sh <Boncuk.app> <arm64|x86_64>
set -euo pipefail
[ -n "${GITHUB_ACTIONS:-}" ] || { echo "Only for the machines of GitHub. Here, use scripts/trial.sh." >&2; exit 1; }
app=$(cd "$1" && pwd) arch=$2
out=$PWD/target/trial made=$HOME/boncuk-made data="$HOME/Library/Application Support/com.ramazandogna.boncuk"
mkdir -p "$out" "$made" "$data"
tell() { echo "$1"; echo "::notice::$1"; }
fail() { echo "::error::$1"; cat "$out/said.txt" 2>/dev/null || true; exit 1; }
look() { screencapture -x "$out/$1.png" || true; }
press() { osascript -e "tell application \"System Events\" to $1"; }
alive() { kill -0 "$pid" 2>/dev/null || fail "Boncuk ended by itself $1"; }

[ "$(uname -m)" = "$arch" ] || fail "this Mac is $(uname -m), not $arch"
lipo "$app/Contents/MacOS/boncuk" -verify_arch arm64 x86_64 || fail "the app is not for both kinds of Mac"

# As somebody who has seen the first start. The two times keep this machine from being
# counted as a person, and from updating itself to another version in the middle.
now=$(date +%s)
cat > "$data/settings.json" <<JSON
{ "storySeen": true, "setupSeen": true, "defaultAsked": true, "openAtLogin": false, "askWhere": false, "countdown": 0,
  "useMicrophone": false, "language": "en", "screenFolder": "$made", "lastCheck": $now, "lastCount": $now }
JSON

# Started from here and not with `open`, so that it has the screen permission of this shell.
"$app/Contents/MacOS/boncuk" > "$out/said.txt" 2>&1 &
pid=$!
trap 'kill $pid 2>/dev/null || true' EXIT
sleep 8; alive "at the start"; look 1-hanging

seconds() { ps -o cputime= -p "$pid" | awk -F'[:.]' '{ print $1 * 60 + $2 + $3 / 100 }'; }
before=$(seconds); sleep 15; after=$(seconds)
tell "$arch at rest: $(echo "($after - $before) * 100 / 15" | bc -l | cut -c1-5) % of one core"

# These machines can be slow, so nothing here trusts a fixed time. Return is pressed until
# the file of the recording is there; before the panel is ready it reaches nobody.
asked=$(date +%s) started=
press 'key code 15 using {control down, option down}'; look 2-asked
for _ in $(seq 30); do
  sleep 1; alive "before recording"
  started=$(find "$data/recordings" -name 'picture.*' 2>/dev/null | head -1); [ -z "$started" ] || break
  press 'key code 36'
done
[ -n "$started" ] || { look 3-not-recording; fail "the recording did not start"; }
tell "$arch began to record $(($(date +%s) - asked)) s after the shortcut"
sleep 7; alive "while recording"; look 3-recording
press 'key code 15 using {control down, option down}'
for _ in $(seq 60); do film=$(find "$made" -name '*.mp4' -size +0 | head -1); [ -z "$film" ] || break; sleep 1; done
sleep 2; look 4-recorded; alive "after recording"
[ -n "$film" ] || fail "there is no recording"
avmediainfo "$film" > "$out/film.txt" 2>&1 || fail "the recording cannot be opened"
cat "$out/film.txt"
length=$(sed -n 's/^Duration: \([0-9.]*\) seconds.*/\1/p' "$out/film.txt" | head -1)
tell "$arch recorded $(stat -f %z "$film") bytes, $length s"
# It ran for at least seven seconds. A slow machine may lose the first moment.
[ "$(echo "${length:-0} >= 5" | bc)" = 1 ] || fail "the recording is too short"
