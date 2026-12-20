# Jarvis Rust server

Progressive Rust port of Jarvis, tracked in epic #600. The Node server stays the shipped reference
until parity is reached; this workspace only starts the replacement.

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

From the repository root, the parity script starts both servers on temporary data folders and compares
their answers:

```sh
node rust/scripts/parity.js rust/target/debug/jarvis-server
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
  (webhook, chat, Brevo, MCP; SMTP and Notion-REST still to come).
- Local file guards (allow-list, symlinks, system folders) and the file actions: list, search, read a
  small text file, plan, apply and undo (journal `fichiers-annulation.json`), as a library.
- MCP client (stdio and streamable HTTP): starting a server, `tools/list`, `tools/call`, `Tester`
  (`POST /api/mcp/<id>/test`) and the untrusted-result fence of the prompt.

## Not ported yet

- `local-tools.js` (acting on the computer) and its routes (`/api/actions`).
- `tools.js`: `extract` (needs the local tool ids) and the SMTP / Notion-REST branches of `run`.
- `browser-pilot.js` (Chrome).
- The Claude/ChatGPT/Mistral import and the one-click OAuth connection (`mcp-import.js`, `mcp-oauth.js`).
- `skills-store.js` (savoir-faire) and `casquettes.js`.
- The Tauri host, tray, global shortcuts, floating sphere, screen capture and the installers (#607).
- The final switch-over and the removal of Node/C# (#608).
