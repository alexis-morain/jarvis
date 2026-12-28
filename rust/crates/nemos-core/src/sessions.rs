use std::fs;
use std::path::Path;

use serde_json::{json, Map, Value};

use crate::history_summary;
use crate::js::{string, truncate_chars};
use crate::regex_once::optional_regex;
use crate::safe_file;

pub fn valid_id(id: &str) -> bool {
    optional_regex(r"^[0-9A-Za-z-]{5,40}$").is_some_and(|re| re.is_match(id))
}

pub fn session_file(data_dir: &Path, id: &str) -> std::path::PathBuf {
    data_dir.join("sessions").join(format!("{id}.json"))
}

fn is_session(v: &Value) -> bool {
    v.get("messages").is_some_and(Value::is_array)
}

/// A damaged conversation is put aside, one that can't be read is left as it is.
fn save(data_dir: &Path, id: &str, s: &Value) -> bool {
    safe_file::write_json(&session_file(data_dir, id), s, is_session)
        .inspect_err(|e| eprintln!("[Nemos] conversation {id} non enregistrée : {e}"))
        .is_ok()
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
    load(&session_file(data_dir, id))
}

/// Read as `save` judges it: what one takes for sound, the other must not take for empty.
fn load(f: &Path) -> Option<Value> {
    safe_file::read_json(f, is_session).ok()?.value()
}

pub fn list_sessions(data_dir: &Path) -> Value {
    let dir = data_dir.join("sessions");
    let Ok(read_dir) = fs::read_dir(dir) else {
        return Value::Array(Vec::new());
    };
    let mut out: Vec<Value> = Vec::new();
    for entry in read_dir.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        // a damaged conversation put aside is not a conversation of the list
        if !name.strip_suffix(".json").is_some_and(valid_id) {
            continue;
        }
        let Some(s) = load(&entry.path()) else {
            continue;
        };
        let messages = s
            .get("messages")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut agents: Vec<String> = Vec::new();
        for m in &messages {
            if let Some(a) = m.get("agent").and_then(Value::as_str) {
                if !a.is_empty()
                    && a != "dialogue"
                    && a != "nemos"
                    && !agents.iter().any(|x| x == a)
                {
                    agents.push(a.to_owned());
                }
            }
        }
        let tags: Vec<Value> = clean_tags(s.get("tags"))
            .into_iter()
            .map(Value::String)
            .collect();
        out.push(json!({
            "id": s.get("id").cloned().unwrap_or(Value::Null),
            "title": s.get("title").cloned().unwrap_or(Value::Null),
            "startedAt": s.get("startedAt").cloned().unwrap_or(Value::Null),
            "updatedAt": s.get("updatedAt").cloned().unwrap_or(Value::Null),
            "count": messages.len(),
            "tags": tags,
            "agents": agents,
        }));
    }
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
            Value::String(truncate_chars(text, 20000)),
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
    s.insert("title".to_owned(), Value::String(make_title(&clean)));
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
    save(data_dir, id, &Value::Object(s))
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
    save(data_dir, id, &s).then_some(clean)
}

pub fn delete_session(data_dir: &Path, id: &str) {
    if valid_id(id) {
        let _ = fs::remove_file(session_file(data_dir, id));
    }
}

/// The damaged copies put aside: they go only when the user deletes the conversation, not when "Refaire" empties it.
pub fn delete_copies(data_dir: &Path, id: &str) {
    if !valid_id(id) {
        return;
    }
    let copy = format!("{id}.abime-");
    for entry in fs::read_dir(sessions_dir(data_dir))
        .into_iter()
        .flatten()
        .flatten()
    {
        if entry.file_name().to_string_lossy().starts_with(&copy) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

pub fn store_summary(data_dir: &Path, id: &str, data: &Value) -> bool {
    let Some(mut s) = read_session(data_dir, id) else {
        return false;
    };
    if let (Some(target), Some(source)) = (s.as_object_mut(), data.as_object()) {
        for (k, v) in source {
            target.insert(k.clone(), v.clone());
        }
    }
    save(data_dir, id, &s)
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
    fn a_damaged_conversation_is_kept_aside() {
        let d = tempfile::tempdir().unwrap();
        let (dir, id) = (d.path(), "2026-12-28-abcde");
        let file = session_file(dir, id);
        let turn = |q| log_assistant_turn(dir, id, q, "r", "", "", &Value::Null);
        turn("une");
        let whole = fs::read_to_string(&file).unwrap();
        let cut = &whole[..whole.len() - 20];
        fs::write(&file, cut).unwrap();
        assert!(write_tags(dir, id, Some(&json!(["a"]))).is_none());
        assert!(!store_summary(dir, id, &json!({ "summary": "x" })));
        assert_eq!(fs::read_to_string(&file).unwrap(), cut);
        turn("deux");
        turn("trois");
        assert_eq!(safe_file::testing::asides(&dir.join("sessions"), id), [cut]);
        let now = read_session(dir, id).unwrap();
        assert_eq!(now["messages"].as_array().unwrap().len(), 4);
        assert_eq!(list_sessions(dir).as_array().unwrap().len(), 1);
        delete_session(dir, id);
        assert_eq!(fs::read_dir(dir.join("sessions")).unwrap().count(), 1);
        delete_copies(dir, id);
        assert_eq!(fs::read_dir(dir.join("sessions")).unwrap().count(), 0);
    }

    #[test]
    fn a_byte_order_mark_loses_nothing() {
        let d = tempfile::tempdir().unwrap();
        let (dir, id) = (d.path(), "2026-12-28-abcde");
        let turn = |q| log_assistant_turn(dir, id, q, "r", "", "", &Value::Null);
        turn("une");
        let file = session_file(dir, id);
        let text = format!("\u{feff}{}", fs::read_to_string(&file).unwrap());
        fs::write(&file, text).unwrap();
        assert_eq!(list_sessions(dir).as_array().unwrap().len(), 1);
        turn("deux");
        let now = read_session(dir, id).unwrap();
        assert_eq!(now["messages"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn a_conversation_that_cannot_be_read_is_not_replaced() {
        let d = tempfile::tempdir().unwrap();
        let id = "2026-12-28-abcde";
        // a folder in its place: there, and unreadable on every system
        fs::create_dir_all(session_file(d.path(), id)).unwrap();
        let m = json!([{ "role": "user", "text": "x" }]);
        assert!(!write_session(d.path(), id, &m));
        assert!(session_file(d.path(), id).is_dir());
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
