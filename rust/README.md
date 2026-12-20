# Jarvis Rust server

Progressive Rust port of Jarvis, tracked in epic #600 and issue #601. The Node server stays the shipped
reference until parity is reached; this workspace only starts the replacement.

## Crates

- `jarvis-core`: paths and environment, keys (`MES_CLES.txt`), dictionary (`dictionnaire.json`), status.
- `jarvis-http`: axum router, loopback guards, static files of `public/`, `/api/status`, `/api/dictionary`.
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

- `GET /api/status` and `GET`/`PUT /api/dictionary`, with the same normalization as `dictionary-store.js`.
- Static delivery of `public/`, same MIME types and `Introuvable` 404 as `server.js`.
- `Host` (`localhost:<port>`, `127.0.0.1:<port>`) and non-GET `Origin` guards.
- Not yet ported: settings, other API routes, Tauri host and installers (issues #602 to #609).
