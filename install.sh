#!/bin/sh
# Install Jarvis for the current user on Linux or macOS (no administrator rights needed).
#   sh install.sh               install or update Jarvis
#   sh install.sh --autostart   same, and start Jarvis quietly when you log in
#   sh install.sh --uninstall   remove Jarvis (your keys and notes are kept)
set -eu

SRC=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
case "$(uname -s)" in
  Darwin)
    OS=mac
    BASE="$HOME/Library/Application Support/Jarvis"
    APP_BUNDLE="$HOME/Applications/Jarvis.app"
    AGENT="$HOME/Library/LaunchAgents/io.github.vianmora.jarvis.plist"
    ;;
  Linux)
    OS=linux
    BASE="${XDG_DATA_HOME:-$HOME/.local/share}/jarvis"
    DESKTOP="${XDG_DATA_HOME:-$HOME/.local/share}/applications/jarvis.desktop"
    AUTOSTART="${XDG_CONFIG_HOME:-$HOME/.config}/autostart/jarvis.desktop"
    ;;
  *) echo "This installer is for Linux and macOS. On Windows, use Jarvis-Setup.exe."; exit 1 ;;
esac
APP_DIR="$BASE/app"
DATA_DIR="$BASE/data"
STATE_DIR="$BASE"
BIN="$HOME/.local/bin/jarvis"

# The common folder where Jarvis gathers the code apps' skills, agents and memory (Claude Code, Vibe…),
# asked once here (#372). Enter keeps the sane default (the data folder); it can be changed at any time
# in Jarvis's settings. Jarvis only honours it at its first launch.
HARNAIS_DIR="${JARVIS_HARNAIS_DIR:-}"
if [ -z "$HARNAIS_DIR" ] && [ -t 0 ]; then
  printf "Folder for the code apps' skills and agents (Enter = %s/harnais): " "$DATA_DIR"
  read -r HARNAIS_DIR || HARNAIS_DIR=""
fi

uninstall() {
  [ -x "$BIN" ] && "$BIN" --stop >/dev/null 2>&1 || true
  rm -rf "$APP_DIR" "$BASE/node" "$STATE_DIR/browser"
  rm -f "$BIN" "$STATE_DIR/server.pid"
  if [ "$OS" = mac ]; then
    launchctl unload "$AGENT" >/dev/null 2>&1 || true
    rm -rf "$APP_BUNDLE"
    rm -f "$AGENT"
  else
    rm -f "$DESKTOP" "$AUTOSTART"
  fi
  echo "Jarvis is uninstalled."
  echo "Your keys, notes and conversations are kept in: $DATA_DIR"
  echo "Delete that folder too if you don't plan to reinstall Jarvis."
}

AUTOSTART_ON=0
case "${1:-}" in
  --uninstall) uninstall; exit 0 ;;
  --autostart) AUTOSTART_ON=1 ;;
  "") ;;
  *) echo "Usage: sh install.sh [--autostart | --uninstall]"; exit 2 ;;
esac

# A launcher started from the desktop doesn't see the PATH of your shell (nvm, Homebrew), so remember where node is.
# No Node.js 18 or later on this computer: Jarvis gets its own copy (checked against node-runtime.txt), nothing to install by hand.
NODE=$(command -v node || true)
if [ -n "$NODE" ] && ! "$NODE" -e "process.exit(+process.versions.node.split('.')[0] >= 18 ? 0 : 1)" 2>/dev/null; then
  echo "Your Node.js ($("$NODE" --version)) is too old for Jarvis: Jarvis will use its own copy."
  NODE=
fi
if [ -z "$NODE" ]; then
  PINNED=$(grep -v '^#' "$SRC/installer/node-runtime.txt" | head -n 1 | tr -d '\r ')
  if [ "$("$BASE/node/node" --version 2>/dev/null)" != "$PINNED" ]; then
    sh "$SRC/installer/fetch-node.sh" auto "$BASE/node" || {
      echo "Jarvis couldn't download Node.js. Check your Internet connection, then run this installer again."
      exit 1
    }
  fi
  NODE="$BASE/node/node"
fi

echo "Installing Jarvis in $APP_DIR"
[ -x "$BIN" ] && "$BIN" --stop >/dev/null 2>&1 || true
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR" "$DATA_DIR" "$(dirname "$BIN")"
cp "$SRC"/*.js "$SRC/package.json" "$SRC/jarvis.sh" "$SRC/LICENSE" "$SRC/MES_CLES.example.txt" "$APP_DIR/"
cp -R "$SRC/public" "$APP_DIR/public"
chmod +x "$APP_DIR/jarvis.sh"

# Meeting recording: a small program built here on a Mac, the system's sound tools on Linux.
if [ "$OS" = mac ]; then
  echo "Building the meeting recorder…"
  sh "$SRC/installer/macos/build-audio.sh" "$APP_DIR/jarvis-audio" >/dev/null 2>&1 ||
    echo "(Meeting recording needs Apple's command line tools: run xcode-select --install, then this installer again. Or install Jarvis-macOS.dmg instead.)"
  # the terminals of the App Code; without it, its sessions open in the Terminal app
  sh "$SRC/installer/macos/build-pty.sh" "$APP_DIR/jarvis-pty" >/dev/null 2>&1 || true
elif ! command -v parec >/dev/null 2>&1 && ! command -v pw-record >/dev/null 2>&1; then
  echo "(To record the computer sound in meetings, install pulseaudio-utils, e.g. sudo apt install pulseaudio-utils.)"
fi

# Keys and notes of a dev copy (start.sh) are brought over on the first install only.
if [ ! -f "$DATA_DIR/MES_CLES.txt" ] && [ -f "$SRC/MES_CLES.txt" ]; then
  cp "$SRC/MES_CLES.txt" "$DATA_DIR/MES_CLES.txt"
  chmod 600 "$DATA_DIR/MES_CLES.txt"
  echo "Copied your keys (MES_CLES.txt) into $DATA_DIR"
fi

cat >"$BIN" <<EOF
#!/bin/sh
JARVIS_NODE='$NODE' JARVIS_DATA='$DATA_DIR' JARVIS_STATE='$STATE_DIR' JARVIS_HARNAIS_DIR='$HARNAIS_DIR' exec sh '$APP_DIR/jarvis.sh' "\$@"
EOF
chmod +x "$BIN"

if [ "$OS" = linux ]; then
  mkdir -p "$(dirname "$DESKTOP")"
  cat >"$DESKTOP" <<EOF
[Desktop Entry]
Type=Application
Name=Jarvis
Comment=Voice assistant: talk, take meeting notes, stay focused
Exec="$BIN"
Icon=$APP_DIR/public/icon-512.png
Terminal=false
Categories=Utility;Office;
StartupNotify=false
Actions=Toggle;Stop;

[Desktop Action Toggle]
Name=Hands-free mode on/off
Exec="$BIN" --toggle

[Desktop Action Stop]
Name=Quit Jarvis
Exec="$BIN" --stop
EOF
  command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$(dirname "$DESKTOP")" >/dev/null 2>&1 || true
  if [ $AUTOSTART_ON = 1 ]; then
    mkdir -p "$(dirname "$AUTOSTART")"
    sed -e "s|^Exec=\"$BIN\"\$|Exec=\"$BIN\" --background|" -e '/^Actions=/d' -e '/^\[Desktop Action/,$d' "$DESKTOP" >"$AUTOSTART"
    echo "Jarvis will start quietly when you log in."
  fi
else
  # A minimal app bundle so Jarvis can be opened from Launchpad, Spotlight or the Dock.
  rm -rf "$APP_BUNDLE"
  mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources"
  cat >"$APP_BUNDLE/Contents/MacOS/Jarvis" <<EOF
#!/bin/sh
exec '$BIN' "\$@"
EOF
  chmod +x "$APP_BUNDLE/Contents/MacOS/Jarvis"
  VERSION=$("$NODE" -p "require('$APP_DIR/package.json').version")
  cat >"$APP_BUNDLE/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Jarvis</string>
  <key>CFBundleDisplayName</key><string>Jarvis</string>
  <key>CFBundleIdentifier</key><string>io.github.vianmora.jarvis</string>
  <key>CFBundleExecutable</key><string>Jarvis</string>
  <key>CFBundleIconFile</key><string>Jarvis</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>LSUIElement</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Jarvis records your microphone during the meetings you choose to record, to transcribe them.</string>
</dict>
</plist>
EOF
  # Icon: built from the PNG with the tools that ship with macOS; Jarvis works without it.
  make_icon() {
    for s in 16 32 128 256 512; do
      sips -z $s $s "$APP_DIR/public/icon-512.png" --out "$1/icon_${s}x${s}.png" >/dev/null 2>&1 || return 1
    done
    iconutil -c icns "$1" -o "$APP_BUNDLE/Contents/Resources/Jarvis.icns" >/dev/null 2>&1
  }
  TMP=$(mktemp -d)
  mkdir -p "$TMP/Jarvis.iconset"
  make_icon "$TMP/Jarvis.iconset" || echo "(No icon for Jarvis.app: sips/iconutil failed. Jarvis works without it.)"
  rm -rf "$TMP"
  if [ $AUTOSTART_ON = 1 ]; then
    mkdir -p "$(dirname "$AGENT")"
    cat >"$AGENT" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>io.github.vianmora.jarvis</string>
  <key>ProgramArguments</key><array><string>$BIN</string><string>--background</string></array>
  <key>RunAtLoad</key><true/>
  <key>AbandonProcessGroup</key><true/>
</dict>
</plist>
EOF
    echo "Jarvis will start quietly when you log in."
  fi
fi

echo
echo "Jarvis is installed."
if [ "$OS" = mac ]; then
  echo "  Open it from Launchpad or Spotlight (\"Jarvis\"), or run: $BIN"
else
  echo "  Open it from your applications menu (\"Jarvis\"), or run: $BIN"
fi
echo "  Hands-free mode on/off from anywhere: bind a keyboard shortcut to \"$BIN --toggle\""
echo "  Your keys and notes are kept in: $DATA_DIR"
case ":$PATH:" in *":$HOME/.local/bin:"*) ;; *) echo "  (Add $HOME/.local/bin to your PATH to type \"jarvis\" in a terminal.)" ;; esac
echo
echo "Google Chrome is needed for voice: https://www.google.com/chrome/"
