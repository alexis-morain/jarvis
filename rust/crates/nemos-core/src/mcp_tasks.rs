// The tasks of a meeting sent to a connected MCP server that declares a tool creating a task or an issue (#650).
// The tool is recognised by its name and its input schema, never by a list of services; in doubt it is left out.

use std::path::Path;

use serde_json::{json, Map, Value};

use crate::js::string;
use crate::task_apps::{checked, Task};
use crate::{mcp, mcp_client, meetings};

const VERBS: &[&str] = &["create", "add", "new"];
/// Verbs that may also modify: the schema must prove that a creation can be asked for.
const WRITES: &[&str] = &["write", "save"];
const NOUNS: &[&str] = &["task", "issue", "ticket", "todo"];
const FORBIDDEN: &[&str] = &[
    "delete", "remove", "destroy", "update", "edit", "modify", "upsert", "comment", "or",
];
/// Inputs naming something that exists: with one, a call may change it. Never sent, never asked.
const IDS: &[&str] = &[
    "id",
    "taskid",
    "issueid",
    "issuenumber",
    "ticketid",
    "ticketnumber",
    "todoid",
];
const TEAMS: &[&str] = &["team", "teamid"];
const MODES: &[&str] = &["method", "action", "operation"];
const TITLES: &[&str] = &["title", "summary", "name", "content"];
const NOTES: &[&str] = &["description", "body", "notes", "content", "details"];
const DUES: &[&str] = &["duedate", "dueon", "due", "deadline"];
const CALL: std::time::Duration = std::time::Duration::from_secs(60);

/// A field a creation needs and only the user can give.
struct Field {
    name: String,
    /// "string", "number", "integer", "boolean" or "enum"
    kind: String,
    options: Vec<Value>,
    description: String,
    /// false: asked because a creation may need it, left out when empty
    required: bool,
}

struct Plan {
    tool: String,
    title: String,
    notes: String,
    due: String,
    fields: Vec<Field>,
    /// the parameter that says what to do, always sent as "create"
    mode: String,
    /// also able to modify: a tool that only creates is preferred
    writes: bool,
}

/// `createTask`, `create_task` and `API-create-a-task` as words.
fn words(name: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![String::new()];
    let mut lower = false;
    for c in name.chars() {
        if !c.is_alphanumeric() || (c.is_uppercase() && lower) {
            out.push(String::new());
        }
        if c.is_alphanumeric() {
            out.last_mut().unwrap().extend(c.to_lowercase());
        }
        lower = c.is_lowercase();
    }
    out.retain(|w| !w.is_empty());
    out
}

/// What the name says it does with a task: `Some(false)` only creates, `Some(true)` writes or saves, `None` anything
/// else. The verb sits right before the thing, which ends the name, or right after it.
fn verb_of(name: &str) -> Option<bool> {
    let mut w = words(name);
    if let Some(i) = w.windows(2).position(|p| p[0] == "to" && p[1] == "do") {
        w.splice(i..i + 2, ["todo".to_owned()]);
    }
    if w.iter().any(|x| FORBIDDEN.contains(&x.as_str())) {
        return None;
    }
    let last = w.pop()?;
    w.retain(|x| !["a", "an", "the"].contains(&x.as_str()));
    let before = w.last().map_or("", String::as_str);
    let verb = if NOUNS.contains(&last.as_str()) {
        before
    } else if NOUNS.contains(&before) {
        last.as_str()
    } else {
        return None;
    };
    if VERBS.contains(&verb) {
        Some(false)
    } else {
        WRITES.contains(&verb).then_some(true)
    }
}

fn plain(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

/// True for the parameters a creation is recognised by, kept when a long schema is cut.
pub(crate) fn tells_a_creation(name: &str) -> bool {
    let n = plain(name);
    [TITLES, NOTES, DUES, IDS, MODES, TEAMS]
        .iter()
        .any(|list| list.contains(&n.as_str()))
}

/// "Required when creating", "required for create"…
pub(crate) fn needed_on_create(description: &str) -> bool {
    description
        .to_lowercase()
        .split("required")
        .skip(1)
        .any(|after| after.chars().take(30).collect::<String>().contains("creat"))
}

/// The single type a parameter declares ("null" aside), or nothing.
fn type_of(p: &Value) -> &str {
    match &p["type"] {
        Value::String(s) => s,
        Value::Array(a) => {
            let mut t = a.iter().filter_map(Value::as_str).filter(|t| *t != "null");
            match (t.next(), t.next()) {
                (Some(one), None) => one,
                _ => "",
            }
        }
        _ => "",
    }
}

/// How to create a task with this tool, when there is no doubt that a call can only create one.
fn plan(tool: &Value) -> Option<Plan> {
    let name = tool["name"].as_str()?;
    if tool["readOnly"] == json!(true) {
        return None;
    }
    let writes = verb_of(name)?;
    let params = tool["params"].as_object()?;
    let required: Vec<&str> = tool["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let is = |k: &str, list: &[&str]| list.contains(&plain(k).as_str());
    // an identifier to give means there is something to modify
    if required.iter().any(|k| is(k, IDS)) {
        return None;
    }
    let mut mode = String::new();
    if writes {
        let modes: Vec<(&String, &Value)> = params.iter().filter(|(k, _)| is(k, MODES)).collect();
        match modes.as_slice() {
            // no mode: leaving out an optional identifier is what creates
            [] if params.keys().any(|k| is(k, IDS)) => {}
            [(k, p)]
                if p["enum"]
                    .as_array()
                    .is_some_and(|e| e.contains(&json!("create"))) =>
            {
                mode = (*k).clone();
            }
            _ => return None,
        }
    } else if params.keys().any(|k| is(k, IDS)) {
        return None;
    }
    if required.iter().any(|k| is(k, MODES) && *k != mode) {
        return None;
    }
    let text_field = |wanted: &[&str], taken: &str| {
        wanted.iter().find_map(|w| {
            params
                .iter()
                .find(|(k, p)| plain(k) == *w && k.as_str() != taken && type_of(p) == "string")
                .map(|(k, _)| k.clone())
        })
    };
    // Nemos always sends the title, so a tool that writes may leave it optional
    let title = text_field(TITLES, "")?;
    if !writes && !required.contains(&title.as_str()) {
        return None;
    }
    let notes = text_field(NOTES, &title).unwrap_or_default();
    let due = text_field(DUES, &title).unwrap_or_default();
    // a task without a date could not be sent, and Nemos does not make one up
    if required.contains(&due.as_str()) {
        return None;
    }
    let mut fields = Vec::new();
    for (k, p) in params {
        let needed = required.contains(&k.as_str());
        let wanted = needed
            || p["onCreate"] == json!(true)
            || needed_on_create(p["description"].as_str().unwrap_or(""))
            || (writes && mode.is_empty() && is(k, TEAMS));
        if !wanted || [&title, &notes, &due, &mode].contains(&k) || is(k, IDS) || is(k, MODES) {
            continue;
        }
        let options = p["enum"].as_array().cloned().unwrap_or_default();
        let kind = if options.is_empty() {
            type_of(p)
        } else {
            "enum"
        };
        // a list or an object cannot be asked for in a plain form
        if !["string", "number", "integer", "boolean", "enum"].contains(&kind) {
            if needed {
                return None;
            }
            continue;
        }
        fields.push(Field {
            name: k.clone(),
            kind: kind.to_owned(),
            options,
            description: string(p.get("description")),
            required: needed,
        });
    }
    // a required parameter the schema does not describe
    if required.iter().any(|k| !params.contains_key(*k)) {
        return None;
    }
    Some(Plan {
        tool: name.to_owned(),
        title,
        notes,
        due,
        fields,
        mode,
        writes,
    })
}

/// The creation tool of a server: the one that only creates, else the one that writes; two alike are a doubt.
fn plan_of(server: &Map<String, Value>) -> Option<Plan> {
    let (writes, mut pure): (Vec<Plan>, Vec<Plan>) = server
        .get("tools")?
        .as_array()?
        .iter()
        .filter_map(plan)
        .partition(|p| p.writes);
    if pure.is_empty() {
        pure = writes;
    }
    if pure.len() == 1 {
        pure.pop()
    } else {
        None
    }
}

fn server_of(data_dir: &Path, id: &str) -> Option<Map<String, Value>> {
    mcp::connected(data_dir)
        .into_iter()
        .find(|s| s.get("id").and_then(Value::as_str) == Some(id))
}

pub fn name_of(data_dir: &Path, id: &str) -> String {
    server_of(data_dir, id).map_or_else(String::new, |s| string(s.get("name")))
}

/// Where this meeting's tasks can go, with what each server still asks for and what it already received.
pub fn destinations(data_dir: &Path, meeting: &Value) -> Vec<Value> {
    mcp::connected(data_dir)
        .iter()
        .filter_map(|s| {
            let p = plan_of(s)?;
            let id = string(s.get("id"));
            let kept = s.get("taskFields").cloned().unwrap_or_default();
            let fields: Vec<Value> = p
                .fields
                .iter()
                .map(|f| {
                    json!({
                        "name": f.name,
                        "type": f.kind,
                        "options": f.options.iter().map(|o| string(Some(o))).collect::<Vec<_>>(),
                        "description": f.description,
                        "required": f.required,
                        "value": string(kept.get(&f.name)),
                    })
                })
                .collect();
            Some(json!({
                "id": id,
                "name": string(s.get("name")),
                "tool": p.tool,
                "fields": fields,
                "sent": meeting["mcpSent"][&id],
            }))
        })
        .collect()
}

/// What the user typed, in the type the schema asks for.
fn typed(f: &Field, raw: &str) -> Option<Value> {
    match f.kind.as_str() {
        "integer" => raw.parse::<i64>().ok().map(Value::from),
        "number" => raw
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .map(Value::from),
        "boolean" => raw.parse::<bool>().ok().map(Value::from),
        "enum" => f.options.iter().find(|o| string(Some(o)) == raw).cloned(),
        _ => Some(json!(raw)),
    }
}

fn arguments(p: &Plan, t: &Task, extra: &Map<String, Value>) -> Value {
    let mut a = extra.clone();
    if !p.mode.is_empty() {
        a.insert(p.mode.clone(), json!("create"));
    }
    let mut title = t.title.clone();
    let mut notes = t.notes.clone();
    if !t.due.is_empty() {
        if !p.due.is_empty() {
            a.insert(p.due.clone(), json!(t.due));
        } else if !p.notes.is_empty() {
            notes = format!("Échéance : {}\n\n{notes}", t.due).trim().to_owned();
        } else {
            title = format!("{title} (échéance : {})", t.due);
        }
    }
    a.insert(p.title.clone(), json!(title));
    if !p.notes.is_empty() {
        a.insert(p.notes.clone(), json!(notes));
    }
    Value::Object(a)
}

fn key(title: &str) -> String {
    title.trim().to_lowercase()
}

/// Notes in the meeting that a server received a task; `sure` is false when it never answered.
fn remember(data_dir: &Path, meeting: &str, server: &str, title: &str, sure: bool) {
    let _editing = meetings::editing();
    let Some(mut m) = meetings::read(data_dir, meeting) else {
        return;
    };
    let mut list = m["mcpSent"][server].as_array().cloned().unwrap_or_default();
    list.retain(|x| key(&string(x.get("title"))) != key(title));
    list.push(json!({ "title": title, "sure": sure }));
    m["mcpSent"][server] = json!(list);
    meetings::write(data_dir, &m);
}

/// Creates the checked tasks one call at a time; `{ ok, results: [{ state, error? }] }` in the order received,
/// `state`: "created", "already", "failed", "unknown" (no answer) or "skipped". `b`: `{ mcp, tool, fields, tasks }`.
/// Only called from the user's click; what the server answers is never read as anything but an error text to show.
pub async fn create(
    data_dir: &Path,
    meeting: &str,
    title: &str,
    b: &Value,
) -> Result<Value, String> {
    // two clicks in two windows must not create twice
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let id = string(b.get("mcp"));
    let (server, p) = server_of(data_dir, &id)
        .and_then(|s| plan_of(&s).map(|p| (s, p)))
        // the tool the user saw on screen, not one that appeared since
        .filter(|(_, p)| p.tool == string(b.get("tool")))
        .ok_or(
            "Ce service ne sait plus créer de tâche : reconnecte-le dans Réglages > Connecteurs.",
        )?;
    let list = checked(&b["tasks"], title);
    if list.is_empty() {
        return Err("Aucune tâche à créer.".to_owned());
    }
    let (mut extra, mut kept) = (Map::new(), Map::new());
    for f in &p.fields {
        let raw = string(b["fields"].get(&f.name)).trim().to_owned();
        if raw.is_empty() && !f.required {
            continue;
        }
        if raw.is_empty() {
            return Err("Remplis d'abord les champs demandés par le service.".to_owned());
        }
        let value =
            typed(f, &raw).ok_or("Une valeur demandée par le service n'est pas acceptée.")?;
        extra.insert(f.name.clone(), value);
        kept.insert(f.name.clone(), json!(raw));
    }
    mcp::set_field(data_dir, &id, "taskFields", Value::Object(kept));
    let before: Vec<String> = meetings::read(data_dir, meeting)
        .and_then(|m| m["mcpSent"][&id].as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter(|x| x["sure"] == json!(true))
        .map(|x| key(&string(x.get("title"))))
        .collect();
    let mut client = mcp::connect_server(data_dir, &server)
        .await
        .map_err(|e| e.message)?;
    let (mut results, mut stopped) = (Vec::new(), false);
    for t in &list {
        if before.contains(&key(&t.title)) {
            results.push(json!({ "state": "already" }));
            continue;
        }
        if stopped {
            results.push(json!({ "state": "skipped" }));
            continue;
        }
        let call = json!({ "name": p.tool, "arguments": arguments(&p, t, &extra) });
        let (state, error) = match client.request("tools/call", call, CALL).await {
            Ok(r) if r["isError"] == json!(true) => ("failed", mcp_client::result_text(&r)),
            Ok(_) => ("created", String::new()),
            // the server answered that it did not do it
            Err(e) if e.code == "rpc" => ("failed", e.message),
            // refused access: the next ones would fail the same way
            Err(e) if e.code == "auth" => {
                stopped = true;
                ("failed", e.message)
            }
            // no readable answer: it may have been created
            Err(e) => {
                stopped = true;
                ("unknown", e.message)
            }
        };
        if state != "failed" {
            remember(data_dir, meeting, &id, &t.title, state == "created");
        }
        let error: String = error.chars().take(200).collect();
        results.push(json!({ "state": state, "error": error }));
    }
    client.close();
    let ok = results.iter().any(|r| r["state"] == json!("created"));
    Ok(json!({ "ok": ok, "results": results }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str, params: Value, required: Value) -> Value {
        json!({ "name": name, "params": params, "required": required, "readOnly": false })
    }

    #[test]
    fn a_task_sent_waits_for_the_other_edits() {
        let dir = tempfile::tempdir().unwrap();
        let id = "2026-12-23-1000-wait";
        meetings::write(dir.path(), &json!({ "id": id, "title": "Point" }));
        let m = meetings::tests::waits_its_turn(dir.path(), id, || {
            remember(dir.path(), id, "aaaaaa222222", "Un", true);
        });
        assert_eq!(m.unwrap()["mcpSent"]["aaaaaa222222"][0]["title"], "Un");
    }

    #[test]
    fn recognises_only_a_tool_that_creates() {
        for name in [
            "create_issue",
            "createTask",
            "add_task",
            "API-create-a-ticket",
            "linear_create_issue",
            "task_create",
            "create_to_do",
        ] {
            assert_eq!(verb_of(name), Some(false), "{name}");
        }
        for name in [
            "delete_issue",
            "update_task",
            "create_or_update_issue",
            "add_comment_to_issue",
            "create_issue_comment",
            "add_labels_to_issue",
            "create_page",
            "list_tasks",
            "add_issue_dependency",
        ] {
            assert_eq!(verb_of(name), None, "{name}");
        }
        for name in ["save_issue", "issue_write", "write_issue", "task_save"] {
            assert_eq!(verb_of(name), Some(true), "{name}");
        }
        let title = json!({ "title": { "type": "string" } });
        assert!(plan(&tool("create_issue", title.clone(), json!(["title"]))).is_some());
        // optional title, a tool that can change an existing one, a list of tasks: doubt
        assert!(plan(&tool("create_issue", title.clone(), json!([]))).is_none());
        let with_id = json!({ "title": { "type": "string" }, "id": { "type": "string" } });
        assert!(plan(&tool("create_issue", with_id, json!(["title"]))).is_none());
        let array = json!({ "title": { "type": "string" }, "tasks": { "type": "array" } });
        assert!(plan(&tool("create_task", array, json!(["title", "tasks"]))).is_none());
        let two = json!({ "tools": [
            tool("create_task", title.clone(), json!(["title"])),
            tool("create_issue", title, json!(["title"])),
        ] });
        assert!(plan_of(two.as_object().unwrap()).is_none());
    }

    /// What the server's schema becomes in mcp.json, then the plan made of it.
    fn slimmed(name: &str, properties: Value, required: Value) -> Value {
        mcp::slim_tool(&json!({
            "name": name,
            "inputSchema": { "type": "object", "properties": properties, "required": required },
        }))
    }

    fn task() -> Task {
        Task {
            title: "Appeler Léa".to_owned(),
            due: "2026-12-24".to_owned(),
            notes: "Devis".to_owned(),
        }
    }

    // github/github-mcp-server, pkg/github/__toolsnaps__/issue_write.snap, cut down
    #[test]
    fn asks_github_only_to_create() {
        let s = json!({ "type": "string" });
        let n = json!({ "type": "number" });
        let tool = slimmed(
            "issue_write",
            json!({
                "body": s, "duplicate_of": { "type": "number", "description": "Required when state_reason is 'duplicate'." },
                "issue_number": { "type": "number", "description": "Issue number to update" },
                "labels": { "type": "array" },
                "method": { "type": "string", "enum": ["create", "update"] },
                "milestone": n, "owner": s, "repo": s, "title": s,
                "type": { "anyOf": [{ "type": "string" }, { "type": "null" }] },
            }),
            json!(["method", "owner", "repo"]),
        );
        let p = plan(&tool).unwrap();
        let asked: Vec<&str> = p.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(asked, ["owner", "repo"]);
        let extra = json!({ "owner": "nemos-suite", "repo": "nemos-desktop" });
        assert_eq!(
            arguments(&p, &task(), extra.as_object().unwrap()),
            json!({
                "owner": "nemos-suite", "repo": "nemos-desktop", "method": "create",
                "title": "Appeler Léa", "body": "Échéance : 2026-12-24\n\nDevis",
            })
        );
    }

    #[test]
    fn creates_with_a_save_tool_without_ever_sending_the_identifier() {
        let s = json!({ "type": "string" });
        let mut properties = json!({ "id": { "type": "string", "description": "Only to update" } });
        // a long schema: what matters comes after the thirtieth parameter
        for i in 0..35 {
            properties[format!("extra{i}")] = s.clone();
        }
        let long = format!("{}Required when creating.", "x".repeat(200));
        properties["title"] = s.clone();
        properties["team"] = s.clone();
        properties["description"] = s.clone();
        properties["dueDate"] = s.clone();
        properties["column"] = json!({ "type": "string", "description": long });
        let p = plan(&slimmed("save_issue", properties, json!([]))).unwrap();
        let asked: Vec<(&str, bool)> = p
            .fields
            .iter()
            .map(|f| (f.name.as_str(), f.required))
            .collect();
        assert_eq!(asked, [("team", false), ("column", false)]);
        let extra = json!({ "team": "Produit" });
        let sent = arguments(&p, &task(), extra.as_object().unwrap());
        assert!(sent.get("id").is_none(), "{sent}");
        assert_eq!(
            sent,
            json!({ "team": "Produit", "title": "Appeler Léa", "description": "Devis", "dueDate": "2026-12-24" })
        );
    }

    #[test]
    fn needs_a_proof_before_using_a_tool_that_writes() {
        let s = json!({ "type": "string" });
        let title = json!({ "title": s });
        // nothing says it can create
        assert!(plan(&tool("save_issue", title, json!([]))).is_none());
        let required_id = json!({ "title": s, "id": s });
        assert!(plan(&tool("save_issue", required_id, json!(["id"]))).is_none());
        let other_mode = json!({ "title": s, "id": s, "method": { "type": "string", "enum": ["add", "remove"] } });
        assert!(plan(&tool("sub_issue_write", other_mode, json!(["method"]))).is_none());
        let both = json!({ "tools": [
            tool("save_issue", json!({ "title": s, "id": s }), json!([])),
            tool("create_issue", json!({ "title": s }), json!(["title"])),
        ] });
        assert_eq!(
            plan_of(both.as_object().unwrap()).unwrap().tool,
            "create_issue"
        );
    }

    #[test]
    fn maps_the_task_on_the_names_of_the_schema() {
        let s = json!({ "type": "string" });
        let task = task();
        let p = plan(&tool(
            "add_task",
            json!({ "content": s, "description": s, "due_date": s, "project": s }),
            json!(["content", "project"]),
        ))
        .unwrap();
        assert_eq!(p.fields.len(), 1);
        assert_eq!(p.fields[0].name, "project");
        let extra = json!({ "project": "P1" });
        assert_eq!(
            arguments(&p, &task, extra.as_object().unwrap()),
            json!({ "project": "P1", "content": "Appeler Léa", "description": "Devis", "due_date": "2026-12-24" })
        );
        let p = plan(&tool(
            "create_issue",
            json!({ "title": s, "body": s }),
            json!(["title"]),
        ))
        .unwrap();
        assert_eq!(
            arguments(&p, &task, &Map::new()),
            json!({ "title": "Appeler Léa", "body": "Échéance : 2026-12-24\n\nDevis" })
        );
    }

    #[tokio::test]
    async fn sends_one_by_one_and_never_twice() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let fixture = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../test/fixtures/fake-mcp.js"
        );
        let server = json!({
            "id": "aaaaaa222222", "name": "Tracker", "transport": "stdio", "command": "node",
            "args": [fixture, "tasks"], "url": "", "env": [], "headers": [], "enabled": true, "tools": [],
        });
        std::fs::write(
            d.join("mcp.json"),
            json!({ "servers": [server] }).to_string(),
        )
        .unwrap();
        assert_eq!(mcp::test(d, "aaaaaa222222").await["ok"], true);
        let id = "2026-12-23-1000-mcpt";
        meetings::write(d, &json!({ "id": id, "title": "Point" }));
        let found = destinations(d, &meetings::read(d, id).unwrap());
        assert_eq!(found[0]["tool"], "create_issue");
        assert_eq!(found[0]["fields"][0]["name"], "repo");

        let mut b = json!({
            "mcp": "aaaaaa222222", "tool": "create_issue", "fields": {},
            "tasks": [{ "title": "Un" }, { "title": "Un refus" }, { "title": "Trois" }],
        });
        let missing = create(d, id, "Point", &b).await.unwrap_err();
        assert!(missing.contains("champs demandés"), "{missing}");

        b["fields"] = json!({ "repo": "nemos" });
        let states = |r: &Value| -> Vec<String> {
            r["results"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| string(x.get("state")))
                .collect()
        };
        let first = create(d, id, "Point", &b).await.unwrap();
        assert_eq!(states(&first), ["created", "failed", "created"]);
        let again = create(d, id, "Point", &b).await.unwrap();
        assert_eq!(states(&again), ["already", "failed", "already"]);
        let found = destinations(d, &meetings::read(d, id).unwrap());
        assert_eq!(found[0]["fields"][0]["value"], "nemos");
        assert_eq!(found[0]["sent"].as_array().unwrap().len(), 2);

        // a server switched off is no destination
        mcp::set_field(d, "aaaaaa222222", "enabled", json!(false));
        assert!(destinations(d, &json!({})).is_empty());
        assert!(create(d, id, "Point", &b).await.is_err());
    }
}
