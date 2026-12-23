# Latency measures

`npm run bench` measures Nemos through the same routes as its page, and writes the raw data. Node 22 or later is enough, there is nothing to install.

```sh
cd rust && cargo build --release -p nemos-server && cd ..
npm run bench -- --server rust/target/release/nemos-server \
  --stt groq:whisper-large-v3-turbo --chat groq:<model> --keys <path of MES_CLES.txt> \
  --out docs/benchmarks/2026-12-23-macbook.jsonl
```

On Windows the program is `rust\target\release\nemos-server.exe`. Without any online service: `--stt local:small --whisper <data folder>/whisper` (`base`, `small` or `large-v3-turbo`, already downloaded there by Nemos) and `--chat ollama:<model>`. `npm run bench -- --help` lists the options.

The script starts its own server on a free port, with an empty data folder removed at the end: an installed Nemos, its notes and its settings are not touched. With `--keys`, the key file is copied into that folder for the time of the run; the online services count the calls (by default 6 transcriptions of 30 s, 3 summaries and 3 answers).

## What is measured

| Measure | From | To |
|---|---|---|
| `server-start` | launch of `nemos-server` | first answer of `/api/status` |
| `note-create` | `POST /api/meeting/new` | the note is on disk and returned |
| `transcribe-60s` | two chunks of 30 s sent to the engine | both transcribed and saved in the note |
| `summary` | `POST /api/meeting/:id/summary` on the fixed meeting `scripts/bench-meeting.json` | the summary is returned |
| `reply` | one fixed question to `POST /api/chat` | the whole answer is returned |

The clean-up of a transcript by the chat model, on by default in Nemos, is off here: it runs after the transcription and is not part of `transcribe-60s`.

What it does not measure: the opening of the microphone when a recording starts, the voice (wake word, spoken answer), the display of the page, and the first word of an answer (`reply` is the whole answer).

The first transcription with `--stt local` includes the loading of the model, the next ones do not. The audio is `jfk.wav` of whisper.cpp (public domain, 11 s, in English) repeated up to one minute, downloaded from a pinned address and checked by its SHA-256. `--audio` takes another sample.

## Reading the results

The table gives the median, the minimum and the maximum. A measure is **stable** with three runs or more, all within 20 % of the median; publish only stable ones, taken on a machine that does nothing else (the `load` of the first line shows it).

The `.jsonl` file holds one line for the machine (`type: "run"`: system, processor, memory, load, version of Nemos), then one line per run (`type: "measure"`), failures included (`ok: false`). It never holds a key, an error message, a path, or the name of the machine or of the account.
