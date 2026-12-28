use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

use serde_json::{json, Map, Value};

use crate::history_summary;
use crate::js::{string, truncate_chars};
use crate::regex_once::optional_regex;

/// What a message keeps, in characters.
pub const MESSAGE_MAX: usize = 20000;

pub fn valid_id(id: &str) -> bool {
    optional_regex(r"^[0-9A-Za-z-]{5,40}$").is_some_and(|re| re.is_match(id))
}

pub fn session_file(data_dir: &Path, id: &str) -> std::path::PathBuf {
    data_dir.join("sessions").join(format!("{id}.json"))
}

pub fn clean_tags(list: Option<&Value>) -> Vec<String> {
    let Some(items) = list.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let bad = optional_regex(r"[\u{0000}-\u{001f}\u{007f}<>]").unwrap();
    for t in items {
        let Some(s) = t.as_str() else {
            continue;
        };
        let cleaned = bad.replace_all(s, "");
        let tag: String = cleaned
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(30)
            .collect();
        let key = tag.to_lowercase();
        if tag.is_empty() || !seen.insert(key) {
            continue;
        }
        out.push(tag);
        if out.len() >= 8 {
            break;
        }
    }
    out
}

pub fn read_session(data_dir: &Path, id: &str) -> Option<Value> {
    if !valid_id(id) {
        return None;
    }
    let text = fs::read_to_string(session_file(data_dir, id)).ok()?;
    serde_json::from_str::<Value>(&text).ok()
}

/// One line of the history: everything about a conversation but its messages.
fn list_entry(text: &str) -> Option<Value> {
    let s = serde_json::from_str::<Value>(text).ok()?;
    let none = Vec::new();
    let messages = s.get("messages").and_then(Value::as_array).unwrap_or(&none);
    let mut agents: Vec<String> = Vec::new();
    for m in messages {
        if let Some(a) = m.get("agent").and_then(Value::as_str) {
            if !a.is_empty() && a != "dialogue" && a != "nemos" && !agents.iter().any(|x| x == a) {
                agents.push(a.to_owned());
            }
        }
    }
    Some(json!({
        "id": s.get("id").cloned().unwrap_or(Value::Null),
        "title": s.get("title").cloned().unwrap_or(Value::Null),
        "startedAt": s.get("startedAt").cloned().unwrap_or(Value::Null),
        "updatedAt": s.get("updatedAt").cloned().unwrap_or(Value::Null),
        "count": messages.len(),
        "tags": clean_tags(s.get("tags")),
        "agents": agents,
    }))
}

type Known = HashMap<PathBuf, ((SystemTime, u64), Option<Value>)>;

/// The page asks for the list after each answer: a file is read again only when it changed (date or size).
pub fn list_sessions(data_dir: &Path) -> Value {
    static KNOWN: OnceLock<Mutex<HashMap<PathBuf, Known>>> = OnceLock::new();
    let dir = data_dir.join("sessions");
    let Ok(read_dir) = fs::read_dir(&dir) else {
        return Value::Array(Vec::new());
    };
    let mut all = KNOWN
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut known = all.remove(&dir).unwrap_or_default();
    let mut now = Known::new();
    let mut out: Vec<Value> = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let Some(mark) = entry
            .metadata()
            .ok()
            .and_then(|m| Some((m.modified().ok()?, m.len())))
        else {
            continue;
        };
        let line = match known.remove(&path) {
            Some((was, line)) if was == mark => line,
            _ => fs::read_to_string(&path).ok().and_then(|t| list_entry(&t)),
        };
        out.extend(line.clone());
        now.insert(path, (mark, line));
    }
    all.insert(dir, now);
    drop(all);
    out.sort_by(|a, b| {
        let au = string(a.get("updatedAt"));
        let bu = string(b.get("updatedAt"));
        bu.cmp(&au)
    });
    Value::Array(out)
}

pub fn make_title(messages: &[Value]) -> String {
    let Some(first) = messages.iter().find(|m| string(m.get("role")) == "user") else {
        return "Session vide".to_owned();
    };
    let t = string(first.get("text")).trim().to_owned();
    if t.chars().count() > 60 {
        format!("{}…", t.chars().take(57).collect::<String>())
    } else {
        t
    }
}

/// The meeting links of an answer (#645): label, meeting id and seconds, nothing else.
fn clean_cites(cites: Option<&Value>) -> Vec<Value> {
    cites
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let label = c.get("label")?.as_str()?;
            let id = c.get("id")?.as_str()?;
            let t = c.get("t")?.as_f64()?;
            Some(json!({
                "label": truncate_chars(label, 100),
                "id": truncate_chars(id, 80),
                "t": t,
            }))
        })
        .take(20)
        .collect()
}

fn clean_messages(messages: &[Value]) -> Vec<Value> {
    let agent_re = optional_regex(r"^[\w-]{1,40}$").unwrap();
    let mut out = Vec::new();
    for m in messages {
        let role = string(m.get("role"));
        if role != "user" && role != "assistant" {
            continue;
        }
        let Some(text) = m.get("text").and_then(Value::as_str) else {
            continue;
        };
        let mut obj = Map::new();
        obj.insert("role".to_owned(), Value::String(role.clone()));
        obj.insert(
            "text".to_owned(),
            Value::String(truncate_chars(text, MESSAGE_MAX)),
        );
        obj.insert("at".to_owned(), m.get("at").cloned().unwrap_or(Value::Null));
        if role == "assistant" {
            if let Some(via) = m
                .get("via")
                .and_then(Value::as_str)
                .filter(|v| !v.is_empty())
            {
                obj.insert("via".to_owned(), Value::String(truncate_chars(via, 160)));
            }
            if let Some(agent) = m.get("agent").and_then(Value::as_str) {
                let ok = agent_re.is_match(agent);
                if ok {
                    obj.insert("agent".to_owned(), Value::String(agent.to_owned()));
                }
            }
            let cites = clean_cites(m.get("cites"));
            if !cites.is_empty() {
                obj.insert("cites".to_owned(), Value::Array(cites));
            }
            // the files this answer made, shown again under it (docs-panel.js)
            let docs: Vec<Value> = m
                .get("docs")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|d| crate::documents::safe_name(d.as_str()?))
                .take(20)
                .map(Value::String)
                .collect();
            if role == "assistant" && !docs.is_empty() {
                obj.insert("docs".to_owned(), Value::Array(docs));
            }
            if m.get("did") == Some(&Value::Bool(true)) {
                obj.insert("did".to_owned(), Value::Bool(true));
            }
        } else if m.get("failed") == Some(&Value::Bool(true)) {
            obj.insert("failed".to_owned(), Value::Bool(true));
        }
        out.push(Value::Object(obj));
    }
    out
}

pub fn write_session(data_dir: &Path, id: &str, messages: &Value) -> bool {
    let Some(items) = messages.as_array() else {
        return false;
    };
    if !valid_id(id) {
        return false;
    }
    let clean = clean_messages(items);
    if clean.is_empty() {
        return true;
    }
    let _ = fs::create_dir_all(data_dir.join("sessions"));
    let old = read_session(data_dir, id);
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let mut s = Map::new();
    s.insert("id".to_owned(), Value::String(id.to_owned()));
    s.insert(
        "startedAt".to_owned(),
        old.as_ref()
            .and_then(|o| o.get("startedAt").cloned())
            .unwrap_or_else(|| Value::String(now.clone())),
    );
    s.insert("updatedAt".to_owned(), Value::String(now));
    // an imported conversation (history_import.rs) came with its title
    let imported = old.as_ref().and_then(|o| o.get("imported")).cloned();
    let title = old
        .as_ref()
        .filter(|_| imported.is_some())
        .and_then(|o| o.get("title")?.as_str())
        .map_or_else(|| make_title(&clean), str::to_owned);
    s.insert("title".to_owned(), Value::String(title));
    if let Some(i) = imported {
        s.insert("imported".to_owned(), i);
    }
    s.insert("messages".to_owned(), Value::Array(clean.clone()));
    for (k, v) in history_summary::keep(old.as_ref(), &clean) {
        s.insert(k, v);
    }
    let tags = clean_tags(old.as_ref().and_then(|o| o.get("tags")));
    if !tags.is_empty() {
        s.insert(
            "tags".to_owned(),
            Value::Array(tags.into_iter().map(Value::String).collect()),
        );
    }
    let text = serde_json::to_string_pretty(&Value::Object(s)).unwrap_or_else(|_| "{}".to_owned());
    fs::write(session_file(data_dir, id), text).is_ok()
}

/// A conversation brought from elsewhere, with its own dates (history_import.rs).
pub fn store_imported(data_dir: &Path, id: &str, session: &Value) -> bool {
    if !valid_id(id) || fs::create_dir_all(sessions_dir(data_dir)).is_err() {
        return false;
    }
    serde_json::to_string_pretty(session)
        .is_ok_and(|t| fs::write(session_file(data_dir, id), t).is_ok())
}

pub fn write_tags(data_dir: &Path, id: &str, tags: Option<&Value>) -> Option<Vec<String>> {
    let mut s = read_session(data_dir, id)?;
    let clean = clean_tags(tags);
    if let Some(obj) = s.as_object_mut() {
        if clean.is_empty() {
            obj.remove("tags");
        } else {
            obj.insert(
                "tags".to_owned(),
                Value::Array(clean.iter().cloned().map(Value::String).collect()),
            );
        }
    }
    let text = serde_json::to_string_pretty(&s).ok()?;
    fs::write(session_file(data_dir, id), text).ok()?;
    Some(clean)
}

pub fn delete_session(data_dir: &Path, id: &str) {
    if valid_id(id) {
        let _ = fs::remove_file(session_file(data_dir, id));
    }
}

pub fn store_summary(data_dir: &Path, id: &str, data: &Value) -> bool {
    if !valid_id(id) {
        return false;
    }
    let path = session_file(data_dir, id);
    let Ok(text) = fs::read_to_string(&path) else {
        return false;
    };
    let Ok(mut s) = serde_json::from_str::<Value>(&text) else {
        return false;
    };
    if let (Some(target), Some(source)) = (s.as_object_mut(), data.as_object()) {
        for (k, v) in source {
            target.insert(k.clone(), v.clone());
        }
    }
    let Ok(out) = serde_json::to_string_pretty(&s) else {
        return false;
    };
    fs::write(path, out).is_ok()
}

pub fn log_assistant_turn(
    data_dir: &Path,
    id: &str,
    question: &str,
    answer: &str,
    via: &str,
    agent: &str,
    cites: &Value,
) {
    if !valid_id(id) || question.is_empty() || answer.is_empty() {
        return;
    }
    let old = read_session(data_dir, id);
    let at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let mut messages = old
        .as_ref()
        .and_then(|o| o.get("messages"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    messages.push(json!({ "role": "user", "text": question, "at": at }));
    messages.push(json!({
        "role": "assistant", "text": answer, "at": at, "via": via, "agent": agent, "cites": cites,
    }));
    write_session(data_dir, id, &Value::Array(messages));
}

pub fn sessions_dir(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("sessions")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_follows_the_files() {
        let d = tempfile::tempdir().unwrap();
        let say = |t: &str| json!([{ "role": "user", "text": t }]);
        assert!(write_session(d.path(), "abcde", &say("un")));
        assert_eq!(list_sessions(d.path())[0]["title"], "un");
        assert!(write_session(d.path(), "abcde", &say("un et deux")));
        write_tags(d.path(), "abcde", Some(&json!(["T"])));
        let l = list_sessions(d.path());
        assert_eq!(
            (&l[0]["title"], &l[0]["tags"]),
            (&json!("un et deux"), &json!(["T"]))
        );
        delete_session(d.path(), "abcde");
        assert_eq!(list_sessions(d.path()), json!([]));
    }

    #[test]
    fn keeps_the_files_an_answer_made() {
        let docs = json!(["a.html", "../b.md", 3, "c.exe"]);
        let m = clean_messages(&[
            json!({ "role": "user", "text": "x", "docs": docs }),
            json!({ "role": "assistant", "text": "y", "docs": docs }),
        ]);
        assert!(m[0].get("docs").is_none());
        let kept = m[1]["docs"].as_array().unwrap();
        assert_eq!(kept[0], "a.html");
        assert!(kept
            .iter()
            .all(|d| !d.as_str().unwrap().contains(['/', '\\'])));
        assert!(!kept.contains(&json!("c.exe")));
    }
}
