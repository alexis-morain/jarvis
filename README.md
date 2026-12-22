<div align="center">

<img src="docs/screenshots/sphere.png" alt="Nemos" width="160">

# Nemos Desktop

### Your AI, your data, your rules.

The personal assistant and meeting notetaker that replace the AI apps with no good reason to keep your life on their cloud.<br>
Free and open source, it's the alternative to Granola, Skydive (OpenAI) and Duet. No account to create: bring your API keys, your Claude or ChatGPT plan, or a model that runs at home.

<a href="https://github.com/nemos-suite/nemos-desktop/releases/latest/download/Nemos-Desktop-Setup.exe"><img src="https://img.shields.io/badge/%E2%AC%87%20Windows-6c3fe8?style=for-the-badge" alt="Download for Windows" height="44"></a>&nbsp;<a href="https://github.com/nemos-suite/nemos-desktop/releases/latest/download/Nemos-Desktop-macOS.dmg"><img src="https://img.shields.io/badge/%E2%AC%87%20macOS-6c3fe8?style=for-the-badge" alt="Download for macOS" height="44"></a>&nbsp;<a href="https://github.com/nemos-suite/nemos-desktop/releases/latest/download/Nemos-Desktop-Linux-x64.deb"><img src="https://img.shields.io/badge/%E2%AC%87%20Linux-6c3fe8?style=for-the-badge" alt="Download for Linux (Ubuntu, Debian, Mint)" height="44"></a>

<a href="https://github.com/nemos-suite/nemos-desktop/releases/latest"><img src="https://img.shields.io/github/v/release/nemos-suite/nemos-desktop?color=6c3fe8&label=version" alt="Latest version"></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-6c3fe8" alt="MIT license"></a>
<img src="https://img.shields.io/badge/data-on%20your%20disk-2ea44f" alt="Data on your disk">

[The six apps](#six-apps-on-your-computer) · [Get started](#get-started) · [Where your data goes](#where-your-data-goes) · [The Nemos suite](#the-nemos-suite) · [Questions](#questions) · [Website](https://nemos-suite.com) · [Lire en français](README.fr.md)

</div>

<p align="center">
  <img src="docs/screenshots/en/home.png" width="760" alt="The home screen: six apps (Meeting, Chat, Focus, Assistant, Dictation, Code) and the agents">
</p>

## Why local?

With most AI tools, your client meetings and whatever you dictate during the day end up on the servers of a handful of large companies, in an account you don't control. The day one of them changes its prices or its terms, your history is over there.

Nemos keeps everything on your disk and lets you pick who does the thinking: a model on your PC with Ollama, a French host like Scaleway, Mistral, OpenAI, Anthropic, or Gemini if you want to start without paying. Change your mind tomorrow, and your notes and memories stay put.

Since version 1.61, the app is written in Rust and no longer needs Chrome to show its window.

## Six apps, on your computer

| App | What it does | Instead of |
|---|---|---|
| **Meeting** | Listens to your call from your computer (or to the table, in person), tells your voice from the others and completes your notes at the end. No bot joins the call. | Granola, Otter, Fireflies |
| **Assistant** | Looks at the window you're working in to help you reply or write. If you turn on computer control, Nemos also opens your apps, fills in fields and clicks buttons. | Skydive, Duet |
| **Dictation** | Hold a shortcut (Ctrl + Windows on Windows) in any app and talk; the text arrives without the "ums". | Wispr Flow |
| **Chat** | Typed or spoken conversation. It can look things up in your meetings, your calendar and the tools you connected. | ChatGPT, Claude |
| **Code** | Runs Claude Code, Codex, OpenCode, Vibe or Antigravity in your folders, with a real terminal. | Juggling three windows |
| **Focus** | Cuts your task into small steps and starts the timer. | A kitchen timer and a sticky note |

Each app has its own job, and you can happily use just one. They share the services you connect once: Notion, Slack, Teams, Discord, Google Chat, Brevo, your email, Google Calendar. For everything else there are webhooks and MCP plugins, which Nemos can import from Claude Desktop, Claude Code, ChatGPT or Mistral Vibe.

You can also create your own agents, each with its role and its tools.

## Meetings, with no bot in the call

Most notetakers send a robot into the call, and everyone sees "Notetaker has joined the meeting". Nemos listens to what you already hear: your microphone for you, your PC's sound for the others. So it works with Zoom, Meet, Teams, a WhatsApp call, and around an actual table with just your laptop's microphone.

During the meeting, jot down three words if you feel like it. When you hang up, **Improve my notes** fills in the recap: what you wrote stays dark, what the AI adds from the transcript shows in grey.

<p align="center">
  <img src="docs/screenshots/en/note.png" width="760" alt="Improved meeting notes: what you wrote stays dark, what the AI adds is grey">
</p>

<table>
<tr>
<td width="50%"><img src="docs/screenshots/en/transcript.png" alt="Transcript of a meeting"><br>The transcript, to search or to question.</td>
<td width="50%"><img src="docs/screenshots/en/chat.png" alt="Answer to a question about a meeting"><br>"What did we decide with Northwind?", asked in Chat the next day.</td>
</tr>
</table>

You pick the recap template (client check-in, coaching session, discovery interview, or your own), then send it to Notion, Slack, Teams or by email.

Since nobody sees a robot in the participant list, telling people is up to you: say at the start that you're taking notes with Nemos, and ask if that's fine. In many countries it's required, and everywhere it's basic manners.

<details>
<summary><b>An idea for coaches: reuse your clients' own words</b></summary>

<br>

Picture Camille, a coach. Her recap template has a "Quotes" section, where Nemos collects her client's exact words after each session. At the end of the month, she asks in Chat: "What words do my clients use to talk about their lack of confidence?" She gets their phrasing back, and her LinkedIn posts sound like her clients instead of a coaching manual.

Keep the quotes anonymous, and ask before quoting anyone.

</details>

## An assistant that asks before it acts

Computer control is off until you turn it on, and at first Nemos asks for your go-ahead on every action. It only touches the apps and folders you allowed, never passwords, payments or installs. **Ctrl + Alt + Esc** stops everything.

You can then loosen the leash, one action at a time. The Activity screen keeps 90 days of what it did.

## Get started

Download the app with your system's button, then follow the guide: language (there are 12), models, microphone and shortcuts. Gemini comes first because it's free with a Google account; a Claude or ChatGPT plan already signed in on your computer works too. Then start with Meeting at your next appointment, or with Dictation if you only want a quick try.

Fair warning: the app isn't signed yet, so Windows and macOS will grumble the first time you open it.

<details>
<summary><b>Getting past the warnings, and what differs on Mac and Linux</b></summary>

<br>

- **Windows**: click **Install**. If Windows says it protected your PC, click **More info**, then **Run anyway**.
- **Mac**: drag **Nemos Desktop** into **Applications** and open it. When macOS says it can't check it, click **OK**, open **System Settings > Privacy & Security** and click **Open Anyway** (on macOS 14 or earlier: right-click Nemos Desktop, then **Open**).
- **Linux** (Ubuntu, Debian, Mint): double-click the file and click **Install**, or type `sudo apt install ./Nemos-Desktop-Linux-x64.deb`. For a Raspberry Pi or an ARM laptop, take the [arm64 package](https://github.com/nemos-suite/nemos-desktop/releases/latest/download/Nemos-Desktop-Linux-arm64.deb).
- **Other Linux** (Fedora, Arch): [build the app from source](CONTRIBUTING.md#run-from-source).

Windows is the best tested system. On Mac, shortcuts, dictation into other apps and computer control are recent, and I don't own a Mac to try them: [tell me what breaks](https://github.com/nemos-suite/nemos-desktop/issues/new/choose). On Linux with Wayland, shortcuts only work inside the app's window.

The full walkthrough is in the [user guide](docs/user-guide.md).

</details>

## Where your data goes

Your notes, transcripts, conversations, memories and keys stay on your computer. Nemos has no server to receive them.

What leaves is what you send to the AI you picked. With a free Gemini key, Google may use it to improve its products; for a confidential meeting, choose something else.

To keep everything at home, use **This PC** for transcription and **Ollama** for conversation. You need a fairly recent computer, and answers will be slower than online.

<details>
<summary><b>The details, use by use</b></summary>

<br>

| When you… | What leaves | Where it goes | To keep it home |
|---|---|---|---|
| **Dictate** | The sound of your voice | The model picked under **To hear you** | **This PC**, or the dictation tool of Windows or macOS |
| **Record a meeting** | The audio, erased from your computer once transcribed | The model you picked; each note says which one was used | **This PC** |
| **Chat, improve your notes, question a meeting** | Your question with your profile, memories, appointments and excerpts of your notes; for a recap, your notes and the transcript | The AI you picked | **Ollama**, or another model running on your computer |
| **Show a window to the Assistant** | A capture of that window, with your question | The AI you picked | A local model that can read images |
| **Use an MCP plugin** | The tool's parameters; its result then goes to the AI you picked | The MCP server you added | A local MCP server |
| **Connect your calendar** | Nothing: Nemos reads it | Google Calendar, through your secret iCal link | Don't connect it |
| **Share a note** | What you chose to send | The service you connected | Don't click **Send** |

The app also asks GitHub, without saying anything about you, whether there's an update. You can turn that off in **Settings > General**.

</details>

## What it costs

The app is free, with no crippled version. You only pay for the AI you connect, if it charges, and you pay its provider directly.

<details>
<summary><b>The price of a one-hour meeting, by provider</b></summary>

<br>

Amounts in dollars, checked in December 2026 on each provider's public
pricing page ([Gemini](https://ai.google.dev/gemini-api/docs/pricing), [Groq](https://console.groq.com/docs/models), [Mistral](https://mistral.ai/pricing/api/),
[OpenAI](https://developers.openai.com/api/docs/pricing), [Claude](https://claude.com/pricing), [ChatGPT](https://chatgpt.com/pricing/)); prices move often, so check before relying on them.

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
of the computer itself is not counted. Free quotas and default models move: Nemos uses others when one reaches its limit.

</details>

## The Nemos suite

Nemos Desktop is the first piece of a larger suite, and the only one you can install today. Memory (your second brain), Cloud (optional and self-hostable) and Mobile are planned; the [organization page](https://github.com/nemos-suite) says where each one stands. The rule that won't change: Desktop works without Cloud.

## Questions

**Is it really free?**
Yes. The free Gemini key does have limits and overloaded days: if it stalls mid-meeting, Nemos keeps the audio and picks the transcription up later, or moves to the next model on your list.

**Is my Claude or ChatGPT plan enough?**
For chatting and summarizing, yes, as long as Claude Code or Codex is signed in on your computer. With the Claude plan, an answer can take more than ten seconds; that's [still being worked on](https://github.com/nemos-suite/nemos-desktop/issues/574). For transcription you need another model or **This PC**.

**I was using Jarvis, do I need to do anything?**
Install Nemos Desktop: it replaces Jarvis and finds your notes, settings and keys. The data folder keeps its old name (`Jarvis`), that's expected. On a Mac, move the old app to the Bin yourself.

**Do I need to code?**
No. If you're curious about how it's made, [CONTRIBUTING.md](CONTRIBUTING.md) is waiting for you; [ROADMAP.md](ROADMAP.md) says where to start and [GOVERNANCE.md](GOVERNANCE.md) who decides what.

**Something doesn't work?**
[Open an issue](https://github.com/nemos-suite/nemos-desktop/issues/new/choose) and tell me what happened.

## Support Nemos

I build Nemos in my spare time, for my own use first, and I share it as a digital commons. If it saves you time, you can leave a [pay-what-you-want donation](docs/funding.md). A star on GitHub or a word to a colleague helps just as much.

---

<sub>[MIT license](LICENSE) · [Lucide](https://lucide.dev) icons (ISC) · Free code signing by [SignPath.io](https://about.signpath.io/), certificate by the [SignPath Foundation](https://signpath.org/) (being set up), see the [signing policy](docs/code-signing-policy.md).</sub>
