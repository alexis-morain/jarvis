#!/bin/sh
# Builds the Jarvis desktop app (Tauri v2) and its installer for Linux or macOS.
# The app embeds the Rust server and the page of public/: Node is not needed.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT/rust/crates/jarvis-tauri"

if ! command -v cargo-tauri >/dev/null 2>&1; then
  echo "Installing the Tauri CLI..."
  cargo install tauri-cli --version "^2"
fi

mkdir -p "$ROOT/dist"
case "$(uname -s)" in
  Darwin)
    cargo tauri build --bundles dmg
    cp target/release/bundle/dmg/*.dmg "$ROOT/dist/Jarvis-macOS.dmg"
    echo "Installer: dist/Jarvis-macOS.dmg"
    ;;
  *)
    cargo tauri build --bundles deb
    cp target/release/bundle/deb/*.deb "$ROOT/dist/"
    echo "Package: dist/"
    ;;
esac
