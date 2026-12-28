use std::path::Path;
use std::sync::Mutex;

use serde_json::{json, Map, Value};

use crate::app_code;
use crate::chain;
use crate::harnais;
use crate::js::{clean_url, number, string, truncate_chars};
use crate::languages;
use crate::memory;
use crate::prompts;
use crate::safe_file::{self, NOT_SAVED};
use crate::usage;

pub const LENGTHS: [(&str, &str); 3] = [
    ("court", "Réponds brièvement : une à trois phrases, l'essentiel seulement."),
    (
        "normal",
        "Réponds de façon naturelle et complète, comme dans une vraie conversation : en général un ou deux paragraphes. Donne les explications, exemples ou nuances utiles, sans remplissage. Va plus loin quand le sujet le demande.",
    ),
    (
        "detaille",
        "Réponds de façon approfondie, comme un expert qui prend le temps d'expliquer : plusieurs paragraphes si utile, avec le raisonnement, des exemples concrets, les options possibles et ta recommandation.",
    ),
];

pub const LEGACY_FIELDS: [&str; 11] = [
    "provider",
    "model",
    "baseUrl",
    "chain",
    "transcriptionChain",
    "transcriptionEngine",
    "transcriptionBaseUrl",
    "transcriptionModel",
    "dictationEngine",
    "dictationBaseUrl",
    "dictationModel",
];

pub fn length_text(key: &str) -> Option<&'static str> {
    LENGTHS.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

fn valid_semver(v: &str) -> bool {
    crate::regex_once::optional_regex(r"^\d{1,5}\.\d{1,5}\.\d{1,5}$")
        .is_some_and(|re| re.is_match(v))
}

/// Which events send a phone notification; unknown values are false, nothing is on by default (#524).
fn notify_events(o: Option<&Value>) -> Value {
    let get = |k: &str| {
        o.and_then(|v| v.get(k))
            .and_then(Value::as_bool)
            .unwrap_or(false)
    };
    json!({ "summary": get("summary"), "command": get("command"), "card": get("card") })
}

fn asked_at(value: Option<&Value>) -> i64 {
    let n = number(value);
    if n.is_finite() && n > 0.0 {
        n.floor() as i64
    } else {
        0
    }
}

/// Settings file as kept on disk: {} when missing, invalid or not an object.
pub fn read_raw_settings(data_dir: &Path) -> Value {
    read_file(data_dir).unwrap_or_else(|_| json!({}))
}

fn read_file(data_dir: &Path) -> std::io::Result<Value> {
    let found = safe_file::read_json(&data_dir.join("reglages.json"), Value::is_object)?;
    Ok(found.value().unwrap_or_else(|| json!({})))
}

/// Changes the settings file as it is on disk, one change at a time. `edit` runs under the lock:
/// it may read the settings, never save them.
pub fn change_raw_settings(
    data_dir: &Path,
    edit: impl FnOnce(Value) -> Value,
) -> Result<(), String> {
    static WRITING: Mutex<()> = Mutex::new(());
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    read_file(data_dir)
        .and_then(|raw| {
            let next = edit(raw);
            safe_file::write_json(&data_dir.join("reglages.json"), &next, Value::is_object)
        })
        .map_err(|e| {
            eprintln!("[Nemos] Réglages : enregistrement impossible ({e})");
            NOT_SAVED.to_owned()
        })
}

fn profile_source_settings(s: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    let source = string(s.get("profileSource"));
    out.insert(
        "profileSource".to_owned(),
        Value::String(if matches!(source.as_str(), "file" | "url") {
            source
        } else {
            "text".to_owned()
        }),
    );
    out.insert(
        "profileFile".to_owned(),
        Value::String(truncate_chars(string(s.get("profileFile")).trim(), 500)),
    );
    let url = string(s.get("profileUrl")).trim().to_owned();
    out.insert(
        "profileUrl".to_owned(),
        Value::String(if crate::js::valid_url(&url) {
            url
        } else {
            String::new()
        }),
    );
    out
}

fn provider_urls_of(s: &Value) -> Value {
    let u = s.get("providerUrls").and_then(Value::as_object);
    let get = |key: &str| -> String {
        u.and_then(|o| o.get(key))
            .map(|v| clean_url(&string(Some(v))))
            .unwrap_or_default()
    };
    let provider = string(s.get("provider"));
    let legacy = clean_url(&string(s.get("baseUrl")));
    let custom = {
        let saved = get("custom");
        if !saved.is_empty() {
            saved
        } else if provider == "custom" {
            legacy.clone()
        } else {
            String::new()
        }
    };
    let ollama = {
        let saved = get("ollama");
        if !saved.is_empty() {
            saved
        } else if provider == "ollama" {
            legacy
        } else {
            String::new()
        }
    };
    json!({ "custom": custom, "ollama": ollama })
}

fn endpoints_of(s: &Value, chains: Option<&Value>) -> Value {
    let e = s.get("endpoints").and_then(Value::as_object);
    let urls = provider_urls_of(s);
    let mut out = Map::new();
    for id in ["custom", "ollama"] {
        let mut list: Vec<String> = Vec::new();
        let mut add = |u: String| {
            let clean = clean_url(&u);
            if !clean.is_empty() && !list.contains(&clean) {
                list.push(clean);
            }
        };
        if let Some(items) = e.and_then(|o| o.get(id)).and_then(Value::as_array) {
            for u in items {
                add(string(Some(u)));
            }
        }
        add(urls
            .get(id)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned());
        if let Some(chains) = chains {
            for usage in chain::LISTS {
                if let Some(items) = chains.get(usage).and_then(Value::as_array) {
                    for i in items {
                        if string(i.get("provider")) == id {
                            add(string(i.get("baseUrl")));
                        }
                    }
                }
            }
        }
        out.insert(
            id.to_owned(),
            Value::Array(list.into_iter().map(Value::String).collect()),
        );
    }
    Value::Object(out)
}

/// The model the Assistant answers with first: one of the conversation list (#625: no list of its own).
fn assistant_model(s: &Value) -> Value {
    let Some(m) = s.get("assistantModel").filter(|m| m.is_object()) else {
        return Value::Null;
    };
    let provider = string(m.get("provider"));
    if provider.is_empty() {
        return Value::Null;
    }
    json!({ "provider": provider, "model": truncate_chars(&string(m.get("model")), 120) })
}

/// The live transcription is for the meetings and for the Assistant (#625); `meetings` was liveMode.
fn live_for(s: &Value) -> Value {
    let saved = s.get("liveFor");
    let flag = |k: &str| saved.and_then(|v| v.get(k)).and_then(Value::as_bool);
    json!({
        "meetings": flag("meetings")
            .unwrap_or(s.get("transcriptionMode").and_then(Value::as_str) == Some("live")),
        "assistant": flag("assistant").unwrap_or(false),
    })
}

fn ai_settings(s: &Value, has_gemini: bool) -> Map<String, Value> {
    let chains = chain::lists_of(s, has_gemini);
    let empty = Vec::new();
    let chat = chains
        .get("chat")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let head = chat
        .first()
        .cloned()
        .unwrap_or_else(|| json!({ "provider": "gemini", "model": "" }));
    let trans_head = chains
        .get("transcription")
        .and_then(Value::as_array)
        .and_then(|a| a.first());
    let dict_head = chains
        .get("dictation")
        .and_then(Value::as_array)
        .and_then(|a| a.first());
    let t = chain::engine_of(trans_head);
    let d = chain::engine_of(dict_head);
    let mut out = Map::new();
    out.insert("chains".to_owned(), chains.clone());
    out.insert(
        "dictationSystem".to_owned(),
        Value::Bool(chain::dictation_system(s)),
    );
    out.insert("liveFor".to_owned(), live_for(s));
    out.insert("assistantModel".to_owned(), assistant_model(s));
    out.insert(
        "aiLimits".to_owned(),
        usage::clean_all_limits(s.get("aiLimits")),
    );
    out.insert("providerUrls".to_owned(), provider_urls_of(s));
    out.insert("endpoints".to_owned(), endpoints_of(s, Some(&chains)));
    out.insert(
        "localModel".to_owned(),
        Value::String({
            let m = string(s.get("localModel"));
            if crate::js::valid_model(&m) {
                m
            } else {
                String::new()
            }
        }),
    );
    out.insert(
        "legacyUrls".to_owned(),
        json!({
            "transcription": clean_url(&string(s.get("transcriptionBaseUrl"))),
            "dictation": clean_url(&string(s.get("dictationBaseUrl"))),
        }),
    );
    let head_provider = string(head.get("provider"));
    let head_model = string(head.get("model"));
    out.insert("provider".to_owned(), Value::String(head_provider));
    out.insert(
        "model".to_owned(),
        Value::String(if head_model.is_empty() {
            "auto".to_owned()
        } else {
            head_model
        }),
    );
    out.insert(
        "baseUrl".to_owned(),
        Value::String(string(head.get("baseUrl"))),
    );
    let t_engine = string(t.get("engine"));
    out.insert(
        "transcriptionEngine".to_owned(),
        Value::String(if t_engine.is_empty() {
            "gemini".to_owned()
        } else {
            t_engine
        }),
    );
    out.insert(
        "transcriptionBaseUrl".to_owned(),
        Value::String(string(t.get("baseUrl"))),
    );
    out.insert(
        "transcriptionModel".to_owned(),
        Value::String(string(t.get("model"))),
    );
    let d_engine = string(d.get("engine"));
    out.insert(
        "dictationEngine".to_owned(),
        Value::String(if d_engine.is_empty() {
            "chrome".to_owned()
        } else {
            d_engine
        }),
    );
    out.insert(
        "dictationBaseUrl".to_owned(),
        Value::String(string(d.get("baseUrl"))),
    );
    out.insert(
        "dictationModel".to_owned(),
        Value::String(string(d.get("model"))),
    );
    out
}

/// Normalized settings, exactly as GET /api/settings returns them (minus memories).
pub fn read_settings(data_dir: &Path) -> Value {
    let s = read_raw_settings(data_dir);
    let mut out = Map::new();
    out.insert(
        "profile".to_owned(),
        Value::String(string(s.get("profile"))),
    );
    out.insert(
        "preferences".to_owned(),
        Value::String(string(s.get("preferences"))),
    );
    out.insert(
        "length".to_owned(),
        Value::String({
            let l = string(s.get("length"));
            if length_text(&l).is_some() {
                l
            } else {
                "normal".to_owned()
            }
        }),
    );
    out.insert("prompts".to_owned(), prompts::normalize(s.get("prompts")));
    out.insert(
        "language".to_owned(),
        Value::String({
            let l = string(s.get("language"));
            if languages::is_language(&l) {
                l
            } else {
                "fr".to_owned()
            }
        }),
    );
    out.insert(
        "updateCheck".to_owned(),
        Value::Bool(s.get("updateCheck") != Some(&Value::Bool(false))),
    );
    out.insert(
        "skipVersion".to_owned(),
        Value::String({
            let v = string(s.get("skipVersion"));
            if valid_semver(&v) {
                v
            } else {
                String::new()
            }
        }),
    );
    out.insert(
        "transcriptionMode".to_owned(),
        Value::String(
            if s.get("transcriptionMode").and_then(Value::as_str) == Some("live") {
                "live".to_owned()
            } else {
                "chunks".to_owned()
            },
        ),
    );
    out.insert(
        "meetingLanguage".to_owned(),
        Value::String({
            let l = string(s.get("meetingLanguage"));
            if languages::is_language(&l) {
                l
            } else {
                "auto".to_owned()
            }
        }),
    );
    let memory_budget = s.get("memoryBudget").cloned().unwrap_or(Value::Null);
    out.insert(
        "memoryBudget".to_owned(),
        json!(memory::budget_of(&memory_budget)),
    );
    out.insert(
        "learnAsk".to_owned(),
        Value::Bool(s.get("learnAsk") != Some(&Value::Bool(false))),
    );
    out.insert(
        "learnReview".to_owned(),
        Value::Bool(s.get("learnReview") == Some(&Value::Bool(true))),
    );
    out.insert(
        "learnCleanup".to_owned(),
        Value::Bool(s.get("learnCleanup") != Some(&Value::Bool(false))),
    );
    // #523: the sphere's colour follows the mood the AI picks in its answer (off by default).
    out.insert(
        "studios".to_owned(),
        crate::studios::normalize(s.get("studios")),
    );
    out.insert(
        "sphereMood".to_owned(),
        Value::Bool(s.get("sphereMood") == Some(&Value::Bool(true))),
    );
    // #642: offer to take notes when a call app opens the microphone (on by default).
    out.insert(
        "callDetect".to_owned(),
        Value::Bool(s.get("callDetect") != Some(&Value::Bool(false))),
    );
    out.insert(
        "meetingOffer".to_owned(),
        Value::Bool(s.get("meetingOffer") != Some(&Value::Bool(false))),
    );
    out.insert(
        "notifyEvents".to_owned(),
        notify_events(s.get("notifyEvents")),
    );
    out.insert("appCode".to_owned(), app_code::settings(&s));
    out.insert(
        "donationAskedAt".to_owned(),
        json!(asked_at(s.get("donationAskedAt"))),
    );
    for (k, v) in profile_source_settings(&s) {
        out.insert(k, v);
    }
    // any of its accounts
    let has_gemini = !chain::accounts_of("gemini", &crate::keys::read_keys(data_dir)).is_empty();
    for (k, v) in ai_settings(&s, has_gemini) {
        out.insert(k, v);
    }
    out.insert(
        "harnais".to_owned(),
        harnais::clean_settings(s.get("harnais")),
    );
    out.insert(
        "meetingConsent".to_owned(),
        meeting_consent(s.get("meetingConsent")),
    );
    Value::Object(out)
}

/// The message that warns a meeting's participants: "" means Nemos's own text.
fn meeting_consent(v: Option<&Value>) -> Value {
    let v = v.cloned().unwrap_or_default();
    json!({
        "text": truncate_chars(string(v.get("text")).trim(), 1000),
        "hide": v.get("hide") == Some(&Value::Bool(true)),
    })
}

fn chat_head_from(prev: &Value, patch: &Value, list: Vec<Value>) -> Vec<Value> {
    let patch_provider = string(patch.get("provider"));
    let provider = if crate::providers::get(&patch_provider).is_some() {
        patch_provider
    } else {
        string(prev.get("provider"))
    };
    let same = provider == string(prev.get("provider"));
    let base_url = if patch.get("baseUrl").is_some() {
        string(patch.get("baseUrl"))
    } else if same {
        string(prev.get("baseUrl"))
    } else {
        prev.get("providerUrls")
            .and_then(|u| u.get(&provider))
            .map(|v| string(Some(v)))
            .unwrap_or_default()
    };
    let mut model = if patch.get("model").is_some() {
        let m = string(patch.get("model"));
        if m == "auto" {
            String::new()
        } else {
            m
        }
    } else if same {
        let m = string(prev.get("model"));
        if m == "auto" {
            String::new()
        } else {
            m
        }
    } else {
        list.iter()
            .find(|i| string(i.get("provider")) == provider)
            .map(|i| string(i.get("model")))
            .unwrap_or_default()
    };
    if model.is_empty() {
        model = chain::chat_head_defaults(&provider);
    }
    let raw = json!({
        "provider": provider,
        "model": model,
        "baseUrl": base_url,
    });
    match chain::normalize_item("chat", &raw) {
        Some(item) => chain::with_head(&list, &item),
        None => list,
    }
}

/// Saves a change and returns the settings; when it could not be written, the ones still in use.
pub fn save_settings(data_dir: &Path, patch: &Value) -> Value {
    try_save_settings(data_dir, patch).unwrap_or_else(|_| read_settings(data_dir))
}

/// The same, for a caller that can say the change was not written.
pub fn try_save_settings(data_dir: &Path, patch: &Value) -> Result<Value, String> {
    change_raw_settings(data_dir, |raw| {
        next_settings(&raw, &read_settings(data_dir), patch)
    })?;
    Ok(read_settings(data_dir))
}

fn next_settings(raw: &Value, prev: &Value, patch: &Value) -> Value {
    let mut s = prev.as_object().cloned().unwrap_or_default();
    if let Some(patch_obj) = patch.as_object() {
        for (k, v) in patch_obj {
            s.insert(k.clone(), v.clone());
        }
    }

    // chains: what the file holds is kept (an older dictation list, the apps' old lists: #625), the
    // lists Nemos uses are written from the previous state, updated by the patch. The dictation list
    // is computed: a patch of it is ignored.
    let mut chains = raw
        .get("chains")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for usage in chain::LISTS {
        if let Some(list) = prev.get("chains").and_then(|c| c.get(usage)) {
            chains.insert(usage.to_owned(), list.clone());
        }
    }
    if let Some(patch_chains) = patch.get("chains").and_then(Value::as_object) {
        for usage in chain::LISTS {
            if let Some(list) = patch_chains.get(usage).and_then(Value::as_array) {
                chains.insert(
                    usage.to_owned(),
                    Value::Array(chain::normalize_list(
                        usage,
                        Some(&Value::Array(list.clone())),
                    )),
                );
            }
        }
    }
    if ["provider", "baseUrl", "model"]
        .iter()
        .any(|k| patch.get(*k).is_some())
    {
        let current = chains
            .get("chat")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let updated = chat_head_from(prev, patch, current);
        chains.insert("chat".to_owned(), Value::Array(updated));
    }

    let merged = Value::Object(s.clone());
    let mut clean = Map::new();
    clean.insert(
        "profile".to_owned(),
        Value::String(truncate_chars(&string(merged.get("profile")), 20000)),
    );
    clean.insert(
        "preferences".to_owned(),
        Value::String(truncate_chars(&string(merged.get("preferences")), 20000)),
    );
    clean.insert(
        "length".to_owned(),
        Value::String({
            let l = string(merged.get("length"));
            if length_text(&l).is_some() {
                l
            } else {
                "normal".to_owned()
            }
        }),
    );
    let mut merged_prompts = prev
        .get("prompts")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if let Some(p) = patch.get("prompts").and_then(Value::as_object) {
        for (k, v) in p {
            merged_prompts.insert(k.clone(), v.clone());
        }
    }
    clean.insert(
        "prompts".to_owned(),
        prompts::normalize(Some(&Value::Object(merged_prompts))),
    );
    clean.insert(
        "language".to_owned(),
        Value::String({
            let l = string(merged.get("language"));
            if languages::is_language(&l) {
                l
            } else {
                "fr".to_owned()
            }
        }),
    );
    clean.insert(
        "updateCheck".to_owned(),
        Value::Bool(merged.get("updateCheck") != Some(&Value::Bool(false))),
    );
    clean.insert(
        "skipVersion".to_owned(),
        Value::String({
            let v = string(merged.get("skipVersion"));
            if valid_semver(&v) {
                v
            } else {
                String::new()
            }
        }),
    );
    // liveFor.meetings and the older transcriptionMode say the same thing: the one patched wins.
    let mut live = live_for(prev);
    for k in ["meetings", "assistant"] {
        if let Some(on) = patch
            .get("liveFor")
            .and_then(|l| l.get(k))
            .and_then(Value::as_bool)
        {
            live[k] = json!(on);
        }
    }
    if patch.get("transcriptionMode").is_some()
        && patch
            .get("liveFor")
            .and_then(|l| l.get("meetings"))
            .is_none()
    {
        live["meetings"] =
            json!(patch.get("transcriptionMode").and_then(Value::as_str) == Some("live"));
    }
    let live_meetings = live["meetings"] == json!(true);
    clean.insert(
        "transcriptionMode".to_owned(),
        json!(if live_meetings { "live" } else { "chunks" }),
    );
    clean.insert("liveFor".to_owned(), live);
    clean.insert(
        "dictationSystem".to_owned(),
        Value::Bool(
            match patch.get("dictationSystem").and_then(Value::as_bool) {
                Some(on) => on,
                None => prev.get("dictationSystem").and_then(Value::as_bool) == Some(true),
            },
        ),
    );
    let assistant = if patch.get("assistantModel").is_some() {
        assistant_model(patch)
    } else {
        prev.get("assistantModel").cloned().unwrap_or(Value::Null)
    };
    if !assistant.is_null() {
        clean.insert("assistantModel".to_owned(), assistant);
    }
    clean.insert(
        "meetingLanguage".to_owned(),
        Value::String({
            let l = string(merged.get("meetingLanguage"));
            if languages::is_language(&l) {
                l
            } else {
                "auto".to_owned()
            }
        }),
    );
    let memory_budget = merged.get("memoryBudget").cloned().unwrap_or(Value::Null);
    clean.insert(
        "memoryBudget".to_owned(),
        json!(memory::budget_of(&memory_budget)),
    );
    clean.insert(
        "learnAsk".to_owned(),
        Value::Bool(merged.get("learnAsk") != Some(&Value::Bool(false))),
    );
    clean.insert(
        "learnReview".to_owned(),
        Value::Bool(merged.get("learnReview") == Some(&Value::Bool(true))),
    );
    clean.insert(
        "learnCleanup".to_owned(),
        Value::Bool(merged.get("learnCleanup") != Some(&Value::Bool(false))),
    );
    clean.insert(
        "studios".to_owned(),
        crate::studios::normalize(merged.get("studios")),
    );
    clean.insert(
        "sphereMood".to_owned(),
        Value::Bool(merged.get("sphereMood") == Some(&Value::Bool(true))),
    );
    clean.insert(
        "callDetect".to_owned(),
        Value::Bool(merged.get("callDetect") != Some(&Value::Bool(false))),
    );
    clean.insert(
        "meetingOffer".to_owned(),
        Value::Bool(merged.get("meetingOffer") != Some(&Value::Bool(false))),
    );
    {
        let mut notify = prev
            .get("notifyEvents")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        if let Some(p) = patch.get("notifyEvents").and_then(Value::as_object) {
            for (k, v) in p {
                notify.insert(k.clone(), v.clone());
            }
        }
        clean.insert(
            "notifyEvents".to_owned(),
            notify_events(Some(&Value::Object(notify))),
        );
    }
    for (k, v) in app_code::save_part(raw, patch) {
        clean.insert(k, v);
    }
    clean.insert(
        "donationAskedAt".to_owned(),
        json!(asked_at(merged.get("donationAskedAt"))),
    );
    for (k, v) in profile_source_settings(&merged) {
        clean.insert(k, v);
    }
    clean.insert(
        "localModel".to_owned(),
        Value::String({
            let m = string(merged.get("localModel"));
            if crate::js::valid_model(&m) {
                m
            } else {
                String::new()
            }
        }),
    );
    clean.insert(
        "providerUrls".to_owned(),
        provider_urls_of(
            &json!({ "providerUrls": merged.get("providerUrls").cloned().unwrap_or(Value::Null) }),
        ),
    );
    clean.insert(
        "endpoints".to_owned(),
        endpoints_of(
            &json!({
                "endpoints": merged.get("endpoints").cloned().unwrap_or(Value::Null),
                "providerUrls": merged.get("providerUrls").cloned().unwrap_or(Value::Null),
            }),
            None,
        ),
    );
    clean.insert("chains".to_owned(), Value::Object(chains));
    clean.insert(
        "aiLimits".to_owned(),
        usage::clean_all_limits(merged.get("aiLimits")),
    );
    clean.insert(
        "harnais".to_owned(),
        harnais::clean_settings(merged.get("harnais")),
    );
    clean.insert(
        "meetingConsent".to_owned(),
        meeting_consent(merged.get("meetingConsent")),
    );
    for k in LEGACY_FIELDS {
        if let Some(v) = raw.get(k) {
            clean.insert(k.to_owned(), v.clone());
        }
    }
    if let Some(v) = raw.get("agentIdentities") {
        if v.as_bool().unwrap_or(false) || v.is_object() || v.is_array() {
            clean.insert("agentIdentities".to_owned(), v.clone());
        }
    }
    Value::Object(clean)
}

/// Languages and prompt helpers used by other domains.
pub fn lang_line(data_dir: &Path) -> String {
    let st = read_settings(data_dir);
    let lang = st.get("language").and_then(Value::as_str).unwrap_or("fr");
    languages::answer_in(lang)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::safe_file::testing::*;
    use std::fs;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("nemos-settings-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn keeps_the_message_that_warns_the_participants() {
        let d = dir("consent");
        assert_eq!(
            read_settings(&d)["meetingConsent"],
            json!({ "text": "", "hide": false })
        );
        let saved = save_settings(
            &d,
            &json!({ "meetingConsent": { "text": "  Je prends des notes.  ", "hide": true, "x": 1 } }),
        );
        assert_eq!(
            saved["meetingConsent"],
            json!({ "text": "Je prends des notes.", "hide": true })
        );
        save_settings(&d, &json!({ "preferences": "y" }));
        assert_eq!(read_settings(&d)["meetingConsent"]["hide"], true);
        let long = save_settings(
            &d,
            &json!({ "meetingConsent": { "text": "a".repeat(3000) } }),
        );
        assert_eq!(long["meetingConsent"]["text"].as_str().unwrap().len(), 1000);
        assert_eq!(long["meetingConsent"]["hide"], false);
    }

    #[test]
    fn keeps_the_old_lists_and_migrates_the_dictation_switch() {
        let d = dir("migrate");
        let old = json!({
            "chains": {
                "dictation": [{ "provider": "windows", "model": "" }, { "provider": "chrome", "model": "" }],
                "transcription": [{ "provider": "groq", "model": "whisper-large-v3" }],
                "dialogue": [{ "provider": "groq", "model": "openai/gpt-oss-120b" }],
                "chat": [{ "provider": "groq", "model": "openai/gpt-oss-120b" }],
                "focus": [{ "provider": "gemini", "model": "gemini-flash-latest" }],
            },
            "transcriptionMode": "live",
        });
        fs::write(d.join("reglages.json"), old.to_string()).unwrap();
        let st = read_settings(&d);
        assert_eq!(st["dictationSystem"], true);
        assert_eq!(
            st["liveFor"],
            json!({ "meetings": true, "assistant": false })
        );
        assert_eq!(st["chains"]["chat"][0]["model"], "openai/gpt-oss-120b");
        // saving anything keeps what the file held: the old dictation and app lists stay
        save_settings(&d, &json!({ "preferences": "x" }));
        let raw = read_raw_settings(&d);
        assert_eq!(raw["chains"]["dictation"], old["chains"]["dictation"]);
        assert_eq!(raw["chains"]["focus"], old["chains"]["focus"]);
        assert_eq!(raw["dictationSystem"], true);
        // the computed dictation list is never written over the old one
        save_settings(
            &d,
            &json!({ "chains": { "dictation": [{ "provider": "groq", "model": "z" }] } }),
        );
        assert_eq!(
            read_raw_settings(&d)["chains"]["dictation"],
            old["chains"]["dictation"]
        );
        // turned off: the dictation uses the transcription list
        save_settings(&d, &json!({ "dictationSystem": false }));
        let st = read_settings(&d);
        assert_eq!(st["dictationSystem"], false);
        assert_eq!(st["chains"]["dictation"], st["chains"]["transcription"]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn live_for_and_the_older_mode_follow_each_other() {
        let d = dir("live");
        save_settings(&d, &json!({ "liveFor": { "assistant": true } }));
        let st = read_settings(&d);
        assert_eq!(
            st["liveFor"],
            json!({ "meetings": false, "assistant": true })
        );
        save_settings(&d, &json!({ "transcriptionMode": "live" }));
        let st = read_settings(&d);
        assert_eq!(
            st["liveFor"],
            json!({ "meetings": true, "assistant": true })
        );
        save_settings(&d, &json!({ "liveFor": { "meetings": false } }));
        let st = read_settings(&d);
        assert_eq!(st["transcriptionMode"], "chunks");
        assert_eq!(st["liveFor"]["assistant"], true);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_damaged_file_is_kept_beside_the_new_one() {
        let d = tempfile::tempdir().unwrap();
        let cut = r#"{ "profile": "Je m'appelle Al"#;
        fs::write(d.path().join("reglages.json"), cut).unwrap();
        save_settings(d.path(), &json!({ "length": "court" }));
        save_settings(d.path(), &json!({ "language": "en" }));
        assert_eq!(read_settings(d.path())["length"], "court");
        assert_eq!(asides(d.path(), "reglages"), [cut]);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_read_is_not_replaced() {
        let d = tempfile::tempdir().unwrap();
        let old = r#"{"profile":"x"}"#;
        let left = unreadable(&d.path().join("reglages.json"), old, || {
            save_settings(d.path(), &json!({ "length": "court" }));
        });
        assert_eq!(left, old);
    }

    #[test]
    fn two_changes_at_once_are_both_kept() {
        let d = tempfile::tempdir().unwrap();
        for i in 0..30 {
            let n = format!("{i}");
            std::thread::scope(|s| {
                for key in ["profile", "preferences"] {
                    let (dir, n) = (d.path(), &n);
                    s.spawn(move || save_settings(dir, &json!({ key: n })));
                }
            });
            let st = read_settings(d.path());
            assert_eq!((&st["profile"], &st["preferences"]), (&json!(n), &json!(n)));
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_write_is_told() {
        let d = tempfile::tempdir().unwrap();
        save_settings(d.path(), &json!({ "length": "court" }));
        let patch = json!({ "length": "detaille" });
        locked(d.path(), || {
            assert_eq!(
                try_save_settings(d.path(), &patch),
                Err(NOT_SAVED.to_owned())
            );
            // the older form gives back the settings still in use
            assert_eq!(save_settings(d.path(), &patch)["length"], "court");
        });
    }
}
