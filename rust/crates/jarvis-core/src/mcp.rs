// MCP servers ("plugins", #174): the user's list, their tools offered to the model, calls after
// confirmation. Port of mcp.js's store side: mcp.json keeps { id, name, transport, command, args,
// url, env/header NAMES, enabled, tools cache }; every env value and header value stays in
// MES_CLES.txt as CONNECTOR_<ID>_ENV_<NAME> / CONNECTOR_<ID>_HEADER_<NAME>.
//
// Not ported yet: starting a stdio/HTTP server, the tool calls, the Claude/ChatGPT/Mistral import
// and the one-click OAuth connection (mcp-client.js, mcp-import.js, mcp-oauth.js).

use std::path::Path;

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::keys::{read_keys, remove_key, save_key};
use crate::services;

/// A stdio server unused for this long is stopped (kept for the future connection code).
pub const IDLE_MS: u64 = 10 * 60000;
/// Per server, in the prompt.
pub const MAX_TOOLS: usize = 40;

/// `{ servers: [ ... ] }`, dropping entries whose id does not look like Node's.
pub fn read(data_dir: &Path) -> Vec<Map<String, Value>> {
    let path = data_dir.join("mcp.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    let Some(arr) = v.get("servers").and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(Value::as_object)
        .filter(|s| is_server_id(s.get("id").and_then(Value::as_str).unwrap_or("")))
        .cloned()
        .collect()
}

fn write(data_dir: &Path, servers: &[Map<String, Value>]) {
    let path = data_dir.join("mcp.json");
    let doc = json!({ "servers": servers });
    if let Ok(text) = serde_json::to_string_pretty(&doc) {
        let _ = std::fs::write(&path, text);
    }
}

/// Node's `/^[a-z0-9]{6,20}$/`.
pub fn is_server_id(id: &str) -> bool {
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
            .any(|s| s.get("id").and_then(Value::as_str) == Some(id.as_str()))
        {
            return id;
        }
        n = n
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
    }
}

/// The upper-case name a secret is stored under, e.g. `CONNECTOR_ABCDEF0123_ENV_TOKEN`.
fn secret_name(id: &str, kind: &str, key: &str) -> String {
    format!("CONNECTOR_{}_{}_{}", id.to_uppercase(), kind, key)
}

/// The key part derived from a name: `MY_TOKEN` stays, anything else becomes `_`.
fn key_part(name: &str) -> String {
    let up = name.to_uppercase();
    let cleaned: String = up
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    let cut: String = trimmed.chars().take(40).collect();
    if cut.is_empty() {
        "X".to_owned()
    } else {
        cut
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

/// `"a b 'c d' \"e f\""` -> `["a", "b", "c d", "e f"]`; only `\"` is an escape, so Windows paths
/// keep their backslashes.
pub fn split_args(value: &Value) -> Vec<String> {
    if let Some(arr) = value.as_array() {
        return arr
            .iter()
            .map(|v| match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .take(60)
            .collect();
    }
    let re = Regex::new(r#""((?:\\"|[^"])*)"|'([^']*)'|(\S+)"#).unwrap();
    re.captures_iter(value.as_str().unwrap_or(""))
        .map(|c| {
            if let Some(m) = c.get(1) {
                m.as_str().replace("\\\"", "\"")
            } else if let Some(m) = c.get(2) {
                m.as_str().to_owned()
            } else {
                c.get(3).map(|m| m.as_str().to_owned()).unwrap_or_default()
            }
        })
        .take(60)
        .collect()
}

fn env_name_ok(name: &str) -> bool {
    let re = Regex::new(r"^[A-Za-z_][A-Za-z0-9_]{0,80}$").unwrap();
    re.is_match(name)
}

fn header_name_ok(name: &str) -> bool {
    let re = Regex::new(r"^[A-Za-z0-9!#$%&'*+.^_`|~-]{1,80}$").unwrap();
    re.is_match(name)
}

fn url_ok(url: &str) -> bool {
    let https = Regex::new(r#"^https://[^\s"'<>]{4,1500}$"#).unwrap();
    let local =
        Regex::new(r#"^http://(localhost|127\.0\.0\.1|\[::1\])([:/][^\s"'<>]{0,1500})?$"#).unwrap();
    https.is_match(url) || local.is_match(url)
}

/// The service of the catalogue a server is about, also for the Notion command people add by hand.
fn service_id_of(s: &Map<String, Value>) -> String {
    if let Some(id) = s
        .get("service")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        return id.to_owned();
    }
    let by_url = services::by_url(s.get("url").and_then(Value::as_str).unwrap_or(""));
    if !by_url.is_empty() {
        return by_url.to_owned();
    }
    let notion = s
        .get("args")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter().any(|v| {
                v.as_str()
                    .map(|s| s.contains("@notionhq/notion-mcp-server"))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false);
    if notion {
        "notion".to_owned()
    } else {
        String::new()
    }
}

/// What the page may see: names only, never a value.
fn view(
    s: &Map<String, Value>,
    keys: &std::collections::HashMap<String, String>,
) -> Map<String, Value> {
    let id = s.get("id").and_then(Value::as_str).unwrap_or("");
    let has_secret = |name: &str| keys.contains_key(name);
    let named = |list: Option<&Value>, kind: &str| -> Vec<Value> {
        list.and_then(Value::as_array)
            .map(|rows| {
                rows.iter()
                    .filter_map(Value::as_object)
                    .map(|e| {
                        let key = e.get("key").and_then(Value::as_str).unwrap_or("");
                        json!({
                            "name": e.get("name").cloned().unwrap_or(Value::Null),
                            "saved": has_secret(&secret_name(id, kind, key)),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let tools: Vec<Value> = s
        .get("tools")
        .and_then(Value::as_array)
        .map(|ts| {
            let ask: Vec<&str> = s
                .get("ask")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            ts.iter()
                .filter_map(Value::as_object)
                .map(|t| {
                    let name = t.get("name").and_then(Value::as_str).unwrap_or("");
                    let read_only = t.get("readOnly").and_then(Value::as_bool).unwrap_or(false);
                    json!({
                        "name": name,
                        "description": t.get("description").and_then(Value::as_str).unwrap_or(""),
                        "readOnly": read_only,
                        "ask": !read_only || ask.contains(&name),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let oauth = s.get("oauth");
    json!({
        "id": id,
        "name": s.get("name").cloned().unwrap_or(Value::Null),
        "transport": s.get("transport").cloned().unwrap_or_else(|| json!("stdio")),
        "command": s.get("command").and_then(Value::as_str).unwrap_or(""),
        "args": s.get("args").cloned().unwrap_or_else(|| json!([])),
        "url": s.get("url").and_then(Value::as_str).unwrap_or(""),
        "env": named(s.get("env"), "ENV"),
        "headers": named(s.get("headers"), "HEADER"),
        "enabled": s.get("enabled").and_then(Value::as_bool).unwrap_or(true),
        "source": s.get("source").and_then(Value::as_str).unwrap_or(""),
        "service": service_id_of(s),
        "oauth": oauth.is_some(),
        "expired": oauth
            .and_then(|o| o.get("expired"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        "tools": tools,
        "toolsAt": s.get("toolsAt").and_then(Value::as_str).unwrap_or(""),
        "error": s.get("error").and_then(Value::as_str).unwrap_or(""),
    })
    .as_object()
    .unwrap()
    .clone()
}

/// The list shown to the page; the secrets are read once, like Node's `const keys = readKeys()`.
pub fn list(data_dir: &Path) -> Vec<Map<String, Value>> {
    let keys = read_keys(data_dir);
    read(data_dir).iter().map(|s| view(s, &keys)).collect()
}

/// Rows: `[{ name, value }]`; an empty value keeps the saved one (when the name is kept).
struct Secrets {
    kept: Vec<Map<String, Value>>,
    to_save: Vec<(String, String)>,
    to_remove: Vec<String>,
}

fn apply_secrets(
    id: &str,
    kind: &str,
    rows: &Value,
    old: &[Map<String, Value>],
    valid_name: fn(&str) -> bool,
) -> Result<Secrets, String> {
    let mut next: Vec<Map<String, Value>> = Vec::new();
    let mut to_save = Vec::new();
    let mut to_remove = Vec::new();
    let slice: Vec<&Value> = rows
        .as_array()
        .map(|a| a.iter().take(40).collect())
        .unwrap_or_default();
    for r in slice {
        let Some(r) = r.as_object() else { continue };
        let name = r
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
        if name.is_empty() {
            continue;
        }
        if !valid_name(&name) {
            let prefix = if kind == "ENV" {
                "Nom de variable invalide : "
            } else {
                "Nom d'en-tête invalide : "
            };
            let shown: String = name.chars().take(40).collect();
            return Err(format!("{prefix}{shown}"));
        }
        if next
            .iter()
            .any(|e| e.get("name").and_then(Value::as_str) == Some(name.as_str()))
        {
            continue;
        }
        let prev = old
            .iter()
            .find(|e| e.get("name").and_then(Value::as_str) == Some(name.as_str()));
        let mut key = prev
            .and_then(|e| e.get("key").and_then(Value::as_str))
            .map(str::to_owned)
            .unwrap_or_else(|| key_part(&name));
        if prev.is_none() {
            let base = key.clone();
            let mut n = 2;
            while next
                .iter()
                .any(|e| e.get("key").and_then(Value::as_str) == Some(key.as_str()))
                || old.iter().any(|e| {
                    e.get("key").and_then(Value::as_str) == Some(key.as_str())
                        && e.get("name").and_then(Value::as_str) != Some(name.as_str())
                })
            {
                key = format!("{base}_{n}");
                n += 1;
            }
        }
        let value = match r.get("value") {
            None | Some(Value::Null) => String::new(),
            Some(v) => v
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| v.to_string()),
        };
        if value.contains(['\r', '\n']) {
            return Err("Une valeur ne peut pas tenir sur plusieurs lignes.".to_owned());
        }
        if !value.is_empty() {
            to_save.push((secret_name(id, kind, &key), encode(&value)));
        }
        next.push(
            json!({ "name": name, "key": key })
                .as_object()
                .unwrap()
                .clone(),
        );
    }
    for e in old {
        let key = e.get("key").and_then(Value::as_str).unwrap_or("");
        if !next
            .iter()
            .any(|x| x.get("key").and_then(Value::as_str) == Some(key))
        {
            to_remove.push(secret_name(id, kind, key));
        }
    }
    Ok(Secrets {
        kept: next,
        to_save,
        to_remove,
    })
}

impl Secrets {
    fn apply(self, data_dir: &Path) {
        for (name, value) in self.to_save {
            save_key(data_dir, &name, &value);
        }
        for name in self.to_remove {
            remove_key(data_dir, &name);
        }
    }
}

/// Values are base64-encoded so that any character survives in MES_CLES.txt.
fn encode(v: &str) -> String {
    use base64::Engine;
    let cut: String = v.chars().take(4000).collect();
    format!(
        "b64:{}",
        base64::engine::general_purpose::STANDARD.encode(cut)
    )
}

/// The transport and its settings, checked the same way as mcp.js validate().
fn validate(b: &Map<String, Value>) -> Result<Map<String, Value>, String> {
    let transport = if b.get("transport").and_then(Value::as_str) == Some("http") {
        "http"
    } else {
        "stdio"
    };
    let mut out = Map::new();
    out.insert("transport".into(), json!(transport));
    if transport == "stdio" {
        let command = b
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if command.is_empty() || command.chars().count() > 500 || command.contains(['\r', '\n']) {
            return Err("Indique la commande qui lance le serveur (ex. : npx).".to_owned());
        }
        out.insert("command".into(), json!(command));
        out.insert(
            "args".into(),
            json!(split_args(b.get("args").unwrap_or(&Value::Null))),
        );
        out.insert("url".into(), json!(""));
    } else {
        let url = b.get("url").and_then(Value::as_str).unwrap_or("").trim();
        if !url_ok(url) {
            return Err(
                "L'adresse du serveur MCP doit commencer par https:// (ou http://localhost)."
                    .to_owned(),
            );
        }
        out.insert("url".into(), json!(url));
        out.insert("command".into(), json!(""));
        out.insert("args".into(), json!([]));
    }
    Ok(out)
}

/// Create a server from `{ name, transport, command, args, url, env, headers }`.
pub fn create(data_dir: &Path, body: &Value) -> Result<Map<String, Value>, String> {
    let b = body.as_object().cloned().unwrap_or_default();
    let name = clean_name(b.get("name"));
    if name.is_empty() {
        return Err("Donne un nom au serveur MCP.".to_owned());
    }
    let v = validate(&b)?;
    let mut servers = read(data_dir);
    let id = new_id(&servers);
    let mut s = json!({
        "id": id,
        "name": name,
        "transport": v.get("transport").cloned().unwrap_or(json!("stdio")),
        "command": v.get("command").cloned().unwrap_or(json!("")),
        "args": v.get("args").cloned().unwrap_or(json!([])),
        "url": v.get("url").cloned().unwrap_or(json!("")),
        "env": [],
        "headers": [],
        "enabled": b.get("enabled").and_then(Value::as_bool).unwrap_or(true),
        "source": b.get("source").and_then(Value::as_str).unwrap_or("").chars().take(30).collect::<String>(),
        "tools": [],
        "toolsAt": "",
    })
    .as_object()
    .unwrap()
    .clone();
    let env = apply_secrets(
        &id,
        "ENV",
        if v.get("transport").and_then(Value::as_str) == Some("stdio") {
            b.get("env").unwrap_or(&Value::Null)
        } else {
            &Value::Null
        },
        &[],
        env_name_ok,
    )?;
    let hd = apply_secrets(
        &id,
        "HEADER",
        if v.get("transport").and_then(Value::as_str) == Some("http") {
            b.get("headers").unwrap_or(&Value::Null)
        } else {
            &Value::Null
        },
        &[],
        header_name_ok,
    )?;
    s.insert(
        "env".into(),
        Value::Array(env.kept.iter().map(|m| Value::Object(m.clone())).collect()),
    );
    s.insert(
        "headers".into(),
        Value::Array(hd.kept.iter().map(|m| Value::Object(m.clone())).collect()),
    );
    env.apply(data_dir);
    hd.apply(data_dir);
    servers.push(s);
    write(data_dir, &servers);
    let out = view(&servers[servers.len() - 1], &read_keys(data_dir));
    Ok(json!({ "ok": true, "server": out })
        .as_object()
        .unwrap()
        .clone())
}

/// Update a server: name, enabled, per-tool "ask", transport settings and secrets.
pub fn update(data_dir: &Path, id: &str, body: &Value) -> Result<Map<String, Value>, String> {
    let b = body.as_object().cloned().unwrap_or_default();
    let mut servers = read(data_dir);
    let Some(s) = servers
        .iter_mut()
        .find(|s| s.get("id").and_then(Value::as_str) == Some(id))
    else {
        return Err("Serveur MCP introuvable.".to_owned());
    };
    if b.contains_key("name") {
        let name = clean_name(b.get("name"));
        if name.is_empty() {
            return Err("Donne un nom au serveur MCP.".to_owned());
        }
        s.insert("name".into(), Value::String(name));
    }
    if b.contains_key("enabled") {
        let enabled = b.get("enabled").and_then(Value::as_bool).unwrap_or(true);
        s.insert("enabled".into(), Value::Bool(enabled));
    }
    if let Some(ask) = b.get("toolAsk").and_then(Value::as_object) {
        let tools: Vec<String> = s
            .get("tools")
            .and_then(Value::as_array)
            .map(|ts| {
                ts.iter()
                    .filter_map(|t| t.get("name").and_then(Value::as_str).map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let mut set: Vec<String> = s
            .get("ask")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        for (name, v) in ask {
            if !tools.contains(name) {
                continue;
            }
            let truthy = v.as_bool().unwrap_or(false);
            if truthy && !set.contains(name) {
                set.push(name.clone());
            } else if !truthy {
                set.retain(|n| n != name);
            }
        }
        s.insert("ask".into(), json!(set));
    }

    let mut changed = false;
    let touched = ["transport", "command", "url", "args"]
        .iter()
        .any(|k| b.contains_key(*k));
    if touched {
        let mut merged = s.clone();
        for (k, v) in &b {
            merged.insert(k.clone(), v.clone());
        }
        let v = validate(&merged)?;
        changed = v.get("transport") != s.get("transport")
            || v.get("command").and_then(Value::as_str).unwrap_or("")
                != s.get("command").and_then(Value::as_str).unwrap_or("")
            || v.get("url").and_then(Value::as_str).unwrap_or("")
                != s.get("url").and_then(Value::as_str).unwrap_or("")
            || v.get("args") != s.get("args");
        for (k, val) in v {
            s.insert(k, val);
        }
    }

    let is_stdio = s.get("transport").and_then(Value::as_str) == Some("stdio");
    let old_env = s
        .get("env")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_object)
                .cloned()
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let old_hd = s
        .get("headers")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_object)
                .cloned()
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let mut applied: Vec<Secrets> = Vec::new();
    if b.contains_key("env") || (changed && !is_stdio) {
        let env = apply_secrets(
            id,
            "ENV",
            if is_stdio {
                b.get("env").unwrap_or(&Value::Null)
            } else {
                &Value::Null
            },
            &old_env,
            env_name_ok,
        )?;
        s.insert(
            "env".into(),
            Value::Array(env.kept.iter().map(|m| Value::Object(m.clone())).collect()),
        );
        applied.push(env);
    }
    if b.contains_key("headers") || (changed && is_stdio) {
        let hd = apply_secrets(
            id,
            "HEADER",
            if is_stdio {
                &Value::Null
            } else {
                b.get("headers").unwrap_or(&Value::Null)
            },
            &old_hd,
            header_name_ok,
        )?;
        s.insert(
            "headers".into(),
            Value::Array(hd.kept.iter().map(|m| Value::Object(m.clone())).collect()),
        );
        applied.push(hd);
    }
    if changed {
        // Another program: its tools are listed again by "Tester".
        s.insert("tools".into(), json!([]));
        s.insert("toolsAt".into(), json!(""));
        s.insert("error".into(), json!(""));
    }
    for a in applied {
        a.apply(data_dir);
    }
    write(data_dir, &servers);
    let out = view(
        &servers
            .iter()
            .find(|s| s.get("id").and_then(Value::as_str) == Some(id))
            .cloned()
            .unwrap_or_default(),
        &read_keys(data_dir),
    );
    Ok(json!({ "ok": true, "server": out })
        .as_object()
        .unwrap()
        .clone())
}

/// Remove a server and every secret it kept.
pub fn remove(data_dir: &Path, id: &str) -> Result<Map<String, Value>, String> {
    let mut servers = read(data_dir);
    let Some(pos) = servers
        .iter()
        .position(|s| s.get("id").and_then(Value::as_str) == Some(id))
    else {
        return Err("Serveur MCP introuvable.".to_owned());
    };
    let s = servers.remove(pos);
    for kind in ["ENV", "HEADER"] {
        let field = if kind == "ENV" { "env" } else { "headers" };
        if let Some(rows) = s.get(field).and_then(Value::as_array) {
            for e in rows.iter().filter_map(Value::as_object) {
                let key = e.get("key").and_then(Value::as_str).unwrap_or("");
                remove_key(data_dir, &secret_name(id, kind, key));
            }
        }
    }
    write(data_dir, &servers);
    Ok(json!({ "ok": true }).as_object().unwrap().clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("jarvis-mcp-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn splits_args_like_node() {
        assert_eq!(
            split_args(&json!("a b 'c d' \"e f\"")),
            vec!["a", "b", "c d", "e f"]
        );
        assert_eq!(split_args(&json!([1, "x"])), vec!["1", "x"]);
        assert_eq!(
            split_args(&json!("C:\\Program Files\\node")),
            vec!["C:\\Program", "Files\\node"]
        );
    }

    #[test]
    fn validates_transport_settings() {
        assert!(validate(&Map::new()).is_err());
        let stdio = validate(&json!({ "command": "npx" }).as_object().unwrap().clone()).unwrap();
        assert_eq!(stdio["transport"], "stdio");
        assert_eq!(stdio["args"], json!([]));
        let http = validate(
            &json!({ "transport": "http", "url": "http://localhost:1234/mcp" })
                .as_object()
                .unwrap()
                .clone(),
        )
        .unwrap();
        assert_eq!(http["url"], "http://localhost:1234/mcp");
        assert!(validate(
            &json!({ "transport": "http", "url": "http://example.com" })
                .as_object()
                .unwrap()
                .clone()
        )
        .is_err());
    }

    #[test]
    fn creates_updates_and_removes_with_secrets() {
        let d = dir("crud");
        assert!(create(&d, &json!({ "name": "  " })).is_err());
        let made = create(
            &d,
            &json!({ "name": "Notion", "command": "npx", "args": "-y @notionhq/notion-mcp-server", "env": [{ "name": "TOKEN", "value": "secret" }] }),
        )
        .unwrap();
        let id = made["server"]["id"].as_str().unwrap().to_owned();
        assert!(is_server_id(&id));
        assert_eq!(made["server"]["env"][0]["name"], "TOKEN");
        assert_eq!(made["server"]["env"][0]["saved"], true);
        assert_eq!(made["server"]["service"], "notion");
        let saved = crate::keys::read_keys(&d);
        assert!(saved.contains_key(&secret_name(&id, "ENV", "TOKEN")));
        assert_eq!(saved[&secret_name(&id, "ENV", "TOKEN")], "b64:c2VjcmV0");
        assert_eq!(list(&d)[0]["env"][0]["saved"], true);
        update(&d, &id, &json!({ "name": "Notion 2" })).unwrap();
        assert_eq!(list(&d)[0]["name"], "Notion 2");
        assert!(update(&d, "missing0", &json!({})).is_err());
        remove(&d, &id).unwrap();
        assert!(list(&d).is_empty());
        assert!(crate::keys::read_keys(&d).is_empty());
    }

    #[test]
    fn rejects_a_bad_secret_name() {
        let d = dir("names");
        let err = create(
            &d,
            &json!({ "name": "S", "command": "npx", "env": [{ "name": "bad name", "value": "x" }] }),
        )
        .unwrap_err();
        assert!(err.starts_with("Nom de variable invalide"));
    }

    #[test]
    fn drops_unknown_ids_on_read() {
        let d = dir("ids");
        std::fs::write(
            d.join("mcp.json"),
            r#"{"servers":[{"id":"abcdef0123","name":"ok"},{"id":"BAD","name":"no"}]}"#,
        )
        .unwrap();
        assert_eq!(list(&d).len(), 1);
    }
}
