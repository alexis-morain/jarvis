// The speech recognition of the system (#569): one session at a time, asked by a page, run by the desktop host
// (jarvis-tauri's speech.rs), whose phrases go back to the pages listening on /api/native-speech/events.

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
pub fn start(mode: &str, language: &str) -> Option<String> {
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
        assert!(start("dictation", "fr-FR").is_none());
        set_ready(true);
        let (mut page, now) = listen();
        assert_eq!(now, "");
        let first = start("dictation", "fr-FR").unwrap();
        let second = start("handsfree", "").unwrap();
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
    fn says_when_the_language_is_missing() {
        assert!(has_language("fr"));
        set_languages(Some(vec!["en-US".to_owned(), "fr-CA".to_owned()]));
        assert!(has_language("fr"));
        assert!(has_language("en-GB"));
        assert!(!has_language("de"));
        set_languages(None);
    }
}
