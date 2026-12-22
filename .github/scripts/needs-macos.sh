#!/bin/sh
# Does a pull request change code only a Mac can check? GitHub is short of macOS machines: the others do not ask for one.
# Usage: sh .github/scripts/needs-macos.sh <base> [<head>]   -> prints true or false
set -eu

base=$1
head=${2:-HEAD}

files=$(git diff --name-only "$base" "$head")
if printf '%s\n' "$files" | grep -qE '^(installer/(macos/|build-app\.sh|smoke-test\.sh)|rust/crates/nemos-tauri/(macos/|Info\.plist|tauri\.macos\.conf\.json|src/(mac|grab|speech_mac|unix)\.rs)|\.github/workflows/ci\.yml)'; then
  echo true
# -W shows the whole function: a line changed under a cfg(target_os = "macos") counts too
elif git diff -W "$base" "$head" -- 'rust/*.rs' 'rust/*.toml' | grep -q '"macos"'; then
  echo true
else
  echo false
fi
