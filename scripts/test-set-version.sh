#!/usr/bin/env bash
#
# Checks that setting the release version really changes the manifest, and
# changes nothing else in it.

set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

cp "$HERE/../app/Cargo.toml" "$WORK/Cargo.toml"

"$HERE/set-version.sh" 9.8.7-rc.1 "$WORK/Cargo.toml" >/dev/null
grep -qx 'version = "9.8.7-rc.1"' "$WORK/Cargo.toml" || { echo "FAIL: version not written"; exit 1; }

CHANGED="$(diff "$HERE/../app/Cargo.toml" "$WORK/Cargo.toml" | grep -c '^>' || true)"
[ "$CHANGED" = 1 ] || { echo "FAIL: $CHANGED lines changed, expected 1"; exit 1; }

printf '[package]\nname = "x"\n' > "$WORK/none.toml"
if "$HERE/set-version.sh" 1.2.3 "$WORK/none.toml" >/dev/null 2>&1; then
  echo "FAIL: a manifest without a version was accepted"; exit 1
fi
if "$HERE/set-version.sh" 'v1' "$WORK/Cargo.toml" >/dev/null 2>&1; then
  echo "FAIL: a malformed version was accepted"; exit 1
fi

echo "set-version: ok"
