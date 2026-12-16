#!/bin/sh
# Build jarvis-pty, the small macOS program behind the terminals of the App Code, for Apple silicon and Intel.
#   sh installer/macos/build-pty.sh <output file>
# Needs the Xcode command line tools (xcode-select --install). Exits with 3 when they are missing.
set -eu

OUT=${1:?Usage: sh installer/macos/build-pty.sh <output file>}
SRC="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)/jarvis-pty.c"
# Checked with xcode-select: calling clang without the tools opens macOS's "install the tools" window.
if ! xcode-select -p >/dev/null 2>&1; then
  echo "clang not found: install the Xcode command line tools (xcode-select --install)." >&2
  exit 3
fi
mkdir -p "$(dirname "$OUT")"
xcrun clang -O2 -Wall -arch arm64 -arch x86_64 -mmacosx-version-min=12.0 "$SRC" -o "$OUT"
# Apple silicon refuses to run unsigned code: an ad-hoc signature is enough here.
codesign --force --sign - "$OUT"
chmod 755 "$OUT"
