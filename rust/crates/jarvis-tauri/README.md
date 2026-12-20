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
./target/debug/jarvis-tauri.exe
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

## What is ported here

- The server (all of `jarvis-http`) runs in-process, on the loopback only.
- The window shows `public/` unchanged.
- The tray icon: "Ouvrir Jarvis", "Quitter".
- The global shortcuts: Ctrl + Windows (shows the window and broadcasts `show`, which the page
  listens for on `/api/events`), Ctrl + Alt + J.

## Not ported yet (named honestly)

- The floating sphere next to the cursor, and the `Assistant` overlay of `Assistant.cs`.
- The screen capture (`ScreenCaptureKit`, `Graphics.CopyFromScreen`): `/api/screen` still answers the
  "Jarvis.exe doit être lancé" error, and the Assistant falls back to the page's own capture.
- The native dictation engines (`Speech` on Windows/macOS): `/api/native-speech/*` answers
  `nativeSpeechUnavailable`.
- The meeting recorder (`mic`/`system` audio): `/api/meeting/start` still answers that recording is
  not available.
- The C# launcher tools of `local-tools.js` (`pc-clavier`, `pc-imprimer`, `pc-lire-ecran`,
  `pc-presse-papiers`, `pc-boutons`, `pc-guide`, `pc-fenetre`).

Each of these is a native feature that the page degrades from gracefully: the rest of Jarvis works.
