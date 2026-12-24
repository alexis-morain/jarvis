#!/bin/sh
# Publish a GitHub release without waiting for macOS (#484).
#   publish-release.sh create <tag>   Windows and Linux installers, plus the .dmg the CI tested (dist/,
#                                   #487) or, without it, the one of the latest release
#   publish-release.sh macos <tag>    replace that .dmg with the one just built
# The links releases/latest/download/Nemos-Desktop-macOS.dmg must never break: every release holds a file with that name.
# A reused .dmg carries its version in the asset label, which updater.rs reads before offering an update on a Mac.
# The .dmg.sig next to it lets a Mac update itself (#651): it must always be the signature of the published .dmg.
set -eu

ACTION=${1:?Usage: publish-release.sh create|macos <tag>}
TAG=${2:?Usage: publish-release.sh create|macos <tag>}
DMG=Nemos-Desktop-macOS.dmg
SIG=$DMG.sig
NOTE="> **macOS :**"

# Signs dist/$DMG with the project's update key (tauri signer reads it from the environment).
# Without it (a fork), the release goes on unsigned and Macs keep the download page.
sign() {
  rm -f "dist/$SIG"
  if [ -z "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then return 0; fi
  # an exact version: this program sees the private key
  if ! npx --yes "@tauri-apps/cli@2.13.1" signer sign "dist/$DMG" >/dev/null; then
    rm -f "dist/$SIG"
    echo "::warning title=macOS update not signed::tauri signer failed: Macs cannot update themselves to this release."
  fi
}

case "$ACTION" in
create)
  set -- dist/Nemos-Desktop-Setup.exe dist/Nemos-Desktop-Linux-x64.deb
  # GitHub's arm64 machines may be missing: the release then ships x64 only
  if [ -f dist/Nemos-Desktop-Linux-arm64.deb ]; then set -- "$@" dist/Nemos-Desktop-Linux-arm64.deb; fi
  notes=""
  sig=""
  prev=$(gh release view --json tagName --jq .tagName 2>/dev/null || true)
  if [ -f "dist/$DMG" ]; then
    set -- "$@" "dist/$DMG"
    sign
    if [ -f "dist/$SIG" ]; then sig="dist/$SIG"; fi
  elif [ -n "$prev" ] && gh release download "$prev" --pattern "$DMG" --dir dist/previous --clobber; then
    # the latest release may itself hold an older .dmg: its label says which
    label=$(gh release view "$prev" --json assets --jq ".assets[] | select(.name == \"$DMG\") | .label // \"\"")
    version=$(printf '%s' "$label" | sed -n 's/.*(\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\)).*/\1/p')
    version=${version:-${prev#v}}
    set -- "$@" "dist/previous/$DMG#$DMG ($version)"
    # the signature published with that .dmg, never a new one: an old file is not signed again
    if gh release download "$prev" --pattern "$SIG" --dir dist/previous --clobber; then sig="dist/previous/$SIG"; fi
    notes="$NOTE l'installeur joint est celui de la version $version, en attendant celui de la ${TAG#v}."
  else
    echo "::warning title=No macOS installer::No earlier $DMG to attach: the macOS download link is broken until the macOS job succeeds."
  fi
  # the text of --notes goes above the generated notes
  # One SHA-256 line per asset (#586): the names in the file are the asset names, so the
  # `#label` of a reused .dmg is dropped.
  : >dist/SHA256SUMS.txt
  for f in "$@"; do
    (cd "$(dirname "${f%%#*}")" && sha256sum "$(basename "${f%%#*}")") >>dist/SHA256SUMS.txt
  done
  set -- "$@" dist/SHA256SUMS.txt
  if [ -n "$sig" ]; then set -- "$@" "$sig"; fi
  gh release create "$TAG" "$@" --generate-notes --notes "$notes"
  ;;
macos)
  sign
  # the reused .dmg's signature must not stay next to the new one
  gh release delete-asset "$TAG" "$SIG" --yes >/dev/null 2>&1 || true
  gh release upload "$TAG" "dist/$DMG" --clobber
  if [ -f "dist/$SIG" ]; then gh release upload "$TAG" "dist/$SIG" --clobber; fi
  # The .dmg of this release replaced the reused one: rewrite its line in the checksums file (#586).
  gh release download "$TAG" --pattern SHA256SUMS.txt --dir dist --clobber >/dev/null 2>&1 || true
  grep -vF -e "  $DMG" dist/SHA256SUMS.txt >dist/SHA256SUMS.tmp 2>/dev/null || : >dist/SHA256SUMS.tmp
  (cd dist && sha256sum "$DMG") >>dist/SHA256SUMS.tmp
  mv dist/SHA256SUMS.tmp dist/SHA256SUMS.txt
  gh release upload "$TAG" dist/SHA256SUMS.txt --clobber
  # two steps: a failed read must stop here, not empty the notes
  gh release view "$TAG" --json body --jq .body >dist/body.md
  grep -vF "$NOTE" dist/body.md >dist/notes.md || true
  gh release edit "$TAG" --notes-file dist/notes.md
  ;;
*)
  echo "Unknown action: $ACTION" >&2
  exit 2
  ;;
esac
