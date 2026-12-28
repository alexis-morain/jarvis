// The speech recognition of macOS (#627), through nemos-audio: same commands and events as speech.rs on Windows.
// The first use asks for the microphone and for speech recognition.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Mutex;

use nemos_core::native_speech;
use serde_json::Value;

/// What the session in progress listens to: closing it ends the helper, which still gives the last phrase.
static STOP: Mutex<Option<ChildStdin>> = Mutex::new(None);

pub fn available() -> bool {
    crate::audio::mac_helper().is_some()
}

/// macOS does not list the languages it can recognize here: nothing says one is missing.
pub fn languages() -> Option<Vec<String>> {
    None
}

/// The languages this Mac recognizes without Apple's servers (#846). None when the helper does not say.
pub fn on_device_languages() -> Option<Vec<String>> {
    let out = Command::new(crate::audio::mac_helper()?)
        .arg("speech-languages")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    on_device(&out.stdout)
}

fn on_device(said: &[u8]) -> Option<Vec<String>> {
    let v: Value = serde_json::from_slice(said).ok()?;
    let list = v.get("onDevice")?.as_array()?;
    // Apple writes "fr-FR" or "fr_FR"
    Some(
        list.iter()
            .filter_map(Value::as_str)
            .map(|l| l.replace('_', "-"))
            .collect(),
    )
}

pub fn command(cmd: &str, msg: &Value) {
    // a newer session, or a stop, ends the one before
    if let Some(mut i) = STOP.lock().unwrap().take() {
        let _ = i.write_all(b"stop\n");
    }
    if cmd == "speech-stop" {
        return;
    }
    let text = |k: &str| msg.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    let (id, language) = (text("id"), text("language"));
    let child = crate::audio::mac_helper().and_then(|h| {
        let mut c = Command::new(h);
        c.args(["speech", &language]);
        if msg.get("onDevice").and_then(Value::as_bool) == Some(true) {
            c.arg("--on-device");
        }
        c.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .ok()
    });
    let Some(mut child) = child else {
        return native_speech::event(&id, "error", "", "nativeSpeechUnavailable");
    };
    *STOP.lock().unwrap() = child.stdin.take();
    std::thread::spawn(move || listen(&id, &mut child));
}

fn listen(id: &str, child: &mut Child) {
    let mut over = false;
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            let Some((kind, text, code)) = heard(&line) else {
                continue;
            };
            native_speech::event(id, &kind, &text, code);
            over |= matches!(kind.as_str(), "error" | "stopped");
        }
    }
    let mut said = String::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut said);
    }
    let _ = child.wait();
    if !over {
        // it ended before listening: "<code>: <details>"
        let code = said.lines().last().and_then(|l| l.split(':').next());
        native_speech::event(id, "error", "", code_of(code.unwrap_or("")));
    }
}

/// A line of the helper: the kind, the text, the code the page knows.
fn heard(line: &str) -> Option<(String, String, &'static str)> {
    let v: Value = serde_json::from_str(line).ok()?;
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    let (kind, said) = (text("type"), text("text"));
    let code = if kind == "error" {
        code_of(&text("code"))
    } else {
        ""
    };
    let empty = matches!(kind.as_str(), "interim" | "final") && said.trim().is_empty();
    (!kind.is_empty() && !empty).then_some((kind, said, code))
}

fn code_of(code: &str) -> &'static str {
    match code {
        "permission-microphone" => "microphonePermission",
        "speech-permission" => "speech-permission",
        _ => "nativeSpeechUnavailable",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_helper_is_understood() {
        let (kind, said, _) = heard(r#"{"type":"final","text":"bonjour"}"#).unwrap();
        assert_eq!((kind.as_str(), said.as_str()), ("final", "bonjour"));
        assert!(heard(r#"{"type":"interim","text":" "}"#).is_none());
        let (.., code) = heard(r#"{"type":"error","code":"speech-unavailable"}"#).unwrap();
        assert_eq!(code, "nativeSpeechUnavailable");
        assert!(heard("bruit").is_none());
        let list = on_device(br#"{"onDevice":["fr_FR","en-US"]}"#).unwrap();
        assert_eq!(list, ["fr-FR", "en-US"]);
        assert!(on_device(b"").is_none());
    }
}
