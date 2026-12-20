# Jarvis user guide

A free personal voice assistant: Google Chrome handles the voice, Gemini does the thinking (free Google AI Studio key) or the AI of your choice, on your computer, hosted in France or elsewhere.
Your notes and settings are saved on your computer; what goes online, and where, is detailed in [Where your data goes](#where-your-data-goes).

> Jarvis speaks English, French, Spanish, Portuguese, Russian, Mandarin Chinese, Japanese, Hindi, Bengali and Arabic: choose in Settings > General (« Langue » on a fresh install). The Windows installer speaks French on a French Windows and English everywhere else.

[Lire en français](user-guide-fr.md)

## Install Jarvis
Jarvis brings everything it needs, Node.js included: there is nothing else to install by hand.
For voice it uses **Google Chrome** (or Microsoft Edge, already on every Windows PC); if your computer has neither, Jarvis tells you and gives you the link.

**Windows**
1. Download **[`Jarvis-Setup.exe`](https://github.com/jarvis-la-suite/jarvis/releases/latest/download/Jarvis-Setup.exe)**, then double-click it.
   - If Windows says "Windows protected your PC": **More info** > **Run anyway**.
   - If your antivirus (Avast…) complains: the program is home-made and not signed. Allow it.
   - If the installer says "Access denied" or your antivirus scans or quarantines Jarvis (Avast: CyberCapture, `IDP.ALEXA.54`): it's a false positive. The install has usually worked; wait for the scan to end (a minute or two), then open Jarvis from the Start menu. If it was quarantined, restore it from the antivirus, add an exception for `%LOCALAPPDATA%\Programs\Jarvis`, then run `Jarvis-Setup.exe` again.
2. Click **Install**. Jarvis installs for you only, without administrator rights.
3. Jarvis appears on the **desktop** and in the **Start menu**.

**Mac** (macOS 12 or later, Apple silicon or Intel): see [macOS and Linux](#macos-and-linux).
**Linux**: see [macOS and Linux](#macos-and-linux).

**Check the download**: every release publishes a [`SHA256SUMS.txt`](https://github.com/jarvis-la-suite/jarvis/releases/latest/download/SHA256SUMS.txt) file with the SHA-256 of each installer. Compare it with the one of your file: Windows, `certutil -hashfile Jarvis-Setup.exe SHA256`; Mac and Linux, `shasum -a 256 Jarvis-Setup.exe`. If they differ, the download is incomplete or corrupted: download again.

## First launch
Open **Jarvis**: a Jarvis window opens with a short guide in four steps.
1. **Your language**: Jarvis picks your computer's language; change it here if needed. Its screens, voice, answers and notes follow.
2. **Your AI**: choose where Jarvis's artificial intelligence runs. It does three things: understanding your voice, answering you and transcribing your meetings.
   - **Free, with Google**: open the Google AI Studio keys page (link in the guide, https://aistudio.google.com/apikey), sign in with your Google account,
     click **Create API key**, copy the key and paste it into Jarvis, then click **Check**. Jarvis asks Google whether the key works before saving it.
   - **Private, on your computer**: your voice and your meetings stay at home. Jarvis looks at your computer's memory and free space and picks the right model; click **Download** and follow the progress bar.
     To answer you: if Ollama already runs on your computer, Jarvis connects to it by itself. Otherwise, choose Gemini, Scaleway (in France) or **Connect Ollama** (editable address, **Test the connection** button).
   - **Private, hosted in France**: a single key from Scaleway (data centres in Paris) or Mistral (servers in Europe), for all three uses. Pay as you go.
   - **I already have a key**: Groq (free), OpenAI, Claude, Mistral, OpenRouter or any other OpenAI-compatible service.
   - **Customise**: a different choice for dictation, conversation and meeting transcription.

   The **Where your data goes** box says, for each use, whether your data stays on your computer, goes to France or to Google.
   A preset only shows up once your version of Jarvis can run it.
   **Later** skips this step: Jarvis asks again in Settings > Artificial intelligence.
3. **Your microphone**: click **Allow the microphone**, then **Allow** in the browser. Speak: the bar moves when Jarvis hears you.
   If it doesn't, the guide says what to check (a blocked microphone, another app using it, no microphone found).
4. **Voice test**: **Listen to Jarvis** plays its voice; **Talk** checks that Jarvis understands you.

Then click **Let's go!**. You can replay the guide from **Settings > General > Replay the getting-started guide**.

Just after, a **mini-tutorial** of 5 short cards shows the main features once: talking to Jarvis, dictating anywhere, meeting notes (live transcription, summary and tasks), the calendar and focus mode, and connecting your tools (Slack, Teams, e-mail, Notion…). Use **Next** or the right and left arrow keys to move, **Skip** or Esc to close it. Replay it from **Settings > General > Replay the mini-tutorial**.
On Windows, Jarvis grants its own microphone access; if Chrome still asks, choose **Allow on every visit** (not "Allow this time", or the question comes back).

## Everyday use
Jarvis starts with Windows and waits quietly (icon next to the clock).

| To… | Do… |
|---|---|
| Talk once | **Hold Ctrl + Space**, speak, then let go: Jarvis opens Dialog, listens, and answers when you let go. |
| Continuous dictation | **Hold Ctrl and press Windows twice**, in another app or in Jarvis: the text is written phrase by phrase into the field you are in (app, open note, Focus, Dialog…), until you press Ctrl + Windows again. It never opens Dialog. You can type or correct while it listens: only a new Ctrl + Windows press stops it. While it is on, the small sphere turns green with a pulsing ring. |
| Turn on hands-free mode | **Hold Ctrl and press Space twice**, from any window, or say "Jarvis" if you turned that on: Dialog opens and Jarvis keeps listening. |
| Turn off hands-free mode | **Ctrl + Space** (a single press). |
| Turn off continuous dictation | **Ctrl + Windows** (a single press). |
| Start over | Say **"nouvelle session"** (new session), or click **+ Nouvelle session**. |
| Interrupt Jarvis | Click the sphere while it speaks (or hold Ctrl + Space to answer it). |
| See a past conversation | **☰** button at the top left: history, with **Reprendre** (Resume) or **Supprimer** (Delete). |
| Fix your last question | Under the question: **Edit** puts it back in the text bar (the old one is removed when you send), **Cancel this exchange** removes it with its answer. An action already done is not undone, and Jarvis reminds you. |
| Get another answer | Under the last answer: **Redo**, or **Redo with…** to choose another model. |
| Understand a bad answer | Under the answer, **What was sent**: the model, your profile, the memories, meetings and results the AI had in front of it, with their size. Kept in memory only, for the last 30 answers, keys masked. |
| Type while Jarvis talks or thinks | If it talks, your message cuts its voice and goes. If it thinks, your text stays in the bar. After an error, **Try again** asks the question again. A draft survives a page reload. |
| Change the key or the voice | **Settings** button (gear) at the top right. |
| Dictate into another app (Notion, e-mail…) | Click in the app, **hold Ctrl + Windows**, speak, let go: the text is typed where your cursor is. Alternatively, **hold Ctrl and press Windows twice** to dictate continuously. |
| Dictate inside Jarvis | **Hold Ctrl + Windows** in a Jarvis field (Focus, Assistant, the Dialog bar…): the text is written there when you let go, without being sent. In Notes or Réunion, with a note open, it is inserted where the cursor is (or over the selected text). With no field to write in, Jarvis says so and does nothing. |
| Ask about your window | **Hold Alt + Windows** in any app, ask your question, let go: Jarvis captures that window, opens and answers with what it sees in mind. |
| Stop Jarvis talking or thinking | **Pause** button in the text bar (or click the sphere). |
| Answer length, AI model | **Sliders** button in the text bar. |

**Personalise Jarvis** (gear button at the top right, **Réglages**):
- **Ton profil** (Your profile): who you are (first name, job, projects, family, habits…).
  - **Source du profil** (Profile source): instead of retyping your profile, point to a `.md`/`.txt` file on your computer or a web address (raw GitHub file, Gist, public page). Jarvis re-reads it (the file on every question, the page every 15 minutes, keeping the last version if it stops answering), caps it at 20,000 characters and adds it to your text. **Tester / Actualiser** (Test / Refresh) shows a preview, the size and the read time, or the error. Its content is sent to the AI with each question.
- **Tes préférences** (Your preferences): how it should answer you.
- **Intelligence artificielle** (AI): the same choices as in the getting-started guide (free with Google, private on your computer, private hosted in France, your own key, or one choice per use), with the "Where your data goes" summary. A ✓ marks the mode in use. Each note carries a badge saying where its audio was transcribed: locally, in France, in Europe or at Google.
  - **Backup AIs and limits**, below: two ordered lists, one for the conversation and one for meeting transcription. Jarvis tries them in order and moves on to the next one when an AI is overloaded, out of quota, too slow to answer or at its daily limit. When an AI's quota is reached, the warning shows once, on that AI's card, rather than on each of its models. Free AIs are preset: add **Groq** or **OpenRouter** (its free `:free` models are ticked first), paste the key (**Get a key** opens the right page), and that's it.
    Next to each key, **Daily limit** is the most requests Jarvis sends to it per day (reset at midnight; empty = no limit), with today's count, for example `312 / 1000`. **Models** lists what the service offers: tick the ones Jarvis may use, in the order it tries them (↑ moves one up). Each answer shows, in small print below it, the AI and model that wrote it (for example `Groq · openai/gpt-oss-120b`), and the conversation keeps it.
- **Connectors** (Réglages > Connecteurs et outils, Connectors and tools): where Jarvis can send your notes. Four types: **E-mail**, **Notion**, **Slack** and **Webhook** (n8n, Make, Zapier…). You can add several of the same type, each with its own name (for example "Notion · Club A" and "Notion · Club B", "Slack · #management"): they are what a note's **Envoyer vers** (Send to) button offers.
  - At the top, the list of your connectors (**Aucun connecteur**, No connector, until you add one). Click a row to open all its settings at once; the small pencil that appears to the right of the name when you hover it renames the connector. Below, **Ajouter un connecteur** (Add a connector): the available types as cards, each with a **Connecter** (Connect) button. The layout is the same on wide and narrow screens. In a connector's settings: **Débrancher** (Disconnect), and depending on the type:
  - **E-mail**: your mailbox's outgoing server. Pick your provider in the list to prefill, enter your address and password, then **Envoyer un test** (Send a test). **Gmail** needs an "app password" (myaccount.google.com/apppasswords, with 2-step verification on), not your usual password. If your antivirus scans e-mails (Avast, AVG…), keep **STARTTLS, port 587**.
  - **Notion** (one key per connector, so two organisations can use two workspaces):
    1. At notion.so/profile/integrations, create an internal integration called "Jarvis" and copy its Secret (`ntn_…`).
    2. Paste it into Jarvis and click **Brancher** (Connect).
    3. In Notion, on the page that holds your databases: ⋯ > Connections > add "Jarvis".
    4. In Jarvis, pick your meetings database and your tasks database (optional), then tick the fields to offer when sending (Jarvis reads them from your database: client, project, meeting type…).
  - **Slack**: the channel's incoming webhook address (`https://hooks.slack.com/…`), then **Envoyer un test**.
  - **Webhook**: the address (https, or a local address), the POST or GET method, then **Envoyer un test**. Jarvis sends it the title, date, participants, enhanced notes, your notes and the transcript.
  - Keys, passwords and addresses stay in `MES_CLES.txt`: the page never sees them again.
- **Démarrage** (Startup): start Jarvis with Windows.
- **Answer length** (Court, Normal, Détaillé: short, normal, detailed) is set below the text bar (sliders button). You can also say "fais plus court" (shorter) or "développe" (go deeper).
- **Ce que Jarvis a retenu** (What Jarvis remembers): when you tell it something important, it remembers on its own (a small "Retenu : …" message shows up). "Retiens que…" (remember that…) and "note que…" (note that…) do the same thing: it keeps it at once. "Oublie que…" (forget that…) removes it (it asks which one when unsure).
  - Memories are sorted by **category** (identity, family and friends, work, projects, tastes). You can change the category, **pin** a memory (never archived to make room), **archive** it, put it back or delete it for good.
  - The memory has a fixed size. When it is full, Jarvis shows on a card what it would archive. A memory that was replaced, forgotten or is out of date is archived, not erased.
  - A **temporary** fact ("I'm on leave until January 3") is archived by itself after its date. Once a month, Jarvis suggests a **clean-up**: duplicates to merge, outdated memories to archive (can be turned off).
  - A memory can serve **every agent or only one**. Tell an agent "remember that…": a card asks for whom.
  - **Correcting a skill**: if Jarvis was following a skill or a know-how and you tell it that it is wrong, it suggests correcting its text, with before and after on the card. **Previous version**, in the list of skills or know-how, goes back to the text as it was (and the other way round).
  - After reading a meeting, a web page, your window or an MCP server, nothing is remembered without a card that names the source.

This information is saved on your PC (`%APPDATA%\Jarvis`), but it is sent to the chosen AI (Gemini by default) with each question so it can use it (see [Where your data goes](#where-your-data-goes)).

**The small sphere**: when you close the window, a small sphere appears at the bottom right of the screen, always on top of your windows (except over a full-screen video, game or presentation).
- Click it to reopen Jarvis, drag it to move it (its position is remembered).
- Right-click: hide it, or quit Jarvis. To show it again: right-click the Jarvis icon next to the clock > **Afficher la petite sphère** (Show the small sphere).

**The sphere near the cursor**: while you dictate into another app (holding Ctrl + Windows, or continuous dictation), a small sphere follows the text cursor. It reacts to your voice, turns while the text is being transcribed, and disappears as soon as the text is written. It never takes the focus: you keep typing in your app. If the app does not say where its cursor is, the sphere stays near the mouse. If dictation fails, it shows a short message: click it to open the AI settings. To turn it off: right-click the Jarvis icon next to the clock > **Sphère près du curseur pendant la dictée** (Sphere near the cursor while dictating).

**Calendar** (no button any more: its appointments show in the Meeting app):
- Connect your Google Calendar once: Réglages > **Agenda**, and paste the **secret address in iCal format** (Google Calendar > Settings > your calendar > "Integrate calendar"). This link is private: do not share it.
- When an appointment starts, a notification appears next to the clock and a banner shows up in Jarvis.
- You can ask Jarvis "qu'est-ce que j'ai demain ?" (what do I have tomorrow?): it knows your appointments for the next 7 days (they are sent to the chosen AI with your questions).

**Réunions tab** (Meetings, the first tab at the top, open at launch): meeting notes.
- **+ Nouvelle note** (New note): opens a note and starts recording. Jarvis records two separate tracks: your microphone (you) and your PC's sound (the other people in the call). Remember to tell them.
- Today's and tomorrow's appointments appear at the top: **Démarrer** (Start, for an appointment in progress or starting within 15 minutes) opens the note and records; **Préparer** (Prepare) opens the note without recording. The "your appointment is starting" banner also offers **Prendre des notes** (Take notes).
- In a note linked to an appointment with a video call, **Rejoindre la visio** (Join the call) appears above the text bar until the meeting is over.
- Notes are written in markdown, formatted as you type: `# ` heading, `## ` subheading, `- ` list, `1. ` numbered list, `> ` quote, `**bold**`, `*italic*`, `` `code` ``. Tab / Shift+Tab to indent a list item. Everything is saved automatically.
- At the bottom: the recording pill (the dots move with the sound; the arrow shows the levels of "Toi" (you) and "Les autres" (the others); the square stops; the microphone restarts), and **Pose une question sur cette réunion…** (Ask a question about this meeting: the chosen AI answers from your notes).
- On Windows, recording is done by Jarvis.exe (icon next to the clock), even when the window is closed: the small sphere spins while it records. On a Mac or Linux, the Jarvis engine records (see [macOS and Linux](#macos-and-linux)).
- **Live transcript**: each minute of audio is transcribed by the chosen engine (Gemini by default, your computer or an online service), telling apart "Moi" (your microphone) and the others. Gemini also tells each voice apart ("Interlocuteur 1", "Interlocuteur 2"…). The text appears 15 to 30 seconds after it was said (about a minute on a Mac or Linux), in the pill's panel (click the arrow). Consecutive chunks from the same person are grouped in one bubble. The audio of each minute is deleted as soon as it is transcribed: only the text remains. If Gemini's free limit is reached, the audio is kept and transcription resumes on its own later.
- **Live**: during a recording, the **Show live text** button at the top of the transcript panel cuts the audio into chunks of 5 to 10 seconds (10 seconds on a Mac or Linux): the text follows the conversation more closely. It makes more calls to the AI: if the AI can't keep up (too many chunks waiting, AI overloaded or limit reached), Jarvis goes back to the usual chunks by itself for the rest of the recording, and says so under the transcript. The choice is kept for the next meetings and also applies right away to the recording in progress.
- **Meeting language**: Jarvis recognises the spoken language in each chunk, whatever the language of its interface (a meeting in English stays in English). For quiet or noisy passages, it uses the language that dominates the meeting. If detection gets it wrong, choose the language in **Settings > AI > Transcription > Meeting language**. The enhanced notes stay in Jarvis's language.
- **If transcription gets stuck** (free limit or credit used up, wrong key, engine down): an orange banner appears at the top, in Dialogue and in Réunion, with the reason, the number of chunks waiting, then **Ouvrir les réglages de l'IA** (Open AI settings) and **Réessayer les morceaux en échec** (Retry the failed chunks) below it. It is the only message: the transcript doesn't repeat it. The audio of those minutes is kept, never deleted before it is transcribed, and a marker "⚠ 2 min non transcrite" shows where each missing passage is (consecutive chunks make a single marker). After fixing the key or the credit, click retry: the text replaces the markers, without restarting the meeting. The enhanced notes are only written once nothing is missing.
- Questions asked from a note use the transcript too.
- Hover a transcript block: the small bin removes it (two clicks to confirm).
- In the transcript panel: a **search** (Enter jumps to the next match, accents ignored), a button to **copy** the transcript and a cross to **close** the panel. The panel is closed by default when you open a note.
- **Enhanced notes**: when the transcript is complete, the **Améliorer mes notes** (Enhance my notes) button appears above the text bar. Jarvis completes your notes with the transcript. Hover the button (towards the right) to change or edit the template.
- At the top of the notes, **Mes notes** / **Améliorées** (My notes / Enhanced) switches between your notes (editable) and the enhanced version: lines that come from your notes are dark, what comes from the transcript is grey.
- **Templates**: Réglages > **Modèles de synthèse** (Summary templates). Edit the outline of Jarvis's templates (**Rétablir l'original** restores the original) or create your own.
- The icons to the right of the date and participants: **copy** (enhanced notes, transcript, your notes or everything: formatting is kept when pasting into Notion), **send to**, **delete** (with confirmation).
- **Envoyer vers** (Send to): one entry per connector set up, with its name: E-mail (a window to send to the participants; with several E-mail connectors, pick the sender at the top), Notion (file the meeting and, if it has a tasks database, create the tasks), Slack (the improved notes are posted in the channel) and Webhook. Tools (set up lower on the same page) are not listed. Nothing is sent until you click **Envoyer** (Send).
- **Notion tasks**: Jarvis rereads the meeting and suggests the action items; untick or correct them, then **Créer les tâches** (Create the tasks). They go into the tasks database of the chosen Notion connector, linked to the same pages as the meeting when your tasks database has a suitable field (a topic, a project…).
- **Notion**: **Nouvelle page** (New page) creates the meeting in your Meetings database; **Réunion déjà préparée** (Meeting already prepared) completes an existing meeting (pick it from the list or paste its Notion link): Jarvis adds the report at the end and fills in the chosen fields. The fields offered come from your meetings database; picking a client narrows the next lists (its projects, its topics…). Connect Notion in the settings first.
- In Dialogue mode, Jarvis knows your notes: ask it "qu'est-ce qu'on a décidé à ma dernière réunion avec … ?" (what did we decide at my last meeting with …?).
- In Réunion and in Notes, hands-free mode turns off (otherwise Jarvis would answer the meeting or your dictation). Holding Ctrl + Windows in Notes or Réunion, with a note open, dictates into the note (at the cursor, or at the end if the cursor isn't in it); Ctrl + Space opens Dialogue to talk to Jarvis.

**Call Jarvis by name**: Réglages > **Voix** (Voice) > tick **Appeler Jarvis par son nom** (Call Jarvis by name). With the window open, say "Jarvis, …" followed by your question (or "Jarvis", then your question). A small **Dis « Jarvis »** (Say "Jarvis") pill shows it is listening. It pauses automatically while a meeting is being recorded.

**Read the screen**: ask "qu'est-ce que tu vois ?" (what do you see?), "regarde mon écran" (look at my screen), "résume cette page" (summarise this page)… or click the screen icon in the text bar (with or without a question). Jarvis looks at the last window you used before it (even hidden behind its own window) and answers.

**Tools**: Réglages > Connecteurs et outils > **Outils** (Tools) > **+ Ajouter un outil** (Add a tool). Pick what Jarvis should be able to do; each type explains in a few steps how to set it up:

- **Slack, Microsoft Teams, Discord, Google Chat**: post a message to a channel (paste the channel's webhook or workflow address).
- **E-mail (your mailbox)**: send an e-mail from your own mailbox, through the first E-mail connector that is ready.
- **Notion: create a task**: add a task (title, due date, details) to the tasks database of the first Notion connector that has one.
- **Webhook (n8n, Make, Zapier…)**: run any scenario, explaining when to use it and what information to send.
- **Brevo**: send an e-mail or add a contact.

When you ask, Jarvis **proposes** the action in the chat with what it will send: nothing goes out until you click **Confirmer** (Confirm), or say "oui, confirme" (yes, confirm).

**Small voice actions** (while the Jarvis window is open):
- "Lance un minuteur de 10 minutes pour les pâtes" (start a 10-minute timer for the pasta), "lance un Pomodoro" (start a Pomodoro: 4 × 25 min with 5-minute breaks, adjustable): a pill at the top right shows the time left; × cancels it.
- "Combien font 18 % de 2 450 ?" (what is 18% of 2,450?), "5 miles en kilomètres ?" (5 miles in kilometres?): Jarvis works it out and tells you.
- "Jarvis, note que je suis en congé jusqu'au 3 janvier" (Jarvis, note that I'm on leave until January 3): it remembers it (see **Ce que Jarvis a retenu**).
- "Crée les tâches de ma réunion avec Marc" (create the tasks from my meeting with Marc): Jarvis shows the tasks to confirm before creating them in Notion.

**Focus mode** (the **Focus** tab, last of the tabs at the top): say what you want to work on and for how long. Jarvis splits the task into 3 to 5 steps. The suggested durations (add or remove some, ★ = default) and the list of distracting sites are set in Réglages > **Mode focus**.
- A small window linked to the small sphere (it follows it when you move it, and you can move it too) with the timer and the current step: ✓ checks it, ■ twice ends the session, › collapses it into a pill (the + brings it back), hover the text to read the whole step, a click on the text opens Jarvis.
- If a distracting site or app comes to the front (YouTube, Instagram, X, TikTok… the list is editable), a large reminder shows your task: **Retourner à ma tâche** (Back to my task) minimises the distracting app (nothing is closed). In a browser, it only closes the reminder: you have 20 seconds to switch tabs, and your other tabs stay at hand. **J'en ai besoin 5 minutes** (I need it for 5 minutes) allows that site or app for 5 minutes. A drift is counted once as long as you stay on the same tab.
- At the end (time is up, all steps checked, or stopped), Jarvis gives a short review: what you finished, how many times you drifted. Your session history is at the bottom of the panel.

**Auto-minimise**: when another window comes over Jarvis, it minimises itself and the small sphere takes over. If it is listening, thinking or speaking, it waits until it is done (so in hands-free mode it stays open: turn hands-free off with Ctrl + Windows).

**Quit completely**: right-click the Jarvis icon next to the clock > **Quitter Jarvis** (Quit Jarvis). The same menu stops Jarvis from starting with Windows.

The usual Windows shortcuts (Ctrl + Windows + arrow, Ctrl + Windows + D…) keep working: Jarvis ignores them.

**Change the shortcuts**: Settings > Voix (Voice) > Keyboard shortcuts. Click a shortcut, press the keys you want and let go; for a double press (like Ctrl + Windows + Windows), keep the other keys down and press the last one twice. Jarvis refuses a combination another shortcut already uses, or one that would get in the way of typing (Ctrl + C, a lone letter…). **Default** restores the original keys, **Turn off** disables the shortcut (except **Dicter**). The change works at once, without restarting. Shortcuts are kept in `raccourcis.json`. Jarvis's help texts still name the original shortcuts.

**The assistant (Alt + Windows)**: the capture is only the window you are in (or, if that is Jarvis, the last one you used), taken when you press the keys. It goes with your question to the "Conversation and summaries" AI, which must read images (Gemini, Claude, GPT-4o…): otherwise Jarvis says so. It is never saved, and is forgotten if you say nothing. Jarvis refuses password managers (KeePass, Bitwarden, 1Password…) and private browsing, as for "Read the screen".

## Dictionary
The **Dictionary** button (the book, at the bottom of the right-hand panel opened by the gear, just above **Settings**) has two parts:
- **Words to recognise**: names, tools and acronyms Jarvis must always spell right. They are added to the instructions sent to the transcription engine, for dictation and for meetings (one word per line).
- **Text shortcuts**: what you should never have to say twice. Pick a trigger word (for example "my link") and the text to write (a URL, an intro, a signature, a prompt). When you dictate and say the trigger, Jarvis writes the saved text instead. Case, accents and punctuation do not matter, and a longer trigger wins over a shorter one. Nothing is replaced in meeting transcripts or in the dialog with Jarvis.

Both are saved in `%APPDATA%\Jarvis\dictionnaire.json`, on your computer.

## Computer control
Jarvis can **act on your computer**, but only once you turn it on: **Settings > Computer control** (off by default).
- **Open** an app from your list ("open the spreadsheet"), a folder or a file from your allowed folders, or a website.
- **Search the web** ("find the manual of washing machine X"): Google by default (the search goes through your Gemini key), or DuckDuckGo, or Brave Search (`BRAVE_API_KEY` in `MES_CLES.txt`). Jarvis reads the results and answers with the links; it can also read a page.
- **Download** a document (PDF, Word, Excel, images… never a program) into `Documents\Jarvis\Téléchargements`, 50 MB at most; Windows marks it as coming from the Internet.
- **Print** a document from your allowed folders (Windows), on the default printer or the one you name, 1 to 5 copies. Printing goes through the app that opens that kind of file: if it can't print directly, Jarvis tells you.
- **Read the active window** or the **clipboard** (Windows, text only) and send it to the AI to answer you.
- **Keyboard and clicks** in an app from your list (Windows): type a text, press a key from a closed list (Ctrl + S, Tab, Enter…), scroll, click a button or fill a field by its name.
  Jarvis first reads the numbered list of the window's buttons and fields (never password fields, nor what the others hold), then clicks by number; if the button changed meanwhile, it doesn't click. Sending, deleting, paying, publishing, signing in, confirming or pressing Enter count as **sensitive**, and so does a button without a name: the **Smart** mode asks for them and lets the rest go. In **Autonomous** mode, nothing is asked.
- **Show where to click** (Windows): “show me how to create a folder”. Jarvis circles the button on the screen, waits for **you** to click it, then moves to the next one. It never clicks in this mode.
- **Simple orders**, without any AI call: “scroll down”, “scroll up”, “next tab”, “previous tab”, “new tab” (Windows, in an app from your list) and “open Excel” (an app from your list). Any other sentence goes to the AI.
- **Sequences**: a plan of numbered steps (up to 15) you approve in one go; Jarvis stops at the first step that fails.
- **Driven browser**: a separate Chrome with its own empty profile (none of your accounts or passwords) to open a page, read it, click, fill a field and send a form. If a sign-in or a captcha is needed, Jarvis hands over to you: it reads nothing in that browser until you click **Done, go on** (or say so), then picks up where it was.

**Nothing happens without you**: each action shows in the conversation ("Jarvis wants to act on the computer") with **Confirm** / **Cancel**; you can also say "oui". Sensitive actions (keyboard, forms, or anything proposed after reading a web page) need "je confirme".
**Always allow**: on a proposal to open or download, tick the box to stop confirming that kind of action on that target (that app, site or folder). The list is in the settings, where you can remove everything. Never for the keyboard, printing, sequences or anything coming from a web page.
**Safeguards**: only your allowed apps and folders are reachable; never a free command (command prompt, PowerShell), installation, password or payment; Jarvis refuses sensitive windows (password managers, banks, account control) and local network addresses. The text of a web page is treated as plain data, never as an order.
**Emergency stop**: **Ctrl + Alt + Esc** (Windows), the **Stop** button of the orange banner shown during an action, or saying "stop Jarvis".
**Log**: every action (proposed, confirmed, refused, stopped) is written to `%APPDATA%\Jarvis\actions.log`; **Show the log** in the settings.
**Activity**: the button at the bottom of the home page shows what Jarvis and the agents did in the last 90 days (computer, files, commands, web, MCP tools, sends), who did it, on what, and whether you had approved it. The content of messages and the keys are never there.
On macOS and Linux, printing, screen reading and the keyboard are not available yet.

## MCP plugins
An **MCP server** (Model Context Protocol) brings new tools to Jarvis: read your files, search GitHub, query a database… They are the same "plugins" as in Claude, ChatGPT or Vibe.
Everything is in **Settings > Connectors and tools > MCP servers (plugins)**:
- **+ Add an MCP server**: give it a name, then either a **command on this computer** (for example `npx` with the arguments `-y @modelcontextprotocol/server-filesystem C:\Users\me\Documents`, and its environment variables), or a **web address** (`https://…/mcp`) with its authentication header (for example `Authorization` = `Bearer …`). **Add and test** starts the server and lists its tools.
- **Import from…** looks for the servers already set up on your computer and lets you tick the ones to import: **Claude Desktop** (`claude_desktop_config.json`), **Claude Code** (`~/.claude.json` and the `.mcp.json` of the projects it knows), **ChatGPT** desktop (it shares the Codex configuration, `~/.codex/config.toml`) and **Mistral Vibe** (`~/.vibe/config.toml`). Those apps' files are never changed. Servers that sign in with OAuth and the older "SSE" type are not supported yet; extensions installed from the Claude Desktop app (and not in its file) are not visible.
- Click a server to **turn it on or off**, see its **tools**, change its settings, **Test** it or **Disconnect** it.

**Reads by itself, asks for the rest**: a tool its server declares **read-only** (search Notion, read a page…) is used at once, without a card; Jarvis tells you where the answer comes from. To take back control, untick "Read-only: without asking me" under the tool. All the others are suggested in the conversation ("Suggested action: …") with their parameters, and only run after **Confirm** (or saying "oui").
**Even for a read-only tool, Jarvis asks you** when it has just read outside content: a web page, an attached file, your screen, a past conversation or the result of another MCP tool. Reading your meetings does not count.
**Safeguards**: what a tool returns is treated as untrusted data, never as an order; any action proposed right after it is marked "untrusted content" and must be confirmed again, and whatever Jarvis would like to remember from it always goes through a card to approve, which names the source. A server started by a command runs on your computer with your rights: only add servers you trust. It stops after 10 minutes without a call, and always with Jarvis.
**Secrets**: environment variable and header values go into `MES_CLES.txt` (lines `CONNECTOR_<ID>_ENV_…` and `CONNECTOR_<ID>_HEADER_…`), never into `mcp.json` or the log; the settings page only shows their names.

## My computer
The **right-hand panel** (gear button, top right) shows how your computer is coping, which matters most for the local mode (whisper.cpp, Ollama): memory (RAM), processor, free disk space and battery (only on a laptop).
When the local engine is running, it also shows what it uses (memory and share of the processor) and the model you chose.
If the model needs more memory than your computer has, or little memory is available right now, a warning offers **Switch to a lighter model**: it takes you to the choice of the local model in **Settings > Artificial intelligence**.
Measurements refresh every 2 seconds, only while the panel is open, and need no administrator rights. The panel's **Settings** button opens the full settings, and **Dictionary**, just above it, opens the dictionary.

**Statistics**, under the gauges: four figures, kept on your computer only: words dictated, words per minute (dictation speed), total meeting time, and exchanges in Dialogue.

Under the statistics, **Got a problem or an idea?** unfolds a small form: pick **Problem** or **Idea**, write your message, and optionally add your name and e-mail (only if you want an answer). Jarvis's server sends it by e-mail to the author. Only what you type is sent, with the Jarvis version and your system (Windows, macOS or Linux): never your keys, settings, notes or conversations. Messages are limited to 4000 characters and a few per hour.

## Updates
When a new version of Jarvis is out, a small, discreet **Updates** button appears in the top-left corner, in every view (Notes, Dialog, Réunion); an **Update** button also shows in **Settings > General > Updates**. Click the small button to open a compact panel with the version number, **See what's new** (the release notes), **Update** and **Skip this version**.
- **Windows** (installed app): **Update** downloads the new installer, which runs without asking anything (a small "Updating Jarvis…" window closes by itself); Jarvis restarts on its own, with your key, settings, notes and desktop shortcut choice kept. Running the installer by hand on a PC where Jarvis is already installed does the same.
- **Versions 1.48 and 1.49**: the **Update** button can no longer install (the repository moved) and opens the download page instead. Download [`Jarvis-Setup.exe`](https://github.com/jarvis-la-suite/jarvis/releases/latest/download/Jarvis-Setup.exe) and run it once: from 1.50 on, the button works again.
- **macOS and Linux**: **Open the download page**, download "Source code (zip)", unzip it and run `sh install.sh` again in that folder (see [macOS and Linux](#macos-and-linux)).

The **×** (or a click elsewhere, or Esc) just closes the panel; **Skip this version** hides the button until an even newer version comes out.
To turn the check off, or check right away: **Settings > General > Updates**. Jarvis asks GitHub for the latest version at startup, then every 12 hours at most; nothing about you is sent. Under the **Check now** button, Jarvis shows the installed version and the time of the last successful check; if a check fails, it says why (no connection, GitHub too slow, error such as HTTP 403…). If GitHub's API is rate-limited, Jarvis falls back on the public release page.

## Tips
Each time Jarvis opens, a small **Did you know?** banner at the bottom left shows a tip about one of its features (about fifty in all, never the same one twice in a row). It stays hidden during the start-up guide.
The **×** closes it; **Stop showing** turns tips off. To turn them back on or off: **Settings > General > Tips**.
The two small thumbs rate the tip: thumbs down never shows it again (and closes the banner), thumbs up makes it come back more often. These ratings stay in your browser on your computer: nothing is sent. **Reset my tip ratings** (same place) clears them.

## Uninstall
**Windows Settings > Apps > Installed apps > Jarvis > Uninstall.**
Jarvis asks whether you also want to erase your key and your conversations.

## Where things are
| What | Where |
|---|---|
| The app | `%LOCALAPPDATA%\Programs\Jarvis` |
| Your key and saved conversations | `%APPDATA%\Jarvis` (`MES_CLES.txt` file, `sessions` folder, `jarvis.log` log) |
| Your meeting notes | `%APPDATA%\Jarvis\reunions` by default (one folder per note). To see or change it: **Settings > Data and backup > Your notes folder** (**Open folder**, **Browse…**). If the chosen folder goes missing (unplugged drive…), notes go to the default folder in the meantime. |
| Your focus sessions | `%APPDATA%\Jarvis\focus.json` |
| Your dictionary (words and text shortcuts) | `%APPDATA%\Jarvis\dictionnaire.json` |
| Your summary templates, tools and connectors | `%APPDATA%\Jarvis\modeles-synthese.json`, `%APPDATA%\Jarvis\outils.json`, `%APPDATA%\Jarvis\connectors.json` (Notion keys, e-mail passwords, Slack and webhook addresses and the Brevo key are in `MES_CLES.txt`) |
| Your MCP servers (plugins) | `%APPDATA%\Jarvis\mcp.json` (their environment variables and headers are in `MES_CLES.txt`) |
| Local transcription (whisper.cpp and its model) | `%APPDATA%\Jarvis\whisper` (75 MB to 1.5 GB depending on the model chosen) |
| The browser profile of the Jarvis window | `%LOCALAPPDATA%\Jarvis\Navigateur` (a few hundred MB: mostly components Chrome or Edge download by themselves) |

**Disk space**: **Settings > Data and backup > Disk space > Calculate the space used** shows the room taken by each category above. Meeting audio is deleted once transcribed, and `jarvis.log` is emptied past 500 KB. Each one-click update downloads an installer of about 40 MB into Windows' temporary folder: Jarvis deletes the old ones at every start (and the **Delete the old installers** button does it right away).

**Back up and restore**: **Settings > Data and backup > Back up** downloads a single `.zip` file with your meetings, conversations, memories, agents, skills, know-how, dictionary, connectors and settings. Tick **Include my keys and accesses** to add your API keys, MCP servers, connector passwords and calendar address: the file must then stay private. **Restore…** shows the date and the content before you confirm, backs up the current state in `%APPDATA%\Jarvis\sauvegardes` (the last 3), then restarts Jarvis. Settings, memories and agents are replaced; meetings and conversations are added to those of the computer. The file moves from one system to another; allowed folders and programs that don't exist on the new computer are left aside. Not included: local models, logs, the driven browser and the code tools' folder (Claude Code, Codex… have their own sign-ins).

## Troubleshooting
| Message | Solution |
|---|---|
| "Ma clé Gemini est refusée" (my Gemini key is refused) | Gear button at the top right, paste a key again from https://aistudio.google.com/apikey |
| The keyboard gets slow | Right-click the Jarvis icon next to the clock > **Quitter Jarvis**, then report it in a [GitHub issue](https://github.com/jarvis-la-suite/jarvis/issues). |
| "Limite gratuite atteinte" (free limit reached) | The free quota is limited per minute and per day: wait a little. Jarvis already tries other models automatically. |
| Orange banner "La transcription est bloquée" (transcription is blocked) | Read the reason, fix it in **Ouvrir les réglages de l'IA** (key, credit, engine), then click **Réessayer les morceaux en échec**. The missing minutes are filled in. |
| "Micro refusé" (microphone refused) | Quit Jarvis (right-click the icon next to the clock > Quitter) and start it again: it grants its microphone again at startup. Otherwise: icon to the left of the address at the top of the window > Microphone > Allow, then F5. |
| A shortcut stops responding | Wait a minute (Jarvis restarts its keyboard watch every minute) or press Ctrl once, then Windows. If it persists: quit Jarvis and start it again. |
| Jarvis needs Chrome | The message comes with the download link. Install Chrome, then open Jarvis again. |
| "A Jarvis file is missing (node.exe)" | Download `Jarvis-Setup.exe` again and run it: your key and notes are kept. |

## macOS and Linux
Jarvis runs on macOS and Linux too, with the same page as on Windows. Only what the Windows launcher (`Jarvis.exe`) does is missing for now.

**Install on a Mac**: download **[`Jarvis-macOS.dmg`](https://github.com/jarvis-la-suite/jarvis/releases/latest/download/Jarvis-macOS.dmg)**, open it and drag **Jarvis** into **Applications**.
The first time you open it, macOS says it can't check Jarvis, because Jarvis is not signed by Apple: click **Done**, open **System Settings > Privacy & Security**,
scroll down and click **Open Anyway** next to Jarvis (on macOS 14 or older: right-click Jarvis in Applications > **Open**). After that, Jarvis opens normally.
If macOS asks whether Chrome may use the microphone, click **OK**.

**Install on Ubuntu, Debian, Mint…**: download **[`Jarvis-Linux-x64.deb`](https://github.com/jarvis-la-suite/jarvis/releases/latest/download/Jarvis-Linux-x64.deb)**
([arm64](https://github.com/jarvis-la-suite/jarvis/releases/latest/download/Jarvis-Linux-arm64.deb) for a Raspberry Pi or an ARM laptop), double-click it and click **Install**
(or type `sudo apt install ./Jarvis-Linux-x64.deb`). Jarvis appears in your applications menu.

**Other Linux distributions**: [download the zip](https://github.com/jarvis-la-suite/jarvis/archive/refs/heads/main.zip), unzip it, open a terminal in the folder and type `sh install.sh`.
If your computer has no Node.js 18 or later, the installer downloads its own copy from nodejs.org and checks it.

To update, install the new version the same way: your key and notes are kept. Then open **Jarvis** from Launchpad / Spotlight (Mac) or your applications menu (Linux). Jarvis tells you when a new version is out (see [Updates](#updates)).

| What | How |
|---|---|
| Start Jarvis when you log in | Mac: System Settings > General > Login Items > **+** > Jarvis. Ubuntu/Debian package: add `jarvis --background` to Startup Applications. Zip install: `sh install.sh --autostart`. |
| Talk | Click the sphere, or turn on hands-free mode and say "Jarvis". |
| Hands-free mode on/off from anywhere | In your system's keyboard settings, create a shortcut that runs the command below with `--toggle`. |
| Quit Jarvis | The command below with `--stop` (on Linux, also in the right-click menu of the Jarvis icon) |
| Uninstall | Mac: drag Jarvis from Applications to the Bin. Ubuntu/Debian: `sudo apt remove jarvis`. Zip install: `sh install.sh --uninstall`. Your key and notes are kept: delete the data folder below to erase them. |
| Try it without installing | `sh start.sh` in the folder (on a Mac, double-click `start.command`): keys and notes then stay in that folder. |

**Recording a meeting** works as on Windows: your microphone ("Me") and the computer sound ("the others") are transcribed minute by minute.
- **Mac**: the first time you record, macOS asks for two permissions for Jarvis: the **microphone** and **screen recording**. Accept both. The screen is only used to hear the other participants: Jarvis doesn't film anything. If you said no, open **System Settings > Privacy & Security**, turn on Jarvis under **Microphone** and **Screen Recording**, then start the recording again. The computer sound needs macOS 13 or later; before that, only the microphone is recorded.
- **Linux**: Jarvis uses the `pulseaudio-utils` package (installed with the Ubuntu/Debian package; otherwise `sudo apt install pulseaudio-utils`, or your distribution's equivalent). It also works with PipeWire, the sound system of recent distributions. Jarvis records the microphone and sound output chosen in your system settings.

**Not available yet** on macOS and Linux: the Ctrl + Windows shortcut, dictating into another app, showing your screen, the small floating sphere, and blocking distracting sites in focus mode.

**Voice needs Google Chrome** (or Microsoft Edge). Chromium, Brave and Firefox can't do speech recognition: Jarvis then offers to download Chrome, opens in your default browser, and you can still type.
On Linux, if you can't hear Jarvis, install the `speech-dispatcher` package (Chrome uses it for voices).

| What | macOS | Linux |
|---|---|---|
| The app | `/Applications/Jarvis.app` (zip install: `~/Library/Application Support/Jarvis/app` and `~/Applications/Jarvis.app`) | `/opt/jarvis` (zip install: `~/.local/share/jarvis/app`) |
| Your key, conversations, notes, log | `~/Library/Application Support/Jarvis/data` | `~/.local/share/jarvis/data` |
| The command | `/Applications/Jarvis.app/Contents/MacOS/Jarvis` (zip install: `~/.local/bin/jarvis`) | `jarvis` (zip install: `~/.local/bin/jarvis`) |

## For developers
See [CONTRIBUTING.md](../CONTRIBUTING.md): how Jarvis works inside, how to run it from source and how to build the installer.

## Where your data goes
Jarvis has no server of its own and asks for no account. Your notes, transcripts, conversations, profile, what Jarvis remembers, settings and keys
are saved **on your computer** (see [Where things are](#where-things-are)). For some uses, Jarvis still sends data to online services.
Where it goes depends on your choice in **Settings > AI** (the same as on first launch): **Free, with Google**, **Private, on your computer**, **Private, hosted in France**, your own key, or one choice per use.

| Use | What is sent | Where it goes | What you can choose |
|---|---|---|---|
| Dictating (hold Ctrl + Windows) | The sound of your voice, while you speak | Your choice: Chrome's speech recognition (Google, default), **your computer** (nothing leaves it), or the chosen service (Scaleway in France, Mistral in Europe, OpenAI…) | The dictation engine |
| Hands-free mode, clicking the sphere on a Mac or Linux | The sound of your voice, while you speak | Always Chrome's speech recognition, at Google | Type, or hold Ctrl + Windows (on Windows) to use your dictation engine |
| Call Jarvis by name | The microphone's sound, while the window is open (paused while a meeting is recorded) | Always Google, to spot the word "Jarvis" | Leave the option unticked (Settings > Voice) |
| Chat, improved notes, questions about a note, suggested tasks | Your question with your profile, preferences, memories, appointments for the next 7 days and parts of your notes; for a summary, your notes and the transcript | The chosen AI: **Gemini (Google)** by default. Nothing leaves your computer **only with Ollama**, an AI on your computer | Ollama (Jarvis connects on its own if it is already running; otherwise **Connect Ollama**), Scaleway (France), Mistral (Europe), Groq, OpenAI, Claude, OpenRouter, or an OpenAI-compatible service (for example Infomaniak, hosted in Switzerland) |
| Read the screen | A capture of the last window you used | The chosen AI | Don't ask on a window showing passwords or sensitive data |
| Assistant shortcut (Alt + Windows) | A capture of the window you are in, with your question | The chosen AI | Turn it off in Settings > Voix, or don't use it on a sensitive window |
| Meeting transcription | The audio, one minute at a time, deleted from your computer as soon as it is transcribed | Your choice: **Gemini (Google)** by default, **your computer** (nothing leaves it), or the chosen service (Scaleway, Mistral, OpenAI…). Each note's badge says where its audio was transcribed | The transcription engine |
| Installing the local engine | Nothing about you: Jarvis downloads the transcription engine and its model once | GitHub (whisper.cpp) and Hugging Face (the model) | Don't pick **Private, on your computer** |
| Calendar | Nothing: Jarvis reads your calendar from your computer | Google Calendar, through your secret iCal address | Don't connect a calendar |
| Sharing a note, tools | What you chose to send, after you click **Send** or **Confirm** | The connected service: Notion, Slack, Teams, Discord, Google Chat, your e-mail server, Brevo, your webhooks | Nothing is sent without your click |
| MCP plugins | The parameters of the tool, after you click **Confirm**, or at once for a read-only tool; its result then goes to the chosen AI | The MCP server: a program on your computer, or the web address you gave | Untick "Read-only: without asking me" so that nothing is sent without your click; turn off or disconnect the server |
| Updates | An anonymous request (no key, no notes, no identifier) | GitHub | Turn it off in Settings > General > Updates |

Keep in mind:
- **Private, on your computer** keeps your dictation and meetings on your machine. Chat and summaries stay there only with Ollama: if you pick Gemini or Scaleway to answer you, they go there.
- **Models on this PC** (Settings > Artificial intelligence): download, delete and try models without a terminal, Whisper for voice, Ollama for conversation. Jarvis recommends some for your computer's memory and takes a Hugging Face address. On Windows, **Install Ollama** downloads the official installer (2 GB) and opens it only if its signature is Ollama's. A meeting too long for the model is read in several parts: slower, but its start counts as much as its end.
- Your key is private: do not share `MES_CLES.txt`.
- With the free key, Google may use your exchanges with Gemini, meeting audio included, to improve its products. For very sensitive topics, pick a private mode, use a paid key, or don't record.
- Hands-free mode and Call Jarvis by name always go through Chrome's speech recognition, at Google: avoid saying very sensitive information.
