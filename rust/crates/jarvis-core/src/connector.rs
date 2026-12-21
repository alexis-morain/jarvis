// Notion connector. Each call gets the connector's settings: { id, token, meetingsDb, tasksDb,
// hidden }. The key comes from MES_CLES.txt (connectors-store.js) and never goes back to the page.
// Port of connector.js (the parts tools.js needs: the token check and the task creation).

use std::time::Duration;

use regex::Regex;
use serde_json::{json, Map, Value};

const VERSION: &str = "2022-06-28";

fn api_base() -> String {
    std::env::var("JARVIS_NOTION_API").unwrap_or_else(|_| "https://api.notion.com/v1".to_owned())
}

/// A Notion id without its dashes, lower-case.
pub fn clean_id(s: &str) -> String {
    s.replace('-', "").to_lowercase()
}

/// True when the string looks like a 32-character Notion id.
pub fn id_ok(s: &str) -> bool {
    Regex::new(r"^[0-9a-f]{32}$")
        .unwrap()
        .is_match(&clean_id(s))
}

/// One id (older exports) or several (#339); Notion takes at most 100.
pub fn rel_ids(val: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let items: Vec<Value> = match val.as_array() {
        Some(a) => a.clone(),
        None => vec![val.clone()],
    };
    for v in items {
        let s = v.as_str().unwrap_or("");
        if id_ok(s) {
            let c = clean_id(s);
            if !out.contains(&c) {
                out.push(c);
            }
        }
    }
    out.truncate(100);
    out
}

/// The first property of a database with the given type.
fn prop_of_type(db: &Value, type_: &str) -> Option<(String, Value)> {
    db.get("properties")
        .and_then(Value::as_object)
        .and_then(|o| {
            o.iter()
                .find(|(_, v)| v.get("type").and_then(Value::as_str) == Some(type_))
                .map(|(k, v)| (k.clone(), v.clone()))
        })
}

const MAX_PIECE: usize = 1900;

/// Splits a text into Notion rich_text pieces, with optional annotations.
fn pieces(s: &str, annotations: Option<Value>) -> Value {
    let chars: Vec<char> = s.chars().collect();
    let ann = annotations.unwrap_or_else(|| json!({}));
    let mut out = Vec::new();
    if chars.is_empty() {
        return json!([]);
    }
    for chunk in chars.chunks(MAX_PIECE) {
        out.push(json!({
            "type": "text",
            "text": { "content": chunk.iter().collect::<String>() },
            "annotations": ann,
        }));
    }
    json!(out)
}

/// A Notion API call; returns the parsed body, or `{ error }`.
pub async fn api(
    method: &str,
    path: &str,
    body: Option<&Value>,
    token: &str,
    timeout_ms: u64,
) -> Value {
    if token.is_empty() {
        return json!({ "error": "Notion n'est pas encore branché : connecte-le dans Réglages > Services." });
    }
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_millis(timeout_ms))
        .build()
    {
        Ok(c) => c,
        Err(_) => return json!({ "error": "Impossible de joindre Notion (vérifie ta connexion)." }),
    };
    let url = format!("{}{}", api_base(), path);
    let mut req = client
        .request(
            reqwest::Method::from_bytes(method.as_bytes()).unwrap_or(reqwest::Method::GET),
            &url,
        )
        .header("Authorization", format!("Bearer {token}"))
        .header("Notion-Version", VERSION)
        .header("Content-Type", "application/json");
    if let Some(b) = body {
        req = req.json(b);
    }
    let res = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            return if e.is_timeout() {
                json!({ "error": "Notion met trop de temps à répondre." })
            } else {
                json!({ "error": "Impossible de joindre Notion (vérifie ta connexion)." })
            }
        }
    };
    let status = res.status();
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    if status.is_success() {
        return data;
    }
    let code = status.as_u16();
    if code == 401 {
        return json!({ "error": "Notion refuse la clé : vérifie-la dans les réglages (elle commence par ntn_ ou secret_)." });
    }
    if code == 404 {
        return json!({ "error": "Notion ne trouve pas cette page ou cette base : ouvre-la dans Notion, ⋯ > Connexions, et ajoute ton intégration.", "status": 404 });
    }
    if code == 429 {
        return json!({ "error": "Notion demande de ralentir : réessaie dans une minute." });
    }
    json!({ "error": format!("Notion : {}", data.get("message").and_then(Value::as_str).unwrap_or(&format!("erreur {code}"))), "status": code })
}

/// A database, read once (no cache here: the port reads it per call).
pub async fn get_db(token: &str, id: &str) -> Value {
    api(
        "GET",
        &format!("/databases/{}", clean_id(id)),
        None,
        token,
        45000,
    )
    .await
}

/// Checks a Notion token and returns the workspace name.
pub async fn check_token(token: &str) -> Value {
    let me = api("GET", "/users/me", None, token, 45000).await;
    if me.get("error").is_some() {
        return json!({ "ok": false, "error": me["error"].clone() });
    }
    let name = me
        .get("bot")
        .and_then(|b| b.get("workspace_name"))
        .and_then(Value::as_str)
        .or_else(|| me.get("name").and_then(Value::as_str))
        .unwrap_or("");
    json!({ "ok": true, "name": name })
}

/// A Notion key looks like `ntn_…` or `secret_…`.
pub fn token_ok(t: &str) -> bool {
    Regex::new(r"^(ntn_|secret_)[A-Za-z0-9]{20,}$")
        .unwrap()
        .is_match(t)
}

/// Checks the non-secret settings sent by the page; returns only the fields given.
pub fn clean_conf(b: &Value) -> Result<Map<String, Value>, String> {
    let mut c = Map::new();
    if let Some(m) = b.get("meetingsDb") {
        let s = m.as_str().unwrap_or("");
        if !s.is_empty() && !id_ok(s) {
            return Err("Base invalide.".to_owned());
        }
        c.insert("meetingsDb".into(), json!(clean_id(s)));
    }
    if let Some(t) = b.get("tasksDb") {
        let s = t.as_str().unwrap_or("");
        if !s.is_empty() && !id_ok(s) {
            return Err("Base invalide.".to_owned());
        }
        c.insert("tasksDb".into(), json!(clean_id(s)));
    }
    if let Some(h) = b.get("hidden").and_then(Value::as_array) {
        c.insert(
            "hidden".into(),
            Value::Array(
                h.iter()
                    .take(50)
                    .map(|v| json!(v.as_str().unwrap_or("")))
                    .collect(),
            ),
        );
    }
    Ok(c)
}

/// Turns the page's chosen values into Notion properties.
pub fn values_to_props(db: &Value, values: &Value) -> Value {
    let mut props = Map::new();
    let Some(values) = values.as_object() else {
        return Value::Object(props);
    };
    for (name, val) in values {
        let Some(p) = db.get("properties").and_then(|x| x.get(name)) else {
            continue;
        };
        if val.is_null() || val.as_str() == Some("") {
            continue;
        }
        match p.get("type").and_then(Value::as_str).unwrap_or("") {
            "relation" => {
                let ids = rel_ids(val);
                if !ids.is_empty() {
                    props.insert(
                        name.clone(),
                        json!({ "relation": ids.into_iter().map(|id| json!({ "id": id })).collect::<Vec<_>>() }),
                    );
                }
            }
            "select" => {
                props.insert(name.clone(), json!({ "select": { "name": val.as_str().unwrap_or("").chars().take(100).collect::<String>() } }));
            }
            "multi_select" => {
                props.insert(name.clone(), json!({ "multi_select": [{ "name": val.as_str().unwrap_or("").chars().take(100).collect::<String>() }] }));
            }
            "status" => {
                props.insert(name.clone(), json!({ "status": { "name": val.as_str().unwrap_or("").chars().take(100).collect::<String>() } }));
            }
            _ => {}
        }
    }
    Value::Object(props)
}

/// Creates the given tasks in the tasks database.
pub async fn create_tasks(
    conf: &Value,
    tasks: &Value,
    values: &Value,
    meeting_title: &str,
) -> Value {
    let token = conf.get("token").and_then(Value::as_str).unwrap_or("");
    if token.is_empty() {
        return json!({ "ok": false, "error": "Notion n'est pas encore branché : connecte-le dans Réglages > Services." });
    }
    let tasks_db = conf.get("tasksDb").and_then(Value::as_str).unwrap_or("");
    if tasks_db.is_empty() {
        return json!({ "ok": false, "error": "Choisis ta base de tâches dans les réglages de l'app Réunions." });
    }
    let list: Vec<Value> = tasks
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|t| {
            !t.get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .is_empty()
        })
        .take(30)
        .collect();
    if list.is_empty() {
        return json!({ "ok": false, "error": "Aucune tâche à créer." });
    }
    let db = get_db(token, tasks_db).await;
    if let Some(e) = db.get("error").and_then(Value::as_str) {
        return json!({ "ok": false, "error": e });
    }
    let meetings_db = conf.get("meetingsDb").and_then(Value::as_str).unwrap_or("");
    let mdb = if meetings_db.is_empty() {
        json!({ "properties": {} })
    } else {
        get_db(token, meetings_db).await
    };
    let mut links: Vec<(String, Vec<String>)> = Vec::new();
    if let Some(values) = values.as_object() {
        for (name, val) in values {
            if let Some(p) = mdb.get("properties").and_then(|x| x.get(name)) {
                if p.get("type").and_then(Value::as_str) == Some("relation") {
                    let ids = rel_ids(val);
                    if !ids.is_empty() {
                        let db_id = p
                            .get("relation")
                            .and_then(|r| r.get("database_id"))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        links.push((clean_id(db_id), ids));
                    }
                }
            }
        }
    }
    let title = prop_of_type(&db, "title");
    let date = prop_of_type(&db, "date");
    let text = prop_of_type(&db, "rich_text");
    let date_re = Regex::new(r"^\d{4}-\d{2}-\d{2}$").unwrap();
    let mut created = 0usize;
    let mut failed = 0usize;
    let mut last_error = String::new();
    for t in &list {
        let title_name = title.as_ref().map(|(n, _)| n.clone()).unwrap_or_default();
        let mut props = Map::new();
        props.insert(
            title_name,
            json!({ "title": pieces(&t.get("title").and_then(Value::as_str).unwrap_or("").chars().take(300).collect::<String>(), None) }),
        );
        if let Some((date_name, _)) = &date {
            let due = t.get("due").and_then(Value::as_str).unwrap_or("");
            if date_re.is_match(due) {
                props.insert(date_name.clone(), json!({ "date": { "start": due } }));
            }
        }
        let desc = [
            t.get("description").and_then(Value::as_str).unwrap_or(""),
            if meeting_title.is_empty() {
                String::new()
            } else {
                format!("Issue de la réunion « {meeting_title} »")
            }
            .as_str(),
        ]
        .iter()
        .filter(|x| !x.is_empty())
        .cloned()
        .collect::<Vec<&str>>()
        .join(" — ");
        if let Some((text_name, _)) = &text {
            if !desc.is_empty() {
                props.insert(
                    text_name.clone(),
                    json!({ "rich_text": pieces(&desc.chars().take(1900).collect::<String>(), None) }),
                );
            }
        }
        if let Some(db_props) = db.get("properties").and_then(Value::as_object) {
            for (name, v) in db_props {
                if v.get("type").and_then(Value::as_str) != Some("relation") {
                    continue;
                }
                let target = clean_id(
                    v.get("relation")
                        .and_then(|r| r.get("database_id"))
                        .and_then(Value::as_str)
                        .unwrap_or(""),
                );
                if let Some((_, ids)) = links.iter().find(|(d, _)| *d == target) {
                    props.insert(
                        name.clone(),
                        json!({ "relation": ids.iter().map(|id| json!({ "id": id })).collect::<Vec<_>>() }),
                    );
                }
            }
        }
        let r = api(
            "POST",
            "/pages",
            Some(&json!({ "parent": { "database_id": tasks_db }, "properties": props })),
            token,
            45000,
        )
        .await;
        if let Some(e) = r.get("error").and_then(Value::as_str) {
            failed += 1;
            last_error = e.to_owned();
        } else {
            created += 1;
        }
    }
    if created == 0 {
        return json!({ "ok": false, "error": if last_error.is_empty() { "Notion n'a pas créé les tâches.".to_owned() } else { last_error } });
    }
    json!({ "ok": true, "created": created, "failed": failed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_and_checks_ids_and_tokens() {
        assert_eq!(clean_id("A1B2-C3"), "a1b2c3");
        assert!(id_ok("0123456789abcdef0123456789abcdef"));
        assert!(!id_ok("nope"));
        assert!(token_ok("ntn_abcdefghij0123456789"));
        assert!(token_ok("secret_abcdefghij0123456789"));
        assert!(!token_ok("nope"));
    }

    #[test]
    fn keeps_only_valid_relation_ids() {
        let v = json!([
            "0123456789abcdef0123456789abcdef",
            "nope",
            "0123456789abcdef0123456789abcdef"
        ]);
        assert_eq!(rel_ids(&v).len(), 1);
    }

    #[test]
    fn builds_properties_from_values() {
        let db = json!({ "properties": {
            "Client": { "type": "relation" },
            "Statut": { "type": "select" },
            "Titre": { "type": "title" }
        } });
        let props = values_to_props(
            &db,
            &json!({ "Client": "0123456789abcdef0123456789abcdef", "Statut": "Fait", "Titre": "x" }),
        );
        assert_eq!(props["Statut"]["select"]["name"], "Fait");
        assert_eq!(
            props["Client"]["relation"][0]["id"],
            "0123456789abcdef0123456789abcdef"
        );
        assert!(props.get("Titre").is_none());
    }
}
