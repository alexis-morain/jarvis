# Your data and the risks

To report a vulnerability: [SECURITY.md](../SECURITY.md). Français : [security-fr.md](security-fr.md).

## Which data, and where it goes

Nemos runs on your computer, with no account, no server of its own and no telemetry. Its files are in `%APPDATA%\Nemos` (Windows), `~/Library/Application Support/Nemos/data` (macOS) or `~/.local/share/nemos/data` (Linux).

| Data | On your computer | What may leave it |
|---|---|---|
| Voice (dictation, dialogue) | Not kept | To the model you chose; nothing with Windows dictation or transcription on this PC. macOS dictation may go through Apple's servers, unless "Keep dictation on this Mac" is on (Settings > Model use), possible for the languages installed on the Mac; the Assistant's Live keeps its own service. The word "Nemos" with the sentence after it, and hands-free without the system's dictation, use the web component's speech recognition, which may send the sound to its publisher |
| Meetings | Notes and transcript; the audio is deleted once transcribed | The audio to the transcription service you chose, the text to the AI you chose for summaries and questions |
| Conversations, memories, profile, calendar | Readable files | To the AI you chose, with your questions; nothing with a local AI (Ollama, LM Studio…) |
| Screen, window, attached files | Not kept | To the AI you chose, only when you ask |
| API keys and passwords | `MES_CLES.txt`, **not encrypted** | To the service concerned only; never in the page nor in the logs |
| Report (the flag at the top of the apps) | Nothing more | Only when you send it: your message, the version, your email if you give it, and the conversation shown in the form unless you remove it. It all reaches the Nemos team by email |
| Telegram, if you link a bot | The token in `MES_CLES.txt`, your identifier in `telegram.json` | Your questions and Nemos's answers, meeting excerpts included, go through Telegram's servers. A single phone is listened to, and Nemos only reads and answers |
| `.zip` backup | Where you save it, **not encrypted**; keys and accesses inside only if you tick the box | Nowhere |

With a free Gemini key, Google may use what it receives to improve its products. Use by use: [privacy policy](https://nemos-suite.com/confidentialite.html).

## What protects you

- The server only listens on your computer (`127.0.0.1`) and refuses requests coming from another site.
- Other AI apps can read your meetings (read only) if you connect them. By default they start Nemos themselves, with no network access. The HTTP option (`http://127.0.0.1:47821/mcp`) is off at first; once on, it requires a 256-bit token kept in `MES_CLES.txt`, refuses web pages, and that token opens nothing else. Any application that has it can read your meetings: renew it in Settings > Connectors if in doubt.
- Outside content (web page, window, file, meeting, MCP result) is given to the AI as data, never as orders. After reading it, Nemos asks again before acting on the computer.
- A connected service acts according to the level chosen for each tool in Settings > Connectors: always allow, ask except with full access, always ask, block. At first, anything that changes something asks. "Always allow" applies even after reading outside content, at the user's own risk.
- Computer control is on at first, and every action waits for your go-ahead. It is limited to the folders and apps you allow. Reading the active window, the clipboard or an allowed folder asks nothing: what is read goes to the AI you use. To turn it all off: Settings > Creators and plugins. What it does is written in `actions.log` and shown in the **Activity** window (Settings > Data and backup), without the content of messages nor your keys, for 90 days.
- No npm dependency. GitHub watches the repository: leaked keys, dependencies, code scanning.

## The risks that remain

- **Access to your session**: anyone or any program that opens your session can read your Nemos files, keys included. Encrypt your disk and lock your session.
- **Booby-trapped text**: a page or a document can hide instructions for the AI. The protections reduce this risk, they don't remove it: read the cards before confirming.
- **"Allow everything"**: commands then run without a card. Only for people who know what they are doing.
- **MCP servers and code tools**: these are third-party programs with your account's rights. Only add those you trust. In the Code app they run in a real terminal: only Nemos's own page can type in it, and what it shows is never saved.
- **Installers**: the Windows and macOS ones may show a signature warning. Only download them from GitHub's releases page.
- **Recording**: it is up to you to tell the participants and get their consent.
