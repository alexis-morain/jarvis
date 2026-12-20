# Contributing

Thanks for helping. This page explains how Jarvis works inside, how to run it from source, and the conventions the code follows.

What to work on next: [ROADMAP.md](ROADMAP.md). Roles, decisions and the path to becoming a maintainer: [GOVERNANCE.md](GOVERNANCE.md).

## How Jarvis works

Jarvis has no dependencies to install: a small Windows program, a Node.js server, and a web page shown in Chrome.

```mermaid
flowchart LR
  K["Keyboard<br>Ctrl + Windows"] --> L
  subgraph PC["Your PC"]
    L["Jarvis.exe<br>tray, shortcuts,<br>audio recording"] -- "starts and talks to" --> S["server.js<br>local server<br>127.0.0.1:47821"]
    S -- "events" --> P["Jarvis page<br>in a Chrome app window"]
    P -- "requests" --> S
    S <--> D[("Data folder<br>keys, sessions, notes")]
  end
  P -- "voice recognition" --> G["Google, through Chrome"]
  S -- "questions" --> A["AI provider<br>Gemini by default"]
  S -- "audio to transcribe" --> T["Transcription engine<br>Gemini, an online API<br>or whisper.cpp on this PC"]
```

1. **`Jarvis.exe`** ([installer/Launcher.cs](installer/Launcher.cs)) starts with Windows and sits in the tray.
   It runs `node server.js`, opens the page in a Chrome window with its own profile, and watches the keyboard.
   When you hold Ctrl + Space (talk) or Ctrl + Windows (dictate), it tells the server, which tells the page.
2. **The page** ([public/](public/)) listens with Chrome's built-in speech recognition, shows the answer, and reads it aloud with Chrome's voices.
3. **The server** ([server.js](server.js)) builds the prompt (your profile, memories, calendar; meeting notes only when the question is about them),
   calls the AI, and saves the conversation.
   The system prompt only holds what rarely changes (dialog prompt, actions, tools, profile, memories, then the agent's or the Assistant's own orders) and never any outside data. What changes (date and time, calendar, meetings, web pages, windows, command and MCP results…) goes in front of the last question, between `<<<CONTEXTE_JARVIS>>>` and `<<<FIN_CONTEXTE>>>` (`turnContext()`, `withContext()`, #491), outside texts fenced as untrusted: all that precedes the last question is the same from one turn to the next, so providers read it from their cache. Claude gets `cache_control` marks on the system prompt and on the message before the last question; each answer logs the tokens sent and cached. It only accepts requests from its own page on `127.0.0.1`.
4. **Meetings**: `Jarvis.exe` records the mic and the PC sound (WASAPI loopback) in WAV chunks of 15 to 30 seconds, cut at pauses or when the voice moves from one track to the other (5 to 10 seconds in live mode, `transcriptionMode: "live"` in `reglages.json`, toggled by the transcript panel's "En direct" button through `POST /api/meeting/transcription-mode`);
   on macOS and Linux, [recorder.js](recorder.js) records the same tracks in 60-second chunks with `parec` / `pw-record` or [installer/macos/jarvis-audio.swift](installer/macos/jarvis-audio.swift) (ScreenCaptureKit); the last 1.5 seconds of a chunk are written again at the head of the next one (chunk `overlap`, #363) so a word is never cut in two — transcribe.js drops the repeated segments at assembly, and Jarvis.exe's chunks (Windows) have no overlap.
   [transcribe.js](transcribe.js) queues each chunk, hands it to [stt.js](stt.js), adds the text to the note, and deletes the audio; it stitches the sentences of the same speaker back together as soon as the transcript covers them (before the last chunks come back), and once everything is transcribed an AI pass on the Réunion app's chat list cleans the transcript up (misheard words from the meeting's title, attendees, notes and dictionary, cut sentences, echo duplicates; the raw transcript is kept in `transcriptRaw`, #363).
   In live mode, more than 4 chunks waiting or one failed chunk sends the recorder back to normal chunks for the rest of the recording (`chunking` command, `liveFallback` in the meeting state).
   **True live stream** (#159): when live mode is on and Gemini heads the transcription list (with a key), the recorder keeps normal chunks and also posts the new audio of both tracks every 250 ms
   (`stream` command; `POST /api/recorder/pcm?id=&at=`, body = n mic samples then n pc samples, 16 kHz 16-bit; [recorder.js](recorder.js) calls `meetings.pcm` directly).
   [transcribe.js](transcribe.js) mixes the tracks and streams them to Gemini's Live API ([stt-live.js](stt-live.js), model `gemini-3.5-transcribe-live`, Node's own `WebSocket`); the text that comes back is shown under the transcript
   (SSE `transcript` with `live: { text, interim, streaming }`, also `liveText` in `GET /api/meeting/current`) until the chunks covering it are transcribed. It is never saved: the chunks stay the source of truth.
   Sessions are renewed before their 10-minute limit; 3 failed connections in a row, a refused key or quota, or no audio from the recorder within 8 s (older Jarvis.exe) end the stream and the recording carries on in normal chunks (`liveFallback: "stream"`).
   Settings > AI > Meeting transcription shows "Par morceaux" / "En direct" only when Gemini heads the list.
   If the engine is unavailable, the audio stays on disk and the chunk is retried later.
   [summary.js](summary.js) writes the enhanced notes once the transcript is complete.

| File | Role |
|---|---|
| [server.js](server.js) | HTTP server and API, AI calls, sessions, settings, memory |
| [agenda.js](agenda.js) | Reads Google Calendar through its secret iCal link (time zones and recurrences included) |
| [harnais-store.js](harnais-store.js) | The harnesses' common folder (#372): copy → verify → archive → link, per harness, and the way back (`restore`, #518). `CLAUDE_CONFIG_DIR` is not set while the link of `~/.claude` is in place, so Claude Code keeps one `.claude.json`; `repair()` at start fixes folders moved before that |
| [claude-agents.js](claude-agents.js) | Lists the Claude Code agents of this computer (`~/.claude/agents`, each project's `.claude/agents`), read only, for the import in Agents |
| [meetings.js](meetings.js), [transcribe.js](transcribe.js), [summary.js](summary.js) | Meeting notes, live transcription, summaries and their templates |
| [meeting-context.js](meeting-context.js) | Meeting notes in the Dialogue: whether a question is about meetings (keywords in the app's languages, an attendee, title words minus stopwords), the memo sent then (short id, title, date, attendees, one line of summary, no AI call), the `[[LIRE_REUNION: id]]` tag the model writes to get a note, read in the same turn like the web reads, and the framed note (`<<<NOTE_REUNION>>>`, memory tags ignored after it). A question that clearly cites one meeting gets its note directly. The stable prompt always offers `[[CHERCHER_REUNIONS: mots \| du \| au]]` (#501): `search()` cuts summaries, notes and whole transcripts into passages and returns the best ones with the meeting's title, date and id; a note with a long transcript also gets its older passages about what is looked for |
| [memory.js](memory.js) | Jarvis's memory (#216): `memoire.json` within a budget of characters (`memoryBudget` in `reglages.json`: 1500, 3000 by default, 5000 or 8000), shown to the model with its fill rate ("pleine à 72 % : 2160/3000 caractères"), written as facts, not orders. An entry: `{ id, text, at, archived?, why?, cat?, pin?, until?, agent? }`. Only the same words said again update an entry; the model names the entry to replace or forget by its short id (#490). Nothing is erased by Jarvis: replaced, forgotten, expired (`until`, #498) and surplus entries are archived with a reason (`why`), listed, not sent, and found by the search in past conversations (`searchArchived`, never the forgotten ones). Full: `room()` says which unpinned entries to archive (last categories first, then the oldest) and learning.js asks on a card (#495). `agent`: the only agent that sees the entry (#499). A filter refuses injected instructions, exfiltration links and invisible characters, and keeps such saved entries out of the prompt. First archiving: one-time copy to `memoire.sauvegarde.json`. Routes `GET`/`DELETE /api/memories`, `DELETE`/`PUT /api/memories/<id>` (`{ cat, pin, agent, until, archived }`), `POST /api/memories/<id>/restore` |
| [history-search.js](history-search.js) | Search in past conversations (#218): the model writes `[[CHERCHER_CONVERSATIONS: mots \| du \| au]]` (words or dates, #492; each message counts for its own day, Paris time), the server scans `sessions/*.json` (no AI call, no index; of the current session, only the messages replaced by their summary) and calls again in the same turn with up to 5 dated extracts framed as data (`<<<CONVERSATIONS>>>`; what it wants to remember then goes through a card). `[[LIRE_CONVERSATION: id]]` opens one of them, 12,000 characters at most around the best message. `GET /api/sessions-search?q=` feeds the search field of the history drawer |
| [turns.js](turns.js) | One question: its steps as they start (#520), sent to the page on `GET /api/turn/<id>` (the page draws the id and sends it as `turn`; `askGemini` calls `turns.step()`, found back through `AsyncLocalStorage`), and what the AI was given (#522): `GET /api/sent/<id>`, the last 30 answers cut into sections, in memory only, keys masked. Page side: [public/turn-ui.js](public/turn-ui.js), shared by the Dialogue and the Assistant |
| [history-summary.js](history-summary.js) | Long conversations (#220): past 40 messages or 40,000 characters (#491), the start is summarized once with the chat list, cached in the session file (`summary`, `summarizedUpTo`, `summaryCheck`) and redone per slice of 20 messages; it goes at the head of the first recent message, framed "for reference only". If the summary fails, the 40 last messages are sent as before |
| [stt-live.js](stt-live.js) | True live transcription (#159): one stream to Gemini's Live API over a WebSocket (setup, 100-250 ms audio pieces, interim and final text, session renewal, bounded reconnection), and the mix of both tracks |
| [skills-store.js](skills-store.js) | Savoir-faire (#219): reusable procedures, one `savoir-faire/<id>/SKILL.md` each (frontmatter `name`, `description`). Only an index (name + one line, 3000 characters at most) is in the stable start of the prompt; the model writes `[[LIRE_SAVOIRFAIRE: nom]]` and gets the steps in the same turn (`<<<SAVOIR_FAIRE>>>`). Name, description and steps go through memory.js's filter. Routes `GET`/`POST /api/skills`, `GET`/`PUT`/`DELETE /api/skills/<id>` (a pasted SKILL.md fills name and description) |
| [learning.js](learning.js) | What Jarvis learns (#221): `[[MEMOIRE: le fait \| remplace: id \| type: catégorie \| fin: AAAA-MM-JJ \| pour: agent]]`, `[[OUBLIER]]` and `[[SAVOIRFAIRE: nom \| description \| étapes]]` are saved, or turned into a proposal card when `learnAsk` (`reglages.json`, on by default) and the user did not ask explicitly ("retiens…", "note que…", in the 12 languages). A correction ("non, c'est faux", "I already told you"…, 12 languages) adds a hint at the variable end of the prompt. Always a card, naming the source, after outside content was read (#493), and a card with a choice "this agent / all" when an added agent writes (#499). Each change returns a notice with an undo token (files restored if untouched since). `learnReview` (off by default): `POST /api/learning/review` rereads an ended session once (state in `apprentissage.json`), rules inspired by Hermes Agent (MIT). `learnCleanup` (on by default): `POST /api/learning/cleanup`, at most one AI call a month (`nextCleanup`), proposes merges and archives (#498). Routes `POST /api/learning/decide` `{ id, accept, agent? }`, `POST /api/learning/undo` `{ token }` |
| [stt.js](stt.js) | Speech-to-text engines for meetings and dictation: Gemini, any OpenAI-compatible `/audio/transcriptions` API, or whisper.cpp run locally |
| [dictionary-store.js](dictionary-store.js) | Dictionary (`dictionnaire.json`): words that [stt.js](stt.js) adds to every transcription prompt, and the text snippets |
| [providers.js](providers.js) | Other AI providers: Groq, OpenAI, Claude, Mistral, OpenRouter, Ollama, any OpenAI-compatible service |
| [chain.js](chain.js) | The apps (`APPS`, #309) and the ordered model lists (dictation, meeting transcription, one per app), their migration from older settings, and the model states (paused, blocked) inferred from the services' answers |
| [connectors-store.js](connectors-store.js) | Connectors (E-mail, Notion, Slack, Discord, Teams, Google Chat, Webhook), several named ones per type, each usable by every app (#545): `connectors.json`, their secrets in `MES_CLES.txt`, migration of the older Notion and SMTP settings, tests, Slack and webhook sending |
| [connector.js](connector.js), [notion-mcp.js](notion-mcp.js), [mailer.js](mailer.js) | Notion with an older key, Notion through its MCP server (#545, same functions), and SMTP calls, given one connector's settings |
| [services.js](services.js), [mcp-oauth.js](mcp-oauth.js) | One-click services (#545): the addresses of their MCP servers, and their sign-in (OAuth 2.1 with PKCE, dynamic registration, refresh; callback `/oauth/callback`) |
| [tools.js](tools.js) | Webhooks and Brevo actions the AI may propose, sent only after the user confirms |
| [usage-counter.js](usage-counter.js) | Requests and tokens per AI model and per day (`consommation-ia.json`, UTC days, a week kept), counted by `chain.run` through a hook for every real call; `GET /api/ai` returns them as `usage` on each provider (and on each `instances` entry). The bars under the cards of Settings > AI (#286) compare them with the limit of each model: the user's own « plafond » of the card (`aiLimits` in `reglages.json`, key `provider|address`, `PUT /api/ai/limits`, returned as `limits` on each provider / instance; a model can have its own, key `provider|address|model`, returned as `modelLimits` `{ model: limits }` and winning over the card's, #298; one bar per model of the card present in the chains, a single one if only one has a limit) or else the default of `public/ai-catalog.js` (`limitsOf`, #294: Groq, OpenRouter `:free`, OpenAI and Anthropic base tier; sources and dates in the file header); no limit known and none set, no bar; none for local inferers |
| [stats.js](stats.js) | Usage counters (`statistiques.json`): `GET /api/stats`, `POST /api/stats/dictation` `{ words, seconds }` |
| [mcp.js](mcp.js), [mcp-client.js](mcp-client.js), [mcp-import.js](mcp-import.js) | MCP servers, "plugins" (#174): the list in `mcp.json` and its `/api/mcp` routes, the tools offered through [tools.js](tools.js) as `mcp-<server>-<tool>` (past 4000 characters only an index `id — title`, details through `[[DECRIRE_OUTIL: id]]` in the same turn, #223), calls after confirmation, results fed back as untrusted data. `mcp-client.js` is a dependency-free client (stdio and streamable HTTP: initialize, tools/list, tools/call); `mcp-import.js` reads the MCP configs of Claude Desktop, Claude Code, ChatGPT (Codex) and Mistral Vibe, with a small TOML reader |
| [feedback.js](feedback.js) | "Un problème, une envie ?" form of the side panel (#180): `POST /api/feedback` `{ type: "probleme" or "envie", message, nom?, email? }` (own page only: Origin and `X-Jarvis` header). The server posts `{ objet, nom, email, message }` to a public n8n webhook (URL in the file) that sends an e-mail; subject `Jarvis · Problème · v<version> · <system>`. Message capped at 4000 characters, 5 sends per hour (in memory), 15 s time limit; nothing but what the user typed is sent. Tested in [test/feedback.js](test/feedback.js) with a fake `fetch` |
| [local-tools.js](local-tools.js) | Acting on the computer (#162), off by default: the closed list of `pc-*` tools offered through [tools.js](tools.js) (open, web search and page reading, download, print, screen and clipboard reading, keyboard, sequences, driven browser), allow-lists, "always allow", confirmation, `actions.log`, emergency stop, SSRF-guarded downloads. Reading tools run inside the chat turn and their result goes back to the model framed as untrusted data; anything proposed after it is flagged and always confirmed again |
| [local-files.js](local-files.js) | File tools of computer control (family `files`, off by default): `pc-fichiers-lister`, `pc-fichiers-chercher` (name, extension, date; 6 levels, 5000 entries, 100 results), `pc-fichiers-lire` (text files, first 20 KB) run inside the turn as untrusted data; `pc-fichiers` (rename, move, create a folder, `a-trier`) is one card with the whole plan, before → after, rebuilt and compared at confirmation; `pc-fichiers-annuler` and the card's "Annuler ce rangement" undo the last run. Only in `fileFolders` (none ticked by default; known folders of each system offered). Never a deletion ("delete" = move to `_A trier`) nor an overwrite (" (2)" suffix). Paths are checked lexically and with `realpath`; refused: `..`, symbolic links and junctions, UNC paths, hidden names, `MES_CLES*`, system folders, Jarvis's data folder, the "never" list. Moves across drives are refused. Tested in [test/files.js](test/files.js) |
| [gesture-risk.js](gesture-risk.js) | Which click or key is sensitive (#527): fixed word lists in the 12 languages (send, delete, pay, publish, sign in, confirm, run a program), a button without a name, Enter and Space. No AI. Used by `pc-clavier` in local-tools.js; a gesture proposed after reading only the window Jarvis acts in (`onScreen`) follows the approval mode, after any other outside content it is asked again. Tested in [test/gestures.js](test/gestures.js) |
| [quick-orders.js](quick-orders.js) | Simple orders understood without any AI (#528): the whole sentence must be in its tables (12 languages), or open an allowed app by its exact name; else the model answers. Called by `/api/chat` and `/api/assistant/chat` through `localTools.quickOrder` |
| [browser-pilot.js](browser-pilot.js) | Driven browser: a Chrome with its own empty profile (`navigateur-pilote/`), driven through the DevTools protocol on 127.0.0.1 with Node's `WebSocket`; never fills password or payment fields. « passer la main » (#508) gives it to the user for a sign-in or a captcha: every order is refused until they click « C'est fait, continue », then the next question starts from the page as it is |
| [ollama.js](ollama.js) | Ollama through its own API: `/api/chat` with a `num_ctx` chosen from the question, the model's maximum and this computer's memory (#515; the OpenAI-compatible route can't set it). Too long: a conversation loses its oldest messages and the answer carries `cut`; a task (`strict`) gets `tooLong` + `room`, and `summary.js` then reads the meeting in parts. Also the models of this computer (`/api/local-models`: list, `pull` with progress, `cancel`, `remove`, `use`, #516) and Ollama's official installer on Windows, run only if its Authenticode signature is valid and Ollama's (`install`, `open`, #517). Page: [public/local-models-ui.js](public/local-models-ui.js). Tested in [test/ollama.js](test/ollama.js) |
| [backup.js](backup.js) | Back up and restore (#512): one `.zip` (written and read with `zlib`, no dependency) of the files listed in `FILES` and `FOLDERS`, plus `SECRET_FILES` (`MES_CLES.txt`, `agenda.json`, `mcp.json`) when the user ticks the box. **A new data file must be added to one of these lists**, to `SECRET_FILES` if it can hold a key. Restoring: everything is unpacked and checked first (CRC, version, names), the current state goes to `sauvegardes/`, files are swapped with a way back, `adapt()` keeps what belongs to this computer (paths, harnesses' folder), then the engine restarts. `POST /api/backup` gives a single-use download address; `/check`, `/restore`, `/cancel`. Page: [public/backup-ui.js](public/backup-ui.js). Tested in [test/backup.js](test/backup.js) |
| [activity.js](activity.js) | Activity (#507): `activite.log`, one line per action of Jarvis or an agent (computer, files, command, web, MCP, send, agent), fed by `local-tools.js`, `mcp.js`, `tools.js`, `agents.js`, `server.js`; `as(name, fn)` says which agent acts (AsyncLocalStorage); keys masked, never the content; 90 days. `GET /api/activity`, shown by [public/activity-ui.js](public/activity-ui.js). Tested in [test/activity.js](test/activity.js) |
| [focus.js](focus.js) | Focus mode: steps, timer, distraction detection |
| [casquettes.js](casquettes.js) | Casquettes (#302), called **Skills** in what the user sees since #308 (file, routes and tag unchanged, so they never meet the savoir-faire of `/api/skills`): expertises (SEO, marketing lead…) shared by the agents, in `casquettes.json`: name, icon, one line, consigne (≤ 4000 characters, through memory.js's filter), optional model, the agents allowed (none = all; `jarvis` or added agents' ids; the former `dialogue` reads as `jarvis`, the former app ids are dropped). Its index for the agent that answers is in the variable end of the prompt; the model writes `[[CASQUETTE: nom]]` and gets the consigne in the same turn (`<<<CASQUETTE>>>`), with the casquette's model first if it has one. The Assistant may also impose one. Routes `GET`/`POST /api/casquettes`, `PUT`/`DELETE /api/casquettes/<id>`, Jarvis's own page only. Corrected by the user after an answer that followed it: `[[CORRIGER_SKILL]]`, a card with the text before and after, `previous` keeps one version back (#513; the savoir-faire do the same with `<id>/avant.md`). |
| [clarify.js](clarify.js) | Clarifying questions (#302): the model writes `[[QUESTION: question | choix 1 | choix 2…]]` instead of guessing; the answer carries `ask: { question, options }` and the page shows a card ([public/ask-card.js](public/ask-card.js)) whose answer is the next message |
| [agents.js](agents.js) | Agents (#161): `agents.json`, their triggers (always with someone at the screen since #341), `agents.log`. See "Agents" below |
| [shortcuts.js](shortcuts.js), [assistant.js](assistant.js) | Keyboard shortcuts (format, rules, conflicts) and screen captures sent to the AI (models that read images, private windows, the assistant's capture) |
| [attachments.js](attachments.js) | Files and photos attached to a Dialogue question (#163): `POST /api/chat` takes `attachments: [{ name, mime, data (base64) or text }]` (4 files, 4 MB in all). Images and PDFs go to a model that reads them (the chat list is filtered like for the screen capture; PDFs: Gemini, Claude, OpenAI), a text file is added to the question framed as data (`<<<FICHIER_JOINT>>>`). Kept in memory for that one call, never on disk: the session stores only a mention (`[photo jointe]`, `[fichier joint : nom]`). The page side is `public/attach-ui.js` (paperclip, drag and drop, camera through `getUserMedia` asked at the click, photos shrunk to 1600 px JPEG) |
| [open-url.js](open-url.js) | `POST /api/open-url` `{ url }`: opens an http(s) link in the default browser (ShellExecute through `rundll32 url.dll`, `open`, `xdg-open`), never through a shell; only from Jarvis's page (exact Origin + `X-Jarvis: 1`) |
| [profile-source.js](profile-source.js) | Optional profile read from a local file or a web address (cached) |
| [prompts.js](prompts.js) | Default and editable system prompts (dictation clean-up, which also receives the dictionary words, the meeting transcript clean-up (#363) and Dialogue); `prompts` in `reglages.json` keeps only overrides (#158) |
| [public/](public/) | The interface: `app.js` (dialog and voice), `notes.js` (Réunion tab: meetings, and the switch between the tabs), `modals.js` (#554: focus, Tab and Escape of every window), `connectors.js` (Settings > Services, #545: connected services, then those of `services-catalog.js` with the logos of `service-logos.js`), `mcp-ui.js` (its MCP server form, tools list and "Import from…"), `meeting-send.js` (settings of the Réunions app: Notion bases and message templates), `learn-card.js` (proposal cards Garder / Ignorer and notices Voir / Annuler, shared by the Dialogue, the Assistant and the meetings), `memory-ui.js` (the memories in Settings > Profil et mémoire), `learning-ui.js` (end-of-session review, monthly clean-up, the savoir-faire list in Settings > Profil et mémoire), `sphere.js` (the animated sphere), `welcome.js` (guided first launch), `tutorial.js` (5-card mini-tutorial after it), `tips.js` ("Did you know?" banner), `dictionary.js` (Dictionary panel and snippet replacement in dictation), `feedback-ui.js` (the side panel's feedback form), `identity.js` (the agents' identities: avatar gallery, avatar and voice pickers, the identity window, #242), `wake-words.js` (every agent called by its name in hands-free, #247: the list of names built from the identities, matching at the start of a sentence, warnings for short or common names), `home.js` (home page: one card per agent, #236, #243), `casquettes-ui.js` (the Casquettes block and form of the Agents window, #302), `ask-card.js` (the clarifying question card of the Dialogue and the Assistant, #302), `agents-ui.js` (the agents bar of the Dialogue with its Connecteurs button, the Agents window, the agents' shortcuts while the window is in front, #161), `actions.js` (Settings > Computer control, confirmation cards of computer actions, the stop banner), `platform.js` (the system the page runs on: `.win-only`/`.mac-only`/`.linux-only`, Mac key names ⌃ ⌥ ⇧ ⌘, web links and `window.open` sent to `/api/open-url`), `shortcuts-ui.js` (Settings > Voice > Shortcuts; on macOS and Linux, the same shortcuts while Jarvis's window is in front, posted to `/api/hotkey`), `ai-catalog.js` (static, dated catalog of the AI providers, #204: sound / images / reasoning icons, free tier and its limits, price of each known model; shown on hover in Settings > AI and the first-launch guide, never fetched: update its prices, sources and `UPDATED` together) |
| [window-context.js](window-context.js) | The Assistant (#251): the window captured by Ctrl + click on the sphere, checked again (40 000 characters of text, 8 scroll captures, private windows) and kept in memory only for 30 minutes; the prompt of each turn (window text framed as `<<<DONNEES_NON_FIABLES>>>`, `[[BROUILLON]]` tags), the full-screen capture of macOS/Linux. Routes `/api/assistant/*` (context from Jarvis.exe without Origin, the rest from the page). Tested in [test/window-context.js](test/window-context.js) |
| [installer/Assistant.cs](installer/Assistant.cs) | `Jarvis.exe`, the Assistant (#251): Ctrl + click on the sphere captures the window in front (visible part, whole text through UI Automation `TextPattern` + the element tree hidden parts included, else successive captures while scrolling with `ScrollPattern`: 8 screens or 20 000 px, stopped when nothing changes, scroll put back), posts it to `/api/assistant/context`, then opens `public/assistant.html` (title « Assistant Jarvis », a Chrome app window next to the sphere) |
| [installer/Launcher.cs](installer/Launcher.cs) | `Jarvis.exe`: tray icon, keyboard hook, recording, floating sphere, focus window |
| [app-code.js](app-code.js), [code-sessions.js](code-sessions.js), [code-terminal.js](code-terminal.js), [public/code.js](public/code.js) | The App Code (#344, #457, #549): coding harnesses (Claude Code, Codex, OpenCode, Vibe CLI, Antigravity CLI, or a free command) running in real terminals inside Jarvis. `app-code.js`: harnesses (command and options), session cards (`codeSessions` in `reglages.json`: title, folder, harness, agent, model, state, the harness's own session id) and the computer's own terminal ("Ouvrir dans une fenêtre à part"). `code-terminal.js`: one pseudo-terminal per session, opened by `jarvis-pty.exe` on Windows ([installer/Pty.cs](installer/Pty.cs), ConPTY), `jarvis-pty` on macOS ([installer/macos/jarvis-pty.c](installer/macos/jarvis-pty.c)) or the `script` command on Linux; the last 2 MB of display stay in memory, **never in a file nor a log**; everything stops with Jarvis. `code-sessions.js`: one entry of `DRIVERS` per harness: launch arguments, resume, models, and `watch`, how it says it works, waits or is done (Claude Code: HTTP hooks given by `--settings`; Codex: its session log and its OSC 9 notifications; OpenCode: the events of its local server; Vibe and Antigravity: nothing reliable, shown as "Ouverte"). These signals only inform: none answers for the user, none changes their files. The page shows it with xterm.js (`public/xterm.js`, `public/xterm-fit.js`, `public/xterm.css`: copied from npm, MIT, loaded with the first session). Study: discussion #489. Tested in `test/app-code.js`, `test/code-sessions.js` and `test/code-terminal.js` |
| [installer/Actions.cs](installer/Actions.cs) | `Jarvis.exe`, acting on the computer: the `act-*` orders of [local-tools.js](local-tools.js) (open an allowed app, print through the file's `print`/`printto` verb, read the active window with UI Automation or the clipboard, keys and UIA clicks in the allowed app only), `act-controls` (numbered list of buttons and fields, the elements are kept and checked again before a click, #525) and `act-guide` (a ring around the button, it waits for the user's own click and never clicks, #526), sensitive windows refused, Ctrl + Alt + Esc emergency stop |
| [installer/Setup.cs](installer/Setup.cs) | `Jarvis-Setup.exe`: per-user installer that embeds every file above and its own `node.exe` |
| [installer/Theme.cs](installer/Theme.cs) | Shared look (light, violet gradient, rounded) of the native installer, uninstall and error windows |
| [installer/node-runtime.txt](installer/node-runtime.txt) | The Node.js version shipped in every installer, with the SHA-256 of each download |
| [installer/build-macos.sh](installer/build-macos.sh), [installer/build-deb.sh](installer/build-deb.sh) | Build `Jarvis-macOS.dmg` (self-contained `Jarvis.app`) and the Debian/Ubuntu packages |

### Where data lives

The installed app keeps everything in `%APPDATA%\Jarvis` (Windows), `~/Library/Application Support/Jarvis/data` (macOS) or `~/.local/share/jarvis/data` (Linux); in dev mode, next to `server.js` (git-ignored).

| File | Content |
|---|---|
| `MES_CLES.txt` | API keys, webhook URLs, each connector's secret (`CONNECTOR_<ID>_TOKEN`, `_PASSWORD`, `_URL`), each MCP server's env and header values (`CONNECTOR_<ID>_ENV_<NAME>`, `CONNECTOR_<ID>_HEADER_<NAME>`, base64), the tokens of a one-click service (`CONNECTOR_<ID>_OAUTH_ACCESS`, `_REFRESH`, `_SECRET`) |
| `mcp.json` | MCP servers: `{ servers: [{ id, name, transport, command, args, url, env: [{ name, key }], headers: [{ name, key }], enabled, source, tools, toolsAt, ask, error }] }` (`tools[].readOnly`: declared by the server; `ask`: read-only tools the user wants to confirm each time, #501), names only, no value |
| `agenda.json` | Secret iCal link of the calendar |
| `reglages.json`, `memoire.json` | Profile, preferences (`agentIdentities`: `{ jarvis: { name?, avatar?, personality?, voice?, model? } }`, only what differs from Jarvis's defaults, #242, #309; the former `dialogue` key is read as Jarvis, the other former keys are dropped; `learnAsk`, `learnReview`: #221, `learnCleanup`: #498), memories (`memoire.sauvegarde.json`: copy of the memories made once before some were first archived, #216) |
| `sessions/`, `reunions/` | Conversations (with `summary` of their start past 40 messages, #220; `tags` chosen in the history drawer, kept on rewrite, set through `PUT /api/sessions/<id>/tags` without changing `updatedAt`, #250; `agent` of each answer, #242), meeting notes and transcripts (`reunions/` is the default notes folder; `dossier-notes.json` holds the one chosen in Settings > General) |
| `profil-source.json` (cached web profile), `focus.json`, `outils.json`, `connectors.json`, `modeles-synthese.json` | Web profile cache, focus history, tools, connectors (no secret), summary templates. `notion.json` and `mail.json` are the older single Notion and SMTP settings, read once by the migration |
| `savoir-faire/`, `apprentissage.json` | Savoir-faire, one `<id>/SKILL.md` each (#219); sessions already reviewed at their end, with their message count (#221), and `nextCleanup`, the date of the next clean-up of the memory (#498) |
| `notes/` | Personal notes of a former Notes tab (removed, #502), one `<id>.json` per note: no longer read, left untouched |
| `statistiques.json` | Local usage counters shown in the side panel ([stats.js](stats.js)): words dictated per month, dictation time, meetings with their duration, dialogue exchanges, first use. Built once from the existing meetings and sessions, never sent anywhere |
| `dictionnaire.json` | Dictionary: `words` (names, tools, acronyms added to the transcription prompts of dictation and meetings, via [dictionary-store.js](dictionary-store.js)) and `snippets` (`{ trigger, text }`, a spoken trigger replaced by its text after a dictation, never in meetings: `applySnippets` in [public/dictionary.js](public/dictionary.js)). Routes `GET`/`PUT /api/dictionary` |
| `etat-modeles.json` | State of each model of the lists (`provider:model`): paused until a date (quota, overload) or blocked (refused key, model not on this plan, unknown model), with the reason; `plan:<provider>` when a key reached a paid model. No key, only a short fingerprint |
| `raccourcis.json` | Keyboard shortcuts of `Jarvis.exe`, written by [shortcuts.js](shortcuts.js) and reread by the launcher when the file changes. `talk` / `handsfree` = dictation (Ctrl + Windows, held or double press) into the field in front, Jarvis's page included: the launcher sends `dictate-field` and the page picks its focused field, the open note or the Dialogue box (#347). `dialog` / `dialogfree` = talking to Jarvis in Dialogue (Ctrl + Space, held or double press, #349). `assistant` = Alt + Windows |
| `transcription.log` (+ `transcription.old.log`) | One line per meeting chunk event: `queued`, `start` (tracks, bytes), `done` (call time `ms`, engine/host, segment count), `silent`, `switch` (each model of the chain left behind: model, HTTP code, reason, rate-limit headers), `paused`/`resumed` (a queue pause and its end), `fix-done`/`fix-failed` (the AI clean-up of the transcript at the end of a meeting), `failed`/`gave-up` (code, sanitised error), `live-off` (reason `slow`, `error`, or `stream` with the stream's error), `live-start` and `live-on` (`ms` to open a Live session). Rotated past 512 KB. Never a key nor transcribed text |

| `actions.json` | Acting on the computer: `enabled` (false by default), `families`, allowed `folders` and `apps`, `fileFolders` (file tools), search `engine`, `downloadDomains`, `browserDomains`, `always` (the "always allow" keys `kind:type:target`) |
| `actions.log` (+ `actions.log.1`) | One line per computer action: `date \| tool \| target \| result \| by` (`clic`, `voix`, `toujours`, `lecture`, `plan`, `raccourci`…). URLs without their query string, typed text as a length only. Rotated past 1 MB |
| `activite.log` | Activity window: `{ at, agent, type, what, target, auto, status }` per line, 90 days ([activity.js](activity.js), which also drops lines over 90 days from `actions.log` and `agents.log`) |
| `fichiers-annulation.json` | The last file tidy-up done (`{ at, ops: [{ kind: "move" or "mkdir", from, to }] }`), for its undo; removed once undone |
| `casquettes.json` | Casquettes ([casquettes.js](casquettes.js)): `{ items: [{ id, name, icon, about, consigne, model, agents }] }` |
| `agents.json` | Agents added by the user ([agents.js](agents.js)): `{ agents: [{ id, name, icon, avatar, voice, persona, triggers: [{ type, keyword?, keys? }], capabilities: { tools }, model, limits: { callsPerDay }, enabled, state }] }`. Jarvis is not stored here. `capabilities.tools` never goes beyond the families allowed in Paramètres |
| `agents.log` (+ `agents.old.log`) | One line per step: `date \| id \| name \| trigger \| event \| detail` (`created`, `edited`, `removed`, `identity`, `start` with the app, `limit`). Never the persona nor the result. Rotated past 512 KB |
| `navigateur-pilote/` | The driven browser's own Chrome profile, separate from Jarvis's window and from the user's Chrome |
| `sauvegardes/` | State kept before each restoration (`avant-restauration-<date>.zip`, the last 3, keys included) ([backup.js](backup.js)) |

These names are in French because existing installs rely on them.
The local transcription engine keeps whisper.cpp and its models in `whisper/` inside the data folder.

### Model lists

`reglages.json` holds `chains`, ordered lists of models: `dictation` (global, Settings > AI), `transcription` (meetings, set with the Réunion app) and one list per app (#309):
`dialogue`, `reunion` (questions and summaries), `focus` and `assistant` (its captures need a model that reads images). The former `planification` list is dropped on the next save (#341).
The apps are listed in `chain.APPS` ([chain.js](chain.js)): `{ id, name, images?, transcription? }`. Dictation clean-up and the summary of long conversations follow the Dialogue's list.
`chains.chat` is still written, as a copy of `dialogue`, for an older Jarvis reinstalled over this one; it is read only while no app list is saved.
Each item is `{ provider, model, baseUrl? }`: `provider` is a key of `PROVIDERS` in [providers.js](providers.js), or `chrome` (the page's own speech recognition, dictation only) or `local` (whisper.cpp on this PC);
`model` is empty for `chrome` and `local`, and for a chat provider whose usual model is picked automatically; `baseUrl` only for `custom` and `ollama`.
Audio lists accept `gemini`, `groq`, `openai`, `mistral`, `custom` and `local` (Whisper, Voxtral, Gemini); the app lists accept every provider of `providers.js` (`chain.kindOf(list)` is `"chat"` for an app).
An agent's pinned model (#309) goes first, the app's list after it (`agents.chainFor`); in the Assistant, only if it reads images (`assistant.acceptsImages` not `false`). A casquette's model goes first the same way.

[chain.js](chain.js) walks a list: the first **available** model is tried, then the next one when it fails. Nothing is set by hand: availability is inferred from each answer and kept in `etat-modeles.json`.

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

Models with no free tier are also listed in `PAID_ONLY` ([providers.js](providers.js), with its sources): Settings shows them greyed (`paid: true`) until the key reaches one.
A success on one of them, or `POST /api/ai/plan` ("J'ai un abonnement payant"), records `plan:<provider>` with the key's fingerprint and lifts that list for this key. Jarvis never tries every model to find out.

Settings written before the lists are migrated when read, without loss: an app list never saved starts from the former `chat` list (the Assistant's with `assistantModel` at its head, a field no longer written), `chain` → `chat`, `transcriptionChain` → `transcription`,
`dictationEngine`/`dictationBaseUrl`/`dictationModel` → `dictation` (Chrome's dictation becomes Chrome then Gemini, as clips sent to the server went to Gemini).
An old entry without checked models becomes the provider's default models (`CHAT_DEFAULTS`, `STT_DEFAULTS`). These old fields, and `provider`/`model`/`baseUrl`, stay in the file as they were (for an older Jarvis reinstalled over this one) but are never written again;
`readSettings()` still returns them, taken from the head of each list, for the parts of Jarvis that read one engine.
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

A service is connected once, in Settings > Services, for every app (#545). [tools.js](tools.js) derives from the connectors ready the actions the AI may propose in a chat (`service-<name>`); the older ones of `outils.json` are turned into connectors at start. The Notion bases and the templates (`template: { subject, body }`, with `{titre}`, `{date}`, `{participants}`, `{compte rendu}`) are set in the Réunions app.
A one-click Notion is an MCP server; `linkNotion()` ties it to a Notion connector (`mcp: <server id>`), which then goes through [notion-mcp.js](notion-mcp.js) and forgets its older key.
`connectors.json` holds `{ connectors: [{ id, type, name, ...settings }] }`, `type` being `email`, `notion`, `slack`, `discord`, `teams`, `gchat` or `webhook`; `id` is 10 hex characters.
Settings without secret: `host`, `port`, `security`, `user`, `fromEmail`, `fromName` (E-mail); `meetingsDb`, `tasksDb`, `hidden` (Notion); `method` (Webhook).
Each secret is in `MES_CLES.txt`: `CONNECTOR_<ID>_PASSWORD` (base64, `b64:` prefix), `CONNECTOR_<ID>_TOKEN` (Notion) or `CONNECTOR_<ID>_URL` (Slack, Webhook). No route ever returns one: the page gets `hasPassword`, `hasToken` or `hasUrl`.

At the first start without `connectors.json`, `NOTION_TOKEN` + `notion.json` become a Notion connector named "Notion", and `mail.json` + `SMTP_PASSWORD` an E-mail connector named "E-mail".
The old keys are removed only once the new file and keys read back as written; otherwise the file is dropped and the migration runs again at the next start.

Routes (errors are `{ error }`, a French sentence):

- `GET /api/connectors` → `{ connectors: [view] }`; a view is the settings above plus `ready` (and `tasks` for Notion: a key and a task base).
- `POST /api/connectors` `{ type, name }` → `{ connector, connectors }`.
- `GET /api/connectors/:id` → the view, plus `notion` (fields of the meetings base, as in Settings) for Notion.
- `PUT /api/connectors/:id` `{ name?, ...settings, token? | password? | url? }`: a Notion key is checked with Notion before it is saved. → `{ connector, connectors, notion? }`.
- `DELETE /api/connectors/:id` forgets the connector and its secret.
- `POST /api/connectors/:id/test`: a test e-mail to the sender, a key check for Notion, a test message for Slack, `{ event: "test" }` for a webhook.
- `GET /api/connectors/:id/databases` and `/options` (`?refresh=1`): Notion bases, and the lists offered when filing a meeting.

A note is sent with `POST /api/meeting/:id/export` (Notion), `/email`, `/send` (Slack, Webhook) or `/tasks`, each with `connector` in the body.
`reunion.json` keeps the Notion connector used in `exported.connector`; "Create the tasks" uses the one chosen in the Send menu, else that one.
The chat tools "E-mail" and "Notion: create a task" use the first E-mail connector ready and the first Notion connector with a task base.

### No reminders, scheduled tasks nor notifications (#341)

Reminders, scheduled tasks (`[[RAPPEL]]`, `[[PLANIFIER]]`, `[[CONSIGNE]]`), phone notifications (ntfy), the inbox, the Planification app and the agents that ran with nobody at the screen were removed in #341: Jarvis only answers someone at the screen, the rest belongs to another tool.
The server still strips those three tags if a model writes them (`applyMemoryTags`), so they never show. `planifications.json`, `planifications.log` and `notifications.json` left by an older version are no longer read; the ntfy keys in `MES_CLES.txt` are ignored.
Timers and pomodoros stay in the page ([public/tools-ui.js](public/tools-ui.js)), only while the window is open.

### Agents

[agents.js](agents.js) (#161), inspired by Hermes Agent: an agent is a persona (≤ 2000 characters, checked on save (`scanPrompt`): no `[[ ]]`, `<<< >>>`, hidden characters or injected orders) added after the dialog prompt, with its triggers, the tool families it may propose (`outils` = tools.json, `pc` = computer control, `mcp:<server id>`), an optional model pinned by the user from the apps' lists and a daily cap of AI calls (20 by default).
App > Agent > Skills (#308, #309): an **app** (`chain.APPS`: Dialogue, Réunion, Focus, Assistant) is a frame with its own model list; an **agent** is who answers in it; the **skills** are the casquettes it may wear.
**Jarvis** (id `jarvis`, `BUILTIN`) is the only agent shipped with the app: the default of every app, editable (name, avatar, personality, voice, pinned model), never removed. Its tools are the general settings. The former app agents (Notes, Nora, Timo, Iris) are gone, without migration. `"dialogue"`, Jarvis's former id, is still accepted wherever an agent id comes in (`agents.agentIdOf`).
Every agent has the same identity (#242): a name, an avatar (`g:<id>` from the gallery of [public/identity.js](public/identity.js), or a 96 px `data:` image), a personality and a speechSynthesis voice name. Jarvis only stores what differs from its defaults, in `agentIdentities.jarvis` of `reglages.json` (`PUT /api/agents/jarvis`, or `…/jarvis/identity`; never through `PUT /api/settings`); its name and personality go through `identityPrompt()`: at the end of the stable start of the Dialogue prompt (so the cache only changes when the user edits them), and with its name and the app in the other apps. An added agent keeps `avatar` and `voice` in `agents.json`, its persona being its personality.
**Permissions** (#309): an agent's `capabilities.tools` is capped by the general settings: `toolFamilies()` gives each family with `allowed` (`pc` only while computer control is on in Paramètres, `mcp:<id>` only while that server is enabled). A family not allowed is refused on save (create and edit), and dropped again at every run (`effectiveTools`: neither offered in the prompt nor kept in the answer), so turning something off in Paramètres takes it from every agent at once. `GET /api/agents` gives `ceiling` (the allowed families), which is also Jarvis's `capabilities.tools`.
**agentId in every AI route** (#309), Jarvis when absent, an unknown or paused agent refused: `POST /api/chat` `{ agentId }`, `POST /api/screen` `{ agentId }`, `POST /api/meeting/ask` `{ id, agentId }` and `POST /api/meeting/<id>/summary` `{ agentId }` (kept as `agentId` in `reunion.json`, so the summary written at the end of the meeting comes from the agent that answers its questions), `POST /api/focus/start` `{ agentId }` (kept with the session and its history entry, used for the steps and the review), `POST /api/assistant/chat` `{ agentId }` (and `GET /api/assistant/options?agentId=` for the skills it may wear). The server calls `agents.forApp(agentId, app)`: `{ agent: { id, name, icon, avatar, voice }, builtin, extra, strip, chain }` or `{ error }` (unknown agent, paused, daily cap). An added agent's answers carry `agent`; the Assistant's and the meeting's always do.
The home page ([public/home.js](public/home.js)) shows one card per agent, built-in and added, a pencil to change the identity and a « + Ajouter un agent » card (#243) that opens the agents form from one of `EXAMPLES` (agents meant for the local computer: active window, clipboard, Downloads folder, meetings) or a blank page.

- Triggers, always with someone at the screen: `manual` (a chip in the Dialogue bar, [public/agents-ui.js](public/agents-ui.js)), `voice` (the message starts with the keyword, matched by the server), `shortcut` (keys caught by the page while Jarvis's window is in front; Jarvis.exe's global shortcuts are not concerned). The page sends `agentId` with `/api/chat`; since #309 any enabled agent may be chosen by its id (an app's selector), whatever its triggers; the server adds the overlay to the turn's `extra` (the stable start of the prompt keeps its cache) and drops from the model's answer `[[MEMOIRE]]`, `[[OUBLIER]]`, `[[SAVOIRFAIRE]]`, the old `[[RAPPEL]]`, `[[PLANIFIER]]`, `[[CONSIGNE]]` and every `[[OUTIL]]` outside the agent's families, before anything runs.
- By name (#247): in hands-free mode and with « Appeler Jarvis par son nom » on, a sentence that opens with an agent's name (after « dis », « hey », « ok »…) goes to it ([public/wake-words.js](public/wake-words.js), routed in `app.js`): Jarvis renamed answers as « Jarvis » does, an added agent answers that request (the former app agents Nora, Timo and Notes no longer have a name to call since #309; opening an app by voice is #313) (`byName: true` with `/api/chat`: any enabled agent, whatever its triggers). « Jarvis » keeps its own matching (`WAKE_RE`), and so does « stop ». Names under 3 letters are never called; common words (`COMMON`, « Notes ») only after « dis »/« ok » or alone. `POST /api/wake-log` `{ agent, via }` writes one line in `jarvis.log` (agent and how, never what was said).
- The Assistant (#251) has its own window (`public/assistant.html`, `public/assistant-ui.js`): Ctrl + click on the sphere, its home card or its name (`POST /api/assistant/open`, Jarvis.exe then captures the last window used before Jarvis). Its draft is copied by the page or typed in the captured window through computer control: `pc-fenetre` (family `input`, hidden from the Dialogue prompt, target given by the capture and never by the model, confirmed each time through `/api/actions/confirm`, never "always allowed"), `act-window` in Actions.cs (same checks as the keyboard, line breaks typed as Shift + Enter so nothing is sent). `jarvis.log` gets one line per capture and answer (app, sizes, duration), never the title or the content; `actions.log` the typed text's length. On macOS and Linux: a full-screen capture 3 s after a click in the window (`screencapture` + `sips`, `grim`, ImageMagick `import`, `gnome-screenshot`, `spectacle`), no window text, no typing. Its answers go through the same loop as the Dialogue (`askGemini`, #302): reads, savoir-faire, casquettes, tools to confirm and clarifying questions, with `agentId: "assistant"` and `untrusted` while a window is captured (no memory or savoir-faire written, every action confirmed again, the window named on the cards); of the small actions only quick notes. Its models are the Assistant app's list (`chains.assistant`, #309; `GET /api/assistant/options` gives it with `model` = its head, `POST /api/assistant/model` puts a model at its head); the agent chosen in its window answers (`agentId`), and the casquette chosen there goes with each question. Its exchanges are saved in the Dialogue history with the agent that answered.
- Gone in #341: the triggers `schedule`, `meeting.start`, `meeting.end`, `note.saved`, the delivery (`phone`, connectors) and `POST /api/agents/:id/run`. In an `agents.json` from an older version they are dropped when it is read; an agent left with no trigger gets the button.

Routes, Jarvis's own page only: `GET`/`POST /api/agents`, `PUT`/`DELETE /api/agents/:id` (`jarvis`: identity and pinned model, never removed). `GET /api/agents` returns `{ agents, builtin: [Jarvis], all: [{ id, name, avatar, icon, voice, model, builtin, enabled }] (Jarvis first, for the selectors), apps, examples, families: [{ id, label, allowed }], ceiling, models }`. Tested in [test/agents.js](test/agents.js) and, through the server, [test/apps.js](test/apps.js).

### MCP servers (plugins)

[mcp.js](mcp.js) keeps the user's MCP servers in `mcp.json` (see the data table): a `stdio` server is a command with its arguments, an `http` one a streamable HTTP address.
Env values and header values are in `MES_CLES.txt` as `CONNECTOR_<ID>_ENV_<NAME>` / `CONNECTOR_<ID>_HEADER_<NAME>` (`b64:` prefix); no route returns them, the page gets `{ name, saved }`.
`id` is 10 hex characters, like the connectors.

- The tools listed by **Test** (`tools/list`, slimmed to name, description and parameters) are cached in `mcp.json` and added to the system prompt by `tools.promptSection()`, as `mcp-<server slug>-<tool slug>`, for enabled servers only.
- The model proposes a call with the usual `[[OUTIL: mcp-… | {…}]]`; the page shows the same card as the other tools (`tools-ui.js`), and only **Confirm** calls `POST /api/tools/run` → `mcp.call()` (`tools/call`).
- The result (up to 20,000 characters) is kept 10 minutes and fed back in the system prompt between `<<<DONNEES_NON_FIABLES>>>` and `<<<FIN>>>`, like the local reading tools; the page then asks Jarvis to answer with it.
  While a result is in context, every proposal is flagged `untrusted` (always confirmed again, never "always allowed") and `[[MEMOIRE]]` / `[[OUBLIER]]` are dropped.
- A stdio server is started at the first call (or **Test**), kept running, stopped after 10 minutes without a call, when its settings change, and when Jarvis exits (`exit`, `SIGINT`, `SIGTERM`; on Windows the process tree with `taskkill /T`). On Windows the command goes through the shell, so `npx` and other `.cmd` scripts start.
- Not supported: OAuth sign-in, the older SSE transport, resources, prompts, sampling (the server's own requests are refused, except `ping`).

Routes, only from Jarvis's own page (exact `Origin` and `X-Jarvis: 1`, since a server is a command run on the computer); errors are `{ error }`:

- `GET /api/mcp` → `{ servers: [view] }`; `POST /api/mcp` `{ name, transport, command, args, env: [{ name, value }], url, headers: [{ name, value }] }`.
- `PUT /api/mcp/:id` (same fields, plus `enabled`; an empty `value` keeps the saved one, a name left out is removed), `DELETE /api/mcp/:id`, `POST /api/mcp/:id/test`.
- `POST /api/mcp/connect` `{ service }` (or `{ id }` to connect again) → `{ state, url }`: the page opens `url`, then asks `GET /api/mcp/connect/:state` → `{ status: "waiting" | "done" | "error", error, id }`. Tested with a fake service in [test/mcp-oauth.js](test/mcp-oauth.js).
- `GET /api/mcp/import` → `{ sources: [{ id, label, files, error, servers: [{ key, name, transport, command, args, url, env: [names], headers: [names], unsupported, disabled, already }] }] }`; `POST /api/mcp/import` `{ keys }` reads the files again and imports the ticked servers with their values.

Where [mcp-import.js](mcp-import.js) looks (read only):

| App | File |
|---|---|
| Claude Desktop | `%APPDATA%\Claude\claude_desktop_config.json` (and the Microsoft Store package folder), `~/Library/Application Support/Claude/…` on macOS, `~/.config/Claude/…` on Linux: `mcpServers` |
| Claude Code | `~/.claude.json` (`mcpServers`, and `projects.<path>.mcpServers`), and the `.mcp.json` of each of those projects; `${VAR}` / `${VAR:-default}` are expanded from the environment |
| ChatGPT desktop | It shares the Codex configuration ([OpenAI docs](https://learn.chatgpt.com/docs/extend/mcp)): `$CODEX_HOME/config.toml` or `~/.codex/config.toml`, `[mcp_servers.<name>]` (`command`, `args`, `env`, `env_vars`, `url`, `http_headers`, `env_http_headers`, `bearer_token_env_var`, `enabled`) |
| Mistral Vibe | `$VIBE_HOME/config.toml` or `~/.vibe/config.toml` ([Mistral docs](https://docs.mistral.ai/vibe/code/cli/mcp-servers)): `[[mcp_servers]]` (`name`, `transport`, `command`, `args`, `env`, `url`, `headers`, `api_key_env`…; `auth.type = "oauth"` is shown as unsupported). The project `.vibe/config.toml` is not read |

The test, [test/mcp.js](test/mcp.js), runs a fake stdio server ([test/fixtures/fake-mcp.js](test/fixtures/fake-mcp.js)) and a local HTTP one.

### Transcription engines

Every engine returns the same segments (`speaker`, `start_time`, `end_time`, `text`), so notes and summaries never depend on it.
Errors are `{ error, code }`: `error` is one of the fixed French sentences of `MSG` in `stt.js` (translated by the page like any interface text) and `code` its stable key; the technical detail goes to the server log only.
Gemini hears both tracks of a chunk at once and tells the voices apart. The other engines transcribe each track on its own:
the mic is "Moi", the PC sound "Les autres", and a mic segment that repeats the PC track at the same moment is dropped as echo.
`POST /api/local-engine/install` downloads the local engine.

The local engine downloads the official whisper.cpp build for Windows x64 or Linux x64/arm64. whisper.cpp ships none for macOS:
the manual workflow [whisper-macos.yml](.github/workflows/whisper-macos.yml) builds `whisper-server` into the `whisper-<version>` release, and Homebrew's `whisper-cpp` is used until its SHA-256 are in `stt.js`.
It then downloads a multilingual model chosen by the user (82 MB to 574 MB). Both are checked against the SHA-256 written in `stt.js`, and `whisper-server`
runs on `127.0.0.1` only while it is used. To move to a newer whisper.cpp, change `WHISPER.version` and the sums of the same files.

## Run from source

You need Windows 10 or 11, macOS or Linux, Chrome and [Node.js](https://nodejs.org) 18 or later.

```powershell
git clone https://github.com/jarvis-la-suite/jarvis.git
cd jarvis
npm start
```

Open <http://localhost:47821> in Chrome. If the installed Jarvis is running, quit it first (tray icon > Quitter Jarvis): both use the same port.
Jarvis asks for a Gemini key on first launch, or copy `MES_CLES.example.txt` to `MES_CLES.txt` and fill it in.

```powershell
npm run check             # syntax check of every JavaScript file
npm run build:installer   # builds dist\Jarvis-Setup.exe with the C# compiler that ships with Windows
```

```sh
sh installer/build-macos.sh      # on a Mac: dist/Jarvis-macOS.dmg
sh installer/build-deb.sh x64    # on Linux, needs dpkg-deb: dist/Jarvis-Linux-x64.deb (or arm64)
```

Every installer ships the Node.js pinned in `installer/node-runtime.txt` and checks each download against its SHA-256.
To move to a newer Node.js, change the version there and paste the matching lines of `https://nodejs.org/dist/<version>/SHASUMS256.txt`.

### macOS and Linux

`sh start.sh` (or double-click `start.command` on a Mac) runs the server from the folder and opens the Jarvis window in Chrome.
`sh install.sh` installs it for the current user (with its own Node.js when the computer has none, see [installer/fetch-node.sh](installer/fetch-node.sh));
[jarvis.sh](jarvis.sh) is the launcher it installs (start, `--background`, `--toggle`, `--stop`). `Jarvis.app` and the `.deb` packages run the same `jarvis.sh`.
Meetings are recorded by [recorder.js](recorder.js) (on a Mac from source, build its helper first: `sh installer/macos/build-audio.sh jarvis-audio`).
There is no tray program there yet, so whatever else `Jarvis.exe` does (global hotkey, typing dictation, screenshots,
floating sphere, focus blocking) is Windows-only; the server answers with a clear message when one of those is asked for.
CI installs, starts and stops Jarvis on Ubuntu and macOS (from the zip, without Node.js, from the `.dmg` and from the `.deb`), and installs `Jarvis-Setup.exe` silently on Windows.

Never commit `MES_CLES.txt` or anything from your data folder.

## Releases

Push a tag such as `v1.16.0`: the Release workflow builds `Jarvis-Setup.exe`, `Jarvis-macOS.dmg`, `Jarvis-Linux-x64.deb` and `Jarvis-Linux-arm64.deb` and attaches them to a GitHub release.
The README's download buttons always point to the latest one (the file names never change). Bump the version in `package.json`, `server.js` and `installer/Setup.cs` first.

Usually, run **Actions > Release dev to main** (type `release`): it bumps the version, runs the CI on the version branch and on `dev`, merges `dev` into `main`, tags it and waits for the installers.
A release asks GitHub for **one** macOS machine (#487): the CI of `dev`, just before the merge into `main`. The CI of the version branch, of its pull request, of `dev` → `main` and of `main` skips the `macos` and `watch-macos` jobs (same files). The `reuse-dmg` job of `release.yml` ([reuse-dmg.js](.github/scripts/reuse-dmg.js)) then publishes the `Jarvis-macOS.dmg` that CI built, opened and started, if its `macos` job succeeded on the same git tree (push or manual runs, artifact kept 14 days). Otherwise, or when an Apple certificate is configured, the release builds it on a Mac itself. A tag pushed by hand works the same way.
When GitHub has no macOS machine (the `watch-macos` job of `ci.yml` cancels the run once macOS has waited 8 minutes and the other jobs are done; otherwise GitHub cancels the job after 15 minutes, with no runner and no step), the **test** CI goes on without macOS and the run shows a warning; a real macOS failure, any other failure, or a run cancelled by hand still stops the release (`.github/scripts/ci-verdict.js`, tested by `test/ci-verdict.js`).
The **release build** (`release.yml`) publishes Windows and Linux without waiting for macOS (`.github/scripts/publish-release.sh`). Without a `.dmg` from the CI, the release first holds the `.dmg` of the previous one, with its version in the asset label, so `releases/latest/download/Jarvis-macOS.dmg` always works and `updater.js` offers a Mac only the version it can really install. The `publish-macos` job then replaces it. If macOS had no machine, open that Release run and click **Re-run failed jobs**, without starting "Release dev to main" again (the tag is already there).

## Code style

- Code, names and comments are in English. User-facing text and AI prompts stay in French.
- Interface text is translated by its exact French wording: English in `public/i18n.js`, other languages in `public/i18n-<code>.js` (a missing string shows in English). When you add or change a French string, add it to each of these files. Engine languages are listed in `languages.js`.
- **Every new visible feature adds or replaces a tip** in `public/tips.js`, with a new stable `id` (votes are stored by id: never reuse one) and its translations. Replace a tip that became wrong or redundant rather than only adding. Votes (👍/👎) live in the browser's `localStorage` (`jarvis.tipsVotes`) and are never sent anywhere.
- Comments are rare. A clear name beats a comment.
- Comment only a non-obvious *why*: an external constraint, a workaround, a trap, a required order.
  - Good: `// Chrome drops queued utterances it holds no reference to.`
  - Bad: `// Check if the key is valid` (restates the code)
- One line, plain English, present tense; three lines at most.
- No section banners, no history ("now", "used to"), no issue numbers, no emojis.

## Commits

`type(scope): summary`, imperative, lowercase, 72 characters at most, for example
`fix(server): accept dotted gemini keys`. The body, if any, explains why in short prose.

## Pull requests

Describe the problem, its cause and the fix in one or two paragraphs, then tick the checks you actually ran.
Screenshots in the README use fictional data only: never capture your own conversations, notes or calendar.
