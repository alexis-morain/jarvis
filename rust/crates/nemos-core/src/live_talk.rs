// The Assistant's live (#625): the words are written in its box while the user speaks. The page sends the microphone
// (16 kHz mono 16-bit PCM) for one question at a time; the text comes back as events. The `live` list is walked like
// the other lists: a model that fails hands over to the next one, the audio of the switch is lost (a fraction of a
// second), the words already written stay.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use crate::js::string;
use crate::stt_live::{
    attempt, choices, failure, spawn_stream, Choice, LiveEvent, LiveOptions, LiveProvider, Say,
};

/// A question longer than this is cut: nobody talks to the Assistant for 3 minutes.
const TALK_MAX: Duration = Duration::from_secs(180);
/// After the stop, the time left for the service's last words.
const LAST_WORDS: Duration = Duration::from_secs(3);

struct Talk {
    id: String,
    /// Bumped at each switch: a replaced stream no longer speaks.
    turn: u64,
    audio: Option<UnboundedSender<Vec<u8>>>,
    events: UnboundedSender<Value>,
    current: Choice,
    rest: Vec<Choice>,
    opts: LiveOptions,
    data_dir: PathBuf,
}

/// The engine of this computer still has the whole last sentence to transcribe.
const LAST_WORDS_LOCAL: Duration = Duration::from_secs(20);

/// One question at a time: a new one replaces the one before.
static TALK: Mutex<Option<Talk>> = Mutex::new(None);

fn lock() -> std::sync::MutexGuard<'static, Option<Talk>> {
    TALK.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the stream listens for: the language of the Assistant (the spoken one), the user's words.
fn options(data_dir: &Path, language: &str) -> LiveOptions {
    let language = if language.trim().is_empty() {
        string(crate::settings::read_settings(data_dir).get("language"))
    } else {
        language.to_owned()
    };
    LiveOptions {
        language: language.split('-').next().unwrap_or("").to_owned(),
        words: crate::dictionary::Dictionary::read(data_dir).words,
    }
}

/// The Assistant can listen live: switched on in the settings, and a model of the `live` list can open.
pub fn ready(data_dir: &Path) -> bool {
    crate::settings::read_settings(data_dir)["liveFor"]["assistant"] == json!(true)
        && !choices(data_dir).is_empty()
}

/// Starts a question: its id and the events (`ready`, `interim`, `text`, `switch`, `end`), which stop once the
/// question is over. None: no model of the `live` list can open.
pub fn start(data_dir: &Path, language: &str) -> Option<(String, UnboundedReceiver<Value>)> {
    start_with(data_dir, choices(data_dir), language, spawn_stream)
}

type Spawn = fn(crate::stt_live::LiveEngine, LiveOptions, UnboundedReceiver<Vec<u8>>, Say);

fn start_with(
    data_dir: &Path,
    mut list: Vec<Choice>,
    language: &str,
    spawn: Spawn,
) -> Option<(String, UnboundedReceiver<Value>)> {
    if list.is_empty() {
        return None;
    }
    let current = list.remove(0);
    let id = format!("{}-{:04x}", crate::code_sessions::now_ms(), rand_u16());
    let (events, rx) = unbounded_channel();
    let (audio, audio_rx) = unbounded_channel();
    let opts = options(data_dir, language);
    let engine = current.engine.clone();
    *lock() = Some(Talk {
        id: id.clone(),
        turn: 0,
        audio: Some(audio),
        events,
        current,
        rest: list,
        opts: opts.clone(),
        data_dir: data_dir.to_owned(),
    });
    spawn(engine, opts, audio_rx, say_for(id.clone(), 0, spawn));
    // a forgotten microphone does not stream for ever
    let of = id.clone();
    if tokio::runtime::Handle::try_current().is_ok() {
        tokio::spawn(async move {
            tokio::time::sleep(TALK_MAX).await;
            stop(&of);
        });
    }
    Some((id, rx))
}

fn rand_u16() -> u16 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(crate::code_sessions::now_ms() as u64);
    h.finish() as u16
}

fn label(c: &Choice) -> String {
    crate::chain::label_of(&c.item)
}

/// What one stream says, for the question `id` and its stream number `turn`.
fn say_for(id: String, turn: u64, spawn: Spawn) -> Say {
    Arc::new(move |e| {
        let mut g = lock();
        let Some(t) = g.as_mut().filter(|t| t.id == id && t.turn == turn) else {
            return;
        };
        let out = match e {
            LiveEvent::Text(text) => json!({ "type": "text", "text": text }),
            LiveEvent::Interim(text) => json!({ "type": "interim", "text": text }),
            LiveEvent::Ready(ms) => {
                let (dir, c) = (t.data_dir.clone(), t.current.clone());
                let _ = t
                    .events
                    .send(json!({ "type": "ready", "ms": ms as u64, "via": label(&c) }));
                drop(g);
                crate::chain::settle(&dir, &c.item, &attempt(""), &c.key_print);
                return;
            }
            LiveEvent::End(reason) => {
                let (dir, failed) = (t.data_dir.clone(), t.current.clone());
                let next = if t.audio.is_some() && !t.rest.is_empty() {
                    Some(t.rest.remove(0))
                } else {
                    None
                };
                match next {
                    Some(next) => {
                        // the next model takes the microphone from here
                        let (audio, audio_rx) = unbounded_channel();
                        t.turn += 1;
                        t.audio = Some(audio);
                        t.current = next.clone();
                        let opts = t.opts.clone();
                        let say = say_for(id.clone(), t.turn, spawn);
                        let _ = t
                            .events
                            .send(json!({ "type": "switch", "via": label(&next) }));
                        drop(g);
                        spawn(next.engine, opts, audio_rx, say);
                    }
                    None => {
                        let mut f = failure(&reason);
                        f["type"] = json!("end");
                        let _ = t.events.send(f);
                        *g = None;
                        drop(g);
                    }
                }
                crate::chain::settle(&dir, &failed.item, &attempt(&reason), &failed.key_print);
                return;
            }
        };
        if t.events.send(out).is_err() {
            // the page left: nothing to stream for
            *g = None;
        }
    })
}

/// Audio from the page's microphone. False: the question is over (stopped, failed or replaced).
pub fn audio(id: &str, pcm: Vec<u8>) -> bool {
    let g = lock();
    match g
        .as_ref()
        .filter(|t| t.id == id)
        .and_then(|t| t.audio.as_ref())
    {
        Some(tx) => {
            // a stream that just ended drops it: the switch is a fraction of a second
            let _ = tx.send(pcm);
            true
        }
        None => false,
    }
}

/// The user stopped talking: the service sends its last words, then the events end.
pub fn stop(id: &str) {
    let wait = {
        let mut g = lock();
        let Some(t) = g.as_mut().filter(|t| t.id == id) else {
            return;
        };
        if t.audio.take().is_none() {
            return;
        }
        if t.current.engine.provider == LiveProvider::Local {
            LAST_WORDS_LOCAL
        } else {
            LAST_WORDS
        }
    };
    let id = id.to_owned();
    let close = move || {
        let mut g = lock();
        if g.as_ref().is_some_and(|t| t.id == id) {
            *g = None;
        }
    };
    if tokio::runtime::Handle::try_current().is_ok() {
        tokio::spawn(async move {
            tokio::time::sleep(wait).await;
            close();
        });
    } else {
        close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stt_live::LiveEngine;

    fn choice(provider: LiveProvider) -> Choice {
        Choice {
            item: json!({ "provider": provider.id(), "model": provider.default_model() }),
            engine: LiveEngine {
                provider,
                model: String::new(),
                api_key: "k".into(),
            },
            key_print: crate::chain::fingerprint("k"),
        }
    }

    type Opened = Mutex<Vec<(LiveProvider, Say)>>;
    static OPENED: Opened = Mutex::new(Vec::new());

    // a fake service: keeps what was opened, says nothing by itself
    fn fake(engine: LiveEngine, _: LiveOptions, mut audio: UnboundedReceiver<Vec<u8>>, say: Say) {
        OPENED.lock().unwrap().push((engine.provider, say));
        tokio::spawn(async move { while audio.recv().await.is_some() {} });
    }

    #[tokio::test]
    async fn writes_the_words_and_switches_model_on_failure() {
        let dir = tempfile::tempdir().unwrap();
        let list = vec![choice(LiveProvider::Gemini), choice(LiveProvider::Mistral)];
        let (id, mut rx) = start_with(dir.path(), list, "fr-FR", fake).unwrap();
        let say = |i: usize, e: LiveEvent| {
            let s = OPENED.lock().unwrap()[i].1.clone();
            s(e);
        };
        say(0, LiveEvent::Ready(120));
        assert_eq!(rx.recv().await.unwrap()["type"], "ready");
        say(0, LiveEvent::Interim("bonj".into()));
        assert_eq!(
            rx.recv().await.unwrap(),
            json!({ "type": "interim", "text": "bonj" })
        );
        say(0, LiveEvent::Text("Bonjour.".into()));
        assert_eq!(rx.recv().await.unwrap()["text"], "Bonjour.");
        assert!(audio(&id, vec![0, 0]));
        // Gemini gives up: Mistral takes over, and Gemini rests
        say(0, LiveEvent::End("HTTP 429 quota".into()));
        let sw = rx.recv().await.unwrap();
        assert_eq!(sw["type"], "switch");
        assert_eq!(OPENED.lock().unwrap()[1].0, LiveProvider::Mistral);
        let states = crate::chain::states_for(dir.path());
        let gemini = choice(LiveProvider::Gemini);
        assert!(!states.available(&gemini.item, &gemini.key_print));
        // the replaced stream no longer speaks
        say(0, LiveEvent::Text("ancien".into()));
        say(1, LiveEvent::Text("Ça va ?".into()));
        assert_eq!(rx.recv().await.unwrap()["text"], "Ça va ?");
        assert!(audio(&id, vec![0, 0]));
        // the last one fails: the end, in French
        say(1, LiveEvent::End("1011 internal error".into()));
        let end = rx.recv().await.unwrap();
        assert_eq!(
            (end["type"].as_str(), end["code"].as_str()),
            (Some("end"), Some("down"))
        );
        assert!(rx.recv().await.is_none());
        assert!(!audio(&id, vec![0, 0]));
        assert!(start_with(dir.path(), Vec::new(), "fr", fake).is_none());
    }
}
