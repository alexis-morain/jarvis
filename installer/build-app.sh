#!/bin/sh
# Builds the Nemos desktop app (Tauri v2) and its installer for Linux or macOS.
# The app embeds the Rust server and the page of public/: Node is not needed.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT/rust/crates/jarvis-tauri"

# the prebuilt CLI: compiling it with cargo install takes 8 minutes (#620)
tauri() { npx --yes "@tauri-apps/cli@2" "$@"; }

mkdir -p "$ROOT/dist"
case "$(uname -s)" in
  Darwin)
    # ad-hoc without a certificate: macOS ties the microphone's permission to a signed app
    [ -n "${APPLE_SIGNING_IDENTITY:-}" ] || export APPLE_SIGNING_IDENTITY=-
    # tauri.macos.conf.json puts it next to the program in Nemos Desktop.app
    sh "$ROOT/installer/macos/build-audio.sh" "$ROOT/dist/jarvis-audio"
    tauri build --bundles dmg
    cp target/release/bundle/dmg/*.dmg "$ROOT/dist/Nemos-Desktop-macOS.dmg"
    echo "Installer: dist/Nemos-Desktop-macOS.dmg"
    ;;
  *)
    tauri build --bundles deb
    case "$(uname -m)" in
      aarch64|arm64) name="Nemos-Desktop-Linux-arm64.deb" ;;
      *) name="Nemos-Desktop-Linux-x64.deb" ;;
    esac
    # a stable name: the README's download links must never change
    cp target/release/bundle/deb/*.deb "$ROOT/dist/$name"
    echo "Package: dist/$name"
    ;;
esac
