#!/bin/bash
set -euo pipefail

TAG="${1:-}"
VERSION="$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml)"
if [[ ! "$TAG" =~ ^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$ ]] ||
   [[ "$TAG" != "v$VERSION" ]]; then
  echo "release tag must match Cargo.toml version: v$VERSION" >&2
  exit 1
fi
if [[ "$TAG" == *-* ]]; then
  echo prerelease
else
  echo stable
fi
