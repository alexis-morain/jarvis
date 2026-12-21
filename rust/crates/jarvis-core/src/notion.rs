// Notion for the meetings: the bases' fields, the pages to link, a meeting's report and its tasks. Two ways in: the MCP
// server of a Notion connected in one click (port of notion-mcp.js, #545), or the REST API with the user's own key
// (connector.rs). `conf` is what `connectors::full` gives: { id, mcp, token, meetingsDb, tasksDb, hidden }.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::connector::{self as rest, clean_id, id_ok, rel_ids};

pub(crate) const RELATION_MAX: usize = 600;
const NO_ANSWER: &str = "Notion n'a pas répondu comme prévu.";
const NO_MEETINGS_DB: &str = "Choisis ta base de réunions dans les réglages de l'app Réunions.";
const NO_TASKS_DB: &str = "Choisis ta base de tâches dans les réglages de l'app Réunions.";
const BAD_LINK: &str = "Ce lien Notion n'est pas reconnu : copie le lien de la page de la réunion (Partager → Copier le lien).";
const UNREADABLE: &str = "Jarvis ne peut pas lire cette base Notion.";
/// Characters sent in one call: a long meeting goes in several.
const PART: usize = 60000;

pub(crate) fn text(v: &Value, key: &str) -> String {
    crate::js::string(v.get(key))
}

/// The items of a list field; none when it is missing.
pub(crate) fn items<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v.get(key).and_then(Value::as_array).into_iter().flatten()
}

fn re(p: &str) -> Regex {
    Regex::new(p).unwrap()
}

/// Names sorted the way a French reader expects: accents and case put aside.
pub(crate) fn sort_by_name(list: &mut [Value]) {
    use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};
    list.sort_by_key(|x| {
        text(x, "name")
            .nfd()
            .filter(|c| !is_combining_mark(*c))
            .collect::<String>()
            .to_lowercase()
    });
}

fn uses_mcp(conf: &Value) -> bool {
    !text(conf, "mcp").is_empty()
}

fn cache() -> &'static Mutex<HashMap<String, Value>> {
    static C: OnceLock<Mutex<HashMap<String, Value>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

type Options = HashMap<String, (std::time::Instant, String, Value)>;
fn options_cache() -> &'static Mutex<Options> {
    static C: OnceLock<Mutex<Options>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The bases are read again after a change of settings.
pub fn clear_cache() {
    cache().lock().unwrap().clear();
    options_cache().lock().unwrap().clear();
}

// ---- the MCP server ----

/// Every tool answers one JSON object as text.
async fn tool(data_dir: &Path, conf: &Value, name: &str, args: Value) -> Result<Value, String> {
    let r = crate::mcp::direct(data_dir, &text(conf, "mcp"), name, &args).await;
    if let Some(e) = r.get("error").and_then(Value::as_str) {
        let ours = e.starts_with("La connexion") || e.starts_with("Impossible");
        return Err(if ours {
            e.to_owned()
        } else {
            format!("Notion : {e}")
        });
    }
    serde_json::from_str(&text(&r, "text")).map_err(|_| NO_ANSWER.to_owned())
}

/// The page id at the end of a Notion address.
fn id_of(url: &str) -> String {
    let u = url.split(['?', '#']).next().unwrap_or("");
    re(r"(?i)([0-9a-f]{32})$")
        .captures(u)
        .map(|c| c[1].to_lowercase())
        .unwrap_or_default()
}

/// What `notion-fetch` says of a base: { id, source, url, text, title, properties: { name: { type, target, options } } }.
fn parse_db(id: &str, r: &Value) -> Result<Value, String> {
    let body = text(r, "text");
    let state: Value = re(r"(?s)<data-source-state>\s*(.*?)\s*</data-source-state>")
        .captures(&body)
        .and_then(|c| serde_json::from_str(&c[1]).ok())
        .ok_or(UNREADABLE)?;
    let schema = state
        .get("schema")
        .and_then(Value::as_object)
        .ok_or(UNREADABLE)?;
    let mut properties = Map::new();
    for (name, p) in schema {
        // the options of a status come in groups
        let groups: Vec<Value> = match p.get("groups") {
            Some(Value::Array(a)) => a.clone(),
            Some(Value::Object(o)) => o.values().cloned().collect(),
            _ => vec![p.get("options").cloned().unwrap_or_else(|| json!([]))],
        };
        let options: Vec<String> = groups
            .iter()
            .flat_map(|g| g.as_array().cloned().unwrap_or_else(|| vec![g.clone()]))
            .map(|o| text(&o, "name"))
            .filter(|n| !n.is_empty())
            .collect();
        properties.insert(
            name.clone(),
            json!({
                "type": text(p, "type"),
                "target": text(p, "dataSourceUrl"),
                "readOnly": p.get("readOnly") == Some(&Value::Bool(true)),
                "options": options,
            }),
        );
    }
    let title = [text(r, "title"), text(&state, "name")]
        .into_iter()
        .find(|t| !t.is_empty())
        .unwrap_or_default();
    Ok(json!({
        "id": id, "source": text(&state, "url"), "url": text(r, "url"), "text": body,
        "title": or_untitled(title), "properties": properties,
    }))
}

async fn get_db(data_dir: &Path, conf: &Value, id: &str) -> Result<Value, String> {
    let k = format!("{}:{id}", text(conf, "mcp"));
    if let Some(db) = cache().lock().unwrap().get(&k) {
        return Ok(db.clone());
    }
    let r = tool(data_dir, conf, "notion-fetch", json!({ "id": id })).await?;
    let db = parse_db(id, &r)?;
    cache().lock().unwrap().insert(k, db.clone());
    Ok(db)
}

fn props(db: &Value) -> impl Iterator<Item = (&String, &Value)> {
    db.get("properties")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
}

fn writable(p: &Value) -> bool {
    p.get("readOnly") != Some(&Value::Bool(true))
}

fn prop_of_type(db: &Value, types: &[&str]) -> String {
    props(db)
        .find(|(_, p)| types.contains(&text(p, "type").as_str()) && writable(p))
        .map(|(n, _)| n.clone())
        .unwrap_or_default()
}

/// The view to read a base through: (address, true when it hides rows). Notion counts the other ways of listing rows
/// against a small hourly allowance shared by the whole workspace, not this one.
fn pick_view(body: &str, source: &str) -> Option<(String, bool)> {
    let views: Vec<(String, bool)> = re(r#"(?s)<view url="(view:[^"]+)">\s*(.*?)\s*</view>"#)
        .captures_iter(body)
        .filter_map(|c| {
            let v: Value = serde_json::from_str(&c[2]).ok()?;
            let filtered = items(&v, "simpleFilters").next().is_some()
                || ["advancedFilter", "filter"]
                    .iter()
                    .any(|k| v.get(*k).is_some_and(|x| !x.is_null()));
            (text(&v, "dataSourceUrl") == source).then(|| (c[1].to_owned(), filtered))
        })
        .collect();
    views
        .iter()
        .find(|v| !v.1)
        .or_else(|| views.first())
        .cloned()
}

/// The rows of a base, and whether some are missing.
async fn rows(
    data_dir: &Path,
    conf: &Value,
    db: &Value,
    names: &[String],
    max: usize,
) -> Result<(Vec<Value>, bool), String> {
    let mut body = text(db, "text");
    if !body.contains("<views>") {
        let args = json!({ "id": text(db, "url") });
        body = text(&tool(data_dir, conf, "notion-fetch", args).await?, "text");
    }
    let (view, partial) = pick_view(&body, &text(db, "source")).ok_or(UNREADABLE)?;
    let mut out: Vec<Value> = Vec::new();
    let mut cursor = String::new();
    loop {
        let mut data = json!({ "mode": "view", "view_url": view, "page_size": 100, "filter_properties": names });
        if !cursor.is_empty() {
            data["start_cursor"] = json!(cursor);
        }
        let args = json!({ "data": data });
        let r = tool(data_dir, conf, "notion-query-data-sources", args).await?;
        out.extend(items(&r, "results").cloned());
        cursor = if r.get("has_more") == Some(&Value::Bool(true)) {
            text(&r, "next_cursor")
        } else {
            String::new()
        };
        if cursor.is_empty() || out.len() >= max {
            break;
        }
    }
    Ok((out, !cursor.is_empty() || partial))
}

/// The pages of a linked base; `links` let the page narrow one relation by another (client → its projects).
async fn pages(
    data_dir: &Path,
    conf: &Value,
    source: &str,
    max: usize,
) -> Result<(Vec<Value>, bool), String> {
    let db = get_db(data_dir, conf, source).await?;
    let title = prop_of_type(&db, &["title"]);
    let state = prop_of_type(&db, &["status"]);
    let rels: Vec<String> = props(&db)
        .filter(|(_, p)| text(p, "type") == "relation")
        .map(|(n, _)| n.clone())
        .collect();
    let mut names = vec![title.clone()];
    if !state.is_empty() {
        names.push(state.clone());
    }
    names.extend(rels.clone());
    let (list, partial) = rows(data_dir, conf, &db, &names, max).await?;
    let list = list
        .iter()
        .map(|p| {
            let links: Vec<String> = rels
                .iter()
                .flat_map(|n| serde_json::from_str::<Vec<String>>(&text(p, n)).unwrap_or_default())
                .map(|u| id_of(&u))
                .collect();
            json!({
                "id": id_of(&text(p, "url")), "name": or_untitled(text(p, &title)),
                "state": text(p, &state), "links": links,
            })
        })
        .filter(|p| !text(p, "id").is_empty())
        .collect();
    Ok((list, partial))
}

pub(crate) fn or_untitled(s: String) -> String {
    if s.is_empty() {
        "Sans titre".to_owned()
    } else {
        s
    }
}

/// A field the user hid from the "send to Notion" window.
pub(crate) fn hidden(conf: &Value, name: &str) -> bool {
    items(conf, "hidden").any(|x| x.as_str() == Some(name))
}

async fn mcp_fields(data_dir: &Path, conf: &Value) -> Result<Value, String> {
    let base = text(conf, "meetingsDb");
    if base.is_empty() {
        return Ok(json!({ "fields": [] }));
    }
    let db = get_db(data_dir, conf, &base).await?;
    let mut fields = Vec::new();
    for (name, p) in props(&db) {
        let kind = text(p, "type");
        if !writable(p)
            || !["relation", "select", "multi_select", "status"].contains(&kind.as_str())
        {
            continue;
        }
        let mut f =
            json!({ "name": name, "type": kind, "shown": !hidden(conf, name), "shared": true });
        if kind == "relation" {
            let target = text(p, "target");
            let t = get_db(data_dir, conf, &target).await;
            f["target"] = json!(target);
            f["shared"] = json!(t.is_ok());
            f["targetName"] = json!(t
                .map(|t| text(&t, "title"))
                .unwrap_or_else(|_| "base non partagée".to_owned()));
        }
        fields.push(f);
    }
    Ok(
        json!({ "fields": fields, "title": text(&db, "title"), "dateField": prop_of_type(&db, &["date"]) }),
    )
}

// ---- both ways in ----

/// Whether this Notion answers.
pub async fn check(data_dir: &Path, conf: &Value) -> Result<String, String> {
    if uses_mcp(conf) {
        tool(data_dir, conf, "notion-get-self", json!({})).await?;
        return Ok("Notion répond : la connexion fonctionne.".to_owned());
    }
    let token = text(conf, "token");
    if token.is_empty() {
        return Err(rest::NOT_CONNECTED.to_owned());
    }
    rest::ok(rest::check_token(&token).await)?;
    Ok("Notion répond : la clé fonctionne.".to_owned())
}

/// The bases to choose from. The MCP server has no "list every base": it searches; without words, what people call
/// these two bases.
pub async fn databases(data_dir: &Path, conf: &Value, q: &str) -> Result<Value, String> {
    let mut list = if uses_mcp(conf) {
        mcp_databases(data_dir, conf, q).await?
    } else {
        rest::databases(&text(conf, "token")).await?
    };
    sort_by_name(&mut list);
    Ok(json!({ "databases": list }))
}

async fn mcp_databases(data_dir: &Path, conf: &Value, q: &str) -> Result<Vec<Value>, String> {
    let words: String = q.trim().chars().take(100).collect();
    let queries = if words.is_empty() {
        ["Réunions", "Meetings", "Tâches", "Tasks"]
            .map(str::to_owned)
            .to_vec()
    } else {
        vec![words]
    };
    let jobs: Vec<_> = queries
        .into_iter()
        .map(|q| {
            let (dir, conf) = (data_dir.to_path_buf(), conf.clone());
            tokio::spawn(async move {
                let args = json!({ "query": q, "page_size": 50, "max_highlight_length": 0 });
                tool(&dir, &conf, "notion-search", args).await
            })
        })
        .collect();
    let mut out: Vec<Value> = Vec::new();
    let mut error = None;
    let mut answered = false;
    for j in jobs {
        match j.await.map_err(|_| NO_ANSWER.to_owned()).and_then(|r| r) {
            Err(e) => error = Some(e),
            Ok(r) => {
                answered = true;
                for d in items(&r, "results").filter(|d| text(d, "type") == "database") {
                    let id = clean_id(&text(d, "id"));
                    if !out.iter().any(|x| text(x, "id") == id) {
                        out.push(json!({ "id": id, "name": or_untitled(text(d, "title")) }));
                    }
                }
            }
        }
    }
    if let (false, Some(e)) = (answered, error) {
        return Err(e);
    }
    // the chosen ones always stay in the list
    for id in [text(conf, "meetingsDb"), text(conf, "tasksDb")] {
        if !id.is_empty() && !out.iter().any(|x| text(x, "id") == id) {
            if let Ok(db) = get_db(data_dir, conf, &id).await {
                out.push(json!({ "id": id, "name": text(&db, "title") }));
            }
        }
    }
    Ok(out)
}

async fn fields_of(data_dir: &Path, conf: &Value) -> Result<Value, String> {
    if uses_mcp(conf) {
        mcp_fields(data_dir, conf).await
    } else {
        rest::meeting_fields(conf).await
    }
}

/// The connector's state, with the fields of the meetings base.
pub async fn status(data_dir: &Path, conf: &Value) -> Value {
    let connected = uses_mcp(conf) || !text(conf, "token").is_empty();
    let (meetings, tasks) = (text(conf, "meetingsDb"), text(conf, "tasksDb"));
    let mut out = json!({
        "connected": connected, "meetingsDb": meetings, "tasksDb": tasks, "ready": connected && !meetings.is_empty(),
    });
    if !connected {
        return out;
    }
    match fields_of(data_dir, conf).await {
        Err(e) => out["error"] = json!(e),
        Ok(f) => {
            for (k, v) in f.as_object().into_iter().flatten() {
                out[k] = v.clone();
            }
        }
    }
    if !tasks.is_empty() {
        let name = if uses_mcp(conf) {
            let db = get_db(data_dir, conf, &tasks).await;
            db.map(|t| text(&t, "title"))
        } else {
            rest::ok(rest::get_db(&text(conf, "token"), &tasks).await)
                .map(|t| rest::plain(&t["title"]))
        };
        if let Err(e) = &name {
            out["tasksError"] = json!(e);
        }
        out["tasksName"] = json!(name.unwrap_or_default());
    }
    out
}

fn day(n: i64) -> String {
    (chrono::Utc::now() + chrono::Duration::days(n))
        .format("%Y-%m-%d")
        .to_string()
}

/// What the "send to Notion" window offers: the fields to fill, and the meetings around today. Kept 10 minutes.
pub async fn options(data_dir: &Path, conf: &Value, force: bool) -> Result<Value, String> {
    let token = text(conf, "token");
    if !uses_mcp(conf) && token.is_empty() {
        return Err(rest::NOT_CONNECTED.to_owned());
    }
    if text(conf, "meetingsDb").is_empty() {
        return Err(NO_MEETINGS_DB.to_owned());
    }
    let id = text(conf, "id");
    let key = json!([
        conf["mcp"],
        conf["meetingsDb"],
        conf["tasksDb"],
        conf["hidden"]
    ])
    .to_string();
    if force {
        cache().lock().unwrap().clear();
    } else if let Some((at, k, data)) = options_cache().lock().unwrap().get(&id) {
        if *k == key && at.elapsed().as_secs() < 600 {
            return Ok(data.clone());
        }
    }
    let f = fields_of(data_dir, conf).await?;
    let (fields, meetings) = if uses_mcp(conf) {
        mcp_options(data_dir, conf, &f).await?
    } else {
        rest::options(conf, &f, &day(-2), &day(8)).await?
    };
    let data = json!({
        "ok": true, "fields": fields, "meetings": meetings, "tasks": !text(conf, "tasksDb").is_empty(),
    });
    let entry = (std::time::Instant::now(), key, data.clone());
    options_cache().lock().unwrap().insert(id, entry);
    Ok(data)
}

pub(crate) fn shown(fields: &Value) -> Vec<Value> {
    items(fields, "fields")
        .filter(|x| x.get("shown") == Some(&Value::Bool(true)))
        .cloned()
        .collect()
}

async fn mcp_options(
    data_dir: &Path,
    conf: &Value,
    f: &Value,
) -> Result<(Vec<Value>, Vec<Value>), String> {
    let db = get_db(data_dir, conf, &text(conf, "meetingsDb")).await?;
    let jobs: Vec<_> = shown(f)
        .into_iter()
        .map(|fd| {
            let (dir, conf, name) = (data_dir.to_path_buf(), conf.clone(), text(&fd, "name"));
            let p = db["properties"][&name].clone();
            tokio::spawn(async move {
                if text(&fd, "type") != "relation" {
                    let options: Vec<Value> = items(&p, "options")
                        .map(|n| json!({ "id": n, "name": n }))
                        .collect();
                    return json!({ "name": name, "type": fd["type"], "options": options });
                }
                match pages(&dir, &conf, &text(&fd, "target"), RELATION_MAX).await {
                    Err(e) => {
                        json!({ "name": name, "type": "relation", "options": [], "error": e })
                    }
                    Ok((mut list, more)) => {
                        sort_by_name(&mut list);
                        json!({ "name": name, "type": "relation", "target": fd["targetName"], "options": list, "more": more })
                    }
                }
            })
        })
        .collect();
    let mut fields = Vec::new();
    for j in jobs {
        fields.push(j.await.map_err(|_| NO_ANSWER.to_owned())?);
    }
    let date = text(f, "dateField");
    if date.is_empty() {
        return Ok((fields, Vec::new()));
    }
    let title = prop_of_type(&db, &["title"]);
    let names = [title.clone(), date.clone()];
    let (list, _) = rows(data_dir, conf, &db, &names, 1000)
        .await
        .unwrap_or_default();
    let (from, to) = (day(-2), day(9));
    let mut meetings: Vec<Value> = list
        .iter()
        .map(|p| {
            json!({
                "id": id_of(&text(p, "url")), "name": or_untitled(text(p, &title)),
                "date": text(p, &format!("date:{date}:start")),
            })
        })
        .filter(|p| (from.clone()..to.clone()).contains(&text(p, "date")))
        .collect();
    meetings.sort_by_key(|p| text(p, "date"));
    Ok((fields, meetings))
}

/// The pages of the base linked by one relation whose title contains `q` (#339), for bases too big to list.
pub async fn search_relation(
    data_dir: &Path,
    conf: &Value,
    field: &str,
    q: &str,
) -> Result<Value, String> {
    let q: String = q.trim().chars().take(100).collect();
    if text(conf, "meetingsDb").is_empty() || (!uses_mcp(conf) && text(conf, "token").is_empty()) {
        return Err(rest::NOT_CONNECTED.to_owned());
    }
    if q.chars().count() < 2 {
        return Ok(json!({ "ok": true, "options": [] }));
    }
    if !uses_mcp(conf) {
        let list = rest::search_relation(conf, field, &q).await?;
        return Ok(json!({ "ok": true, "options": list }));
    }
    let db = get_db(data_dir, conf, &text(conf, "meetingsDb")).await?;
    let p = &db["properties"][field];
    if text(p, "type") != "relation" {
        return Err("Propriété introuvable.".to_owned());
    }
    let args = json!({ "query": q, "data_source_url": p["target"], "page_size": 25, "max_highlight_length": 0 });
    let r = tool(data_dir, conf, "notion-search", args).await?;
    let list: Vec<Value> = items(&r, "results")
        .filter(|x| text(x, "type") == "page")
        .map(|x| json!({ "id": clean_id(&text(x, "id")), "name": or_untitled(text(x, "title")), "links": [], "state": "" }))
        .collect();
    Ok(json!({ "ok": true, "options": list }))
}

// ---- writing ----

/// "id" and "url" are kept by Notion for itself.
fn prop_key(n: &str) -> String {
    if n.eq_ignore_ascii_case("id") || n.eq_ignore_ascii_case("url") {
        format!("userDefined:{n}")
    } else {
        n.to_owned()
    }
}

pub(crate) fn whole_day(s: &str) -> bool {
    re(r"^\d{4}-\d{2}-\d{2}$").is_match(s)
}

fn set_date(props: &mut Map<String, Value>, name: &str, start: &str, end: &str) {
    props.insert(format!("date:{name}:start"), json!(start));
    if !end.is_empty() {
        props.insert(format!("date:{name}:end"), json!(end));
    }
    props.insert(
        format!("date:{name}:is_datetime"),
        json!(i32::from(!whole_day(start))),
    );
}

fn mcp_values(db: &Value, values: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    for (name, val) in values.as_object().into_iter().flatten() {
        let p = &db["properties"][name];
        let one: String = crate::js::string(Some(val)).chars().take(100).collect();
        if p.is_null() || !writable(p) || one.is_empty() {
            continue;
        }
        let v = match text(p, "type").as_str() {
            "relation" => match rel_ids(val) {
                ids if ids.is_empty() => continue,
                ids => json!(ids),
            },
            "multi_select" => json!([one]),
            "select" | "status" => json!(one),
            _ => continue,
        };
        out.insert(prop_key(name), v);
    }
    out
}

/// Said or written by people, never Notion's own tags.
fn safe(s: &str) -> String {
    s.replace('\r', "").replace('<', "\\<")
}

pub(crate) fn attendees(m: &Value) -> Vec<String> {
    items(m, "attendees")
        .map(|a| match text(a, "name") {
            n if n.is_empty() => text(a, "email"),
            n => n,
        })
        .filter(|x| !x.is_empty())
        .collect()
}

/// The improved notes, without the marks of what the AI added.
pub(crate) fn enhanced(m: &Value) -> String {
    let marked = text(m, "summary");
    re(r"◆\s?").replace_all(&marked, "").into_owned()
}

/// What was said: "Moi (14:30)" and the words.
pub(crate) fn spoken(m: &Value) -> Vec<(String, String)> {
    items(m, "transcript")
        .filter(|t| !text(t, "text").is_empty())
        .map(|t| {
            let who = match text(t, "speaker") {
                w if w.is_empty() => "?".to_owned(),
                w => w,
            };
            let at = crate::summary_templates::paris_time(&text(t, "at"), "%H:%M");
            let head = if at.is_empty() {
                who
            } else {
                format!("{who} ({at})")
            };
            (head, text(t, "text"))
        })
        .collect()
}

/// The note as blocks of text, the transcript cut between two paragraphs only.
fn note_parts(m: &Value) -> Vec<String> {
    let mut head = Vec::new();
    let who = attendees(m);
    if !who.is_empty() {
        head.push(format!("**Participants :** Moi, {}", safe(&who.join(", "))));
    }
    for (title, body) in [
        ("Notes améliorées", enhanced(m)),
        ("Mes notes", text(m, "notes")),
    ] {
        if !body.trim().is_empty() {
            head.push(format!("## {title}\n\n{}", safe(&body)));
        }
    }
    let line_break = re(r"\s*\n\s*");
    let mut toggles: Vec<Vec<String>> = Vec::new();
    let mut size = 0;
    for (who, said) in spoken(m) {
        let said = safe(&said);
        let p = format!(
            "**{} :** {}",
            safe(&who),
            line_break.replace_all(&said, " ")
        );
        let n = p.chars().count();
        if toggles.is_empty() || size + n > PART {
            toggles.push(Vec::new());
            size = 0;
        }
        size += n + 2;
        toggles.last_mut().unwrap().push(p);
    }
    let count = toggles.len();
    let mut parts = vec![head.join("\n\n")];
    for (i, t) in toggles.iter().enumerate() {
        let n = if count > 1 {
            format!(" ({}/{count})", i + 1)
        } else {
            String::new()
        };
        parts.push(format!(
            "<toggle>\n**Transcription{n}**\n\n{}\n</toggle>",
            t.join("\n\n")
        ));
    }
    parts.retain(|p| !p.is_empty());
    parts
}

async fn append(data_dir: &Path, conf: &Value, page: &str, parts: &[String]) -> Result<(), String> {
    for content in parts {
        let args = json!({ "page_id": page, "command": "insert_content", "content": content, "position": { "type": "end" } });
        tool(data_dir, conf, "notion-update-page", args).await?;
    }
    Ok(())
}

/// The page of a pasted link: "" without one, None when it is not a Notion link.
fn page_id_from(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() {
        return Some(String::new());
    }
    let whole = id_of(s);
    if !whole.is_empty() {
        return Some(whole);
    }
    [
        r"(?i)[?&]p=([0-9a-f]{32})",
        r"(?i)([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})",
    ]
    .iter()
    .find_map(|p| re(p).captures(s).map(|c| clean_id(&c[1])))
}

/// The first of these fields the note knows.
pub(crate) fn first_of(m: &Value, keys: &[&str]) -> String {
    keys.iter()
        .map(|k| text(m, k))
        .find(|x| !x.is_empty())
        .unwrap_or_default()
}

pub(crate) fn start_of(m: &Value) -> String {
    first_of(m, &["eventStart", "startedAt", "createdAt"])
}

pub(crate) fn end_of(m: &Value) -> String {
    first_of(m, &["eventEnd", "endedAt"])
}

pub(crate) fn title_of(m: &Value) -> String {
    match text(m, "title") {
        t if t.is_empty() => "Réunion".to_owned(),
        t => t,
    }
}

fn source_parent(db: &Value) -> Value {
    json!({ "type": "data_source_id", "data_source_id": text(db, "source").trim_start_matches("collection://") })
}

/// Files a meeting: a new page of the meetings base, or the end of an existing one. choice: { values, pageUrl, pageId }.
pub async fn export_meeting(
    data_dir: &Path,
    conf: &Value,
    m: &Value,
    choice: &Value,
) -> Result<Value, String> {
    if !uses_mcp(conf) && text(conf, "token").is_empty() {
        return Err(rest::NOT_CONNECTED.to_owned());
    }
    let base = text(conf, "meetingsDb");
    if base.is_empty() {
        return Err(NO_MEETINGS_DB.to_owned());
    }
    let page_id = text(choice, "pageId");
    if !page_id.is_empty() && !id_ok(&page_id) {
        return Err("Choix invalide.".to_owned());
    }
    let target = if page_id.is_empty() {
        page_id_from(&text(choice, "pageUrl")).ok_or(BAD_LINK)?
    } else {
        clean_id(&page_id)
    };
    if !uses_mcp(conf) {
        return rest::export_meeting(conf, m, &choice["values"], &target).await;
    }
    let db = get_db(data_dir, conf, &base).await?;
    let mut props = mcp_values(&db, &choice["values"]);
    let mut parts = note_parts(m);
    if parts.is_empty() {
        parts.push(String::new());
    }
    if !target.is_empty() {
        if !props.is_empty() {
            let args =
                json!({ "page_id": target, "command": "update_properties", "properties": props });
            tool(data_dir, conf, "notion-update-page", args).await?;
        }
        parts[0] = format!("---\n\n## Compte rendu (Jarvis)\n\n{}", parts[0]);
        append(data_dir, conf, &target, &parts).await?;
        let url = format!("https://www.notion.so/{target}");
        return Ok(json!({ "ok": true, "url": url, "updated": true }));
    }
    props.insert(prop_key(&prop_of_type(&db, &["title"])), json!(title_of(m)));
    let (date, start) = (prop_of_type(&db, &["date"]), start_of(m));
    if !date.is_empty() && !start.is_empty() {
        set_date(&mut props, &date, &start, &end_of(m));
    }
    let args = json!({ "parent": source_parent(&db), "pages": [{ "properties": props, "content": parts[0] }] });
    let r = tool(data_dir, conf, "notion-create-pages", args).await?;
    let url = text(&r["pages"][0], "url");
    let id = id_of(&url);
    if id.is_empty() {
        return Err(NO_ANSWER.to_owned());
    }
    append(data_dir, conf, &id, &parts[1..])
        .await
        .map_err(|_| "La fiche est créée, mais il manque la fin de la transcription.".to_owned())?;
    Ok(json!({ "ok": true, "url": url, "updated": false }))
}

/// Creates tasks, linked to the same pages as the meeting they come from.
pub async fn create_tasks(
    data_dir: &Path,
    conf: &Value,
    tasks: &Value,
    values: &Value,
    meeting: &str,
) -> Result<Value, String> {
    if !uses_mcp(conf) {
        return rest::ok(rest::create_tasks(conf, tasks, values, meeting).await);
    }
    let base = text(conf, "tasksDb");
    if base.is_empty() {
        return Err(NO_TASKS_DB.to_owned());
    }
    let list: Vec<&Value> = tasks
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| !text(t, "title").trim().is_empty())
        .take(30)
        .collect();
    if list.is_empty() {
        return Err("Aucune tâche à créer.".to_owned());
    }
    let db = get_db(data_dir, conf, &base).await?;
    let meetings = text(conf, "meetingsDb");
    let mdb = if meetings.is_empty() {
        Value::Null
    } else {
        get_db(data_dir, conf, &meetings).await.unwrap_or_default()
    };
    let made = task_pages(&db, &mdb, &list, values, meeting);
    let args = json!({ "parent": source_parent(&db), "pages": made });
    let r = tool(data_dir, conf, "notion-create-pages", args).await?;
    let created = items(&r, "pages").count();
    if created == 0 {
        return Err(NO_ANSWER.to_owned());
    }
    Ok(json!({ "ok": true, "created": created, "failed": list.len().saturating_sub(created) }))
}

fn task_pages(
    db: &Value,
    mdb: &Value,
    list: &[&Value],
    values: &Value,
    meeting: &str,
) -> Vec<Value> {
    let mut common = Map::new();
    for (name, val) in values.as_object().into_iter().flatten() {
        let p = &mdb["properties"][name];
        let ids = rel_ids(val);
        if text(p, "type") != "relation" || ids.is_empty() {
            continue;
        }
        let same = props(db).find(|(_, x)| {
            text(x, "type") == "relation" && writable(x) && x["target"] == p["target"]
        });
        if let Some((n, _)) = same {
            common.insert(prop_key(n), json!(ids));
        }
    }
    let title = prop_of_type(db, &["title"]);
    let date = prop_of_type(db, &["date"]);
    let body = prop_of_type(db, &["text", "rich_text"]);
    let from = if meeting.is_empty() {
        String::new()
    } else {
        format!("Issue de la réunion « {meeting} »")
    };
    list.iter()
        .map(|t| {
            let mut props = common.clone();
            let name: String = text(t, "title").chars().take(300).collect();
            props.insert(prop_key(&title), json!(name));
            let due = text(t, "due");
            if !date.is_empty() && whole_day(&due) {
                set_date(&mut props, &date, &due, "");
            }
            let desc: Vec<String> = [text(t, "description"), from.clone()]
                .into_iter()
                .filter(|x| !x.is_empty())
                .collect();
            if !body.is_empty() && !desc.is_empty() {
                let d: String = desc.join(" — ").chars().take(1900).collect();
                props.insert(prop_key(&body), json!(d));
            }
            json!({ "properties": props })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef";

    fn db() -> Value {
        let state = json!({ "url": "collection://src", "name": "Réunions", "schema": {
            "Nom": { "type": "title" }, "Date": { "type": "date" }, "Notes": { "type": "text" },
            "Client": { "type": "relation", "dataSourceUrl": "collection://clients" },
            "État": { "type": "status", "groups": { "a": [{ "name": "À faire" }], "b": [{ "name": "Fait" }] } },
            "Total": { "type": "select", "readOnly": true, "options": [{ "name": "x" }] },
        } });
        let body = format!("<data-source-state>\n{state}\n</data-source-state>");
        parse_db("d", &json!({ "text": body, "url": "https://notion.so/d" })).unwrap()
    }

    #[test]
    fn reads_a_base_and_prepares_the_values() {
        let db = db();
        assert_eq!(db["title"], "Réunions");
        assert_eq!(
            db["properties"]["État"]["options"],
            json!(["À faire", "Fait"])
        );
        let p = mcp_values(
            &db,
            &json!({ "Client": [ID], "État": "Fait", "Total": "x", "Inconnu": "y", "Notes": "" }),
        );
        assert_eq!(json!(p), json!({ "Client": [ID], "État": "Fait" }));
        assert!(parse_db("d", &json!({ "text": "rien" })).is_err());
    }

    #[test]
    fn prefers_a_view_that_shows_every_row() {
        let v = |url: &str, extra: &str| {
            format!(r#"<view url="view:{url}">{{"dataSourceUrl":"s"{extra}}}</view>"#)
        };
        let filtered = v("a", r#","simpleFilters":[1]"#);
        let both = filtered.clone() + &v("b", "");
        assert_eq!(pick_view(&both, "s"), Some(("view:b".to_owned(), false)));
        assert_eq!(pick_view(&filtered, "s"), Some(("view:a".to_owned(), true)));
        assert_eq!(pick_view(&both, "other"), None);
    }

    #[test]
    fn reads_the_link_of_a_page() {
        let link = format!("https://www.notion.so/Point-{ID}?pvs=4");
        assert_eq!(page_id_from(&link).as_deref(), Some(ID));
        assert_eq!(page_id_from("").as_deref(), Some(""));
        assert_eq!(page_id_from("https://example.com"), None);
    }

    #[test]
    fn cuts_a_long_transcript_and_escapes_tags() {
        let said: Vec<Value> = (0..3)
            .map(|_| json!({ "speaker": "Moi", "text": "a".repeat(PART / 2) }))
            .collect();
        let parts = note_parts(
            &json!({ "summary": "◆ Bien <toggle>", "attendees": [{ "email": "a@b.c" }], "transcript": said }),
        );
        assert!(parts[0].contains("Moi, a@b.c") && parts[0].contains("Bien \\<toggle>"));
        assert_eq!(parts.len(), 4);
        assert!(parts[1].contains("Transcription (1/3)"));
    }

    #[test]
    fn links_the_tasks_to_the_pages_of_the_meeting() {
        let tasks = db();
        let t = json!({ "title": "Envoyer le devis", "due": "2026-12-24" });
        let made = task_pages(&tasks, &tasks, &[&t], &json!({ "Client": ID }), "Point");
        let p = &made[0]["properties"];
        assert_eq!(p["Client"], json!([ID]));
        assert_eq!(p["date:Date:start"], "2026-12-24");
        assert_eq!(p["date:Date:is_datetime"], 0);
        assert_eq!(p["Notes"], "Issue de la réunion « Point »");
    }
}
