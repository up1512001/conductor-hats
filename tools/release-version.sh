#!/bin/bash
set -euo pipefail

TAG="${1:-}"
MODE="${2:-}"
if [[ ! "$TAG" =~ ^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$ ]]; then
  echo "invalid release version: $TAG" >&2
  exit 1
fi

if [[ "$MODE" == --prepare ]]; then
  WORK="$(mktemp -d)"
  trap 'rm -rf "$WORK"' EXIT
  export CARGO_MANIFEST_DIR="$PWD"
  rustc --edition=2021 examples/set-version.rs -o "$WORK/set-version"
  "$WORK/set-version" "${TAG#v}" >&2
elif [[ -n "$MODE" ]]; then
  echo "unknown release version mode: $MODE" >&2
  exit 1
fi

VERSION="$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml)"
if [[ "$TAG" != "v$VERSION" ]]; then
  echo "release tag must match Cargo.toml version: v$VERSION" >&2
  exit 1
fi
if [[ "$TAG" == *-* ]]; then
  echo prerelease
else
  echo stable
fi
