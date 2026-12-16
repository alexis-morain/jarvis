#!/bin/sh
# Publish a GitHub release without waiting for macOS (#484).
#   publish-release.sh create <tag>   Windows and Linux installers, plus the .dmg the CI tested (dist/,
#                                   #487) or, without it, the one of the latest release
#   publish-release.sh macos <tag>    replace that .dmg with the one just built
# The links releases/latest/download/Jarvis-macOS.dmg must never break: every release holds a file with that name.
# A reused .dmg carries its version in the asset label, which updater.js reads before offering an update on a Mac.
set -eu

ACTION=${1:?Usage: publish-release.sh create|macos <tag>}
TAG=${2:?Usage: publish-release.sh create|macos <tag>}
DMG=Jarvis-macOS.dmg
NOTE="> **macOS :**"

case "$ACTION" in
create)
  set -- dist/Jarvis-Setup.exe dist/Jarvis-Linux-x64.deb dist/Jarvis-Linux-arm64.deb
  notes=""
  prev=$(gh release view --json tagName --jq .tagName 2>/dev/null || true)
  if [ -f "dist/$DMG" ]; then
    set -- "$@" "dist/$DMG"
  elif [ -n "$prev" ] && gh release download "$prev" --pattern "$DMG" --dir dist/previous --clobber; then
    # the latest release may itself hold an older .dmg: its label says which
    label=$(gh release view "$prev" --json assets --jq ".assets[] | select(.name == \"$DMG\") | .label // \"\"")
    version=$(printf '%s' "$label" | sed -n 's/.*(\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\)).*/\1/p')
    version=${version:-${prev#v}}
    set -- "$@" "dist/previous/$DMG#$DMG ($version)"
    notes="$NOTE l'installeur joint est celui de la version $version, en attendant celui de la ${TAG#v}."
  else
    echo "::warning title=No macOS installer::No earlier $DMG to attach: the macOS download link is broken until the macOS job succeeds."
  fi
  # the text of --notes goes above the generated notes
  gh release create "$TAG" "$@" --generate-notes --notes "$notes"
  ;;
macos)
  gh release upload "$TAG" "dist/$DMG" --clobber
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
