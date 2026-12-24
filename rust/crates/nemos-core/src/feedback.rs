// "Un problème, une envie ?" form (feedback.js, #180): the server posts the message to a public
// n8n webhook that sends an e-mail. The page never calls the webhook itself. Only what the user
// typed is sent, plus the Nemos version. Never the system. A report (#755) also carries the
// conversation the user saw in the form, without its keys, unless the user removed it.

use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;

pub const WEBHOOK_URL: &str = "https://n8n.opinoi.fr/webhook/dc33a743-7926-4678-9b61-42411e174a14";
pub const MAX_MESSAGE: usize = 4000;
pub const MAX_FIELD: usize = 200;
/// The end of a long conversation is what the report is about.
pub const MAX_CONVERSATION: usize = 60_000;
pub const MAX_PER_HOUR: usize = 5;
const TIMEOUT_SECS: u64 = 15;

fn clean(v: Option<&Value>, max: usize) -> String {
    let s = match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    };
    let filtered: String = s
        .chars()
        .filter(|c| {
            let cp = *c as u32;
            !(cp <= 0x08 || cp == 0x0b || cp == 0x0c || (0x0e..=0x1f).contains(&cp))
        })
        .collect();
    filtered.trim().chars().take(max).collect()
}

fn kind_label(t: &str) -> Option<&'static str> {
    match t {
        "probleme" => Some("Problème"),
        "envie" => Some("Envie"),
        "signalement" => Some("Signalement"),
        // the five faces of the right panel, from the worst to the best
        "avis1" => Some("Avis 1/5"),
        "avis2" => Some("Avis 2/5"),
        "avis3" => Some("Avis 3/5"),
        "avis4" => Some("Avis 4/5"),
        "avis5" => Some("Avis 5/5"),
        _ => None,
    }
}

/// The conversation as it may leave: the saved keys and what looks like one are hidden, the start is
/// cut when it is too long. -> (text, cut). Run twice, it changes nothing more.
pub fn conversation(text: &str, keys: &HashMap<String, String>) -> (String, bool) {
    let mut out = clean(Some(&json!(text)), usize::MAX);
    for key in keys.values().map(|k| k.trim()).filter(|k| k.len() >= 8) {
        out = out.replace(key, "••••");
    }
    // a name followed by its value, then the shapes the services use, then a long random word
    let named = Regex::new(r#"(?i)((?:api[_-]?key|key|token|secret|password|passwd|pwd|mot de passe)["']?\s*[=:]\s*["']?|Bearer\s+|://[^/\s:@]+:)[^\s"'&@•]{6,}"#).unwrap();
    let shaped = Regex::new(
        r"\b(?:sk|gsk|pk|rk|ntn|ghp|gho|ghs|github_pat|glpat|xox[a-z]|AIza|AKIA)[-_A-Za-z0-9]{16,}",
    )
    .unwrap();
    let random = Regex::new(r"[A-Za-z0-9_+=-]{32,}").unwrap();
    out = named.replace_all(&out, "${1}••••").into_owned();
    out = shaped.replace_all(&out, "••••").into_owned();
    out = random
        .replace_all(&out, |c: &regex::Captures| {
            let s = &c[0];
            let digits = s.chars().filter(char::is_ascii_digit).count();
            if digits >= 4 && s.chars().any(|c| c.is_ascii_alphabetic()) {
                "••••".to_owned()
            } else {
                s.to_owned()
            }
        })
        .into_owned();
    let count = out.chars().count();
    if count <= MAX_CONVERSATION {
        return (out, false);
    }
    (out.chars().skip(count - MAX_CONVERSATION).collect(), true)
}

fn email_ok(email: &str) -> bool {
    let parts: Vec<&str> = email.split('@').collect();
    parts.len() == 2
        && !parts[0].is_empty()
        && !parts[0].contains(char::is_whitespace)
        && !parts[1].contains(char::is_whitespace)
        && parts[1].contains('.')
        && !parts[1].starts_with('.')
        && !parts[1].ends_with('.')
}

/// A sender that keeps the recent timestamps in memory, like feedback.js's `sent` array.
#[derive(Default)]
pub struct Feedback {
    sent: Vec<u64>,
}

impl Feedback {
    pub fn new() -> Self {
        Self::default()
    }

    /// Validate the message; returns the payload to post, or the `{ status, body }` refusal.
    pub fn prepare(
        &mut self,
        input: &Value,
        version: &str,
        now: u64,
        keys: &HashMap<String, String>,
    ) -> Result<Value, (u16, Value)> {
        let b = input.as_object();
        let get = |k: &str| b.and_then(|b| b.get(k));
        let kind = get("type").and_then(Value::as_str).unwrap_or("");
        let label = kind_label(kind).ok_or_else(|| {
            (
                400u16,
                json!({ "error": "Choisis une tête avant d'envoyer." }),
            )
        })?;
        let message = clean(get("message"), MAX_MESSAGE + 1);
        if message.is_empty() {
            return Err((
                400,
                json!({ "error": "Écris ton message avant d'envoyer." }),
            ));
        }
        if message.chars().count() > MAX_MESSAGE {
            return Err((
                400,
                json!({ "error": format!("Message trop long ({MAX_MESSAGE} caractères au maximum).") }),
            ));
        }
        let nom = clean(get("nom"), MAX_FIELD);
        let email = clean(get("email"), MAX_FIELD);
        if !email.is_empty() && !email_ok(&email) {
            return Err((
                400,
                json!({ "error": "Cette adresse e-mail ne semble pas valide." }),
            ));
        }
        self.sent.retain(|x| now.saturating_sub(*x) < 3600);
        if self.sent.len() >= MAX_PER_HOUR {
            return Err((
                429,
                json!({ "error": "Tu as déjà envoyé plusieurs messages : réessaie dans une heure." }),
            ));
        }
        let mut label = label.to_owned();
        let mut message = message;
        if kind == "signalement" {
            let app = clean(get("app"), 20);
            if !app.is_empty() {
                label = format!("{label} · {app}");
            }
            // in the message itself: the webhook only knows the four fields below
            let raw = get("conversation").and_then(Value::as_str).unwrap_or("");
            let (talk, cut) = conversation(raw, keys);
            if !talk.is_empty() {
                let head = if cut { " (fin seulement)" } else { "" };
                message = format!("{message}\n\n--- Conversation jointe{head} ---\n\n{talk}");
            }
        }
        Ok(json!({
            "objet": format!("Nemos · {label} · v{version}"),
            "nom": nom,
            "email": email,
            "message": message,
        }))
    }

    /// Records a successful send, for the hourly cap.
    pub fn record(&mut self, now: u64) {
        self.sent.push(now);
    }
}

/// Posts the payload to the webhook; `{ status, body }` with a French sentence when it fails.
pub async fn post(payload: &Value) -> (u16, Value) {
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(TIMEOUT_SECS))
        .build()
    {
        Ok(c) => c,
        Err(_) => {
            return (
                502,
                json!({ "error": "Impossible d'envoyer le message : vérifie ta connexion, puis réessaie." }),
            )
        }
    };
    match client
        .post(WEBHOOK_URL)
        .header("Content-Type", "application/json")
        .body(payload.to_string())
        .send()
        .await
    {
        Ok(res) if res.status().is_success() => (200, json!({ "ok": true })),
        Ok(res) => (
            502,
            json!({ "error": format!("Le service de messages ne répond pas comme prévu (erreur {}). Réessaie plus tard.", res.status().as_u16()) }),
        ),
        Err(_) => (
            502,
            json!({ "error": "Impossible d'envoyer le message : vérifie ta connexion, puis réessaie." }),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> HashMap<String, String> {
        HashMap::new()
    }

    #[test]
    fn refuses_bad_input_before_any_network_call() {
        let mut f = Feedback::new();
        let now = 1_000_000;
        let cases: Vec<(Value, u16)> = vec![
            (json!({ "message": "x" }), 400),
            (json!({ "type": "autre", "message": "x" }), 400),
            (json!({ "type": "envie" }), 400),
            (json!({ "type": "envie", "message": "   " }), 400),
            (
                json!({ "type": "envie", "message": "a".repeat(MAX_MESSAGE + 1) }),
                400,
            ),
            (
                json!({ "type": "envie", "message": "x", "email": "pas-un-email" }),
                400,
            ),
        ];
        for (input, expected) in cases {
            let err = f.prepare(&input, "1.0.0", now, &none()).unwrap_err();
            assert_eq!(err.0, expected, "input {input}");
        }
    }

    #[test]
    fn builds_the_payload_and_rate_limits() {
        let mut f = Feedback::new();
        let now = 1_000_000;
        let payload = f
            .prepare(
                &json!({ "type": "probleme", "message": "  ça casse  ", "nom": "Vian" }),
                "1.2.3",
                now,
                &none(),
            )
            .unwrap();
        assert_eq!(payload["message"], "ça casse");
        assert_eq!(payload["nom"], "Vian");
        assert_eq!(payload["objet"], "Nemos · Problème · v1.2.3");
        let opinion = json!({ "type": "avis4", "message": "bien" });
        let sent = f.prepare(&opinion, "1.2.3", now, &none()).unwrap();
        assert_eq!(sent["objet"], "Nemos · Avis 4/5 · v1.2.3");
        // Five sends in the hour, the sixth is refused; an old timestamp falls out of the window.
        for _ in 0..MAX_PER_HOUR {
            f.sent.push(now);
        }
        let err = f
            .prepare(
                &json!({ "type": "envie", "message": "x" }),
                "1.0.0",
                now,
                &none(),
            )
            .unwrap_err();
        assert_eq!(err.0, 429);
        let later = now + 3601;
        assert!(f
            .prepare(
                &json!({ "type": "envie", "message": "x" }),
                "1.0.0",
                later,
                &none()
            )
            .is_ok());
    }

    #[test]
    fn cleans_control_characters_and_trims() {
        assert_eq!(clean(Some(&json!("  a\u{0007}b  ")), 10), "ab");
        assert_eq!(clean(Some(&json!(42)), 10), "42");
        assert_eq!(clean(None, 10), "");
    }

    #[test]
    fn a_report_carries_the_conversation_without_keys() {
        let keys = HashMap::from([("GEMINI".to_owned(), "ma-cle-secrete".to_owned())]);
        let talk = "Moi : ma-cle-secrete\nToken: abcdef123\nsk-abcdefghijklmnopqrstu\nle token est long, claude-sonnet-4-5-20250929";
        let input = json!({ "type": "signalement", "app": "Dialogue", "message": "raté", "conversation": talk });
        let out = Feedback::new().prepare(&input, "1.2.3", 1, &keys).unwrap();
        assert_eq!(out["objet"], "Nemos · Signalement · Dialogue · v1.2.3");
        let text = out["message"].as_str().unwrap();
        assert!(text.starts_with("raté\n\n--- Conversation jointe ---"));
        for secret in ["ma-cle-secrete", "abcdef123", "sk-abc"] {
            assert!(!text.contains(secret), "{text}");
        }
        assert!(text.contains("le token est long, claude-sonnet-4-5-20250929"));
        let (once, _) = conversation(talk, &keys);
        assert_eq!(conversation(&once, &keys).0, once);
    }

    #[test]
    fn a_conversation_is_only_sent_with_a_report_and_keeps_its_end() {
        let plain = json!({ "type": "avis1", "message": "bof", "conversation": "privé" });
        let out = Feedback::new()
            .prepare(&plain, "1.2.3", 1, &none())
            .unwrap();
        assert_eq!(out["message"], "bof");
        let long = format!("début {} fin", "a ".repeat(MAX_CONVERSATION));
        let (text, cut) = conversation(&long, &none());
        assert!(cut && text.ends_with("fin") && !text.contains("début"));
        assert_eq!(text.chars().count(), MAX_CONVERSATION);
    }
}
