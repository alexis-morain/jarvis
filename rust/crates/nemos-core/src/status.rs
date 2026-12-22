use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::keys::read_keys;
use crate::version::version;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub has_key: bool,
    pub version: &'static str,
    pub provider: String,
    pub ready: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ChatItem {
    provider: String,
    model: String,
    base_url: String,
}

#[derive(Clone, Copy)]
struct Provider {
    key_name: &'static str,
    key_optional: bool,
}

fn provider(id: &str) -> Option<Provider> {
    match id {
        "gemini" => Some(Provider {
            key_name: "GEMINI_API_KEY",
            key_optional: false,
        }),
        "groq" => Some(Provider {
            key_name: "GROQ_API_KEY",
            key_optional: false,
        }),
        "openai" => Some(Provider {
            key_name: "OPENAI_API_KEY",
            key_optional: false,
        }),
        "anthropic" => Some(Provider {
            key_name: "ANTHROPIC_API_KEY",
            key_optional: false,
        }),
        "mistral" => Some(Provider {
            key_name: "MISTRAL_API_KEY",
            key_optional: false,
        }),
        "openrouter" => Some(Provider {
            key_name: "OPENROUTER_API_KEY",
            key_optional: false,
        }),
        "ollama" => Some(Provider {
            key_name: "OLLAMA_API_KEY",
            key_optional: true,
        }),
        "custom" => Some(Provider {
            key_name: "CUSTOM_API_KEY",
            key_optional: true,
        }),
        "claude-sub" => Some(Provider {
            key_name: "",
            key_optional: true,
        }),
        "openai-sub" => Some(Provider {
            key_name: "",
            key_optional: true,
        }),
        _ => None,
    }
}

fn js_string(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(true)) => "true".to_owned(),
        Some(Value::Bool(false)) => String::new(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| match item {
                Value::Null => String::new(),
                other => js_string(Some(other)),
            })
            .collect::<Vec<_>>()
            .join(","),
        Some(Value::Object(_)) => "[object Object]".to_owned(),
    }
}

fn is_model(value: &str) -> bool {
    let chars: Vec<char> = value.chars().collect();
    if !(2..=121).contains(&chars.len()) {
        return false;
    }
    let first = chars[0];
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    chars[1..]
        .iter()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '/' | '@' | '-'))
}

fn clean_url(value: &str) -> String {
    let trimmed = value.trim();
    let lower = trimmed.to_ascii_lowercase();
    let rest = if let Some(rest) = lower.strip_prefix("https://") {
        rest
    } else if let Some(rest) = lower.strip_prefix("http://") {
        rest
    } else {
        return String::new();
    };
    if !trimmed
        .chars()
        .all(|c| !c.is_whitespace() && !matches!(c, '"' | '\'' | '<' | '>'))
    {
        return String::new();
    }
    let rest_len = rest.chars().count();
    if !(3..=(300 - (trimmed.chars().count() - rest_len))).contains(&rest_len) {
        return String::new();
    }
    trimmed.trim_end_matches('/').to_owned()
}

fn needs_url(id: &str) -> bool {
    id == "custom" || id == "ollama"
}

fn normalize_item_chat(raw: &Value) -> Option<ChatItem> {
    let object = raw.as_object()?;
    let provider_id = js_string(object.get("provider"));
    provider(&provider_id)?;
    let model_raw = object.get("model");
    let model = match model_raw {
        Some(Value::String(s)) if is_model(s) => s.clone(),
        _ => String::new(),
    };
    let base_url = if needs_url(&provider_id) {
        clean_url(&js_string(object.get("baseUrl")))
    } else {
        String::new()
    };
    if provider_id == "custom" && base_url.is_empty() {
        return None;
    }
    Some(ChatItem {
        provider: provider_id,
        model,
        base_url,
    })
}

fn normalize_list_chat(list: Option<&Value>) -> Vec<ChatItem> {
    let mut out: Vec<ChatItem> = Vec::new();
    for raw in list.and_then(Value::as_array).into_iter().flatten() {
        let Some(item) = normalize_item_chat(raw) else {
            continue;
        };
        if out.iter().any(|x| x == &item) {
            continue;
        }
        out.push(item);
        if out.len() >= 24 {
            break;
        }
    }
    out
}

fn chat_defaults(id: &str) -> &'static [&'static str] {
    match id {
        "gemini" => &["gemini-flash-latest", "gemini-flash-lite-latest"],
        "groq" => &["openai/gpt-oss-120b", "openai/gpt-oss-20b"],
        "claude-sub" => &["opus", "sonnet"],
        "openai-sub" => &[""],
        _ => &[],
    }
}

fn from_old_entries(entries: Option<&Value>) -> Vec<ChatItem> {
    let mut out: Vec<ChatItem> = Vec::new();
    for entry in entries.and_then(Value::as_array).into_iter().flatten() {
        let Some(e) = entry.as_object() else {
            continue;
        };
        let provider_id = js_string(e.get("provider"));
        let models: Vec<String> = e
            .get("models")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|m| js_string(Some(m)))
            .filter(|m| is_model(m))
            .collect();
        let defaults: Vec<String> = chat_defaults(&provider_id)
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let chosen: Vec<String> = if !models.is_empty() {
            models
        } else if !defaults.is_empty() {
            defaults
        } else {
            vec![String::new()]
        };
        for model in chosen {
            let mut raw = serde_json::Map::new();
            raw.insert("provider".to_owned(), Value::String(provider_id.clone()));
            raw.insert("model".to_owned(), Value::String(model));
            if let Some(base) = e.get("baseUrl") {
                raw.insert("baseUrl".to_owned(), base.clone());
            }
            if let Some(item) = normalize_item_chat(&Value::Object(raw)) {
                if !out.contains(&item) {
                    out.push(item);
                }
                if out.len() >= 24 {
                    return out;
                }
            }
        }
    }
    out
}

fn legacy_chat(settings: &Value) -> Vec<ChatItem> {
    let provider_id = {
        let raw = js_string(settings.get("provider"));
        if provider(&raw).is_some() {
            raw
        } else {
            "gemini".to_owned()
        }
    };
    let models: Vec<String> = match settings.get("model") {
        Some(Value::String(m)) if m != "auto" && is_model(m) => vec![m.clone()],
        _ => Vec::new(),
    };
    let mut entry = serde_json::Map::new();
    entry.insert("provider".to_owned(), Value::String(provider_id));
    entry.insert(
        "models".to_owned(),
        Value::Array(models.into_iter().map(Value::String).collect()),
    );
    if let Some(base) = settings.get("baseUrl") {
        entry.insert("baseUrl".to_owned(), base.clone());
    }
    from_old_entries(Some(&Value::Array(vec![Value::Object(entry)])))
}

fn dialogue_list(settings: &Value) -> Vec<ChatItem> {
    let saved = settings.get("chains").and_then(Value::as_object);
    // "chat" is the conversation list since #625; "dialogue" was its name before, and may stay behind
    for name in ["chat", "dialogue"] {
        if let Some(list) = saved.and_then(|c| c.get(name)) {
            if list.is_array() {
                return normalize_list_chat(Some(list));
            }
        }
    }
    let old = from_old_entries(settings.get("chain"));
    if !old.is_empty() {
        return old;
    }
    legacy_chat(settings)
}

fn custom_key_name(base_url: &str) -> String {
    let trimmed = base_url.trim_end_matches('/');
    let digest = Sha256::digest(trimmed.as_bytes());
    let prefix: String = digest[..5].iter().map(|b| format!("{b:02x}")).collect();
    format!("CUSTOM_API_KEY_{}", prefix.to_uppercase())
}

fn key_for(settings: &Value, item: &ChatItem, keys: &HashMap<String, String>) -> String {
    if item.provider == "chrome" || item.provider == "local" {
        return String::new();
    }
    let Some(p) = provider(&item.provider) else {
        return String::new();
    };
    if item.provider == "custom" {
        let only = settings
            .get("providerUrls")
            .and_then(|v| v.get("custom"))
            .map(|v| clean_url(&js_string(Some(v))))
            .filter(|u| !u.is_empty())
            .or_else(|| {
                if js_string(settings.get("provider")) == "custom" {
                    Some(clean_url(&js_string(settings.get("baseUrl"))))
                } else {
                    None
                }
            })
            .unwrap_or_default();
        let hashed = keys.get(&custom_key_name(&item.base_url));
        if let Some(k) = hashed {
            return k.clone();
        }
        if only.is_empty() || only == item.base_url {
            return keys.get(p.key_name).cloned().unwrap_or_default();
        }
        return String::new();
    }
    keys.get(p.key_name).cloned().unwrap_or_default()
}

fn item_usable(settings: &Value, item: &ChatItem, keys: &HashMap<String, String>) -> bool {
    if item.provider == "gemini" {
        return keys.get("GEMINI_API_KEY").is_some_and(|k| !k.is_empty());
    }
    let p = provider(&item.provider);
    let has_key = !key_for(settings, item, keys).is_empty();
    has_key || p.is_some_and(|p| p.key_optional)
}

fn read_settings_raw(data_dir: &Path) -> Value {
    let path = data_dir.join("reglages.json");
    let Ok(text) = fs::read_to_string(path) else {
        return Value::Object(serde_json::Map::new());
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(v) if v.is_object() => v,
        _ => Value::Object(serde_json::Map::new()),
    }
}

pub fn status(data_dir: &Path) -> Status {
    let keys = read_keys(data_dir);
    let settings = read_settings_raw(data_dir);
    let dialogue = dialogue_list(&settings);
    let head = dialogue.first();
    let provider_id = head
        .map(|i| i.provider.clone())
        .unwrap_or_else(|| "gemini".to_owned());
    let ready = head.is_some_and(|item| item_usable(&settings, item, &keys));
    Status {
        has_key: keys.get("GEMINI_API_KEY").is_some_and(|k| !k.is_empty()),
        version: version(),
        provider: provider_id,
        ready,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_keys(dir: &Path, content: &str) {
        fs::write(dir.join("MES_CLES.txt"), content).unwrap();
    }

    #[test]
    fn empty_data_dir_is_gemini_not_ready() {
        let dir = tempfile::tempdir().unwrap();
        let st = status(dir.path());
        assert!(!st.has_key);
        assert_eq!(st.version, version());
        assert_eq!(st.provider, "gemini");
        assert!(!st.ready);
    }

    #[test]
    fn gemini_key_makes_default_ready() {
        let dir = tempfile::tempdir().unwrap();
        write_keys(dir.path(), "GEMINI_API_KEY=test\n");
        let st = status(dir.path());
        assert!(st.has_key);
        assert!(st.ready);
        assert_eq!(st.provider, "gemini");
    }

    #[test]
    fn legacy_provider_and_key_are_read() {
        let dir = tempfile::tempdir().unwrap();
        write_keys(dir.path(), "GROQ_API_KEY=gsk_test\n");
        fs::write(
            dir.path().join("reglages.json"),
            r#"{"provider":"groq","model":"auto"}"#,
        )
        .unwrap();
        let st = status(dir.path());
        assert!(!st.has_key);
        assert_eq!(st.provider, "groq");
        assert!(st.ready);
    }

    #[test]
    fn saved_dialogue_chain_wins() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("reglages.json"),
            r#"{"provider":"gemini","chains":{"dialogue":[{"provider":"openai","model":"gpt-test"}]}}"#,
        )
        .unwrap();
        let st = status(dir.path());
        assert_eq!(st.provider, "openai");
        assert!(!st.ready);
        write_keys(dir.path(), "OPENAI_API_KEY=sk-test\n");
        assert!(status(dir.path()).ready);
    }

    #[test]
    fn cli_providers_need_no_key() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("reglages.json"),
            r#"{"chains":{"dialogue":[{"provider":"claude-sub","model":"opus"}]}}"#,
        )
        .unwrap();
        let st = status(dir.path());
        assert_eq!(st.provider, "claude-sub");
        assert!(st.ready);
    }

    #[test]
    fn invalid_settings_file_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("reglages.json"), "{bad").unwrap();
        let st = status(dir.path());
        assert_eq!(st.provider, "gemini");
        assert!(!st.ready);
    }
}
