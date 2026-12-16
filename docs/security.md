# Your data and the risks

To report a vulnerability: [SECURITY.md](../SECURITY.md). Français : [security-fr.md](security-fr.md).

## Which data, and where it goes

Jarvis runs on your computer, with no account, no server of its own and no telemetry. Its files are in `%APPDATA%\Jarvis` (Windows), `~/Library/Application Support/Jarvis/data` (macOS) or `~/.local/share/jarvis/data` (Linux).

| Data | On your computer | What may leave it |
|---|---|---|
| Voice (dictation, dialogue) | Not kept | To Chrome's speech recognition (Google) or the service you chose; nothing with transcription on this PC. Hands-free always goes through Chrome |
| Meetings | Notes and transcript; the audio is deleted once transcribed | The audio to the transcription service you chose, the text to the AI you chose for summaries and questions |
| Conversations, memories, profile, calendar | Readable files | To the AI you chose, with your questions; nothing with a local AI (Ollama, LM Studio…) |
| Screen, window, attached files | Not kept | To the AI you chose, only when you ask |
| API keys and passwords | `MES_CLES.txt`, **not encrypted** | To the service concerned only; never in the page nor in the logs |
| `.zip` backup | Where you save it, **not encrypted**; keys and accesses inside only if you tick the box | Nowhere |

With a free Gemini key, Google may use what it receives to improve its products. Use by use: [privacy policy](https://jarvis-la-suite.github.io/jarvis/confidentialite.html).

## What protects you

- The server only listens on your computer (`127.0.0.1`) and refuses requests coming from another site.
- Outside content (web page, window, file, meeting, MCP result) is given to the AI as data, never as orders. After reading it, Jarvis asks again before acting on the computer.
- Computer control is off at first, then limited to the folders and apps you allow. What it does is written in `actions.log` and shown in the **Activity** window of the home page, without the content of messages nor your keys, for 90 days.
- No npm dependency. GitHub watches the repository: leaked keys, dependencies, code scanning.

## The risks that remain

- **Access to your session**: anyone or any program that opens your session can read your Jarvis files, keys included. Encrypt your disk and lock your session.
- **Booby-trapped text**: a page or a document can hide instructions for the AI. The protections reduce this risk, they don't remove it: read the cards before confirming.
- **"Allow everything"**: commands then run without a card. Only for people who know what they are doing.
- **MCP servers and coding harnesses**: these are third-party programs with your account's rights. Only add those you trust. In the Code app they run in a real terminal: only Jarvis's own page can type in it, and what it shows is never saved.
- **Installers**: the Windows and macOS ones may show a signature warning. Only download them from GitHub's releases page.
- **Recording**: it is up to you to tell the participants and get their consent.
