#!/bin/sh
# Build dist/Jarvis-macOS.dmg on a Mac: a self-contained Jarvis.app (Node.js included, for Apple silicon and Intel)
# to drag into Applications. Nothing else to install. Run: sh installer/build-macos.sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
BUILD="$ROOT/build/macos"
APP="$BUILD/dmg/Jarvis.app"
RES="$APP/Contents/Resources"
OUT="$ROOT/dist/Jarvis-macOS.dmg"
VERSION=$(sed -n 's/^ *"version": *"\([^"]*\)".*/\1/p' "$ROOT/package.json" | head -n 1)

rm -rf "$BUILD"
mkdir -p "$APP/Contents/MacOS" "$RES/app" "$ROOT/dist"

echo "1/4 Jarvis files…"
cp "$ROOT"/*.js "$ROOT/package.json" "$ROOT/jarvis.sh" "$ROOT/LICENSE" "$ROOT/MES_CLES.example.txt" "$RES/app/"
cp -R "$ROOT/public" "$RES/app/public"
echo "    meeting recorder (jarvis-audio)…"
sh "$ROOT/installer/macos/build-audio.sh" "$RES/app/jarvis-audio"
echo "    terminals of the App Code (jarvis-pty)…"
sh "$ROOT/installer/macos/build-pty.sh" "$RES/app/jarvis-pty"

echo "2/4 Node.js (Apple silicon and Intel)…"
# Two separate programs rather than one merged with lipo, so each keeps the Node.js project's own signature.
sh "$ROOT/installer/fetch-node.sh" darwin-arm64 "$BUILD/node-arm64"
sh "$ROOT/installer/fetch-node.sh" darwin-x64 "$BUILD/node-x64"
mkdir -p "$RES/node"
mv "$BUILD/node-arm64/node" "$RES/node/node-arm64"
mv "$BUILD/node-x64/node" "$RES/node/node-x64"
mv "$BUILD/node-arm64/LICENSE" "$RES/node/LICENSE"

echo "3/4 Jarvis.app…"
# Same folders as install.sh, so the two kinds of install share your keys and notes.
cat >"$APP/Contents/MacOS/Jarvis" <<'EOF'
#!/bin/sh
RES="$(CDPATH= cd -- "$(dirname -- "$0")/../Resources" && pwd)"
case "$(uname -m)" in arm64) NODE="$RES/node/node-arm64" ;; *) NODE="$RES/node/node-x64" ;; esac
BASE="$HOME/Library/Application Support/Jarvis"
JARVIS_NODE="$NODE" JARVIS_DATA="$BASE/data" JARVIS_STATE="$BASE" exec sh "$RES/app/jarvis.sh" "$@"
EOF
chmod 755 "$APP/Contents/MacOS/Jarvis" "$RES/node/node-arm64" "$RES/node/node-x64"
cat >"$APP/Contents/Info.plist" <<EOF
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
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>LSUIElement</key><true/>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>NSMicrophoneUsageDescription</key><string>Jarvis listens to your microphone when you dictate, use hands-free mode or record a meeting.</string>
  <key>NSSpeechRecognitionUsageDescription</key><string>Jarvis uses Apple speech recognition to turn your speech into text.</string>
</dict>
</plist>
EOF
# The sentence macOS shows when Jarvis first asks for the microphone, in French on a French Mac.
mkdir -p "$RES/fr.lproj"
cat >"$RES/fr.lproj/InfoPlist.strings" <<'EOF'
"NSMicrophoneUsageDescription" = "Jarvis écoute ton micro quand tu dictes, utilises le mode mains libres ou enregistres une réunion.";
"NSSpeechRecognitionUsageDescription" = "Jarvis utilise la reconnaissance vocale d'Apple pour transformer ta voix en texte.";
EOF
ICONSET="$BUILD/Jarvis.iconset"
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s "$ROOT/public/icon-512.png" --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$RES/Jarvis.icns"

if [ -n "${JARVIS_SIGN_IDENTITY:-}" ]; then
  echo "Signing Jarvis.app…"
  # Notarization needs the hardened runtime on every program; V8 still needs to write and run JIT code under it.
  ENTITLEMENTS="$BUILD/node.entitlements"
  cat >"$ENTITLEMENTS" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>com.apple.security.cs.allow-jit</key><true/>
  <key>com.apple.security.cs.allow-unsigned-executable-memory</key><true/>
</dict>
</plist>
EOF
  for node in "$RES/node/node-arm64" "$RES/node/node-x64"; do
    codesign --force --options runtime --timestamp --entitlements "$ENTITLEMENTS" --sign "$JARVIS_SIGN_IDENTITY" "$node"
  done
  codesign --force --options runtime --timestamp --sign "$JARVIS_SIGN_IDENTITY" "$APP"
  codesign --verify --strict --verbose=2 "$APP"
fi

echo "4/4 Jarvis-macOS.dmg…"
ln -s /Applications "$BUILD/dmg/Applications"
rm -f "$OUT"
hdiutil create -volname "Jarvis" -srcfolder "$BUILD/dmg" -ov -format UDZO "$OUT" >/dev/null
[ -z "${JARVIS_SIGN_IDENTITY:-}" ] || codesign --force --timestamp --sign "$JARVIS_SIGN_IDENTITY" "$OUT"
echo "Done: $OUT"
