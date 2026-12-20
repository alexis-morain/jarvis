use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::js::{number, string, truncate_chars};

pub const PRESETS: [(&str, &str, &str); 5] = [
    ("claude", "Claude Code", "claude"),
    ("codex", "Codex", "codex"),
    ("opencode", "OpenCode", "opencode"),
    ("antigravity", "Antigravity", "agy"),
    ("vibe", "Vibe CLI", "vibe"),
];
const MAX_HARNESSES: usize = 12;
const MAX_FOLDERS: usize = 50;
const MAX_SESSIONS: usize = 200;
const STATES: [&str; 3] = ["done", "error", "idle"];

static SEQ: AtomicU64 = AtomicU64::new(0);

pub fn new_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let mut h = Sha256::new();
    h.update(nanos.to_le_bytes());
    h.update(seq.to_le_bytes());
    let digest = h.finalize();
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    hex[..12].to_owned()
}

fn has_control(s: &str) -> bool {
    s.chars().any(|c| c.is_control())
}

pub fn base_name(p: &str) -> String {
    let trimmed = p.trim_end_matches(['/', '\\']);
    let last = trimmed.rsplit(['/', '\\']).next().unwrap_or("");
    if last.is_empty() && !p.is_empty() {
        p.to_owned()
    } else {
        last.to_owned()
    }
}

pub fn clean_command(raw: &str) -> String {
    let s: String = raw.trim().chars().take(200).collect();
    if s.is_empty() || has_control(&s) {
        return String::new();
    }
    if s.chars().any(|c| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '\''
                    | '`'
                    | '|'
                    | '<'
                    | '>'
                    | '&'
                    | ';'
                    | '$'
                    | '('
                    | ')'
                    | '{'
                    | '}'
                    | '['
                    | ']'
                    | '!'
            )
    }) {
        return String::new();
    }
    s
}

pub fn clean_args(args: Option<&Value>) -> Option<Vec<String>> {
    let list = args?.as_array()?;
    let mut out = Vec::new();
    for a in list.iter().take(8) {
        let s: String = string(Some(a)).chars().take(300).collect();
        if s.is_empty() || has_control(&s) {
            return None;
        }
        out.push(s);
    }
    Some(out)
}

pub fn normalize_harnesses(raw: Option<&Value>) -> Vec<Value> {
    let mut out: Vec<Map<String, Value>> = Vec::new();
    for h in raw
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_HARNESSES)
    {
        let Some(obj) = h.as_object() else {
            continue;
        };
        let command = clean_command(&string(obj.get("command")));
        if command.is_empty() {
            continue;
        }
        if out
            .iter()
            .any(|x| string(x.get("command")).to_lowercase() == command.to_lowercase())
        {
            continue;
        }
        let args = clean_args(obj.get("args")).unwrap_or_default();
        let id = {
            let raw_id = string(obj.get("id"));
            let ok = !raw_id.is_empty()
                && raw_id.len() <= 40
                && raw_id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-');
            if ok && !out.iter().any(|x| string(x.get("id")) == raw_id) {
                raw_id
            } else {
                new_id()
            }
        };
        let name = {
            let n = truncate_chars(string(obj.get("name")).trim(), 60);
            if n.is_empty() {
                base_name(&command)
            } else {
                n
            }
        };
        let mut entry = Map::new();
        entry.insert("id".to_owned(), Value::String(id));
        entry.insert("name".to_owned(), Value::String(name));
        entry.insert("command".to_owned(), Value::String(command));
        entry.insert(
            "args".to_owned(),
            Value::Array(args.into_iter().map(Value::String).collect()),
        );
        out.push(entry);
    }
    out.into_iter().map(Value::Object).collect()
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

pub fn normalize_folders(raw: Option<&Value>) -> Vec<Value> {
    let mut out: Vec<Map<String, Value>> = Vec::new();
    for f in raw
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_FOLDERS)
    {
        let Some(obj) = f.as_object() else {
            continue;
        };
        let p = truncate_chars(string(obj.get("path")).trim(), 500);
        if p.is_empty() || has_control(&p) || p.contains('"') {
            continue;
        }
        if out
            .iter()
            .any(|x| string(x.get("path")).to_lowercase() == p.to_lowercase())
        {
            continue;
        }
        let id = {
            let raw_id = string(obj.get("id"));
            if valid_id(&raw_id) && !out.iter().any(|x| string(x.get("id")) == raw_id) {
                raw_id
            } else {
                new_id()
            }
        };
        let name = {
            let n = truncate_chars(string(obj.get("name")).trim(), 120);
            if n.is_empty() {
                base_name(&p)
            } else {
                n
            }
        };
        let added_at = {
            let n = number(obj.get("addedAt"));
            if n > 0.0 {
                n.floor() as i64
            } else {
                now_ms()
            }
        };
        let mut entry = Map::new();
        entry.insert("id".to_owned(), Value::String(id));
        entry.insert("path".to_owned(), Value::String(p));
        entry.insert("name".to_owned(), Value::String(name));
        entry.insert(
            "harnessId".to_owned(),
            Value::String(truncate_chars(&string(obj.get("harnessId")), 40)),
        );
        entry.insert("addedAt".to_owned(), json!(added_at));
        out.push(entry);
    }
    out.into_iter().map(Value::Object).collect()
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn normalize_sessions(raw: Option<&Value>) -> Vec<Value> {
    let mut out: Vec<Map<String, Value>> = Vec::new();
    let mut ids = std::collections::HashSet::new();
    for f in raw.and_then(Value::as_array).into_iter().flatten() {
        if out.len() >= MAX_SESSIONS {
            break;
        }
        let Some(obj) = f.as_object() else {
            continue;
        };
        let p = truncate_chars(string(obj.get("path")).trim(), 500);
        if p.is_empty() || has_control(&p) || p.contains('"') {
            continue;
        }
        let id = {
            let raw_id = string(obj.get("id"));
            if valid_id(&raw_id) && !ids.contains(&raw_id) {
                raw_id
            } else {
                new_id()
            }
        };
        ids.insert(id.clone());
        let created = {
            let c = number(obj.get("createdAt"));
            if c > 0.0 {
                c.floor() as i64
            } else {
                let a = number(obj.get("addedAt"));
                if a > 0.0 {
                    a.floor() as i64
                } else {
                    now_ms()
                }
            }
        };
        let updated = {
            let u = number(obj.get("updatedAt"));
            if u > 0.0 {
                u.floor() as i64
            } else {
                created
            }
        };
        let title = truncate_chars(
            &string(obj.get("title"))
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            120,
        );
        let model = string(obj.get("model"));
        let model_ok = {
            let chars: Vec<char> = model.chars().collect();
            !chars.is_empty()
                && chars.len() <= 120
                && chars[0].is_ascii_alphanumeric()
                && chars[1..].iter().all(|c| {
                    c.is_ascii_alphanumeric()
                        || matches!(c, '_' | '.' | ':' | '/' | '@' | '[' | ']' | '-')
                })
        };
        let sid = string(obj.get("sid"));
        let sid_ok = {
            let chars: Vec<char> = sid.chars().collect();
            chars.len() >= 8
                && chars.len() <= 100
                && chars[0].is_ascii_alphanumeric()
                && chars[1..]
                    .iter()
                    .all(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        };
        let state_raw = string(obj.get("state"));
        let state = match state_raw.as_str() {
            "waiting" => "done",
            s if STATES.contains(&s) => s,
            _ => "idle",
        };
        let mut entry = Map::new();
        entry.insert("id".to_owned(), Value::String(id));
        entry.insert("path".to_owned(), Value::String(p));
        entry.insert("title".to_owned(), Value::String(title));
        entry.insert(
            "harnessId".to_owned(),
            Value::String(truncate_chars(&string(obj.get("harnessId")), 40)),
        );
        entry.insert(
            "agentId".to_owned(),
            Value::String(truncate_chars(
                &{
                    let s = string(obj.get("agentId"));
                    if s.is_empty() {
                        "jarvis".to_owned()
                    } else {
                        s
                    }
                },
                60,
            )),
        );
        entry.insert(
            "model".to_owned(),
            Value::String(if model_ok { model } else { String::new() }),
        );
        entry.insert(
            "sid".to_owned(),
            Value::String(if sid_ok { sid } else { String::new() }),
        );
        entry.insert("state".to_owned(), Value::String(state.to_owned()));
        entry.insert("createdAt".to_owned(), json!(created));
        entry.insert("updatedAt".to_owned(), json!(updated));
        out.push(entry);
    }
    out.into_iter().map(Value::Object).collect()
}

pub fn settings(s: &Value) -> Value {
    let st = if s.is_object() { s } else { &Value::Null };
    let own = normalize_harnesses(st.get("codeHarnesses"));
    let harnesses = if own.is_empty() {
        let presets: Vec<Value> = PRESETS
            .iter()
            .map(|(id, name, command)| json!({ "id": id, "name": name, "command": command, "args": [] }))
            .collect();
        normalize_harnesses(Some(&Value::Array(presets)))
    } else {
        own
    };
    let folders = normalize_folders(st.get("codeFolders"));
    let sessions_raw = match st.get("codeSessions") {
        Some(v) if v.is_array() => v.clone(),
        _ => Value::Array(folders.clone()),
    };
    let sessions = normalize_sessions(Some(&sessions_raw));
    let last = string(st.get("codeLastHarness"));
    let last_harness = if harnesses.iter().any(|h| string(h.get("id")) == last) {
        last
    } else {
        harnesses
            .first()
            .map(|h| string(h.get("id")))
            .unwrap_or_default()
    };
    json!({
        "harnesses": harnesses,
        "folders": folders,
        "sessions": sessions,
        "lastHarness": last_harness,
    })
}

/// What the patch gives wins, otherwise what the file kept (server.js appCodeSave).
pub fn save_part(raw: &Value, patch: &Value) -> Map<String, Value> {
    let pick = |key: &str| -> Value {
        patch
            .get(key)
            .cloned()
            .unwrap_or_else(|| raw.get(key).cloned().unwrap_or(Value::Null))
    };
    let harnesses = normalize_harnesses(Some(&pick("codeHarnesses")));
    let folders = normalize_folders(Some(&pick("codeFolders")));
    let sessions = pick("codeSessions");
    let last = match pick("codeLastHarness") {
        Value::String(s) => s,
        _ => String::new(),
    };
    let last_harness = if harnesses.iter().any(|h| string(h.get("id")) == last) {
        last
    } else {
        harnesses
            .first()
            .map(|h| string(h.get("id")))
            .unwrap_or_default()
    };
    let mut out = Map::new();
    out.insert("codeHarnesses".to_owned(), Value::Array(harnesses));
    out.insert("codeFolders".to_owned(), Value::Array(folders));
    if sessions.is_array() {
        out.insert(
            "codeSessions".to_owned(),
            Value::Array(normalize_sessions(Some(&sessions))),
        );
    }
    out.insert("codeLastHarness".to_owned(), Value::String(last_harness));
    out
}
