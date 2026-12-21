# Jarvis

The shipped Jarvis, in Rust: a Tauri v2 desktop host (`crates/jarvis-tauri`) around a local server
(`jarvis-server` / `jarvis-http` / `jarvis-core`) that serves the page of `public/`. Node and the C#
launcher are gone (#608).

## Crates

- `jarvis-core`: paths and environment, keys (`MES_CLES.txt`), dictionary, status, settings, prompts,
  memory, stats, sessions, agenda, backup, usage, providers, chain, notes folder, agents, connectors,
  MCP server store, services catalogue, open-url, feedback, local file guards.
- `jarvis-http`: axum router, loopback guards, static files of `public/`, and the API routes.
- `jarvis-server`: binary entry point (port 47821 by default, loopback only).

## Run

```sh
cd rust
cargo run -p jarvis-server
```

Environment variables, same meaning as `server.js`:

- `JARVIS_PORT`: port on `127.0.0.1` (default 47821).
- `JARVIS_DATA`: data folder (default: current folder when `./public` exists, otherwise the binary folder).
- `JARVIS_PUBLIC`: folder served for the page (default: `./public` when present, otherwise next to the binary).

## Test

```sh
cd rust
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --all-targets --locked
cargo build --workspace --locked
```

The desktop host is a separate workspace (it needs a desktop toolchain):

```sh
cargo build --manifest-path crates/jarvis-tauri/Cargo.toml
```

## Implemented for now

- `GET /api/status`, `GET`/`PUT /api/dictionary`.
- Static delivery of `public/`, same MIME types and `Introuvable` 404 as `server.js`.
- `Host` (`localhost:<port>`, `127.0.0.1:<port>`) and non-GET `Origin` guards.
- Settings, prompts, memories, stats, sessions, agenda, backup and usage counters.
- Providers, chat model lists, chat, dictation and transcription routes.
- Notes folder (`/api/notes-folder`).
- Agents (`/api/agents`).
- Connectors (`/api/connectors`), MCP server store (`/api/mcp`), open-url and feedback.
- The user's tools catalogue (`/api/tools`) with the Brevo sender, and the run of a confirmed tool
  (webhook, chat, Brevo, SMTP e-mail, Notion task, MCP). `extract` pulls the `[[OUTIL: …]]` tags.
- `mailer.js` (SMTP with SSL/STARTTLS and AUTH) and `connector.js` (Notion REST: token check, task
  creation) for the e-mail and Notion tools.
- Local file guards (allow-list, symlinks, system folders) and the file actions: list, search, read a
  small text file, plan, apply and undo (journal `fichiers-annulation.json`), as a library.
- MCP client (stdio and streamable HTTP): starting a server, `tools/list`, `tools/call`, `Tester`
  (`POST /api/mcp/<id>/test`), the untrusted-result fence of the prompt, the read-only in-turn calls,
  the `[[DECRIRE_OUTIL]]` / `[[CONNECTER_MCP]]` tags, the import from Claude/ChatGPT/Mistral and the
  one-click OAuth connection (`/api/mcp/import`, `/api/mcp/connect`, `/oauth/callback`).
- The piloted browser (`browser-pilot.js`): a Chrome with its own profile driven over the DevTools
  protocol through a small hand-written loopback WebSocket client (no extra crate); password and
  payment fields are refused.
- Acting on the computer (`/api/actions`, `/api/activity`): the settings (`actions.json`), the tool
  catalogue, the plan/confirm/cancel flow, "always allow" and "never" lists, the journal
  (`actions.log`), the emergency stop, the web tools (search, page, download) with the internal-address
  guards, the shell tool (`pc-commande`, `local-shell.js`) and the file tools. The C# launcher tools
  (keyboard, mouse, printer, screen, controls list, guide) and the piloted browser answer "pas encore
  disponible" until the Tauri host (#607).
- The AI dialogue turn (`/api/turn`), the Assistant app, the meeting notes and their AI summary, the
  agents, the savoir-faire and the casquettes, the skills store.
- Settings > AI: `aiState`, the apps, the engines, the model states (`etat-modeles.json`), the model
  lists of the services (`/api/chain/models`, `/api/models`), adding/trying/removing a service.
- The App Code app: the pseudo-terminal opened directly with `portable-pty` (no `jarvis-pty` helper),
  the harnesses and their signals (the Claude hook, the OpenCode event stream, the Codex log,
  Antigravity), the sessions, `/api/code/*`.
- The machine and disk screens (`/api/machine`, `/api/disk-usage`), the local models (Ollama),
  the one-click update, the wake log, the hotkeys and the event stream.
- Recording a meeting: the recorder protocol (`/api/recorder/*`, the chunks, the silence count) and
  the transcription of the chunks (`transcribe.rs`, `stt.rs`: Gemini and the OpenAI-compatible
  services), with the AI clean-up at the end. The live WebSocket stream is not ported.
- The agents screen (`/api/agents`), the seeded default agents, Jarvis's identity, and the Claude
  Code agents of this computer (`/api/agents/claude-local`).
- The harness folder screen (`/api/harnais`): the state and the environment each harness is started
  with. The Claude Code agents scan (`claude-agents.js`).

## Not ported yet

- The live WebSocket stream (`stt-live.js`) and the local whisper engine (`stt.js`'s `local`).
- The recorder on Linux/macOS (`recorder.js`, which runs `parec`/`pw-record`/`arecord`).
- The harness folder **move** (`/api/harnais/dir|redirect|restore|migrate`): the copy, the verify and
  the junction of `harnais-store.js`. Rust's standard library has no Windows junction, so the read
  side is ported and the move answers an honest error.
- `mcp.js`: `onConnected` (the callback server.js uses to link a fresh Notion connection).
- The Tauri host's native features (#607): the tray, the global shortcuts, the floating sphere, the
  screen capture, the native dictation, the meeting recorder's audio and the C# launcher tools. The
  host crate is `crates/jarvis-tauri` (see its README); it builds and shows the page, the tray and
  the shortcuts.
- The final switch-over and the removal of Node/C# (#608). `rust.yml` publishes the release binary of
  the server (`artifact` job) so the installers can take it from there.
