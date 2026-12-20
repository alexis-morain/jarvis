use std::collections::HashMap;

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::js::{clean_url, string, truncate_chars, valid_model};
use crate::providers;

pub const USAGES: [&str; 3] = ["dictation", "transcription", "chat"];
pub const APPS: [(&str, &str, bool, bool); 4] = [
    ("dialogue", "Dialogue", false, false),
    ("reunion", "Réunion", false, true),
    ("focus", "Focus", false, false),
    ("assistant", "Assistant", true, false),
];
pub const APP_IDS: [&str; 4] = ["dialogue", "reunion", "focus", "assistant"];
pub const LISTS: [&str; 6] = [
    "dictation",
    "transcription",
    "dialogue",
    "reunion",
    "focus",
    "assistant",
];
pub const MAX_ITEMS: usize = 24;
pub const GEMINI_BASE: &str = "https://generativelanguage.googleapis.com/v1beta";

pub fn is_app(id: &str) -> bool {
    APP_IDS.contains(&id)
}

pub fn kind_of(list: &str) -> &str {
    if is_app(list) {
        "chat"
    } else {
        list
    }
}

pub fn chat_defaults(id: &str) -> &'static [&'static str] {
    match id {
        "gemini" => &["gemini-flash-latest", "gemini-flash-lite-latest"],
        "groq" => &["openai/gpt-oss-120b", "openai/gpt-oss-20b"],
        "claude-sub" => &["opus", "sonnet"],
        "openai-sub" => &[""],
        _ => &[],
    }
}

pub fn stt_defaults(id: &str) -> &'static [&'static str] {
    match id {
        "gemini" => &["gemini-flash-latest", "gemini-flash-lite-latest"],
        "groq" => &["whisper-large-v3-turbo", "whisper-large-v3"],
        "openai" => &["whisper-1"],
        "mistral" => &["voxtral-mini-latest"],
        _ => &[],
    }
}

pub fn engine_name(id: &str) -> (&'static str, &'static str) {
    match id {
        "chrome" => ("Reconnaissance vocale de Chrome", "Chrome"),
        "local" => ("Transcription sur ce PC (whisper.cpp)", "Ce PC"),
        "windows" => ("Reconnaissance vocale de Windows", "Windows"),
        "apple" => ("Reconnaissance vocale de macOS", "macOS"),
        _ => ("", ""),
    }
}

pub fn compatible(usage: &str, provider_id: &str) -> bool {
    let usage = kind_of(usage);
    if usage == "chat" {
        return providers::get(provider_id).is_some();
    }
    if usage == "dictation" && provider_id == "chrome" {
        return true;
    }
    if usage == "dictation" && provider_id == "windows" {
        return cfg!(windows);
    }
    if usage == "dictation" && provider_id == "apple" {
        return cfg!(target_os = "macos");
    }
    providers::get(provider_id).is_some()
        && matches!(
            provider_id,
            "gemini" | "groq" | "openai" | "mistral" | "custom" | "local"
        )
}

fn needs_url(id: &str) -> bool {
    id == "custom" || id == "ollama"
}

pub fn base_of_item(item: &Value) -> String {
    let provider_id = string(item.get("provider"));
    match provider_id.as_str() {
        "gemini" => GEMINI_BASE.to_owned(),
        "local" | "chrome" | "windows" | "apple" => String::new(),
        id if needs_url(id) => {
            let own = string(item.get("baseUrl"));
            if !own.is_empty() {
                own
            } else {
                providers::get(id).map(|p| p.base).unwrap_or("").to_owned()
            }
        }
        id => providers::get(id).map(|p| p.base).unwrap_or("").to_owned(),
    }
}

pub fn host_of(item: &Value) -> String {
    providers::hostname_of(&base_of_item(item))
}

pub fn is_local(item: &Value) -> bool {
    let provider_id = string(item.get("provider"));
    if matches!(
        provider_id.as_str(),
        "local" | "chrome" | "windows" | "ollama"
    ) {
        return true;
    }
    let base = base_of_item(item);
    let lower = base.to_ascii_lowercase();
    lower.starts_with("http://127.0.0.1")
        || lower.starts_with("http://localhost")
        || lower.starts_with("http://[::1]")
}

pub fn name_of(id: &str) -> String {
    if providers::get(id).is_none() {
        let (_, short) = engine_name(id);
        if !short.is_empty() {
            return short.to_owned();
        }
    }
    providers::get(id)
        .map(|p| p.short.to_owned())
        .unwrap_or_default()
}

pub fn label_of(item: &Value) -> String {
    let provider_id = string(item.get("provider"));
    let base_url = string(item.get("baseUrl"));
    let name = if provider_id == "ollama" && !base_url.is_empty() {
        let local = providers::local_name(&base_url);
        if !local.is_empty() {
            local
        } else {
            let host = host_of(item);
            if !host.is_empty() {
                host
            } else {
                provider_id.clone()
            }
        }
    } else {
        let n = name_of(&provider_id);
        if !n.is_empty() {
            n
        } else {
            let host = host_of(item);
            if !host.is_empty() {
                host
            } else {
                provider_id.clone()
            }
        }
    };
    let model = string(item.get("model"));
    if model.is_empty() {
        name
    } else {
        format!("{name} · {model}")
    }
}

pub fn normalize_item(usage: &str, raw: &Value) -> Option<Value> {
    let object = raw.as_object()?;
    let provider_id = string(object.get("provider"));
    if !compatible(usage, &provider_id) {
        return None;
    }
    let engine_only = matches!(
        provider_id.as_str(),
        "chrome" | "local" | "windows" | "apple"
    );
    let model_raw = string(object.get("model"));
    let model = if engine_only {
        String::new()
    } else if valid_model(&model_raw) {
        model_raw
    } else {
        String::new()
    };
    let base_url = if needs_url(&provider_id) {
        clean_url(&string(object.get("baseUrl")))
    } else {
        String::new()
    };
    if provider_id == "custom" && base_url.is_empty() {
        return None;
    }
    let mut out = Map::new();
    out.insert("provider".to_owned(), Value::String(provider_id));
    out.insert("model".to_owned(), Value::String(model));
    if !base_url.is_empty() {
        out.insert("baseUrl".to_owned(), Value::String(base_url));
    }
    Some(Value::Object(out))
}

pub fn item_key(item: &Value) -> String {
    format!(
        "{}:{}",
        string(item.get("provider")),
        string(item.get("model"))
    )
}

pub fn same_item(a: &Value, b: &Value) -> bool {
    item_key(a) == item_key(b) && string(a.get("baseUrl")) == string(b.get("baseUrl"))
}

pub fn normalize_list(usage: &str, list: Option<&Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for raw in list.and_then(Value::as_array).into_iter().flatten() {
        if let Some(item) = normalize_item(usage, raw) {
            if !out.iter().any(|x| same_item(x, &item)) {
                out.push(item);
            }
        }
        if out.len() >= MAX_ITEMS {
            break;
        }
    }
    out
}

pub fn from_old_entries(usage: &str, entries: Option<&Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for entry in entries.and_then(Value::as_array).into_iter().flatten() {
        let Some(e) = entry.as_object() else {
            continue;
        };
        let provider_id = string(e.get("provider"));
        let models: Vec<String> = e
            .get("models")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|m| string(Some(m)))
            .filter(|m| valid_model(m))
            .collect();
        let defaults: &[&str] = if kind_of(usage) == "chat" {
            chat_defaults(&provider_id)
        } else {
            stt_defaults(&provider_id)
        };
        let chosen: Vec<String> = if !models.is_empty() {
            models
        } else if !defaults.is_empty() {
            defaults.iter().map(|s| (*s).to_owned()).collect()
        } else {
            vec![String::new()]
        };
        for model in chosen {
            let mut raw = Map::new();
            raw.insert("provider".to_owned(), Value::String(provider_id.clone()));
            raw.insert("model".to_owned(), Value::String(model));
            if let Some(base) = e.get("baseUrl") {
                raw.insert("baseUrl".to_owned(), base.clone());
            }
            if let Some(item) = normalize_item(usage, &Value::Object(raw)) {
                if !out.iter().any(|x| same_item(x, &item)) {
                    out.push(item);
                }
                if out.len() >= MAX_ITEMS {
                    return normalize_list(usage, Some(&Value::Array(out)));
                }
            }
        }
    }
    normalize_list(usage, Some(&Value::Array(out)))
}

fn legacy_chat(settings: &Value) -> Vec<Value> {
    let provider_id = {
        let raw = string(settings.get("provider"));
        if providers::get(&raw).is_some() {
            raw
        } else {
            "gemini".to_owned()
        }
    };
    let model = string(settings.get("model"));
    let models = if !model.is_empty() && model != "auto" && valid_model(&model) {
        vec![Value::String(model)]
    } else {
        Vec::new()
    };
    let mut entry = Map::new();
    entry.insert("provider".to_owned(), Value::String(provider_id));
    if let Some(base) = settings.get("baseUrl") {
        entry.insert("baseUrl".to_owned(), base.clone());
    }
    entry.insert("models".to_owned(), Value::Array(models));
    from_old_entries("chat", Some(&Value::Array(vec![Value::Object(entry)])))
}

fn named_provider(url: &str) -> &'static str {
    let u = clean_url(url);
    for id in ["groq", "openai", "mistral"] {
        if providers::get(id).map(|p| p.base) == Some(u.as_str()) {
            return id;
        }
    }
    ""
}

fn legacy_transcription(settings: &Value) -> Vec<Value> {
    let engine = string(settings.get("transcriptionEngine"));
    if engine == "local" {
        return vec![json!({ "provider": "local", "model": "" })];
    }
    if engine == "openai" {
        let base = string(settings.get("transcriptionBaseUrl"));
        let named = named_provider(&base);
        let model = string(settings.get("transcriptionModel"));
        let models = if valid_model(&model) {
            vec![Value::String(model)]
        } else {
            Vec::new()
        };
        let mut entry = Map::new();
        entry.insert(
            "provider".to_owned(),
            Value::String(if named.is_empty() { "custom" } else { named }.to_owned()),
        );
        if !named.is_empty() {
            entry.insert("baseUrl".to_owned(), Value::String(String::new()));
        } else {
            entry.insert("baseUrl".to_owned(), Value::String(base));
        }
        entry.insert("models".to_owned(), Value::Array(models));
        return from_old_entries(
            "transcription",
            Some(&Value::Array(vec![Value::Object(entry)])),
        );
    }
    let mut entry = Map::new();
    entry.insert("provider".to_owned(), Value::String("gemini".to_owned()));
    entry.insert("models".to_owned(), Value::Array(Vec::new()));
    from_old_entries(
        "transcription",
        Some(&Value::Array(vec![Value::Object(entry)])),
    )
}

fn legacy_dictation(settings: &Value) -> Vec<Value> {
    let engine = string(settings.get("dictationEngine"));
    if engine == "local" {
        return vec![json!({ "provider": "local", "model": "" })];
    }
    if engine == "windows" || engine == "apple" {
        return vec![
            json!({ "provider": engine, "model": "" }),
            json!({ "provider": "chrome", "model": "" }),
        ];
    }
    if engine == "openai" {
        let base = string(settings.get("dictationBaseUrl"));
        let named = named_provider(&base);
        let raw_model = string(settings.get("dictationModel"));
        let model = if valid_model(&raw_model) {
            raw_model
        } else {
            stt_defaults(named)
                .first()
                .copied()
                .unwrap_or("")
                .to_owned()
        };
        let mut item = Map::new();
        item.insert(
            "provider".to_owned(),
            Value::String(if named.is_empty() { "custom" } else { named }.to_owned()),
        );
        item.insert("model".to_owned(), Value::String(model));
        if named.is_empty() {
            item.insert("baseUrl".to_owned(), Value::String(base));
        }
        let list = normalize_list("dictation", Some(&Value::Array(vec![Value::Object(item)])));
        if !list.is_empty() {
            return list;
        }
    }
    // Keep the live recognizer at the head; Windows and macOS supply their own native one.
    let native = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "apple"
    } else {
        "chrome"
    };
    let mut out = vec![json!({ "provider": native, "model": "" })];
    if native != "chrome" {
        out.push(json!({ "provider": "chrome", "model": "" }));
    }
    out.push(json!({ "provider": "gemini", "model": "gemini-flash-latest" }));
    out
}

pub fn migrate(usage: &str, settings: &Value) -> Vec<Value> {
    if usage == "chat" {
        let old = from_old_entries("chat", settings.get("chain"));
        if !old.is_empty() {
            old
        } else {
            legacy_chat(settings)
        }
    } else if usage == "transcription" {
        let old = from_old_entries("transcription", settings.get("transcriptionChain"));
        if !old.is_empty() {
            old
        } else {
            legacy_transcription(settings)
        }
    } else {
        legacy_dictation(settings)
    }
}

/// Moves one model of the list to the head ("Refaire avec…", #514); an unknown model changes nothing.
pub fn pinned_first(list: Vec<Value>, item: Option<&Value>) -> Vec<Value> {
    let Some(item) = item else {
        return list;
    };
    let provider_id = string(item.get("provider"));
    if provider_id.is_empty() {
        return list;
    }
    let model = string(item.get("model"));
    let found = list
        .iter()
        .position(|i| string(i.get("provider")) == provider_id && string(i.get("model")) == model);
    let Some(index) = found else {
        return list;
    };
    let head = list[index].clone();
    let mut out = vec![head];
    out.extend(
        list.into_iter()
            .enumerate()
            .filter(|(i, _)| *i != index)
            .map(|(_, v)| v),
    );
    out
}

/// Every list of the settings, migrated from old fields when they were never saved.
pub fn lists_of(settings: &Value) -> Value {
    let empty = Map::new();
    let saved = settings
        .get("chains")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let mut out = Map::new();
    for usage in ["dictation", "transcription"] {
        let list = match saved.get(usage) {
            Some(Value::Array(items)) => normalize_list(usage, Some(&Value::Array(items.clone()))),
            _ => migrate(usage, settings),
        };
        out.insert(usage.to_owned(), Value::Array(list));
    }
    let chat = match saved.get("chat") {
        Some(Value::Array(items)) => normalize_list("chat", Some(&Value::Array(items.clone()))),
        _ => migrate("chat", settings),
    };
    let dialogue = match saved.get("dialogue") {
        Some(Value::Array(items)) => normalize_list("dialogue", Some(&Value::Array(items.clone()))),
        _ => chat.clone(),
    };
    for app in APP_IDS {
        let list = match saved.get(app) {
            Some(Value::Array(items)) => normalize_list(app, Some(&Value::Array(items.clone()))),
            _ => {
                if app == "assistant" {
                    pinned_first(chat.clone(), settings.get("assistantModel"))
                } else {
                    chat.clone()
                }
            }
        };
        out.insert(app.to_owned(), Value::Array(list));
    }
    // Dialogue's own saved list may differ from the chat alias.
    out.insert("dialogue".to_owned(), Value::Array(dialogue));
    out.insert(
        "chat".to_owned(),
        out.get("dialogue")
            .cloned()
            .unwrap_or(Value::Array(Vec::new())),
    );
    Value::Object(out)
}

pub fn with_items(list: &[Value], items: &[Value]) -> Vec<Value> {
    let add: Vec<Value> = items
        .iter()
        .filter(|i| !list.iter().any(|x| same_item(x, i)))
        .cloned()
        .collect();
    let at = list
        .iter()
        .position(|x| matches!(string(x.get("provider")).as_str(), "local" | "ollama"));
    let mut out = match at {
        None => {
            let mut v = list.to_vec();
            v.extend(add);
            v
        }
        Some(index) => {
            let mut v = list[..index].to_vec();
            v.extend(add);
            v.extend_from_slice(&list[index..]);
            v
        }
    };
    out.truncate(MAX_ITEMS);
    out
}

pub fn without_provider(lists: &Value, provider_id: &str) -> Value {
    let mut out = Map::new();
    for usage in LISTS {
        let list = lists
            .get(usage)
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter(|i| string(i.get("provider")) != provider_id)
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        out.insert(usage.to_owned(), Value::Array(list));
    }
    Value::Object(out)
}

pub fn without_instance(
    lists: &Value,
    provider_id: &str,
    base_url: &str,
    default_url: &str,
) -> Value {
    let mut out = Map::new();
    for usage in LISTS {
        let list = lists
            .get(usage)
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter(|i| {
                        let at = {
                            let own = string(i.get("baseUrl"));
                            if own.is_empty() {
                                default_url.to_owned()
                            } else {
                                own
                            }
                        };
                        !(string(i.get("provider")) == provider_id && at == base_url)
                    })
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        out.insert(usage.to_owned(), Value::Array(list));
    }
    Value::Object(out)
}

pub fn with_head(list: &[Value], item: &Value) -> Vec<Value> {
    let mut out = vec![item.clone()];
    out.extend(list.iter().filter(|x| !same_item(x, item)).cloned());
    out.truncate(MAX_ITEMS);
    out
}

pub fn to_old_chain(list: &[Value]) -> Value {
    let mut out: Vec<Map<String, Value>> = Vec::new();
    for item in list {
        let provider_id = string(item.get("provider"));
        let base = string(item.get("baseUrl"));
        let model = string(item.get("model"));
        // Only the previous entry is merged, like chain.js (a repeated provider starts a new group).
        let same = out.last().is_some_and(|last| {
            string(last.get("provider")) == provider_id && string(last.get("baseUrl")) == base
        });
        if same {
            if let Some(last) = out.last_mut() {
                if !model.is_empty() {
                    if let Some(models) = last.get_mut("models").and_then(Value::as_array_mut) {
                        models.push(Value::String(model));
                    }
                }
            }
            continue;
        }
        let mut entry = Map::new();
        entry.insert("provider".to_owned(), Value::String(provider_id));
        entry.insert("baseUrl".to_owned(), Value::String(base));
        entry.insert(
            "models".to_owned(),
            Value::Array(if model.is_empty() {
                Vec::new()
            } else {
                vec![Value::String(model)]
            }),
        );
        entry.insert("cap".to_owned(), json!(0));
        entry.insert("used".to_owned(), json!(0));
        out.push(entry);
    }
    Value::Array(out.into_iter().map(Value::Object).collect())
}

pub fn engine_of(item: Option<&Value>) -> Value {
    let Some(item) = item else {
        return json!({ "engine": "", "baseUrl": "", "model": "" });
    };
    let provider_id = string(item.get("provider"));
    let model = string(item.get("model"));
    if matches!(
        provider_id.as_str(),
        "chrome" | "local" | "windows" | "apple" | "gemini"
    ) {
        json!({ "engine": provider_id, "baseUrl": "", "model": model })
    } else {
        json!({ "engine": "openai", "baseUrl": base_of_item(item), "model": model })
    }
}

pub fn custom_key_name(url: &str) -> String {
    let trimmed = url.trim_end_matches('/');
    let digest = Sha256::digest(trimmed.as_bytes());
    let prefix: String = digest[..5].iter().map(|b| format!("{b:02x}")).collect();
    format!("CUSTOM_API_KEY_{}", prefix.to_uppercase())
}

pub fn key_for(
    usage: &str,
    item: &Value,
    keys: &HashMap<String, String>,
    settings: &Value,
) -> String {
    let provider_id = string(item.get("provider"));
    if matches!(
        provider_id.as_str(),
        "chrome" | "local" | "windows" | "apple"
    ) {
        return String::new();
    }
    let Some(p) = providers::get(&provider_id) else {
        return String::new();
    };
    let legacy = if kind_of(usage) == "chat" {
        String::new()
    } else {
        let key_name = if usage == "dictation" {
            "DICTATION_API_KEY"
        } else {
            "TRANSCRIPTION_API_KEY"
        };
        keys.get(key_name).cloned().unwrap_or_default()
    };
    let legacy_url = settings
        .get("legacyUrls")
        .and_then(|v| v.get(usage))
        .map(|v| clean_url(&string(Some(v))))
        .unwrap_or_default();
    if provider_id == "custom" {
        let only = settings
            .get("providerUrls")
            .and_then(|v| v.get("custom"))
            .map(|v| string(Some(v)))
            .unwrap_or_default();
        let base = string(item.get("baseUrl"));
        let legacy_ok = !legacy.is_empty() && (legacy_url.is_empty() || legacy_url == base);
        if legacy_ok {
            return legacy;
        }
        if !p.key_name.is_empty() {
            if let Some(k) = keys.get(&custom_key_name(&base)) {
                return k.clone();
            }
        }
        if only.is_empty() || only == base {
            return keys.get(p.key_name).cloned().unwrap_or_default();
        }
        return String::new();
    }
    if let Some(k) = keys.get(p.key_name) {
        if !k.is_empty() {
            return k.clone();
        }
    }
    if !legacy.is_empty() && !legacy_url.is_empty() && legacy_url == base_of_item(item) {
        return legacy;
    }
    String::new()
}

pub fn key_for_chat_saved(
    item: &Value,
    keys: &HashMap<String, String>,
    settings: &Value,
) -> String {
    key_for("chat", item, keys, settings)
}

pub fn fingerprint(key: &str) -> String {
    if key.is_empty() {
        return String::new();
    }
    let digest = Sha256::digest(key.as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    hex.chars().take(12).collect()
}

pub fn chat_head_defaults(provider_id: &str) -> String {
    chat_defaults(provider_id)
        .first()
        .copied()
        .unwrap_or("")
        .to_owned()
}

pub fn truncate_model_name(name: &str) -> String {
    truncate_chars(name, 200)
}

/// The chat providers that have default models (chain.js CHAT_DEFAULTS).
pub const CHAT_IDS: [&str; 4] = ["gemini", "groq", "claude-sub", "openai-sub"];
/// The services that can transcribe audio (chain.js STT_DEFAULTS).
pub const STT_IDS: [&str; 6] = ["gemini", "groq", "openai", "mistral", "custom", "local"];

fn defaults_map(ids: &[&str], defaults: fn(&str) -> &'static [&'static str]) -> Value {
    let mut out = Map::new();
    for id in ids {
        out.insert((*id).to_owned(), json!(defaults(id)));
    }
    Value::Object(out)
}

/// Today's date, in local time, as the page shows it (server.js `today`).
pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// The older backup-AI form (/api/chain): the chat and transcription lists grouped by provider.
pub fn state(settings: &Value, keys: &HashMap<String, String>) -> Value {
    let mut has_key = Map::new();
    for p in providers::PROVIDERS.iter() {
        let has = !p.key_name.is_empty() && keys.get(p.key_name).is_some_and(|k| !k.is_empty());
        has_key.insert(p.id.to_owned(), json!(has));
    }
    let chains = settings.get("chains").cloned().unwrap_or_else(|| json!({}));
    let list_of = |usage: &str| {
        chains
            .get(usage)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let chat = list_of("chat");
    let transcription = list_of("transcription");
    json!({
        "day": today(),
        "providers": providers::public_list(),
        "transcriptionProviders": STT_IDS,
        "defaults": {
            "chat": defaults_map(&CHAT_IDS, chat_defaults),
            "transcription": defaults_map(&STT_IDS, stt_defaults),
        },
        "hasKey": has_key,
        "hasTranscriptionKey": keys.get("TRANSCRIPTION_API_KEY").is_some_and(|k| !k.is_empty()),
        "chat": to_old_chain(&chat),
        "transcription": to_old_chain(&transcription),
    })
}

fn url_re() -> regex::Regex {
    regex::Regex::new(r#"(?i)^https?://[^\s"'<>]{3,300}$"#).unwrap()
}

fn key_re() -> regex::Regex {
    regex::Regex::new(r"^[\x21-\x7e]{8,400}$").unwrap()
}

/// Saves the keys the page sent; `Some(error)` when one is refused (server.js `saveKeys`).
fn save_keys(data_dir: &std::path::Path, keys: Option<&Value>) -> Option<Value> {
    let mut to_save: Vec<(String, String)> = Vec::new();
    if let Some(map) = keys.and_then(Value::as_object) {
        for (id, raw) in map {
            let key = match raw {
                Value::String(s) => s.trim().to_owned(),
                Value::Null => String::new(),
                other => other.to_string().trim().to_owned(),
            };
            if key.is_empty() {
                continue;
            }
            let name = if id == "transcription" {
                "TRANSCRIPTION_API_KEY".to_owned()
            } else {
                match providers::get(id) {
                    Some(p) if !p.key_name.is_empty() => p.key_name.to_owned(),
                    _ => return Some(json!({ "error": "Fournisseur inconnu." })),
                }
            };
            if !key_re().is_match(&key) {
                return Some(
                    json!({ "error": "Cette clé ne ressemble pas à une clé d'API (copie-la en entier, sans espace)." }),
                );
            }
            to_save.push((name, key));
        }
    }
    for (name, key) in to_save {
        crate::keys::save_key(data_dir, &name, &key);
    }
    None
}

/// Saves the chat and transcription lists and the keys (/api/chain PUT, server.js `saveChain`).
pub fn save(data_dir: &std::path::Path, body: &Value) -> Value {
    let mut chains = Map::new();
    for kind in ["chat", "transcription"] {
        let Some(value) = body.get(kind) else {
            continue;
        };
        if value.as_array().is_some_and(|a| {
            a.iter().any(|e| {
                e.get("provider").and_then(Value::as_str) == Some("custom")
                    && !url_re().is_match(e.get("baseUrl").and_then(Value::as_str).unwrap_or(""))
            })
        }) {
            return json!({ "error": "Indique l'adresse du service (elle commence par http:// ou https://, souvent terminée par /v1)." });
        }
        let list = from_old_entries(kind, Some(value));
        if list.is_empty() {
            return json!({ "error": "Garde au moins une IA dans la liste." });
        }
        chains.insert(kind.to_owned(), Value::Array(list));
    }
    if let Some(err) = save_keys(data_dir, body.get("keys")) {
        return err;
    }
    crate::settings::save_settings(data_dir, &json!({ "chains": Value::Object(chains) }));
    let st = crate::settings::read_settings(data_dir);
    let keys = crate::keys::read_keys(data_dir);
    let mut out = Map::new();
    out.insert("ok".to_owned(), json!(true));
    if let Value::Object(s) = state(&st, &keys) {
        for (k, v) in s {
            out.insert(k, v);
        }
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_the_old_chain_like_the_page() {
        let list = vec![
            json!({ "provider": "groq", "model": "a" }),
            json!({ "provider": "groq", "model": "b" }),
            json!({ "provider": "gemini", "model": "c" }),
            json!({ "provider": "groq", "model": "d" }),
        ];
        let old = to_old_chain(&list);
        assert_eq!(old.as_array().unwrap().len(), 3);
        assert_eq!(old[0]["models"], json!(["a", "b"]));
        assert_eq!(old[2]["models"], json!(["d"]));
        assert_eq!(old[0]["cap"], 0);
    }

    #[test]
    fn saves_and_refuses_a_chain() {
        let d = std::env::temp_dir().join(format!("jarvis-chain-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert!(save(&d, &json!({ "chat": [] })).get("error").is_some());
        assert!(save(
            &d,
            &json!({ "transcription": [{ "provider": "custom", "baseUrl": "nope" }] })
        )
        .get("error")
        .is_some());
        assert_eq!(
            save(&d, &json!({ "keys": { "nope": "abcdefgh" } }))["error"],
            "Fournisseur inconnu."
        );
        assert!(save(&d, &json!({ "keys": { "groq": "abc" } }))
            .get("error")
            .is_some());
        let r = save(
            &d,
            &json!({ "chat": [{ "provider": "groq", "model": "m" }] }),
        );
        assert_eq!(r["ok"], true);
        assert_eq!(r["hasKey"]["groq"], false);
        let r = save(&d, &json!({ "keys": { "groq": "abcdefgh12345" } }));
        assert_eq!(r["hasKey"]["groq"], true);
        assert_eq!(r["chat"][0]["provider"], "groq");
        assert_eq!(
            r["defaults"]["transcription"]["groq"],
            json!(["whisper-large-v3-turbo", "whisper-large-v3"])
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
