use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::js::{clean_url, string, truncate_chars, valid_model};
use crate::providers;

pub const USAGES: [&str; 5] = ["dictation", "transcription", "chat", "tts", "live"];
/// The lists kept in reglages.json; `dictation` is computed from `transcription` (#625).
pub const LISTS: [&str; 4] = ["transcription", "chat", "tts", "live"];
/// The apps, for the agents (where they answer). They have no model list of their own anymore (#625):
/// an app list still saved in reglages.json is ignored.
pub const APPS: [(&str, &str, bool, bool); 4] = [
    ("dialogue", "Dialogue", false, false),
    ("reunion", "Réunion", false, true),
    ("focus", "Focus", false, false),
    ("assistant", "Assistant", true, false),
];
pub const APP_IDS: [&str; 4] = ["dialogue", "reunion", "focus", "assistant"];
/// The most accounts of one provider: account n >= 2 uses the key `<NAME>_API_KEY_n`.
pub const MAX_ACCOUNTS: u64 = 9;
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

/// The usual text-to-speech models (#625). The engines themselves are tts.rs's.
pub fn tts_defaults(id: &str) -> &'static [&'static str] {
    match id {
        "gemini" => &["gemini-3.8-flash-tts", "gemini-3.8-flash-lite-tts"],
        "mistral" => &["voxtral-mini-tts-3-0"],
        _ => &[],
    }
}

/// The usual live transcription models (#625). The engines themselves are stt_live.rs's.
pub fn live_defaults(id: &str) -> &'static [&'static str] {
    match id {
        "gemini" => &["gemini-transcribe-live-1"],
        "openai" => &["gpt-live-transcribe"],
        "mistral" => &["voxtral-mini-transcribe-realtime-3"],
        _ => &[],
    }
}

/// The usual models of a provider for a usage.
pub fn defaults_for(usage: &str, id: &str) -> &'static [&'static str] {
    match kind_of(usage) {
        "chat" => chat_defaults(id),
        "tts" => tts_defaults(id),
        "live" => live_defaults(id),
        _ => stt_defaults(id),
    }
}

/// The speech engine of this system, for the dictation; Linux has none.
pub fn system_dictation() -> Option<&'static str> {
    if cfg!(windows) {
        Some("windows")
    } else if cfg!(target_os = "macos") {
        Some("apple")
    } else {
        None
    }
}

/// Providers that need no model name: engines of the computer.
pub fn engine_only(id: &str) -> bool {
    matches!(id, "chrome" | "local" | "windows" | "apple" | "system")
}

pub fn engine_name(id: &str) -> (&'static str, &'static str) {
    match id {
        "chrome" => ("Reconnaissance vocale de Chrome", "Chrome"),
        "system" => ("Voix du système", "Système"),
        "local" => ("Transcription sur ce PC (whisper.cpp)", "Ce PC"),
        "windows" => ("Reconnaissance vocale de Windows", "Windows"),
        "apple" => ("Reconnaissance vocale de macOS", "macOS"),
        _ => ("", ""),
    }
}

/// Chrome's recognizer is never offered again (#625); Windows and macOS only dictate, they do not
/// transcribe a meeting sent in pieces.
pub fn compatible(usage: &str, provider_id: &str) -> bool {
    let usage = kind_of(usage);
    match usage {
        "chat" => providers::get(provider_id).is_some(),
        "tts" => matches!(provider_id, "system" | "gemini" | "mistral" | "custom"),
        "live" => matches!(provider_id, "gemini" | "openai" | "mistral" | "local"),
        _ => {
            if matches!(provider_id, "windows" | "apple") {
                return usage == "dictation" && system_dictation() == Some(provider_id);
            }
            // the whisper.cpp engine of this computer is not one of the providers
            provider_id == "local"
                || (providers::get(provider_id).is_some()
                    && matches!(
                        provider_id,
                        "gemini" | "groq" | "openai" | "mistral" | "custom"
                    ))
        }
    }
}

/// Can this provider have several accounts? Every provider with its own key, but the ones that already
/// have one entry per address ("custom", "ollama").
pub fn has_accounts(provider_id: &str) -> bool {
    providers::get(provider_id)
        .is_some_and(|p| !p.key_name.is_empty() && p.kind != "cli" && !needs_url(provider_id))
}

/// The account of a list item: 1 when absent.
pub fn account_of(item: &Value) -> u64 {
    item.get("account")
        .and_then(Value::as_u64)
        .filter(|n| (2..=MAX_ACCOUNTS).contains(n))
        .unwrap_or(1)
}

/// The key of an account: account 1 keeps `GEMINI_API_KEY`, account n uses `GEMINI_API_KEY_n`.
pub fn account_key_name(key_name: &str, account: u64) -> String {
    if account <= 1 {
        key_name.to_owned()
    } else {
        format!("{key_name}_{account}")
    }
}

/// The accounts of a provider that have a key, in order.
pub fn accounts_of(provider_id: &str, keys: &HashMap<String, String>) -> Vec<u64> {
    let Some(p) = providers::get(provider_id) else {
        return Vec::new();
    };
    if p.key_name.is_empty() {
        return Vec::new();
    }
    let has = |name: &str| keys.get(name).is_some_and(|k| !k.is_empty());
    let mut out = Vec::new();
    if has(p.key_name) {
        out.push(1);
    }
    if has_accounts(provider_id) {
        for n in 2..=MAX_ACCOUNTS {
            if has(&account_key_name(p.key_name, n)) {
                out.push(n);
            }
        }
    }
    out
}

fn needs_url(id: &str) -> bool {
    id == "custom" || id == "ollama"
}

pub fn base_of_item(item: &Value) -> String {
    let provider_id = string(item.get("provider"));
    match provider_id.as_str() {
        "gemini" => GEMINI_BASE.to_owned(),
        id if engine_only(id) => String::new(),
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
    if engine_only(&provider_id) || provider_id == "ollama" {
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
    let engine_only = engine_only(&provider_id);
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
    let account = account_of(raw);
    if account > 1 && has_accounts(string(out.get("provider")).as_str()) {
        out.insert("account".to_owned(), json!(account));
    }
    Some(Value::Object(out))
}

/// The key of a model in etat-modeles.json; each account has its own state ("gemini:m@2").
pub fn item_key(item: &Value) -> String {
    let account = account_of(item);
    let base = format!(
        "{}:{}",
        string(item.get("provider")),
        string(item.get("model"))
    );
    if account > 1 {
        format!("{base}@{account}")
    } else {
        base
    }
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
        let defaults: &[&str] = defaults_for(usage, &provider_id);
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
        return vec![json!({ "provider": engine, "model": "" })];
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
    // The system's recognizer first where there is one; Chrome's is not offered anymore (#625).
    let mut out = Vec::new();
    if let Some(native) = system_dictation() {
        out.push(json!({ "provider": native, "model": "" }));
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
    } else if usage == "tts" {
        vec![json!({ "provider": "system", "model": "" })]
    } else if usage == "live" {
        Vec::new()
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

/// The list with the model chosen for one meeting first (#758). A model that left the list since is ignored.
pub fn chosen_first(mut list: Vec<Value>, chosen: Option<&Value>) -> Vec<Value> {
    if let Some(at) = chosen.and_then(|c| list.iter().position(|i| same_item(i, c))) {
        let item = list.remove(at);
        list.insert(0, item);
    }
    list
}

/// The old dictation list, as saved or as an older Nemos would have made it.
fn old_dictation(settings: &Value) -> Vec<Value> {
    match settings.get("chains").and_then(|c| c.get("dictation")) {
        Some(Value::Array(items)) => items.clone(),
        _ => legacy_dictation(settings),
    }
}

/// "Dicter avec l'outil du système" (#625): saved, or on when the old dictation list began with it.
pub fn dictation_system(settings: &Value) -> bool {
    if let Some(on) = settings.get("dictationSystem").and_then(Value::as_bool) {
        return on;
    }
    old_dictation(settings)
        .first()
        .map(|i| string(i.get("provider")))
        .is_some_and(|p| p == "windows" || p == "apple")
}

/// The dictation list is not chosen anymore: the system's tool then the transcription list, or the
/// transcription list alone.
pub fn dictation_of(system: bool, transcription: &[Value]) -> Vec<Value> {
    let mut out = Vec::new();
    if let Some(native) = system_dictation().filter(|_| system) {
        out.push(json!({ "provider": native, "model": "" }));
    }
    for item in transcription {
        if let Some(i) = normalize_item("dictation", item) {
            if !out.iter().any(|x| same_item(x, &i)) {
                out.push(i);
            }
        }
    }
    out.truncate(MAX_ITEMS);
    out
}

/// The default live list: Gemini when it has a key.
pub fn live_start(has_gemini: bool) -> Vec<Value> {
    if !has_gemini {
        return Vec::new();
    }
    live_defaults("gemini")
        .iter()
        .map(|m| json!({ "provider": "gemini", "model": m }))
        .collect()
}

/// Every list of the settings, migrated from old fields when they were never saved. An app's own
/// list (dialogue, reunion, focus, assistant) is ignored: the apps follow these lists (#625).
pub fn lists_of(settings: &Value, has_gemini: bool) -> Value {
    let empty = Map::new();
    let saved = settings
        .get("chains")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let mut out = Map::new();
    let list_of = |usage: &str, fallback: &dyn Fn() -> Vec<Value>| {
        let mut list = match saved.get(usage) {
            Some(Value::Array(items)) => normalize_list(usage, Some(&Value::Array(items.clone()))),
            _ => fallback(),
        };
        // Gemini heads a list never saved: without its key, it leaves as soon as another model is there (#723)
        let other = |i: &Value| string(i.get("provider")) != "gemini";
        if !has_gemini && list.iter().any(other) {
            list.retain(other);
        }
        list
    };
    let transcription = list_of("transcription", &|| migrate("transcription", settings));
    // the conversation list was kept under "dialogue" before #625
    let chat = list_of("chat", &|| match saved.get("dialogue") {
        Some(Value::Array(items)) => normalize_list("chat", Some(&Value::Array(items.clone()))),
        _ => migrate("chat", settings),
    });
    let tts = list_of("tts", &|| migrate("tts", settings));
    let live = list_of("live", &|| live_start(has_gemini));
    let dictation = dictation_of(dictation_system(settings), &transcription);
    out.insert("dictation".to_owned(), Value::Array(dictation));
    out.insert("transcription".to_owned(), Value::Array(transcription));
    out.insert("chat".to_owned(), Value::Array(chat));
    out.insert("tts".to_owned(), Value::Array(tts));
    out.insert("live".to_owned(), Value::Array(live));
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

/// The lists without the models of one account of a provider (#625).
pub fn without_account(lists: &Value, provider_id: &str, account: u64) -> Value {
    let mut out = Map::new();
    for usage in LISTS {
        let list = lists
            .get(usage)
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter(|i| {
                        !(string(i.get("provider")) == provider_id && account_of(i) == account)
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
    if engine_only(&provider_id) || provider_id == "gemini" {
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
    if engine_only(&provider_id) {
        return String::new();
    }
    let Some(p) = providers::get(&provider_id) else {
        return String::new();
    };
    // account n >= 2 has its own key, and nothing to fall back to: another account's key would be
    // counted against the wrong quota
    let account = account_of(item);
    if account > 1 && has_accounts(&provider_id) {
        return keys
            .get(&account_key_name(p.key_name, account))
            .cloned()
            .unwrap_or_default();
    }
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

fn url_re() -> &'static regex::Regex {
    crate::regex_once::optional_regex(r#"(?i)^https?://[^\s"'<>]{3,300}$"#).unwrap()
}

fn key_re() -> &'static regex::Regex {
    crate::regex_once::optional_regex(r"^[\x21-\x7e]{8,400}$").unwrap()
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
        if let Err(e) = crate::keys::save_key(data_dir, &name, &key) {
            return Some(json!({ "error": e }));
        }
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
    if let Err(e) =
        crate::settings::try_save_settings(data_dir, &json!({ "chains": Value::Object(chains) }))
    {
        return json!({ "error": e });
    }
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

// ---------- the model states (#304, #145) ----------
// Kept in memory and in etat-modeles.json: which model is paused (a limit) or blocked (a refused key,
// an unknown model), and which key reached a paid model.

pub const MINUTE_MS: i64 = 60_000;
pub const OVERLOAD_MS: i64 = 2 * 60_000;
pub const OVERLOAD_MAX_MS: i64 = 30 * 60_000;
pub const CREDIT_MS: i64 = 60 * 60_000;
pub const MAX_WAIT_MS: i64 = 36 * 3_600_000;
pub const PAID_MS: i64 = 7 * 24 * 3_600_000;
const MINUTE_WINDOW_MS: i64 = 30 * 60_000;

fn states_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// "2m59.56s", "7.66s", "1h0m0s", "6ms", an RFC 3339 date, seconds or an HTTP date (retry-after).
pub fn parse_reset(v: &str, now: i64) -> Option<i64> {
    let s = v.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(n) = s.parse::<f64>() {
        return Some(now + (n * 1000.0).round() as i64);
    }
    let re = crate::regex_once::optional_regex(r"(\d+(?:\.\d+)?)(ms|h|m|s)").unwrap();
    let parts: Vec<_> = re.captures_iter(s).collect();
    if !parts.is_empty()
        && parts
            .iter()
            .map(|c| c.get(0).unwrap().as_str())
            .collect::<String>()
            == s
    {
        let mut total = 0.0;
        for c in &parts {
            let n: f64 = c[1].parse().unwrap_or(0.0);
            let unit = match &c[2] {
                "ms" => 1.0,
                "s" => 1000.0,
                "m" => 60_000.0,
                _ => 3_600_000.0,
            };
            total += n * unit;
        }
        return Some(now + total.round() as i64);
    }
    chrono::DateTime::parse_from_rfc3339(s)
        .map(|d| d.timestamp_millis())
        .or_else(|_| chrono::DateTime::parse_from_rfc2822(s).map(|d| d.timestamp_millis()))
        .ok()
}

const REMAINING: [(&str, &str, bool); 6] = [
    (
        "x-ratelimit-remaining-requests",
        "x-ratelimit-reset-requests",
        true,
    ),
    (
        "x-ratelimit-remaining-tokens",
        "x-ratelimit-reset-tokens",
        false,
    ),
    (
        "anthropic-ratelimit-requests-remaining",
        "anthropic-ratelimit-requests-reset",
        false,
    ),
    (
        "anthropic-ratelimit-tokens-remaining",
        "anthropic-ratelimit-tokens-reset",
        false,
    ),
    (
        "anthropic-ratelimit-input-tokens-remaining",
        "anthropic-ratelimit-input-tokens-reset",
        false,
    ),
    (
        "anthropic-ratelimit-output-tokens-remaining",
        "anthropic-ratelimit-output-tokens-reset",
        false,
    ),
];

/// The provider says nothing is left: the kind and the time to pause until.
pub fn exhausted(provider: &str, headers: &Value, now: i64) -> Option<(&'static str, i64)> {
    let obj = headers.as_object()?;
    if obj.is_empty() {
        return None;
    }
    let mut until = 0i64;
    let mut requests = false;
    for (rem, reset, per_day_at_groq) in REMAINING {
        let Some(v) = obj.get(rem).map(|v| crate::js::string(Some(v))) else {
            continue;
        };
        if v.trim() != "0" {
            continue;
        }
        if let Some(t) = obj
            .get(reset)
            .and_then(|v| parse_reset(&crate::js::string(Some(v)), now))
        {
            if t > until {
                until = t;
                requests = per_day_at_groq;
            }
        }
    }
    if until == 0 {
        return None;
    }
    let per_day = provider == "groq" && requests && until - now > MINUTE_WINDOW_MS;
    Some((
        if per_day { "day" } else { "limit" },
        until.min(now + MAX_WAIT_MS),
    ))
}

/// Gemini's daily quotas reset at midnight, Pacific time.
fn next_pacific_midnight(now: i64) -> i64 {
    use chrono::TimeZone;
    let tz = chrono_tz::America::Los_Angeles;
    chrono::DateTime::from_timestamp_millis(now)
        .and_then(|d| d.with_timezone(&tz).date_naive().succ_opt())
        .and_then(|d| {
            tz.from_local_datetime(&d.and_time(chrono::NaiveTime::MIN))
                .earliest()
        })
        .map_or(now + CREDIT_MS, |d| d.timestamp_millis())
}

fn matches(pattern: &str, text: &str) -> bool {
    crate::regex_once::optional_regex(pattern).is_some_and(|re| re.is_match(text))
}

/// Sorts one failure into a kind, with the time to pause until (0: none). `r` is what an attempt
/// returned: { status, headers, body, timedOut, missing }.
pub fn classify(item: &Value, r: &Value, now: i64) -> (&'static str, i64) {
    use crate::js::string;
    let yes = |k: &str| r.get(k).and_then(Value::as_bool).unwrap_or(false);
    if yes("missing") {
        return ("missing", 0);
    }
    let status = r.get("status").and_then(Value::as_i64).unwrap_or(0);
    let provider = string(item.get("provider"));
    let none = Value::Null;
    let body = r.get("body").unwrap_or(&none);
    let err = body.get("error").unwrap_or(body);
    let msg = match err {
        Value::String(s) => s.clone(),
        _ => string(err.get("message")),
    };
    let code = string(err.get("code"));
    let details = err
        .get("details")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let violations: Vec<Value> = details
        .iter()
        .filter(|d| string(d.get("@type")).contains("QuotaFailure"))
        .flat_map(|d| {
            d.get("violations")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        })
        .collect();
    // "your plan does not include this model" (#145), as opposed to a refused key or a used-up quota
    let paid = match (provider.as_str(), status) {
        ("gemini", 429) => {
            matches(r"\blimit: ?0\b", &msg)
                || violations
                    .iter()
                    .any(|v| string(v.get("quotaValue")) == "0")
        }
        ("gemini", 403) => {
            let key_issue = matches(
                r"(?i)API[ _]?key|SERVICE_DISABLED|leaked|has not been used|is disabled",
                &msg,
            ) || details.iter().any(|d| {
                matches(
                    r"API_KEY|SERVICE_DISABLED|CONSUMER|BILLING_DISABLED",
                    &string(d.get("reason")),
                )
            });
            !key_issue && matches("(?i)model", &msg)
        }
        ("groq", 403) => {
            matches("(?i)model_permission|permission_denied", &code)
                || (matches("(?i)model", &msg)
                    && matches("(?i)access|permission|plan|blocked", &msg))
        }
        _ => false,
    };
    if paid {
        return ("paid", 0);
    }
    if status == 401 || status == 403 || (status == 400 && matches("(?i)API key", &msg)) {
        return ("key", 0);
    }
    if status == 404 {
        return ("model", 0);
    }
    // The question does not fit this model (#494): nothing is wrong with it, so no pause.
    let said = [
        msg.clone(),
        code.clone(),
        string(err.get("type")),
        string(r.get("error")),
    ]
    .join(" ");
    let too_long = yes("tooLong")
        || status == 413
        || (status == 429 && matches("(?i)request too large", &said))
        || ([400, 422, 500].contains(&status)
            && matches(
                r"(?i)context_length_exceeded|maximum context length|context (length|window|size|limit)|exceed_context_size|prompt is too long|request too large|request_too_large|request entity too large|payload too large|input token count.{0,40}exceeds|too large for model|too many (input )?tokens|reduce the length of the (messages|input|prompt)|tokens to keep from the initial prompt",
                &said,
            ));
    if too_long {
        return ("toolong", 0);
    }
    if status == 402 {
        return ("credit", now + CREDIT_MS);
    }
    let headers = r.get("headers").unwrap_or(&none);
    let head = |k: &str| string(headers.get(k));
    if status == 429 {
        let retry = parse_reset(&head("retry-after"), now);
        if provider == "gemini" {
            let day = code == "quota_exceeded"
                || matches("(?i)per ?day|daily", &msg)
                || violations.iter().any(|v| {
                    matches(
                        "(?i)PerDay",
                        &(string(v.get("quotaId")) + &string(v.get("quotaMetric"))),
                    )
                });
            if day {
                return ("day", next_pacific_midnight(now));
            }
            let delay = details
                .iter()
                .find(|d| string(d.get("@type")).contains("RetryInfo"))
                .and_then(|d| parse_reset(&string(d.get("retryDelay")), now));
            let t = delay.or(retry).unwrap_or(now + MINUTE_MS);
            return ("minute", t.min(now + MAX_WAIT_MS));
        }
        let ex = exhausted(&provider, headers, now);
        if let Some(("day", until)) = ex {
            return ("day", until);
        }
        // OpenRouter's own limits send X-RateLimit-Reset in milliseconds since the epoch
        let reset = (provider == "openrouter")
            .then(|| head("x-ratelimit-reset").parse::<i64>().ok())
            .flatten()
            .filter(|t| *t > 100_000_000_000);
        let t = retry
            .or(reset)
            .or(ex.map(|(_, u)| u))
            .filter(|t| *t > now)
            .unwrap_or(now + MINUTE_MS);
        return ("minute", t.min(now + MAX_WAIT_MS));
    }
    if yes("timedOut") || status == 0 || status == 408 || status >= 500 {
        return ("overload", 0);
    }
    if yes("noImage") {
        return ("vision", 0);
    }
    ("other", 0)
}

/// Every kind but a plain refusal makes the walk try the next model.
pub fn switches(kind: &str) -> bool {
    kind != "other"
}

/// Kinds that only say "too many requests right now" (#304).
pub fn limits_only(kind: &str) -> bool {
    matches!(kind, "credit" | "minute" | "day" | "limit" | "overload")
}

/// What one attempt says: the model's state and the usage counter (#286, #365) are updated. Returns
/// the kind of the failure, "" for an answer.
pub fn settle(
    data_dir: &std::path::Path,
    item: &Value,
    r: &Value,
    key_print: &str,
) -> &'static str {
    let ok = r.get("ok").and_then(Value::as_bool) == Some(true);
    let states = states_for(data_dir);
    let answered = r.get("status").and_then(Value::as_i64).unwrap_or(0) != 0;
    let missing = r.get("missing").and_then(Value::as_bool) == Some(true);
    if (ok || answered) && !missing {
        // read, changed and written back: one at a time
        static COUNTER: Mutex<()> = Mutex::new(());
        let _one = COUNTER.lock().unwrap_or_else(|e| e.into_inner());
        let count = |k: &str| {
            r.get("usage")
                .and_then(|u| u.get(k))
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
        };
        crate::usage::Usage::new(data_dir).record(item, count("prompt") + count("out"), r);
    }
    if ok {
        states.success(
            item,
            r.get("headers").unwrap_or(&serde_json::json!({})),
            key_print,
        );
        return "";
    }
    let (kind, until) = classify(item, r, states_now());
    states.failure(item, kind, until, key_print);
    kind
}

/// The states of the models, kept in etat-modeles.json.
pub struct States {
    file: PathBuf,
    data: Mutex<Option<Map<String, Value>>>,
}

impl States {
    pub fn new(file: PathBuf) -> Self {
        Self {
            file,
            data: Mutex::new(None),
        }
    }

    fn load(&self) -> Map<String, Value> {
        let mut g = self.data.lock().unwrap();
        if let Some(d) = g.as_ref() {
            return d.clone();
        }
        let d = std::fs::read_to_string(&self.file)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        *g = Some(d.clone());
        d
    }

    fn save(&self, d: &Map<String, Value>) {
        *self.data.lock().unwrap() = Some(d.clone());
        if let Some(dir) = self.file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(&Value::Object(d.clone())) {
            let _ = std::fs::write(&self.file, text);
        }
    }

    fn current(&self, item: &Value, key_print: &str) -> Option<Value> {
        let mut d = self.load();
        let k = item_key(item);
        let e = d.get(&k)?.clone();
        let reason = string(e.get("reason"));
        let ekey = string(e.get("key"));
        let at = e.get("at").and_then(Value::as_i64).unwrap_or(0);
        let stale = (reason == "key" && ekey != key_print)
            || (reason == "paid" && (ekey != key_print || !(states_now() - at < PAID_MS)));
        if stale {
            d.remove(&k);
            self.save(&d);
            return None;
        }
        Some(e)
    }

    /// `{ state: "ok" | "paused" | "blocked", until, reason }`.
    pub fn get(&self, item: &Value, key_print: &str) -> Value {
        let Some(e) = self.current(item, key_print) else {
            return json!({ "state": "ok", "until": Value::Null, "reason": "" });
        };
        let state = string(e.get("state"));
        let until = e.get("until").and_then(Value::as_i64).unwrap_or(0);
        if state == "ok" || (state == "paused" && until <= states_now()) {
            return json!({ "state": "ok", "until": Value::Null, "reason": "" });
        }
        json!({
            "state": state,
            "until": if until > 0 {
                chrono::DateTime::<chrono::Utc>::from_timestamp_millis(until)
                    .map(|d| json!(d.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()))
                    .unwrap_or(Value::Null)
            } else {
                Value::Null
            },
            "reason": string(e.get("reason")),
        })
    }

    pub fn available(&self, item: &Value, key_print: &str) -> bool {
        string(self.get(item, key_print).get("state")) == "ok"
    }

    pub fn pause(&self, item: &Value, until: i64, reason: &str) {
        let mut d = self.load();
        let k = item_key(item);
        let mut e = d.get(&k).cloned().unwrap_or_else(|| json!({}));
        e["state"] = json!("paused");
        e["until"] = json!(until);
        e["reason"] = json!(reason);
        d.insert(k, e);
        self.save(&d);
    }

    /// A success clears the state, and remembers a key that reached a paid model.
    pub fn success(&self, item: &Value, headers: &Value, key_print: &str) {
        let mut d = self.load();
        let k = item_key(item);
        let had = d.remove(&k).is_some();
        let provider_id = string(item.get("provider"));
        if providers::paid_only(&provider_id, &string(item.get("model")))
            && !self.paid_plan(&provider_id, key_print)
        {
            d.insert(
                format!("plan:{provider_id}"),
                json!({ "key": key_print, "at": states_now() }),
            );
        }
        if !is_local(item) {
            if let Some((kind, until)) = exhausted(&provider_id, headers, states_now()) {
                self.pause(item, until, kind);
                return;
            }
        }
        if had || d.contains_key(&format!("plan:{provider_id}")) {
            self.save(&d);
        }
    }

    /// Records a failure; `kind` is chain.js's classification, `until` its time when there is one.
    pub fn failure(&self, item: &Value, kind: &str, until: i64, key_print: &str) {
        if is_local(item) && kind != "model" {
            return;
        }
        let mut d = self.load();
        let k = item_key(item);
        let provider_id = string(item.get("provider"));
        let prev_fails = d
            .get(&k)
            .and_then(|e| e.get("fails"))
            .and_then(Value::as_i64)
            .unwrap_or(0);
        if kind == "key" {
            d.insert(k, json!({ "state": "blocked", "until": Value::Null, "reason": "key", "key": key_print }));
        } else if kind == "paid" {
            d.insert(k, json!({ "state": "blocked", "until": Value::Null, "reason": "paid", "key": key_print, "at": states_now() }));
            let plan_key = format!("plan:{provider_id}");
            let plan_ok = d
                .get(&plan_key)
                .and_then(|p| p.get("key"))
                .and_then(Value::as_str)
                == Some(key_print);
            if plan_ok && providers::paid_only(&provider_id, &string(item.get("model"))) {
                d.remove(&plan_key);
            }
        } else if kind == "model" {
            d.insert(
                k,
                json!({ "state": "blocked", "until": Value::Null, "reason": "model" }),
            );
        } else if kind == "overload" {
            let fails = prev_fails + 1;
            let until = states_now()
                + (OVERLOAD_MS * 2i64.pow((fails - 1).max(0) as u32)).min(OVERLOAD_MAX_MS);
            d.insert(
                k,
                json!({ "state": "paused", "until": until, "reason": "overload", "fails": fails }),
            );
        } else if until > 0 {
            d.insert(
                k,
                json!({ "state": "paused", "until": until, "reason": kind, "fails": prev_fails }),
            );
        } else {
            return;
        }
        self.save(&d);
    }

    /// Models unknown to their service (404) are tried again once the lists are saved.
    pub fn clear_models(&self) {
        let mut d = self.load();
        let before = d.len();
        d.retain(|_, e| string(e.get("reason")) != "model");
        if d.len() != before {
            self.save(&d);
        }
    }

    pub fn clear_provider(&self, provider: &str) {
        let mut d = self.load();
        let before = d.len();
        let prefix = format!("{provider}:");
        let plan = format!("plan:{provider}");
        d.retain(|k, _| !k.starts_with(&prefix) && *k != plan);
        if d.len() != before {
            self.save(&d);
        }
    }

    /// The key reached a model of the static paid list: that list is ignored for this key.
    pub fn paid_plan(&self, provider: &str, key_print: &str) -> bool {
        self.load()
            .get(&format!("plan:{provider}"))
            .and_then(|p| p.get("key"))
            .and_then(Value::as_str)
            == Some(key_print)
    }

    /// Greyed in Settings: the service said this key has no access, or the model is on the static paid
    /// list and the key never reached one.
    pub fn paid(&self, item: &Value, key_print: &str) -> bool {
        if let Some(e) = self.current(item, key_print) {
            if string(e.get("reason")) == "paid" {
                return true;
            }
        }
        let provider_id = string(item.get("provider"));
        providers::paid_only(&provider_id, &string(item.get("model")))
            && !self.paid_plan(&provider_id, key_print)
    }
}

/// The states of a data folder, shared like chain.js's `statesFor`.
pub fn states_for(data_dir: &std::path::Path) -> std::sync::Arc<States> {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::sync::OnceLock;
    static SHARED: OnceLock<Mutex<HashMap<PathBuf, std::sync::Arc<States>>>> = OnceLock::new();
    let file = data_dir.join("etat-modeles.json");
    let map = SHARED.get_or_init(|| Mutex::new(HashMap::new()));
    let mut g = map.lock().unwrap();
    g.entry(file.clone())
        .or_insert_with(|| std::sync::Arc::new(States::new(file)))
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_the_failures() {
        use serde_json::json;
        let kind =
            |provider: &str, r: Value| classify(&json!({ "provider": provider }), &r, 1_000_000).0;
        let said = |status: u16, m: &str| json!({ "status": status, "body": { "error": { "message": m } } });
        assert_eq!(
            kind("gemini", json!({ "status": 0, "missing": true })),
            "missing"
        );
        assert_eq!(kind("compat", said(400, "bad")), "other");
        assert_eq!(
            kind("compat", said(400, "maximum context length is 8192")),
            "toolong"
        );
        assert_eq!(kind("gemini", said(429, "Quota, limit: 0")), "paid");
        let day = json!({ "status": 429, "body": { "error": { "message": "x", "details": [{ "@type": "QuotaFailure", "violations": [{ "quotaId": "RequestsPerDay" }] }] } } });
        assert_eq!(kind("gemini", day), "day");
        let refused =
            json!({ "status": 403, "body": { "error": { "code": "model_permission_blocked" } } });
        assert_eq!(kind("groq", refused), "paid");
        assert_eq!(kind("groq", json!({ "status": 401 })), "key");
        assert_eq!(kind("groq", json!({ "status": 503 })), "overload");
        // 2026-12-21 12:00 UTC: the next midnight in Los Angeles is 08:00 UTC the day after
        let noon = chrono::DateTime::parse_from_rfc3339("2026-12-21T12:00:00Z")
            .unwrap()
            .timestamp_millis();
        assert_eq!(next_pacific_midnight(noon), noon + 20 * 3_600_000);
    }

    fn states(name: &str) -> States {
        let d = std::env::temp_dir().join(format!("nemos-states-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        States::new(d.join("etat-modeles.json"))
    }

    #[test]
    fn pauses_and_frees_a_model() {
        let s = states("pause");
        let item = json!({ "provider": "groq", "model": "m" });
        assert!(s.available(&item, ""));
        s.pause(&item, states_now() + 60_000, "minute");
        assert!(!s.available(&item, ""));
        assert_eq!(s.get(&item, "")["reason"], "minute");
        s.success(&item, &json!({}), "");
        assert!(s.available(&item, ""));
    }

    #[test]
    fn blocks_a_refused_key_but_tries_a_new_one() {
        let s = states("key");
        let item = json!({ "provider": "groq", "model": "m" });
        s.failure(&item, "key", 0, "print-a");
        assert!(!s.available(&item, "print-a"));
        // a new key is tried again
        assert!(s.available(&item, "print-b"));
    }

    #[test]
    fn reads_the_rate_limit_headers() {
        let now = 1_700_000_000_000i64;
        let h =
            json!({ "x-ratelimit-remaining-requests": "0", "x-ratelimit-reset-requests": "30s" });
        assert_eq!(exhausted("groq", &h, now), Some(("limit", now + 30_000)));
        assert_eq!(exhausted("groq", &json!({}), now), None);
        assert_eq!(parse_reset("2m59.56s", now), Some(now + 179_560));
        assert_eq!(parse_reset("7", now), Some(now + 7_000));
    }
}

#[cfg(test)]
mod old_tests {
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
        let d = std::env::temp_dir().join(format!("nemos-chain-{}", std::process::id()));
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

    #[test]
    fn chrome_is_never_offered_and_leaves_the_saved_lists() {
        assert!(!compatible("dictation", "chrome"));
        assert!(!compatible("transcription", "chrome"));
        let st = json!({ "chains": { "transcription": [
            { "provider": "chrome", "model": "" },
            { "provider": "groq", "model": "whisper-large-v3" },
        ] } });
        let lists = lists_of(&st, false);
        assert_eq!(
            lists["transcription"],
            json!([{ "provider": "groq", "model": "whisper-large-v3" }])
        );
        assert!(!lists["dictation"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["provider"] == "chrome"));
        // a fresh start has no Chrome either
        let fresh = lists_of(&json!({}), false);
        assert!(!fresh.to_string().contains("chrome"));
    }

    #[test]
    fn the_dictation_list_is_computed() {
        let transcription = vec![
            json!({ "provider": "groq", "model": "whisper-large-v3" }),
            json!({ "provider": "local", "model": "" }),
        ];
        assert_eq!(dictation_of(false, &transcription), transcription);
        let on = dictation_of(true, &transcription);
        match system_dictation() {
            Some(native) => {
                assert_eq!(on[0]["provider"], native);
                assert_eq!(on[1..], transcription[..]);
            }
            None => assert_eq!(on, transcription),
        }
        // Windows and macOS never go in the transcription list
        assert!(!compatible("transcription", "windows"));
        assert!(!compatible("transcription", "apple"));
    }

    #[test]
    fn migrates_the_dictation_switch_from_the_old_list() {
        let windows_first = json!({ "chains": { "dictation": [
            { "provider": "windows", "model": "" },
            { "provider": "gemini", "model": "gemini-flash-latest" },
        ] } });
        assert!(dictation_system(&windows_first));
        let groq_first = json!({ "chains": { "dictation": [
            { "provider": "groq", "model": "whisper-large-v3" },
        ] } });
        assert!(!dictation_system(&groq_first));
        assert!(dictation_system(&json!({ "dictationEngine": "apple" })));
        // once chosen, the switch wins over the old list
        let mut chosen = windows_first.clone();
        chosen["dictationSystem"] = json!(false);
        assert!(!dictation_system(&chosen));
        // a fresh start dictates with the system where it has a tool
        assert_eq!(dictation_system(&json!({})), system_dictation().is_some());
    }

    #[test]
    fn the_apps_follow_the_shared_lists() {
        let st = json!({ "chains": {
            "dialogue": [{ "provider": "groq", "model": "openai/gpt-oss-20b" }],
            "focus": [{ "provider": "gemini", "model": "b" }],
            "assistant": [{ "provider": "gemini", "model": "c" }],
        } });
        let lists = lists_of(&st, false);
        // the conversation list was saved as "dialogue" before #625
        assert_eq!(
            lists["chat"],
            json!([{ "provider": "groq", "model": "openai/gpt-oss-20b" }])
        );
        for app in APP_IDS {
            assert!(lists.get(app).is_none(), "{app}");
        }
        let mut names: Vec<_> = lists.as_object().unwrap().keys().collect();
        names.sort();
        assert_eq!(names, ["chat", "dictation", "live", "transcription", "tts"]);
    }

    #[test]
    fn gemini_without_a_key_leaves_a_list_that_has_another_model() {
        let gemini = json!({ "provider": "gemini", "model": "gemini-flash-latest" });
        let claude = json!({ "provider": "claude-sub", "model": "opus" });
        let st = json!({ "chains": { "chat": [gemini, claude], "transcription": [gemini] } });
        let lists = lists_of(&st, false);
        assert_eq!(lists["chat"], json!([claude]));
        assert_eq!(lists["transcription"], json!([gemini]));
        assert_eq!(lists_of(&st, true)["chat"], json!([gemini, claude]));
    }

    #[test]
    fn tts_and_live_have_their_own_lists() {
        let fresh = lists_of(&json!({}), false);
        assert_eq!(fresh["tts"], json!([{ "provider": "system", "model": "" }]));
        assert_eq!(fresh["live"], json!([]));
        let with_key = lists_of(&json!({}), true);
        assert_eq!(with_key["live"][0]["provider"], "gemini");
        assert!(compatible("tts", "system") && compatible("tts", "mistral"));
        assert!(!compatible("tts", "openai") && !compatible("tts", "groq"));
        assert!(compatible("live", "openai") && !compatible("live", "groq"));
        assert!(!compatible("transcription", "system"));
    }

    #[test]
    fn each_account_has_its_key_and_its_state() {
        let keys: HashMap<String, String> = [
            ("GEMINI_API_KEY", "key-one"),
            ("GEMINI_API_KEY_2", "key-two"),
            ("GROQ_API_KEY_3", "groq-three"),
        ]
        .into_iter()
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
        .collect();
        assert_eq!(accounts_of("gemini", &keys), [1, 2]);
        assert_eq!(accounts_of("groq", &keys), [3]);
        assert!(accounts_of("custom", &keys).is_empty());
        let one = json!({ "provider": "gemini", "model": "gemini-flash-latest" });
        let two = json!({ "provider": "gemini", "model": "gemini-flash-latest", "account": 2 });
        let three = json!({ "provider": "gemini", "model": "gemini-flash-latest", "account": 3 });
        assert_eq!(key_for("chat", &one, &keys, &json!({})), "key-one");
        assert_eq!(key_for("chat", &two, &keys, &json!({})), "key-two");
        // an account without key does not borrow account 1's
        assert_eq!(key_for("chat", &three, &keys, &json!({})), "");
        // the same model on two accounts is two items of the list
        assert!(!same_item(&one, &two));
        let list = normalize_list(
            "chat",
            Some(
                &json!([one, two, { "provider": "gemini", "model": "gemini-flash-latest", "account": 1 }]),
            ),
        );
        assert_eq!(list.len(), 2);
        assert!(list[0].get("account").is_none());
        assert_eq!(list[1]["account"], 2);
        // "custom" has one entry per address instead: no account kept
        let custom = normalize_item("chat", &json!({ "provider": "custom", "model": "m", "baseUrl": "https://x.test/v1", "account": 2 })).unwrap();
        assert!(custom.get("account").is_none());
    }

    #[test]
    fn the_next_account_answers_when_the_first_is_at_its_limit() {
        let d = std::env::temp_dir().join(format!("nemos-accounts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let s = States::new(d.join("etat-modeles.json"));
        let one = json!({ "provider": "gemini", "model": "gemini-flash-latest" });
        let two = json!({ "provider": "gemini", "model": "gemini-flash-latest", "account": 2 });
        let day = json!({ "status": 429, "body": { "error": { "message": "x", "details": [{ "@type": "QuotaFailure", "violations": [{ "quotaId": "RequestsPerDay" }] }] } } });
        let (kind, until) = classify(&one, &day, states_now());
        assert_eq!(kind, "day");
        assert!(switches(kind));
        s.failure(&one, kind, until, &fingerprint("key-one"));
        assert!(!s.available(&one, &fingerprint("key-one")));
        assert!(s.available(&two, &fingerprint("key-two")));
        // the walk skips what is paused: the second account is the first one left
        let list = [one.clone(), two.clone()];
        let first_free = list.iter().find(|i| {
            let print = fingerprint(if account_of(i) == 1 {
                "key-one"
            } else {
                "key-two"
            });
            s.available(i, &print)
        });
        assert_eq!(first_free, Some(&two));
        // removing account 2 leaves account 1's models
        let lists = json!({ "chat": [one.clone(), two.clone()] });
        assert_eq!(without_account(&lists, "gemini", 2)["chat"], json!([one]));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_model_of_a_meeting_goes_first() {
        let item = |p: &str, m: &str| json!({ "provider": p, "model": m });
        let list = vec![item("gemini", "a"), item("groq", "b"), item("mistral", "c")];
        let first = chosen_first(list.clone(), Some(&item("mistral", "c")));
        assert_eq!(
            first,
            vec![item("mistral", "c"), item("gemini", "a"), item("groq", "b")]
        );
        // removed from the settings since, or nothing chosen: the list as it is
        assert_eq!(chosen_first(list.clone(), Some(&item("openai", "d"))), list);
        assert_eq!(chosen_first(list.clone(), Some(&Value::Null)), list);
        assert_eq!(chosen_first(list.clone(), None), list);
    }
}
