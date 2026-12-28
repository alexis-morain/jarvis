// Phone notifications on ntfy (#524): free, no Nemos account, no Nemos server to host. Receive only.
// Nothing private goes in the message: just that a summary, a task or an action is ready. Server, topic
// and optional token live in MES_CLES.txt (NTFY_SERVER, NTFY_TOPIC, NTFY_TOKEN), never on the page.
// Port of notify.js.

use std::time::Duration;

use regex::Regex;
use serde_json::{json, Value};

use crate::keys::{read_keys, remove_key, save_key};

pub const DEFAULT_SERVER: &str = "https://ntfy.sh";
/// On the public ntfy.sh, anyone who knows the topic reads the messages: it must be long and random.
pub const PUBLIC_MIN: usize = 20;

/// The events the user may turn on (everything is off at first).
pub const EVENTS: [(&str, &str, &str); 3] = [
    (
        "summary",
        "Compte rendu prêt",
        "Ton compte rendu de réunion est prêt dans Nemos.",
    ),
    (
        "command",
        "Tâche terminée",
        "Ta tâche sur l'ordinateur est terminée dans Nemos.",
    ),
    (
        "card",
        "Action à valider",
        "Une action attend ta confirmation dans Nemos.",
    ),
];
const TEST: [&str; 2] = ["Test", "Les notifications de Nemos fonctionnent."];

fn topic_re() -> Regex {
    Regex::new(r"^[A-Za-z0-9_-]{1,64}$").unwrap()
}

/// The saved server, topic and token.
pub fn config(data_dir: &std::path::Path) -> Value {
    let k = read_keys(data_dir);
    let server = k
        .get("NTFY_SERVER")
        .map(|s| s.trim_end_matches('/').to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_SERVER.to_owned());
    json!({
        "server": server,
        "topic": k.get("NTFY_TOPIC").cloned().unwrap_or_default(),
        "token": k.get("NTFY_TOKEN").cloned().unwrap_or_default(),
    })
}

fn is_public(server: &str) -> bool {
    Regex::new(r"(?i)^https?://(www\.)?ntfy\.sh$")
        .unwrap()
        .is_match(server)
}

/// What the page may see: never the token; the topic only in part.
pub fn view(data_dir: &std::path::Path) -> Value {
    let c = config(data_dir);
    let topic = c.get("topic").and_then(Value::as_str).unwrap_or("");
    let chars: Vec<char> = topic.chars().collect();
    let hint = if topic.is_empty() {
        String::new()
    } else {
        format!(
            "{}…{}",
            chars.iter().take(4).collect::<String>(),
            chars
                .iter()
                .skip(chars.len().saturating_sub(3))
                .collect::<String>()
        )
    };
    json!({
        "configured": !topic.is_empty(),
        "server": c.get("server").cloned().unwrap_or(json!(DEFAULT_SERVER)),
        "topicHint": hint,
        "hasToken": !c.get("token").and_then(Value::as_str).unwrap_or("").is_empty(),
        "public": is_public(c.get("server").and_then(Value::as_str).unwrap_or("")),
    })
}

/// A long random topic for the public ntfy.sh.
pub fn random_topic() -> String {
    const ABC: &[u8] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let mut buf = [0u8; 22];
    let _ = getrandom::getrandom(&mut buf);
    let mut s = String::from("nemos-");
    for b in buf {
        s.push(ABC[b as usize % ABC.len()] as char);
    }
    s
}

/// Saves the settings: an empty topic or token keeps the saved one; token "-" removes it.
pub fn save(data_dir: &std::path::Path, b: &Value) -> Value {
    let old = config(data_dir);
    let server = b
        .get("server")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            old.get("server")
                .and_then(Value::as_str)
                .unwrap_or(DEFAULT_SERVER)
        })
        .trim_end_matches('/')
        .to_owned();
    let topic = b
        .get("topic")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            old.get("topic")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        });
    if !Regex::new(r"(?i)^https?://[^\s/?#]+(/[^\s?#]*)?$")
        .unwrap()
        .is_match(&server)
        || server.len() > 200
    {
        return json!({ "error": "Adresse du serveur ntfy invalide : elle commence par https://" });
    }
    if topic.is_empty() {
        return json!({ "error": "Choisis un topic (ou clique sur « Générer »)." });
    }
    if !topic_re().is_match(&topic) {
        return json!({ "error": "Le topic ne peut contenir que des lettres, des chiffres, - et _ (64 au plus)." });
    }
    if is_public(&server) && topic.chars().count() < PUBLIC_MIN {
        return json!({ "error": format!("Sur ntfy.sh, n'importe qui peut lire un topic qu'il devine : choisis-en d'au moins {PUBLIC_MIN} caractères (« Générer » en crée un), ou ton propre serveur.") });
    }
    let token = b
        .get("token")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    if !token.is_empty()
        && token != "-"
        && !Regex::new(r"^[\x21-\x7e]{1,200}$")
            .unwrap()
            .is_match(&token)
    {
        return json!({ "error": "Jeton invalide." });
    }
    if server == DEFAULT_SERVER {
        if let Err(e) = remove_key(data_dir, "NTFY_SERVER") {
            return json!({ "error": e });
        }
    } else {
        if let Err(e) = save_key(data_dir, "NTFY_SERVER", &server) {
            return json!({ "error": e });
        }
    }
    if let Err(e) = save_key(data_dir, "NTFY_TOPIC", &topic) {
        return json!({ "error": e });
    }
    if token == "-" {
        if let Err(e) = remove_key(data_dir, "NTFY_TOKEN") {
            return json!({ "error": e });
        }
    } else if !token.is_empty() {
        if let Err(e) = save_key(data_dir, "NTFY_TOKEN", &token) {
            return json!({ "error": e });
        }
    }
    json!({ "ok": true, "ntfy": view(data_dir) })
}

/// Forgets the server, the topic and the token.
pub fn clear(data_dir: &std::path::Path) -> Value {
    for k in ["NTFY_SERVER", "NTFY_TOPIC", "NTFY_TOKEN"] {
        if let Err(e) = remove_key(data_dir, k) {
            return json!({ "error": e });
        }
    }
    json!({ "ok": true, "ntfy": view(data_dir) })
}

/// Sends one message; `{ ok }` or `{ error }` (French). Never panics.
pub async fn send(
    data_dir: &std::path::Path,
    title: &str,
    message: &str,
    priority: i64,
    tags: Vec<String>,
) -> Value {
    let c = config(data_dir);
    let topic = c.get("topic").and_then(Value::as_str).unwrap_or("");
    if topic.is_empty() {
        return json!({ "error": "ntfy n'est pas configuré." });
    }
    let server = c
        .get("server")
        .and_then(Value::as_str)
        .unwrap_or(DEFAULT_SERVER);
    let token = c.get("token").and_then(Value::as_str).unwrap_or("");
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
    {
        Ok(c) => c,
        Err(_) => return json!({ "error": "Impossible de joindre le serveur ntfy." }),
    };
    let message_text: String = {
        let m: String = message.chars().take(3500).collect();
        if m.is_empty() {
            "—".to_owned()
        } else {
            m
        }
    };
    let body = json!({
        "topic": topic,
        "title": title.chars().take(200).collect::<String>(),
        "message": message_text,
        "priority": priority,
        "tags": tags,
    });
    let mut req = client.post(format!("{server}/")).json(&body);
    if !token.is_empty() {
        req = req.header("Authorization", format!("Bearer {token}"));
    }
    let res = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            return if e.is_timeout() {
                json!({ "error": "Le serveur ntfy ne répond pas." })
            } else {
                json!({ "error": "Impossible de joindre le serveur ntfy." })
            }
        }
    };
    let status = res.status();
    if status.is_success() {
        return json!({ "ok": true });
    }
    let code = status.as_u16();
    if code == 401 || code == 403 {
        return json!({ "error": format!("Le serveur ntfy refuse l'envoi ({code}) : vérifie le jeton."), "status": code });
    }
    if code == 429 {
        return json!({ "error": "Le serveur ntfy limite les envois (429) : réessaie plus tard.", "status": 429 });
    }
    json!({ "error": format!("Le serveur ntfy répond une erreur {code}."), "status": code })
}

/// Tells the phone that an event happened, only when the user turned that event on.
pub async fn notify(data_dir: &std::path::Path, event: &str, events: &Value, ok: bool) -> Value {
    let Some((title, message)) = EVENTS
        .iter()
        .find(|(id, _, _)| *id == event)
        .map(|(_, t, m)| (*t, *m))
    else {
        return json!({ "skipped": true });
    };
    if events.get(event) != Some(&Value::Bool(true)) {
        return json!({ "skipped": true });
    }
    if view(data_dir).get("configured") != Some(&Value::Bool(true)) {
        return json!({ "skipped": true });
    }
    let (title, message) = if event == "command" && !ok {
        (
            "Tâche échouée",
            "Ta tâche sur l'ordinateur a échoué dans Nemos.",
        )
    } else {
        (title, message)
    };
    send(data_dir, title, message, 3, Vec::new()).await
}

/// Tells the phone without waiting, when the user turned this event on (#524).
pub fn phone(data_dir: &std::path::Path, event: &'static str, ok: bool) {
    let dir = data_dir.to_path_buf();
    let events = crate::settings::read_settings(data_dir)["notifyEvents"].clone();
    tokio::spawn(async move { notify(&dir, event, &events, ok).await });
}

/// Sends the test message.
pub async fn test(data_dir: &std::path::Path) -> Value {
    send(data_dir, TEST[0], TEST[1], 3, Vec::new()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("nemos-notify-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn saves_and_clears_the_settings() {
        let d = dir("crud");
        assert_eq!(view(&d)["configured"], false);
        assert!(save(&d, &json!({ "server": "nope" }))
            .get("error")
            .is_some());
        assert!(save(&d, &json!({ "topic": "court" }))
            .get("error")
            .is_some());
        assert!(save(
            &d,
            &json!({ "server": "https://ntfy.sh", "topic": "court" })
        )
        .get("error")
        .is_some());
        let r = save(
            &d,
            &json!({ "server": "https://mon.ntfy", "topic": "court", "token": "abc" }),
        );
        assert_eq!(r["ok"], true);
        let v = view(&d);
        assert_eq!(v["configured"], true);
        assert_eq!(v["server"], "https://mon.ntfy");
        assert_eq!(v["hasToken"], true);
        assert_eq!(v["public"], false);
        clear(&d);
        assert_eq!(view(&d)["configured"], false);
    }

    #[test]
    fn makes_a_long_random_topic() {
        let t = random_topic();
        assert!(t.starts_with("nemos-"));
        assert!(t.chars().count() >= PUBLIC_MIN);
        assert_ne!(t, random_topic());
    }

    #[test]
    fn skips_a_disabled_event() {
        let d = dir("events");
        let r = futures_lite_block(notify(&d, "summary", &json!({ "summary": false }), true));
        assert_eq!(r["skipped"], true);
    }

    // The async `notify` never reaches the network when the event is off, so a tiny blocking helper is fine.
    fn futures_lite_block<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(fut)
    }
}
