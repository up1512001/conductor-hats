#!/bin/bash

set -euo pipefail
MODE="$1"
REFERENCE="$2"
SOURCE="$REFERENCE/Contents/Resources/bin/.internal"
VERSION="$(tr -d '\n' < "$SOURCE/conductor-runtime.runner-version")"
test "$VERSION" = 2260a96be2ca6b9b
DATA="$HOME/Library/Application Support/com.conductor.app.hats"
CACHE="$DATA/runners/$VERSION"

verify_pair() {
  for file in conductor-runtime libsqlite3.dylib; do
    cmp "$SOURCE/$file" "$CACHE/$file"
    codesign --verify --strict "$CACHE/$file"
  done
}

runtime_pid() {
  ps -ax -o pid=,comm= | awk -v path="$CACHE/conductor-runtime" '
    { pid=$1; sub(/^[[:space:]]*[0-9]+[[:space:]]+/, ""); if ($0 == path) print pid }
  '
}

case "$MODE" in
  live)
    verify_pair
    for attempt in $(seq 1 30); do
      pid="$(runtime_pid)"
      if [[ "$pid" =~ ^[0-9]+$ ]]; then
        break
      fi
      if [[ "$attempt" == 30 ]]; then
        echo "native runtime is not running" >&2
        exit 1
      fi
      sleep 1
    done
    for attempt in $(seq 1 5); do
      test "$(runtime_pid)" = "$pid"
      if [[ -f "$CACHE/runner.log" ]] && grep -Eq 'conductor-runtime did not start|different Team IDs|runner exited during startup' "$CACHE/runner.log"; then
        echo "native runner startup failure detected" >&2
        exit 1
      fi
      sleep 1
    done
    echo "Vendor runtime and SQLite signatures verified; native runner remained alive."
    ;;
  upgrade)
    APP="$3"
    HATS="$4"
    test "${GITHUB_ACTIONS:-}" = true
    test -d "$CACHE"
    test -f "$DATA/conductor.db"
    for attempt in $(seq 1 30); do
      if [[ -z "$(runtime_pid)" ]] && ! /usr/sbin/lsof -t "$DATA/conductor.db" >/dev/null 2>&1; then
        break
      fi
      if [[ "$attempt" == 30 ]]; then
        echo "native runtime did not stop" >&2
        exit 1
      fi
      sleep 1
    done
    verify_pair
    printf '%s\n' hats-cache-fixture >> "$CACHE/runner.log"
    BEFORE="$(shasum -a 256 "$DATA/conductor.db" "$CACHE/runner.log")"
    codesign --force --sign - --preserve-metadata=flags "$CACHE/libsqlite3.dylib"
    if cmp -s "$SOURCE/libsqlite3.dylib" "$CACHE/libsqlite3.dylib"; then
      echo "fixture did not reproduce changed signature" >&2
      exit 1
    fi
    if "$HATS" verify --app "$APP"; then
      echo "verify accepted a stale runner cache" >&2
      exit 1
    fi
    "$HATS" repatch --isolated --no-launch --src "$REFERENCE" --app "$APP"
    "$HATS" verify --app "$APP"
    verify_pair
    test "$(shasum -a 256 "$DATA/conductor.db" "$CACHE/runner.log")" = "$BEFORE"
    echo "Stale runner cache repaired on upgrade; existing database and log unchanged."
    ;;
  *)
    echo "unknown runner validation mode" >&2
    exit 1
    ;;
esac
