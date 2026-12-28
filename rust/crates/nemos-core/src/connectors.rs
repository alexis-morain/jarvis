// Connector model
// Port of connectors-store.js: named connectors (email, notion, slack, discord, teams, gchat,
// webhook, todoist, things) kept in connectors.json as { "connectors": [ ... ] }; each secret lives in
// MES_CLES.txt under CONNECTOR_<ID>_<SECRET> and never goes back to the page.

use std::collections::HashMap;
use std::path::Path;

use serde_json::{json, Map, Value};

use regex::Regex;

use crate::connector;
use crate::js::string;
use crate::keys::read_keys;

pub const TYPES: &[&str] = &[
    "email", "notion", "slack", "discord", "teams", "gchat", "webhook", "todoist", "things",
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
    ("todoist", "TOKEN"),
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

fn is_list(v: &Value) -> bool {
    v.get("connectors").is_some_and(Value::is_array)
}

/// Read `connectors.json`; a missing or damaged file reads as an empty list, like Node.
pub fn read(data_dir: &Path) -> Vec<Map<String, Value>> {
    let path = data_dir.join("connectors.json");
    // read as `write` judges it: what one takes for sound, the other must not take for empty
    let v =
        crate::safe_file::read_json(&path, is_list).map_or(None, crate::safe_file::Found::value);
    let Some(arr) = v
        .as_ref()
        .and_then(|v| v.get("connectors"))
        .and_then(Value::as_array)
    else {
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

fn write(data_dir: &Path, list: &[Map<String, Value>]) -> Result<(), String> {
    let path = data_dir.join("connectors.json");
    let doc = json!({ "connectors": list });
    crate::safe_file::write_json(&path, &doc, is_list)
        .map_err(|_| crate::safe_file::NOT_SAVED.to_owned())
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

/// The working server behind a Notion connected in one click, if any.
fn server_of(c: &Map<String, Value>, servers: &[Map<String, Value>]) -> String {
    let id = string(c.get("mcp"));
    let live = |s: &&Map<String, Value>| {
        s.get("id") == c.get("mcp")
            && s.get("enabled") == Some(&json!(true))
            && s.get("expired") != Some(&json!(true))
    };
    if !id.is_empty() && servers.iter().any(|s| live(&s)) {
        id
    } else {
        String::new()
    }
}

/// What the page may see: never a secret, only whether it is set.
fn view(
    c: &Map<String, Value>,
    keys: &HashMap<String, String>,
    servers: &[Map<String, Value>],
) -> Map<String, Value> {
    let id = c.get("id").and_then(Value::as_str).unwrap_or("");
    let kind = c.get("type").and_then(Value::as_str).unwrap_or("");
    let has_secret = keys.contains_key(&key_name(id, kind));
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
            let server = server_of(c, servers);
            let on = has_secret || !server.is_empty();
            let meetings = c.get("meetingsDb").and_then(Value::as_str).unwrap_or("");
            let tasks = c.get("tasksDb").and_then(Value::as_str).unwrap_or("");
            out.insert("meetingsDb".into(), Value::String(meetings.to_owned()));
            out.insert("tasksDb".into(), Value::String(tasks.to_owned()));
            out.insert(
                "hidden".into(),
                c.get("hidden").cloned().unwrap_or_else(|| json!([])),
            );
            out.insert("hasToken".into(), Value::Bool(has_secret));
            out.insert("mcp".into(), Value::String(server));
            out.insert("connected".into(), Value::Bool(on));
            out.insert("ready".into(), Value::Bool(on && !meetings.is_empty()));
            out.insert("tasks".into(), Value::Bool(on && !tasks.is_empty()));
        }
        "todoist" => {
            out.insert("project".into(), json!(string(c.get("project"))));
            out.insert("hasToken".into(), Value::Bool(has_secret));
            out.insert("ready".into(), Value::Bool(has_secret));
            out.insert("tasks".into(), Value::Bool(has_secret));
        }
        // no account: Things opens a link, and only exists on macOS
        "things" => {
            let mac = cfg!(target_os = "macos");
            out.insert("ready".into(), Value::Bool(mac));
            out.insert("tasks".into(), Value::Bool(mac));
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

/// The list shown to the page; the secrets are read once, like Node's `const keys = readKeys()`.
pub fn list(data_dir: &Path) -> Vec<Map<String, Value>> {
    let keys = read_keys(data_dir);
    let servers = crate::mcp::list(data_dir);
    read(data_dir)
        .iter()
        .map(|c| view(c, &keys, &servers))
        .collect()
}

/// Create a connector from `{ type, name }`; the secret comes later.
pub fn create(data_dir: &Path, body: &Value) -> Result<Map<String, Value>, String> {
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
    if kind == "todoist" {
        c.insert("project".into(), json!(""));
    }
    list.push(c);
    write(data_dir, &list)?;
    let out = view(&list[list.len() - 1], &read_keys(data_dir), &[]);
    Ok(json!({ "ok": true, "connector": out })
        .as_object()
        .unwrap()
        .clone())
}

/// Update a connector's name, description, template or webhook method.
pub async fn update(data_dir: &Path, id: &str, body: &Value) -> Result<Map<String, Value>, String> {
    // Notion is asked before anything is read or written: the file may change meanwhile
    let token = body
        .get("token")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let notion = read(data_dir)
        .iter()
        .any(|c| string(c.get("id")) == id && string(c.get("type")) == "notion");
    if !token.is_empty() && notion {
        if !connector::token_ok(token) {
            return Err(
                "Cette clé ne ressemble pas à une clé Notion (elle commence par ntn_ ou secret_)."
                    .to_owned(),
            );
        }
        connector::ok(connector::check_token(token).await)?;
    }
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
    let kind = string(c.get("type"));
    let mut secret = String::new();
    match kind.as_str() {
        "notion" => {
            c.extend(connector::clean_conf(body)?);
            secret = token.to_owned();
        }
        "email" => {
            if body.get("host").is_some() || body.get("fromEmail").is_some() {
                let conf = crate::mailer::clean_conf(body)?;
                c.extend(conf.as_object().cloned().unwrap_or_default());
            }
            let password = string(body.get("password"));
            if !password.is_empty() {
                secret = encode(&password);
            }
        }
        "todoist" => {
            if token.chars().any(char::is_whitespace) || token.chars().count() > 200 {
                return Err("Ce jeton Todoist n'est pas valide : copie-le à nouveau.".to_owned());
            }
            secret = token.to_owned();
            if let Some(p) = body.get("project") {
                let project = crate::task_apps::todoist_project(&string(Some(p)))?;
                c.insert("project".into(), json!(project));
            }
        }
        "things" => {}
        _ => {
            let url = string(body.get("url")).trim().to_owned();
            if !url.is_empty() {
                check_url(&kind, &url)?;
                secret = url;
            }
            if let (Some(m), "webhook") = (body.get("method"), kind.as_str()) {
                let method = if m == "GET" { "GET" } else { "POST" };
                c.insert("method".into(), json!(method));
            }
        }
    }
    if !secret.is_empty() {
        crate::keys::save_key(data_dir, &key_name(id, &kind), &secret)?;
    }
    let snapshot = c.clone();
    write(data_dir, &list)?;
    crate::notion::clear_cache();
    let out = view(&snapshot, &read_keys(data_dir), &crate::mcp::list(data_dir));
    Ok(json!({ "ok": true, "connector": out })
        .as_object()
        .unwrap()
        .clone())
}

/// Each chat gives an address of its own shape; a webhook goes over https, or to this computer.
fn check_url(kind: &str, url: &str) -> Result<(), String> {
    let (pattern, error) = match kind {
        "slack" => (r"^https://hooks\.slack\.com/(services|workflows|triggers)/", "Une adresse Slack commence par https://hooks.slack.com/…"),
        "discord" => (r"^https://([a-z]+\.)?discord(app)?\.com/api/webhooks/", "Une adresse Discord commence par https://discord.com/api/webhooks/…"),
        "teams" => (r"^https://[a-z0-9.-]+\.(logic\.azure\.com|webhook\.office\.com|powerplatform\.com)(:\d+)?/", "Colle l'adresse donnée par le workflow Teams (elle contient logic.azure.com, powerplatform.com ou webhook.office.com)."),
        "gchat" => (r"^https://chat\.googleapis\.com/v1/spaces/", "Une adresse Google Chat commence par https://chat.googleapis.com/v1/spaces/…"),
        _ => (r"^(https://|http://(localhost|127\.0\.0\.1)[:/])", "L'adresse du webhook doit commencer par https://"),
    };
    let ok = Regex::new(&format!(r#"(?i){pattern}[^\s"'<>]{{6,1500}}$"#))
        .unwrap()
        .is_match(url);
    if ok {
        Ok(())
    } else {
        Err(error.to_owned())
    }
}

/// Sends a message (text) or, to a webhook, the given fields.
pub async fn post(c: &Value, text: &str, args: &Value) -> Value {
    let (kind, url) = (string(c.get("type")), string(c.get("url")));
    if url.is_empty() {
        return json!({ "error": "Colle d'abord l'adresse." });
    }
    if CHAT.contains(&kind.as_str()) {
        return post_chat(
            &kind,
            &url,
            text,
            "Recrée-la et colle-la dans le connecteur.",
        )
        .await;
    }
    let method = if c.get("method") == Some(&json!("GET")) {
        "GET"
    } else {
        "POST"
    };
    post_webhook(&url, method, args).await
}

/// "Tester": a real message, or a question to Notion.
pub async fn test(data_dir: &Path, id: &str) -> Result<Value, String> {
    let c = full(data_dir, id).ok_or("Connecteur introuvable.")?;
    let kind = string(c.get("type"));
    let done = |message: String| Ok(json!({ "ok": true, "message": message }));
    if kind == "notion" {
        return done(crate::notion::check(data_dir, &c).await?);
    }
    if kind == "todoist" {
        let token = string(c.get("token"));
        return done(crate::task_apps::todoist_check(crate::task_apps::TODOIST_API, &token).await?);
    }
    if kind == "things" {
        crate::task_apps::things_open("things:///show?id=inbox").await?;
        return done("Things s'est ouvert sur ta boîte de réception.".to_owned());
    }
    if kind == "email" {
        let to = string(c.get("fromEmail"));
        let html = "<p>Bonjour,</p><p>Si tu lis ce message, Nemos sait envoyer des e-mails. 🎉</p>";
        let password = string(c.get("password"));
        let r = crate::mailer::send(
            &c,
            &password,
            &json!([to]),
            &json!([]),
            "Test d'envoi depuis Nemos",
            html,
        )
        .await;
        connector::ok(r)?;
        return done(format!("E-mail de test envoyé à {to} : vérifie ta boîte."));
    }
    let said = "Test depuis Nemos : ce connecteur fonctionne.";
    let r = connector::ok(post(&c, said, &json!({ "event": "test", "text": said })).await)?;
    if CHAT.contains(&kind.as_str()) {
        Ok(r)
    } else {
        done("Le webhook a bien reçu le test.".to_owned())
    }
}

/// Remove a connector.
pub fn remove(data_dir: &Path, id: &str) -> Result<Map<String, Value>, String> {
    let mut list = read(data_dir);
    let Some(at) = list
        .iter()
        .position(|c| c.get("id").and_then(Value::as_str) == Some(id))
    else {
        return Err("Connecteur introuvable.".to_owned());
    };
    let gone = list.remove(at);
    // the list first: a connector still in it keeps its key
    write(data_dir, &list)?;
    let key = key_name(id, &string(gone.get("type")));
    if let Err(e) = crate::keys::remove_key(data_dir, &key) {
        list.insert(at, gone);
        write(data_dir, &list)?;
        return Err(e);
    }
    crate::notion::clear_cache();
    Ok(json!({ "ok": true }).as_object().unwrap().clone())
}

/// An older "outil" (outils.json) becomes a connector of every app; true once its address reads back.
pub fn adopt(
    data_dir: &Path,
    kind: &str,
    name: &str,
    description: &str,
    method: &str,
    url: &str,
) -> bool {
    let mut list = read(data_dir);
    let mut c = json!({
        "id": new_id(&list),
        "type": kind,
        "name": if clean_name(Some(&Value::String(name.to_owned()))).is_empty() {
            kind.to_owned()
        } else {
            clean_name(Some(&Value::String(name.to_owned())))
        },
        "description": description.chars().take(600).collect::<String>(),
    })
    .as_object()
    .unwrap()
    .clone();
    if kind == "webhook" {
        c.insert(
            "method".into(),
            Value::String(if method == "GET" { "GET" } else { "POST" }.to_owned()),
        );
    }
    let id = c.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
    let _ = crate::keys::save_key(data_dir, &key_name(&id, kind), url);
    if read_keys(data_dir)
        .get(&key_name(&id, kind))
        .map(String::as_str)
        != Some(url)
    {
        return false;
    }
    list.push(c);
    if write(data_dir, &list).is_err() {
        return false;
    }
    read(data_dir)
        .iter()
        .any(|x| x.get("id").and_then(Value::as_str) == Some(id.as_str()))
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

/// Notion was just connected in one click: the meetings and tasks now go through it. The bases already chosen stay when
/// this connection sees them; else the old key keeps working and a second entry is made.
pub async fn link_notion(data_dir: &Path, server_id: &str) {
    crate::notion::clear_cache();
    let live: Vec<String> = crate::mcp::list(data_dir)
        .iter()
        .map(|s| string(s.get("id")))
        .collect();
    let start = read(data_dir);
    if start.iter().any(|c| string(c.get("mcp")) == server_id) {
        return;
    }
    let mut linked = None;
    for c in start
        .iter()
        .filter(|c| string(c.get("type")) == "notion" && !live.contains(&string(c.get("mcp"))))
    {
        let base = string(c.get("meetingsDb"));
        let conf = json!({ "id": c.get("id"), "mcp": server_id, "meetingsDb": base });
        if base.is_empty()
            || crate::notion::status(data_dir, &conf)
                .await
                .get("error")
                .is_none()
        {
            linked = Some(string(c.get("id")));
            break;
        }
    }
    // read again: Notion took its time to answer
    let mut list = read(data_dir);
    if let Some(c) = list
        .iter_mut()
        .find(|c| linked.as_deref() == Some(string(c.get("id")).as_str()))
    {
        c.insert("mcp".to_owned(), json!(server_id));
        if write(data_dir, &list).is_err() {
            return;
        }
        // the same bases are read without it: "Débrancher" must leave nothing behind
        let _ = crate::keys::remove_key(data_dir, &key_name(&linked.unwrap_or_default(), "notion"));
        return;
    }
    let c = json!({
        "id": new_id(&list), "type": "notion", "name": "Notion",
        "meetingsDb": "", "tasksDb": "", "hidden": [], "mcp": server_id,
    });
    list.extend(c.as_object().cloned());
    let _ = write(data_dir, &list);
}

/// At start, a connection whose link failed (no network at that moment) is tried again
/// (connectors-store.js `relink`).
pub async fn relink(data_dir: &Path) {
    let linked: Vec<String> = read(data_dir)
        .iter()
        .map(|c| crate::js::string(c.get("mcp")))
        .collect();
    for s in crate::mcp::list(data_dir) {
        if s.get("oauth").and_then(Value::as_bool) == Some(true)
            && crate::js::string(s.get("service")) == "notion"
            && !linked.contains(&crate::js::string(s.get("id")))
        {
            link_notion(data_dir, &crate::js::string(s.get("id"))).await;
        }
    }
}

/// The settings with the secret, as connector.js / mailer.js take them (server side only).
pub fn full(data_dir: &Path, id: &str) -> Option<Value> {
    let list = read(data_dir);
    let c = list
        .iter()
        .find(|x| x.get("id").and_then(Value::as_str) == Some(id))?;
    let kind = c.get("type").and_then(Value::as_str).unwrap_or("");
    let secret = read_keys(data_dir)
        .get(&key_name(id, kind))
        .cloned()
        .unwrap_or_default();
    let mut out = c.clone();
    if kind == "email" {
        for (k, d) in email_defaults() {
            out.entry(k).or_insert(d);
        }
        out.insert("password".into(), Value::String(decode(&secret)));
    } else if kind == "todoist" {
        out.insert("token".into(), Value::String(secret));
    } else if kind == "notion" {
        out.insert("token".into(), Value::String(secret));
        out.insert(
            "mcp".into(),
            Value::String(server_of(c, &crate::mcp::list(data_dir))),
        );
    } else {
        out.insert("url".into(), Value::String(secret));
    }
    Some(Value::Object(out))
}

fn encode(v: &str) -> String {
    use base64::Engine;
    format!(
        "b64:{}",
        base64::engine::general_purpose::STANDARD.encode(v)
    )
}

/// The SMTP password is stored base64-encoded so that any character survives in MES_CLES.txt.
fn decode(v: &str) -> String {
    let Some(b) = v.strip_prefix("b64:") else {
        return v.to_owned();
    };
    use base64::Engine;
    base64::engine::general_purpose::STANDARD
        .decode(b)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or_default()
}

/// The message text a chat tool sends, whatever field the model filled.
pub fn chat_text(args: &Value) -> String {
    if let Some(t) = ["text", "message", "texte", "content"]
        .iter()
        .find_map(|k| args.get(*k).and_then(Value::as_str))
    {
        if !t.trim().is_empty() {
            return t.trim().to_owned();
        }
    }
    match args.as_object() {
        Some(o) => o
            .iter()
            .map(|(k, v)| {
                format!(
                    "{k} : {}",
                    v.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| v.to_string())
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
        None => String::new(),
    }
}

const CHAT_NAMES: &[(&str, &str)] = &[
    ("slack", "Slack"),
    ("discord", "Discord"),
    ("teams", "Teams"),
    ("gchat", "Google Chat"),
];

/// Slack, Discord, Teams and Google Chat each take a slightly different message body.
pub async fn post_chat(kind: &str, url: &str, text: &str, again: &str) -> Value {
    if text.is_empty() {
        return json!({ "error": "Le message est vide." });
    }
    let name = CHAT_NAMES
        .iter()
        .find(|(k, _)| *k == kind)
        .map(|(_, n)| *n)
        .unwrap_or(kind);
    let parts: Vec<String> = if kind == "discord" {
        let chars: Vec<char> = text.chars().collect();
        chars
            .chunks(1990)
            .take(5)
            .map(|c| c.iter().collect())
            .collect()
    } else {
        let limit = if kind == "gchat" { 4000 } else { 30000 };
        vec![text.chars().take(limit).collect()]
    };
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
    {
        Ok(c) => c,
        Err(_) => {
            return json!({ "error": "Impossible de joindre l'outil (vérifie ta connexion)." })
        }
    };
    let tags = Regex::new(r"<[^>]+>").unwrap();
    for part in parts {
        let body = if kind == "discord" {
            json!({ "content": part, "username": "Nemos" })
        } else if kind == "teams" {
            json!({ "type": "message", "attachments": [{ "contentType": "application/vnd.microsoft.card.adaptive", "contentUrl": Value::Null, "content": {
                "$schema": "http://adaptivecards.io/schemas/adaptive-card.json", "type": "AdaptiveCard", "version": "1.4",
                "body": [{ "type": "TextBlock", "text": part, "wrap": true }] } }] })
        } else {
            json!({ "text": part })
        };
        let Ok(res) = client.post(url).json(&body).send().await else {
            return json!({ "error": "Impossible de joindre l'outil (vérifie ta connexion)." });
        };
        if !res.status().is_success() {
            let status = res.status().as_u16();
            if [401, 403, 404].contains(&status) {
                return json!({ "error": format!("{name} ne reconnaît pas cette adresse : elle a peut-être été supprimée. {again}") });
            }
            let raw = res.text().await.unwrap_or_default();
            let detail = tags
                .replace_all(&raw, " ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let detail: String = detail.chars().take(160).collect();
            return json!({ "error": format!("{name} refuse le message ({status}){}.", if detail.is_empty() { String::new() } else { format!(" : {detail}") }) });
        }
    }
    json!({ "ok": true, "message": format!("Message publié sur {name}.") })
}

/// A webhook call: the fields in the query (GET) or in the JSON body (POST).
pub async fn post_webhook(url: &str, method: &str, args: &Value) -> Value {
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
    {
        Ok(c) => c,
        Err(_) => {
            return json!({ "error": "Impossible de joindre le webhook (vérifie ta connexion)." })
        }
    };
    let res = if method == "GET" {
        let Ok(mut u) = url::Url::parse(url) else {
            return json!({ "error": "Impossible de joindre le webhook (vérifie ta connexion)." });
        };
        if let Some(o) = args.as_object() {
            for (k, v) in o {
                u.query_pairs_mut().append_pair(
                    k,
                    &v.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| v.to_string()),
                );
            }
        }
        client.get(u).send().await
    } else {
        let mut body = args.as_object().cloned().unwrap_or_default();
        body.insert("source".into(), json!("nemos"));
        client.post(url).json(&Value::Object(body)).send().await
    };
    let Ok(res) = res else {
        return json!({ "error": "Impossible de joindre le webhook (vérifie ta connexion)." });
    };
    let status = res.status();
    let body: String = res
        .text()
        .await
        .unwrap_or_default()
        .chars()
        .take(2000)
        .collect();
    if !status.is_success() {
        return json!({ "error": format!("Le webhook a répondu une erreur ({}).", status.as_u16()) });
    }
    let mut msg = String::new();
    if let Ok(j) = serde_json::from_str::<Value>(&body) {
        let raw = j
            .get("message")
            .or_else(|| j.get("text"))
            .or_else(|| j.get("result"))
            .cloned()
            .unwrap_or(Value::Null);
        msg = raw.as_str().map(str::to_owned).unwrap_or_else(|| {
            if raw.is_null() {
                String::new()
            } else {
                raw.to_string()
            }
        });
    } else if !body.trim_start().starts_with('<') {
        msg = body;
    }
    let message: String = msg.chars().take(400).collect();
    json!({
        "ok": true,
        "message": if message.is_empty() { "C'est fait.".to_owned() } else { message },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d =
            std::env::temp_dir().join(format!("nemos-connectors-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[tokio::test]
    async fn creates_lists_updates_and_removes() {
        let d = dir("crud");
        assert!(create(&d, &json!({ "type": "nope", "name": "x" })).is_err());
        assert!(create(&d, &json!({ "type": "slack", "name": "  " })).is_err());
        let made = create(&d, &json!({ "type": "slack", "name": "Équipe" })).unwrap();
        let id = made["connector"]["id"].as_str().unwrap().to_owned();
        assert!(is_connector_id(&id), "id {id} should look like Node's");
        assert_eq!(list(&d).len(), 1);
        assert_eq!(list(&d)[0]["name"], "Équipe");
        update(&d, &id, &json!({ "name": "Équipe 2" }))
            .await
            .unwrap();
        assert_eq!(list(&d)[0]["name"], "Équipe 2");
        assert!(update(&d, "missing0", &json!({})).await.is_err());
        remove(&d, &id).unwrap();
        assert!(list(&d).is_empty());
        assert!(remove(&d, &id).is_err());
    }

    #[test]
    fn writes_the_node_file_shape() {
        let d = dir("shape");
        create(&d, &json!({ "type": "webhook", "name": "Hook" })).unwrap();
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
        let got = list(&d);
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

    #[tokio::test]
    async fn keeps_the_todoist_token_out_of_the_page() {
        let d = dir("todoist");
        let made = create(&d, &json!({ "type": "todoist", "name": "Todoist" })).unwrap();
        let id = made["connector"]["id"].as_str().unwrap().to_owned();
        assert_eq!(list(&d)[0]["ready"], false);
        let link = "https://app.todoist.com/app/project/travail-6XGgm6PHrGgMpCFX";
        let r = update(
            &d,
            &id,
            &json!({ "token": " 0123456789abcdef ", "project": link }),
        )
        .await
        .unwrap();
        assert_eq!(r["connector"]["project"], "6XGgm6PHrGgMpCFX");
        let shown = Value::Object(list(&d)[0].clone());
        assert_eq!(shown["hasToken"], true);
        assert_eq!(shown["tasks"], true);
        assert!(!shown.to_string().contains("0123456789abcdef"));
        assert_eq!(full(&d, &id).unwrap()["token"], "0123456789abcdef");
        assert!(update(&d, &id, &json!({ "project": "pas un projet !" }))
            .await
            .is_err());
        remove(&d, &id).unwrap();
        assert!(!read_keys(&d).contains_key(&key_name(&id, "todoist")));
    }

    #[test]
    fn offers_things_on_a_mac_only() {
        let d = dir("things");
        create(&d, &json!({ "type": "things", "name": "Things" })).unwrap();
        let mac = cfg!(target_os = "macos");
        assert_eq!(list(&d)[0]["ready"], mac);
        assert_eq!(list(&d)[0]["tasks"], mac);
    }

    /// A Notion OAuth server, as the one-click connection leaves it in mcp.json.
    const NOTION_SERVER: &str = r#"{"servers":[{"id":"srv123456","name":"Notion","transport":"http","url":"https://mcp.notion.com/mcp","service":"notion","oauth":{"expiresAt":0}}]}"#;

    #[tokio::test]
    async fn links_a_notion_connector_to_its_server() {
        let d = dir("notion-link");
        create(&d, &json!({ "type": "notion", "name": "Notion" })).unwrap();
        std::fs::write(d.join("mcp.json"), NOTION_SERVER).unwrap();
        // the fresh server takes the connector that has none yet
        link_notion(&d, "srv123456").await;
        assert_eq!(crate::js::string(read(&d)[0].get("mcp")), "srv123456");
        // a second server finds no free connector and creates one
        link_notion(&d, "other12345").await;
        assert_eq!(read(&d).len(), 2);
        assert_eq!(crate::js::string(read(&d)[1].get("mcp")), "other12345");
        // relink has nothing left to do
        relink(&d).await;
        assert_eq!(read(&d).len(), 2);
    }

    #[tokio::test]
    async fn relink_finishes_a_link_that_failed_earlier() {
        let d = dir("notion-relink");
        create(&d, &json!({ "type": "notion", "name": "Notion" })).unwrap();
        std::fs::write(d.join("mcp.json"), NOTION_SERVER).unwrap();
        relink(&d).await;
        assert_eq!(crate::js::string(read(&d)[0].get("mcp")), "srv123456");
    }

    #[cfg(unix)]
    #[test]
    fn a_connector_that_cannot_be_removed_keeps_its_key() {
        let d = tempfile::tempdir().unwrap();
        let list = json!({ "connectors": [{ "id": "abcdef1", "type": "webhook", "name": "x" }] });
        std::fs::write(d.path().join("connectors.json"), list.to_string()).unwrap();
        crate::keys::save_key(d.path(), &key_name("abcdef1", "webhook"), "https://x.fr").unwrap();
        let locked = crate::safe_file::testing::locked(d.path(), || remove(d.path(), "abcdef1"));
        assert!(locked.is_err());
        assert_eq!(read(d.path()).len(), 1);
        assert!(read_keys(d.path()).contains_key(&key_name("abcdef1", "webhook")));
        remove(d.path(), "abcdef1").unwrap();
        assert!(read(d.path()).is_empty());
        assert!(!read_keys(d.path()).contains_key(&key_name("abcdef1", "webhook")));
    }

    #[test]
    fn a_damaged_list_is_kept_aside() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("connectors.json"), "{ cut").unwrap();
        write(d.path(), &[]).unwrap();
        assert_eq!(
            crate::safe_file::testing::asides(d.path(), "connectors"),
            ["{ cut"]
        );
    }

    #[test]
    fn a_list_with_a_byte_order_mark_is_read() {
        let d = tempfile::tempdir().unwrap();
        let text = format!(
            "\u{feff}{}",
            json!({ "connectors": [{ "id": "abcdef1", "type": "webhook" }] })
        );
        std::fs::write(d.path().join("connectors.json"), text).unwrap();
        assert_eq!(read(d.path()).len(), 1);
    }
}
