// True live transcription (#159, #625): the audio is streamed to a Live API, which sends text back while people speak.
// Gemini, OpenAI (gpt-live-transcribe), Mistral (Voxtral realtime) and the engine of this computer (whisper.cpp) sit behind one interface: `spawn_stream` takes
// 16 kHz mono PCM and says `LiveEvent`s, whatever the provider. For meetings it is display only: the text is kept in
// memory and shown under the transcript until the chunks covering it are transcribed; the WAV chunks on disk stay the
// source of truth. Port of stt-live.js and of the stream part of transcribe.js.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::net::TcpStream;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio_rustls::client::TlsStream;

use crate::browser_pilot::{ws_read_message, ws_write_text};
use crate::js::string;

const GEMINI_PATH: &str =
    "/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";
/// What the recorder and the microphone give.
const RATE: usize = 16000;
/// The only rate gpt-live-transcribe documents.
const OPENAI_RATE: usize = 24000;
/// The socket opened and the service ready.
const SETUP: Duration = Duration::from_secs(10);
/// A Gemini Live transcription session lasts 10 min at most: the next one is opened before. The others document no
/// limit; replacing theirs as well keeps one behaviour.
const ROTATE: Duration = Duration::from_secs(9 * 60);
const BACKOFF: [u64; 3] = [1000, 3000, 9000];
/// Audio kept while (re)connecting: 10 s, older audio dropped (the chunks have it).
const BUFFER_MAX: usize = RATE * 2 * 10;
/// A session that lived this long resets the failure count.
const STABLE: Duration = Duration::from_secs(60);
/// No audio from the recorder after this: give up.
const NO_AUDIO: Duration = Duration::from_secs(8);
const LIVE_MAX: usize = 300;

// ---- the providers ----

/// A service that transcribes while people speak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveProvider {
    Gemini,
    OpenAi,
    Mistral,
    /// whisper.cpp on this computer: no socket, see `local_stream`.
    Local,
}

impl LiveProvider {
    /// From a provider id of the model lists ("gemini", "openai", "mistral").
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "gemini" => Some(Self::Gemini),
            "openai" => Some(Self::OpenAi),
            "mistral" => Some(Self::Mistral),
            "local" => Some(Self::Local),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Gemini => "gemini",
            Self::OpenAi => "openai",
            Self::Mistral => "mistral",
            Self::Local => "local",
        }
    }

    /// The live model of each, as documented in December 2026.
    pub fn default_model(self) -> &'static str {
        match self {
            Self::Gemini => "gemini-transcribe-live-1",
            Self::OpenAi => "gpt-live-transcribe",
            Self::Mistral => "voxtral-mini-transcribe-realtime-3",
            // the one installed
            Self::Local => "",
        }
    }

    fn host(self) -> &'static str {
        match self {
            Self::Gemini => "generativelanguage.googleapis.com",
            Self::OpenAi => "api.openai.com",
            Self::Mistral => "api.mistral.ai",
            Self::Local => "127.0.0.1",
        }
    }
}

/// Which service, which model, which key: what the caller picked in the `live` list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveEngine {
    pub provider: LiveProvider,
    /// Empty: the provider's default model.
    pub model: String,
    pub api_key: String,
}

impl LiveEngine {
    fn model(&self) -> &str {
        let m = self.model.trim();
        if m.is_empty() {
            self.provider.default_model()
        } else {
            m
        }
    }
}

/// What the stream should listen for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveOptions {
    /// "fr", "en"…; empty or "auto": the service detects it.
    pub language: String,
    /// The user's dictionary, to spell names right.
    pub words: Vec<String>,
}

/// What the stream says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveEvent {
    /// Finalized text of one utterance.
    Text(String),
    /// Running hypothesis of the current utterance ("" once finalized).
    Interim(String),
    /// Ready, after this many milliseconds.
    Ready(u128),
    /// It gave up, once: the reason, with the HTTP or WebSocket code when there was one (see `failure`).
    End(String),
}

pub type Say = Arc<dyn Fn(LiveEvent) + Send + Sync>;

/// What the reader of a session tells the stream.
enum Signal {
    GoAway,
    Closed(String),
}

/// Errors the service will repeat on every retry: bad key, refused setup, quota. Anything else is retried.
fn fatal(reason: &str) -> bool {
    crate::regex_once::optional_regex(
        r"(?i)^(1007|1008)\b|\b(401|403|429)\b|quota|exhausted|exceeded|billing|permission|not found|not supported|api.key|unauthori|rate.limit",
    )
    .unwrap()
    .is_match(reason)
}

/// The French message and code of a failed stream, with the HTTP code kept (0: none) so the list can move on.
pub fn failure(reason: &str) -> Value {
    let re = |p: &str| {
        crate::regex_once::optional_regex(p)
            .unwrap()
            .is_match(reason)
    };
    let (code, error) = if let Some(local) = ["localMissing", "localStart", "localDown"]
        .into_iter()
        .find(|c| *c == reason)
    {
        (local, crate::stt::msg(local))
    } else if re(r"(?i)\b(401|403)\b|api.key|unauthori|permission") {
        (
            "badKey",
            "Le service de transcription en direct refuse la clé. Vérifie-la dans les réglages.",
        )
    } else if re(r"(?i)\b429\b|quota|exhausted|exceeded|billing|rate.limit") {
        ("quota", "Le service de transcription en direct a atteint sa limite, ou ton crédit est épuisé. Réessaie plus tard.")
    } else if re(r"(?i)^(1007|1008)\b|\b(400|404)\b|not found|not supported") {
        ("refused", "Le service de transcription en direct refuse ce modèle. Vérifie le modèle dans les réglages.")
    } else {
        ("down", "Le service de transcription en direct ne répond pas pour le moment. Vérifie ta connexion Internet.")
    };
    let status = crate::regex_once::optional_regex(r"\b([1-5]\d\d)\b")
        .unwrap()
        .captures(reason)
        .and_then(|c| c[1].parse::<u16>().ok())
        .unwrap_or(0);
    json!({ "code": code, "error": error, "status": status, "detail": reason })
}

fn gemini_language(language: &str) -> &'static str {
    match language {
        "fr" => "fr-FR",
        "en" => "en-US",
        "es" => "es-ES",
        "de" => "de-DE",
        "it" => "it-IT",
        "pt" => "pt-BR",
        "ru" => "ru-RU",
        "zh" => "cmn-Hans-CN",
        "ja" => "ja-JP",
        "hi" => "hi-IN",
        "bn" => "bn-IN",
        "ar" => "ar-EG",
        _ => "",
    }
}

/// "fr-FR" -> "fr"; "" for "auto".
fn base_language(language: &str) -> String {
    let l = language
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .trim()
        .to_lowercase();
    if l == "auto" {
        String::new()
    } else {
        l
    }
}

fn clean_words(words: &[String], max: usize) -> Vec<String> {
    words
        .iter()
        .map(|w| w.trim())
        // OpenAI refuses keywords with brackets or line breaks
        .filter(|w| !w.is_empty() && !w.contains(['<', '>', '\r', '\n']))
        .take(max)
        .map(str::to_owned)
        .collect()
}

fn setup_message(model: &str, language: &str, words: &[String]) -> Value {
    let codes = gemini_language(language);
    let mut t = json!({ "languageCodes": if codes.is_empty() { vec![] } else { vec![codes] } });
    let words = clean_words(words, 100);
    if !words.is_empty() {
        t["customVocabulary"] = json!(words);
    }
    json!({ "setup": {
        "model": format!("models/{model}"), "generationConfig": { "responseModalities": ["TEXT"] },
        "inputAudioTranscription": t,
    } })
}

/// gpt-live-transcribe: a transcription session, no server turn detection (it supports none), `languages` not
/// `language`.
fn openai_session(model: &str, language: &str, words: &[String]) -> Value {
    let mut t = json!({ "model": model });
    let lang = base_language(language);
    if !lang.is_empty() {
        t["languages"] = json!([lang]);
    }
    let words = clean_words(words, 100);
    if !words.is_empty() {
        t["keywords"] = json!(words);
    }
    json!({ "type": "session.update", "session": { "type": "transcription", "audio": { "input": {
        "format": { "type": "audio/pcm", "rate": OPENAI_RATE },
        "transcription": t,
        "turn_detection": null,
    } } } })
}

fn mistral_session(language: &str, words: &[String]) -> Value {
    let mut s = json!({ "audio_format": { "encoding": "pcm_s16le", "sample_rate": RATE } });
    let lang = base_language(language);
    if !lang.is_empty() {
        s["language"] = json!(lang);
    }
    let words = clean_words(words, 100);
    if !words.is_empty() {
        s["context_bias"] = json!(words);
    }
    json!({ "type": "session.update", "session": s })
}

/// Where to connect, and how to say who we are.
fn endpoint(engine: &LiveEngine) -> (String, String) {
    let key = engine.api_key.trim();
    match engine.provider {
        LiveProvider::Gemini => (GEMINI_PATH.to_owned(), format!("x-goog-api-key: {key}")),
        LiveProvider::OpenAi => (
            "/v1/realtime?intent=transcription".to_owned(),
            format!("Authorization: Bearer {key}"),
        ),
        LiveProvider::Mistral => (
            format!("/v1/audio/transcriptions/realtime?model={}", engine.model()),
            format!("Authorization: Bearer {key}"),
        ),
        LiveProvider::Local => unreachable!("the engine of this computer has no socket"),
    }
}

/// The message sent as soon as the socket opens (Mistral waits for `session.created` first).
fn first_message(engine: &LiveEngine, opts: &LiveOptions) -> Option<String> {
    match engine.provider {
        LiveProvider::Gemini => {
            Some(setup_message(engine.model(), &opts.language, &opts.words).to_string())
        }
        LiveProvider::OpenAi => {
            Some(openai_session(engine.model(), &opts.language, &opts.words).to_string())
        }
        LiveProvider::Mistral => None,
        LiveProvider::Local => unreachable!("the engine of this computer has no socket"),
    }
}

/// What a message received while opening means.
#[derive(Debug, PartialEq)]
enum Hand {
    Wait,
    Send(String),
    Ready,
    Fail(String),
}

fn server_error(msg: &Value) -> String {
    let e = &msg["error"];
    let text = [
        string(e.get("code")),
        string(e.get("type")),
        string(e.get("message")),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" ");
    if text.is_empty() {
        "error".to_owned()
    } else {
        text
    }
}

fn handshake(provider: LiveProvider, msg: &Value, opts: &LiveOptions) -> Hand {
    let kind = string(msg.get("type"));
    match provider {
        LiveProvider::Gemini if msg.get("setupComplete").is_some() => Hand::Ready,
        LiveProvider::Gemini => Hand::Wait,
        _ if kind == "error" => Hand::Fail(server_error(msg)),
        _ if kind == "session.updated" => Hand::Ready,
        LiveProvider::Mistral if kind == "session.created" => {
            Hand::Send(mistral_session(&opts.language, &opts.words).to_string())
        }
        _ => Hand::Wait,
    }
}

/// 16 kHz to 24 kHz, linear: one chunk at a time is close enough for speech.
fn upsample(pcm: &[u8]) -> Vec<u8> {
    let s: Vec<i16> = pcm
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b))
        .collect();
    let n = s.len() * OPENAI_RATE / RATE;
    (0..n)
        .flat_map(|i| {
            let pos = i as f64 * RATE as f64 / OPENAI_RATE as f64;
            let j = pos as usize;
            let a = f64::from(s[j]);
            let b = f64::from(*s.get(j + 1).unwrap_or(&s[j]));
            ((a + (b - a) * (pos - j as f64)).round() as i16).to_le_bytes()
        })
        .collect()
}

fn audio_message(provider: LiveProvider, pcm: &[u8]) -> String {
    let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    match provider {
        LiveProvider::Gemini => json!({ "realtimeInput": { "audio": {
            "data": b64(pcm), "mimeType": format!("audio/pcm;rate={RATE}") } } }),
        LiveProvider::OpenAi => {
            json!({ "type": "input_audio_buffer.append", "audio": b64(&upsample(pcm)) })
        }
        LiveProvider::Mistral => json!({ "type": "input_audio.append", "audio": b64(pcm) }),
        LiveProvider::Local => unreachable!("the engine of this computer has no socket"),
    }
    .to_string()
}

/// Tells the service the audio is over, so it sends its last text.
fn end_message(provider: LiveProvider) -> String {
    match provider {
        LiveProvider::Gemini => json!({ "realtimeInput": { "audioStreamEnd": true } }),
        LiveProvider::OpenAi => json!({ "type": "input_audio_buffer.commit" }),
        LiveProvider::Mistral => json!({ "type": "input_audio.end" }),
        LiveProvider::Local => unreachable!("the engine of this computer has no socket"),
    }
    .to_string()
}

/// gpt-live-transcribe gives its final text only for a committed turn, and leaves the turns to the client: a turn ends
/// after a pause, or after 15 s of talk.
#[derive(Default)]
struct Turns {
    /// Samples since the last commit, and of quiet since the last speech.
    since: usize,
    quiet: usize,
    spoke: bool,
}

impl Turns {
    const LOUD: f64 = 500.0;
    const PAUSE: usize = RATE * 6 / 10;
    const LONGEST: usize = RATE * 15;

    /// True when the turn should be committed now.
    fn feed(&mut self, pcm: &[u8]) -> bool {
        let n = pcm.len() / 2;
        if n == 0 {
            return false;
        }
        let sum: f64 = pcm
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| f64::from(i16::from_le_bytes(*b)).powi(2))
            .sum();
        let loud = (sum / n as f64).sqrt() > Self::LOUD;
        self.since += n;
        if loud {
            self.spoke = true;
            self.quiet = 0;
        } else {
            self.quiet += n;
        }
        let commit = self.spoke && (self.quiet >= Self::PAUSE || self.since >= Self::LONGEST);
        if commit {
            *self = Self::default();
        }
        commit
    }
}

/// What a message received during a session means.
#[derive(Debug, PartialEq)]
enum Out {
    Text(String),
    Interim(String),
    GoAway,
    Fail(String),
}

/// The text received so far, per provider: OpenAI's deltas per turn, Mistral's final words not yet a sentence.
#[derive(Default)]
struct Heard {
    items: HashMap<String, String>,
    pending: String,
}

impl Heard {
    /// Mistral sends final words, never sentences: one line per sentence, or per 200 characters.
    fn mistral_words(&mut self, text: &str, out: &mut Vec<Out>) {
        self.pending.push_str(text);
        loop {
            let cut = self
                .pending
                .char_indices()
                .find(|&(_, c)| matches!(c, '.' | '?' | '!' | '…' | '。' | '？' | '！'))
                .map(|(i, c)| i + c.len_utf8())
                .or_else(|| {
                    // past 200 characters, cut at the last space before them
                    let (at, _) = self.pending.char_indices().nth(200)?;
                    Some(match self.pending[..at].rfind(' ') {
                        Some(0) | None => at,
                        Some(space) => space,
                    })
                });
            let Some(cut) = cut else { break };
            let line: String = self.pending.drain(..cut).collect();
            let line = line.trim();
            if !line.is_empty() {
                out.push(Out::Text(line.to_owned()));
            }
        }
        out.push(Out::Interim(self.pending.trim().to_owned()));
    }

    fn flush(&mut self, out: &mut Vec<Out>) {
        let rest = std::mem::take(&mut self.pending);
        if !rest.trim().is_empty() {
            out.push(Out::Text(rest.trim().to_owned()));
        }
        out.push(Out::Interim(String::new()));
    }

    fn read(&mut self, provider: LiveProvider, msg: &Value) -> Vec<Out> {
        let mut out = Vec::new();
        let kind = string(msg.get("type"));
        match provider {
            LiveProvider::Gemini => {
                let said = &msg["serverContent"];
                if let Some(t) = said.get("interimInputTranscription") {
                    out.push(Out::Interim(string(t.get("text"))));
                }
                if let Some(t) = said.get("inputTranscription") {
                    let text = string(t.get("text")).trim().to_owned();
                    if !text.is_empty() {
                        out.push(Out::Text(text));
                    }
                    out.push(Out::Interim(String::new()));
                }
                if msg.get("goAway").is_some() {
                    out.push(Out::GoAway);
                }
            }
            LiveProvider::OpenAi => match kind.as_str() {
                "conversation.item.input_audio_transcription.delta" => {
                    let item = self.items.entry(string(msg.get("item_id"))).or_default();
                    item.push_str(&string(msg.get("delta")));
                    out.push(Out::Interim(item.trim().to_owned()));
                }
                "conversation.item.input_audio_transcription.completed" => {
                    self.items.remove(&string(msg.get("item_id")));
                    let text = string(msg.get("transcript")).trim().to_owned();
                    if !text.is_empty() {
                        out.push(Out::Text(text));
                    }
                    let rest = self.items.values().last().cloned().unwrap_or_default();
                    out.push(Out::Interim(rest.trim().to_owned()));
                }
                "conversation.item.input_audio_transcription.failed" => {
                    self.items.remove(&string(msg.get("item_id")));
                }
                "error" => out.push(Out::Fail(server_error(msg))),
                _ => {}
            },
            LiveProvider::Local => {}
            LiveProvider::Mistral => match kind.as_str() {
                "transcription.text.delta" => {
                    self.mistral_words(&string(msg.get("text")), &mut out)
                }
                "transcription.done" => self.flush(&mut out),
                "error" => out.push(Out::Fail(server_error(msg))),
                _ => {}
            },
        }
        out
    }
}

// ---- the connection ----

type Writer = WriteHalf<TlsStream<TcpStream>>;
type Reader = ReadHalf<TlsStream<TcpStream>>;

/// Opens a session and waits until the service takes audio.
async fn open(engine: &LiveEngine, opts: &LiveOptions) -> std::io::Result<(Writer, Reader)> {
    let other = |e: String| std::io::Error::other(e);
    let host = engine.provider.host();
    let (path, auth) = endpoint(engine);
    let tcp = TcpStream::connect((host, 443)).await?;
    let name = host
        .to_owned()
        .try_into()
        .map_err(|_| other("host".into()))?;
    let tls = crate::mailer::tls_connector().connect(name, tcp).await?;
    let (mut read, mut write) = tokio::io::split(tls);
    let mut key = [0u8; 16];
    let _ = getrandom::getrandom(&mut key);
    let key = base64::engine::general_purpose::STANDARD.encode(key);
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n{auth}\r\n\r\n"
    );
    write.write_all(request.as_bytes()).await?;
    write.flush().await?;
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") && head.len() < 8192 {
        head.push(read.read_u8().await?);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    if !head.starts_with("HTTP/1.1 101") {
        // the status line only: the rest may be long
        return Err(other(head.lines().next().unwrap_or("").to_owned()));
    }
    if let Some(first) = first_message(engine, opts) {
        ws_write_text(&mut write, &first).await?;
    }
    loop {
        let msg = ws_read_message(&mut read).await?;
        match handshake(engine.provider, &parse(&msg), opts) {
            Hand::Ready => return Ok((write, read)),
            Hand::Send(m) => ws_write_text(&mut write, &m).await?,
            Hand::Fail(e) => return Err(other(e)),
            Hand::Wait if msg.is_none() => return Err(other("closed".into())),
            Hand::Wait => {}
        }
    }
}

fn parse(msg: &Option<String>) -> Value {
    msg.as_deref()
        .and_then(|m| serde_json::from_str(m).ok())
        .unwrap_or_default()
}

/// Reads a session until it closes: the texts go straight out, so a session being replaced still gives its last one.
fn read_session(
    provider: LiveProvider,
    mut read: Reader,
    say: Say,
    signal: UnboundedSender<Signal>,
) {
    tokio::spawn(async move {
        let mut heard = Heard::default();
        let reason = 'read: loop {
            let msg = match ws_read_message(&mut read).await {
                Ok(Some(m)) => parse(&Some(m)),
                Ok(None) => break String::new(),
                Err(e) => break e.to_string(),
            };
            for out in heard.read(provider, &msg) {
                match out {
                    Out::Text(t) => say(LiveEvent::Text(t)),
                    Out::Interim(t) => say(LiveEvent::Interim(t)),
                    Out::GoAway => {
                        let _ = signal.send(Signal::GoAway);
                    }
                    Out::Fail(e) => break 'read e,
                }
            }
        };
        let mut rest = Vec::new();
        heard.flush(&mut rest);
        for out in rest {
            if let Out::Text(t) = out {
                say(LiveEvent::Text(t));
            }
        }
        let _ = signal.send(Signal::Closed(reason));
    });
}

/// Tells the service the audio is over, and leaves it a few seconds to send its last text.
fn retire(provider: LiveProvider, mut write: Writer) {
    tokio::spawn(async move {
        let _ = ws_write_text(&mut write, &end_message(provider)).await;
        tokio::time::sleep(Duration::from_secs(5)).await;
        let _ = write.shutdown().await;
    });
}

/// The audio waiting, the oldest dropped past 10 s.
fn drain(audio: &mut UnboundedReceiver<Vec<u8>>, first: Vec<u8>) -> Vec<u8> {
    let mut out = first;
    while let Ok(more) = audio.try_recv() {
        out.extend(more);
    }
    let extra = out.len().saturating_sub(BUFFER_MAX);
    out.split_off(extra + extra % 2)
}

/// One stream for one recording or one Assistant turn, with any provider. `audio`: 16 kHz mono 16-bit PCM. It opens
/// sessions, replaces them before their time limit, reconnects a bounded number of times, and ends by itself when the
/// audio's sender is dropped. `say` gets the texts, `Ready` for each session, and `End` once if it gives up.
pub fn spawn_stream(
    engine: LiveEngine,
    opts: LiveOptions,
    audio: UnboundedReceiver<Vec<u8>>,
    say: Say,
) {
    if engine.provider == LiveProvider::Local {
        tokio::spawn(local_stream(opts, audio, say));
    } else {
        tokio::spawn(stream(engine, opts, audio, say));
    }
}

/// New speech needed before the current sentence is read again.
const LOCAL_STEP: usize = RATE * 2;
/// Finished sentences a slow computer still has to read: past this, the oldest audio is dropped.
const LOCAL_LATE: usize = RATE * 2 * 60;

/// whisper.cpp reads whole clips, not a stream: the sentence being said is read again and again (`Interim`), then once
/// more at its end (`Text`). One reading at a time, so a slow computer only refreshes less often.
async fn local_stream(opts: LiveOptions, mut audio: UnboundedReceiver<Vec<u8>>, say: Say) {
    let started = Instant::now();
    let data_dir = crate::transcribe::data_dir();
    if let Err(code) = crate::local_engine::ensure_running(&data_dir).await {
        say(LiveEvent::End(code.to_owned()));
        return;
    }
    say(LiveEvent::Ready(started.elapsed().as_millis()));
    let mut speech = Sentences::default();
    let mut reading: Option<(bool, tokio::task::JoinHandle<Result<String, String>>)> = None;
    let mut open = true;
    let mut fails = 0;
    loop {
        if reading.is_none() {
            if let Some((last, clip)) = speech.next(!open) {
                let (dir, language) = (data_dir.clone(), opts.language.clone());
                reading = Some((
                    last,
                    tokio::spawn(async move { read_clip(&dir, &clip, &language).await }),
                ));
            } else if !open {
                return;
            }
        }
        tokio::select! {
            pcm = audio.recv(), if open => match pcm {
                Some(pcm) => speech.feed(&pcm),
                None => open = false,
            },
            done = async { (&mut reading.as_mut().unwrap().1).await }, if reading.is_some() => {
                let last = reading.take().unwrap().0;
                match done.unwrap_or_else(|e| Err(e.to_string())) {
                    Ok(text) => {
                        fails = 0;
                        if !last {
                            // the sentence may have ended meanwhile: its final text follows
                            say(LiveEvent::Interim(text));
                        } else {
                            if !text.is_empty() {
                                say(LiveEvent::Text(text));
                            }
                            say(LiveEvent::Interim(String::new()));
                        }
                    }
                    Err(reason) => {
                        fails += 1;
                        if fails >= 3 {
                            say(LiveEvent::End(reason));
                            return;
                        }
                    }
                }
            }
        }
    }
}

/// One clip through the engine, started again if it stopped. The invented sentences of silence come back empty.
async fn read_clip(data_dir: &Path, pcm: &[u8], language: &str) -> Result<String, String> {
    let url = crate::local_engine::ensure_running(data_dir).await?;
    let samples: Vec<i16> = pcm
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b))
        .collect();
    let wav = crate::audio_import::wav_bytes(&samples);
    let part = reqwest::multipart::Part::bytes(wav)
        .file_name("audio.wav")
        .mime_str("audio/wav")
        .map_err(|e| e.to_string())?;
    let language = if language.is_empty() {
        "auto"
    } else {
        language
    };
    let form = reqwest::multipart::Form::new()
        .part("file", part)
        .text("language", language.to_owned())
        .text("temperature", "0")
        .text("audio_ctx", window_of(samples.len()).to_string());
    let answer = reqwest::Client::new()
        .post(format!("{url}/audio/transcriptions"))
        .multipart(form)
        .timeout(Duration::from_secs(60))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|_| "localDown".to_owned())?;
    let data: Value = answer.json().await.map_err(|_| "localDown".to_owned())?;
    let text = string(data.get("text"));
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    Ok(if crate::stt::is_hallucination(&text) {
        String::new()
    } else {
        text
    })
}

/// How much of its 30 s window (1500 steps, 50 a second) whisper.cpp listens to. All of it, it takes three times as long
/// on a short sentence, for the same text.
fn window_of(samples: usize) -> usize {
    (samples * 50 / RATE + 128).clamp(512, 1500)
}

/// The microphone cut into sentences for `local_stream`.
#[derive(Default)]
struct Sentences {
    turns: Turns,
    /// The sentence being said, with half a second before its first word.
    now: Vec<u8>,
    /// How much of `now` was already read.
    read: usize,
    /// Finished ones, waiting to be read: several become one clip.
    ended: Vec<u8>,
}

impl Sentences {
    fn feed(&mut self, pcm: &[u8]) {
        self.now.extend_from_slice(pcm);
        if self.turns.feed(pcm) {
            self.ended.append(&mut self.now);
            self.read = 0;
            let extra = self.ended.len().saturating_sub(LOCAL_LATE);
            self.ended.drain(..extra + extra % 2);
        } else if !self.turns.spoke {
            let extra = self.now.len().saturating_sub(RATE);
            self.now.drain(..extra + extra % 2);
        }
    }

    /// What to read now, and whether it is its final reading. `over`: the audio ended.
    fn next(&mut self, over: bool) -> Option<(bool, Vec<u8>)> {
        if over && self.turns.spoke {
            self.ended.append(&mut self.now);
            self.turns = Turns::default();
        }
        if !self.ended.is_empty() {
            return Some((true, std::mem::take(&mut self.ended)));
        }
        if self.turns.spoke && self.now.len() >= self.read + LOCAL_STEP {
            self.read = self.now.len();
            return Some((false, self.now.clone()));
        }
        None
    }
}

async fn stream(
    engine: LiveEngine,
    opts: LiveOptions,
    mut audio: UnboundedReceiver<Vec<u8>>,
    say: Say,
) {
    let provider = engine.provider;
    let mut fails = 0;
    loop {
        let started = Instant::now();
        let opened = tokio::time::timeout(SETUP, open(&engine, &opts))
            .await
            .unwrap_or_else(|_| Err(std::io::Error::other("timeout")));
        let mut reason = match opened {
            Err(e) => e.to_string(),
            Ok((mut write, read)) => {
                say(LiveEvent::Ready(started.elapsed().as_millis()));
                let (tx, mut signal) = unbounded_channel();
                read_session(provider, read, say.clone(), tx);
                let live = Instant::now();
                let rotate = tokio::time::sleep(ROTATE);
                tokio::pin!(rotate);
                let mut turns = Turns::default();
                let closed = loop {
                    tokio::select! {
                        pcm = audio.recv() => {
                            let Some(pcm) = pcm else {
                                retire(provider, write);
                                return;
                            };
                            let pcm = drain(&mut audio, pcm);
                            if let Err(e) = ws_write_text(&mut write, &audio_message(provider, &pcm)).await {
                                break Some(e.to_string());
                            }
                            if provider == LiveProvider::OpenAi && turns.feed(&pcm) {
                                if let Err(e) = ws_write_text(&mut write, &end_message(provider)).await {
                                    break Some(e.to_string());
                                }
                            }
                        }
                        s = signal.recv() => match s {
                            Some(Signal::GoAway) => break None,
                            Some(Signal::Closed(r)) => break Some(r),
                            None => break Some(String::new()),
                        },
                        () = &mut rotate => break None,
                    }
                };
                // planned: not a failure; the audio waits in the channel until the new session is ready
                let Some(r) = closed else {
                    retire(provider, write);
                    continue;
                };
                if live.elapsed() > STABLE {
                    fails = 0;
                }
                r
            }
        };
        // the recording may have stopped meanwhile
        if audio.is_closed() {
            return;
        }
        fails += 1;
        if fatal(&reason) || fails > BACKOFF.len() {
            if reason.is_empty() {
                reason = "error".to_owned();
            }
            say(LiveEvent::End(reason.chars().take(120).collect()));
            return;
        }
        tokio::time::sleep(Duration::from_millis(BACKOFF[fails - 1])).await;
    }
}

/// Both tracks of the recorder mixed into one: the live text is shown without speakers, the chunks bring them.
fn mix(mic: &[u8], sys: &[u8]) -> Vec<u8> {
    let at = |b: &[u8], i: usize| {
        b.get(i..i + 2)
            .map_or(0, |s| i32::from(i16::from_le_bytes([s[0], s[1]])))
    };
    (0..mic.len().max(sys.len()) / 2)
        .flat_map(|i| {
            let s = at(mic, i * 2) + at(sys, i * 2);
            (s.clamp(-32768, 32767) as i16).to_le_bytes()
        })
        .collect()
}

// ---- the text of the current recording ----

struct Live {
    id: String,
    rec: i64,
    entries: Vec<(f64, String)>,
    interim: String,
    /// Where the stream is, in seconds since the recording started.
    pos: f64,
    got_audio: bool,
    audio: Option<UnboundedSender<Vec<u8>>>,
    pushing: bool,
}

/// One recording at a time, so one stream; the text stays after it, until the chunks cover it.
static LIVE: Mutex<Option<Live>> = Mutex::new(None);

fn lock() -> std::sync::MutexGuard<'static, Option<Live>> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}

// ---- the `live` list (#625) ----

/// One model of the `live` list that can open now: a live service, a key, not paused.
#[derive(Debug, Clone)]
pub struct Choice {
    pub item: Value,
    pub engine: LiveEngine,
    pub key_print: String,
}

/// The models of the `live` list to try, in order.
pub fn choices(data_dir: &Path) -> Vec<Choice> {
    let settings = crate::settings::read_settings(data_dir);
    let keys = crate::keys::read_keys(data_dir);
    let states = crate::chain::states_for(data_dir);
    settings["chains"]["live"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|item| {
            let provider = LiveProvider::from_id(&string(item.get("provider")))?;
            let key = crate::chain::key_for("live", &item, &keys, &settings);
            let key_print = crate::chain::fingerprint(&key);
            let usable = if provider == LiveProvider::Local {
                crate::local_engine::installed(data_dir)
            } else {
                !key.is_empty()
            };
            if !usable || !states.available(&item, &key_print) {
                return None;
            }
            let engine = LiveEngine {
                provider,
                model: string(item.get("model")),
                api_key: key,
            };
            Some(Choice {
                item,
                engine,
                key_print,
            })
        })
        .collect()
}

/// A stream can run for meetings: a model of the `live` list has a key. Only the list chosen for the live gets
/// meeting audio while people speak.
pub fn ready(data_dir: &Path) -> bool {
    !choices(data_dir).is_empty()
}

/// What `chain::settle` reads of a stream that opened (`reason` empty) or gave up.
pub fn attempt(reason: &str) -> Value {
    if reason.is_empty() {
        return json!({ "ok": true, "status": 101, "headers": {}, "usage": { "prompt": 0, "out": 0 } });
    }
    let f = failure(reason);
    json!({
        "status": f["status"],
        "timedOut": reason == "timeout",
        "body": { "error": { "message": reason } },
        "error": f["error"],
        "code": f["code"],
    })
}

/// The model of the `live` list streaming the current recording, and the ones after it.
struct Walk {
    id: String,
    rec: i64,
    current: Choice,
    rest: Vec<Choice>,
}

static WALK: Mutex<Option<Walk>> = Mutex::new(None);

fn walk() -> std::sync::MutexGuard<'static, Option<Walk>> {
    WALK.lock().unwrap_or_else(|e| e.into_inner())
}

/// No model of the list could start, or the recorder sent nothing: not a model's fault, no switch.
const NO_MODEL: &str = "no live model";
const NO_AUDIO_REASON: &str = "no audio from the recorder";

/// Starts the live text of a meeting recording with the first model of the `live` list; `give_up` moves to the next.
pub fn start(id: &str, rec: i64) {
    let data_dir = crate::transcribe::data_dir();
    let mut list = choices(&data_dir);
    if list.is_empty() {
        *walk() = None;
        give_up(&data_dir, id, rec, NO_MODEL);
        return;
    }
    let first = list.remove(0);
    let engine = first.engine.clone();
    *walk() = Some(Walk {
        id: id.to_owned(),
        rec,
        current: first,
        rest: list,
    });
    start_with(engine, id, rec);
}

/// The current model answered: its state and the usage counter follow.
fn opened(data_dir: &Path, id: &str, rec: i64) {
    let current = walk()
        .as_ref()
        .filter(|w| w.id == id && w.rec == rec)
        .map(|w| w.current.clone());
    if let Some(c) = current {
        crate::chain::settle(data_dir, &c.item, &attempt(""), &c.key_print);
    }
}

/// The current model failed: counted, and the next one of the list, if any.
fn next_choice(data_dir: &Path, id: &str, rec: i64, reason: &str) -> Option<Choice> {
    let (failed, next) = {
        let mut g = walk();
        let w = g.as_mut().filter(|w| w.id == id && w.rec == rec)?;
        let failed = w.current.clone();
        if w.rest.is_empty() {
            *g = None;
            (failed, None)
        } else {
            w.current = w.rest.remove(0);
            (failed, Some(w.current.clone()))
        }
    };
    crate::chain::settle(data_dir, &failed.item, &attempt(reason), &failed.key_print);
    next
}

/// Starts the live text of a meeting recording with the engine chosen in the `live` list.
pub fn start_with(engine: LiveEngine, id: &str, rec: i64) {
    stop();
    let data_dir = crate::transcribe::data_dir();
    if tokio::runtime::Handle::try_current().is_err() {
        return;
    }
    let settings = crate::settings::read_settings(&data_dir);
    let wanted = string(settings.get("meetingLanguage"));
    let language = if wanted.is_empty() || wanted == "auto" {
        string(settings.get("language"))
    } else {
        wanted
    };
    let language = language.split('-').next().unwrap_or("fr");
    let words = crate::dictionary::Dictionary::read(&data_dir).words;
    let opts = LiveOptions {
        language: language.to_owned(),
        words,
    };
    let provider = engine.provider.id();
    let model = engine.model().to_owned();
    let (tx, rx) = unbounded_channel();
    *lock() = Some(Live {
        id: id.to_owned(),
        rec,
        entries: Vec::new(),
        interim: String::new(),
        pos: 0.0,
        got_audio: false,
        audio: Some(tx.clone()),
        pushing: false,
    });
    crate::transcribe::log_live(
        &data_dir,
        "live-start",
        id,
        rec,
        &[("engine", provider.to_owned()), ("model", model)],
    );
    let (of, dir) = (id.to_owned(), data_dir.clone());
    // a stream replaced by another one no longer speaks
    let weak = tx.downgrade();
    drop(tx);
    let current = move |l: &Live| {
        let mine = weak.upgrade();
        match (&l.audio, &mine) {
            (Some(a), Some(b)) => a.same_channel(b),
            // its last words, after the end of the recording
            (None, _) => true,
            _ => false,
        }
    };
    let say: Say = Arc::new(move |e| {
        let mut g = lock();
        let Some(l) = g
            .as_mut()
            .filter(|l| l.id == of && l.rec == rec && current(l))
        else {
            return;
        };
        match e {
            LiveEvent::Text(text) => {
                l.entries.push((l.pos, text));
                if l.entries.len() > LIVE_MAX {
                    l.entries.remove(0);
                }
                l.interim.clear();
            }
            LiveEvent::Interim(text) if text == l.interim => return,
            LiveEvent::Interim(text) => l.interim = text,
            LiveEvent::Ready(ms) => {
                drop(g);
                crate::transcribe::log_live(&dir, "live-on", &of, rec, &[("ms", ms.to_string())]);
                opened(&dir, &of, rec);
                return;
            }
            LiveEvent::End(reason) => {
                drop(g);
                give_up(&dir, &of, rec, &reason);
                return;
            }
        }
        drop(g);
        push(&of);
    });
    spawn_stream(engine, opts, rx, say);
    let id = id.to_owned();
    tokio::spawn(async move {
        tokio::time::sleep(NO_AUDIO).await;
        let silent = lock()
            .as_ref()
            .is_some_and(|l| l.id == id && l.rec == rec && l.audio.is_some() && !l.got_audio);
        if silent {
            give_up(&data_dir, &id, rec, NO_AUDIO_REASON);
        }
    });
}

/// The next model of the `live` list; after the last one, back to normal chunks, which were being written all along:
/// no audio is lost.
fn give_up(data_dir: &Path, id: &str, rec: i64, reason: &str) {
    if reason != NO_AUDIO_REASON && reason != NO_MODEL {
        if let Some(next) = next_choice(data_dir, id, rec, reason) {
            let fields = [
                ("error", reason.to_owned()),
                ("engine", next.engine.provider.id().to_owned()),
                ("model", next.engine.model().to_owned()),
            ];
            crate::transcribe::log_live(data_dir, "live-switch", id, rec, &fields);
            start_with(next.engine, id, rec);
            return;
        }
    }
    let fields = [
        ("reason", "stream".to_owned()),
        ("error", reason.to_owned()),
    ];
    crate::transcribe::log_live(data_dir, "live-off", id, rec, &fields);
    stop();
    crate::recorder::stream_failed(id, "stream");
}

pub fn stop() {
    let id = {
        let mut g = lock();
        let Some(l) = g.as_mut() else {
            return;
        };
        if l.audio.take().is_none() {
            return;
        }
        l.id.clone()
    };
    push(&id);
}

/// mic, sys: the two tracks of the same samples (16 kHz mono 16-bit); at: first sample since the recording started.
pub fn pcm(id: &str, rec: i64, at: i64, mic: &[u8], sys: &[u8]) {
    let mixed = mix(mic, sys);
    let mut g = lock();
    let Some(l) = g.as_mut().filter(|l| l.id == id && l.rec == rec) else {
        return;
    };
    if mixed.is_empty() {
        return;
    }
    l.got_audio = true;
    l.pos = (at.max(0) as f64 + (mixed.len() / 2) as f64) / RATE as f64;
    if let Some(tx) = &l.audio {
        let _ = tx.send(mixed);
    }
}

/// The live text not yet covered by the transcript. An utterance ended a little before the text came back: one second
/// of slack.
pub fn view(id: &str) -> Value {
    let rec = match lock().as_ref() {
        Some(l) if l.id == id => l.rec,
        _ => return Value::Null,
    };
    let covered = crate::meetings::read(&crate::transcribe::data_dir(), id)
        .map_or(0.0, |m| crate::transcribe::covered_until(&m, rec));
    let mut g = lock();
    let Some(l) = g.as_mut().filter(|l| l.id == id) else {
        return Value::Null;
    };
    l.entries.retain(|e| e.0 - 1.0 > covered);
    let text: Vec<&String> = l.entries.iter().map(|e| &e.1).collect();
    json!({ "text": text, "interim": l.interim, "streaming": l.audio.is_some() })
}

/// Hypotheses come several times a second: one page update per 150 ms at most.
fn push(id: &str) {
    if let Some(l) = lock().as_mut() {
        if std::mem::replace(&mut l.pushing, true) {
            return;
        }
    }
    let id = id.to_owned();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        if let Some(l) = lock().as_mut() {
            l.pushing = false;
        }
        crate::transcribe::notify(&id, json!({ "live": view(&id) }));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(ms: usize, loud: i16) -> Vec<u8> {
        (0..RATE * ms / 1000)
            .flat_map(|i| (if i % 2 == 0 { loud } else { -loud }).to_le_bytes())
            .collect()
    }

    #[test]
    fn cuts_the_microphone_into_sentences_for_the_local_engine() {
        let mut s = Sentences::default();
        for _ in 0..30 {
            s.feed(&tone(100, 0));
        }
        assert_eq!(window_of(RATE * 4), 512);
        assert_eq!(window_of(RATE * 60), 1500);
        // silence is never read, and only its last half second is kept
        assert!(s.next(false).is_none());
        assert_eq!(s.now.len(), RATE);
        for _ in 0..11 {
            s.feed(&tone(100, 4000));
        }
        let (last, first) = s.next(false).unwrap();
        assert!(!last);
        // nothing new since: not read again
        assert!(s.next(false).is_none());
        for _ in 0..7 {
            s.feed(&tone(100, 0));
        }
        let (last, whole) = s.next(false).unwrap();
        assert!(last && whole.len() > first.len());
        // the end of the audio closes the sentence being said
        s.feed(&tone(300, 4000));
        assert!(s.next(false).is_none());
        assert!(s.next(true).unwrap().0);
        assert!(s.next(true).is_none());
    }

    #[test]
    fn mixes_the_two_tracks_without_overflow() {
        let b = |v: &[i16]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        assert_eq!(
            mix(&b(&[100, 32000]), &b(&[-40, 32000, 7])),
            b(&[60, 32767, 7])
        );
        assert!(mix(&[], &[]).is_empty());
    }

    #[test]
    fn takes_the_live_models_that_can_open() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("MES_CLES.txt"),
            "OPENAI_API_KEY=o-key\nMISTRAL_API_KEY=m-key\n",
        )
        .unwrap();
        crate::settings::save_settings(
            dir.path(),
            &json!({ "chains": { "live": [
                { "provider": "gemini", "model": "gemini-transcribe-live-1" },
                { "provider": "openai", "model": "gpt-live-transcribe" },
                { "provider": "mistral", "model": "" }
            ] } }),
        );
        let c = choices(dir.path());
        let got: Vec<(LiveProvider, &str)> = c
            .iter()
            .map(|c| (c.engine.provider, c.engine.api_key.as_str()))
            .collect();
        // Gemini has no key: skipped
        assert_eq!(
            got,
            vec![
                (LiveProvider::OpenAi, "o-key"),
                (LiveProvider::Mistral, "m-key")
            ]
        );
        assert!(ready(dir.path()));
        assert_eq!(c[1].engine.model(), "voxtral-mini-transcribe-realtime-3");
        crate::settings::save_settings(dir.path(), &json!({ "chains": { "live": [] } }));
        assert!(!ready(dir.path()));
    }

    #[test]
    fn a_failed_live_model_hands_over_to_the_next() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("MES_CLES.txt"),
            "OPENAI_API_KEY=o-key\nMISTRAL_API_KEY=m-key\n",
        )
        .unwrap();
        crate::settings::save_settings(
            dir.path(),
            &json!({ "chains": { "live": [
                { "provider": "openai", "model": "gpt-live-transcribe" },
                { "provider": "mistral", "model": "voxtral-mini-transcribe-realtime-3" }
            ] } }),
        );
        let mut list = choices(dir.path());
        let first = list.remove(0);
        *walk() = Some(Walk {
            id: "walk-test".into(),
            rec: 7,
            current: first.clone(),
            rest: list,
        });
        // another recording: not this walk
        assert!(next_choice(dir.path(), "other", 7, "HTTP 429").is_none());
        let next =
            next_choice(dir.path(), "walk-test", 7, "HTTP/1.1 429 Too Many Requests").unwrap();
        assert_eq!(next.engine.provider, LiveProvider::Mistral);
        // the refused model rests, so a new meeting starts with the next one
        let states = crate::chain::states_for(dir.path());
        assert!(!states.available(&first.item, &first.key_print));
        assert_eq!(
            choices(dir.path())[0].engine.provider,
            LiveProvider::Mistral
        );
        // the last one failing: back to chunks
        assert!(next_choice(dir.path(), "walk-test", 7, "1011 internal error").is_none());
        assert!(walk().as_ref().is_none_or(|w| w.id != "walk-test"));
        assert_eq!(attempt("")["ok"], true);
        assert_eq!(attempt("HTTP 401")["status"], 401);
    }

    #[test]
    fn retries_a_dropped_line_but_not_a_refused_key() {
        assert!(fatal("1007 API key not valid"));
        assert!(fatal("HTTP/1.1 429 quota"));
        assert!(!fatal("1011 internal error"));
        assert!(!fatal("timeout"));
    }

    #[test]
    fn asks_for_the_language_and_the_words() {
        let s = setup_message(
            "gemini-transcribe-live-1",
            "fr",
            &["Nemos".to_owned(), " ".to_owned()],
        );
        assert_eq!(s["setup"]["model"], "models/gemini-transcribe-live-1");
        let t = &s["setup"]["inputAudioTranscription"];
        assert_eq!(
            t,
            &json!({ "languageCodes": ["fr-FR"], "customVocabulary": ["Nemos"] })
        );
        let auto = setup_message("m", "auto", &[]);
        assert_eq!(
            auto["setup"]["inputAudioTranscription"],
            json!({ "languageCodes": [] })
        );
    }

    fn engine(provider: LiveProvider) -> LiveEngine {
        LiveEngine {
            provider,
            model: String::new(),
            api_key: "k".into(),
        }
    }

    #[test]
    fn knows_each_provider() {
        for p in [
            LiveProvider::Gemini,
            LiveProvider::OpenAi,
            LiveProvider::Mistral,
        ] {
            assert_eq!(LiveProvider::from_id(p.id()), Some(p));
        }
        assert_eq!(LiveProvider::from_id("groq"), None);
        assert_eq!(
            endpoint(&engine(LiveProvider::Gemini)),
            (GEMINI_PATH.to_owned(), "x-goog-api-key: k".to_owned())
        );
        assert_eq!(
            endpoint(&engine(LiveProvider::OpenAi)),
            (
                "/v1/realtime?intent=transcription".to_owned(),
                "Authorization: Bearer k".to_owned()
            )
        );
        assert_eq!(
            endpoint(&engine(LiveProvider::Mistral)).0,
            "/v1/audio/transcriptions/realtime?model=voxtral-mini-transcribe-realtime-3"
        );
        let mut other = engine(LiveProvider::Gemini);
        other.model = "gemini-other-live".into();
        let first: Value =
            serde_json::from_str(&first_message(&other, &LiveOptions::default()).unwrap()).unwrap();
        assert_eq!(first["setup"]["model"], "models/gemini-other-live");
    }

    #[test]
    fn opens_an_openai_transcription_session() {
        let opts = LiveOptions {
            language: "fr-FR".into(),
            words: vec!["Nemos".into(), "a<b".into()],
        };
        let first = first_message(&engine(LiveProvider::OpenAi), &opts).unwrap();
        let s: Value = serde_json::from_str(&first).unwrap();
        assert_eq!(s["type"], "session.update");
        assert_eq!(s["session"]["type"], "transcription");
        let input = &s["session"]["audio"]["input"];
        assert_eq!(
            input["format"],
            json!({ "type": "audio/pcm", "rate": 24000 })
        );
        assert_eq!(
            input["transcription"],
            json!({ "model": "gpt-live-transcribe", "languages": ["fr"], "keywords": ["Nemos"] })
        );
        assert!(input["turn_detection"].is_null());
        let p = LiveProvider::OpenAi;
        assert_eq!(
            handshake(p, &json!({ "type": "session.created" }), &opts),
            Hand::Wait
        );
        assert_eq!(
            handshake(p, &json!({ "type": "session.updated" }), &opts),
            Hand::Ready
        );
        assert_eq!(
            handshake(
                p,
                &json!({ "type": "error", "error": { "code": "invalid_api_key", "message": "Bad key" } }),
                &opts
            ),
            Hand::Fail("invalid_api_key Bad key".into())
        );
    }

    #[test]
    fn opens_a_mistral_session_once_created() {
        let opts = LiveOptions {
            language: "auto".into(),
            words: vec!["Nemos".into()],
        };
        assert_eq!(first_message(&engine(LiveProvider::Mistral), &opts), None);
        let Hand::Send(m) = handshake(
            LiveProvider::Mistral,
            &json!({ "type": "session.created", "session": {} }),
            &opts,
        ) else {
            panic!("no session.update");
        };
        let s: Value = serde_json::from_str(&m).unwrap();
        assert_eq!(
            s,
            json!({ "type": "session.update", "session": {
                "audio_format": { "encoding": "pcm_s16le", "sample_rate": 16000 },
                "context_bias": ["Nemos"] } })
        );
        assert_eq!(
            handshake(
                LiveProvider::Mistral,
                &json!({ "type": "session.updated" }),
                &opts
            ),
            Hand::Ready
        );
    }

    #[test]
    fn sends_the_audio_each_service_expects() {
        let pcm = [1u8, 0, 3, 0];
        let g: Value = serde_json::from_str(&audio_message(LiveProvider::Gemini, &pcm)).unwrap();
        assert_eq!(
            g["realtimeInput"]["audio"]["mimeType"],
            "audio/pcm;rate=16000"
        );
        let m: Value = serde_json::from_str(&audio_message(LiveProvider::Mistral, &pcm)).unwrap();
        assert_eq!(
            m,
            json!({ "type": "input_audio.append", "audio": "AQADAA==" })
        );
        let o: Value = serde_json::from_str(&audio_message(LiveProvider::OpenAi, &pcm)).unwrap();
        assert_eq!(o["type"], "input_audio_buffer.append");
        let sent = base64::engine::general_purpose::STANDARD
            .decode(string(o.get("audio")))
            .unwrap();
        assert_eq!(sent.len(), 6);
        assert!(end_message(LiveProvider::Gemini).contains("audioStreamEnd"));
        assert!(end_message(LiveProvider::OpenAi).contains("input_audio_buffer.commit"));
        assert!(end_message(LiveProvider::Mistral).contains("input_audio.end"));
    }

    #[test]
    fn upsamples_to_24_khz() {
        let b = |v: &[i16]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        assert_eq!(upsample(&b(&[0, 300])), b(&[0, 200, 300]));
        assert_eq!(upsample(&b(&[0, 300, 600, 900])).len(), 12);
        assert!(upsample(&[]).is_empty());
    }

    #[test]
    fn commits_an_openai_turn_after_a_pause() {
        let tone = |n: usize, v: i16| -> Vec<u8> { (0..n).flat_map(|_| v.to_le_bytes()).collect() };
        let mut t = Turns::default();
        // silence alone never commits
        assert!(!t.feed(&tone(RATE * 2, 0)));
        assert!(!t.feed(&tone(RATE, 3000)));
        assert!(!t.feed(&tone(RATE / 2, 0)));
        assert!(t.feed(&tone(RATE / 5, 0)));
        // a long talk is cut at 15 s
        let mut t = Turns::default();
        assert!(!t.feed(&tone(RATE * 14, 3000)));
        assert!(t.feed(&tone(RATE, 3000)));
    }

    #[test]
    fn reads_the_text_of_each_service() {
        let mut h = Heard::default();
        let g = json!({ "serverContent": { "inputTranscription": { "text": " Bonjour " } } });
        assert_eq!(
            h.read(LiveProvider::Gemini, &g),
            vec![Out::Text("Bonjour".into()), Out::Interim(String::new())]
        );
        assert_eq!(
            h.read(LiveProvider::Gemini, &json!({ "goAway": {} })),
            vec![Out::GoAway]
        );

        let p = LiveProvider::OpenAi;
        let delta = |d: &str| json!({ "type": "conversation.item.input_audio_transcription.delta", "item_id": "i1", "delta": d });
        assert_eq!(
            h.read(p, &delta("Hello,")),
            vec![Out::Interim("Hello,".into())]
        );
        assert_eq!(
            h.read(p, &delta(" you")),
            vec![Out::Interim("Hello, you".into())]
        );
        let done = json!({ "type": "conversation.item.input_audio_transcription.completed",
                           "item_id": "i1", "transcript": "Hello, you." });
        assert_eq!(
            h.read(p, &done),
            vec![Out::Text("Hello, you.".into()), Out::Interim(String::new())]
        );
        assert_eq!(
            h.read(
                p,
                &json!({ "type": "error", "error": { "message": "boom" } })
            ),
            vec![Out::Fail("boom".into())]
        );

        let p = LiveProvider::Mistral;
        let words = |t: &str| json!({ "type": "transcription.text.delta", "text": t });
        assert_eq!(
            h.read(p, &words("Bonjour à")),
            vec![Out::Interim("Bonjour à".into())]
        );
        assert_eq!(
            h.read(p, &words(" tous. Ça")),
            vec![
                Out::Text("Bonjour à tous.".into()),
                Out::Interim("Ça".into())
            ]
        );
        assert_eq!(
            h.read(p, &json!({ "type": "transcription.done", "text": "" })),
            vec![Out::Text("Ça".into()), Out::Interim(String::new())]
        );
        let long = "mot ".repeat(60);
        let out = h.read(p, &words(&long));
        assert!(matches!(&out[0], Out::Text(t) if t.len() <= 201));
    }

    #[test]
    fn says_why_the_stream_stopped_in_french() {
        let f = failure("HTTP/1.1 401 Unauthorized");
        assert_eq!(
            (f["code"].as_str(), f["status"].as_u64()),
            (Some("badKey"), Some(401))
        );
        assert!(string(f.get("error")).contains("refuse la clé"));
        assert_eq!(failure("HTTP/1.1 429 Too Many Requests")["code"], "quota");
        assert_eq!(failure("insufficient_quota You exceeded")["code"], "quota");
        assert_eq!(failure("1008 models/x is not found")["code"], "refused");
        assert_eq!(failure("HTTP/1.1 503 Service Unavailable")["status"], 503);
        assert_eq!(failure("timeout")["code"], "down");
        assert_eq!(failure("timeout")["status"], 0);
        assert!(fatal("HTTP/1.1 401 Unauthorized"));
        assert!(fatal("invalid_api_key Incorrect API key"));
        assert!(!fatal("HTTP/1.1 503 Service Unavailable"));
    }

    #[test]
    fn keeps_the_last_ten_seconds() {
        let (tx, mut rx) = unbounded_channel();
        tx.send(vec![2; BUFFER_MAX]).unwrap();
        let out = drain(&mut rx, vec![1; 100]);
        assert_eq!(out, vec![2; BUFFER_MAX]);
    }

    /// Asks the real services, with the keys of NEMOS_DATA: cargo test live_service -- --ignored
    #[tokio::test]
    #[ignore]
    async fn live_service_accepts_the_setup() {
        let dir = std::path::PathBuf::from(std::env::var("NEMOS_DATA").unwrap());
        let keys = crate::keys::read_keys(&dir);
        for (provider, name) in [
            (LiveProvider::Gemini, "GEMINI_API_KEY"),
            (LiveProvider::OpenAi, "OPENAI_API_KEY"),
            (LiveProvider::Mistral, "MISTRAL_API_KEY"),
        ] {
            let Some(key) = keys.get(name).filter(|k| !k.is_empty()) else {
                continue;
            };
            let e = LiveEngine {
                provider,
                model: String::new(),
                api_key: key.clone(),
            };
            let opts = LiveOptions {
                language: "fr".into(),
                words: vec![],
            };
            let r = tokio::time::timeout(SETUP, open(&e, &opts))
                .await
                .expect("no answer in time");
            assert!(r.is_ok(), "{provider:?}: {}", r.err().unwrap());
        }
    }
}
