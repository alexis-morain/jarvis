# jarvis-tauri — the desktop host

The Rust server in a Tauri v2 webview: the page in `public/` is shown in the system webview
(WebView2 on Windows, WKWebView on macOS, WebKitGTK on Linux), so Chrome is not needed any more. It
replaces `Jarvis.exe` (`installer/Launcher.cs`): the window, the tray icon and the global shortcuts.

This crate is **excluded from the API workspace** (`rust/Cargo.toml`): building it needs a desktop
toolchain, which the API CI does not have. Build it on its own.

## Build and run

Windows (needs the WebView2 runtime, present on Windows 10+):

```sh
cargo build --manifest-path crates/jarvis-tauri/Cargo.toml
./crates/jarvis-tauri/target/debug/jarvis-tauri.exe
```

Linux (needs the WebKitGTK development packages):

```sh
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev \
  libssl-dev libayatana-appindicator3-dev librsvg2-dev
cargo build --manifest-path crates/jarvis-tauri/Cargo.toml
```

macOS: Xcode command line tools.

The same environment variables as `server.js` are honoured (`JARVIS_PORT`, `JARVIS_DATA`,
`JARVIS_PUBLIC`): the host starts the server on `127.0.0.1:$JARVIS_PORT` and opens the page on it.

## What it does

- The server (all of `jarvis-http`) runs in-process, on the loopback only; the window shows `public/`.
- `ui.rs`: the main window, the small sphere (`bubble.html`), the Assistant's window, and the panels drawn
  over the other windows (`panel.html`). The tray icon and Ctrl + Alt + J are in `main.rs`.
- `recorder.rs`, `audio.rs`: the meeting recorder.
- Windows only: `hotkeys.rs` (push-to-talk and dictation into the other apps), `win.rs` (windows, typing,
  captures), `actions.rs` (print, read, list the buttons, guide, click and type, for `jarvis-core`'s `pc.rs`;
  Ctrl + Alt + Esc stops everything), `focus.rs` (the Focus timer and its reminder).

## Not ported yet

- The dictation engines of Windows and macOS (#569): `/api/native-speech/*` answers `nativeSpeechUnavailable`.
- The sphere next to the text cursor, and the missions of the Assistant.
- On macOS and Linux: the shortcuts, dictation and computer control listed above as Windows only.
