// True live transcription (#159): the meeting audio is streamed to Gemini's Live API, which sends text back while people
// speak. Display only: the text is kept in memory and shown under the transcript until the chunks covering it are
// transcribed; the WAV chunks on disk stay the source of truth. Port of stt-live.js and of the stream part of transcribe.js.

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

const MODEL: &str = "gemini-3.5-transcribe-live";
const HOST: &str = "generativelanguage.googleapis.com";
const PATH: &str = "/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";
const RATE: usize = 16000;
/// The socket opened and the service ready.
const SETUP: Duration = Duration::from_secs(10);
/// A Live transcription session lasts 10 min at most: the next one is opened before.
const ROTATE: Duration = Duration::from_secs(9 * 60);
const BACKOFF: [u64; 3] = [1000, 3000, 9000];
/// Audio kept while (re)connecting: 10 s, older audio dropped (the chunks have it).
const BUFFER_MAX: usize = RATE * 2 * 10;
/// A session that lived this long resets the failure count.
const STABLE: Duration = Duration::from_secs(60);
/// No audio from the recorder after this: give up.
const NO_AUDIO: Duration = Duration::from_secs(8);
const LIVE_MAX: usize = 300;

// ---- the connection ----

/// What the stream says.
enum Event {
    /// Finalized text of one utterance.
    Text(String),
    /// Running hypothesis of the current utterance ("" once finalized).
    Interim(String),
    /// Ready, after this many milliseconds.
    Ready(u128),
    /// It gave up, once.
    End(String),
}

type Say = Arc<dyn Fn(Event) + Send + Sync>;

/// What the reader of a session tells the stream.
enum Signal {
    GoAway,
    Closed(String),
}

/// Errors the service will repeat on every retry: bad key, refused setup, quota. Anything else is retried.
fn fatal(reason: &str) -> bool {
    crate::regex_once::optional_regex(
        r"(?i)^(1007|1008)\b|quota|exhausted|exceeded|billing|permission|not found|not supported|api key",
    )
    .unwrap()
    .is_match(reason)
}

fn setup_message(language: &str, words: &[String]) -> Value {
    let codes = match language {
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
    };
    let mut t = json!({ "languageCodes": if codes.is_empty() { vec![] } else { vec![codes] } });
    let words: Vec<&str> = words
        .iter()
        .map(|w| w.trim())
        .filter(|w| !w.is_empty())
        .take(100)
        .collect();
    if !words.is_empty() {
        t["customVocabulary"] = json!(words);
    }
    json!({ "setup": {
        "model": format!("models/{MODEL}"), "generationConfig": { "responseModalities": ["TEXT"] },
        "inputAudioTranscription": t,
    } })
}

type Writer = WriteHalf<TlsStream<TcpStream>>;
type Reader = ReadHalf<TlsStream<TcpStream>>;

/// Opens a session and waits until the service takes audio.
async fn open(api_key: &str, setup: &str) -> std::io::Result<(Writer, Reader)> {
    let other = |e: String| std::io::Error::other(e);
    let tcp = TcpStream::connect((HOST, 443)).await?;
    let name = HOST
        .to_owned()
        .try_into()
        .map_err(|_| other("host".into()))?;
    let tls = crate::mailer::tls_connector().connect(name, tcp).await?;
    let (mut read, mut write) = tokio::io::split(tls);
    let mut key = [0u8; 16];
    let _ = getrandom::getrandom(&mut key);
    let key = base64::engine::general_purpose::STANDARD.encode(key);
    let request = format!(
        "GET {PATH} HTTP/1.1\r\nHost: {HOST}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\nx-goog-api-key: {api_key}\r\n\r\n"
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
    ws_write_text(&mut write, setup).await?;
    loop {
        let msg = ws_read_message(&mut read).await?;
        if parse(&msg).get("setupComplete").is_some() {
            return Ok((write, read));
        }
    }
}

fn parse(msg: &Option<String>) -> Value {
    msg.as_deref()
        .and_then(|m| serde_json::from_str(m).ok())
        .unwrap_or_default()
}

/// Reads a session until it closes: the texts go straight out, so a session being replaced still gives its last one.
fn read_session(mut read: Reader, say: Say, signal: UnboundedSender<Signal>) {
    tokio::spawn(async move {
        let reason = loop {
            let msg = match ws_read_message(&mut read).await {
                Ok(Some(m)) => parse(&Some(m)),
                Ok(None) => break String::new(),
                Err(e) => break e.to_string(),
            };
            let said = &msg["serverContent"];
            if let Some(t) = said.get("interimInputTranscription") {
                say(Event::Interim(string(t.get("text"))));
            }
            if let Some(t) = said.get("inputTranscription") {
                let text = string(t.get("text")).trim().to_owned();
                if !text.is_empty() {
                    say(Event::Text(text));
                }
                say(Event::Interim(String::new()));
            }
            if msg.get("goAway").is_some() {
                let _ = signal.send(Signal::GoAway);
            }
        };
        let _ = signal.send(Signal::Closed(reason));
    });
}

/// Tells the service the audio is over, and leaves it a few seconds to send its last text.
fn retire(mut write: Writer) {
    tokio::spawn(async move {
        let end = json!({ "realtimeInput": { "audioStreamEnd": true } }).to_string();
        let _ = ws_write_text(&mut write, &end).await;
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

/// One stream for one recording: opens sessions, replaces them before their time limit, reconnects a bounded number of
/// times. It ends by itself when the audio's sender is dropped.
async fn stream(api_key: String, setup: String, mut audio: UnboundedReceiver<Vec<u8>>, say: Say) {
    let mut fails = 0;
    loop {
        let started = Instant::now();
        let opened = tokio::time::timeout(SETUP, open(&api_key, &setup))
            .await
            .unwrap_or_else(|_| Err(std::io::Error::other("timeout")));
        let mut reason = match opened {
            Err(e) => e.to_string(),
            Ok((mut write, read)) => {
                say(Event::Ready(started.elapsed().as_millis()));
                let (tx, mut signal) = unbounded_channel();
                read_session(read, say.clone(), tx);
                let live = Instant::now();
                let rotate = tokio::time::sleep(ROTATE);
                tokio::pin!(rotate);
                let closed = loop {
                    tokio::select! {
                        pcm = audio.recv() => {
                            let Some(pcm) = pcm else {
                                retire(write);
                                return;
                            };
                            let data = base64::engine::general_purpose::STANDARD.encode(drain(&mut audio, pcm));
                            let msg = json!({ "realtimeInput": { "audio": { "data": data, "mimeType": format!("audio/pcm;rate={RATE}") } } });
                            if let Err(e) = ws_write_text(&mut write, &msg.to_string()).await {
                                break Some(e.to_string());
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
                    retire(write);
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
            say(Event::End(reason.chars().take(120).collect()));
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

/// Offered when Gemini heads the meeting list and has a key, so meeting audio never goes to a service the user did not
/// put first for meetings.
pub fn ready(data_dir: &Path) -> bool {
    let settings = crate::settings::read_settings(data_dir);
    let first = &settings["chains"]["transcription"][0]["provider"];
    first == "gemini"
        && crate::keys::read_keys(data_dir)
            .get("GEMINI_API_KEY")
            .is_some_and(|k| !k.is_empty())
}

pub fn start(id: &str, rec: i64) {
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
    let setup = setup_message(language, &words).to_string();
    let key = crate::keys::read_keys(&data_dir)
        .remove("GEMINI_API_KEY")
        .unwrap_or_default();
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
    crate::transcribe::log_live(&data_dir, "live-start", id, rec, &[]);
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
            Event::Text(text) => {
                l.entries.push((l.pos, text));
                if l.entries.len() > LIVE_MAX {
                    l.entries.remove(0);
                }
                l.interim.clear();
            }
            Event::Interim(text) if text == l.interim => return,
            Event::Interim(text) => l.interim = text,
            Event::Ready(ms) => {
                drop(g);
                crate::transcribe::log_live(&dir, "live-on", &of, rec, &[("ms", ms.to_string())]);
                return;
            }
            Event::End(reason) => {
                drop(g);
                give_up(&dir, &of, rec, &reason);
                return;
            }
        }
        drop(g);
        push(&of);
    });
    tokio::spawn(stream(key, setup, rx, say));
    let id = id.to_owned();
    tokio::spawn(async move {
        tokio::time::sleep(NO_AUDIO).await;
        let silent = lock()
            .as_ref()
            .is_some_and(|l| l.id == id && l.rec == rec && l.audio.is_some() && !l.got_audio);
        if silent {
            give_up(&data_dir, &id, rec, "no audio from the recorder");
        }
    });
}

/// Back to normal chunks, which were being written all along: no audio is lost.
fn give_up(data_dir: &Path, id: &str, rec: i64, reason: &str) {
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
    fn retries_a_dropped_line_but_not_a_refused_key() {
        assert!(fatal("1007 API key not valid"));
        assert!(fatal("HTTP/1.1 429 quota"));
        assert!(!fatal("1011 internal error"));
        assert!(!fatal("timeout"));
    }

    #[test]
    fn asks_for_the_language_and_the_words() {
        let s = setup_message("fr", &["Jarvis".to_owned(), " ".to_owned()]);
        let t = &s["setup"]["inputAudioTranscription"];
        assert_eq!(
            t,
            &json!({ "languageCodes": ["fr-FR"], "customVocabulary": ["Jarvis"] })
        );
        let auto = setup_message("auto", &[]);
        assert_eq!(
            auto["setup"]["inputAudioTranscription"],
            json!({ "languageCodes": [] })
        );
    }

    #[test]
    fn keeps_the_last_ten_seconds() {
        let (tx, mut rx) = unbounded_channel();
        tx.send(vec![2; BUFFER_MAX]).unwrap();
        let out = drain(&mut rx, vec![1; 100]);
        assert_eq!(out, vec![2; BUFFER_MAX]);
    }

    /// Asks the real service, with the key of JARVIS_DATA: cargo test live_service -- --ignored
    #[tokio::test]
    #[ignore]
    async fn live_service_accepts_the_setup() {
        let dir = std::path::PathBuf::from(std::env::var("JARVIS_DATA").unwrap());
        let key = crate::keys::read_keys(&dir)
            .remove("GEMINI_API_KEY")
            .unwrap();
        let setup = setup_message("fr", &[]).to_string();
        let r = tokio::time::timeout(SETUP, open(&key, &setup))
            .await
            .expect("no answer in time");
        assert!(r.is_ok(), "{}", r.err().unwrap());
    }
}
