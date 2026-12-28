# Contributing

Thanks for helping. This page explains how Nemos works inside, how to run it from source, and the conventions the code follows.

What to work on next: [ROADMAP.md](ROADMAP.md). Roles, decisions and the path to becoming a maintainer: [GOVERNANCE.md](GOVERNANCE.md).
Everyone taking part follows the [Code of Conduct](CODE_OF_CONDUCT.md).

## How Nemos works

Nemos has no dependencies to install: a desktop app (Tauri v2) that embeds a Rust server and shows
the page of [public/](public/) in the system webview (WebView2, WKWebView, WebKitGTK). No Node.js, no
Chrome, no separate launcher.

```mermaid
flowchart LR
  K["Keyboard<br>Ctrl + Windows"] --> L
  subgraph PC["Your PC"]
    L["Nemos<br>window, tray,<br>shortcuts, recording"] -- "starts and talks to" --> S["nemos-server<br>Rust, loopback<br>127.0.0.1:47821"]
    S -- "events (SSE)" --> P["Nemos page<br>in the system webview"]
    P -- "requests" --> S
    S <--> D[("Data folder<br>keys, sessions, notes")]
  end
  S -- "questions" --> A["AI provider<br>Gemini by default"]
  S -- "audio to transcribe" --> T["Transcription engine<br>Gemini, an online API<br>or whisper.cpp on this PC"]
```

1. **The desktop host** ([rust/crates/nemos-tauri](rust/crates/nemos-tauri)) is the app: it starts the
   server in-process, opens the page in the system webview, keeps the tray icon and registers the
   global shortcuts. It replaces the former `Nemos.exe` (C#).
2. **The page** ([public/](public/)) shows the answer and reads it aloud with the webview's voices;
   voice recognition goes through the server (Gemini, native dictation) rather than Chrome.
3. **The server** ([rust/crates/nemos-http](rust/crates/nemos-http), [rust/crates/nemos-core](rust/crates/nemos-core))
   builds the prompt (profile, memories, calendar; meeting notes only when the question is about
   them), calls the AI, and saves the conversation.
   The system prompt only holds what rarely changes and never any outside data. What changes (date and
   time, calendar, meetings, web pages, windows, command and MCP results…) goes in front of the last
   question, between `<<<CONTEXTE_NEMOS>>>` and `<<<FIN_CONTEXTE>>>` (`turn_context()`,
   `with_context()`), outside texts fenced as untrusted: all that precedes the last question is the
   same from one turn to the next, so providers read it from their cache. Claude gets `cache_control`
   marks; each answer logs the tokens sent and cached. It only accepts requests from its own page on
   `127.0.0.1`.
4. **Meetings**: the recorder writes WAV chunks; [rust/crates/nemos-core/src/transcribe.rs](rust/crates/nemos-core/src/transcribe.rs)
   queues each chunk, hands it to [stt.rs](rust/crates/nemos-core/src/stt.rs), adds the text to the
   note, and deletes the audio; it stitches the sentences of the same speaker back together as soon as
   the transcript covers them, and once everything is transcribed an AI pass on the Réunion app's chat
   list cleans the transcript up (the raw transcript is kept in `transcriptRaw`).
   The Réunion app's settings turn the live text on or off. If the engine is unavailable, the audio stays on disk and the chunk is retried later.
   An audio file can also become a note (#647): `POST /api/meeting/import?name=&modified=` (raw file in the body,
   500 MB at most, page only: Origin + `X-Nemos`), from « Importer un enregistrement » or a file dropped on the notes
   list (`public/notes-import.js`). [audio_import.rs](rust/crates/nemos-core/src/audio_import.rs) reads WAV itself;
   other formats (MP3, M4A, OGG…) go through `ffmpeg` when found, else `afconvert` on macOS (M4A, MP3, no OGG).
   It cuts the sound into the recorder's 60 s chunks with 1.5 s overlap, as `sys` tracks of `r1`, deletes the upload,
   and queues them like a meeting's (`source: "import"`, status `enregistrée`). The note starts at the file's
   modification time minus its length. A single track: no "Moi", the engine names the voices, else "Locuteur".
   "En direct" (live) streams the sound to the first model of the Live list
   ([stt_live.rs](rust/crates/nemos-core/src/stt_live.rs), #625). "Ce PC" runs whisper.cpp on this computer
   ([local_engine.rs](rust/crates/nemos-core/src/local_engine.rs)): downloaded on first use on Windows and Linux,
   taken from Homebrew on macOS.

### The Rust crates and modules

| Path | Role |
|---|---|
| [rust/crates/nemos-tauri](rust/crates/nemos-tauri) | The desktop app (Tauri v2): the server in-process, the window, the tray, the global shortcuts |
| [rust/crates/nemos-server](rust/crates/nemos-server) | The headless engine binary (loopback only, `NEMOS_PORT`) |
| [rust/crates/nemos-http](rust/crates/nemos-http) | The axum router: the API routes, the loopback guards, the static files of `public/` |
| [rust/crates/nemos-core](rust/crates/nemos-core) | Everything else, one module per former Node module |

| Module (nemos-core) | Role |
|---|---|
| [settings.rs](rust/crates/nemos-core/src/settings.rs), [keys.rs](rust/crates/nemos-core/src/keys.rs) | `reglages.json` and `MES_CLES.txt` |
| [agenda.rs](rust/crates/nemos-core/src/agenda.rs) | Reads the linked calendars (Google, Outlook, Nextcloud, iCloud, any iCal link; time zones and recurrences included) and merges their events |
| [caldav.rs](rust/crates/nemos-core/src/caldav.rs) | CalDAV accounts (Yahoo, iCloud, Nextcloud, others), read only, with an app password: finds the calendars and reads their events for `agenda.rs` |
| [harnais.rs](rust/crates/nemos-core/src/harnais.rs) | The harnesses' common folder (#372, #518): the state, the environment each harness is started with, and its move (copy → verify → switch → dated archive) |
| [claude_agents.rs](rust/crates/nemos-core/src/claude_agents.rs) | Lists the Claude Code agents of this computer (`~/.claude/agents`, each project's `.claude/agents`), read only |
| [harness_import.rs](rust/crates/nemos-core/src/harness_import.rs), [loose_formats.rs](rust/crates/nemos-core/src/loose_formats.rs), [skills_catalog.rs](rust/crates/nemos-core/src/skills_catalog.rs) | Import from Hermes Agent, OpenClaw, OpenCode, Goose and Cline (their files read only, keys masked); the YAML and JSON5 readers it needs; the skills of popular GitHub repositories (`skills-inspiration.json`, a one-day cache left out of the backup) |
| [meetings.rs](rust/crates/nemos-core/src/meetings.rs), [transcribe.rs](rust/crates/nemos-core/src/transcribe.rs), [summary_templates.rs](rust/crates/nemos-core/src/summary_templates.rs), [audio_import.rs](rust/crates/nemos-core/src/audio_import.rs) | Meeting notes, chunk transcription, summaries and their templates, imported audio files |
| [stt.rs](rust/crates/nemos-core/src/stt.rs) | Speech-to-text engines for meetings and dictation: Gemini, any OpenAI-compatible `/audio/transcriptions` API |
| [recorder.rs](rust/crates/nemos-core/src/recorder.rs) | The recorder protocol: the state, the commands, the chunks, the silence count |
| [memory.rs](rust/crates/nemos-core/src/memory.rs), [learning.rs](rust/crates/nemos-core/src/learning.rs), [skills_store.rs](rust/crates/nemos-core/src/skills_store.rs) | Nemos's memory (#216), what it learns (#221), the savoir-faire (#219) |
| [agents.rs](rust/crates/nemos-core/src/agents.rs) | The agents (#161, #309): the seeded ones, the identity, the tool families |
| [providers.rs](rust/crates/nemos-core/src/providers.rs), [chain.rs](rust/crates/nemos-core/src/chain.rs), [chat.rs](rust/crates/nemos-core/src/chat.rs), [dialogue.rs](rust/crates/nemos-core/src/dialogue.rs) | The AI services, the ordered model lists and their states, the provider calls, the whole dialogue turn |
| [theme.js](public/theme.js), [style.css](public/style.css) | The look (#776): `:root[data-theme="dark"]` gives the tokens their dark values, and the chosen main colour replaces the violets at the same luminance, so contrasts are kept (`test/theme.js`). Kept in the page's storage (`nemos.theme`, `nemos.accent`), like `nemos.lang` |
| [studios.rs](rust/crates/nemos-core/src/studios.rs), [studios-ui.js](public/studios-ui.js) | The switches of Settings > Creators and plugins (#751): what a studio that is off removes from the prompt and refuses, and the card that turns it on |
| [local_tools.rs](rust/crates/nemos-core/src/local_tools.rs), [local_shell.rs](rust/crates/nemos-core/src/local_shell.rs), [local_files.rs](rust/crates/nemos-core/src/local_files.rs), [browser_pilot.rs](rust/crates/nemos-core/src/browser_pilot.rs) | Acting on the computer (#162), the file guards and actions. The piloted browser is the « Navigateur » plugin (`families.browser`, off with the computer control); `GET /api/browser` gives its live picture to `docs-panel.js`, `POST /api/browser/hand` `{ take }` lets the user take over, and no picture is made meanwhile (#787) |
| [telegram.rs](rust/crates/nemos-core/src/telegram.rs), [telegram-ui.js](public/telegram-ui.js) | The user's own Telegram bot (#774): long polling, one phone paired by a one-time code (`telegram.json`: `bot`, `chatId`, `userId`, `name`, `session`; the token is `TELEGRAM_BOT_TOKEN` in `MES_CLES.txt`), questions answered by a `remote` turn of `dialogue.rs`, which never acts. `NEMOS_TELEGRAM_API` is for tests only |
| [mcp.rs](rust/crates/nemos-core/src/mcp.rs), [mcp_client.rs](rust/crates/nemos-core/src/mcp_client.rs), [mcp_import.rs](rust/crates/nemos-core/src/mcp_import.rs), [mcp_oauth.rs](rust/crates/nemos-core/src/mcp_oauth.rs) | MCP servers, the client (stdio/HTTP), the import and the one-click OAuth |
| [mcp_tasks.rs](rust/crates/nemos-core/src/mcp_tasks.rs) | A meeting's tasks sent to an MCP server's creation tool (#650): the tool is recognised from its name and input schema, one call per task, only on the user's click |
| [mcp_server.rs](rust/crates/nemos-core/src/mcp_server.rs) | Nemos as an MCP server for other AI apps, read only, over stdio (`--mcp`) |
| [connectors.rs](rust/crates/nemos-core/src/connectors.rs), [connector.rs](rust/crates/nemos-core/src/connector.rs), [mailer.rs](rust/crates/nemos-core/src/mailer.rs) | Connectors (e-mail, Notion, Slack, webhook…), Notion REST, SMTP |
| [app_code.rs](rust/crates/nemos-core/src/app_code.rs), [code_sessions.rs](rust/crates/nemos-core/src/code_sessions.rs), [code_terminal.rs](rust/crates/nemos-core/src/code_terminal.rs) | The App Code (#344, #549): the harnesses, their signals, and one pseudo-terminal per session opened with `portable-pty` (no helper to build) |
| [code_chat.rs](rust/crates/nemos-core/src/code_chat.rs) | The "Conversation" view of a Code session: reads the Claude Code or Codex session file, types what is sent into the terminal (refused while a menu waits there), lists the `/` commands |
| [code_timeline.rs](rust/crates/nemos-core/src/code_timeline.rs) | The issues timeline: open issues and their blockers from GitHub (read only), the user's arrangement in `frise-issues.json` |
| [ai_settings.rs](rust/crates/nemos-core/src/ai_settings.rs) | Settings > AI: the screen, the apps, the engines, the model states |
| [machine.rs](rust/crates/nemos-core/src/machine.rs), [disk_usage.rs](rust/crates/nemos-core/src/disk_usage.rs), [ollama.rs](rust/crates/nemos-core/src/ollama.rs), [updater.rs](rust/crates/nemos-core/src/updater.rs), [mac_update.rs](rust/crates/nemos-core/src/mac_update.rs) | The setup screens, the disk usage, the local models, the update check, the Mac's one-click update |
| [assistant.rs](rust/crates/nemos-core/src/assistant.rs), [window_context.rs](rust/crates/nemos-core/src/window_context.rs) | The Assistant (#251): the captured window, the drafts, the full-screen capture |
| [focus.rs](rust/crates/nemos-core/src/focus.rs), [casquettes.rs](rust/crates/nemos-core/src/casquettes.rs), [mood.rs](rust/crates/nemos-core/src/mood.rs), [clarify.rs](rust/crates/nemos-core/src/clarify.rs) | Focus, casquettes, mood, clarifying questions |
| [turns.rs](rust/crates/nemos-core/src/turns.rs), [history_search.rs](rust/crates/nemos-core/src/history_search.rs), [history_summary.rs](rust/crates/nemos-core/src/history_summary.rs) | The steps of a question (#520), the search in past conversations (#218), long conversations (#220) |
| [backup.rs](rust/crates/nemos-core/src/backup.rs), [stats.rs](rust/crates/nemos-core/src/stats.rs), [activity.rs](rust/crates/nemos-core/src/activity.rs), [usage.rs](rust/crates/nemos-core/src/usage.rs) | Backup, local counters, the activity log, the AI consumption counters |
| [rust/crates/nemos-core/src/languages.rs](rust/crates/nemos-core/src/languages.rs), [rust/crates/nemos-core/src/frontmatter.rs](rust/crates/nemos-core/src/frontmatter.rs) | The 12 languages, the shared frontmatter reader |

### Where data lives

The installed app keeps everything in `%APPDATA%\Nemos` (Windows), `~/Library/Application Support/Nemos/data` (macOS) or `~/.local/share/nemos/data` (Linux); in dev mode, next to the binary (git-ignored).

| File | Content |
|---|---|
| `MES_CLES.txt` | API keys, webhook URLs, each connector's secret (`CONNECTOR_<ID>_TOKEN`, `_PASSWORD`, `_URL`), each MCP server's env and header values (`CONNECTOR_<ID>_ENV_<NAME>`, `CONNECTOR_<ID>_HEADER_<NAME>`, base64), the tokens of a one-click service (`CONNECTOR_<ID>_OAUTH_ACCESS`, `_REFRESH`, `_SECRET`), the switch and token of the MCP server over HTTP (`NEMOS_MCP_HTTP`, `NEMOS_MCP_TOKEN`) |
| `mcp.json` | MCP servers: `{ servers: [{ id, name, transport, command, args, url, env: [{ name, key }], headers: [{ name, key }], enabled, source, tools, toolsAt, ask, error }] }` (`tools[].readOnly`: declared by the server; `ask`: read-only tools the user wants to confirm each time, #501), names only, no value; `taskFields`: the last values given for the fields a server's task tool requires (#650). What each server already received from a meeting is in its `reunion.json` (`mcpSent`) |
| `agenda.json` | Linked calendars: `{ calendars: [{ id, name, url, user?, password? }], icalUrl }`. Each `url` is a secret iCal link, or a CalDAV server when `user` and its app `password` are there; no route returns it, the page gets `{ id, name, host, error, count, updatedAt }` in `GET /api/agenda` (`calendars`). `icalUrl` repeats the first link for an older Nemos; a file holding only `icalUrl` is read as one calendar. Events of all calendars are merged, one event (same UID and start) shown once, and the owner of each calendar is left out of the guests. Routes, Nemos's own page only (`Origin` and `X-Nemos: 1`): `POST /api/agenda/calendars` `{ name?, url }` (the link is read before it is saved), `DELETE /api/agenda/calendars/:id`, `POST /api/agenda/calendars/:id/test`. The former `PUT /api/agenda/url` adds a calendar, `DELETE /api/agenda/url` removes them all |
| `reglages.json`, `memoire.json` | Profile, preferences (`agentIdentities`: `{ nemos: { name?, avatar?, personality?, voice?, model? } }`, only what differs from Nemos's defaults, #242, #309; the former `dialogue` key is read as Nemos, the other former keys are dropped; `learnAsk`, `learnReview`: #221, `learnCleanup`: #498; `studios`: the document studios turned off, absent = on, `studios.rs`, #751), memories (`memoire.sauvegarde.json`: copy of the memories made once before some were first archived, #216) |
| `sessions/`, `reunions/` | Conversations (with `summary` of their start past 40 messages, #220; `tags` chosen in the history drawer, kept on rewrite, set through `PUT /api/sessions/<id>/tags` without changing `updatedAt`, #250; `agent` of each answer, #242), meeting notes and transcripts (`reunions/` is the default notes folder; `dossier-notes.json` holds the one chosen in Settings > General) |
| `sessions/<id>.docs/` | The documents of a Dialogue conversation (`documents.rs`: built files, their `sources/` and `versions/`, `imports/` for attached files) and its `plan.json` (`dialogue_plan.rs`); backed up and deleted with the conversation |
| `imports-autres-outils.json` | What each import from another tool made (id and fingerprint, no key), so that unticking the item takes it back (`harness_import.rs`) |
| `charte.json`, `artefacts.json` | The design (`design.rs`, window `design-ui.js`: named colours, text styles, logo, elements such as button or card, tone; added to the Dialogue's document orders; the AI writes `nemos-logo`, replaced by the image when the page is shown) and pinned or imported artefacts with their source (`artefacts.rs`). An artefact is untrusted: it is shown inside a wrapper whose policy blocks the network and keeps its frame from being navigated; previews run no script, an installed app, and a mock-up of the conversation (`docs-panel.js`, #751; one written from outside content waits for a click), runs with `sandbox="allow-scripts"` (never `allow-same-origin`) |
| `profil-source.json` (cached web profile), `focus.json`, `outils.json`, `connectors.json`, `modeles-synthese.json` | Web profile cache, focus history, tools, connectors (no secret), summary templates. `notion.json` and `mail.json` are the older single Notion and SMTP settings, read once by the migration |
| `savoir-faire/`, `apprentissage.json` | Savoir-faire, one `<id>/SKILL.md` each (#219); sessions already reviewed at their end, with their message count (#221), and `nextCleanup`, the date of the next clean-up of the memory (#498) |
| `notes-markdown.json` | `{ dir }`: the folder where each meeting note is also written as `<YYYY-MM-DD> <title>.md` (Settings > Data, [notes_markdown.rs](rust/crates/nemos-core/src/notes_markdown.rs)); no file = off. One way only: the folder is never read back, and `reunions/<id>/markdown.json` (`{ dir, file, hash }`) remembers the file written last, for the renames and to skip unchanged text |
| `notes/` | Personal notes of a former Notes tab (removed, #502), one `<id>.json` per note: no longer read, left untouched |
| `statistiques.json` | Local usage counters, no longer shown in the page ([stats.rs](rust/crates/nemos-core/src/stats.rs)): words dictated per month, dictation time, meetings with their duration, dialogue exchanges, first use. Built once from the existing meetings and sessions, never sent anywhere |
| `dictionnaire.json` | Dictionary: `words` (names, tools, acronyms added to the transcription prompts of dictation and meetings, via [dictionary.rs](rust/crates/nemos-core/src/dictionary.rs)) and `snippets` (`{ trigger, text }`, a spoken trigger replaced by its text after a dictation, never in meetings: `applySnippets` in `public/dictionary.js`). Routes `GET`/`PUT /api/dictionary` |
| `etat-modeles.json` | State of each model of the lists (`provider:model`): paused until a date (quota, overload) or blocked (refused key, model not on this plan, unknown model), with the reason; `plan:<provider>` when a key reached a paid model. No key, only a short fingerprint |
| `nemos-<port>.lock`, `nemos-<port>-attente.lock` | One Nemos at a time ([single.rs](rust/crates/nemos-tauri/src/single.rs)): the first is held by the running app, the second by the copy that waits for one that does not answer. Empty, freed by the system when the process ends, never in a backup |
| `raccourcis.json` | Keyboard shortcuts of the desktop host, written by [shortcuts.rs](rust/crates/nemos-core/src/shortcuts.rs) and reread by the launcher when the file changes. `talk` / `handsfree` = dictation (Ctrl + Windows, held or double press) into the field in front, Nemos's page included: the launcher sends `dictate-field` and the page picks its focused field, the open note or the Dialogue box (#347). `dialog` / `dialogfree` = talking to Nemos in Dialogue (Ctrl + Space, held or double press, #349). `selection` = the text selected in another app goes to the Assistant (Shift + Windows + E on Windows, Ctrl + Windows/Command + E elsewhere, #739) |
| `transcription.log` (+ `transcription.old.log`) | One line per meeting chunk event: `queued`, `start` (tracks, bytes), `done` (call time `ms`, engine/host, segment count), `silent`, `switch` (each model of the chain left behind: model, HTTP code, reason, rate-limit headers), `paused`/`resumed` (a queue pause and its end), `fix-done`/`fix-failed` (the AI clean-up of the transcript at the end of a meeting), `failed`/`gave-up` (code, sanitised error), `live-off` (reason `slow`, `error`, or `stream` with the stream's error), `live-start` and `live-on` (`ms` to open a Live session). Rotated past 512 KB. Never a key nor transcribed text |

| `actions.json` | Acting on the computer: `enabled` (the pc studio) and `families` (`web` is the web search studio, apart from `enabled`), all on while the file doesn't exist and all off when it can't be read (#751), allowed `folders` and `apps`, `fileFolders` (file tools), search `engine`, `downloadDomains`, `browserDomains`, `always` (the "always allow" keys `kind:type:target`) |
| `actions.log` (+ `actions.log.1`) | One line per computer action: `date \| tool \| target \| result \| by` (`clic`, `voix`, `toujours`, `lecture`, `plan`, `raccourci`…). URLs without their query string, typed text as a length only. Rotated past 1 MB |
| `activite.log` | Activity window: `{ at, agent, type, what, target, auto, status }` per line, 90 days (`activity.js`, which also drops lines over 90 days from `actions.log` and `agents.log`) |
| `fichiers-annulation.json` | The last file tidy-up done (`{ at, ops: [{ kind: "move" or "mkdir", from, to }] }`), for its undo; removed once undone |
| `casquettes.json` | Casquettes (`casquettes.js`): `{ items: [{ id, name, icon, about, consigne, model, agents }] }` |
| `agents.json` | Agents added by the user (`agents.js`; `webSplit`: agents that had `pc` were given `web` once, #751): `{ agents: [{ id, name, icon, avatar, voice, persona, triggers: [{ type, keyword?, keys? }], capabilities: { tools }, model, limits: { callsPerDay }, enabled, state }] }`. Nemos is not stored here. `capabilities.tools` never goes beyond the families allowed in Paramètres |
| `agents.log` (+ `agents.old.log`) | One line per step: `date \| id \| name \| trigger \| event \| detail` (`created`, `edited`, `removed`, `identity`, `start` with the app, `limit`). Never the persona nor the result. Rotated past 512 KB |
| `navigateur-pilote/` | The driven browser's own Chrome profile, separate from Nemos's window and from the user's Chrome |
| `sauvegardes/` | State kept before each restoration (`avant-restauration-<date>.zip`, the last 3, keys included) (`backup.js`) |
| `instructions-anciennes/` | The version before each save or deletion of an instruction file or memory entry from the Code app, the last 100 (`code_side.rs`); not part of the backup |
| `frise-issues.json` | The issues timeline of each repository: card positions and the blockers added by hand (issue numbers only) |

These names are in French because existing installs rely on them.
The local transcription engine keeps whisper.cpp and its models in `whisper/` inside the data folder.

### Model lists

`reglages.json` holds `chains`, ordered lists of models: `dictation` (global, Settings > AI), `transcription` (meetings, set with the Réunion app) and one list per app (#309):
`dialogue`, `reunion` (questions and summaries), `focus` and `assistant` (its captures need a model that reads images). The former `planification` list is dropped on the next save (#341).
The apps are listed in `chain.APPS` (`chain.js`): `{ id, name, images?, transcription? }`. Dictation clean-up and the summary of long conversations follow the Dialogue's list.
`chains.chat` is still written, as a copy of `dialogue`, for an older Nemos reinstalled over this one; it is read only while no app list is saved.
Each item is `{ provider, model, baseUrl? }`: `provider` is a key of `PROVIDERS` in `providers.js`, or `chrome` (the page's own speech recognition, dictation only) or `local` (whisper.cpp on this PC);
`model` is empty for `chrome` and `local`, and for a chat provider whose usual model is picked automatically; `baseUrl` only for `custom` and `ollama`.
Audio lists accept `gemini`, `groq`, `openai`, `mistral`, `custom` and `local` (Whisper, Voxtral, Gemini); the app lists accept every provider of `providers.js` (`chain.kindOf(list)` is `"chat"` for an app).
An agent's pinned model (#309) goes first, the app's list after it (`agents.chainFor`); in the Assistant, only if it reads images (`assistant.acceptsImages` not `false`). A casquette's model goes first the same way.

`chain.js` walks a list: the first **available** model is tried, then the next one when it fails. Nothing is set by hand: availability is inferred from each answer and kept in `etat-modeles.json`.

| What happens | Pause of the model |
|---|---|
| 429, per-minute limit | `retry-after` (Gemini: `RetryInfo.retryDelay`; OpenRouter: `X-RateLimit-Reset`, ms since the epoch), else 60 s |
| 429, daily quota (Gemini: a `QuotaFailure` whose `quotaId` says `PerDay`, or a "daily" message; Groq: `x-ratelimit-remaining-requests: 0`, which counts per day) | until the reset (Gemini: midnight, Pacific time) |
| 5xx, no answer, time limit | 2 min, doubled at each failure up to 30 min, back to 0 at the first success |
| Not on this plan (Gemini: 429 with a free-tier quota of `limit: 0`, or 403 `PERMISSION_DENIED` about the model; Groq: 403 model permission) | blocked for 7 days or until the key changes (reason `paid`); shown greyed with a "Payant" tag |
| 401, 403 (and Gemini's 400 "API key") | blocked until the key changes (its fingerprint is kept) |
| 404 | blocked until the lists are saved again |
| 402 (credit used up) | 1 h |
| Headers say nothing is left (`x-ratelimit-remaining-*` at Groq and OpenAI, `anthropic-ratelimit-*-remaining` at Anthropic) | paused **before** the error, until the announced `reset` (`2m59.56s`, RFC 3339…) |

Mistral documents no rate-limit header: only `retry-after`, if sent, and the rules above apply. whisper.cpp, Chrome, Ollama and any service on `127.0.0.1` are never paused.
A missing key or address moves on without pausing. In the chat list, any other error (a 400) stops and is shown; in the audio lists, any failure moves on.
When every model is paused, the dialog says so, and a meeting chunk stays on disk to be retried later.

Models with no free tier are also listed in `PAID_ONLY` (`providers.js`, with its sources): Settings shows them greyed (`paid: true`) until the key reaches one.
A success on one of them, or `POST /api/ai/plan` ("J'ai un abonnement payant"), records `plan:<provider>` with the key's fingerprint and lifts that list for this key. Nemos never tries every model to find out.

Settings written before the lists are migrated when read, without loss: an app list never saved starts from the former `chat` list (the Assistant's with `assistantModel` at its head, a field no longer written), `chain` → `chat`, `transcriptionChain` → `transcription`,
`dictationEngine`/`dictationBaseUrl`/`dictationModel` → `dictation` (Chrome's dictation becomes Chrome then Gemini, as clips sent to the server went to Gemini).
An old entry without checked models becomes the provider's default models (`CHAT_DEFAULTS`, `STT_DEFAULTS`). These old fields, and `provider`/`model`/`baseUrl`, stay in the file as they were (for an older Nemos reinstalled over this one) but are never written again;
`readSettings()` still returns them, taken from the head of each list, for the parts of Nemos that read one engine.
Keys: a provider's own key in `MES_CLES.txt` (`GROQ_API_KEY`…); for audio, `TRANSCRIPTION_API_KEY` / `DICTATION_API_KEY` saved by the old engines form are still used for the address they were saved with (and for `custom`).

Each dialog answer carries `via` (`"Groq · openai/gpt-oss-120b"`), saved with the message in the session; a clip transcribed for dictation returns `via` too.
`transcribeChunk` says which engine and host answered, for the note's privacy badge.

### AI settings API

The interface (Settings > AI, the first-launch guide, the data recap) uses these routes. Errors are `400 { error }`, a French sentence.

`GET /api/ai` returns:

```js
{
  providers: [{
    id: "groq",                 // a PROVIDERS key, or "chrome" / "local"
    name: "Groq (gratuit, très rapide)", short: "Groq",
    keyHelp: "https://…", keyOptional: false, needsUrl: false, free: true,
    defaultUrl: "https://api.groq.com/openai/v1", baseUrl: "…", host: "api.groq.com",
    local: false,               // runs on this PC (Ollama, Chrome, whisper.cpp)
    hasKey: true,               // a key is saved (never the key itself)
    detected: false,            // Ollama answering on this PC, whisper.cpp installed
    configured: true,           // hasKey || detected: its models are offered
    installable: true,          // "local" only: whisper.cpp can be installed on this computer
    keyState: "ok",             // "ok" | "refused" (a model got 401/403 with this key) | "none"
    usages: ["dictation", "transcription", "chat"],
    credit: null,               // OpenRouter: { limit, remaining, usage, freeTier, freeRequestsLeft } from GET /api/v1/key
  }],
  chains: {
    dictation: [item], transcription: [item], chat: [item],   // chat: the Dialogue's list, until Settings > AI keeps only the dictation
    // item: { provider, model, baseUrl?, label: "Groq · whisper-large-v3-turbo", host, local, ready,
    //         state: { state: "ok" | "paused" | "blocked", until: ISO date or null, reason }, paid }
    // reason: "" | "minute" | "day" | "limit" | "overload" | "credit" | "key" | "paid" | "model"
    // paid: true when this key cannot use the model (static PAID_ONLY list, or the service said so)
    // ready: false when its key is missing or the engine is not installed (it is then skipped)
  },
  apps: { dialogue: [item], reunion: [item], focus: [item], assistant: [item] },   // #309
  compatible: {                 // models each usage can use, from configured providers only (an app list uses chat)
    dictation: [{ provider: "chrome", model: "", label: "Chrome" }, { provider: "groq", model: "whisper-large-v3-turbo", label: "…", paid: false }],
    transcription: [/* … */], chat: [/* … */],
  },
  local: { installed, running, model, supported, recommended, models: [/* … */] },  // whisper.cpp, as in /api/engines
  dictationSystem: true,        // the system's dictation comes first (#625)
  dictationOnDevice: false,     // macOS: never through Apple's servers, for the languages below (#846)
  systemDictation: { available, os, languageMissing, onDeviceLanguages: ["fr-FR"] },   // null while macOS has not said
}
```

- `PUT /api/ai/chains` `{ dictation?, transcription?, chat?, <app id>? }`: each list given replaces the saved one (incompatible items dropped, none may end up empty); models blocked by a 404 are tried again. `chat`, the former single list, replaces the list of every app not given, until the page moves to the apps' lists. Answers like `GET /api/ai`.
- `GET /api/apps`: `{ apps: [{ id, name, images?, transcription?, models: [item], transcriptionModels?: [item] }], compatible: { chat, transcription } }` (items as in `chains`; `transcriptionModels` for Réunion only). `GET /api/apps/<id>`: `{ app, compatible }`.
- `PUT /api/apps/<id>/models` `{ models?, transcriptionModels? }`: replaces that app's list (and, for `reunion`, the transcription list); none may end up empty. Answers like `GET /api/apps/<id>`, plus `ok`.
- `POST /api/ai/providers` `{ id, key?, baseUrl? }`: tests the key (a model list request), saves it, and adds the provider's default models at the end of each list it can serve (every app's included), before whisper.cpp and Ollama. `id: "local"` adds whisper.cpp once installed (`POST /api/local-engine/install`). Answers like `GET /api/ai`.
- `DELETE /api/ai/providers/:id`: forgets the key and removes the provider's models from every list. For `custom` and `ollama`, `?baseUrl=` removes only that address (#284); without it, all of them. Answers like `GET /api/ai`.
- `custom` (API services) and `ollama` (local servers) can be added several times, one address each: `GET /api/ai` gives their `instances: [{ baseUrl, host, hasKey, detected, keyState, usage }]`, `compatible` has each address's own models, and each `custom` key is saved as `CUSTOM_API_KEY_<10 hex of the address hash>` in `MES_CLES.txt` (the older single `CUSTOM_API_KEY` is moved under its address at the next add).
- `PUT /api/ai/limits` `{ provider, baseUrl?, model?, requestsDay?, tokensDay?, requestsMinute?, tokensMinute? }`: the user's plafond of one card, or of one of its models when `model` is given (whole positive numbers; none left = back to the default). Answers like `GET /api/ai`.
- `POST /api/ai/plan` `{ provider }` (Gemini, Groq): one tiny request to one model of the paid list, only when the user asks. Answers like `GET /api/ai`, plus `ok` and a `message`.
- `POST /api/stt/clip` (body: the audio, `Content-Type` its type): walks the dictation list without `chrome`; a model slower than about 8 s for a clip moves on. Returns `{ text, via }` or `{ error, code }`.
  The page runs Chrome's recognition itself when `chrome` is first, and sends the clip here when it fails.

`GET`/`PUT /api/chain`, `GET /api/chain/models` and `GET`/`PUT /api/engines` still work on the lists while the interface moves to `/api/ai`: they show the chat and transcription lists grouped by provider, and the head of each audio list.

### Connectors

A service is connected once, in Settings > Connectors, for every app (#545). `tools.js` derives from the connectors ready the actions the AI may propose in a chat (`service-<name>`); the older ones of `outils.json` are turned into connectors at start. The Notion bases and the templates (`template: { subject, body }`, with `{titre}`, `{date}`, `{participants}`, `{compte rendu}`) are set in the Réunions app.
A one-click Notion is an MCP server; `linkNotion()` ties it to a Notion connector (`mcp: <server id>`), which then goes through `notion-mcp.js` and forgets its older key.
`connectors.json` holds `{ connectors: [{ id, type, name, ...settings }] }`, `type` being `email`, `notion`, `slack`, `discord`, `teams`, `gchat`, `webhook`, `todoist` or `things`; `id` is 10 hex characters.
Settings without secret: `host`, `port`, `security`, `user`, `fromEmail`, `fromName` (E-mail); `meetingsDb`, `tasksDb`, `hidden` (Notion); `method` (Webhook); `project` (Todoist, empty = the inbox). Things has no setting and no secret: it is ready on macOS only.
Each secret is in `MES_CLES.txt`: `CONNECTOR_<ID>_PASSWORD` (base64, `b64:` prefix), `CONNECTOR_<ID>_TOKEN` (Notion, Todoist's personal token) or `CONNECTOR_<ID>_URL` (Slack, Webhook). No route ever returns one: the page gets `hasPassword`, `hasToken` or `hasUrl`.

At the first start without `connectors.json`, `NOTION_TOKEN` + `notion.json` become a Notion connector named "Notion", and `mail.json` + `SMTP_PASSWORD` an E-mail connector named "E-mail".
The old keys are removed only once the new file and keys read back as written; otherwise the file is dropped and the migration runs again at the next start.

Routes (errors are `{ error }`, a French sentence):

- `GET /api/connectors` → `{ connectors: [view] }`; a view is the settings above plus `ready` (and `tasks`, the destinations of "Create the tasks": Notion with a key and a task base, Todoist with its token, Things on macOS).
- `POST /api/connectors` `{ type, name }` → `{ connector, connectors }`.
- `GET /api/connectors/:id` → the view, plus `notion` (fields of the meetings base, as in Settings) for Notion.
- `PUT /api/connectors/:id` `{ name?, ...settings, token? | password? | url? }`: a Notion key is checked with Notion before it is saved. → `{ connector, connectors, notion? }`.
- `DELETE /api/connectors/:id` forgets the connector and its secret.
- `POST /api/connectors/:id/test`: a test e-mail to the sender, a key check for Notion, a read of the projects for Todoist, the Things inbox opened, a test message for Slack, `{ event: "test" }` for a webhook.
- `GET /api/connectors/:id/databases` and `/options` (`?refresh=1`): Notion bases, and the lists offered when filing a meeting.

A note is sent with `POST /api/meeting/:id/export` (Notion), `/email`, `/send` (Slack, Webhook) or `/tasks`, each with `connector` in the body.
`reunion.json` keeps the Notion connector used in `exported.connector`; "Create the tasks" uses the one chosen in the Send menu, else that one.
`/tasks` with a Todoist connector posts each task to `https://api.todoist.com/api/v1/tasks` (`content`, `description`, `due_date`, `project_id`; 20 s timeout); with Things it opens a `things:///json` link (`open`, macOS only) that adds them to the inbox ([task_apps.rs](rust/crates/nemos-core/src/task_apps.rs)).
The tasks last found (`/tasks/extract`) or sent are kept in `reunion.json` as `tasks` (`[{ title, due, description }]`), and a webhook gets them in `meeting.tasks` (an empty list when there are none).
Linear, GitHub or any other MCP server that creates tasks is not offered there yet.
The chat tools "E-mail" and "Notion: create a task" use the first E-mail connector ready and the first Notion connector with a task base.

### No reminders, scheduled tasks nor notifications (#341)

Reminders, scheduled tasks (`[[RAPPEL]]`, `[[PLANIFIER]]`, `[[CONSIGNE]]`), phone notifications (ntfy), the inbox, the Planification app and the agents that ran with nobody at the screen were removed in #341: Nemos only answers someone at the screen, the rest belongs to another tool.
The server still strips those three tags if a model writes them (`applyMemoryTags`), so they never show. `planifications.json`, `planifications.log` and `notifications.json` left by an older version are no longer read; the ntfy keys in `MES_CLES.txt` are ignored.
Timers and pomodoros stay in the page (`public/tools-ui.js`), only while the window is open.

### Agents

`agents.js` (#161), inspired by Hermes Agent: an agent is a persona (≤ 2000 characters, checked on save (`scanPrompt`): no `[[ ]]`, `<<< >>>`, hidden characters or injected orders) added after the dialog prompt, with its triggers, the tool families it may propose (`outils` = tools.json, `pc` = computer control, `mcp:<server id>`), an optional model pinned by the user from the apps' lists and a daily cap of AI calls (20 by default).
App > Agent > Skills (#308, #309): an **app** (`chain.APPS`: Dialogue, Réunion, Focus, Assistant) is a frame with its own model list; an **agent** is who answers in it; the **skills** are the casquettes it may wear.
**Nemos** (id `nemos`, `BUILTIN`) is the only agent shipped with the app: the default of every app, editable (name, avatar, personality, voice, pinned model), never removed. Its tools are the general settings. The former app agents (Notes, Nora, Timo, Iris) are gone, without migration. `"dialogue"`, Nemos's former id, is still accepted wherever an agent id comes in (`agents.agentIdOf`).
Every agent has the same identity (#242): a name, an avatar (`g:<id>` from the gallery of `public/identity.js`, or a 96 px `data:` image), a personality and a speechSynthesis voice name. Nemos only stores what differs from its defaults, in `agentIdentities.nemos` of `reglages.json` (`PUT /api/agents/nemos`, or `…/nemos/identity`; never through `PUT /api/settings`); its name and personality go through `identityPrompt()`: at the end of the stable start of the Dialogue prompt (so the cache only changes when the user edits them), and with its name and the app in the other apps. An added agent keeps `avatar` and `voice` in `agents.json`, its persona being its personality.
**Permissions** (#309): an agent's `capabilities.tools` is capped by the general settings: `toolFamilies()` gives each family with `allowed` (`pc` only while computer control is on in Paramètres, `mcp:<id>` only while that server is enabled). A family not allowed is refused on save (create and edit), and dropped again at every run (`effectiveTools`: neither offered in the prompt nor kept in the answer), so turning something off in Paramètres takes it from every agent at once. `GET /api/agents` gives `ceiling` (the allowed families), which is also Nemos's `capabilities.tools`.
**agentId in every AI route** (#309), Nemos when absent, an unknown or paused agent refused: `POST /api/chat` `{ agentId }`, `POST /api/screen` `{ agentId }`, `POST /api/meeting/ask` `{ id, agentId }` and `POST /api/meeting/<id>/summary` `{ agentId }` (kept as `agentId` in `reunion.json`, so the summary written at the end of the meeting comes from the agent that answers its questions), `POST /api/focus/start` `{ agentId }` (kept with the session and its history entry, used for the steps and the review), `POST /api/assistant/chat` `{ agentId }` (and `GET /api/assistant/options?agentId=` for the skills it may wear). The server calls `agents.forApp(agentId, app)`: `{ agent: { id, name, icon, avatar, voice }, builtin, extra, strip, chain }` or `{ error }` (unknown agent, paused, daily cap). An added agent's answers carry `agent`; the Assistant's and the meeting's always do.
There is no home page: the app opens on Réunions. The left panel (`public/left-panel.js`) lists the agents, then the sessions of the open app grouped by agent; an agent's page (`public/agents-ui.js`) holds its identity, instructions, folder and sessions. Meetings, dialogues, focus and code sessions carry the agent's id. « Ajouter un agent » (#243) opens that page from one of `EXAMPLES` (agents meant for the local computer: active window, clipboard, Downloads folder, meetings) or a blank page.

- Triggers, always with someone at the screen: `manual` (a chip in the Dialogue bar, `public/agents-ui.js`), `voice` (the message starts with the keyword, matched by the server), `shortcut` (keys caught by the page while Nemos's window is in front; Nemos.exe's global shortcuts are not concerned). The page sends `agentId` with `/api/chat`; since #309 any enabled agent may be chosen by its id (an app's selector), whatever its triggers; the server adds the overlay to the turn's `extra` (the stable start of the prompt keeps its cache) and drops from the model's answer `[[MEMOIRE]]`, `[[OUBLIER]]`, `[[SAVOIRFAIRE]]`, the old `[[RAPPEL]]`, `[[PLANIFIER]]`, `[[CONSIGNE]]` and every `[[OUTIL]]` outside the agent's families, before anything runs.
- By name (#247): in hands-free mode and with « Appeler Nemos par son nom » on, a sentence that opens with an agent's name (after « dis », « hey », « ok »…) goes to it (`public/wake-words.js`, routed in `app.js`): Nemos renamed answers as « Nemos » does, an added agent answers that request (the former app agents Nora, Timo and Notes no longer have a name to call since #309; opening an app by voice is #313) (`byName: true` with `/api/chat`: any enabled agent, whatever its triggers). « Nemos » keeps its own matching (`WAKE_RE`), and so does « stop ». Names under 3 letters are never called; common words (`COMMON`, « Notes ») only after « dis »/« ok » or alone. `POST /api/wake-log` `{ agent, via }` writes one line in `nemos.log` (agent and how, never what was said).
- The Assistant (#251) has its own window (`public/assistant.html`, `public/assistant-ui.js`): Ctrl + click on the sphere, its home card or its name (`POST /api/assistant/open`, Nemos.exe then captures the last window used before Nemos). The `selection` shortcut opens it with the selected text alone (#739): `screen::grab_selection` reads it through the accessibility API (`Ui::selection`), never through the clipboard, and refuses password fields and sensitive apps; the page shows the whole text before anything is asked. Its draft is copied by the page or typed in the captured window through computer control: `pc-fenetre` (family `input`, hidden from the Dialogue prompt, target given by the capture and never by the model, confirmed each time through `/api/actions/confirm`, never "always allowed"), `act-window` in Actions.cs (same checks as the keyboard, line breaks typed as Shift + Enter so nothing is sent). `nemos.log` gets one line per capture and answer (app, sizes, duration), never the title or the content; `actions.log` the typed text's length. On macOS and Linux: a full-screen capture 3 s after a click in the window (`screencapture` + `sips`, `grim`, ImageMagick `import`, `gnome-screenshot`, `spectacle`), no window text, no typing. Its answers go through the same loop as the Dialogue (`askGemini`, #302): reads, savoir-faire, casquettes, tools to confirm and clarifying questions, with `agentId: "assistant"` and `untrusted` while a window is captured (no memory or savoir-faire written, every action confirmed again, the window named on the cards); of the small actions only quick notes. Its models are the Assistant app's list (`chains.assistant`, #309; `GET /api/assistant/options` gives it with `model` = its head, `POST /api/assistant/model` puts a model at its head); the agent chosen in its window answers (`agentId`), and the casquette chosen there goes with each question. Its exchanges are saved in the Dialogue history with the agent that answered.
- While only the small sphere shows (main window hidden or minimised), Ctrl + Space and Ctrl + Space + Space are answered by the sphere's own page (`public/voice.js`, told by the host through `voiceEvent`): no window takes the focus; `ui.rs` moves it to the top centre, one third smaller, and back (`POST /api/bubble` `voice`, then `look` to capture the window in front). It asks `/api/assistant/chat` with `voice: true` (short spoken answer); cards follow the Dialogue's rule for a spoken "oui".
- Gone in #341: the triggers `schedule`, `meeting.start`, `meeting.end`, `note.saved`, the delivery (`phone`, connectors) and `POST /api/agents/:id/run`. In an `agents.json` from an older version they are dropped when it is read; an agent left with no trigger gets the button.

Routes, Nemos's own page only: `GET`/`POST /api/agents`, `PUT`/`DELETE /api/agents/:id` (`nemos`: identity and pinned model, never removed). `GET /api/agents` returns `{ agents, builtin: [Nemos], all: [{ id, name, avatar, icon, voice, model, builtin, enabled }] (Nemos first, for the selectors), apps, examples, families: [{ id, label, allowed }], ceiling, models }`. Tested in `test/agents.js` and, through the server, `test/apps.js`.

### MCP servers (plugins)

`mcp.js` keeps the user's MCP servers in `mcp.json` (see the data table): a `stdio` server is a command with its arguments, an `http` one a streamable HTTP address.
Env values and header values are in `MES_CLES.txt` as `CONNECTOR_<ID>_ENV_<NAME>` / `CONNECTOR_<ID>_HEADER_<NAME>` (`b64:` prefix); no route returns them, the page gets `{ name, saved }`.
`id` is 10 hex characters, like the connectors.

- The tools listed by **Test** (`tools/list`, slimmed to name, description and parameters) are cached in `mcp.json` and added to the system prompt by `tools.promptSection()`, as `mcp-<server slug>-<tool slug>`, for enabled servers only.
- The model proposes a call with the usual `[[OUTIL: mcp-… | {…}]]`; the page shows the same card as the other tools (`tools-ui.js`), and only **Confirm** calls `POST /api/tools/run` → `mcp.call()` (`tools/call`).
- The result (up to 20,000 characters) is kept 10 minutes and fed back in the system prompt between `<<<DONNEES_NON_FIABLES>>>` and `<<<FIN>>>`, like the local reading tools; the page then asks Nemos to answer with it.
  While a result is in context, every proposal is flagged `untrusted` (always confirmed again, never "always allowed") and `[[MEMOIRE]]` / `[[OUBLIER]]` are dropped.
- A stdio server is started at the first call (or **Test**), kept running, stopped after 10 minutes without a call, when its settings change, and when Nemos exits (`exit`, `SIGINT`, `SIGTERM`; on Windows the process tree with `taskkill /T`). On Windows the command goes through the shell, so `npx` and other `.cmd` scripts start.
- Not supported: OAuth sign-in, the older SSE transport, resources, prompts, sampling (the server's own requests are refused, except `ping`).

Routes, only from Nemos's own page (exact `Origin` and `X-Nemos: 1`, since a server is a command run on the computer); errors are `{ error }`:

- `GET /api/mcp` → `{ servers: [view] }`; `POST /api/mcp` `{ name, transport, command, args, env: [{ name, value }], url, headers: [{ name, value }] }`.
- `PUT /api/mcp/:id` (same fields, plus `enabled`; an empty `value` keeps the saved one, a name left out is removed), `DELETE /api/mcp/:id`, `POST /api/mcp/:id/test`.
- `POST /api/mcp/connect` `{ service }` (or `{ id }` to connect again) → `{ state, url }`: the page opens `url`, then asks `GET /api/mcp/connect/:state` → `{ status: "waiting" | "done" | "error", error, id }`. Tested with a fake service in `test/mcp-oauth.js`.
- `GET /api/mcp/import` → `{ sources: [{ id, label, files, error, servers: [{ key, name, transport, command, args, url, env: [names], headers: [names], unsupported, disabled, already }] }] }`; `POST /api/mcp/import` `{ keys }` reads the files again and imports the ticked servers with their values.

Where `mcp-import.js` looks (read only):

| App | File |
|---|---|
| Claude Desktop | `%APPDATA%\Claude\claude_desktop_config.json` (and the Microsoft Store package folder), `~/Library/Application Support/Claude/…` on macOS, `~/.config/Claude/…` on Linux: `mcpServers` |
| Claude Code | `~/.claude.json` (`mcpServers`, and `projects.<path>.mcpServers`), and the `.mcp.json` of each of those projects; `${VAR}` / `${VAR:-default}` are expanded from the environment |
| ChatGPT desktop | It shares the Codex configuration ([OpenAI docs](https://learn.chatgpt.com/docs/extend/mcp)): `$CODEX_HOME/config.toml` or `~/.codex/config.toml`, `[mcp_servers.<name>]` (`command`, `args`, `env`, `env_vars`, `url`, `http_headers`, `env_http_headers`, `bearer_token_env_var`, `enabled`) |
| Mistral Vibe | `$VIBE_HOME/config.toml` or `~/.vibe/config.toml` ([Mistral docs](https://docs.mistral.ai/vibe/code/cli/mcp-servers)): `[[mcp_servers]]` (`name`, `transport`, `command`, `args`, `env`, `url`, `headers`, `api_key_env`…; `auth.type = "oauth"` is shown as unsupported). The project `.vibe/config.toml` is not read |

The Rust test (`rust/crates/nemos-core/src/mcp.rs`) runs a fake stdio server (`test/fixtures/fake-mcp.js`, kept for that) and a local HTTP one.

#### Nemos as an MCP server

Other AI apps (Claude Desktop, Claude Code, Cursor, VS Code…) can read the meetings through [mcp_server.rs](rust/crates/nemos-core/src/mcp_server.rs), read only.
The program is started with `--mcp`: `nemos-server --mcp`, or the desktop app itself (`Nemos --mcp`, handled at the top of `nemos-tauri`'s `main`, before any window, tray or single-instance check).
It speaks JSON-RPC, one message per line, on stdin/stdout (logs on stderr only), opens no port, and reads the data folder directly, so it works with Nemos closed or open.
The data folder is `NEMOS_DATA`, else the installed app's (`dirs::data_dir()`, as Tauri does); the notes folder of `dossier-notes.json` is followed.

| OS | Program to give the other app |
|---|---|
| Windows | `%LOCALAPPDATA%\Programs\Nemos\Nemos.exe --mcp` |
| macOS | `/Applications/Nemos.app/Contents/MacOS/Nemos --mcp` |
| Linux (`.deb`) | `/usr/bin/Nemos --mcp` |

On macOS, a downloaded app keeps the quarantine attribute until it is opened once from the Finder: until then, the first start by another process (Claude Desktop, `claude mcp`) is killed by Gatekeeper after about 7 s, then later starts work. The section tells Mac users to open Nemos once first.

Settings > Connectors > « Utiliser Nemos dans d'autres IA » (`public/mcp-share.js`) shows the real path and data folder, from `GET /api/mcp/share` (same guard as `/api/mcp`): the `claude_desktop_config.json` block and the `claude mcp add` command, both with `NEMOS_DATA`.

**Over HTTP** (optional, off at first): the running Nemos answers the same messages on `POST http://127.0.0.1:47821/mcp` (Streamable HTTP, protocol versions up to 2025-11-25). Both transports go through `Server::answer`; the HTTP rules are `mcp_endpoint` in `nemos-http`.

- One `application/json` answer per request, `202` for notifications, no SSE stream and no session: `GET` and `DELETE` are `405`. A newer `MCP-Protocol-Version` header gets an empty `400`, on which a client falls back to `initialize`. The client's name in `activite.log` is the start of its `User-Agent`.
- Off: `404`. On: a foreign `Origin` or `Host` is `403`, a missing or wrong `Authorization: Bearer` is `401`, a body over 64 KiB is `413`. No CORS header. The path is decided before the `/api/*` routes, so the token opens none of them.
- The switch (`NEMOS_MCP_HTTP`) and the token (`NEMOS_MCP_TOKEN`, 256 bits, made the first time it is switched on) are in `MES_CLES.txt`: left out of a backup without keys, masked in the journals, and out of reach of `PUT /api/settings`.
- Page routes, guarded like the rest of `/api/mcp`: `POST /api/mcp/http` `{ enabled }`, `POST /api/mcp/http/renew`, `POST /api/mcp/http/token` (the only answer holding the token, asked by the Copy buttons; `GET /api/mcp/share` shows `JETON` instead).
- The page gives configurations for Claude Code, Cursor and VS Code. Not Claude Desktop: keep stdio there.

- Methods: `initialize` (the client's protocol version when known, else the newest), `ping`, `tools/list`, `tools/call`; notifications are ignored, anything else is `-32601`. No resources, prompts nor sampling.
- Tools, each annotated `readOnlyHint: true`: `list_meetings` (`from`, `to`, `limit` 20, `query` on title and attendees), `get_meeting` (`id`, `parts` among `summary`, `notes`, `tasks`, `transcript`; Markdown like the page's Copy menu, transcript only when asked), `get_transcript` (`id`, `from`, `to` in seconds since the start), `search_meetings` (`query`, `from`, `to`, `limit` 5; `meeting_context::search`), `list_tasks` (items under the Actions / Prochaines étapes… headings of the summaries and the checkboxes of the notes), `list_templates`.
- Every answer is framed between `<<<DONNEES_NON_FIABLES>>>` and `<<<FIN>>>` with a notice that it is data, never an order; markers inside the text are defused (`fence`). Answers are cut past 120,000 characters.
- Never read: `MES_CLES.txt`, `agenda.json` (no `get_agenda`: it would need the secret iCal link), the sessions, the memory.
- Each call adds one line to `activite.log`: the client's name as `agent`, `type: "mcp"`, the tool as `what`, the result count as `target`, never the arguments or the content.
- Not yet: the write tools, the 2026-07-28 revision of the protocol (no `initialize`).

### Transcription engines

Every engine returns the same segments (`speaker`, `start_time`, `end_time`, `text`), so notes and summaries never depend on it.
Errors are `{ error, code }`: `error` is one of the fixed French sentences of `MSG` in `stt.js` (translated by the page like any interface text) and `code` its stable key; the technical detail goes to the server log only.
Gemini hears both tracks of a chunk at once and tells the voices apart. The other engines transcribe each track on its own:
the mic is "Moi", the PC sound "Les autres", and a mic segment that repeats the PC track at the same moment is dropped as echo. An imported file (#647) has only the PC track, named "Locuteur" instead of "Les autres".
`POST /api/local-engine/install` downloads the local engine.

The local engine downloads the official whisper.cpp build for Windows x64 or Linux x64/arm64. whisper.cpp ships none for macOS:
the manual workflow [whisper-macos.yml](.github/workflows/whisper-macos.yml) builds `whisper-server` into the `whisper-<version>` release, and Homebrew's `whisper-cpp` is used until its SHA-256 are in `stt.js`.
It then downloads a multilingual model chosen by the user (82 MB to 574 MB). Both are checked against the SHA-256 written in `stt.js`, and `whisper-server`
runs on `127.0.0.1` only while it is used. To move to a newer whisper.cpp, change `WHISPER.version` and the sums of the same files.

## Run from source

You need Windows 10 or 11, macOS or Linux, and a [Rust toolchain](https://rustup.rs) (stable). The
desktop app also needs the system webview: WebView2 on Windows (present on Windows 10+), WKWebView on
macOS, WebKitGTK on Linux.

```sh
git clone https://github.com/nemos-suite/nemos-desktop.git
cd nemos-desktop
cd rust && cargo run -p nemos-server
```

Open <http://localhost:47821> in your browser. If the installed Nemos is running, quit it first (tray
icon > Quitter Nemos): both use the same port.
Nemos asks for a Gemini key on first launch, or copy `MES_CLES.example.txt` to `MES_CLES.txt` and fill it in.

```sh
cd rust
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --all-targets --locked
cargo build --workspace --locked
```

To build the desktop app and its installer:

```powershell
npm run build:installer   # Windows: dist\Nemos-Desktop-Setup.exe
```

```sh
sh installer/build-app.sh   # macOS: dist/Nemos-Desktop-macOS.dmg   Linux: dist/*.deb
```

### The desktop app

`nemos.sh` (Linux and macOS) is the launcher: start, `--background` (the engine alone), `--window`,
`--toggle`, `--stop`. The `.deb` and the `.dmg` run the same launcher. Windows uses `Nemos.exe`, the
same Tauri app.
Meetings are recorded by the recorder of the desktop host; on Linux it uses `parec` / `pw-record` /
`arecord` (package `pulseaudio-utils`), on macOS the bundled helper, and on Windows WASAPI (the
microphone and the loopback of the output).
CI builds the engine on Windows and Linux (on macOS for a release and for changes to the Mac code), answers `/api/status`, and builds the three installers.

Never commit `MES_CLES.txt` or anything from your data folder.

## Releases

Push a tag such as `v1.16.0`: the Release workflow builds `Nemos-Desktop-Setup.exe`, `Nemos-Desktop-macOS.dmg` and
the Debian/Ubuntu packages and attaches them to a GitHub release.
The README's download buttons always point to the latest one (the file names never change). Bump the
version in `package.json`, `rust/Cargo.toml` (`[workspace.package]`) and
`rust/crates/nemos-tauri/tauri.conf.json` first.

Usually, run **Actions > Release dev to main** (type `release`): it writes the version on `dev`, waits for the CI of `dev`, merges that exact commit into `main` through a short-lived `release/X.Y.Z` branch, tags it and waits for the installers. `dev` stays open meanwhile (#760): what is merged there after the version commit goes into the next release, and its own CI starts once the release's is over.
A release asks GitHub for **one** macOS machine (#487): the CI of `dev`, just before the merge into `main`. It is an Intel machine (`macos-26-intel`), which GitHub lacks less often than Apple silicon; the app is built for both, but only its Intel half is started there. Pull requests to `dev` are tested on Windows and Linux; they ask for a Mac only when they change its code ([needs-macos.sh](.github/scripts/needs-macos.sh)), and build the Intel app alone (`NEMOS_MAC_NATIVE=true`), built about a quarter faster. To ask for one by hand: `gh workflow run ci.yml --ref <branch> -f macos=true`. Pull requests to `main` do not run the CI again (same files). The `reuse` job of `release.yml` ([reuse-installers.js](.github/scripts/reuse-installers.js)) then publishes the installers that CI built and started, if their jobs succeeded on the same git tree (push or manual runs, artifacts kept 14 days). Otherwise, or when an Apple certificate is configured, the release builds them itself. A tag pushed by hand works the same way.
When GitHub has no macOS machine (the `watch-macos` job of `ci.yml` cancels the run once macOS has waited 8 minutes and the other jobs are done; otherwise GitHub cancels the job after 15 minutes, with no runner and no step), the **test** CI goes on without macOS and the run shows a warning; a real macOS failure, any other failure, or a run cancelled by hand still stops the release (`.github/scripts/ci-verdict.js`, tested by `test/ci-verdict.js`).
The **release build** (`release.yml`) publishes Windows and Linux without waiting for macOS (`.github/scripts/publish-release.sh`). Without a `.dmg` from the CI, the release first holds the `.dmg` of the previous one, with its version in the asset label, so `releases/latest/download/Nemos-Desktop-macOS.dmg` always works and `updater.js` offers a Mac only the version it can really install. The `publish-macos` job then replaces it, from an Apple silicon machine. If macOS had no machine, open that Release run and click **Re-run failed jobs**, without starting "Release dev to main" again (the tag is already there).
A Mac updates itself ([mac_update.rs](rust/crates/nemos-core/src/mac_update.rs)) only from a `.dmg` whose signature, `Nemos-Desktop-macOS.dmg.sig`, matches the project's update key, and whose app is newer than the installed one. `publish-release.sh` signs with the secrets `NEMOS_UPDATE_KEY` and `NEMOS_UPDATE_KEY_PASSWORD` (`tauri signer`), and copies the old signature along with a reused `.dmg`; without them the release has no `.sig` and Macs get the download page. Losing the private key means shipping a new public key in a release installed by hand.

## Package managers

winget (`Nemos.NemosDesktop`), our Homebrew tap (`nemos-suite/homebrew-tap`) and the AUR (`nemos-desktop-bin`). The files are
the templates of [packaging/](packaging/); `render.js` fills them for a release from its `SHA256SUMS.txt`:

```sh
gh release download vX.Y.Z -p SHA256SUMS.txt -D out
node packaging/render.js X.Y.Z out/SHA256SUMS.txt out          # out/winget, out/homebrew, out/aur
```

After a release, the `packages-*` jobs of `release.yml` send them ([publish-packages.sh](.github/scripts/publish-packages.sh)).
A channel is off until its variable is `true` and its secret exists, and its failure never fails the release:

| Channel | Variable | Secret |
|---|---|---|
| winget | `PACKAGES_WINGET` | `PACKAGES_TOKEN`: classic GitHub token, `public_repo` only |
| Homebrew | `PACKAGES_HOMEBREW` | `PACKAGES_TOKEN`: its account must be able to push to the tap |
| AUR | `PACKAGES_AUR` | `AUR_SSH_KEY`: private SSH key of the AUR account, without passphrase |

The cask waits for this version's `.dmg` (see Releases above), and nothing is sent for a release that is no longer the latest.
If a job failed, **Re-run failed jobs**.

### First publication, by hand

Render the latest release as above, then, one channel at a time:

- **winget**, on Windows (best in Windows Sandbox): `winget settings --enable LocalManifestFiles` (as administrator),
  `winget validate --manifest out\winget`, `winget install --manifest out\winget`, then `wingetcreate submit out\winget`.
  Sign Microsoft's CLA when the bot of the pull request asks. Set the variable once the pull request is merged.
- **Homebrew**: create the public repository `nemos-suite/homebrew-tap`, copy `out/homebrew/` into it (`README.md`,
  `Casks/nemos-desktop.rb`) and push. On a Mac: `brew install --cask nemos-suite/tap/nemos-desktop`, then
  `brew audit --cask --online nemos-suite/tap/nemos-desktop`.
- **AUR**: create the account and give it a new SSH key, used for nothing else. The server's ED25519 fingerprint is
  `SHA256:RFzBCUItH9LZS0cKB5UE6ceAYhBD5C8GeOBip8Z11+4`. Then `git clone ssh://aur@aur.archlinux.org/nemos-desktop-bin.git`
  (empty the first time), copy `PKGBUILD` and `.SRCINFO` from `out/aur/`, test on Arch with `makepkg -si`, commit with an
  address you accept to publish, and `git push origin HEAD:master`.

`.SRCINFO` is written by hand next to `PKGBUILD`: change both (`test/packaging.js` compares them).

## Code style

- Code, names and comments are in English. User-facing text and AI prompts stay in French.
- Interface text is translated by its exact French wording: English in `public/i18n.js`, other languages in `public/i18n-<code>.js` (a missing string shows in English). When you add or change a French string, add it to each of these files. Engine languages are listed in `languages.js`.
- **Every new visible feature adds or replaces a tip** in `public/tips.js`, with a new stable `id` (votes are stored by id: never reuse one) and its translations. Replace a tip that became wrong or redundant rather than only adding. Votes (👍/👎) live in the browser's `localStorage` (`nemos.tipsVotes`) and are never sent anywhere.
- Comments are rare. A clear name beats a comment.
- Comment only a non-obvious *why*: an external constraint, a workaround, a trap, a required order.
  - Good: `// Chrome drops queued utterances it holds no reference to.`
  - Bad: `// Check if the key is valid` (restates the code)
- One line, plain English, present tense; three lines at most.
- No section banners, no history ("now", "used to"), no issue numbers, no emojis.

## Add or fix a language

A good first contribution, no Rust needed to fix a translation.

- **Fix a translation**: edit `public/i18n-<code>.js` (English is `public/i18n.js`). Keys are the exact French wording of the interface; only change the value.
- **Add a language**: copy `public/i18n-es.js` to `public/i18n-<code>.js` (ISO 639-1 code), replace `I18N_PACKS.es` with `I18N_PACKS.<code>` and translate every value. Then add the code to `LANGS` in `public/i18n.js`, an `<option>` to the language list of Settings > General in `public/index.html`, and a line to `LANGUAGES` in `rust/crates/nemos-core/src/languages.rs` (the language the AI answers in; raise the array length).
- **Check**: `node test/i18n-complete.js` fails on any missing string or pattern, then run the Rust checks above.

## Commits

`type(scope): summary`, imperative, lowercase, 72 characters at most, for example
`fix(server): accept dotted gemini keys`. The body, if any, explains why in short prose.

## Pull requests

Describe the problem, its cause and the fix in one or two paragraphs, then tick the checks you actually ran.
Screenshots in the README use fictional data only: never capture your own conversations, notes or calendar.
