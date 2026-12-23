#!/bin/sh
# Sends one release to a package manager (#653): publish-packages.sh winget|homebrew|aur <tag>
# GH_TOKEN reads the release. Secrets stay in the environment, never on a command line:
#   winget    WINGET_CREATE_GITHUB_TOKEN, and WINGETCREATE = path to wingetcreate.exe
#   homebrew  PACKAGES_TOKEN
#   aur       AUR_SSH_KEY
set -eu

CHANNEL=${1:?Usage: publish-packages.sh winget|homebrew|aur <tag>}
TAG=${2:?Usage: publish-packages.sh winget|homebrew|aur <tag>}
VERSION=${TAG#v}
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
DMG=Nemos-Desktop-macOS.dmg

skip() { echo "::notice title=$CHANNEL not updated::$1"; exit 0; }

# relative: wingetcreate.exe does not read the paths of Git Bash
rm -rf packages-out
mkdir packages-out

# a run started again after a newer release must not bring the packages back to this one
latest=$(gh release view --json tagName --jq .tagName)
[ "$latest" = "$TAG" ] || skip "$TAG is not the latest release ($latest)."

if [ "$CHANNEL" = homebrew ]; then
  # publish-release.sh labels the .dmg of an earlier version until this one's is built
  label=$(gh release view "$TAG" --json assets --jq ".assets[] | select(.name == \"$DMG\") | .label // \"\"")
  case "$label" in *"("*) skip "The release still holds the .dmg of an earlier version: $label." ;; esac
fi

gh release download "$TAG" --pattern SHA256SUMS.txt --dir packages-out
node "$ROOT/packaging/render.js" "$VERSION" packages-out/SHA256SUMS.txt packages-out "$CHANNEL"

# Copies the rendered files into a clone and pushes them, when they changed.
push() { # <clone> <branch> <file>...
  clone=$1 branch=$2
  shift 2
  for f in "$@"; do
    mkdir -p "$(dirname "$clone/$f")"
    cp "packages-out/$CHANNEL/$f" "$clone/$f"
  done
  git -C "$clone" add -- "$@"
  if git -C "$clone" diff --cached --quiet; then skip "Already at $VERSION."; fi
  git -C "$clone" -c user.name='github-actions[bot]' -c user.email='41898282+github-actions[bot]@users.noreply.github.com' \
    commit -qm "Nemos Desktop $VERSION"
  git -C "$clone" push -q origin "HEAD:$branch"
}

case "$CHANNEL" in
winget)
  "${WINGETCREATE:?}" submit --no-open --prtitle "Nemos.NemosDesktop version $VERSION" packages-out/winget
  ;;
homebrew)
  # the cask must hold the sum of the file people will download
  gh release download "$TAG" --pattern "$DMG" --dir packages-out
  (cd packages-out && grep -F "  $DMG" SHA256SUMS.txt | sha256sum -c -)
  # git asks gh for the password, which reads it from GH_TOKEN
  export GH_TOKEN="${PACKAGES_TOKEN:?}"
  export GIT_CONFIG_COUNT=2 GIT_CONFIG_KEY_0=credential.helper GIT_CONFIG_VALUE_0= \
    GIT_CONFIG_KEY_1=credential.helper GIT_CONFIG_VALUE_1='!gh auth git-credential'
  git clone -q --depth 1 https://github.com/nemos-suite/homebrew-tap.git packages-out/tap
  push packages-out/tap "$(git -C packages-out/tap symbolic-ref --short HEAD)" Casks/nemos-desktop.rb README.md
  ;;
aur)
  umask 077
  ssh_dir=$(mktemp -d)
  trap 'rm -rf "$ssh_dir"' EXIT
  printf '%s\n' "${AUR_SSH_KEY:?}" | tr -d '\r' >"$ssh_dir/key"
  cp "$ROOT/packaging/aur/known_hosts" "$ssh_dir/known_hosts"
  export GIT_SSH_COMMAND="ssh -i $ssh_dir/key -o IdentitiesOnly=yes -o StrictHostKeyChecking=yes -o UserKnownHostsFile=$ssh_dir/known_hosts -o GlobalKnownHostsFile=/dev/null"
  git clone -q ssh://aur@aur.archlinux.org/nemos-desktop-bin.git packages-out/aur-repo
  push packages-out/aur-repo master PKGBUILD .SRCINFO
  ;;
*)
  echo "Unknown channel: $CHANNEL" >&2
  exit 2
  ;;
esac
