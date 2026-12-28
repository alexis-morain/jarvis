// The speech recognition of the system (#569): one session at a time, asked by a page, run by the desktop host
// (nemos-tauri's speech.rs), whose phrases go back to the pages listening on /api/native-speech/events.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};
use tokio::sync::broadcast;

use crate::recorder::send_recorder;

static READY: AtomicBool = AtomicBool::new(false);
/// The session in progress: its id and mode.
static ACTIVE: Mutex<Option<(String, String)>> = Mutex::new(None);

fn clients() -> &'static broadcast::Sender<String> {
    static TX: OnceLock<broadcast::Sender<String>> = OnceLock::new();
    TX.get_or_init(|| broadcast::channel(256).0)
}

fn message(id: &str, more: Value) -> String {
    let mut m = json!({ "action": "speech", "id": id });
    if let (Some(m), Some(more)) = (m.as_object_mut(), more.as_object()) {
        m.extend(more.clone());
    }
    format!("data: {m}\n\n")
}

fn publish(id: &str, more: Value) {
    let _ = clients().send(message(id, more));
}

/// A page listening: when the last one leaves, the microphone is closed.
pub struct Listener {
    pub rx: broadcast::Receiver<String>,
}

impl Drop for Listener {
    fn drop(&mut self) {
        if clients().receiver_count() <= 1 {
            stop("");
        }
    }
}

/// The listener, and what it must know at once.
pub fn listen() -> (Listener, String) {
    let rx = clients().subscribe();
    let now = match &*ACTIVE.lock().unwrap() {
        Some((id, mode)) => message(id, json!({ "type": "started", "mode": mode })),
        None => String::new(),
    };
    (Listener { rx }, now)
}

/// The host found a recognizer.
pub fn set_ready(on: bool) {
    READY.store(on, Ordering::Relaxed);
}

/// The languages the system can recognize ("fr-FR", "en-US"); None while the host has not said.
static LANGUAGES: Mutex<Option<Vec<String>>> = Mutex::new(None);

/// The host lists the languages of its recognizers (Windows only: macOS says nothing).
pub fn set_languages(list: Option<Vec<String>>) {
    *LANGUAGES.lock().unwrap() = list;
}

/// A recognizer knows this language ("fr", or "fr-FR"), or the same one of another country. True
/// when the host did not list its languages: nothing says one is missing.
pub fn has_language(language: &str) -> bool {
    let family = |l: &str| {
        l.split(['-', '_'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
    };
    let wanted = family(language);
    match &*LANGUAGES.lock().unwrap() {
        None => true,
        Some(list) => wanted.is_empty() || list.iter().any(|l| family(l) == wanted),
    }
}

/// The languages macOS recognizes without its servers (#846); None while the host has not said.
static ON_DEVICE: Mutex<Option<Vec<String>>> = Mutex::new(None);

pub fn set_on_device_languages(list: Option<Vec<String>>) {
    *ON_DEVICE.lock().unwrap() = list;
}

pub fn on_device_languages() -> Option<Vec<String>> {
    ON_DEVICE.lock().unwrap().clone()
}

/// The language to ask for so that the voice stays on this Mac. None: this Mac cannot, Apple may use its
/// servers. English is "en-GB" in Nemos while a Mac often has "en-US" only: it is the one taken then.
/// Not known yet: the language as is, and nemos-audio refuses rather than send the voice out.
pub fn on_device_language(language: &str) -> Option<String> {
    let wanted = if language.is_empty() {
        "fr-FR"
    } else {
        language
    };
    let Some(list) = on_device_languages() else {
        return Some(wanted.to_owned());
    };
    let find = |l: &str| list.iter().find(|x| x.eq_ignore_ascii_case(l)).cloned();
    find(wanted).or_else(|| {
        wanted
            .to_ascii_lowercase()
            .starts_with("en-")
            .then(|| find("en-US"))
            .flatten()
    })
}

/// The language the page asks the system's engine for (public/i18n.js, SPEECH_LOCALE).
fn speech_locale(language: &str) -> &str {
    match language {
        "en" => "en-GB",
        "es" => "es-ES",
        "de" => "de-DE",
        "it" => "it-IT",
        "pt" => "pt-BR",
        "ru" => "ru-RU",
        "zh" => "zh-CN",
        "ja" => "ja-JP",
        "hi" => "hi-IN",
        "bn" => "bn-IN",
        "ar" => "ar-SA",
        _ => "fr-FR",
    }
}

/// The voice must stay on this Mac (#846): asked, macOS first in the dictation list, and `language` (as the
/// page names it, "fr-FR") is one it can recognize there. Gives the language to ask for. The one rule
/// for the pages, the start of a session and the clips.
pub fn stays_here(settings: &Value, language: &str) -> Option<String> {
    let asked = settings.get("dictationOnDevice").and_then(Value::as_bool) == Some(true)
        && settings["chains"]["dictation"][0]["provider"] == "apple";
    asked.then(|| on_device_language(language)).flatten()
}

/// The same, for the language of the settings: a clip does not say its own.
pub fn clips_stay_here(settings: &Value) -> bool {
    let language = settings["language"].as_str().unwrap_or("");
    stays_here(settings, speech_locale(language)).is_some()
}

/// The dictation list as the page must follow it. When the voice has to stay on this Mac (#846), macOS is
/// alone in it and always counts as ready: not ready yet, the page would take the next model, online.
pub fn kept_on_device(settings: &Value, mut list: Vec<Value>) -> Vec<Value> {
    if clips_stay_here(settings) && list.first().is_some_and(|x| x["provider"] == "apple") {
        list.truncate(1);
        list[0]["ready"] = json!(true);
    }
    list
}

/// The name of the system's engine in the settings; Linux has none.
pub const PROVIDER: &str = if cfg!(target_os = "macos") {
    "apple"
} else {
    "windows"
};

/// The system's engine can answer.
pub fn ready(provider: &str) -> bool {
    provider == PROVIDER && READY.load(Ordering::Relaxed)
}

/// Starts listening, in place of the session in progress. None when no engine can.
/// `on_device`: the voice must not leave the computer (macOS only).
pub fn start(mode: &str, language: &str, on_device: bool) -> Option<String> {
    if !ready(PROVIDER) {
        return None;
    }
    let mut buf = [0u8; 12];
    let _ = getrandom::getrandom(&mut buf);
    let id: String = buf.iter().map(|b| format!("{b:02x}")).collect();
    let mode = match mode {
        "handsfree" | "assistant" => mode,
        _ => "dictation",
    };
    let before = ACTIVE
        .lock()
        .unwrap()
        .replace((id.clone(), mode.to_owned()));
    if let Some((old, _)) = before {
        publish(&old, json!({ "type": "stopped", "text": "", "code": "" }));
    }
    let language: String = language.chars().take(20).collect();
    let sent = send_recorder(&json!({
        "cmd": "speech-start", "id": id, "mode": mode,
        "language": if language.is_empty() { "fr-FR" } else { &language },
        "onDevice": on_device,
    }));
    if sent == 0 {
        *ACTIVE.lock().unwrap() = None;
        return None;
    }
    publish(&id, json!({ "type": "started", "mode": mode }));
    Some(id)
}

/// Stops the session `id`, or any with "". Its last phrase still comes.
pub fn stop(id: &str) {
    let active = ACTIVE.lock().unwrap().clone();
    if let Some((mine, _)) = active.filter(|(mine, _)| id.is_empty() || id == mine) {
        send_recorder(&json!({ "cmd": "speech-stop", "id": mine }));
    }
}

/// From the host: interim, final, error or stopped. Ignored from a session that is over.
pub fn event(id: &str, kind: &str, text: &str, code: &str) {
    {
        let mut active = ACTIVE.lock().unwrap();
        if active.as_ref().is_none_or(|(mine, _)| mine != id) {
            return;
        }
        if matches!(kind, "error" | "stopped") {
            *active = None;
        }
    }
    publish(id, json!({ "type": kind, "text": text, "code": code }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_session_at_a_time() {
        let _host = crate::recorder::subscribe();
        assert!(start("dictation", "fr-FR", false).is_none());
        set_ready(true);
        let (mut page, now) = listen();
        assert_eq!(now, "");
        let first = start("dictation", "fr-FR", false).unwrap();
        let second = start("handsfree", "", false).unwrap();
        event(&first, "final", "trop tard", "");
        event(&second, "final", "bonjour", "");
        event(&second, "stopped", "", "");
        event(&second, "final", "encore", "");
        let mut got = Vec::new();
        while let Ok(m) = page.rx.try_recv() {
            let m: Value = serde_json::from_str(m.trim_start_matches("data: ").trim()).unwrap();
            got.push(format!(
                "{} {}",
                m["type"].as_str().unwrap(),
                m["id"] == second.as_str()
            ));
        }
        assert_eq!(
            got,
            [
                "started false",
                "stopped false",
                "started true",
                "final true",
                "stopped true"
            ]
        );
        set_ready(false);
    }

    #[test]
    fn the_language_that_stays_on_the_mac() {
        // not known yet: asked as is, the helper refuses it if it cannot
        assert_eq!(on_device_language("de-DE").as_deref(), Some("de-DE"));
        set_on_device_languages(Some(vec!["en-US".to_owned(), "fr-FR".to_owned()]));
        assert_eq!(on_device_language("fr-FR").as_deref(), Some("fr-FR"));
        assert_eq!(on_device_language("").as_deref(), Some("fr-FR"));
        assert_eq!(on_device_language("en-GB").as_deref(), Some("en-US"));
        assert_eq!(on_device_language("de-DE"), None);
        // the page must not take the next model of the list, even while macOS is not ready
        let list = || {
            vec![
                json!({ "provider": "apple", "ready": false }),
                json!({ "provider": "mistral", "ready": true }),
            ]
        };
        let kept = |on: bool, l: &str| {
            let chains = json!({ "dictation": list() });
            kept_on_device(
                &json!({ "dictationOnDevice": on, "language": l, "chains": chains }),
                list(),
            )
        };
        // macOS switched off: the list of models is what the user chose
        let off = json!({ "dictationOnDevice": true, "language": "fr", "chains": { "dictation": [{ "provider": "mistral" }] } });
        assert_eq!(stays_here(&off, "fr-FR"), None);
        assert!(!clips_stay_here(&off));
        assert_eq!(
            kept(true, "fr"),
            [json!({ "provider": "apple", "ready": true })]
        );
        assert_eq!(kept(true, "en").len(), 1);
        assert_eq!(kept(true, "de"), list());
        assert_eq!(kept(false, "fr"), list());
        set_on_device_languages(Some(Vec::new()));
        assert_eq!(on_device_language("fr-FR"), None);
        set_on_device_languages(None);
    }

    #[test]
    fn says_when_the_language_is_missing() {
        assert!(has_language("fr"));
        set_languages(Some(vec!["en-US".to_owned(), "fr-CA".to_owned()]));
        assert!(has_language("fr"));
        assert!(has_language("en-GB"));
        assert!(!has_language("de"));
        set_languages(None);
    }
}
