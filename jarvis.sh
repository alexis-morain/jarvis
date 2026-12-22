#!/bin/sh
# Nemos launcher for Linux and macOS (Windows uses Nemos.exe, the same Tauri app).
#   jarvis.sh               start the engine if needed, then open the Nemos window
#   jarvis.sh --background  start the engine only (used when the computer starts)
#   jarvis.sh --window      open the window only (the engine must already run)
#   jarvis.sh --toggle      turn hands-free mode on or off (bind it to a keyboard shortcut)
#   jarvis.sh --stop        stop the engine
# The window is the Tauri app (jarvis-tauri), which embeds the server; the engine alone is
# jarvis-server, for a computer that starts Nemos without a window.
set -u

APP_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PORT=${JARVIS_PORT:-47821}
URL="http://localhost:$PORT"
DATA_DIR=${JARVIS_DATA:-$APP_DIR}
case "$(uname -s)" in
  Darwin) OS=mac; STATE_DEFAULT="$HOME/Library/Application Support/Jarvis" ;;
  *) OS=linux; STATE_DEFAULT="${XDG_STATE_HOME:-$HOME/.local/state}/jarvis" ;;
esac
STATE_DIR=${JARVIS_STATE:-$STATE_DEFAULT}
PID_FILE="$STATE_DIR/server.pid"
LOG_FILE="$DATA_DIR/jarvis.log"

# The installed layout first, then a build tree (cargo build --release).
find_bin() {
  for d in "$APP_DIR" "$APP_DIR/../lib/jarvis" /opt/jarvis "$APP_DIR/rust/target/release" "$APP_DIR/../rust/target/release"; do
    [ -x "$d/$1" ] && { printf '%s\n' "$d/$1"; return 0; }
  done
  command -v "$1" 2>/dev/null && return 0
  return 1
}

SERVER=$(find_bin jarvis-server || true)
WINDOW=$(find_bin jarvis-tauri || find_bin Nemos || find_bin Jarvis || true)

say() { printf '%s\n' "$*" >&2; }

notify() {
  say "$1"
  if [ "$OS" = mac ]; then
    osascript -e "display dialog \"$1\" with title \"Nemos\" buttons {\"OK\"} default button 1" >/dev/null 2>&1 || true
  elif command -v notify-send >/dev/null 2>&1; then
    notify-send "Nemos" "$1" >/dev/null 2>&1 || true
  fi
}

port_open() {
  if command -v curl >/dev/null 2>&1; then
    curl -fsS --max-time 2 "$URL/api/status" >/dev/null 2>&1
  else
    (exec 3<>"/dev/tcp/127.0.0.1/$PORT") >/dev/null 2>&1
  fi
}

start_server() {
  port_open && return 0
  [ -n "$SERVER" ] || { notify "The Nemos engine is missing. Reinstall Nemos."; return 1; }
  mkdir -p "$DATA_DIR" "$STATE_DIR"
  [ -f "$LOG_FILE" ] && [ "$(wc -c <"$LOG_FILE")" -gt 500000 ] && rm -f "$LOG_FILE"
  (JARVIS_DATA="$DATA_DIR" JARVIS_PORT="$PORT" nohup "$SERVER" >>"$LOG_FILE" 2>&1 & echo $! >"$PID_FILE")
  i=0
  while [ $i -lt 50 ]; do
    port_open && return 0
    sleep 0.2
    i=$((i + 1))
  done
  notify "The Nemos engine didn't start. Details are in $LOG_FILE"
  return 1
}

open_window() {
  if [ -z "$WINDOW" ]; then
    # no app binary: fall back to the system browser (voice needs Chrome or Edge there)
    say "The Nemos window is missing: opening the page in your browser instead."
    if [ "$OS" = mac ]; then open "$URL"; else xdg-open "$URL" >/dev/null 2>&1 & fi
    return 0
  fi
  mkdir -p "$DATA_DIR"
  printf '%s window: %s\n' "$(date '+%Y-%m-%d %H:%M:%S')" "$WINDOW" >>"$LOG_FILE" 2>/dev/null
  JARVIS_DATA="$DATA_DIR" JARVIS_PORT="$PORT" nohup "$WINDOW" >/dev/null 2>&1 &
}

hotkey() {
  if command -v curl >/dev/null 2>&1; then
    curl -fsS -X POST -H "Content-Type: application/json" -d "{\"action\":\"$1\"}" "$URL/api/hotkey" >/dev/null 2>&1
  else
    return 1
  fi
}

stop_server() {
  if [ -f "$PID_FILE" ]; then
    kill "$(cat "$PID_FILE")" 2>/dev/null || true
    rm -f "$PID_FILE"
  fi
  port_open && say "Something else still answers on port $PORT." && return 1
  return 0
}

case "${1:-}" in
  --background) start_server ;;
  --window) open_window ;;
  --stop) stop_server ;;
  --toggle)
    start_server || exit 1
    # With no window open, the server replays the last hotkey to the window that opens next.
    hotkey handsfree-toggle || open_window
    ;;
  "") start_server && open_window ;;
  *) say "Usage: $0 [--background | --window | --toggle | --stop]"; exit 2 ;;
esac
