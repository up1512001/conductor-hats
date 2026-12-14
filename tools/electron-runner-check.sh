#!/bin/bash

set -euo pipefail
MODE="$1"
REFERENCE="$2"
SOURCE="$REFERENCE/Contents/Resources/bin/.internal"
VERSION="$(tr -d '\n' < "$SOURCE/conductor-runtime.runner-version")"
test "$VERSION" = 2260a96be2ca6b9b
CACHE="$HOME/Library/Application Support/com.conductor.app.hats/runners/$VERSION"

case "$MODE" in
  seed)
    test ! -e "$CACHE"
    mkdir -p "$CACHE"
    cp "$SOURCE/conductor-runtime" "$SOURCE/libsqlite3.dylib" "$CACHE/"
    codesign --force --sign - --preserve-metadata=flags "$CACHE/libsqlite3.dylib"
    if cmp -s "$SOURCE/libsqlite3.dylib" "$CACHE/libsqlite3.dylib"; then
      echo "fixture did not reproduce changed signature" >&2
      exit 1
    fi
    printf '%s\n' hats-cache-fixture > "$CACHE/runner.log"
    ;;
  cached|live)
    for file in conductor-runtime libsqlite3.dylib; do
      cmp "$SOURCE/$file" "$CACHE/$file"
      codesign --verify --strict "$CACHE/$file"
    done
    if [[ "$MODE" == cached ]]; then
      grep -Fx hats-cache-fixture "$CACHE/runner.log"
      exit 0
    fi
    runtime="$CACHE/conductor-runtime"
    for attempt in $(seq 1 30); do
      if ps -ax -o comm= | sed 's/^[[:space:]]*//' | grep -Fx "$runtime" >/dev/null; then
        break
      fi
      if [[ "$attempt" == 30 ]]; then
        echo "native runtime is not running" >&2
        exit 1
      fi
      sleep 1
    done
    if [[ -f "$CACHE/runner.log" ]] && grep -Eq 'conductor-runtime did not start|different Team IDs|runner exited during startup' "$CACHE/runner.log"; then
      echo "native runner startup failure detected" >&2
      exit 1
    fi
    echo "Vendor runtime and SQLite signatures verified; cached runner is alive."
    ;;
  *)
    echo "unknown runner validation mode" >&2
    exit 1
    ;;
esac
