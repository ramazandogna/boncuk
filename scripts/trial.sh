#!/bin/sh
# Tries the real app without a person at the mouse. Development builds only.
#   trial.sh build          builds the app under the test identity, which keeps its permissions
#   trial.sh start          starts it with its own folder, target/trial-app
#   trial.sh do <line>...   runs lines of src-tauri/src/trial.rs and prints the answers
#   trial.sh look <png> [x y width height]   a picture of Boncuk's windows only
#   trial.sh stop           ends the app that `start` started
set -eu
cd "$(dirname "$0")/.."
PATH="$HOME/.cargo/bin:$PATH"
id=com.ramazandogna.boncuk.proof
folder="$PWD/target/trial-app"
app="$PWD/target/debug/bundle/macos/Boncuk.app"
sign() { codesign --force --sign - -r="designated => identifier \"$id\"" "$1" 2>/dev/null; }
all() { pgrep -f "^$app/Contents/MacOS/boncuk" | sort || true; }
# Only the one that `start` started: the same app can also be open by hand.
pid() { all | grep -x "$(cat "$folder/pid" 2>/dev/null || echo none)" || true; }
case "$1" in
build)
  pnpm exec tauri build --debug --bundles app --config "{\"identifier\":\"$id\"}"
  sign "$app"
  cargo build -q -p boncuk-mac --example look
  look=target/example-look.app
  mkdir -p "$look/Contents/MacOS"
  sed "s/capture-proof</look</" experiments/capture-proof/Info.plist > "$look/Contents/Info.plist"
  cp target/debug/examples/look "$look/Contents/MacOS/look"
  sign "$look"
  ;;
start)
  mkdir -p "$folder"
  rm -f "$folder/in" "$folder/out"
  before=" $(all | tr '\n' ' ')"
  open -g -n --env "BONCUK_TRIAL=$folder" --env "BONCUK_UPDATES=${BONCUK_UPDATES:-}" --env "BONCUK_NEWS=${BONCUK_NEWS:-}" --env "BONCUK_COUNT=${BONCUK_COUNT:-}" --stdout "$folder/log" --stderr "$folder/log" "$app"
  tries=0
  while [ $tries -lt 100 ]; do
    for one in $(all); do case "$before" in *" $one "*) ;; *) echo "$one" > "$folder/pid"; exit ;; esac; done
    sleep 0.05
    tries=$((tries + 1))
  done
  echo "it did not start" >&2
  exit 1
  ;;
do)
  shift
  touch "$folder/out"
  before=$(wc -l < "$folder/out")
  printf '%s\n' "$@" > "$folder/next"
  mv "$folder/next" "$folder/in"
  tries=0
  while [ $(($(wc -l < "$folder/out") - before)) -lt $# ] && [ $tries -lt 600 ]; do sleep 0.05; tries=$((tries + 1)); done
  tail -n +$((before + 1)) "$folder/out"
  ;;
look) shift; open -n -W target/example-look.app --args "$@" ;;
stop) one=$(pid); [ -z "$one" ] || kill "$one" ;;
pid) pid ;;
esac
