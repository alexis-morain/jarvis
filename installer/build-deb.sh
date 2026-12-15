#!/bin/sh
# Build a Debian/Ubuntu package with Node.js included: double-click it to install Jarvis, nothing else to install.
#   sh installer/build-deb.sh x64     -> dist/Jarvis-Linux-x64.deb   (most PCs)
#   sh installer/build-deb.sh arm64   -> dist/Jarvis-Linux-arm64.deb (Raspberry Pi 4/5, ARM laptops)
# Needs dpkg-deb (Debian, Ubuntu, or the dpkg package elsewhere).
set -eu

ARCH=${1:-x64}
case "$ARCH" in
  x64) DEB_ARCH=amd64 ;;
  arm64) DEB_ARCH=arm64 ;;
  *) echo "Usage: sh installer/build-deb.sh [x64 | arm64]"; exit 2 ;;
esac
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
PKG="$ROOT/build/deb-$ARCH"
OPT="$PKG/opt/jarvis"
OUT="$ROOT/dist/Jarvis-Linux-$ARCH.deb"
VERSION=$(sed -n 's/^ *"version": *"\([^"]*\)".*/\1/p' "$ROOT/package.json" | head -n 1)

rm -rf "$PKG"
mkdir -p "$OPT/app" "$PKG/DEBIAN" "$PKG/usr/bin" "$PKG/usr/share/applications" "$PKG/usr/share/icons/hicolor/512x512/apps" "$PKG/usr/share/doc/jarvis" "$ROOT/dist"

cp "$ROOT"/*.js "$ROOT/package.json" "$ROOT/jarvis.sh" "$ROOT/LICENSE" "$ROOT/MES_CLES.example.txt" "$OPT/app/"
cp -R "$ROOT/public" "$OPT/app/public"
sh "$ROOT/installer/fetch-node.sh" "linux-$ARCH" "$OPT/node"
cp "$ROOT/public/icon-512.png" "$PKG/usr/share/icons/hicolor/512x512/apps/jarvis.png"
cp "$ROOT/LICENSE" "$PKG/usr/share/doc/jarvis/copyright"
cp "$OPT/node/LICENSE" "$PKG/usr/share/doc/jarvis/node-LICENSE"

# Same data folders as install.sh: each person on the computer keeps their own keys and notes.
cat >"$PKG/usr/bin/jarvis" <<'EOF'
#!/bin/sh
BASE="${XDG_DATA_HOME:-$HOME/.local/share}/jarvis"
JARVIS_NODE=/opt/jarvis/node/node JARVIS_DATA="$BASE/data" JARVIS_STATE="$BASE" exec sh /opt/jarvis/app/jarvis.sh "$@"
EOF

cat >"$PKG/usr/share/applications/jarvis.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Jarvis
Comment=Voice assistant: talk, take meeting notes, stay focused
Exec=jarvis
Icon=jarvis
Terminal=false
Categories=Utility;Office;
StartupNotify=false
Actions=Toggle;Stop;

[Desktop Action Toggle]
Name=Hands-free mode on/off
Exec=jarvis --toggle

[Desktop Action Stop]
Name=Quit Jarvis
Exec=jarvis --stop
EOF

SIZE=$(du -sk "$PKG" | cut -f 1)
cat >"$PKG/DEBIAN/control" <<EOF
Package: jarvis
Version: $VERSION
Architecture: $DEB_ARCH
Maintainer: Jarvis <https://github.com/jarvis-la-suite/jarvis/issues>
Installed-Size: $SIZE
Section: utils
Priority: optional
Homepage: https://github.com/jarvis-la-suite/jarvis
Recommends: pulseaudio-utils
Suggests: google-chrome-stable
Description: Free voice assistant
 Talk to Jarvis and it answers out loud: questions, meeting notes with live
 transcription, calendar, focus mode, in 10 languages. Voice needs Google Chrome.
 Node.js is included.
EOF
# Stop a running engine before an upgrade or removal, so the new files are used.
cat >"$PKG/DEBIAN/prerm" <<'EOF'
#!/bin/sh
pkill -f /opt/jarvis/app/server.js >/dev/null 2>&1 || true
exit 0
EOF
cat >"$PKG/DEBIAN/postinst" <<'EOF'
#!/bin/sh
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q /usr/share/icons/hicolor || true
exit 0
EOF

find "$PKG" -type d -exec chmod 755 {} +
find "$PKG" -type f -exec chmod 644 {} +
chmod 755 "$PKG/usr/bin/jarvis" "$OPT/node/node" "$OPT/app/jarvis.sh" "$PKG/DEBIAN/prerm" "$PKG/DEBIAN/postinst"
rm -f "$OUT"
dpkg-deb --root-owner-group -Zxz --build "$PKG" "$OUT"
echo "Done: $OUT"
