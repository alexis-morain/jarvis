<div align="center">

<img src="docs/screenshots/sphere.png" alt="Jarvis" width="200">

# Jarvis

**Meeting notes and summaries, with no bot in the call**

Jarvis listens to the meeting from your computer, writes down who said what, and offers a clear summary at the end

<a href="https://github.com/jarvis-la-suite/jarvis/releases/latest/download/Jarvis-Setup.exe"><img src="https://img.shields.io/badge/%E2%AC%87%20Windows-6c3fe8?style=for-the-badge" alt="Download for Windows" height="44"></a>&nbsp;<a href="https://github.com/jarvis-la-suite/jarvis/releases/latest/download/Jarvis-macOS.dmg"><img src="https://img.shields.io/badge/%E2%AC%87%20macOS-6c3fe8?style=for-the-badge" alt="Download for macOS" height="44"></a>&nbsp;<a href="https://github.com/jarvis-la-suite/jarvis/releases/latest/download/Jarvis-Linux-x64.deb"><img src="https://img.shields.io/badge/%E2%AC%87%20Linux-6c3fe8?style=for-the-badge" alt="Download for Linux (Ubuntu, Debian, Mint)" height="44"></a>

Jarvis is completely free, and meant as a digital commons. I build it in my spare time, for my own use, and I'm sharing it with everyone.

Works with Zoom, Meet, Teams… and even in person! Your notes are saved on your computer, and with the right AI settings you can count on full privacy ([where your data goes](#where-your-data-goes))

[Lire en français](README.fr.md)

</div>

![Meeting notes completed by Jarvis from the transcript](docs/screenshots/note.png)

## Stop choosing between listening and taking notes

In a meeting you do two jobs at once. You listen, you answer, you think… and you try to write.
So either you take notes and drift out of the conversation, or you stay in it and your notes have gaps.
Then it takes another half hour to clean them up, work out who promised what, and send the recap.

Tools that do this for you usually send a **bot into the call**: "Notetaker has joined the meeting".
It makes people guarded, some companies block it, it doesn't work around a table, and it quickly costs $15 to $30 a month.

**Jarvis works differently.** It runs on your computer and listens to what you already hear: your microphone and your computer's sound.
Nobody extra in the meeting. You stay with the people, Jarvis handles the rest.

## Who it's for

Anyone whose days are made of meetings:

- **Freelancers, consultants, coaches**: back-to-back clients, you want to be fully present and remember what was said last time.
- **Managers and project leads**: team meetings, one-on-ones, steering committees. Decisions and tasks stop slipping through the cracks.
- **Sales and recruiters**: every call ends with a clean recap, ready to paste into your CRM or Notion.
- **Non-profits, local councils, students**: meeting minutes without appointing a note-taker.

## What changes for you

| Before | With Jarvis |
|---|---|
| You write while they talk, and lose the thread | You look at the person, and jot three keywords if you like |
| Patchy notes only you can read | A clear recap: decisions, next steps, who does what |
| 30 minutes of clean-up after every meeting | One click on **Improve my notes** when you hang up |
| "What did we decide again?" | Ask Jarvis, it finds the answer in your meetings |
| An unknown bot in the participant list | Nobody extra in the call |
| One more subscription | Free |

## How it works

1. **Start a note** when the meeting begins, in one click from your calendar or with **+ New note**.
   Jarvis records two tracks: your microphone (you) and your computer's sound (the others). It works with any video-call app, and in person with just the microphone.
2. **Stay in the conversation.** The transcript is written live, telling the speakers apart.
   If you like, type a few keywords: Jarvis uses them to know what matters to you.
3. **At the end, click Improve my notes.** Jarvis completes your notes with the transcript, following the template you choose
   (meeting, client check-in, coaching session, discovery call… or your own). What you wrote stays dark, what it adds is grey.
4. **Share in one click**: to Notion, Slack, Teams, Discord, Google Chat, by e-mail or to your CRM. Jarvis also suggests the tasks to create.

<table>
<tr>
<td width="50%"><img src="docs/screenshots/notes-home.png" alt="Upcoming meetings and past notes"><br><b>All your meetings in one place</b>: the next ones from your calendar, the past ones with their notes.</td>
<td width="50%"><img src="docs/screenshots/transcript.png" alt="Live transcript of a meeting"><br><b>A live transcript</b> you can search, copy, or ask questions about.</td>
</tr>
</table>

## Example: your client meetings become your content

Camille is a coach. She runs session after session and starts a Jarvis note for each one.

- **During the session**, she really listens, without writing. Jarvis keeps everything, word for word.
- **Afterwards**, she has made her own summary template with a **"Verbatims"** section: in every recap, Jarvis picks out her client's exact words,
  how she describes what holds her back, what she wants, what has changed.
- **At the end of the month**, she asks Jarvis: "What words do my clients use to talk about their lack of confidence?"
  It finds them in her meetings, and she uses them to write her LinkedIn and Instagram posts, in her clients' words rather than her own jargon.

Her clients see themselves in her posts, because those are their own words.
The same idea works for a sales page, a newsletter or a sales pitch.
*(Keep the verbatims anonymous, and ask your clients before quoting them.)*

## No bot, but no secrets

Jarvis doesn't show up in the participant list. That's more comfortable for everyone, but it means telling people is up to you.
**Just say at the start that you're taking notes with Jarvis**, and ask for their consent: in many countries it's the law.

What happens to the sound: each minute of audio is transcribed, then **deleted right away** from your computer. Only the text remains, saved on your machine.
By default, the audio is transcribed by Gemini (Google); with a free key, Google may use it to improve its products.
For confidential conversations, put **This PC** first for transcription (**Settings > AI**): your meeting audio no longer leaves your computer. The details, use by use, are just below.

## Where your data goes

Jarvis has no server of its own and you don't create an account. Your notes, transcripts, conversations, what Jarvis remembers about you and your keys
are saved **on your computer**, and nowhere else.

On first launch, you add one AI (Gemini, free, comes first). In **Settings > AI**, you add others and order their models
for each use: when one reaches its limit, Jarvis moves to the next. The "Where your data goes" box sums it up. Here is what leaves your computer, and where it goes:

| When you… | What is sent | Where it goes | What you can choose |
|---|---|---|---|
| **Dictate** (hold Ctrl + Windows) | The sound of your voice | Your choice: Chrome's speech recognition (Google, default), **your computer** (nothing leaves it), or the chosen service (Scaleway in France, Mistral in Europe, OpenAI…) | The dictation engine |
| **Talk hands-free or say "Jarvis"** | The sound of your voice | Always Chrome's speech recognition, at Google, whatever you chose | Type, or hold Ctrl + Windows to use your dictation engine |
| **Chat with Jarvis, improve your notes, ask about a meeting** | Your question, with your profile, memories, upcoming appointments and parts of your notes; for a summary, your notes and the transcript | The AI you chose: **Gemini (Google)** by default. Nothing leaves your computer **only with Ollama**, an AI running on your computer | Ollama (Jarvis connects on its own if it is already running), Scaleway (France), Mistral (Europe), OpenAI, Claude, OpenRouter, or an OpenAI-compatible service (for example Infomaniak, hosted in Switzerland) |
| **Record a meeting** | The audio, one minute at a time, deleted once transcribed | Your choice: **Gemini (Google)** by default, **your computer** (nothing leaves it), or the chosen service (Scaleway, Mistral, OpenAI…). Each note shows where its audio was transcribed | The transcription engine |
| **Connect your calendar** | None of your notes: Jarvis reads your calendar | Google Calendar, through your secret iCal link | Don't connect a calendar |
| **Share a note or confirm an action** | What you chose to send, after your click | The service you connected: Notion, Slack, Teams, Discord, Google Chat, your mailbox, Brevo or your webhook | Nothing is sent until you click **Send** or **Confirm** |

**This PC** (Jarvis's own transcription engine, installed from **Settings > AI**) transcribes your dictation and your meetings without sending anything. Chat and summaries stay on your computer only with Ollama:
if you pick Gemini or Scaleway to answer you, they go there. The first time, Jarvis downloads the transcription engine (from GitHub) and its model (from Hugging Face); nothing about you is sent.

To check for updates, Jarvis also sends an anonymous request to GitHub (no key, no note). You can turn it off in **Settings > General**.

**With a free Gemini key, Google may use what you send to improve its products.** For sensitive topics, transcribe on your computer,
use a paid key, or don't record.

## What does it cost?

Jarvis is free; only the AI services you connect can cost money. Amounts in dollars, checked in December 2026 on each provider's public
pricing page ([Gemini](https://ai.google.dev/gemini-api/docs/pricing), [Groq](https://console.groq.com/docs/models), [Mistral](https://mistral.ai/pricing/api/),
[OpenAI](https://developers.openai.com/api/docs/pricing), [Claude](https://claude.com/pricing), [ChatGPT](https://chatgpt.com/pricing/)) — check again whenever
prices change, they move often.

| Provider | 1 h meeting | A day of dialogue |
|---|---|---|
| Gemini, free key | $0 (within the free quotas) | $0 (within the free quotas) |
| Gemini, paid key (`gemini-3.8-flash`) | ≈ $0.10 | ≈ $0.08 |
| Groq (`whisper-large-v3-turbo` + `gpt-oss-120b`) | ≈ $0.04 | ≈ $0.01 |
| Mistral (Voxtral + Small 4) | ≈ $0.21 | ≈ $0.01 |
| OpenAI (`whisper-1` + GPT-6 Luna) | ≈ $0.37 | ≈ $0.01 |
| Claude, API key (Sonnet 5.5, transcription via Groq) | ≈ $0.09 | ≈ $0.20 |
| Claude Pro or ChatGPT Plus subscription (≈ $20/month) | $0 per call, within the usage limits | same |
| Ollama or This PC | $0 + electricity | $0 + electricity |

**The assumptions**: a one-hour meeting = one hour of audio transcribed + a summary (about 15,000 tokens read, 2,000 written); a day of dialogue = 30 exchanges
(about 50,000 tokens read, 10,000 written); audio counts for about 32 tokens per second at Gemini (an hour ≈ 115,000 tokens). The paid Gemini price is the
introductory price of `gemini-3.8-flash` ($0.75 / $3.75 per million tokens), twice that from January 2027. Groq transcribes for free within its daily quotas.
Claude does not transcribe audio: the transcription goes through another service (Groq here, $0.04). Subscriptions are paid monthly: used every day, they come
to ≈ $0.65 a day. On your computer (Ollama to answer, This PC to transcribe), the electricity of an hour of transcription is ≈ $0.05–0.10 (0.3 kWh); the price
of the computer itself is not counted. Free quotas and default models move: Jarvis uses others when one reaches its limit.

## And a voice assistant too

Between meetings, Jarvis stays within earshot:

- **Talk to it like a person**: hold **Ctrl + Windows**, ask, let go. It answers out loud.
- **Dictation stays dictation**: in Notes, hold **Ctrl + Windows** to write into the open note. Hold **Ctrl** and press **Windows twice** in another app or in Notes to dictate continuously until the next Ctrl + Windows press; in Dialog, the same double press turns on hands-free mode.
- **Get ready for meetings**: connect your Google Calendar, it tells you when a meeting starts and opens the note at the right time.
- **Find anything**: "what did we decide at my last meeting with Marc?"
- **Dictate anywhere**: into an e-mail, Notion, Word…
- **Bonus, focus mode**: say what you want to work on, and Jarvis splits the task into small steps and starts a timer.

<table>
<tr>
<td width="50%"><img src="docs/screenshots/dialog.png" alt="A conversation with Jarvis about the day's appointments"></td>
<td width="50%"><img src="docs/screenshots/agenda.png" alt="The calendar panel with the coming appointments"></td>
</tr>
</table>

Jarvis speaks **10 languages**: English, French, Spanish, Portuguese, Russian, Mandarin Chinese, Japanese, Hindi, Bengali and Arabic. Your meeting notes follow the language you pick.

## Get started in three steps

1. **Download Jarvis** with the button for your computer above, and open the file.
   - **Windows**: click **Install**. Windows may say it protected your PC, because Jarvis is not signed by a big company: click **More info**, then **Run anyway**.
   - **Mac**: drag **Jarvis** into **Applications**, then open it. The first time, macOS says it can't check Jarvis, because Jarvis is not signed by Apple:
     click **Done**, open **System Settings > Privacy & Security**, scroll down and click **Open Anyway** next to Jarvis (on macOS 14 or older: right-click Jarvis > **Open**).
   - **Linux** (Ubuntu, Debian, Mint…): double-click the file and click **Install** (or type `sudo apt install ./Jarvis-Linux-x64.deb`).
     For a Raspberry Pi or an ARM laptop, take the [arm64 package](https://github.com/jarvis-la-suite/jarvis/releases/latest/download/Jarvis-Linux-arm64.deb).
2. **Open Jarvis**. A short guide takes you through everything: your language, your first AI (Gemini, free with your Google account, or another one: Ollama on your computer, Mistral, OpenAI…),
   your microphone, and a voice test.
3. **Take your first note**: switch to **Notes** mode and click **+ New note** at your next meeting.

That's it: Jarvis brings everything it needs (Node.js included). For voice, it uses **Google Chrome** (or Microsoft Edge, already on every Windows PC):
if your computer has neither, Jarvis tells you and gives you the link. On Windows, Jarvis then starts with your PC and waits quietly next to the clock.
Everything Jarvis can do, step by step, is in the [user guide](docs/user-guide.md).

## On macOS or Linux

**Meetings are recorded on a Mac and Linux too** (your microphone and the computer sound). On a Mac or Linux you can also write your notes,
have Jarvis clean them up, share them, and use the voice assistant (click the sphere or say "Jarvis"), the calendar and focus mode.
Not there yet either: the **Ctrl + Windows** shortcut, dictating into other apps and showing your screen. Details in the [user guide](docs/user-guide.md#macos-and-linux).

**Other Linux distributions** (Fedora, Arch…): [download the zip](https://github.com/jarvis-la-suite/jarvis/archive/refs/heads/main.zip), unzip it, open a terminal in the folder and type `sh install.sh`.
It downloads its own copy of Node.js if your computer has none, and checks it. Add `--autostart` to start Jarvis when you log in;
`sh install.sh --uninstall` removes it (your notes are kept).

## Questions

**Is it really free?**
Yes. By default, Jarvis uses a free Gemini key from Google to transcribe and summarise, and Chrome's voice recognition. Transcribing on your computer is free too;
hosting in France is pay-as-you-go, billed by the provider. The free Gemini key has daily limits:
if one is reached during a meeting, the audio is kept and transcription resumes on its own later.

**Which video-call apps does it work with?**
All of them: Zoom, Google Meet, Microsoft Teams, Webex, WhatsApp, a phone call on your computer… Jarvis listens to your computer's sound, not to the app.
In person, your computer's microphone is enough.

**Can the other participants see it?**
No, no bot joins the call. That's why you need to tell them yourself and ask for their consent.

**Where does my data go?**
Your notes, transcripts and keys stay on your computer. By default, meeting audio goes through Gemini and your voice through Chrome (Google).
With **This PC** first in the lists, your dictation and meetings no longer leave your computer; chat doesn't either, if you use Ollama.
The details are in [Where your data goes](#where-your-data-goes).

**Can I use another AI?**
Yes: Google (Gemini), OpenAI, Anthropic (Claude), Mistral AI, Groq, OpenRouter, Ollama on your computer, or an OpenAI-compatible service (Scaleway in France, Infomaniak in Switzerland…).
In **Settings > AI**, you order their models for dictation, transcription and chat; Jarvis moves to the next one on its own when one reaches its limit.

![Choosing the AI in the settings](docs/screenshots/settings.png)

**Do I need to know how to code?**
No. If you are curious about how Jarvis works inside, or want to help, read [CONTRIBUTING.md](CONTRIBUTING.md). For what to do this week: [ROADMAP.md](ROADMAP.md). Roles and the path to becoming a maintainer are in [GOVERNANCE.md](GOVERNANCE.md).

**Something does not work?**
[Open an issue](https://github.com/jarvis-la-suite/jarvis/issues/new/choose) and describe what happened.

## Support Jarvis

Jarvis is free and open source, and it will stay that way. If it saves you time and you want to help keep it going, you can leave an optional pay-what-you-want donation (you choose the amount, even a small one): [Support Jarvis](docs/funding.md). Telling a friend or starring the project helps just as much.

## License

Free and open source under the [MIT license](LICENSE). Icons from [Lucide](https://lucide.dev) (ISC license).

## Code signing

Free code signing for the Windows installer provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/) (being set up). See the [code signing policy](docs/code-signing-policy.md).
