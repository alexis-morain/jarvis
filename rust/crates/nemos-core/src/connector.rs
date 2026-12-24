// Notion connector. Each call gets the connector's settings: { id, token, meetingsDb, tasksDb,
// hidden }. The key comes from MES_CLES.txt (connectors-store.js) and never goes back to the page.
// Port of connector.js; notion.rs chooses between it and the MCP server.

use std::time::Duration;

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::notion::{
    attendees, end_of, enhanced, hidden, items, or_untitled, shown, sort_by_name, spoken, start_of,
    text, title_of, RELATION_MAX,
};

pub(crate) const NOT_CONNECTED: &str =
    "Notion n'est pas encore branché : connecte-le dans Réglages > Connecteurs.";
const VERSION: &str = "2022-06-28";

fn api_base() -> String {
    std::env::var("NEMOS_NOTION_API").unwrap_or_else(|_| "https://api.notion.com/v1".to_owned())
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
        return json!({ "error": NOT_CONNECTED });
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
        return json!({ "ok": false, "error": NOT_CONNECTED });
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

// ---- reading the bases, and a meeting's report (connector.js) ----

/// An answer of the API, its error apart.
pub(crate) fn ok(r: Value) -> Result<Value, String> {
    match r.get("error").and_then(Value::as_str) {
        Some(e) => Err(e.to_owned()),
        None => Ok(r),
    }
}

/// The words of a rich text.
pub(crate) fn plain(rich: &Value) -> String {
    rich.as_array()
        .into_iter()
        .flatten()
        .map(|t| text(t, "plain_text"))
        .collect()
}

async fn query_all(token: &str, db: &str, body: Value, max: usize) -> Result<Vec<Value>, String> {
    let mut out: Vec<Value> = Vec::new();
    let mut body = body;
    body["page_size"] = json!(100);
    loop {
        let path = format!("/databases/{db}/query");
        let r = ok(api("POST", &path, Some(&body), token, 45000).await)?;
        out.extend(items(&r, "results").cloned());
        let next = text(&r, "next_cursor");
        if r.get("has_more") != Some(&json!(true)) || next.is_empty() || out.len() >= max {
            return Ok(out);
        }
        body["start_cursor"] = json!(next);
    }
}

fn live(p: &&Value) -> bool {
    p.get("archived") != Some(&json!(true)) && p.get("in_trash") != Some(&json!(true))
}

fn page_props(p: &Value) -> impl Iterator<Item = &Value> {
    p.get("properties")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|o| o.values())
}

fn page_title(p: &Value) -> String {
    or_untitled(
        page_props(p)
            .find(|v| text(v, "type") == "title")
            .map(|v| plain(&v["title"]))
            .unwrap_or_default(),
    )
}

/// A page of a linked base; `links` let the page narrow one relation by another (client → its projects).
fn page_option(p: &Value) -> Value {
    let links: Vec<String> = page_props(p)
        .filter(|x| text(x, "type") == "relation")
        .flat_map(|x| items(x, "relation"))
        .map(|r| clean_id(&text(r, "id")))
        .collect();
    let state = page_props(p)
        .find(|x| text(x, "type") == "status")
        .map(|x| text(&x["status"], "name"))
        .unwrap_or_default();
    json!({ "id": clean_id(&text(p, "id")), "name": page_title(p), "links": links, "state": state })
}

pub(crate) async fn databases(token: &str) -> Result<Vec<Value>, String> {
    let mut out: Vec<Value> = Vec::new();
    let mut body =
        json!({ "filter": { "property": "object", "value": "database" }, "page_size": 100 });
    loop {
        let r = ok(api("POST", "/search", Some(&body), token, 45000).await)?;
        out.extend(items(&r, "results").filter(live).map(
            |d| json!({ "id": clean_id(&text(d, "id")), "name": or_untitled(plain(&d["title"])) }),
        ));
        let next = text(&r, "next_cursor");
        if r.get("has_more") != Some(&json!(true)) || next.is_empty() || out.len() >= 500 {
            return Ok(out);
        }
        body["start_cursor"] = json!(next);
    }
}

pub(crate) async fn meeting_fields(conf: &Value) -> Result<Value, String> {
    let (token, base) = (text(conf, "token"), text(conf, "meetingsDb"));
    if base.is_empty() {
        return Ok(json!({ "fields": [] }));
    }
    let db = ok(get_db(&token, &base).await)?;
    let mut fields = Vec::new();
    for (name, v) in db["properties"].as_object().into_iter().flatten() {
        let kind = text(v, "type");
        if !["relation", "select", "multi_select", "status"].contains(&kind.as_str()) {
            continue;
        }
        let mut f =
            json!({ "name": name, "type": kind, "shown": !hidden(conf, name), "shared": true });
        if kind == "relation" {
            let target = clean_id(&text(&v["relation"], "database_id"));
            let t = ok(get_db(&token, &target).await);
            f["target"] = json!(target);
            f["shared"] = json!(t.is_ok());
            f["targetName"] = json!(t
                .map(|t| or_untitled(plain(&t["title"])))
                .unwrap_or_else(|_| "base non partagée".to_owned()));
        }
        fields.push(f);
    }
    let date = prop_of_type(&db, "date").map(|d| d.0).unwrap_or_default();
    Ok(json!({ "fields": fields, "title": plain(&db["title"]), "dateField": date }))
}

/// The fields to fill, and the meetings between two days.
pub(crate) async fn options(
    conf: &Value,
    f: &Value,
    from: &str,
    to: &str,
) -> Result<(Vec<Value>, Vec<Value>), String> {
    let (token, base) = (text(conf, "token"), text(conf, "meetingsDb"));
    let db = ok(get_db(&token, &base).await)?;
    let mut fields = Vec::new();
    for fd in shown(f) {
        let (name, kind) = (text(&fd, "name"), text(&fd, "type"));
        if kind != "relation" {
            let p = &db["properties"][&name][&kind];
            let options: Vec<Value> = items(p, "options")
                .map(|o| json!({ "id": o["name"], "name": o["name"] }))
                .collect();
            fields.push(json!({ "name": name, "type": kind, "options": options }));
            continue;
        }
        // a base not shared with the integration says why its field is empty (#339)
        let list = if fd["shared"] == json!(true) {
            query_all(&token, &text(&fd, "target"), json!({}), RELATION_MAX).await
        } else {
            Err("Base liée non partagée avec ton intégration : ouvre-la dans Notion, ⋯ > Connexions, et ajoute ton intégration.".to_owned())
        };
        fields.push(match list {
            Err(e) => json!({ "name": name, "type": "relation", "options": [], "error": e }),
            Ok(pages) => {
                let mut list: Vec<Value> = pages.iter().filter(live).map(page_option).collect();
                sort_by_name(&mut list);
                json!({ "name": name, "type": "relation", "target": fd["targetName"], "options": list, "more": pages.len() >= RELATION_MAX })
            }
        });
    }
    let date = text(f, "dateField");
    if date.is_empty() {
        return Ok((fields, Vec::new()));
    }
    let body = json!({
        "filter": { "and": [
            { "property": date, "date": { "on_or_after": from } },
            { "property": date, "date": { "on_or_before": to } },
        ] },
        "sorts": [{ "property": date, "direction": "ascending" }],
    });
    let meetings = query_all(&token, &base, body, 200)
        .await
        .unwrap_or_default()
        .iter()
        .map(|p| {
            json!({
                "id": clean_id(&text(p, "id")), "name": page_title(p),
                "date": text(&p["properties"][&date]["date"], "start"),
            })
        })
        .collect();
    Ok((fields, meetings))
}

/// The pages of the base linked by one relation whose title contains `q` (#339).
pub(crate) async fn search_relation(
    conf: &Value,
    field: &str,
    q: &str,
) -> Result<Vec<Value>, String> {
    let token = text(conf, "token");
    let db = ok(get_db(&token, &text(conf, "meetingsDb")).await)?;
    let p = &db["properties"][field];
    if text(p, "type") != "relation" {
        return Err("Propriété introuvable.".to_owned());
    }
    let target = clean_id(&text(&p["relation"], "database_id"));
    let t = ok(get_db(&token, &target).await)?;
    let Some((title, _)) = prop_of_type(&t, "title") else {
        return Ok(Vec::new());
    };
    let body =
        json!({ "page_size": 25, "filter": { "property": title, "title": { "contains": q } } });
    let path = format!("/databases/{target}/query");
    let r = ok(api("POST", &path, Some(&body), &token, 15000).await)?;
    Ok(items(&r, "results").filter(live).map(page_option).collect())
}

/// Bold kept, the other marks dropped.
fn inline(s: &str) -> Value {
    let bold = Regex::new(r"\*\*([^*]+)\*\*").unwrap();
    let light = Regex::new(r"(^|[^*])\*([^*]+)\*").unwrap();
    let mut out: Vec<Value> = Vec::new();
    let mut add = |s: &str, ann: Option<Value>| {
        out.extend(pieces(s, ann).as_array().cloned().unwrap_or_default());
    };
    let mut at = 0;
    for c in bold.captures_iter(s) {
        let all = c.get(0).unwrap();
        add(&light.replace_all(&s[at..all.start()], "${1}${2}"), None);
        add(&c[1], Some(json!({ "bold": true })));
        at = all.end();
    }
    add(&light.replace_all(&s[at..], "${1}${2}"), None);
    out.truncate(100);
    json!(out)
}

fn block(kind: &str, rich: Value) -> Value {
    let mut b = json!({ "object": "block", "type": kind });
    b[kind] = json!({ "rich_text": rich });
    b
}

fn md_blocks(md: &str) -> Vec<Value> {
    let kinds = [
        (r"^#{1,2}\s+(.*)$", "heading_3"),
        (r"^#{3,}\s+(.*)$", "title"),
        (r"^\s*[-*+]\s+(.*)$", "bulleted_list_item"),
        (r"^\s*\d+[.)]\s+(.*)$", "numbered_list_item"),
        (r"^>\s?(.*)$", "quote"),
    ]
    .map(|(p, k)| (Regex::new(p).unwrap(), k));
    md.lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            match kinds
                .iter()
                .find_map(|(p, k)| p.captures(line).map(|c| (*k, c[1].to_owned())))
            {
                Some(("title", t)) => block("paragraph", inline(&format!("**{t}**"))),
                Some((k, t)) => block(k, inline(&t)),
                None => block("paragraph", inline(line)),
            }
        })
        .collect()
}

fn meeting_blocks(m: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    let who = attendees(m);
    if !who.is_empty() {
        out.push(block(
            "paragraph",
            inline(&format!("**Participants :** Moi, {}", who.join(", "))),
        ));
    }
    for (title, body) in [
        ("Notes améliorées", enhanced(m)),
        ("Mes notes", text(m, "notes")),
    ] {
        if !body.trim().is_empty() {
            out.push(block("heading_2", pieces(title, None)));
            out.extend(md_blocks(&body));
        }
    }
    // at most 100 pieces a paragraph, 100 paragraphs in the toggle
    let mut paras: Vec<Vec<Value>> = Vec::new();
    for (who, said) in spoken(m) {
        let mut line = pieces(&format!("{who} : "), Some(json!({ "bold": true })))
            .as_array()
            .cloned()
            .unwrap_or_default();
        line.extend(
            pieces(&format!("{said}\n"), None)
                .as_array()
                .cloned()
                .unwrap_or_default(),
        );
        match paras.last_mut() {
            Some(p) if p.len() + line.len() <= 100 => p.extend(line),
            _ => paras.push(line),
        }
    }
    if !paras.is_empty() {
        let children: Vec<Value> = paras
            .into_iter()
            .take(100)
            .map(|p| block("paragraph", json!(p)))
            .collect();
        let mut t = block(
            "toggle",
            pieces("Transcription", Some(json!({ "bold": true }))),
        );
        t["toggle"]["children"] = json!(children);
        out.push(t);
    }
    out
}

async fn append(token: &str, page: &str, blocks: &[Value]) -> Result<(), String> {
    for part in blocks.chunks(100) {
        let path = format!("/blocks/{page}/children");
        ok(api(
            "PATCH",
            &path,
            Some(&json!({ "children": part })),
            token,
            90000,
        )
        .await)?;
    }
    Ok(())
}

/// Files a meeting: a new page of the meetings base, or the end of the `target` page.
pub(crate) async fn export_meeting(
    conf: &Value,
    m: &Value,
    values: &Value,
    target: &str,
) -> Result<Value, String> {
    let (token, base) = (text(conf, "token"), text(conf, "meetingsDb"));
    let db = ok(get_db(&token, &base).await)?;
    let mut props = values_to_props(&db, values);
    let mut blocks = meeting_blocks(m);
    if !target.is_empty() {
        let path = format!("/pages/{target}");
        if props.as_object().is_some_and(|p| !p.is_empty()) {
            let body = json!({ "properties": props });
            ok(api("PATCH", &path, Some(&body), &token, 45000).await)?;
        }
        blocks.insert(0, block("heading_2", pieces("Compte rendu (Nemos)", None)));
        blocks.insert(
            0,
            json!({ "object": "block", "type": "divider", "divider": {} }),
        );
        append(&token, target, &blocks).await?;
        let mut url = text(&api("GET", &path, None, &token, 45000).await, "url");
        if url.is_empty() {
            url = format!("https://www.notion.so/{target}");
        }
        return Ok(json!({ "ok": true, "url": url, "updated": true }));
    }
    if let Some((name, _)) = prop_of_type(&db, "title") {
        props[name] = json!({ "title": pieces(&title_of(m), None) });
    }
    let start = start_of(m);
    if let (Some((name, _)), false) = (prop_of_type(&db, "date"), start.is_empty()) {
        let end = match end_of(m) {
            e if e.is_empty() => Value::Null,
            e => json!(e),
        };
        props[name] = json!({ "date": { "start": start, "end": end } });
    }
    let first = blocks.len().min(100);
    let body = json!({ "parent": { "database_id": base }, "properties": props, "children": blocks[..first] });
    let page = ok(api("POST", "/pages", Some(&body), &token, 90000).await)?;
    append(&token, &clean_id(&text(&page, "id")), &blocks[first..])
        .await
        .map_err(|_| "La fiche est créée, mais il manque la fin de la transcription.".to_owned())?;
    Ok(json!({ "ok": true, "url": page["url"], "updated": false }))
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
    fn writes_a_meeting_as_blocks() {
        let b = meeting_blocks(&json!({
            "summary": "# Décisions\n- **Oui** au *devis*",
            "transcript": [{ "speaker": "Moi", "text": "Bonjour" }],
        }));
        let kinds: Vec<String> = b.iter().map(|x| text(x, "type")).collect();
        assert_eq!(
            kinds,
            ["heading_2", "heading_3", "bulleted_list_item", "toggle"]
        );
        let rich = &b[2]["bulleted_list_item"]["rich_text"];
        assert_eq!(rich[0]["annotations"]["bold"], true);
        assert_eq!(rich[1]["text"]["content"], " au devis");
        let said = &b[3]["toggle"]["children"][0]["paragraph"]["rich_text"];
        assert_eq!(said[0]["text"]["content"], "Moi : ");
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
