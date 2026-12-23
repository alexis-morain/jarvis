// What Nemos does during a question (#520) and what the AI was given to answer it (#522). Only the
// "sent" store and the prompt cutting are here: the live steps of a question need the AI turn (#603).
// Port of turns.js (the in-memory part; nothing is written to disk).

use std::sync::Mutex;

use regex::Regex;
use serde_json::{json, Value};

use crate::js::string;

const SENT_MAX: usize = 30;

static SENT: Mutex<Vec<Value>> = Mutex::new(Vec::new());

fn kinds() -> &'static [(Regex, &'static str)] {
    use std::sync::OnceLock;
    static KINDS: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    KINDS.get_or_init(|| {
        [
            (r"^PROFIL DE L'UTILISATEUR", "Ton profil"),
            (r"^SES PRÉFÉRENCES", "Tes préférences"),
            (
                r"^CE QUE TU AS RETENU|^CE QU'IL T'A DEMANDÉ DE RETENIR",
                "Souvenirs",
            ),
            (
                r"^(SES RÉUNIONS \(|NOTES? DE (LA )?RÉUNION|PASSAGES DE SES RÉUNIONS)",
                "Réunions",
            ),
            (
                r"^CONVERSATIONS PASSÉES QUE|^SOUVENIRS ARCHIVÉS",
                "Conversations passées",
            ),
            (r"^SON AGENDA", "Agenda"),
            (r"^DATE ET HEURE", "Date et heure"),
            (
                r"^FENÊTRE MONTRÉE|^L'utilisateur te montre son écran",
                "Fenêtre montrée",
            ),
            (r"^TU PORTES LA CASQUETTE", "Casquette"),
            (r"^SAVOIR-FAIRE QUE TU AS OUVERTS", "Savoir-faire lu"),
            (r"^SES SAVOIR-FAIRE \(", "Savoir-faire connus"),
            (r"^(TA PERSONNALITÉ|TON NOM)", "Agent"),
            (
                r"^RÉSULTATS? D|^RÉPONSE DE L'AGENT|^DÉTAIL DES OUTILS",
                "Résultats lus",
            ),
        ]
        .into_iter()
        .map(|(p, n)| (Regex::new(p).unwrap(), n))
        .collect()
    })
}

fn head() -> &'static Regex {
    crate::regex_once::optional_regex(r"^[A-ZÀ-Þ][A-ZÀ-Þ'’]{2,}[ ,:(]").unwrap()
}

fn marker() -> &'static Regex {
    crate::regex_once::optional_regex(r"<<<(FIN)?[A-Z_]*>>>").unwrap()
}

/// A prompt cut at its headings, never inside outside data (<<<X>>> … <<<FIN>>>), which may hold
/// capital letters too. Returns (name, text) in order.
pub fn cut(text: &str, other: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut open = false;
    let mut cur: Option<usize> = None;
    for block in text.split("\n\n") {
        let t = block.trim_start();
        let kind = if open {
            None
        } else {
            kinds()
                .iter()
                .find(|(re, _)| re.is_match(t))
                .map(|(_, name)| *name)
        };
        if !open && (kind.is_some() || head().is_match(t) || cur.is_none()) {
            out.push((kind.unwrap_or(other).to_owned(), String::new()));
            cur = Some(out.len() - 1);
        }
        if let Some(i) = cur {
            if !out[i].1.is_empty() {
                out[i].1.push_str("\n\n");
            }
            out[i].1.push_str(block);
        }
        for m in marker().captures_iter(block) {
            open = m.get(1).is_none();
        }
    }
    out
}

fn add(merged: &mut Vec<(String, String)>, name: &str, text: &str) {
    let t = text.trim();
    if t.is_empty() {
        return;
    }
    if let Some(slot) = merged.iter_mut().find(|(n, _)| n == name) {
        slot.1.push_str("\n\n");
        slot.1.push_str(t);
    } else {
        merged.push((name.to_owned(), t.to_owned()));
    }
}

fn now_iso() -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0),
    )
    .unwrap_or_else(|| chrono::DateTime::<chrono::Utc>::from_timestamp(0, 0).unwrap())
    .format("%Y-%m-%dT%H:%M:%S%.3fZ")
    .to_string()
}

fn random_id() -> String {
    const ABC: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut buf = [0u8; 10];
    let _ = getrandom::getrandom(&mut buf);
    buf.iter().map(|b| ABC[*b as usize % 36] as char).collect()
}

/// Adds what one call used to the count of its question. A service that counts nothing adds nothing.
pub fn count_tokens(tokens: &mut Value, usage: Option<&Value>) {
    let used = |k: &str| {
        usage
            .and_then(|u| u.get(k))
            .and_then(Value::as_i64)
            .unwrap_or(0)
    };
    if used("prompt") + used("out") <= 0 {
        return;
    }
    for (key, n) in [
        ("calls", 1),
        ("prompt", used("prompt")),
        ("cached", used("cached")),
        ("out", used("out")),
    ] {
        tokens[key] = json!(tokens.get(key).and_then(Value::as_i64).unwrap_or(0) + n);
    }
}

/// Keeps what the AI was given, masks the keys, and returns the id the page can read back.
/// `tokens`: the count of the whole question so far (`count_tokens`), null when nothing was counted.
pub fn record(
    system: &str,
    context: &str,
    history: &[Value],
    model: &str,
    secrets: &[String],
    tokens: &Value,
) -> String {
    let masks: Vec<&str> = secrets
        .iter()
        .filter(|s| s.chars().count() >= 8)
        .map(String::as_str)
        .collect();
    let hide = |t: &str| -> String {
        masks.iter().fold(t.to_owned(), |x, s| {
            x.split(*s).collect::<Vec<_>>().join("•••")
        })
    };
    let mut merged: Vec<(String, String)> = Vec::new();
    let last = history.len().saturating_sub(1);
    if let Some(m) = history.get(last) {
        add(&mut merged, "Ta question", &string(m.get("text")));
    }
    for (name, text) in cut(context, "Autres informations du moment") {
        add(&mut merged, &name, &text);
    }
    let parts = cut(system, "Consignes de Nemos");
    for (name, text) in &parts {
        if name != "Consignes de Nemos" {
            add(&mut merged, name, text);
        }
    }
    let conversation = history
        .iter()
        .take(last)
        .map(|m| {
            let who = if m.get("role").and_then(Value::as_str) == Some("assistant") {
                "Nemos : "
            } else {
                "Toi : "
            };
            format!("{who}{}", string(m.get("text")))
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    add(&mut merged, "Conversation en cours", &conversation);
    for (name, text) in &parts {
        if name == "Consignes de Nemos" {
            add(&mut merged, name, text);
        }
    }
    let files: usize = history
        .iter()
        .map(|m| {
            if let Some(f) = m.get("files").and_then(Value::as_array) {
                f.len()
            } else if m.get("image").is_some_and(|v| !v.is_null()) {
                1
            } else {
                0
            }
        })
        .sum();
    let sections: Vec<Value> = merged
        .into_iter()
        .map(|(name, text)| {
            json!({ "name": name, "size": text.encode_utf16().count(), "text": hide(&text) })
        })
        .collect();
    let size: usize = sections
        .iter()
        .map(|s| s.get("size").and_then(Value::as_u64).unwrap_or(0) as usize)
        .sum();
    let id = random_id();
    let entry = json!({
        "id": id,
        "at": now_iso(),
        "model": model,
        "files": files,
        "size": size,
        "tokens": tokens,
        "sections": sections,
    });
    if let Ok(mut sent) = SENT.lock() {
        sent.push(entry);
        let len = sent.len();
        if len > SENT_MAX {
            sent.drain(0..len - SENT_MAX);
        }
    }
    id
}

/// One kept answer, or nothing.
pub fn read(id: &str) -> Option<Value> {
    SENT.lock().ok().and_then(|sent| {
        sent.iter()
            .find(|s| s.get("id").and_then(Value::as_str) == Some(id))
            .cloned()
    })
}

// ---------- the steps of a question (#520) ----------
// The page draws the id and sends it with the question; it listens on GET /api/turn/<id>. In memory
// only, like Node's AsyncLocalStorage: nothing is written to disk.

use std::collections::HashMap;

const KEEP_MS: i64 = 3 * 60 * 1000;
const STEPS_MAX: usize = 60;

#[derive(Default)]
struct TurnEvents {
    events: Vec<Value>,
    at: i64,
}

static TURN_EVENTS: Mutex<Option<HashMap<String, TurnEvents>>> = Mutex::new(None);

tokio::task_local! {
    /// The turn the code running now belongs to, however deep (Node's AsyncLocalStorage).
    static CURRENT: String;
}

fn id_ok(id: &str) -> bool {
    (6..=40).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Creates the turn if it is not known yet; false when the id is refused or there are too many.
pub fn ensure(id: &str) -> bool {
    if !id_ok(id) {
        return false;
    }
    let mut g = TURN_EVENTS.lock().unwrap();
    let m = g.get_or_insert_with(HashMap::new);
    m.retain(|_, t| now_ms() - t.at <= KEEP_MS);
    if m.len() > 100 && !m.contains_key(id) {
        return false;
    }
    m.entry(id.to_owned()).or_default().at = now_ms();
    true
}

pub fn events(id: &str) -> Vec<Value> {
    TURN_EVENTS
        .lock()
        .ok()
        .and_then(|g| g.as_ref().and_then(|m| m.get(id).map(|t| t.events.clone())))
        .unwrap_or_default()
}

fn emit(event: Value) {
    let Ok(id) = CURRENT.try_with(|i| i.clone()) else {
        return;
    };
    let mut g = TURN_EVENTS.lock().unwrap();
    if let Some(t) = g.as_mut().and_then(|m| m.get_mut(&id)) {
        if t.events.len() >= STEPS_MAX {
            return;
        }
        t.at = now_ms();
        t.events.push(event);
    }
}

/// What Nemos is doing right now, shown by the page while it waits.
pub fn step(text: &str) {
    emit(json!({ "step": text.chars().take(200).collect::<String>() }));
}

/// The AI being asked, to name it when it does not answer.
pub fn model(label: &str) {
    emit(json!({ "model": label.chars().take(160).collect::<String>() }));
}

/// Runs a question as part of its turn: everything inside, however deep, reports its steps.
pub async fn run<F: std::future::Future>(id: &str, f: F) -> F::Output {
    if ensure(id) {
        CURRENT.scope(id.to_owned(), f).await
    } else {
        f.await
    }
}

// ---------- the launcher's hotkeys and the page's event stream (#520) ----------
// Nemos.exe posts a hotkey, the page listens on GET /api/events (SSE) and acts on it.

/// The actions the launcher may send.
const HOTKEYS: [&str; 14] = [
    "assistant-start",
    "ptt-start",
    "dictate-start",
    "dictate-field",
    "dictate-note",
    "ptt-stop",
    "ctrlwin-tap",
    "handsfree-on",
    "handsfree-toggle",
    "continuous-dictation-on",
    "continuous-dictation-off",
    "open-ai-settings",
    "open-connectors-settings",
    "show",
];

fn events_tx() -> &'static tokio::sync::broadcast::Sender<String> {
    use std::sync::OnceLock;
    static TX: OnceLock<tokio::sync::broadcast::Sender<String>> = OnceLock::new();
    TX.get_or_init(|| tokio::sync::broadcast::channel(64).0)
}

static PENDING_HOTKEY: Mutex<Option<(String, i64)>> = Mutex::new(None);

pub fn is_hotkey(action: &str) -> bool {
    HOTKEYS.contains(&action)
}

/// Sends a hotkey to every page listening, and remembers it for a page that connects just after.
pub fn broadcast(action: &str) -> usize {
    if let Ok(mut g) = PENDING_HOTKEY.lock() {
        *g = Some((action.to_owned(), now_ms()));
    }
    broadcast_value(&json!({ "action": action }))
}

/// Sends any message to every page listening (the meeting state, the transcript, the health list).
pub fn broadcast_value(value: &Value) -> usize {
    let msg = format!("data: {value}\n\n");
    let tx = events_tx();
    let _ = tx.send(msg);
    tx.receiver_count()
}

/// What a page that connects now still needs to know (a hotkey pressed just before), as SSE data.
pub fn take_pending() -> String {
    let Some((action, at)) = PENDING_HOTKEY.lock().ok().and_then(|mut g| g.take()) else {
        return String::new();
    };
    if now_ms() - at < 8000 && action != "ptt-stop" {
        return format!("data: {}\n\n", json!({ "action": action, "late": true }));
    }
    String::new()
}

pub fn subscribe() -> tokio::sync::broadcast::Receiver<String> {
    events_tx().subscribe()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_hotkey_for_a_page_that_connects_late() {
        assert!(is_hotkey("show"));
        assert!(!is_hotkey("nope"));
        broadcast("show");
        let data = take_pending();
        assert!(data.contains("\"late\":true"));
        // only once
        assert!(take_pending().is_empty());
    }

    #[test]
    fn keeps_the_steps_of_a_turn() {
        assert!(!ensure("court"));
        assert!(ensure("abc123def"));
        step("Je cherche sur le web…");
        assert!(events("abc123def").is_empty()); // outside a turn, nothing is recorded
    }

    #[tokio::test]
    async fn records_a_step_inside_its_turn() {
        let id = "turnabc123";
        run(id, async {
            step("Je lis une page web…");
        })
        .await;
        let e = events(id);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0]["step"], "Je lis une page web…");
    }

    #[test]
    fn cuts_a_prompt_at_its_headings() {
        let text = "PROFIL DE L'UTILISATEUR : Alex\n\nIl aime le café.\n\nDATE ET HEURE : lundi\n\nSES RÉUNIONS (2)";
        let parts = cut(text, "Autres");
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0].0, "Ton profil");
        assert!(parts[0].1.contains("Il aime le café."));
        assert_eq!(parts[1].0, "Date et heure");
        assert_eq!(parts[2].0, "Réunions");
    }

    #[test]
    fn never_cuts_inside_outside_data() {
        let text = "SAVOIR-FAIRE QUE TU AS OUVERTS\n\n<<<SAVOIR>>>\nDANS CE BLOC\n\nENCORE\n<<<FIN>>>\n\nPROFIL DE L'UTILISATEUR : Alex";
        let parts = cut(text, "Autres");
        assert_eq!(parts.len(), 2);
        assert!(parts[0].1.contains("ENCORE"));
        assert_eq!(parts[1].0, "Ton profil");
    }

    #[test]
    fn adds_up_the_tokens_of_every_call() {
        let mut tokens = Value::Null;
        count_tokens(&mut tokens, None);
        count_tokens(&mut tokens, Some(&json!({ "prompt": 0, "out": 0 })));
        assert!(tokens.is_null());
        let first = json!({ "prompt": 100, "cached": 0, "out": 10 });
        let second = json!({ "prompt": 150, "cached": 90, "out": 20 });
        count_tokens(&mut tokens, Some(&first));
        count_tokens(&mut tokens, Some(&second));
        assert_eq!(
            tokens,
            json!({ "calls": 2, "prompt": 250, "cached": 90, "out": 30 })
        );
    }

    #[test]
    fn records_and_reads_what_was_sent() {
        let history = vec![
            json!({ "role": "user", "text": "Bonjour" }),
            json!({ "role": "assistant", "text": "Salut" }),
            json!({ "role": "user", "text": "Et la clé sk-secret-1234 ?" }),
        ];
        let id = record(
            "CONSIGNES\n\nTu es Nemos.",
            "PROFIL DE L'UTILISATEUR : Alex",
            &history,
            "gemini-flash",
            &["sk-secret-1234".to_owned()],
            &json!({ "calls": 1, "prompt": 40, "cached": 0, "out": 5 }),
        );
        let s = read(&id).unwrap();
        assert_eq!(s["model"], "gemini-flash");
        assert_eq!(s["tokens"]["prompt"], 40);
        let sections = s["sections"].as_array().unwrap();
        assert_eq!(sections[0]["name"], "Ta question");
        assert_eq!(sections[0]["text"], "Et la clé ••• ?");
        assert!(sections
            .iter()
            .any(|x| x["name"] == "Conversation en cours"));
        assert!(sections.iter().any(|x| x["name"] == "Consignes de Nemos"));
        assert!(read("inconnu").is_none());
    }
}
