use serde_json::{json, Map, Value};

use crate::js::string;

const HARNESS: [(&str, &str, Option<&str>); 4] = [
    ("claude-code", "Claude Code", Some("CLAUDE_CONFIG_DIR")),
    ("opencode", "OpenCode", Some("OPENCODE_CONFIG_DIR")),
    ("vibe", "Mistral Vibe", Some("VIBE_HOME")),
    ("antigravity", "Antigravity", None),
];
const MAX_PATH: usize = 500;

pub fn clean_settings(raw: Option<&Value>) -> Value {
    let empty = Map::new();
    let r = match raw {
        Some(Value::Object(o)) => o,
        _ => &empty,
    };
    let dir = match r.get("dir") {
        Some(Value::String(s)) if !s.trim().is_empty() && s.trim().chars().count() <= MAX_PATH => {
            s.trim().to_owned()
        }
        _ => String::new(),
    };
    let hs = r.get("harnesses").and_then(Value::as_object);
    let mut harnesses = Map::new();
    for (id, _, env_var) in HARNESS {
        let Some(e) = hs.and_then(|h| h.get(id)).and_then(Value::as_object) else {
            continue;
        };
        if e.get("redirected") != Some(&Value::Bool(true)) {
            continue;
        }
        let mut out = Map::new();
        out.insert("redirected".to_owned(), Value::Bool(true));
        out.insert(
            "source".to_owned(),
            Value::String(
                e.get("source")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
            ),
        );
        out.insert(
            "envVar".to_owned(),
            Value::String(
                e.get("envVar")
                    .and_then(Value::as_str)
                    .filter(|v| Some(*v) == env_var)
                    .unwrap_or("")
                    .to_owned(),
            ),
        );
        out.insert(
            "envValue".to_owned(),
            Value::String(
                e.get("envValue")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
            ),
        );
        out.insert(
            "archive".to_owned(),
            Value::String(
                e.get("archive")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
            ),
        );
        out.insert(
            "at".to_owned(),
            Value::String(
                e.get("at")
                    .and_then(Value::as_str)
                    .map(|s| s.chars().take(32).collect())
                    .unwrap_or_default(),
            ),
        );
        harnesses.insert(id.to_owned(), Value::Object(out));
    }
    json!({ "dir": dir, "harnesses": harnesses })
}

pub fn clean_settings_from(v: &Value) -> Value {
    let _ = string(Some(v));
    clean_settings(Some(v))
}
