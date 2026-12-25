#!/bin/sh
# run.sh <name> <seconds> [--kill] [--tone] [--unfiltered] [--camera]
# Records through `open`, so macOS asks and remembers for the app and not for the
# terminal. --kill sends SIGKILL after <seconds>. --tone plays a quiet 1 kHz sound
# from another process. Recordings go to target/recordings, outside git.
set -eu
cd "$(dirname "$0")"
name=$1 seconds=$2; shift 2
kill_it= tone= pass=
for a; do case $a in --kill) kill_it=1;; --tone) tone=1;; *) pass="$pass $a";; esac; done
out="$PWD/target/recordings"; mkdir -p "$out"
file="$out/$name.mov" log="$out/$name.log"
rm -f "$file" "$log"; : > "$log"
[ target/check -nt check.swift ] || swiftc -O -o target/check check.swift

limit=$seconds; [ -z "$kill_it" ] || limit=600
open -n --stdout "$log" --stderr "$log" "target/Boncuk Proof.app" --args record "$file" "$limit" $pass
until grep -q '^0.5s\|FAILED' "$log"; do sleep 0.1; done
pid=$(pgrep -f "capture-proof record $file" || true)
if [ -n "$tone" ]; then
  [ -f "$out/tone.wav" ] || python3 - "$out/tone.wav" <<'P'
import math, struct, sys, wave
w = wave.open(sys.argv[1], "wb"); w.setparams((1, 2, 48000, 0, "NONE", ""))
w.writeframes(b"".join(struct.pack("<h", int(1600 * math.sin(2 * math.pi * 1000 * i / 48000))) for i in range(48000 * 3)))
P
  sleep 1.5; afplay "$out/tone.wav" &
fi
if [ -n "$kill_it" ]; then
  sleep "$seconds"; kill -9 "$pid"; echo "killed $pid"
else
  while kill -0 "$pid" 2>/dev/null; do sleep 0.2; done
fi
grep -v '^[0-9.]*s: frames' "$log" || true
grep 'frames' "$log" | tail -1
ls -l "$file" | awk '{print $5, "bytes"}'
target/check "$file"
