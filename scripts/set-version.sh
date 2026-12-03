#!/usr/bin/env bash
#
# Writes the release version into the crate manifest, and fails if it didn't.
#
#   scripts/set-version.sh 2.1.0 [path/to/Cargo.toml]
#
# Only the [package] version changes: the first `version = ` line at the start
# of a line. awk rather than sed, because the `0,/re/` address this used to rely
# on is a GNU extension: BSD sed on macOS exits 0 and changes nothing, which
# would ship a build that calls itself the previous version forever.

set -euo pipefail

VERSION="${1:?usage: set-version.sh VERSION [MANIFEST]}"
MANIFEST="${2:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/app/Cargo.toml}"

if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.+-]+)?$ ]]; then
  echo "set-version: '$VERSION' is not a semantic version" >&2
  exit 1
fi

STAGED="$(mktemp)"
trap 'rm -f "$STAGED"' EXIT

awk -v version="$VERSION" '
  !done && /^version = "/ { print "version = \"" version "\""; done = 1; next }
  { print }
' "$MANIFEST" > "$STAGED"
cat "$STAGED" > "$MANIFEST"

WRITTEN="$(awk -F'"' '/^version = /{print $2; exit}' "$MANIFEST")"
if [ "$WRITTEN" != "$VERSION" ]; then
  echo "set-version: $MANIFEST says '$WRITTEN', expected '$VERSION'" >&2
  exit 1
fi

echo "$MANIFEST is now $VERSION"
