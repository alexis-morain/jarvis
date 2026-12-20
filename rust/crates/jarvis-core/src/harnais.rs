// The harness folder (#372, #518): where Claude Code, OpenCode, Vibe and Antigravity keep their
// files, and how Jarvis points them at one folder. Port of the read side of harnais-store.js: the
// state the settings screen shows and the environment each harness is started with. The redirect,
// the restore and the migration (copy, verify, junctions) are not ported: they are named in the README.

use std::collections::HashMap;
use std::path::Path;

use serde_json::{json, Map, Value};

use crate::js::string;

/// The harnesses Jarvis knows how to point at one folder (harnais-store.js `HARNESS`).
pub const HARNESS: [(&str, &str, Option<&str>); 4] = [
    ("claude-code", "Claude Code", Some("CLAUDE_CONFIG_DIR")),
    ("opencode", "OpenCode", Some("OPENCODE_CONFIG_DIR")),
    ("vibe", "Mistral Vibe", Some("VIBE_HOME")),
    ("antigravity", "Antigravity", None),
];

const MAX_PATH: usize = 500;

/// What the settings keep (harnais-store.js `cleanSettings`).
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

fn home_of(env: &HashMap<String, String>) -> String {
    env.get("HOME")
        .or_else(|| env.get("USERPROFILE"))
        .cloned()
        .unwrap_or_default()
}

fn join(a: &str, b: &str) -> String {
    Path::new(a).join(b).to_string_lossy().to_string()
}

/// The harness's own folder, before any redirection (harnais-store.js `defaultDirOf`).
pub fn default_dir_of(id: &str, env: &HashMap<String, String>) -> String {
    let home = home_of(env);
    match id {
        "claude-code" => env
            .get("CLAUDE_CONFIG_DIR")
            .cloned()
            .unwrap_or_else(|| join(&home, ".claude")),
        "opencode" => env.get("OPENCODE_CONFIG_DIR").cloned().unwrap_or_else(|| {
            let base = env
                .get("XDG_CONFIG_HOME")
                .cloned()
                .unwrap_or_else(|| join(&home, ".config"));
            join(&base, "opencode")
        }),
        "vibe" => env
            .get("VIBE_HOME")
            .cloned()
            .unwrap_or_else(|| join(&home, ".vibe")),
        "antigravity" => {
            if cfg!(windows) {
                let app_data = env
                    .get("APPDATA")
                    .cloned()
                    .unwrap_or_else(|| join(&join(&home, "AppData"), "Roaming"));
                join(&app_data, "Antigravity IDE")
            } else {
                join(&join(&home, ".gemini"), "antigravity-ide")
            }
        }
        _ => String::new(),
    }
}

fn exists_dir(f: &str) -> bool {
    std::fs::metadata(f).map(|m| m.is_dir()).unwrap_or(false)
}

fn is_link(f: &str) -> bool {
    std::fs::symlink_metadata(f)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

fn record(settings: &Value, id: &str) -> Option<Value> {
    clean_settings(Some(settings))
        .get("harnesses")
        .and_then(|h| h.get(id))
        .cloned()
}

/// The folder the harnesses are pointed at, or the Jarvis folder by default.
pub fn effective_dir(data_dir: &Path, settings: &Value) -> String {
    let dir = string(clean_settings(Some(settings)).get("dir"));
    if !dir.is_empty() {
        dir
    } else {
        data_dir.join("harnais").to_string_lossy().to_string()
    }
}

/// What the harness settings screen shows (harnais-store.js `state`).
pub fn state(data_dir: &Path, settings: &Value, env: &HashMap<String, String>) -> Value {
    let clean = clean_settings(Some(settings));
    let dir = string(clean.get("dir"));
    let effective = effective_dir(data_dir, settings);
    let harnesses: Vec<Value> = HARNESS
        .iter()
        .map(|(id, label, env_var)| {
            let r = record(settings, id);
            let origin = default_dir_of(id, env);
            let redirected = r
                .as_ref()
                .and_then(|r| r.get("redirected"))
                .and_then(Value::as_bool)
                == Some(true);
            let source = if redirected {
                r.as_ref()
                    .map(|r| string(r.get("envValue")))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| origin.clone())
            } else {
                origin.clone()
            };
            json!({
                "id": id,
                "label": label,
                "envVar": env_var.map(|v| json!(v)).unwrap_or(Value::Null),
                "origin": origin,
                "source": source,
                "target": Path::new(&effective).join(id).to_string_lossy(),
                "redirected": redirected,
                "detected": exists_dir(&origin) || redirected,
                "at": r.map(|r| string(r.get("at"))).unwrap_or_default()
            })
        })
        .collect();
    json!({ "dir": dir, "effectiveDir": effective, "harnesses": harnesses })
}

/// The environment one harness is started with (harnais-store.js `envFor`).
pub fn env_for(settings: &Value, id: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Some((_, _, env_var)) = HARNESS.iter().find(|(h, _, _)| *h == id) else {
        return out;
    };
    let Some(env_var) = env_var else {
        return out;
    };
    let Some(r) = record(settings, id) else {
        return out;
    };
    if r.get("redirected").and_then(Value::as_bool) != Some(true) {
        return out;
    }
    // Claude Code also keeps ~/.claude.json next to its folder: a link leads to the same files
    if id == "claude-code" {
        let source = string(r.get("source"));
        let env_value = string(r.get("envValue"));
        if is_link(&source) && same_file(&source, &env_value) {
            return out;
        }
    }
    let value = string(r.get("envValue"));
    if !value.is_empty() {
        out.insert((*env_var).to_owned(), value);
    }
    out
}

fn same_file(a: &str, b: &str) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// Every harness's environment, plus the extra ones (harnais-store.js `envAll`).
pub fn env_all(settings: &Value, extra: HashMap<String, String>) -> HashMap<String, String> {
    let mut out = extra;
    for (id, _, _) in HARNESS {
        for (k, v) in env_for(settings, id) {
            out.insert(k, v);
        }
    }
    out
}

/// The process environment, with the harness variables applied.
pub fn process_env(data_dir: &Path) -> HashMap<String, String> {
    let settings = crate::settings::read_settings(data_dir);
    env_all(&settings, std::env::vars().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_clean_folder() {
        let raw = json!({ "dir": "  ", "harnesses": { "claude-code": { "redirected": true, "envValue": "/tmp/x" } } });
        let c = clean_settings(Some(&raw));
        assert_eq!(string(c.get("dir")), "");
        assert_eq!(
            string(
                c.get("harnesses")
                    .and_then(|h| h.get("claude-code"))
                    .and_then(|e| e.get("envValue"))
            ),
            "/tmp/x"
        );
    }

    #[test]
    fn finds_the_default_folder() {
        let mut env = HashMap::new();
        env.insert("HOME".to_owned(), "/home/moi".to_owned());
        assert!(default_dir_of("claude-code", &env).ends_with(".claude"));
        assert!(default_dir_of("vibe", &env).ends_with(".vibe"));
        assert!(default_dir_of("opencode", &env).ends_with("opencode"));
    }
}
