#!/bin/sh
# Publish a GitHub release without waiting for macOS (#484).
#   publish-release.sh create <tag>   Windows and Linux installers, plus the .dmg the CI tested (dist/,
#                                   #487) or, without it, the one of the latest release
#   publish-release.sh macos <tag>    replace that .dmg with the one just built
# The links releases/latest/download/Nemos-Desktop-macOS.dmg must never break: every release holds a file with that name.
# A reused .dmg carries its version in the asset label, which updater.js reads before offering an update on a Mac.
set -eu

ACTION=${1:?Usage: publish-release.sh create|macos <tag>}
TAG=${2:?Usage: publish-release.sh create|macos <tag>}
DMG=Nemos-Desktop-macOS.dmg
# Up to 1.63 the product was called Jarvis: every file is also published under that name, which the installed
# versions and the old links still ask for.
OLD_DMG=Jarvis-macOS.dmg
NOTE="> **macOS :**"

case "$ACTION" in
create)
  set -- dist/Nemos-Desktop-Setup.exe dist/Nemos-Desktop-Linux-x64.deb
  # GitHub's arm64 machines may be missing: the release then ships x64 only
  if [ -f dist/Nemos-Desktop-Linux-arm64.deb ]; then set -- "$@" dist/Nemos-Desktop-Linux-arm64.deb; fi
  notes=""
  prev=$(gh release view --json tagName --jq .tagName 2>/dev/null || true)
  if [ -f "dist/$DMG" ]; then
    set -- "$@" "dist/$DMG"
  elif [ -n "$prev" ] && gh release download "$prev" --pattern "$OLD_DMG" --dir dist/previous --clobber; then
    cp "dist/previous/$OLD_DMG" "dist/previous/$DMG"
    # the latest release may itself hold an older .dmg: its label says which
    label=$(gh release view "$prev" --json assets --jq ".assets[] | select(.name == \"$OLD_DMG\") | .label // \"\"")
    version=$(printf '%s' "$label" | sed -n 's/.*(\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\)).*/\1/p')
    version=${version:-${prev#v}}
    set -- "$@" "dist/previous/$DMG#$DMG ($version)" "dist/previous/$OLD_DMG#$OLD_DMG ($version)"
    notes="$NOTE l'installeur joint est celui de la version $version, en attendant celui de la ${TAG#v}."
  else
    echo "::warning title=No macOS installer::No earlier $DMG to attach: the macOS download link is broken until the macOS job succeeds."
  fi
  for f in "$@"; do
    case "$f" in dist/previous/*) continue ;; esac
    old=dist/Jarvis-${f#dist/Nemos-Desktop-}
    cp "$f" "$old"
    set -- "$@" "$old"
  done
  # the text of --notes goes above the generated notes
  # One SHA-256 line per asset (#586): the names in the file are the asset names, so the
  # `#label` of a reused .dmg is dropped.
  : >dist/SHA256SUMS.txt
  for f in "$@"; do
    (cd "$(dirname "${f%%#*}")" && sha256sum "$(basename "${f%%#*}")") >>dist/SHA256SUMS.txt
  done
  set -- "$@" dist/SHA256SUMS.txt
  gh release create "$TAG" "$@" --generate-notes --notes "$notes"
  ;;
macos)
  cp "dist/$DMG" "dist/$OLD_DMG"
  gh release upload "$TAG" "dist/$DMG" "dist/$OLD_DMG" --clobber
  # The .dmg of this release replaced the reused one: rewrite its lines in the checksums file (#586).
  gh release download "$TAG" --pattern SHA256SUMS.txt --dir dist --clobber >/dev/null 2>&1 || true
  grep -vF -e "  $DMG" -e "  $OLD_DMG" dist/SHA256SUMS.txt >dist/SHA256SUMS.tmp 2>/dev/null || : >dist/SHA256SUMS.tmp
  (cd dist && sha256sum "$DMG" "$OLD_DMG") >>dist/SHA256SUMS.tmp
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
