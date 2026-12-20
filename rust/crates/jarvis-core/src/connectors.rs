// Connector model
// Port of connectors-store.js: named connectors (email, notion, slack, discord, teams, gchat,
// webhook) kept in connectors.json as { "connectors": [ ... ] }; each secret lives in
// MES_CLES.txt under CONNECTOR_<ID>_<SECRET> and never goes back to the page.

use std::path::Path;

use serde_json::{json, Map, Value};

pub const TYPES: &[&str] = &[
    "email", "notion", "slack", "discord", "teams", "gchat", "webhook",
];
pub const CHAT: &[&str] = &["slack", "discord", "teams", "gchat"];
const SECRET: &[(&str, &str)] = &[
    ("email", "PASSWORD"),
    ("notion", "TOKEN"),
    ("slack", "URL"),
    ("discord", "URL"),
    ("teams", "URL"),
    ("gchat", "URL"),
    ("webhook", "URL"),
];

/// The secret name for a connector, e.g. `CONNECTOR_ABCDEF0123_URL`.
pub fn key_name(id: &str, kind: &str) -> String {
    let suffix = SECRET
        .iter()
        .find(|(t, _)| *t == kind)
        .map(|(_, s)| *s)
        .unwrap_or("URL");
    format!("CONNECTOR_{}_{}", id.to_uppercase(), suffix)
}

/// Read `connectors.json`; a missing or damaged file reads as an empty list, like Node.
pub fn read(data_dir: &Path) -> Vec<Map<String, Value>> {
    let path = data_dir.join("connectors.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    let Some(arr) = v.get("connectors").and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(Value::as_object)
        .filter(|c| {
            let kind = c.get("type").and_then(Value::as_str).unwrap_or("");
            let id = c.get("id").and_then(Value::as_str).unwrap_or("");
            TYPES.contains(&kind) && is_connector_id(id)
        })
        .cloned()
        .collect()
}

fn write(data_dir: &Path, list: &[Map<String, Value>]) {
    let path = data_dir.join("connectors.json");
    let doc = json!({ "connectors": list });
    if let Ok(text) = serde_json::to_string_pretty(&doc) {
        let _ = std::fs::write(&path, text);
    }
}

/// Node's `/^[a-z0-9]{6,20}$/` for connector ids.
pub fn is_connector_id(id: &str) -> bool {
    (6..=20).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

fn new_id(taken: &[Map<String, Value>]) -> String {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut n = seed;
    loop {
        let id = format!("{:010x}", n & 0xff_ffff_ffff);
        if !taken
            .iter()
            .any(|c| c.get("id").and_then(Value::as_str) == Some(id.as_str()))
        {
            return id;
        }
        n = n
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
    }
}

fn clean_name(v: Option<&Value>) -> String {
    v.and_then(Value::as_str)
        .unwrap_or("")
        .replace(['\r', '\n'], " ")
        .trim()
        .chars()
        .take(60)
        .collect()
}

/// What the page may see: never a secret, only whether it is set.
fn view(c: &Map<String, Value>, has_secret: bool) -> Map<String, Value> {
    let kind = c.get("type").and_then(Value::as_str).unwrap_or("");
    let mut out = json!({
        "id": c.get("id").cloned().unwrap_or(Value::Null),
        "type": kind,
        "name": c.get("name").cloned().unwrap_or(Value::Null),
        "description": c.get("description").cloned().unwrap_or_else(|| json!("")),
        "template": c.get("template").cloned().unwrap_or(Value::Null),
    })
    .as_object()
    .unwrap()
    .clone();
    match kind {
        "email" => {
            // The sending server's settings, with mailer.js defaults for the missing ones.
            for (key, default) in email_defaults() {
                out.insert(key.to_owned(), c.get(key).cloned().unwrap_or(default));
            }
            out.insert("hasPassword".into(), Value::Bool(has_secret));
            let host = out.get("host").and_then(Value::as_str).unwrap_or("");
            let from = out.get("fromEmail").and_then(Value::as_str).unwrap_or("");
            let user = out.get("user").and_then(Value::as_str).unwrap_or("");
            out.insert(
                "ready".into(),
                Value::Bool(
                    !host.is_empty() && !from.is_empty() && (has_secret || user.is_empty()),
                ),
            );
        }
        "notion" => {
            let on = has_secret;
            let meetings = c.get("meetingsDb").and_then(Value::as_str).unwrap_or("");
            let tasks = c.get("tasksDb").and_then(Value::as_str).unwrap_or("");
            out.insert("meetingsDb".into(), Value::String(meetings.to_owned()));
            out.insert("tasksDb".into(), Value::String(tasks.to_owned()));
            out.insert(
                "hidden".into(),
                c.get("hidden").cloned().unwrap_or_else(|| json!([])),
            );
            out.insert("hasToken".into(), Value::Bool(has_secret));
            out.insert("mcp".into(), Value::String(String::new()));
            out.insert("connected".into(), Value::Bool(on));
            out.insert("ready".into(), Value::Bool(on && !meetings.is_empty()));
            out.insert("tasks".into(), Value::Bool(on && !tasks.is_empty()));
        }
        _ => {
            out.insert("hasUrl".into(), Value::Bool(has_secret));
            if kind == "webhook" {
                let method = c.get("method").and_then(Value::as_str).unwrap_or("POST");
                out.insert("method".into(), Value::String(method.to_owned()));
            }
            out.insert("ready".into(), Value::Bool(has_secret));
        }
    }
    out
}

/// mailer.js DEFAULTS.
fn email_defaults() -> Vec<(&'static str, Value)> {
    vec![
        ("host", json!("")),
        ("port", json!(465)),
        ("security", json!("ssl")),
        ("user", json!("")),
        ("fromEmail", json!("")),
        ("fromName", json!("")),
    ]
}

/// The list shown to the page; `has_secret` says whether the connector's secret is set.
pub fn list(data_dir: &Path, has_secret: impl Fn(&str, &str) -> bool) -> Vec<Map<String, Value>> {
    read(data_dir)
        .iter()
        .map(|c| {
            let id = c.get("id").and_then(Value::as_str).unwrap_or("");
            let kind = c.get("type").and_then(Value::as_str).unwrap_or("");
            view(c, has_secret(id, kind))
        })
        .collect()
}

/// Create a connector from `{ type, name }`; the secret comes later.
pub fn create(
    data_dir: &Path,
    body: &Value,
    has_secret: impl Fn(&str, &str) -> bool,
) -> Result<Map<String, Value>, String> {
    let kind = body.get("type").and_then(Value::as_str).unwrap_or("");
    if !TYPES.contains(&kind) {
        return Err("Type de connecteur inconnu.".to_owned());
    }
    let name = clean_name(body.get("name"));
    if name.is_empty() {
        return Err("Donne un nom au connecteur.".to_owned());
    }
    let mut list = read(data_dir);
    let mut c = json!({
        "id": new_id(&list),
        "type": kind,
        "name": name,
    })
    .as_object()
    .unwrap()
    .clone();
    if kind == "notion" {
        c.insert("meetingsDb".into(), json!(""));
        c.insert("tasksDb".into(), json!(""));
        c.insert("hidden".into(), json!([]));
    }
    if kind == "webhook" {
        c.insert("method".into(), json!("POST"));
    }
    let out = view(&c, false);
    list.push(c);
    write(data_dir, &list);
    let _ = has_secret;
    Ok(json!({ "ok": true, "connector": out })
        .as_object()
        .unwrap()
        .clone())
}

/// Update a connector's name, description, template or webhook method.
pub fn update(
    data_dir: &Path,
    id: &str,
    body: &Value,
    has_secret: impl Fn(&str, &str) -> bool,
) -> Result<Map<String, Value>, String> {
    let mut list = read(data_dir);
    let Some(c) = list
        .iter_mut()
        .find(|c| c.get("id").and_then(Value::as_str) == Some(id))
    else {
        return Err("Connecteur introuvable.".to_owned());
    };
    if body.get("name").is_some() {
        let name = clean_name(body.get("name"));
        if name.is_empty() {
            return Err("Donne un nom au connecteur.".to_owned());
        }
        c.insert("name".into(), Value::String(name));
    }
    if let Some(d) = body.get("description").and_then(Value::as_str) {
        c.insert(
            "description".into(),
            Value::String(d.trim().chars().take(600).collect()),
        );
    }
    if let Some(t) = body.get("template") {
        let body_text = t.get("body").and_then(Value::as_str).unwrap_or("");
        let cleaned = if body_text.trim().is_empty() {
            Value::Null
        } else {
            json!({
                "subject": t.get("subject").and_then(Value::as_str).unwrap_or("")
                    .replace(['\r', '\n'], " ").trim().chars().take(300).collect::<String>(),
                "body": body_text.chars().take(5000).collect::<String>(),
            })
        };
        c.insert("template".into(), cleaned);
    }
    if c.get("type").and_then(Value::as_str) == Some("webhook") {
        if let Some(m) = body.get("method").and_then(Value::as_str) {
            let method = if m == "GET" { "GET" } else { "POST" };
            c.insert("method".into(), Value::String(method.to_owned()));
        }
    }
    let out = view(
        c,
        has_secret(id, c.get("type").and_then(Value::as_str).unwrap_or("")),
    );
    write(data_dir, &list);
    Ok(json!({ "ok": true, "connector": out })
        .as_object()
        .unwrap()
        .clone())
}

/// Remove a connector.
pub fn remove(data_dir: &Path, id: &str) -> Result<Map<String, Value>, String> {
    let mut list = read(data_dir);
    let before = list.len();
    list.retain(|c| c.get("id").and_then(Value::as_str) != Some(id));
    if list.len() == before {
        return Err("Connecteur introuvable.".to_owned());
    }
    write(data_dir, &list);
    Ok(json!({ "ok": true }).as_object().unwrap().clone())
}

/// `{titre} {date} {participants} {compte rendu}`; a line about a missing value goes away with it.
pub fn fill_template(text: &str, values: &Map<String, Value>) -> String {
    let get = |k: &str| values.get(k).and_then(Value::as_str).unwrap_or("");
    let has_participants = !get("participants").is_empty();
    text.split('\n')
        .filter(|line| !line.contains("{participants}") || has_participants)
        .collect::<Vec<_>>()
        .join("\n")
        .replace("{titre}", get("titre"))
        .replace("{date}", get("date"))
        .replace("{participants}", get("participants"))
        .replace("{compte rendu}", get("compte rendu"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d =
            std::env::temp_dir().join(format!("jarvis-connectors-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn creates_lists_updates_and_removes() {
        let d = dir("crud");
        let none = |_: &str, _: &str| false;
        assert!(create(&d, &json!({ "type": "nope", "name": "x" }), none).is_err());
        assert!(create(&d, &json!({ "type": "slack", "name": "  " }), none).is_err());
        let made = create(&d, &json!({ "type": "slack", "name": "Équipe" }), none).unwrap();
        let id = made["connector"]["id"].as_str().unwrap().to_owned();
        assert!(is_connector_id(&id), "id {id} should look like Node's");
        assert_eq!(list(&d, none).len(), 1);
        assert_eq!(list(&d, none)[0]["name"], "Équipe");
        update(&d, &id, &json!({ "name": "Équipe 2" }), none).unwrap();
        assert_eq!(list(&d, none)[0]["name"], "Équipe 2");
        assert!(update(&d, "missing0", &json!({}), none).is_err());
        remove(&d, &id).unwrap();
        assert!(list(&d, none).is_empty());
        assert!(remove(&d, &id).is_err());
    }

    #[test]
    fn writes_the_node_file_shape() {
        let d = dir("shape");
        let none = |_: &str, _: &str| false;
        create(&d, &json!({ "type": "webhook", "name": "Hook" }), none).unwrap();
        let text = std::fs::read_to_string(d.join("connectors.json")).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert!(v.get("connectors").and_then(Value::as_array).is_some());
        assert_eq!(v["connectors"][0]["method"], "POST");
    }

    #[test]
    fn unknown_types_and_bad_ids_are_dropped_on_read() {
        let d = dir("types");
        std::fs::write(
            d.join("connectors.json"),
            r#"{"connectors":[{"type":"slack","id":"abcdef0123","name":"ok"},{"type":"weird","id":"abcdef0123","name":"no"},{"type":"slack","id":"BAD","name":"no"}]}"#,
        )
        .unwrap();
        let got = list(&d, |_, _| false);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0]["type"], "slack");
    }

    #[test]
    fn fills_templates_and_drops_empty_lines() {
        let mut v = Map::new();
        v.insert("titre".into(), json!("Point"));
        v.insert("compte rendu".into(), json!("Tout va bien"));
        let out = fill_template(
            "Titre : {titre}\nParticipants : {participants}\n{compte rendu}",
            &v,
        );
        assert_eq!(out, "Titre : Point\nTout va bien");
    }
}
