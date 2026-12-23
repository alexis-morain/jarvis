// "Un problème, une envie ?" form (feedback.js, #180): the server posts the message to a public
// n8n webhook that sends an e-mail. The page never calls the webhook itself. Only what the user
// typed is sent, plus the Nemos version. Never the system.

use serde_json::{json, Value};

pub const WEBHOOK_URL: &str = "https://n8n.opinoi.fr/webhook/dc33a743-7926-4678-9b61-42411e174a14";
pub const MAX_MESSAGE: usize = 4000;
pub const MAX_FIELD: usize = 200;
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
        // the five faces of the right panel, from the worst to the best
        "avis1" => Some("Avis 1/5"),
        "avis2" => Some("Avis 2/5"),
        "avis3" => Some("Avis 3/5"),
        "avis4" => Some("Avis 4/5"),
        "avis5" => Some("Avis 5/5"),
        _ => None,
    }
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
            let err = f.prepare(&input, "1.0.0", now).unwrap_err();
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
            )
            .unwrap();
        assert_eq!(payload["message"], "ça casse");
        assert_eq!(payload["nom"], "Vian");
        assert_eq!(payload["objet"], "Nemos · Problème · v1.2.3");
        let opinion = json!({ "type": "avis4", "message": "bien" });
        let sent = f.prepare(&opinion, "1.2.3", now).unwrap();
        assert_eq!(sent["objet"], "Nemos · Avis 4/5 · v1.2.3");
        // Five sends in the hour, the sixth is refused; an old timestamp falls out of the window.
        for _ in 0..MAX_PER_HOUR {
            f.sent.push(now);
        }
        let err = f
            .prepare(&json!({ "type": "envie", "message": "x" }), "1.0.0", now)
            .unwrap_err();
        assert_eq!(err.0, 429);
        let later = now + 3601;
        assert!(f
            .prepare(&json!({ "type": "envie", "message": "x" }), "1.0.0", later)
            .is_ok());
    }

    #[test]
    fn cleans_control_characters_and_trims() {
        assert_eq!(clean(Some(&json!("  a\u{0007}b  ")), 10), "ab");
        assert_eq!(clean(Some(&json!(42)), 10), "42");
        assert_eq!(clean(None, 10), "");
    }
}
