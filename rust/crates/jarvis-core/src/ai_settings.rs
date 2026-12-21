// Settings > AI (server.js `aiState`, `appView`, `appsState`): the services, their keys, their
// catalogues, the apps' model lists and the models that can be added. What is not ported yet is
// named where it is used: the whisper engine (so `local` is never installed), the native dictation
// and the model catalogues of the services (only their defaults are offered).

use std::collections::HashMap;
use std::path::Path;

use serde_json::{json, Map, Value};

use crate::chain;
use crate::js::string;
use crate::keys::read_keys;
use crate::providers;
use crate::settings::read_settings;
use crate::usage;
use crate::usage::Usage;

/// Services with several saved addresses, each with its own key state (#284).
const INSTANCE_IDS: [&str; 2] = ["custom", "ollama"];

const WHISPER_BUILDS: [&str; 5] = [
    "win32-x64",
    "linux-x64",
    "linux-arm64",
    "darwin-arm64",
    "darwin-x64",
];

const LOCAL_MODELS: [(&str, &str, u64, u64); 3] = [
    ("base", "Rapide", 82, 0),
    ("small", "Équilibré", 265, 8),
    ("large-v3-turbo", "Précis", 574, 16),
];

fn platform_key() -> String {
    let arch = if cfg!(target_arch = "x86_64") {
        "x64"
    } else if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "other"
    };
    format!("{}-{arch}", crate::updater::platform())
}

/// A local address ("127.", "localhost", "[::1]").
fn is_local_url(url: &str) -> bool {
    crate::regex_once::optional_regex(r"^(127\.|localhost$|\[::1\]$)")
        .unwrap()
        .is_match(crate::providers::hostname_of(url).as_str())
}

/// Total memory in GiB (Node's `os.totalmem() / 2**30`), cached.
pub fn total_memory_gb() -> f64 {
    use std::sync::OnceLock;
    static CACHE: OnceLock<f64> = OnceLock::new();
    *CACHE.get_or_init(|| {
        if let Ok(text) = std::fs::read_to_string("/proc/meminfo") {
            if let Some(kb) = text
                .lines()
                .find(|l| l.starts_with("MemTotal:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|v| v.parse::<f64>().ok())
            {
                return kb / 1024.0 / 1024.0;
            }
        }
        if cfg!(target_os = "macos") {
            if let Ok(out) = std::process::Command::new("sysctl")
                .args(["-n", "hw.memsize"])
                .output()
            {
                if let Ok(bytes) = String::from_utf8_lossy(&out.stdout).trim().parse::<f64>() {
                    return bytes / 1_073_741_824.0;
                }
            }
        }
        if cfg!(windows) {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                if let Ok(out) = std::process::Command::new("powershell")
                    .args([
                        "-NoProfile",
                        "-Command",
                        "(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory",
                    ])
                    .creation_flags(0x0800_0000)
                    .output()
                {
                    if let Ok(bytes) = String::from_utf8_lossy(&out.stdout).trim().parse::<f64>() {
                        return bytes / 1_073_741_824.0;
                    }
                }
            }
        }
        0.0
    })
}

/// The model that suits this computer (stt.js `recommended`).
fn recommended_model() -> &'static str {
    let ram = total_memory_gb();
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    if ram >= 15.0 && cores >= 8 {
        "large-v3-turbo"
    } else if ram >= 7.5 {
        "small"
    } else {
        "base"
    }
}

/// The whisper engine on this computer (stt.js `local.status`). Installing it is not ported yet, so
/// `installed` is always false and no model is downloaded.
pub fn local_status() -> Value {
    let supported = WHISPER_BUILDS.contains(&platform_key().as_str()) || cfg!(target_os = "macos");
    let models: Vec<Value> = LOCAL_MODELS
        .iter()
        .map(|(id, name, size, ram)| {
            json!({ "id": id, "name": name, "sizeMb": size, "minRamGb": ram, "installed": false })
        })
        .collect();
    json!({
        "installed": false,
        "running": false,
        "model": "",
        "sizeMb": 0,
        "progress": Value::Null,
        "error": "",
        "supported": supported,
        "recommended": recommended_model(),
        "models": models,
    })
}

fn url_of(st: &Value, id: &str) -> String {
    if id == "custom" || id == "ollama" {
        let saved = st
            .get("providerUrls")
            .and_then(|u| u.get(id))
            .and_then(Value::as_str)
            .unwrap_or("");
        if !saved.is_empty() {
            return saved.to_owned();
        }
        return if id == "ollama" {
            providers::get("ollama")
                .map(|p| p.base.to_owned())
                .unwrap_or_default()
        } else {
            String::new()
        };
    }
    providers::get(id)
        .map(|p| p.base.to_owned())
        .unwrap_or_default()
}

/// The models a service offers for a usage. The service's own catalogue is not fetched yet: only
/// the defaults of chain.js are offered.
fn catalog(id: &str, usage_kind: &str) -> Vec<String> {
    let list = if usage_kind == "chat" {
        chain::chat_defaults(id)
    } else {
        chain::stt_defaults(id)
    };
    list.iter().map(|s| (*s).to_owned()).collect()
}

async fn ollama_detected(base: &str) -> bool {
    let Ok(client) = reqwest::Client::builder()
        .timeout(std::time::Duration::from_millis(1500))
        .build()
    else {
        return false;
    };
    client
        .get(format!("{base}/models"))
        .send()
        .await
        .map(|r| r.status().is_success())
        .unwrap_or(false)
}

fn cli_detected(id: &str) -> bool {
    let Some(p) = providers::get(id) else {
        return false;
    };
    if p.kind != "cli" || p.command.is_empty() {
        return false;
    }
    let env: HashMap<String, String> = std::env::vars().collect();
    crate::app_code::detect_in_path(p.command, crate::updater::platform(), &env)
}

/// stt.js `usable`: can this speech engine answer now?
fn stt_usable(item: &Value, st: &Value, keys: &HashMap<String, String>) -> bool {
    let id = string(item.get("provider"));
    match id.as_str() {
        "chrome" => true,
        // the native dictation and the whisper engine are not ported yet
        "windows" | "apple" | "local" => false,
        "gemini" => keys.get("GEMINI_API_KEY").is_some_and(|k| !k.is_empty()),
        _ => {
            let base = chain::base_of_item(item);
            if base.is_empty() {
                return false;
            }
            !chain::key_for("chat", item, keys, st).is_empty() || is_local_url(&base)
        }
    }
}

/// server.js `itemUsable`: the chat lists only need a key, the speech engines go through stt.
fn item_usable(usage: &str, item: &Value, st: &Value, keys: &HashMap<String, String>) -> bool {
    let kind = chain::kind_of(usage);
    if kind != "chat" {
        return stt_usable(item, st, keys);
    }
    let id = string(item.get("provider"));
    if id == "gemini" {
        return keys.get("GEMINI_API_KEY").is_some_and(|k| !k.is_empty());
    }
    if !chain::key_for("chat", item, keys, st).is_empty() {
        return true;
    }
    providers::get(&id).map(|p| p.key_optional).unwrap_or(false)
}

/// Is this service's key refused for one address? (a "key" state on any of its list items)
fn refused_provider(
    id: &str,
    url: &str,
    st: &Value,
    keys: &HashMap<String, String>,
    states: &chain::States,
    ollama_base: &str,
) -> bool {
    chain::LISTS.iter().any(|u| {
        let list: Vec<Value> = st
            .get("chains")
            .and_then(|c| c.get(u))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        list.iter().any(|i| {
            if string(i.get("provider")) != id {
                return false;
            }
            if !url.is_empty() {
                let saved = string(i.get("baseUrl"));
                let saved = if saved.is_empty() && id == "ollama" {
                    ollama_base.to_owned()
                } else {
                    saved
                };
                if saved != url {
                    return false;
                }
            }
            let print = chain::fingerprint(&chain::key_for(u, i, keys, st));
            string(states.get(i, &print).get("reason")) == "key"
        })
    })
}

#[allow(clippy::too_many_arguments)]
/// One entry per saved address of "custom" and "ollama", each with its own key state (#284).
fn instances_of_provider(
    id: &str,
    st: &Value,
    keys: &HashMap<String, String>,
    states: &chain::States,
    ollama_urls: &[String],
    ollama_up: &HashMap<String, bool>,
    ollama_base: &str,
    usage_count: &mut Usage,
) -> Vec<Value> {
    let urls: Vec<String> = if id == "ollama" {
        ollama_urls.to_vec()
    } else {
        st.get("endpoints")
            .and_then(|e| e.get("custom"))
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|x| string(Some(x))).collect())
            .unwrap_or_default()
    };
    urls.iter()
        .map(|base_url| {
            let item_url = if id == "ollama" && base_url == ollama_base {
                ""
            } else {
                base_url.as_str()
            };
            let item = json!({ "provider": id, "model": "", "baseUrl": item_url });
            let has_key = !chain::key_for("chat", &item, keys, st).is_empty()
                || (id == "ollama"
                    && keys.get("OLLAMA_API_KEY").is_some_and(|k| !k.is_empty()));
            json!({
                "baseUrl": base_url,
                "host": chain::host_of(&item),
                "hasKey": has_key,
                "usage": usage_count.today(id, item_url),
                "limits": st.get("aiLimits").and_then(|l| l.get(usage::limit_key(id, item_url, ""))).cloned().unwrap_or(Value::Null),
                "modelLimits": usage::model_limits(st.get("aiLimits"), id, item_url),
                "detected": id == "ollama" && ollama_up.get(base_url).copied().unwrap_or(false),
                "keyState": if refused_provider(id, base_url, st, keys, states, ollama_base) { "refused" } else if has_key { "ok" } else { "none" },
            })
        })
        .collect()
}

/// The whole Settings > AI screen.
pub async fn ai_state(data_dir: &Path) -> Value {
    let st = read_settings(data_dir);
    let keys = read_keys(data_dir);
    let states = chain::states_for(data_dir);
    let mut usage_count = Usage::new(data_dir);
    let local = local_status();
    let ollama_base = providers::get("ollama")
        .map(|p| p.base.to_owned())
        .unwrap_or_default();

    let key_print = |usage_kind: &str, item: &Value| {
        chain::fingerprint(&chain::key_for(usage_kind, item, &keys, &st))
    };
    let chains_of = |u: &str| -> Vec<Value> {
        st.get("chains")
            .and_then(|c| c.get(u))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    // an Ollama item without address is the default one
    let refused = |id: &str, url: &str| -> bool {
        refused_provider(id, url, &st, &keys, &states, &ollama_base)
    };
    // One entry per saved address of "custom" and "ollama", each with its own key state (#284).
    let mut ollama_urls: Vec<String> = st
        .get("endpoints")
        .and_then(|e| e.get("ollama"))
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|x| string(Some(x))).collect())
        .unwrap_or_default();
    if chain::LISTS.iter().any(|u| {
        chains_of(u)
            .iter()
            .any(|i| string(i.get("provider")) == "ollama" && string(i.get("baseUrl")).is_empty())
    }) && !ollama_urls.contains(&ollama_base)
    {
        ollama_urls.push(ollama_base.clone());
    }
    let mut probe_urls: Vec<String> = ollama_urls.clone();
    if !probe_urls.contains(&ollama_base) {
        probe_urls.push(ollama_base.clone());
    }
    let mut ollama_up: HashMap<String, bool> = HashMap::new();
    for u in &probe_urls {
        let up = ollama_detected(u).await;
        ollama_up.insert(u.clone(), up);
    }
    if ollama_up.get(&ollama_base).copied().unwrap_or(false) && !ollama_urls.contains(&ollama_base)
    {
        ollama_urls.push(ollama_base.clone());
    }
    let instances_of = |id: &str, usage_count: &mut Usage| -> Vec<Value> {
        instances_of_provider(
            id,
            &st,
            &keys,
            &states,
            &ollama_urls,
            &ollama_up,
            &ollama_base,
            usage_count,
        )
    };

    let mut list: Vec<Value> = Vec::new();
    for p in providers::PROVIDERS.iter() {
        let id = p.id;
        let instances = if INSTANCE_IDS.contains(&id) {
            Some(instances_of(id, &mut usage_count))
        } else {
            None
        };
        let has_key = match &instances {
            Some(x) => x
                .iter()
                .any(|i| i.get("hasKey").and_then(Value::as_bool) == Some(true)),
            None => !p.key_name.is_empty() && keys.get(p.key_name).is_some_and(|k| !k.is_empty()),
        };
        let detected = if id == "ollama" {
            instances.as_ref().is_some_and(|x| {
                x.iter()
                    .any(|i| i.get("detected").and_then(Value::as_bool) == Some(true))
            })
        } else {
            cli_detected(id)
        };
        let configured = match &instances {
            Some(x) => !x.is_empty(),
            None => {
                if p.kind == "cli" {
                    chain::LISTS
                        .iter()
                        .any(|u| chains_of(u).iter().any(|i| string(i.get("provider")) == id))
                } else {
                    has_key
                }
            }
        };
        let base = url_of(&st, id);
        let mut entry = Map::new();
        match &instances {
            Some(x) => {
                entry.insert("instances".to_owned(), Value::Array(x.clone()));
            }
            None => {
                entry.insert("usage".to_owned(), json!(usage_count.today(id, "")));
                entry.insert(
                    "limits".to_owned(),
                    st.get("aiLimits")
                        .and_then(|l| l.get(usage::limit_key(id, "", "")))
                        .cloned()
                        .unwrap_or(Value::Null),
                );
                entry.insert(
                    "modelLimits".to_owned(),
                    usage::model_limits(st.get("aiLimits"), id, ""),
                );
            }
        }
        entry.insert("id".to_owned(), json!(id));
        entry.insert("name".to_owned(), json!(p.name));
        entry.insert("short".to_owned(), json!(p.short));
        entry.insert("keyHelp".to_owned(), json!(p.key_help));
        entry.insert("keyOptional".to_owned(), json!(p.key_optional));
        entry.insert("needsUrl".to_owned(), json!(p.needs_url));
        entry.insert("free".to_owned(), json!(p.free));
        entry.insert("defaultUrl".to_owned(), json!(p.base));
        entry.insert("baseUrl".to_owned(), json!(base));
        entry.insert(
            "host".to_owned(),
            json!(chain::host_of(
                &json!({ "provider": id, "model": "", "baseUrl": base })
            )),
        );
        entry.insert("local".to_owned(), json!(id == "ollama"));
        entry.insert("hasKey".to_owned(), json!(has_key));
        entry.insert("detected".to_owned(), json!(detected));
        entry.insert("configured".to_owned(), json!(configured));
        entry.insert(
            "keyState".to_owned(),
            json!(if refused(id, "") {
                "refused"
            } else if has_key {
                "ok"
            } else {
                "none"
            }),
        );
        entry.insert(
            "usages".to_owned(),
            json!(chain::USAGES
                .iter()
                .filter(|u| chain::compatible(u, id))
                .collect::<Vec<_>>()),
        );
        // OpenRouter's credit is a network call: not ported
        entry.insert("credit".to_owned(), Value::Null);
        list.push(Value::Object(entry));
    }
    let engine_name = |id: &str| chain::engine_name(id);
    list.push(json!({
        "id": "chrome", "name": engine_name("chrome").0, "short": engine_name("chrome").1,
        "local": true, "hasKey": false, "detected": true, "configured": true,
        "keyState": "none", "usages": ["dictation"], "host": "", "credit": Value::Null,
    }));
    list.push(json!({
        "id": "local", "name": engine_name("local").0, "short": engine_name("local").1,
        "local": true, "hasKey": false,
        "detected": local.get("installed").and_then(Value::as_bool) == Some(true),
        "configured": local.get("installed").and_then(Value::as_bool) == Some(true),
        "installable": local.get("supported").and_then(Value::as_bool) == Some(true),
        "keyState": "none", "usages": ["dictation", "transcription"], "host": "", "credit": Value::Null,
    }));
    for id in ["windows", "apple"] {
        if chain::compatible("dictation", id) {
            list.push(json!({
                "id": id, "name": engine_name(id).0, "short": engine_name(id).1,
                "local": id == "windows", "hasKey": false,
                // the native dictation is not ported
                "detected": false, "configured": true,
                "keyState": "none", "usages": ["dictation"], "host": "", "credit": Value::Null,
            }));
        }
    }

    let view = |u: &str| -> Vec<Value> {
        chains_of(u)
            .iter()
            .map(|i| {
                let mut o = i.as_object().cloned().unwrap_or_default();
                o.insert("label".to_owned(), json!(chain::label_of(i)));
                o.insert("host".to_owned(), json!(chain::host_of(i)));
                o.insert("local".to_owned(), json!(chain::is_local(i)));
                o.insert("ready".to_owned(), json!(item_usable(u, i, &st, &keys)));
                o.insert("state".to_owned(), states.get(i, &key_print(u, i)));
                o.insert("paid".to_owned(), json!(states.paid(i, &key_print(u, i))));
                Value::Object(o)
            })
            .collect()
    };
    let mut chains = Map::new();
    for u in chain::USAGES {
        chains.insert(u.to_owned(), Value::Array(view(u)));
    }
    let mut apps = Map::new();
    for app in chain::APP_IDS {
        apps.insert(app.to_owned(), Value::Array(view(app)));
    }

    // The models that can be added: the defaults of every configured service.
    let mut compatible: Map<String, Value> = Map::new();
    for u in chain::USAGES {
        compatible.insert(u.to_owned(), json!([]));
    }
    let mut push = |u: &str, item: Value| {
        if let Some(arr) = compatible.get_mut(u).and_then(Value::as_array_mut) {
            arr.push(item);
        }
    };
    for prov in &list {
        if prov.get("configured").and_then(Value::as_bool) != Some(true) {
            continue;
        }
        let id = string(prov.get("id"));
        let usages: Vec<String> = prov
            .get("usages")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|x| string(Some(x))).collect())
            .unwrap_or_default();
        for u in usages {
            if ["chrome", "local", "windows", "apple"].contains(&id.as_str()) {
                let item = json!({ "provider": id, "model": "" });
                let label = chain::label_of(&item);
                push(&u, json!({ "provider": id, "model": "", "label": label }));
                continue;
            }
            let instances: Vec<Value> = prov
                .get("instances")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_else(|| vec![json!({ "baseUrl": "" })]);
            for inst in instances {
                let base_url = string(inst.get("baseUrl"));
                let item_url = if id == "ollama" && base_url == ollama_base {
                    ""
                } else {
                    base_url.as_str()
                };
                for model in catalog(&id, &u) {
                    let item = if item_url.is_empty() {
                        json!({ "provider": id, "model": model })
                    } else {
                        json!({ "provider": id, "model": model, "baseUrl": item_url })
                    };
                    let label = chain::label_of(&item);
                    let paid = states.paid(&item, &key_print(&u, &item));
                    push(
                        &u,
                        json!({
                            "provider": id,
                            "model": model,
                            "label": label,
                            "paid": paid,
                            "baseUrl": item_url,
                        }),
                    );
                }
            }
        }
    }

    json!({
        "providers": list,
        "chains": Value::Object(chains),
        "apps": Value::Object(apps),
        "compatible": Value::Object(compatible),
        "local": local,
    })
}

/// The apps' model lists (#309): `{ app, compatible }` or `{ apps, compatible }`.
pub fn apps_state(ai: &Value, only: &str) -> Value {
    let compatible = json!({
        "chat": ai.get("compatible").and_then(|c| c.get("chat")).cloned().unwrap_or_else(|| json!([])),
        "transcription": ai.get("compatible").and_then(|c| c.get("transcription")).cloned().unwrap_or_else(|| json!([])),
    });
    let view = |app: &(&str, &str, bool, bool)| -> Value {
        let (id, name, images, transcription) = *app;
        let mut o = json!({
            "id": id,
            "name": name,
            "models": ai.get("apps").and_then(|a| a.get(id)).cloned().unwrap_or_else(|| json!([])),
        });
        if let Some(map) = o.as_object_mut() {
            // only the flags this app has, like chain.js's APPS
            if images {
                map.insert("images".to_owned(), json!(true));
            }
            if transcription {
                map.insert("transcription".to_owned(), json!(true));
                map.insert(
                    "transcriptionModels".to_owned(),
                    ai.get("chains")
                        .and_then(|c| c.get("transcription"))
                        .cloned()
                        .unwrap_or_else(|| json!([])),
                );
            }
        }
        o
    };
    if !only.is_empty() {
        let app = chain::APPS.iter().find(|(id, ..)| *id == only);
        return json!({
            "app": app.map(view).unwrap_or(Value::Null),
            "compatible": compatible,
        });
    }
    json!({
        "apps": chain::APPS.iter().map(view).collect::<Vec<_>>(),
        "compatible": compatible,
    })
}

/// `PUT /api/ai/chains`: each app keeps its own list; the global list belongs to dictation.
pub async fn save_chains(data_dir: &Path, body: &Value) -> Value {
    if body.get("chat").is_some() {
        return json!({ "error": "La liste de conversation se règle dans les apps." });
    }
    let mut chains = Map::new();
    let mut kinds: Vec<&str> = vec!["dictation"];
    kinds.extend(chain::APP_IDS);
    for u in kinds {
        let Some(v) = body.get(u) else {
            continue;
        };
        if !v.is_array() {
            return json!({ "error": "Liste de modèles invalide." });
        }
        let list = chain::normalize_list(u, Some(v));
        if list.is_empty() {
            return json!({ "error": "Garde au moins un modèle dans chaque liste." });
        }
        chains.insert(u.to_owned(), Value::Array(list));
    }
    let states = chain::states_for(data_dir);
    states.clear_models();
    crate::settings::save_settings(data_dir, &json!({ "chains": Value::Object(chains) }));
    let mut out = json!({ "ok": true });
    merge(&mut out, ai_state(data_dir).await);
    out
}

/// `PUT /api/ai/limits`: the quota a service announced, per address and model.
pub async fn save_limits(data_dir: &Path, body: &Value) -> Value {
    let id = string(body.get("provider"));
    let Some(p) = providers::get(&id) else {
        return json!({ "error": "Fournisseur inconnu." });
    };
    let cleaned = crate::js::clean_url(&string(body.get("baseUrl")));
    let url = if id == "ollama" && cleaned == p.base {
        String::new()
    } else {
        cleaned
    };
    let st = read_settings(data_dir);
    let mut ai_limits = st
        .get("aiLimits")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let limits = usage::clean_limits(Some(body));
    let key = usage::limit_key(&id, &url, string(body.get("model")).trim());
    if limits.is_null() {
        ai_limits.remove(&key);
    } else {
        ai_limits.insert(key, limits);
    }
    crate::settings::save_settings(data_dir, &json!({ "aiLimits": Value::Object(ai_limits) }));
    let mut out = json!({ "ok": true });
    merge(&mut out, ai_state(data_dir).await);
    out
}

/// `PUT /api/apps/<id>/models`: each list given replaces the saved one (none may end up empty).
pub async fn save_app_models(data_dir: &Path, id: &str, body: &Value) -> Value {
    let Some(app) = chain::APPS.iter().find(|(a, ..)| *a == id) else {
        return json!({ "error": "App inconnue." });
    };
    let mut chains = Map::new();
    for (field, list) in [("models", id), ("transcriptionModels", "transcription")] {
        let Some(v) = body.get(field) else {
            continue;
        };
        if field == "transcriptionModels" && !app.3 {
            return json!({ "error": "Cette app n'a pas de transcription." });
        }
        if !v.is_array() {
            return json!({ "error": "Liste de modèles invalide." });
        }
        let clean = chain::normalize_list(list, Some(v));
        if clean.is_empty() {
            return json!({ "error": "Garde au moins un modèle dans chaque liste." });
        }
        chains.insert(list.to_owned(), Value::Array(clean));
    }
    let states = chain::states_for(data_dir);
    states.clear_models();
    crate::settings::save_settings(data_dir, &json!({ "chains": Value::Object(chains) }));
    let mut out = json!({ "ok": true });
    merge(&mut out, apps_state(&ai_state(data_dir).await, id));
    out
}

/// `GET /api/engines`: the engine of each usage and whether it can answer now.
pub async fn engines_state(data_dir: &Path) -> Value {
    let st = read_settings(data_dir);
    let keys = read_keys(data_dir);
    let head_of = |u: &str| -> Option<Value> {
        st.get("chains")
            .and_then(|c| c.get(u))
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .cloned()
    };
    let engine_of = |u: &str, key_name: &str| -> Value {
        let ready = st
            .get("chains")
            .and_then(|c| c.get(u))
            .and_then(Value::as_array)
            .map(|list| list.iter().any(|i| item_usable(u, i, &st, &keys)))
            .unwrap_or(false);
        json!({
            "engine": string(st.get(format!("{u}Engine"))),
            "baseUrl": string(st.get(format!("{u}BaseUrl"))),
            "model": string(st.get(format!("{u}Model"))),
            "hasKey": keys.get(key_name).is_some_and(|k| !k.is_empty()),
            "ready": ready,
        })
    };
    json!({
        "transcription": engine_of("transcription", "TRANSCRIPTION_API_KEY"),
        "dictation": engine_of("dictation", "DICTATION_API_KEY"),
        "chat": {
            "provider": string(st.get("provider")),
            "ready": head_of("dialogue")
                .map(|h| item_usable("chat", &h, &st, &keys))
                .unwrap_or(false),
        },
        "local": local_status(),
    })
}

fn merge(into: &mut Value, other: Value) {
    if let (Some(a), Some(b)) = (into.as_object_mut(), other.as_object()) {
        for (k, v) in b {
            a.insert(k.clone(), v.clone());
        }
    }
}

fn key_re() -> &'static regex::Regex {
    crate::regex_once::optional_regex(r"^[\x21-\x7e]{8,400}$").unwrap()
}

fn url_re() -> &'static regex::Regex {
    crate::regex_once::optional_regex(r"^https?://").unwrap()
}

fn clean_url(raw: &str) -> String {
    let s = raw.trim();
    if url_re().is_match(s) {
        s.trim_end_matches('/').to_owned()
    } else {
        String::new()
    }
}

/// The answer of a route that changes the AI settings: `{ ok: true, ...aiState }` (server.js).
async fn with_ai(data_dir: &Path, mut base: Value) -> Value {
    let ai = ai_state(data_dir).await;
    merge(&mut base, ai);
    base
}

/// Puts the default models of a service at the end of each chat list (server.js `addProvider`).
async fn add_defaults(data_dir: &Path, st: &Value, items: &[Value]) -> Value {
    let mut chains = Map::new();
    for app in chain::APP_IDS {
        let list = st
            .get("chains")
            .and_then(|c| c.get(app))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let normalized = chain::normalize_list(app, Some(&Value::Array(items.to_vec())));
        chains.insert(app.to_owned(), json!(chain::with_items(&list, &normalized)));
    }
    crate::settings::save_settings(data_dir, &json!({ "chains": chains }));
    with_ai(data_dir, json!({ "ok": true })).await
}

/// Adds a service: saves and tests its key, then puts its default models in the lists (server.js `addProvider`).
pub async fn add_provider(data_dir: &Path, body: &Value) -> Value {
    let id = {
        let a = string(body.get("id"));
        if a.is_empty() {
            string(body.get("provider"))
        } else {
            a
        }
    };
    let st = read_settings(data_dir);
    let keys = read_keys(data_dir);
    if id == "local" {
        if !local_status()
            .get("installed")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            return json!({ "error": "La transcription sur ce PC n'est pas encore installée : ouvre les réglages pour l'installer." });
        }
        let items = vec![json!({ "provider": "local", "model": "" })];
        let mut chains = Map::new();
        for app in ["transcription", "dictation"] {
            let list = st
                .get("chains")
                .and_then(|c| c.get(app))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            chains.insert(app.to_owned(), json!(chain::with_items(&list, &items)));
        }
        crate::settings::save_settings(data_dir, &json!({ "chains": chains }));
        return with_ai(data_dir, json!({ "ok": true })).await;
    }
    let Some(p) = providers::get(&id) else {
        return json!({ "error": "Fournisseur inconnu." });
    };
    let states = chain::states_for(data_dir);
    if p.kind == "cli" {
        let env: HashMap<String, String> = std::env::vars().collect();
        if !crate::app_code::detect_in_path(p.command, crate::updater::platform(), &env) {
            return json!({ "error": format!("{} : le CLI « {} » n'est pas installé sur cet ordinateur. Installe-le, connecte-toi une fois dans le terminal, puis réessaie.", p.name, p.command) });
        }
        states.clear_provider(&id);
        let items: Vec<Value> = chain::chat_defaults(&id)
            .iter()
            .map(|m| json!({ "provider": id, "model": m }))
            .collect();
        return add_defaults(data_dir, &st, &items).await;
    }
    let key = string(body.get("key")).trim().to_owned();
    if !key.is_empty() && !key_re().is_match(&key) {
        return json!({ "error": "Cette clé ne ressemble pas à une clé d'API (copie-la en entier, sans espace)." });
    }
    let base_raw = string(body.get("baseUrl"));
    if !base_raw.is_empty() && !url_re().is_match(&base_raw) {
        return json!({ "error": "Cette adresse n'est pas valide." });
    }
    let base = clean_url(&base_raw);
    let use_key = if !key.is_empty() {
        key.clone()
    } else {
        keys.get(p.key_name).cloned().unwrap_or_default()
    };
    if use_key.is_empty() && !p.key_optional {
        return json!({ "error": format!("Colle ta clé {}.", p.name) });
    }
    if providers::list_models(&id, &base, &use_key, false)
        .await
        .is_err()
    {
        return json!({ "error": format!("Impossible de joindre {}.", p.name) });
    }
    if !key.is_empty() {
        crate::keys::save_key(data_dir, p.key_name, &key);
    }
    states.clear_provider(&id);
    let items: Vec<Value> = chain::chat_defaults(&id)
        .iter()
        .map(|m| json!({ "provider": id, "model": m }))
        .collect();
    add_defaults(data_dir, &st, &items).await
}

/// Tries a paid model of a service with the user's key (server.js `checkPaidPlan`).
pub async fn check_paid_plan(data_dir: &Path, body: &Value) -> Value {
    let id = string(body.get("provider"));
    let Some(p) = providers::get(&id) else {
        return json!({ "error": "Fournisseur inconnu." });
    };
    // only Gemini and Groq have paid models to try
    if id != "gemini" && id != "groq" {
        return json!({ "error": "Fournisseur inconnu." });
    }
    let key = read_keys(data_dir)
        .get(p.key_name)
        .cloned()
        .unwrap_or_default();
    if key.is_empty() {
        return json!({ "error": "Ajoute d'abord la clé de ce service." });
    }
    let catalog = if id == "gemini" {
        providers::gemini_models(&key).await
    } else {
        providers::list_models(&id, "", &key, false)
            .await
            .unwrap_or_default()
    };
    let Some(model) = catalog
        .iter()
        .map(|m| string(m.get("id")))
        .find(|m| providers::paid_only(&id, m))
    else {
        return json!({ "error": "Aucun modèle payant à essayer pour ce service." });
    };
    let ok = try_paid(&id, p, &key, &model).await;
    let message = if ok {
        "✓ Ta clé a accès aux modèles payants."
    } else {
        "Ta clé n'a pas accès aux modèles payants : elle reste sur l'offre gratuite."
    };
    let mut out = json!({ "ok": ok, "message": message });
    merge(&mut out, ai_state(data_dir).await);
    out
}

async fn try_paid(id: &str, p: &providers::ProviderDef, key: &str, model: &str) -> bool {
    let client = reqwest::Client::new();
    let req = if id == "gemini" {
        client
            .post(format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
                model
            ))
            .header("x-goog-api-key", key)
            .json(&json!({
                "contents": [{ "role": "user", "parts": [{ "text": "ok" }] }],
                "generationConfig": { "maxOutputTokens": 1 }
            }))
    } else {
        client
            .post(format!("{}/chat/completions", p.base))
            .header("Content-Type", "application/json")
            .header("Authorization", format!("Bearer {key}"))
            .json(&json!({
                "model": model,
                "messages": [{ "role": "user", "content": "ok" }],
                "max_tokens": 1
            }))
    };
    matches!(
        req.timeout(std::time::Duration::from_secs(20)).send().await,
        Ok(r) if r.status().is_success()
    )
}

/// Removes a service: its key and its models from the lists (server.js `removeProvider`).
pub async fn remove_provider(data_dir: &Path, id: &str, base_url: &str) -> Value {
    let p = providers::get(id);
    if p.is_none() && id != "local" {
        return json!({ "error": "Fournisseur inconnu." });
    }
    let st = read_settings(data_dir);
    let base = clean_url(base_url);
    if !base.is_empty() && INSTANCE_IDS.contains(&id) {
        if id == "custom" {
            crate::keys::remove_key(data_dir, &chain::custom_key_name(&base));
        }
        let left: Vec<Value> = st
            .get("endpoints")
            .and_then(|e| e.get(id))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|u| string(Some(u)) != base)
            .collect();
        let chains = st.get("chains").cloned().unwrap_or_else(|| json!({}));
        let ollama_base = providers::get("ollama").map(|o| o.base).unwrap_or("");
        let without = chain::without_instance(
            &chains,
            id,
            &base,
            if id == "ollama" { ollama_base } else { "" },
        );
        let mut endpoints = st
            .get("endpoints")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        endpoints.insert(id.to_owned(), json!(left));
        crate::settings::save_settings(
            data_dir,
            &json!({ "chains": without, "endpoints": endpoints }),
        );
        chain::states_for(data_dir).clear_provider(id);
        return with_ai(data_dir, json!({ "ok": true })).await;
    }
    if id == "custom" {
        for u in st
            .get("endpoints")
            .and_then(|e| e.get("custom"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            crate::keys::remove_key(data_dir, &chain::custom_key_name(&string(Some(&u))));
        }
    }
    if let Some(p) = p {
        crate::keys::remove_key(data_dir, p.key_name);
    }
    let chains = st.get("chains").cloned().unwrap_or_else(|| json!({}));
    let without = chain::without_provider(&chains, id);
    crate::settings::save_settings(data_dir, &json!({ "chains": without }));
    chain::states_for(data_dir).clear_provider(id);
    with_ai(data_dir, json!({ "ok": true })).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_ai_screen_without_any_key() {
        let d = std::env::temp_dir().join(format!("jarvis-ai-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let ai = futures_lite_block(ai_state(&d));
        assert!(ai["providers"].as_array().unwrap().len() >= 10);
        assert!(ai["providers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == "gemini" && p["keyState"] == "none"));
        assert!(!ai["apps"]["dialogue"].as_array().unwrap().is_empty());
        assert!(ai["chains"]["chat"].as_array().is_some());
        assert_eq!(ai["local"]["installed"], false);
        let apps = apps_state(&ai, "");
        assert_eq!(apps["apps"].as_array().unwrap().len(), 4);
        let _ = std::fs::remove_dir_all(&d);
    }

    fn futures_lite_block<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(fut)
    }
}
