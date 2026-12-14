#!/bin/bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

mkdir -p "$WORK/tools" "$WORK/examples" "$WORK/src/panel"
cp "$ROOT"/{Cargo.toml,Cargo.lock,package.json,CHANGELOG.md} "$WORK/"
cp "$ROOT/examples/set-version.rs" "$WORK/examples/"
cp "$ROOT/tools/release-version.sh" "$WORK/tools/"
cp "$ROOT/src/panel/index.ts" "$WORK/src/panel/"
cd "$WORK"

CURRENT="$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml)"
TAG=v97.98.99-beta.1
VERSION="${TAG#v}"
cp Cargo.lock original.lock

test "$(bash tools/release-version.sh "$TAG" --prepare)" = prerelease
test "$(bash tools/release-version.sh "$TAG")" = prerelease
grep -Fx "version = \"$VERSION\"" Cargo.toml
grep -F "\"version\": \"$VERSION\"" package.json
grep -F "const VERSION = \"$VERSION\";" src/panel/index.ts
grep -Fx "## $VERSION" CHANGELOG.md

awk -v old="$CURRENT" -v new="$VERSION" '
  previous == "name = \"hats\"" && $0 == "version = \"" new "\"" {
    $0 = "version = \"" old "\""
  }
  { print; previous=$0 }
' Cargo.lock > normalized.lock
cmp original.lock normalized.lock

fingerprint() {
  cksum Cargo.toml Cargo.lock package.json src/panel/index.ts CHANGELOG.md
}

BEFORE="$(fingerprint)"
test "$(bash tools/release-version.sh "$TAG" --prepare)" = prerelease
test "$(fingerprint)" = "$BEFORE"

for invalid in v01.2.3 v1.2 v1.2.3-01 v1.2.3-beta..1 not-a-tag; do
  if bash tools/release-version.sh "$invalid" --prepare; then
    echo "accepted invalid release tag: $invalid" >&2
    exit 1
  fi
  test "$(fingerprint)" = "$BEFORE"
done

test "$(bash tools/release-version.sh v97.98.99 --prepare)" = stable
grep -Fx '## 97.98.99' CHANGELOG.md
grep -Fx "## $VERSION" CHANGELOG.md

cp CHANGELOG.md complete-notes.md
awk '!inserted && /^## / { print "## Unreleased\n"; inserted=1 } { print }' \
  complete-notes.md > CHANGELOG.md
test "$(bash tools/release-version.sh v97.99.0 --prepare)" = stable
grep -A 2 -Fx '## 97.99.0' CHANGELOG.md | grep -Fx 'Tagged release of the current source.'

echo "Tag-driven release preparation passed."
