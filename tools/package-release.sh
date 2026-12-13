#!/bin/bash
set -euo pipefail

TARGET="$1"
BINARY="$2"
OUT="$3"
case "$TARGET" in
  aarch64-apple-darwin) ;;
  *) echo "unsupported release target: $TARGET" >&2; exit 1 ;;
esac
STAGE="hats-$TARGET"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/$STAGE" "$OUT"
cp "$BINARY" "$WORK/$STAGE/hats"
cp README.md LICENSE CHANGELOG.md install.sh "$WORK/$STAGE/"
cp -R commands docs "$WORK/$STAGE/"
tar czf "$OUT/$STAGE.tar.gz" -C "$WORK" "$STAGE"
(cd "$OUT" && shasum -a 256 "$STAGE.tar.gz" > "$STAGE.tar.gz.sha256")
ls -l "$OUT/$STAGE.tar.gz"*
