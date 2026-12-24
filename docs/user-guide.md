# Nemos user guide

A free personal voice assistant: your chosen transcription engine handles the voice, Gemini does the thinking (free Google AI Studio key) or the AI of your choice, on your computer, hosted in France or elsewhere.
Your notes and settings are saved on your computer; what goes online, and where, is detailed in [Where your data goes](#where-your-data-goes).

> Nemos speaks English, French, Spanish, Portuguese, Russian, Mandarin Chinese, Japanese, Hindi, Bengali and Arabic: choose in Settings > General (« Langue » on a fresh install). The Windows installer speaks French on a French Windows and English everywhere else.

[Lire en français](user-guide-fr.md)

## Install Nemos
Nemos brings everything it needs: there is nothing else to install by hand.
For voice it uses the dictation engine you chose (your system, or the AI service) link.

**Windows**
1. Download **[`Nemos-Desktop-Setup.exe`](https://github.com/nemos-suite/nemos-desktop/releases/latest/download/Nemos-Desktop-Setup.exe)**, then double-click it.
   - If Windows says "Windows protected your PC": **More info** > **Run anyway**.
   - If your antivirus (Avast…) complains: the program is home-made and not signed. Allow it.
   - If the installer says "Access denied" or your antivirus scans or quarantines Nemos (Avast: CyberCapture, `IDP.ALEXA.54`): it's a false positive. The install has usually worked; wait for the scan to end (a minute or two), then open Nemos from the Start menu. If it was quarantined, restore it from the antivirus, add an exception for `%LOCALAPPDATA%\Nemos`, then run `Nemos-Desktop-Setup.exe` again.
2. Click **Install**. Nemos installs for you only, without administrator rights.
3. Nemos appears on the **desktop** and in the **Start menu**.

**Mac** (macOS 12 or later, Apple silicon or Intel): see [macOS and Linux](#macos-and-linux).
**Linux**: see [macOS and Linux](#macos-and-linux).

**Check the download**: every release publishes a [`SHA256SUMS.txt`](https://github.com/nemos-suite/nemos-desktop/releases/latest/download/SHA256SUMS.txt) file with the SHA-256 of each installer. Compare it with the one of your file: Windows, `certutil -hashfile Nemos-Desktop-Setup.exe SHA256`; Mac and Linux, `shasum -a 256 Nemos-Desktop-Setup.exe`. If they differ, the download is incomplete or corrupted: download again.

## First launch
Open **Nemos**: a Nemos window opens with a short guide in up to nine steps (without a live model, or without another AI tool on your computer, that step is left out). On first launch it only closes at the last step; **Later** skips the ones you want.
1. **Welcome**: Nemos picks your computer's language; change it here if needed. Its screens, voice, answers and notes follow.
2. **Your other AI tools**: Nemos lists those on your computer (Claude Code, OpenCode, Vibe, Antigravity, Codex, Hermes Agent, OpenClaw, Goose, Cline). **Read their skills, without changing anything**: it uses them where they are. **Gather everything in one folder**: it copies the folder of Claude Code, OpenCode, Vibe and Antigravity, checks the copy and sets these tools to use it; the original is archived. **I already have a shared folder**: show it, nothing is copied. Their AI connections, agents, skills and connectors are listed below: tick to import, untick to remove. All of it is in **Settings > App settings > Code**.
3. **LLM**: the model that answers you and summarizes your meetings. Without one, Nemos shows "No model available" and the list of providers: pick one and paste its key (Google AI Studio is free: https://aistudio.google.com/apikey), or connect a Claude or ChatGPT subscription already signed in on your computer.
4. **Transcription** then **Text to speech**: the models that transcribe your voice and your meetings, then those that talk to you. On Windows and macOS, the **Dictate with the Windows/macOS tool** switch sends dictation, Dialogue and the Assistant through the system's speech recognition: free and offline. It is greyed out when the language isn't installed (a link opens the settings) and missing on Linux.
5. **Live**: the model that writes while people talk, without waiting for the end, for your meetings and the Assistant. Without an online service, **Whisper (install locally)** works too: the text is read again about every second, and nothing leaves your computer.
6. **Calendar**: link your calendar (Google, Outlook, Yahoo, iCloud, Nextcloud or another) to see your appointments when Nemos opens. **Continue without a calendar** skips the step: you can link it later from Meetings.
7. **Permissions**: turn on the **Microphone**; speak, the bar moves and Nemos says it hears you. If access is denied, the guide says where to turn it back on. **Computer access** is on at first: Nemos can open your apps and files or fill in a field. Turn it off if you don't want it, or choose what it may do without asking you ("Ask every time" at first).
8. **Shortcuts**: the four keyboard shortcuts, each with what it does, an example and a key test. **Change the keys** picks other ones.

In each list, Nemos tries the models in order: if the first one is down or has hit its limit, it moves on to the next by itself. **+ Add another model** adds one, **Add an AI** opens the list of providers. **Later** skips a step with no model: you'll find it in **Settings > Usage des modèles** (Model use).

Then click **Let's go!**. You can replay the guide from **Settings > General > Replay the getting-started guide**.

Just after, a **mini-tutorial** in 6 steps lights up the real parts of the window (appointments, New note, left-hand bar, Dialogue, Focus, gear), with a card placed next to each. Click the part shown, or **Next**. Use **Next** or the right and left arrow keys to move, **Skip** or Esc to close it. Replay it from **Settings > General > Replay the mini-tutorial**.
If your system asks for access to the microphone, accept.

## Everyday use
Nemos starts with Windows and waits quietly (icon next to the clock).

| To… | Do… |
|---|---|
| Talk to Nemos | **Hold Ctrl + Space**, speak, then let go: Nemos opens Dialog, listens, and answers when you let go. |
| Hands-free dictation | **Hold Ctrl and press Windows twice**, in another app or in Nemos: the text is written phrase by phrase into the field you are in (app, open note, Focus, Dialog…), until you press Ctrl + Windows again. It never opens Dialog. You can type or correct while it listens: only a new Ctrl + Windows press stops it. While it is on, the small sphere turns green with a pulsing ring. |
| Talk to Nemos hands-free | **Hold Ctrl and press Space twice**, from any window, or say "Nemos" if you turned that on: Dialog opens and Nemos keeps listening. |
| Turn off hands-free mode | **Ctrl + Space** (a single press). |
| Turn off hands-free dictation | **Ctrl + Windows** (a single press). |
| Start over | Say **"nouvelle session"** (new session), or click **+ Nouvelle session**. |
| Interrupt Nemos | Click the sphere while it speaks (or hold Ctrl + Space to answer it). |
| See a past conversation | In Dialogue, the **left-hand bar** keeps your sessions, grouped by agent: click one. “Search the text, sort by tag”, at the bottom, opens the full history. |
| Fix your last question | Under the question: **Edit** puts it back in the text bar (the old one is removed when you send), **Cancel this exchange** removes it with its answer. An action already done is not undone, and Nemos reminds you. |
| Get another answer | Under the last answer: **Redo**, or **Redo with…** to choose another model. |
| Understand a bad answer | Under the answer, **What was sent**: the model, your profile, the memories, meetings and results the AI had in front of it, with their size, and the tokens sent, read from cache and received (when the service counts them). Kept in memory only, for the last 30 answers, keys masked. |
| Type while Nemos talks or thinks | If it talks, your message cuts its voice and goes. If it thinks, your text stays in the bar. After an error, **Try again** asks the question again. A draft survives a page reload. |
| Change the key or the voice | **Settings** button (gear) at the top right. |
| Dictate into another app (Notion, e-mail…) | Click in the app, **hold Ctrl + Windows**, speak, let go: the text is typed where your cursor is. Alternatively, **hold Ctrl and press Windows twice** to dictate continuously. |
| Dictate inside Nemos | **Hold Ctrl + Windows** in a Nemos field (Focus, Assistant, the Dialog bar…): the text is written there when you let go, without being sent. In Notes or Réunion, with a note open, it is inserted where the cursor is (or over the selected text). With no field to write in, Nemos says so and does nothing. |
| Stop Nemos talking or thinking | **Pause** button in the text bar (or click the sphere). |
| Answer length, AI model | **Sliders** button in the text bar. |

**Personalise Nemos** (gear button at the top right, **Réglages**):
- **Ton profil** (Your profile): who you are (first name, job, projects, family, habits…).
  - **Source du profil** (Profile source): instead of retyping your profile, point to a `.md`/`.txt` file on your computer or a web address (raw GitHub file, Gist, public page). Nemos re-reads it (the file on every question, the page every 15 minutes, keeping the last version if it stops answering), caps it at 20,000 characters and adds it to your text. **Tester / Actualiser** (Test / Refresh) shows a preview, the size and the read time, or the error. Its content is sent to the AI with each question.
- **Tes préférences** (Your preferences): how it should answer you.
- **Intelligence artificielle** (Artificial intelligence): one card per account, with its state (Available, Paid, Paused until…), today's usage and the lists it serves. **Change the key** and **Remove** are on the card; **Add an AI** adds one; **Set limits** caps the requests per day (reset at midnight; empty = no limit). The Windows (or macOS) card shows what the system already does: speech recognition for dictation, and its voice.
- **Usage des modèles** (Model use): one tab per kind of AI, **LLM**, **Transcription** (with the system dictation switch), **Text to speech** (with **Hear the voice**) and **Live**. Drag the rows (or use the arrow keys) to sort a list; **Add an AI** leads to **Artificial intelligence**. Nemos moves on to the next model when one is overloaded, out of quota, too slow or at its limit. Each answer shows, in small print below it, the AI and model that wrote it.
- **App settings**: Meeting (consent message, sending, spoken language, live, transcript clean-up), Chat (Nemos's instructions), Code (code tools), Focus (durations and distractions), Assistant (live) and Dictation (clean-up). At the bottom of each app, **Inspired by** names the projects that inspired it.
  - **To talk to you**: Nemos reads its answers with the first model of the list (Gemini, Mistral, an OpenAI-compatible service or the system voice). If that model doesn't answer, it moves to the next one; if none answers, it goes back to the system voice, without cutting the answer. **Hear the voice** reads a test sentence with the chosen list.
  - **Live > The Assistant**: on, your words are written in the Assistant while you speak (click the microphone); the question goes after a short pause, or on the second click. A failure keeps the text in the box, to send or correct. Off, the Assistant listens as before.
- **Connectors** (Réglages > Connecteurs): where Nemos can send your notes. Four types: **E-mail**, **Notion**, **Slack** and **Webhook** (n8n, Make, Zapier…). You can add several of the same type, each with its own name (for example "Notion · Club A" and "Notion · Club B", "Slack · #management"): they are what a note's **Envoyer vers** (Send to) button offers.
  - At the top, the list of your connectors (**Aucun connecteur**, No connector, until you add one). Click a row to open all its settings at once; the small pencil that appears to the right of the name when you hover it renames the connector. Below, **Ajouter un connecteur** (Add a connector): the available types as cards, each with a **Connecter** (Connect) button. The layout is the same on wide and narrow screens. In a connector's settings: **Débrancher** (Disconnect), and depending on the type:
  - **E-mail**: your mailbox's outgoing server. Pick your provider in the list to prefill, enter your address and password, then **Envoyer un test** (Send a test). **Gmail** needs an "app password" (myaccount.google.com/apppasswords, with 2-step verification on), not your usual password. If your antivirus scans e-mails (Avast, AVG…), keep **STARTTLS, port 587**.
  - **Notion** (one key per connector, so two organisations can use two workspaces):
    1. At notion.so/profile/integrations, create an internal integration called "Nemos" and copy its Secret (`ntn_…`).
    2. Paste it into Nemos and click **Brancher** (Connect).
    3. In Notion, on the page that holds your databases: ⋯ > Connections > add "Nemos".
    4. In Nemos, pick your meetings database and your tasks database (optional), then tick the fields to offer when sending (Nemos reads them from your database: client, project, meeting type…).
  - **Slack**: the channel's incoming webhook address (`https://hooks.slack.com/…`), then **Envoyer un test**.
  - **Webhook**: the address (https, or a local address), the POST or GET method, then **Envoyer un test**. Nemos sends it the title, date, participants, enhanced notes, your notes and the transcript.
  - Keys, passwords and addresses stay in `MES_CLES.txt`: the page never sees them again.
- **Démarrage** (Startup): start Nemos with Windows.
- **Answer length** (Court, Normal, Détaillé: short, normal, detailed) is set below the text bar (sliders button). You can also say "fais plus court" (shorter) or "développe" (go deeper).
- **Ce que Nemos a retenu** (What Nemos remembers): when you tell it something important, it remembers on its own (a small "Retenu : …" message shows up). "Retiens que…" (remember that…) and "note que…" (note that…) do the same thing: it keeps it at once. "Oublie que…" (forget that…) removes it (it asks which one when unsure).
  - Memories are sorted by **category** (identity, family and friends, work, projects, tastes). You can change the category, **pin** a memory (never archived to make room), **archive** it, put it back or delete it for good.
  - The memory has a fixed size. When it is full, Nemos shows on a card what it would archive. A memory that was replaced, forgotten or is out of date is archived, not erased.
  - A **temporary** fact ("I'm on leave until January 3") is archived by itself after its date. Once a month, Nemos suggests a **clean-up**: duplicates to merge, outdated memories to archive (can be turned off).
  - A memory can serve **every agent or only one**. Tell an agent "remember that…": a card asks for whom.
  - **Correcting a skill**: if Nemos was following a skill or a know-how and you tell it that it is wrong, it suggests correcting its text, with before and after on the card. **Previous version**, in the list of skills or know-how, goes back to the text as it was (and the other way round).
  - After reading a meeting, a web page, your window or an MCP server, nothing is remembered without a card that names the source.

This information is saved on your PC (`%APPDATA%\Nemos`), but it is sent to the chosen AI (Gemini by default) with each question so it can use it (see [Where your data goes](#where-your-data-goes)).

**The small sphere**: when you close the window, a small sphere appears at the bottom right of the screen, always on top of your windows (except over a full-screen video, game or presentation).
- Click it to reopen Nemos, drag it to move it (its position is remembered).
- Right-click: hide it, or quit Nemos. To show it again: right-click the Nemos icon next to the clock > **Afficher la petite sphère** (Show the small sphere).

**The sphere near the cursor**: while you dictate into another app (holding Ctrl + Windows, or continuous dictation), a small sphere follows the text cursor. It reacts to your voice, turns while the text is being transcribed, and disappears as soon as the text is written. It never takes the focus: you keep typing in your app. If the app does not say where its cursor is, the sphere stays near the mouse. If dictation fails, it shows a short message: click it to open the AI settings. To turn it off: right-click the Nemos icon next to the clock > **Sphère près du curseur pendant la dictée** (Sphere near the cursor while dictating).

**The left-hand bar** (open at first; the cross closes it, the button at the top left opens it again) has two tabs:
- **Agents**: each agent runs a project, with its instructions, its folder and its sessions. The **+** opens a dialogue, a meeting or a code session with it; the pencil opens its page. Under the agents, **Artifacts** lists the mockups pinned in Chat and the artifacts imported from Claude. At the bottom, **Memory**, **Connectors** and **Skills** lead to the settings, and **Design** opens your style guide.
- The **sessions of the open app** (meetings, dialogues, code or focus), grouped by agent, latest first. In Code, they are also grouped by folder.

**Design** (left-hand bar, Agents tab, at the bottom): the style Nemos follows in its documents and mockups. At first, only your **colours** (named, with a colour picker) and your **text styles** (Title, Heading 1 to 5, Subtitle, Text…). **+ Add an element** offers the rest: logo (500 KB at most), tone, rounded corners, shadow, border, button, navigation, section, badge, card, highlight block, banner, table, form, or an HTML component to import. Each change is saved at once.

**Mock-ups**: ask the Dialogue for the mock-up of a screen or a small tool. It shows under the answer and you can click in it. **Enlarge** opens it in the right panel, **Keep as an artifact** files it under the agents. If Nemos read outside content (a web page, an e-mail…) before writing it, it stays still until you click **Start the mock-up**.

**Context of a code session** (the **Contexte** button above the terminal): a panel on the right shows what the session's coding tool follows, and what it produced.
- **Instructions**: the `CLAUDE.md`, `AGENTS.md`, `GEMINI.md`… files the tool reads for this folder. Click for the full text (files imported with `@` are not followed).
- **Memory**: what Claude Code noted about the project. Not available for the other tools.
- **Connectors**: the MCP servers written in the configuration files, name and type only. Nemos does not know whether they are connected.
- **Created files**: the files that appeared in the folder since the session started (in a git repository, those it neither tracks nor ignores yet). Images have a thumbnail; an HTML page has a preview without scripts and opens in your browser; programs and scripts are never run, only their folder opens.

Instructions and memory entries can be edited in the panel; a memory entry can also be deleted, with its line in `MEMORY.md`. Nemos keeps the previous version in `instructions-anciennes` (data folder, last 100) and writes nothing if the file changed since you opened it. Unsaved text comes back when you reopen the item, until Nemos is reloaded.

The lists are read when the panel opens, when a turn ends and with the refresh button.

**Calendar** (its appointments show in the Meetings app):
- Link one or more calendars from **My calendars**, in Meetings, or **Settings > Calendar**. Nemos reads them and never changes them.
  - **Google** and **Outlook**: paste your calendar's private link (Google Calendar > Settings > your calendar > "Integrate calendar" > secret address in iCal format; Outlook > shared calendars > "Publish a calendar" > ICS link). Do not share this link.
  - **Yahoo**, **iCloud**, **Nextcloud** and other CalDAV servers: your login and an **app password**, created in your account's security page. It is not your account password, and it stays on your computer.
- When an appointment starts, a notification appears next to the clock and a banner shows up in Nemos.
- You can ask Nemos "qu'est-ce que j'ai demain ?" (what do I have tomorrow?): it knows your appointments for the next 7 days (they are sent to the chosen AI with your questions).

**Réunions tab** (Meetings, the first tab at the top, open at launch): meeting notes.
- **+ Nouvelle note** (New note): opens a note and starts recording. Nemos records two separate tracks: your microphone (you) and your PC's sound (the other people in the call). Remember to tell them.
- Today's and tomorrow's appointments appear at the top: **Démarrer** (Start, for an appointment in progress or starting within 15 minutes) opens the note and records; **Préparer** (Prepare) opens the note without recording. The "your appointment is starting" banner also offers **Prendre des notes** (Take notes).
- In a note linked to an appointment with a video call, **Rejoindre la visio** (Join the call) appears above the text bar until the meeting is over.
- Notes are written in markdown, formatted as you type: `# ` heading, `## ` subheading, `- ` list, `1. ` numbered list, `> ` quote, `**bold**`, `*italic*`, `` `code` ``. Tab / Shift+Tab to indent a list item. Everything is saved automatically.
- At the bottom: the recording pill (the dots move with the sound; the arrow shows the levels of "Toi" (you) and "Les autres" (the others); the square stops; the microphone restarts), and **Pose une question sur cette réunion…** (Ask a question about this meeting: the chosen AI answers from your notes).
- On Windows, recording is done by Nemos.exe (icon next to the clock), even when the window is closed: the small sphere spins while it records. On a Mac or Linux, the Nemos engine records (see [macOS and Linux](#macos-and-linux)).
- **Live transcript**: each minute of audio is transcribed by the chosen engine (Gemini by default, your computer or an online service), telling apart "Moi" (your microphone) and the others. Gemini also tells each voice apart ("Interlocuteur 1", "Interlocuteur 2"…). The text appears 15 to 30 seconds after it was said (about a minute on a Mac or Linux), in the pill's panel (click the arrow). Consecutive chunks from the same person are grouped in one bubble. The audio of each minute is deleted as soon as it is transcribed: only the text remains. If Gemini's free limit is reached, the audio is kept and transcription resumes on its own later.
- **Live**: with **Settings > App settings > Meeting > Live for my meetings** on (or the **Show live text** button at the top of the transcript panel), the text is written while people talk, by the first model of the Live list (Gemini, OpenAI, Mistral, or Whisper on your computer); if it fails, Nemos moves to the next one. With no Live model available, the audio is cut into chunks of 5 to 10 seconds (10 seconds on a Mac or Linux): the text follows the conversation more closely. It makes more calls to the AI: if the AI can't keep up (too many chunks waiting, AI overloaded or limit reached), Nemos goes back to the usual chunks by itself for the rest of the recording, and says so under the transcript. The choice is kept for the next meetings and also applies right away to the recording in progress.
- **Meeting language**: Nemos recognises the spoken language in each chunk, whatever the language of its interface (a meeting in English stays in English). For quiet or noisy passages, it uses the language that dominates the meeting. If detection gets it wrong, choose the language in **Settings > App settings > Meeting > Language spoken in meetings**. The enhanced notes stay in Nemos's language.
- **If transcription gets stuck** (free limit or credit used up, wrong key, engine down): an orange banner appears at the top, in Dialogue and in Réunion, with the reason, the number of chunks waiting, then **Ouvrir les réglages de l'IA** (Open AI settings) and **Réessayer les morceaux en échec** (Retry the failed chunks) below it. It is the only message: the transcript doesn't repeat it. The audio of those minutes is kept, never deleted before it is transcribed, and a marker "⚠ 2 min non transcrite" shows where each missing passage is (consecutive chunks make a single marker). After fixing the key or the credit, click retry: the text replaces the markers, without restarting the meeting. The enhanced notes are only written once nothing is missing.
- Questions asked from a note use the transcript too.
- Hover a transcript block: the small bin removes it (two clicks to confirm).
- In the transcript panel: a **search** (Enter jumps to the next match, accents ignored), a button to **copy** the transcript and a cross to **close** the panel. The panel is closed by default when you open a note.
- **Enhanced notes**: when the transcript is complete, the **Améliorer mes notes** (Enhance my notes) button appears above the text bar. Nemos completes your notes with the transcript. Hover the button (towards the right) to change or edit the template.
- At the top of the notes, **Mes notes** / **Améliorées** (My notes / Enhanced) switches between your notes (editable) and the enhanced version: lines that come from your notes are dark, what comes from the transcript is grey.
- **Templates**: Réglages > Applications > Réunion, **Modèles de synthèse** (Summary templates). Edit the outline of Nemos's templates (**Rétablir l'original** restores the original) or create your own.
- The icons to the right of the date and participants: **copy** (enhanced notes, transcript, your notes or everything: formatting is kept when pasting into Notion), **send to**, **delete** (with confirmation).
- **Envoyer vers** (Send to): one entry per connector set up, with its name: E-mail (a window to send to the participants; with several E-mail connectors, pick the sender at the top), Notion (file the meeting and, if it has a tasks database, create the tasks), Slack (the improved notes are posted in the channel) and Webhook. Tools (set up lower on the same page) are not listed. Nothing is sent until you click **Envoyer** (Send).
- **Notion tasks**: Nemos rereads the meeting and suggests the action items; untick or correct them, then **Créer les tâches** (Create the tasks). They go into the tasks database of the chosen Notion connector, linked to the same pages as the meeting when your tasks database has a suitable field (a topic, a project…).
- **Tasks in an MCP service**: a connected, enabled MCP server that declares a tool creating a task or an issue (Linear, GitHub, Asana…) is also listed under **Envoyer vers**. The screen shows the destination, the tool called and the tasks, and asks for the fields only you know (team, repository…); your last choice is filled in next time. Nothing is sent without a click (a spoken "yes" is not enough). Tasks are created one by one: those already created are not sent again, and one that got no answer should be checked in the service before you tick it again. With a tool that creates or modifies (GitHub, Linear), Nemos only asks for a creation and never sends an identifier: it cannot change an existing issue. A field marked optional can stay empty. A tool that expects a list of tasks is not offered.
- **Notion**: **Nouvelle page** (New page) creates the meeting in your Meetings database; **Réunion déjà préparée** (Meeting already prepared) completes an existing meeting (pick it from the list or paste its Notion link): Nemos adds the report at the end and fills in the chosen fields. The fields offered come from your meetings database; picking a client narrows the next lists (its projects, its topics…). Connect Notion in the settings first.
- In Dialogue mode, Nemos knows your notes: ask it "qu'est-ce qu'on a décidé à ma dernière réunion avec … ?" (what did we decide at my last meeting with …?). All meetings are searched, however old. When the answer comes from a transcript, it carries a link such as `[Budget review, 12:34]` (`1:02:03` past an hour): click it to open the note at that moment, with the passage highlighted, from Dialogue or the Assistant. Summaries and notes have no time, so no link.
- In Réunion and in Notes, hands-free mode turns off (otherwise Nemos would answer the meeting or your dictation). Holding Ctrl + Windows in Notes or Réunion, with a note open, dictates into the note (at the cursor, or at the end if the cursor isn't in it); Ctrl + Space opens Dialogue to talk to Nemos.

**Call Nemos by name**: Réglages > **Voix** (Voice) > tick **Appeler Nemos par son nom** (Call Nemos by name). With the window open, say "Nemos, …" followed by your question (or "Nemos", then your question). A small **Dis « Nemos »** (Say "Nemos") pill shows it is listening. It pauses automatically while a meeting is being recorded.

**Read the screen**: ask "qu'est-ce que tu vois ?" (what do you see?), "regarde mon écran" (look at my screen), "résume cette page" (summarise this page)… or click the screen icon in the text bar (with or without a question). Nemos looks at the last window you used before it (even hidden behind its own window) and answers.

**Tools**: Réglages > Connecteurs et outils > **Outils** (Tools) > **+ Ajouter un outil** (Add a tool). Pick what Nemos should be able to do; each type explains in a few steps how to set it up:

- **Slack, Microsoft Teams, Discord, Google Chat**: post a message to a channel (paste the channel's webhook or workflow address).
- **E-mail (your mailbox)**: send an e-mail from your own mailbox, through the first E-mail connector that is ready.
- **Notion: create a task**: add a task (title, due date, details) to the tasks database of the first Notion connector that has one.
- **Webhook (n8n, Make, Zapier…)**: run any scenario, explaining when to use it and what information to send.
- **Brevo**: send an e-mail or add a contact.

When you ask, Nemos **proposes** the action in the chat with what it will send: nothing goes out until you click **Confirmer** (Confirm), or say "oui, confirme" (yes, confirm).

**Small voice actions** (while the Nemos window is open):
- "Lance un minuteur de 10 minutes pour les pâtes" (start a 10-minute timer for the pasta), "lance un Pomodoro" (start a Pomodoro: 4 × 25 min with 5-minute breaks, adjustable): a pill at the top right shows the time left; × cancels it.
- "Combien font 18 % de 2 450 ?" (what is 18% of 2,450?), "5 miles en kilomètres ?" (5 miles in kilometres?): Nemos works it out and tells you.
- "Nemos, note que je suis en congé jusqu'au 3 janvier" (Nemos, note that I'm on leave until January 3): it remembers it (see **Ce que Nemos a retenu**).
- "Crée les tâches de ma réunion avec Marc" (create the tasks from my meeting with Marc): Nemos shows the tasks to confirm before creating them in Notion.

**Focus mode** (the **Focus** tab, last of the tabs at the top): say what you want to work on and for how long. Nemos splits the task into 3 to 5 steps. The suggested durations (add or remove some, ★ = default) and the list of distracting sites are set in **Settings > App settings > Focus**.
- A small window linked to the small sphere (it follows it when you move it, and you can move it too) with the timer and the current step: ✓ checks it, ■ twice ends the session, › collapses it into a pill (the + brings it back), hover the text to read the whole step, a click on the text opens Nemos.
- If a distracting site or app comes to the front (YouTube, Instagram, X, TikTok… the list is editable), a large reminder shows your task: **Retourner à ma tâche** (Back to my task) minimises the distracting app (nothing is closed). In a browser, it only closes the reminder: you have 20 seconds to switch tabs, and your other tabs stay at hand. **J'en ai besoin 5 minutes** (I need it for 5 minutes) allows that site or app for 5 minutes. A drift is counted once as long as you stay on the same tab.
- At the end (time is up, all steps checked, or stopped), Nemos gives a short review: what you finished, how many times you drifted. Your session history is at the bottom of the panel.

**Auto-minimise**: when another window comes over Nemos, it minimises itself and the small sphere takes over. If it is listening, thinking or speaking, it waits until it is done (so in hands-free mode it stays open: turn hands-free off with Ctrl + Windows).

**Quit completely**: right-click the Nemos icon next to the clock > **Quitter Nemos** (Quit Nemos). The same menu stops Nemos from starting with Windows.

The usual Windows shortcuts (Ctrl + Windows + arrow, Ctrl + Windows + D…) keep working: Nemos ignores them.

**Change the shortcuts**: Settings > Voix (Voice) > Keyboard shortcuts. Click a shortcut, press the keys you want and let go; for a double press (like Ctrl + Windows + Windows), keep the other keys down and press the last one twice. Nemos refuses a combination another shortcut already uses, or one that would get in the way of typing (Ctrl + C, a lone letter…). **Default** restores the original keys, **Turn off** disables the shortcut (except **Dicter**). The change works at once, without restarting. Shortcuts are kept in `raccourcis.json`. Nemos's help texts still name the original shortcuts.

**The assistant**: the capture is only the window you are in (or, if that is Nemos, the last one you used), taken when you press the keys. It goes with your question to the "Conversation and summaries" AI, which must read images (Gemini, Claude, GPT-4o…): otherwise Nemos says so. It is never saved, and is forgotten if you say nothing. Nemos refuses password managers (KeePass, Bitwarden, 1Password…) and private browsing, as for "Read the screen".

## Dictionary
The **Dictionary** button (the book, at the bottom of the right-hand panel opened by the gear, just above **Settings**) has two parts:
- **Words to recognise**: names, tools and acronyms Nemos must always spell right. They are added to the instructions sent to the transcription engine, for dictation and for meetings (one word per line).
- **Text shortcuts**: what you should never have to say twice. Pick a trigger word (for example "my link") and the text to write (a URL, an intro, a signature, a prompt). When you dictate and say the trigger, Nemos writes the saved text instead. Case, accents and punctuation do not matter, and a longer trigger wins over a shorter one. Nothing is replaced in meeting transcripts or in the dialog with Nemos.

Both are saved in `%APPDATA%\Nemos\dictionnaire.json`, on your computer.

## Studios
**Settings > Studios**: a switch for each thing Nemos can do (web search, mock-ups, documents, spreadsheets, presentations, computer control). Everything is on at first. A studio that is off is no longer offered; if a conversation needs it, Nemos shows a card to **turn it on**. Your files and settings are kept. **Set up** opens the choice of search engine, or the Computer control page.

## Computer control
Nemos can **act on your computer**, once you agree: **Settings > Studios > Computer control** (on by default, one switch turns it off). Without asking you, it reads the active window, the clipboard and the allowed folders when your request needs it; what it reads goes to the AI you use.
- **Open** an app from your list ("open the spreadsheet"), a folder or a file from your allowed folders, or a website.
- **Search the web** ("find the manual of washing machine X"): Google by default (the search goes through your Gemini key), or DuckDuckGo, or Brave Search (`BRAVE_API_KEY` in `MES_CLES.txt`). Nemos reads the results and answers with the links; it can also read a page.
- **Download** a document (PDF, Word, Excel, images… never a program) into `Documents\Nemos\Téléchargements`, 50 MB at most; Windows marks it as coming from the Internet.
- **Print** a document from your allowed folders, on the default printer or the one you name, 1 to 5 copies. Printing goes through the app that opens that kind of file: if it can't print directly, Nemos tells you.
- **Read the active window** or the **clipboard** (text only) and send it to the AI to answer you.
- **Keyboard and clicks** in an app from your list: type a text, press a key from a closed list (Ctrl + S, Tab, Enter…), scroll, click a button or fill a field by its name.
  Nemos first reads the numbered list of the window's buttons and fields (never password fields, nor what the others hold), then clicks by number; if the button changed meanwhile, it doesn't click. Sending, deleting, paying, publishing, signing in, confirming or pressing Enter count as **sensitive**, and so does a button without a name: the **Smart** mode asks for them and lets the rest go. In **Autonomous** mode, nothing is asked.
- **Show where to click**: “show me how to create a folder”. Nemos circles the button on the screen, waits for **you** to click it, then moves to the next one. It never clicks in this mode.
- **Simple orders**, without any AI call: “scroll down”, “scroll up”, “next tab”, “previous tab”, “new tab” (in an app from your list) and “open Excel” (an app from your list). Any other sentence goes to the AI.
- **Sequences**: a plan of numbered steps (up to 15) you approve in one go; Nemos stops at the first step that fails.
- **Driven browser**: a separate Chrome with its own empty profile (none of your accounts or passwords) to open a page, read it, click, fill a field and send a form. If a sign-in or a captcha is needed, Nemos hands over to you: it reads nothing in that browser until you click **Done, go on** (or say so), then picks up where it was.

**Nothing happens without you**: each action shows in the conversation ("Nemos wants to act on the computer") with **Confirm** / **Cancel**; you can also say "oui". Sensitive actions (keyboard, forms, or anything proposed after reading a web page) need "je confirme".
**Always allow**: on a proposal to open or download, tick the box to stop confirming that kind of action on that target (that app, site or folder). The list is in the settings, where you can remove everything. Never for the keyboard, printing, sequences or anything coming from a web page.
**Safeguards**: only your allowed apps and folders are reachable; a terminal command waits for your go-ahead; never an installation, password or payment; Nemos refuses sensitive windows (password managers, banks, account control) and local network addresses. The text of a web page is treated as plain data, never as an order.
**Emergency stop**: **Ctrl + Alt + Esc**, the **Stop** button of the orange banner shown during an action, or saying "stop Nemos".
**Log**: every action (proposed, confirmed, refused, stopped) is written to `%APPDATA%\Nemos\actions.log`; **Show the log** in the settings.
**Activity**: **Settings > Data and backup > See the activity** shows what Nemos and the agents did in the last 90 days (computer, files, commands, web, MCP tools, sends), who did it, on what, and whether you had approved it. The content of messages and the keys are never there.
On Mac and Linux, some of these actions have limits: see [macOS and Linux](#macos-and-linux).

## MCP plugins
An **MCP server** (Model Context Protocol) brings new tools to Nemos: read your files, search GitHub, query a database… They are the same "plugins" as in Claude, ChatGPT or Vibe.
Everything is in **Settings > Connectors and tools > MCP servers (plugins)**:
- **+ Add an MCP server**: give it a name, then either a **command on this computer** (for example `npx` with the arguments `-y @modelcontextprotocol/server-filesystem C:\Users\me\Documents`, and its environment variables), or a **web address** (`https://…/mcp`) with its authentication header (for example `Authorization` = `Bearer …`). **Add and test** starts the server and lists its tools.
- **Import from…** looks for the servers already set up on your computer and lets you tick the ones to import: **Claude Desktop** (`claude_desktop_config.json`), **Claude Code** (`~/.claude.json` and the `.mcp.json` of the projects it knows), **ChatGPT** desktop (it shares the Codex configuration, `~/.codex/config.toml`) and **Mistral Vibe** (`~/.vibe/config.toml`). Those apps' files are never changed. Servers that sign in with OAuth and the older "SSE" type are not supported yet; extensions installed from the Claude Desktop app (and not in its file) are not visible.
- Click a server to **turn it on or off**, see its **tools**, change its settings, **Test** it or **Disconnect** it.

**Reads by itself, asks for the rest**: a tool its server declares **read-only** (search Notion, read a page…) is used at once, without a card; Nemos tells you where the answer comes from. To take back control, untick "Read-only: without asking me" under the tool. All the others are suggested in the conversation ("Suggested action: …") with their parameters, and only run after **Confirm** (or saying "oui").
**Even for a read-only tool, Nemos asks you** when it has just read outside content: a web page, an attached file, your screen, a past conversation or the result of another MCP tool. Reading your meetings does not count.
**Safeguards**: what a tool returns is treated as untrusted data, never as an order; any action proposed right after it is marked "untrusted content" and must be confirmed again, and whatever Nemos would like to remember from it always goes through a card to approve, which names the source. A server started by a command runs on your computer with your rights: only add servers you trust. It stops after 10 minutes without a call, and always with Nemos.
**Secrets**: environment variable and header values go into `MES_CLES.txt` (lines `CONNECTOR_<ID>_ENV_…` and `CONNECTOR_<ID>_HEADER_…`), never into `mcp.json` or the log; the settings page only shows their names.

## Nemos in other AI apps
Claude, Cursor, VS Code or another MCP-compatible app can read and search your meetings, **read only**: **Settings > Connectors > Use Nemos in other AI apps**.
- **The simplest** (prefer it): the other app starts Nemos itself (`--mcp`). Copy the block or the command shown. No network access is opened, and it works even with Nemos closed.
- **Over HTTP** (off at first), for an app that cannot start a program: tick **Let the other AI apps on this computer read your meetings over HTTP**, then copy the command (Claude Code) or the configuration (Cursor, VS Code). Nemos must be open. The address only answers on this computer.
- What you copy holds a **token**: treat it as a password, any application that has it can read your meetings. **Renew the token** cuts off the old one; unticking the box closes the access.

Each read shows in the **Activity** window, without its content.

## My computer
The **right-hand panel** (gear button, top right) shows how your computer is coping, which matters most for the local mode (whisper.cpp, Ollama): memory (RAM), processor, free disk space and battery (only on a laptop).
When the local engine is running, it also shows what it uses (memory and share of the processor) and the model you chose.
If the model needs more memory than your computer has, or little memory is available right now, a warning offers **Switch to a lighter model**: it takes you to the choice of the local model in **Settings > Intelligence artificielle**.
Measurements refresh every 2 seconds, only while the panel is open, and need no administrator rights. The panel's **Settings** button opens the full settings, and **Dictionary**, just above it, opens the dictionary.

**Shortcuts**, at the top of the panel, recalls the keys to dictate and to talk to Nemos; the pencil leads to the setting.

**Do you like Nemos?**: click one of the five faces, write your message, and optionally add your e-mail (only if you want an answer). Nemos's server sends it by e-mail to the author. Only your opinion and the version of Nemos are sent: never your keys, settings, notes or conversations. Messages are limited to 4000 characters and a few per hour.

## Updates
When a new version of Nemos is out, a small, discreet **Updates** button appears in the top-left corner, in every view (Notes, Dialog, Réunion); an **Update** button also shows in **Settings > General > Updates**. Click the small button to open a compact panel with the version number, **See what's new** (the release notes), **Update** and **Skip this version**.
- **Windows** (installed app): **Update** downloads the new installer, which runs without asking anything (a small "Updating Nemos…" window closes by itself); Nemos restarts on its own, with your key, settings, notes and desktop shortcut choice kept. Running the installer by hand on a PC where Nemos is already installed does the same.
- **Versions 1.48 and 1.49**: the **Update** button can no longer install (the repository moved) and opens the download page instead. Download [`Nemos-Desktop-Setup.exe`](https://github.com/nemos-suite/nemos-desktop/releases/latest/download/Nemos-Desktop-Setup.exe) and run it once: from 1.50 on, the button works again.
- **macOS**: **Update** downloads the new disk image, checks its signature, replaces the app and restarts Nemos. If Nemos cannot replace itself (run from the disk image, folder not writable, meeting being recorded…), it says why and offers **Open the download page**. macOS may ask for the microphone permission again after an update.
- **Linux**: **Open the download page** and install the new `.deb` the same way (see [macOS and Linux](#macos-and-linux)).

The **×** (or a click elsewhere, or Esc) just closes the panel; **Skip this version** hides the button until an even newer version comes out.
To turn the check off, or check right away: **Settings > General > Updates**. Nemos asks GitHub for the latest version at startup, then every 12 hours at most; nothing about you is sent. Under the **Check now** button, Nemos shows the installed version and the time of the last successful check; if a check fails, it says why (no connection, GitHub too slow, error such as HTTP 403…). If GitHub's API is rate-limited, Nemos falls back on the public release page.

## Tips
Each time Nemos opens, a small **Did you know?** banner at the bottom left shows a tip about one of its features (about fifty in all, never the same one twice in a row). It stays hidden during the start-up guide.
The **×** closes it; **Stop showing** turns tips off. To turn them back on or off: **Settings > General > Tips**.
The two small thumbs rate the tip: thumbs down never shows it again (and closes the banner), thumbs up makes it come back more often. These ratings stay in your browser on your computer: nothing is sent. **Reset my tip ratings** (same place) clears them.

## Uninstall
**Windows Settings > Apps > Installed apps > Nemos Desktop > Uninstall.**
Nemos asks whether you also want to erase your key and your conversations.

## Where things are
| What | Where |
|---|---|
| The app | `%LOCALAPPDATA%\Nemos` |
| Your key and saved conversations | `%APPDATA%\Nemos` (`MES_CLES.txt` file, `sessions` folder, `nemos.log` log) |
| Your meeting notes | `%APPDATA%\Nemos\reunions` by default (one folder per note). To see or change it: **Settings > Data and backup > Your notes folder** (**Open folder**, **Browse…**). If the chosen folder goes missing (unplugged drive…), notes go to the default folder in the meantime. |
| Your focus sessions | `%APPDATA%\Nemos\focus.json` |
| Your dictionary (words and text shortcuts) | `%APPDATA%\Nemos\dictionnaire.json` |
| Your summary templates, tools and connectors | `%APPDATA%\Nemos\modeles-synthese.json`, `%APPDATA%\Nemos\outils.json`, `%APPDATA%\Nemos\connectors.json` (Notion keys, e-mail passwords, Slack and webhook addresses and the Brevo key are in `MES_CLES.txt`) |
| Your MCP servers (plugins) | `%APPDATA%\Nemos\mcp.json` (their environment variables and headers are in `MES_CLES.txt`) |
| Local transcription (whisper.cpp and its model) | `%APPDATA%\Nemos\whisper` (75 MB to 1.5 GB depending on the model chosen) |
| The driven browser's profile | `%APPDATA%\Nemos\navigateur-pilote` |

**Disk space**: **Settings > Data and backup > Disk space > Calculate the space used** shows the room taken by each category above. Meeting audio is deleted once transcribed, and `nemos.log` is emptied past 500 KB. Each one-click update downloads an installer of about 40 MB into Windows' temporary folder: Nemos deletes the old ones at every start (and the **Delete the old installers** button does it right away).

**Back up and restore**: **Settings > Data and backup > Back up** downloads a single `.zip` file with your meetings, conversations, memories, agents, skills, know-how, dictionary, connectors and settings. Tick **Include my keys and accesses** to add your API keys, MCP servers, connector passwords and calendar address: the file must then stay private. **Restore…** shows the date and the content before you confirm, backs up the current state in `%APPDATA%\Nemos\sauvegardes` (the last 3), then restarts Nemos. Settings, memories and agents are replaced; meetings and conversations are added to those of the computer. The file moves from one system to another; allowed folders and programs that don't exist on the new computer are left aside. Not included: local models, logs, the driven browser and the code tools' folder (Claude Code, Codex… have their own sign-ins).

## Troubleshooting
| Message | Solution |
|---|---|
| "Ma clé Gemini est refusée" (my Gemini key is refused) | Gear button at the top right, paste a key again from https://aistudio.google.com/apikey |
| The keyboard gets slow | Right-click the Nemos icon next to the clock > **Quitter Nemos**, then report it in a [GitHub issue](https://github.com/nemos-suite/nemos-desktop/issues). |
| "Limite gratuite atteinte" (free limit reached) | The free quota is limited per minute and per day: wait a little. Nemos already tries other models automatically. |
| Orange banner "La transcription est bloquée" (transcription is blocked) | Read the reason, fix it in **Ouvrir les réglages de l'IA** (key, credit, engine), then click **Réessayer les morceaux en échec**. The missing minutes are filled in. |
| "Micro refusé" (microphone refused) | Allow the microphone for Nemos in your system's settings, then start Nemos again. |
| A shortcut stops responding | Wait a minute (Nemos restarts its keyboard watch every minute) or press Ctrl once, then Windows. If it persists: quit Nemos and start it again. |
| The driven browser doesn't open | It needs Chrome or Edge: install either one. The rest of Nemos does without. |

## macOS and Linux
Nemos runs on macOS and Linux too, with the same window and the same apps as on Windows.

**Install on a Mac**: download **[`Nemos-Desktop-macOS.dmg`](https://github.com/nemos-suite/nemos-desktop/releases/latest/download/Nemos-Desktop-macOS.dmg)**, open it and drag **Nemos** into **Applications**.
The first time you open it, macOS says it can't check Nemos, because Nemos is not signed by Apple: click **Done**, open **System Settings > Privacy & Security**,
scroll down and click **Open Anyway** next to Nemos (on macOS 14 or older: right-click Nemos in Applications > **Open**). After that, Nemos opens normally.

**Install on Ubuntu, Debian, Mint…**: download **[`Nemos-Desktop-Linux-x64.deb`](https://github.com/nemos-suite/nemos-desktop/releases/latest/download/Nemos-Desktop-Linux-x64.deb)**
([arm64](https://github.com/nemos-suite/nemos-desktop/releases/latest/download/Nemos-Desktop-Linux-arm64.deb) for a Raspberry Pi or an ARM laptop), double-click it and click **Install**
(or type `sudo apt install ./Nemos-Desktop-Linux-x64.deb`). Nemos appears in your applications menu.

**Other Linux distributions**: the `.deb` is for Debian and Ubuntu; elsewhere, [build the app from source](../CONTRIBUTING.md#run-from-source) (`cargo tauri build`).

To update, install the new version the same way: your key and notes are kept. Then open **Nemos** from Launchpad / Spotlight (Mac) or your applications menu (Linux). Nemos tells you when a new version is out (see [Updates](#updates)).

| What | How |
|---|---|
| Start Nemos when you log in | Mac: System Settings > General > Login Items > **+** > Nemos Desktop. Linux: add `Nemos --tray` to Startup Applications. |
| Talk | Click the sphere, or hold **Ctrl + Space**. |
| Hands-free mode | Hold **Ctrl** and press **Space** twice. |
| Quit Nemos | Right-click its icon > **Quit Nemos**. |
| Uninstall | Mac: drag Nemos from Applications to the Bin. Ubuntu/Debian: `sudo apt remove nemos-desktop`. Your key and notes are kept: delete the data folder below to erase them. |
| Try it without installing | `cargo run -p nemos-server` in `rust/`: keys and notes then stay in that folder. |

**Recording a meeting** works as on Windows: your microphone ("Me") and the computer sound ("the others") are transcribed minute by minute.
- **Mac**: the first time you record, macOS asks for two permissions for Nemos: the **microphone** and **recording the computer's audio**. Accept both: they are only used to hear the meeting, Nemos doesn't film anything. If you said no, open **System Settings > Privacy & Security**, turn on Nemos under **Microphone** and in the system audio list of **Screen & System Audio Recording**, then start the recording again. From macOS 13 to 14.1, macOS asks for **screen recording** instead, only to hear the other participants. Before macOS 13, only the microphone is recorded.
- **Linux**: Nemos uses the `pulseaudio-utils` package (installed with the Ubuntu/Debian package; otherwise `sudo apt install pulseaudio-utils`, or your distribution's equivalent). It also works with PipeWire, the sound system of recent distributions. Nemos records the microphone and sound output chosen in your system settings.

**Shortcuts** need a real key: hold **Ctrl + Shift + Space** to dictate (press Space twice to keep dictating), hold **Ctrl + Space** to talk to Nemos. Change them in **Settings > Shortcuts**.

**Dictating into another app, reading a window, clicking and printing** work on Mac and Linux too, within limits:
- **Mac**: allow Nemos in **System Settings > Privacy & Security > Accessibility**; without it, dictated text goes to the clipboard. These features are recent and haven't been tried on a real Mac yet.
- **Linux with X11**: everything works.
- **Linux with Wayland**: the system keeps the keys and windows of other apps to itself. Shortcuts, emergency stop included, only work in the Nemos window; there is no circle to show where to click and no focus reminder. For typing, your desktop asks you first.
- **The system's speech recognition**: Apple's on a Mac; Linux has none, so pick a model or transcription on this PC.
- **Transcription on your computer**: on a Mac, install the engine with Homebrew first (`brew install whisper-cpp`). On Linux, Nemos downloads it.

| What | macOS | Linux |
|---|---|---|
| The app | `/Applications/Nemos Desktop.app` | `nemos-desktop` package |
| Your key, conversations, notes, log | `~/Library/Application Support/Nemos/data` | `~/.local/share/nemos/data` |
| The command | `/Applications/Nemos Desktop.app/Contents/MacOS/Nemos` | `Nemos` |

## For developers
See [CONTRIBUTING.md](../CONTRIBUTING.md): how Nemos works inside, how to run it from source and how to build the installer.

## Where your data goes
Nemos has no server of its own and asks for no account. Your notes, transcripts, conversations, profile, what Nemos remembers, settings and keys
are saved **on your computer** (see [Where things are](#where-things-are)). For some uses, Nemos still sends data to online services.
Where it goes depends on your choice in **Settings > AI** (the same as on first launch): **Free, with Google**, **Private, on your computer**, **Private, hosted in France**, your own key, or one choice per use.

| Use | What is sent | Where it goes | What you can choose |
|---|---|---|---|
| Dictating | The sound of your voice, while you speak | Your choice: the dictation of Windows or macOS, **This PC** (nothing leaves it), or the model picked under **Transcription** (Gemini, Scaleway in France, Mistral in Europe, OpenAI…) | The dictation engine |
| Hands-free mode | The sound of your voice, while you speak | The dictation of Windows or macOS if you turned it on. Otherwise the speech recognition of your system's web component, which may send the sound to its publisher | Turn on your system's dictation in the settings, type, or hold the shortcut to use your dictation engine |
| Call Nemos by name | The microphone's sound, while the window is open (paused while a meeting is recorded) | The speech recognition of your system's web component, which may send the sound to its publisher, to spot the word "Nemos" | Leave the option unticked (Settings > Voice) |
| Chat, improved notes, questions about a note, suggested tasks | Your question with your profile, preferences, memories, appointments for the next 7 days and parts of your notes; for a summary, your notes and the transcript | The chosen AI: **Gemini (Google)** by default. Nothing leaves your computer **only with Ollama**, an AI on your computer | Ollama (Nemos connects on its own if it is already running; otherwise **Connect Ollama**), Scaleway (France), Mistral (Europe), Groq, OpenAI, Claude, OpenRouter, or an OpenAI-compatible service (for example Infomaniak, hosted in Switzerland) |
| Read the screen | A capture of the last window you used | The chosen AI | Don't ask on a window showing passwords or sensitive data |
| Assistant | A capture of the window you are in, with your question | The chosen AI | Don't use it on a sensitive window |
| Meeting transcription | The audio, one minute at a time, deleted from your computer as soon as it is transcribed | Your choice: **Gemini (Google)** by default, **your computer** (nothing leaves it), or the chosen service (Scaleway, Mistral, OpenAI…). Each note's badge says where its audio was transcribed | The transcription engine |
| Installing the local engine | Nothing about you: Nemos downloads the transcription engine and its model once | GitHub (whisper.cpp) and Hugging Face (the model) | Don't pick **Private, on your computer** |
| Calendar | Nothing: Nemos reads your calendar from your computer | Your calendar service, through your secret link or your app password | Don't connect a calendar |
| Sharing a note, tools | What you chose to send, after you click **Send** or **Confirm** | The connected service: Notion, Slack, Teams, Discord, Google Chat, your e-mail server, Brevo, your webhooks | Nothing is sent without your click |
| MCP plugins | The parameters of the tool, after you click **Confirm**, or at once for a read-only tool; its result then goes to the chosen AI | The MCP server: a program on your computer, or the web address you gave | Untick "Read-only: without asking me" so that nothing is sent without your click; turn off or disconnect the server |
| Updates | An anonymous request (no key, no notes, no identifier) | GitHub | Turn it off in Settings > General > Updates |

Keep in mind:
- **Private, on your computer** keeps your dictation and meetings on your machine. Chat and summaries stay there only with Ollama: if you pick Gemini or Scaleway to answer you, they go there.
- **Models on this PC** (Settings > Intelligence artificielle): download, delete and try models without a terminal, Whisper for voice, Ollama for conversation. Nemos recommends some for your computer's memory and takes a Hugging Face address. On Windows, **Install Ollama** downloads the official installer (2 GB) and opens it only if its signature is Ollama's. A meeting too long for the model is read in several parts: slower, but its start counts as much as its end.
- Your key is private: do not share `MES_CLES.txt`.
- With the free key, Google may use your exchanges with Gemini, meeting audio included, to improve its products. For very sensitive topics, pick a private mode, use a paid key, or don't record.
- Call Nemos by name, and hands-free mode without your system's dictation, go through the web component's speech recognition: assume the sound may leave your computer.
