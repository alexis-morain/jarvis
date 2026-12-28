// Settings > AI (server.js `aiState`, `appView`, `appsState`): the services, their keys, their
// catalogues, the apps' model lists and the models that can be added.
// The model catalogues are asked to the services and kept for a while.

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

/// A local address ("127.", "localhost", "[::1]").
fn is_local_url(url: &str) -> bool {
    crate::regex_once::optional_regex(r"^(127\.|localhost$|\[::1\]$)")
        .unwrap()
        .is_match(crate::providers::hostname_of(url).as_str())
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
/// The models a service offers for a usage: the usual ones, then what it lists. Kept 30 minutes, they rarely change.
async fn catalog(id: &str, usage_kind: &str, base_url: &str, key: &str) -> Vec<String> {
    type Cache = HashMap<String, (std::time::Instant, bool, Vec<String>)>;
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Cache>> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    // no service lists its voices or live models in a usable way: the usual ones are offered
    if usage_kind == "tts" || usage_kind == "live" {
        return usual_models(id, usage_kind);
    }
    let k = [id, usage_kind, base_url, key].join("|");
    if let Some((at, full, list)) = cache.lock().unwrap().get(&k) {
        if at.elapsed().as_secs() < if *full { 1800 } else { 60 } {
            return list.clone();
        }
    }
    let audio = usage_kind != "chat";
    let found: Vec<Value> = if id == "gemini" {
        if key.is_empty() {
            Vec::new()
        } else {
            providers::gemini_models(key).await
        }
    } else {
        let ask = providers::list_models(id, base_url, key, audio);
        tokio::time::timeout(std::time::Duration::from_secs(8), ask)
            .await
            .unwrap_or_else(|_| Ok(Vec::new()))
            .unwrap_or_default()
    };
    let mut list = usual_models(id, usage_kind);
    for m in &found {
        let m = string(m.get("id"));
        if !list.contains(&m) && (id != "gemini" || !audio || m.contains("flash")) {
            list.push(m);
        }
    }
    let entry = (std::time::Instant::now(), !found.is_empty(), list.clone());
    cache.lock().unwrap().insert(k, entry);
    list
}

/// OpenRouter's remaining credit and free requests of the day, shown with its models. Kept 5 minutes.
async fn openrouter_credit(key: &str) -> Value {
    static CACHE: std::sync::Mutex<Option<(std::time::Instant, String, Value)>> =
        std::sync::Mutex::new(None);
    if let Some((at, k, v)) = &*CACHE.lock().unwrap() {
        if k == key && at.elapsed().as_secs() < 300 {
            return v.clone();
        }
    }
    let ask = async {
        let res = reqwest::Client::new()
            .get("https://openrouter.ai/api/v1/key")
            .bearer_auth(key)
            .timeout(std::time::Duration::from_secs(8))
            .send()
            .await
            .ok()?;
        res.error_for_status().ok()?.json::<Value>().await.ok()
    };
    let credit = ask.await.map_or(Value::Null, |v| credit_of(&v["data"]));
    let entry = (std::time::Instant::now(), key.to_owned(), credit.clone());
    *CACHE.lock().unwrap() = Some(entry);
    credit
}

fn credit_of(d: &Value) -> Value {
    let number = |v: &Value| v.is_number().then(|| v.clone());
    json!({
        "limit": number(&d["limit"]),
        "remaining": number(&d["limit_remaining"]),
        "usage": number(&d["usage"]),
        "freeTier": d["is_free_tier"] == json!(true),
        "freeRequestsLeft": number(&d["free_model_daily_requests"]["remaining"]),
    })
}

fn usual_models(id: &str, usage_kind: &str) -> Vec<String> {
    chain::defaults_for(usage_kind, id)
        .iter()
        .map(|s| (*s).to_owned())
        .collect()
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
fn stt_usable(data_dir: &Path, item: &Value, st: &Value, keys: &HashMap<String, String>) -> bool {
    let id = string(item.get("provider"));
    match id.as_str() {
        "chrome" => false,
        "system" => true,
        "windows" | "apple" => crate::native_speech::ready(&id),
        "local" => crate::local_engine::installed(data_dir),
        "gemini" => !chain::key_for("transcription", item, keys, st).is_empty(),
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
pub fn item_usable(
    data_dir: &Path,
    usage: &str,
    item: &Value,
    st: &Value,
    keys: &HashMap<String, String>,
) -> bool {
    let kind = chain::kind_of(usage);
    if kind != "chat" {
        return stt_usable(data_dir, item, st, keys);
    }
    let id = string(item.get("provider"));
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
    let local = crate::local_engine::status(data_dir);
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
        let accounts = chain::accounts_of(id, &keys);
        let has_key = match &instances {
            Some(x) => x
                .iter()
                .any(|i| i.get("hasKey").and_then(Value::as_bool) == Some(true)),
            None => !accounts.is_empty(),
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
        // #625: the accounts that have a key; account n >= 2 keeps its key in <NAME>_API_KEY_n
        entry.insert("accounts".to_owned(), json!(accounts));
        entry.insert("multiAccount".to_owned(), json!(chain::has_accounts(id)));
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
        let credit = if id == "openrouter" && has_key {
            openrouter_credit(keys.get(p.key_name).map_or("", String::as_str)).await
        } else {
            Value::Null
        };
        entry.insert("credit".to_owned(), credit);
        list.push(Value::Object(entry));
    }
    let engine_name = |id: &str| chain::engine_name(id);
    // the voice of the system: always there, the first one the text-to-speech list starts with
    list.push(json!({
        "id": "system", "name": engine_name("system").0, "short": engine_name("system").1,
        "local": true, "hasKey": false, "detected": true, "configured": true, "accounts": [],
        "keyState": "none", "usages": ["tts"], "host": "", "credit": Value::Null,
    }));
    list.push(json!({
        "id": "local", "name": engine_name("local").0, "short": engine_name("local").1,
        "local": true, "hasKey": false,
        "detected": local.get("installed").and_then(Value::as_bool) == Some(true),
        "configured": local.get("installed").and_then(Value::as_bool) == Some(true),
        "installable": local.get("supported").and_then(Value::as_bool) == Some(true),
        "keyState": "none", "usages": ["dictation", "transcription", "live"], "host": "", "credit": Value::Null,
        "accounts": [],
    }));
    if let Some(id) = chain::system_dictation() {
        list.push(json!({
            "id": id, "name": engine_name(id).0, "short": engine_name(id).1,
            "local": true, "hasKey": false,
            "detected": crate::native_speech::ready(id), "configured": true, "accounts": [],
            "keyState": "none", "usages": ["dictation"], "host": "", "credit": Value::Null,
        }));
    }

    let view = |u: &str| -> Vec<Value> {
        chains_of(u)
            .iter()
            .map(|i| {
                let mut o = i.as_object().cloned().unwrap_or_default();
                o.insert("label".to_owned(), json!(chain::label_of(i)));
                o.insert("host".to_owned(), json!(chain::host_of(i)));
                o.insert("local".to_owned(), json!(chain::is_local(i)));
                o.insert(
                    "ready".to_owned(),
                    json!(item_usable(data_dir, u, i, &st, &keys)),
                );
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

    // The models that can be added: the defaults of every configured service.
    let mut compatible: Map<String, Value> = Map::new();
    for u in chain::USAGES {
        compatible.insert(u.to_owned(), json!([]));
    }
    // every service is asked at the same time, the answers are taken below in the order of the list
    let mut asked: HashMap<String, tokio::task::JoinHandle<Vec<String>>> = HashMap::new();
    for prov in &list {
        let id = string(prov.get("id"));
        let Some(p) = providers::get(&id) else {
            continue;
        };
        if prov.get("configured").and_then(Value::as_bool) != Some(true) {
            continue;
        }
        let bases: Vec<String> = match prov.get("instances").and_then(Value::as_array) {
            Some(a) => a.iter().map(|i| string(i.get("baseUrl"))).collect(),
            None => vec![String::new()],
        };
        // the catalogue is asked with the first account that has a key: every account sees the same models
        let first_key = chain::accounts_of(&id, &keys)
            .first()
            .map(|n| {
                keys.get(&chain::account_key_name(p.key_name, *n))
                    .cloned()
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        for u in chain::USAGES.iter().filter(|u| chain::compatible(u, &id)) {
            for base in &bases {
                let key = if id == "custom" {
                    let item = json!({ "provider": "custom", "model": "", "baseUrl": base });
                    chain::key_for("chat", &item, &keys, &st)
                } else {
                    first_key.clone()
                };
                let (id, u, base) = (id.clone(), (*u).to_owned(), base.clone());
                asked.insert(
                    [id.as_str(), &u, &base].join("|"),
                    tokio::spawn(async move { catalog(&id, &u, &base, &key).await }),
                );
            }
        }
    }
    let mut models: HashMap<String, Vec<String>> = HashMap::new();
    for (k, job) in asked {
        models.insert(k, job.await.unwrap_or_default());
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
        // one entry per account; account 1 has no "account" field
        let accounts: Vec<u64> = prov
            .get("accounts")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_u64).collect())
            .filter(|a: &Vec<u64>| !a.is_empty())
            .unwrap_or_else(|| vec![1]);
        for u in usages {
            if chain::engine_only(&id) {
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
                let known = [id.as_str(), &u, &base_url].join("|");
                for model in models.remove(&known).unwrap_or_default() {
                    for account in &accounts {
                        let mut item = if item_url.is_empty() {
                            json!({ "provider": id, "model": model })
                        } else {
                            json!({ "provider": id, "model": model, "baseUrl": item_url })
                        };
                        if *account > 1 {
                            item["account"] = json!(account);
                        }
                        let label = chain::label_of(&item);
                        let paid = states.paid(&item, &key_print(&u, &item));
                        let mut entry = json!({
                            "provider": id,
                            "model": model,
                            "label": label,
                            "paid": paid,
                            "baseUrl": item_url,
                        });
                        if *account > 1 {
                            entry["account"] = json!(account);
                        }
                        push(&u, entry);
                    }
                }
            }
        }
    }

    json!({
        "providers": list,
        "chains": Value::Object(chains),
        "compatible": Value::Object(compatible),
        "dictationSystem": st.get("dictationSystem").and_then(Value::as_bool) == Some(true),
        "systemDictation": system_dictation(&st),
        "liveFor": st.get("liveFor").cloned().unwrap_or_else(|| json!({ "meetings": false, "assistant": false })),
        "local": local,
    })
}

/// The system's dictation tool (#625): `{ available, os, languageMissing }`. Under Windows,
/// `languageMissing`: no recognizer for the language of Nemos.
fn system_dictation(st: &Value) -> Value {
    let os = match chain::system_dictation() {
        Some("windows") => "windows",
        Some(_) => "macos",
        None => "linux",
    };
    let available = chain::system_dictation().is_some_and(crate::native_speech::ready);
    let language_missing =
        os == "windows" && !crate::native_speech::has_language(&string(st.get("language")));
    json!({ "available": available, "os": os, "languageMissing": language_missing })
}

/// The apps (#309): `{ app }` or `{ apps }`. They have no model list of their own anymore (#625):
/// every app follows the lists of Settings > AI.
pub fn apps_state(only: &str) -> Value {
    let view = |app: &(&str, &str, bool, bool)| -> Value {
        let (id, name, ..) = *app;
        json!({ "id": id, "name": name })
    };
    if !only.is_empty() {
        let app = chain::APPS.iter().find(|(id, ..)| *id == only);
        return json!({ "app": app.map(view).unwrap_or(Value::Null) });
    }
    json!({ "apps": chain::APPS.iter().map(view).collect::<Vec<_>>() })
}

/// `PUT /api/ai/chains`: the lists of each usage, and "Dicter avec l'outil du système". The dictation
/// list is computed and the apps have no list (#625): both are ignored.
pub async fn save_chains(data_dir: &Path, body: &Value) -> Value {
    let mut chains = Map::new();
    for u in chain::LISTS {
        let Some(v) = body.get(u) else {
            continue;
        };
        if !v.is_array() {
            return json!({ "error": "Liste de modèles invalide." });
        }
        let list = chain::normalize_list(u, Some(v));
        // the live transcription may stay without a model: it is then not offered
        if list.is_empty() && u != "live" {
            return json!({ "error": "Garde au moins un modèle dans chaque liste." });
        }
        chains.insert(u.to_owned(), Value::Array(list));
    }
    let mut patch = json!({ "chains": Value::Object(chains) });
    if let Some(on) = body.get("dictationSystem").and_then(Value::as_bool) {
        patch["dictationSystem"] = json!(on);
    }
    if let Some(live) = body.get("liveFor").filter(|l| l.is_object()) {
        patch["liveFor"] = live.clone();
    }
    let states = chain::states_for(data_dir);
    states.clear_models();
    if let Err(e) = crate::settings::try_save_settings(data_dir, &patch) {
        return json!({ "error": e });
    }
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
    if let Err(e) = crate::settings::try_save_settings(
        data_dir,
        &json!({ "aiLimits": Value::Object(ai_limits) }),
    ) {
        return json!({ "error": e });
    }
    let mut out = json!({ "ok": true });
    merge(&mut out, ai_state(data_dir).await);
    out
}

/// `PUT /api/apps/<id>/models`: the apps have no model list anymore (#625); what is sent is ignored.
pub async fn save_app_models(id: &str) -> Value {
    if !chain::is_app(id) {
        return json!({ "error": "App inconnue." });
    }
    let mut out = json!({ "ok": true });
    merge(&mut out, apps_state(id));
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
            .map(|list| list.iter().any(|i| item_usable(data_dir, u, i, &st, &keys)))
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
            "ready": head_of("chat")
                .map(|h| item_usable(data_dir, "chat", &h, &st, &keys))
                .unwrap_or(false),
        },
        "local": crate::local_engine::status(data_dir),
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

/// Puts the default models of a service (or of one of its accounts) at the end of the conversation
/// list, and in the live list while it is empty (server.js `addProvider`).
async fn add_defaults(data_dir: &Path, st: &Value, id: &str, account: u64) -> Value {
    let item = |m: &str| {
        let mut i = json!({ "provider": id, "model": m });
        if account > 1 {
            i["account"] = json!(account);
        }
        i
    };
    let saved = |u: &str| -> Vec<Value> {
        st.get("chains")
            .and_then(|c| c.get(u))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let mut chains = Map::new();
    let chat: Vec<Value> = chain::chat_defaults(id).iter().map(|m| item(m)).collect();
    let chat = chain::normalize_list("chat", Some(&Value::Array(chat)));
    chains.insert(
        "chat".to_owned(),
        json!(chain::with_items(&saved("chat"), &chat)),
    );
    if saved("live").is_empty() {
        let live: Vec<Value> = chain::live_defaults(id).iter().map(|m| item(m)).collect();
        let live = chain::normalize_list("live", Some(&Value::Array(live)));
        if !live.is_empty() {
            chains.insert("live".to_owned(), json!(live));
        }
    }
    if let Err(e) = crate::settings::try_save_settings(data_dir, &json!({ "chains": chains })) {
        return json!({ "error": e });
    }
    with_ai(data_dir, json!({ "ok": true })).await
}

/// The first free account number of a provider (2 and up).
fn next_account(key_name: &str, keys: &HashMap<String, String>) -> Option<u64> {
    (2..=chain::MAX_ACCOUNTS).find(|n| {
        keys.get(&chain::account_key_name(key_name, *n))
            .is_none_or(|k| k.is_empty())
    })
}

/// Asks the service for its models with this key. The error says what it answered: a refused key is not a dead network.
async fn try_key(p: &providers::ProviderDef, base: &str, key: &str) -> Result<(), String> {
    providers::list_models(p.id, base, key, false)
        .await
        .map(|_| ())
        .map_err(|e| {
            // reqwest's own words (no answer at all) mean nothing to the user
            if e.contains("error sending request") {
                format!("Impossible de joindre {}.", p.name)
            } else {
                e
            }
        })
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
        if !crate::local_engine::installed(data_dir) {
            return json!({ "error": "La transcription sur ce PC n'est pas encore installée : ouvre les réglages pour l'installer." });
        }
        let items = vec![json!({ "provider": "local", "model": "" })];
        let mut chains = Map::new();
        let list = st
            .get("chains")
            .and_then(|c| c.get("transcription"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        // the dictation list follows the transcription list (#625)
        chains.insert(
            "transcription".to_owned(),
            json!(chain::with_items(&list, &items)),
        );
        // like any service added: it takes the live list while that one is empty
        let live = st["chains"]["live"].as_array().is_none_or(Vec::is_empty);
        if live {
            chains.insert("live".to_owned(), json!(items));
        }
        if let Err(e) = crate::settings::try_save_settings(data_dir, &json!({ "chains": chains })) {
            return json!({ "error": e });
        }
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
        return add_defaults(data_dir, &st, &id, 1).await;
    }
    let key = string(body.get("key")).trim().to_owned();
    if !key.is_empty() && !key_re().is_match(&key) {
        return json!({ "error": "Cette clé ne ressemble pas à une clé d'API (copie-la en entier, sans espace)." });
    }
    let base_raw = string(body.get("baseUrl"));
    if !base_raw.is_empty() && !url_re().is_match(&base_raw) {
        return json!({ "error": "Cette adresse n'est pas valide." });
    }
    // "custom" and "ollama" live at an address of the user's, asked for each time: a second service
    // never reuses the first one's (#284)
    let with_url = INSTANCE_IDS.contains(&id.as_str());
    let base = match id.as_str() {
        "custom" => clean_url(&base_raw),
        // LM Studio, llama.cpp, Jan… answer under /v1 (#279)
        "ollama" if !clean_url(&base_raw).is_empty() => {
            providers::normalize_local_url(&clean_url(&base_raw))
        }
        "ollama" => p.base.to_owned(),
        _ => String::new(),
    };
    if id == "custom" && base.is_empty() {
        return json!({ "error": "Indique l'adresse du service (elle commence par http:// ou https://, souvent terminée par /v1)." });
    }
    // #625: a new key for account n >= 2
    let own_account = body
        .get("account")
        .and_then(Value::as_u64)
        .filter(|n| (2..=chain::MAX_ACCOUNTS).contains(n));
    if let Some(account) = own_account.filter(|_| body.get("newAccount").is_none()) {
        if !chain::has_accounts(&id) {
            return json!({ "error": "Ce fournisseur n'accepte pas plusieurs comptes." });
        }
        if key.is_empty() {
            return json!({ "error": format!("Colle ta clé {}.", p.name) });
        }
        if let Err(e) = try_key(p, &base, &key).await {
            return json!({ "error": e });
        }
        if let Err(e) = crate::keys::save_key(
            data_dir,
            &chain::account_key_name(p.key_name, account),
            &key,
        ) {
            return json!({ "error": e });
        }
        states.clear_provider(&id);
        let mut out = with_ai(data_dir, json!({ "ok": true })).await;
        out["account"] = json!(account);
        return out;
    }
    // #625: another account of a provider already installed, with its own key
    if body.get("newAccount").and_then(Value::as_bool) == Some(true) {
        if !chain::has_accounts(&id) {
            return json!({ "error": "Ce fournisseur n'accepte pas plusieurs comptes." });
        }
        if key.is_empty() {
            return json!({ "error": format!("Colle ta clé {}.", p.name) });
        }
        let taken = chain::accounts_of(&id, &keys)
            .iter()
            .any(|n| keys.get(&chain::account_key_name(p.key_name, *n)) == Some(&key));
        if taken {
            return json!({ "error": "Cette clé est déjà celle d'un compte." });
        }
        let account = if keys.get(p.key_name).is_some_and(|k| !k.is_empty()) {
            match next_account(p.key_name, &keys) {
                Some(n) => n,
                None => {
                    return json!({ "error": "Ce fournisseur a déjà le nombre maximum de comptes." })
                }
            }
        } else {
            1
        };
        if let Err(e) = try_key(p, &base, &key).await {
            return json!({ "error": e });
        }
        if let Err(e) = crate::keys::save_key(
            data_dir,
            &chain::account_key_name(p.key_name, account),
            &key,
        ) {
            return json!({ "error": e });
        }
        let mut out = add_defaults(data_dir, &st, &id, account).await;
        out["account"] = json!(account);
        return out;
    }
    let keys = if id == "custom" {
        migrate_custom_key(data_dir, &st);
        read_keys(data_dir)
    } else {
        keys
    };
    // each compatible service has its own key, named after its address
    let key_name = if id == "custom" {
        chain::custom_key_name(&base)
    } else {
        p.key_name.to_owned()
    };
    let use_key = if !key.is_empty() {
        key.clone()
    } else if id == "custom" {
        let item = json!({ "provider": "custom", "model": "", "baseUrl": base });
        chain::key_for("chat", &item, &keys, &st)
    } else {
        keys.get(p.key_name).cloned().unwrap_or_default()
    };
    if use_key.is_empty() && !p.key_optional {
        return json!({ "error": format!("Colle ta clé {}.", p.name) });
    }
    if let Err(e) = try_key(p, &base, &use_key).await {
        return json!({ "error": e });
    }
    if !key.is_empty() {
        if let Err(e) = crate::keys::save_key(data_dir, &key_name, &key) {
            return json!({ "error": e });
        }
    }
    if with_url {
        // without its address the service has no card and none of its models can be picked
        let mut list = urls_of(&st, &id);
        list.retain(|u| u != &base);
        list.push(base.clone());
        let mut endpoints = object_of(&st, "endpoints");
        endpoints.insert(id.clone(), json!(list));
        let mut urls = object_of(&st, "providerUrls");
        urls.insert(id.clone(), json!(base));
        if let Err(e) = crate::settings::try_save_settings(
            data_dir,
            &json!({ "endpoints": endpoints, "providerUrls": urls }),
        ) {
            return json!({ "error": e });
        }
    }
    states.clear_provider(&id);
    add_defaults(data_dir, &st, &id, 1).await
}

/// The saved addresses of "custom" or "ollama".
fn urls_of(st: &Value, id: &str) -> Vec<String> {
    st.get("endpoints")
        .and_then(|e| e.get(id))
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|u| string(Some(u))).collect())
        .unwrap_or_default()
}

fn object_of(st: &Value, name: &str) -> Map<String, Value> {
    st.get(name)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// The single CUSTOM_API_KEY of older versions belongs to the address saved with it: it moves under
/// that address' own name (server.js `migrateCustomKey`).
fn migrate_custom_key(data_dir: &Path, st: &Value) {
    let keys = read_keys(data_dir);
    let url = string(st.get("providerUrls").and_then(|u| u.get("custom")));
    let Some(old) = keys.get("CUSTOM_API_KEY").filter(|k| !k.is_empty()) else {
        return;
    };
    if url.is_empty() {
        return;
    }
    let name = chain::custom_key_name(&url);
    if keys.get(&name).is_none_or(|k| k.is_empty()) {
        // the old line goes only once the new one is written
        if crate::keys::save_key(data_dir, &name, old).is_err() {
            return;
        }
    }
    let _ = crate::keys::remove_key(data_dir, "CUSTOM_API_KEY");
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
/// `account`: 0 for the whole provider, n for one of its accounts (#625).
pub async fn remove_provider(data_dir: &Path, id: &str, base_url: &str, account: u64) -> Value {
    let p = providers::get(id);
    if p.is_none() && id != "local" {
        return json!({ "error": "Fournisseur inconnu." });
    }
    let st = read_settings(data_dir);
    if let Some(p) = p.filter(|_| account >= 1 && chain::has_accounts(id)) {
        if let Err(e) =
            crate::keys::remove_key(data_dir, &chain::account_key_name(p.key_name, account))
        {
            return json!({ "error": e });
        }
        let chains = st.get("chains").cloned().unwrap_or_else(|| json!({}));
        let without = chain::without_account(&chains, id, account);
        if let Err(e) = crate::settings::try_save_settings(data_dir, &json!({ "chains": without }))
        {
            return json!({ "error": e });
        }
        return with_ai(data_dir, json!({ "ok": true })).await;
    }
    let base = clean_url(base_url);
    if !base.is_empty() && INSTANCE_IDS.contains(&id) {
        if id == "custom" {
            migrate_custom_key(data_dir, &st);
            if let Err(e) = crate::keys::remove_key(data_dir, &chain::custom_key_name(&base)) {
                return json!({ "error": e });
            }
        }
        let mut left = urls_of(&st, id);
        left.retain(|u| u != &base);
        // the address in use follows: left there, it would bring the removed service back
        let mut urls = object_of(&st, "providerUrls");
        if string(urls.get(id)) == base {
            urls.insert(
                id.to_owned(),
                json!(left.last().cloned().unwrap_or_default()),
            );
        }
        let chains = st.get("chains").cloned().unwrap_or_else(|| json!({}));
        let ollama_base = providers::get("ollama").map(|o| o.base).unwrap_or("");
        let without = chain::without_instance(
            &chains,
            id,
            &base,
            if id == "ollama" { ollama_base } else { "" },
        );
        let mut endpoints = object_of(&st, "endpoints");
        endpoints.insert(id.to_owned(), json!(left));
        if let Err(e) = crate::settings::try_save_settings(
            data_dir,
            &json!({ "chains": without, "endpoints": endpoints, "providerUrls": urls }),
        ) {
            return json!({ "error": e });
        }
        chain::states_for(data_dir).clear_provider(id);
        return with_ai(data_dir, json!({ "ok": true })).await;
    }
    if id == "custom" {
        for u in urls_of(&st, "custom") {
            if let Err(e) = crate::keys::remove_key(data_dir, &chain::custom_key_name(&u)) {
                return json!({ "error": e });
            }
        }
    }
    if let Some(p) = p {
        if let Err(e) = crate::keys::remove_key(data_dir, p.key_name) {
            return json!({ "error": e });
        }
        let keys = read_keys(data_dir);
        for n in 2..=chain::MAX_ACCOUNTS {
            let name = chain::account_key_name(p.key_name, n);
            if keys.contains_key(&name) {
                if let Err(e) = crate::keys::remove_key(data_dir, &name) {
                    return json!({ "error": e });
                }
            }
        }
    }
    let chains = st.get("chains").cloned().unwrap_or_else(|| json!({}));
    let mut patch = json!({ "chains": chain::without_provider(&chains, id) });
    if INSTANCE_IDS.contains(&id) {
        // its addresses go with it
        let mut endpoints = object_of(&st, "endpoints");
        endpoints.insert(id.to_owned(), json!([]));
        let mut urls = object_of(&st, "providerUrls");
        urls.insert(id.to_owned(), json!(""));
        patch["endpoints"] = Value::Object(endpoints);
        patch["providerUrls"] = Value::Object(urls);
    }
    if let Err(e) = crate::settings::try_save_settings(data_dir, &patch) {
        return json!({ "error": e });
    }
    chain::states_for(data_dir).clear_provider(id);
    with_ai(data_dir, json!({ "ok": true })).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_ai_screen_without_any_key() {
        let d = std::env::temp_dir().join(format!("nemos-ai-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let ai = futures_lite_block(ai_state(&d));
        assert!(ai["providers"].as_array().unwrap().len() >= 10);
        assert!(ai["providers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == "gemini" && p["keyState"] == "none"));
        assert!(ai.get("apps").is_none());
        assert!(!ai["chains"]["chat"].as_array().unwrap().is_empty());
        assert_eq!(ai["chains"]["tts"][0]["provider"], "system");
        // no key: no live model
        assert!(ai["chains"]["live"].as_array().unwrap().is_empty());
        assert!(ai["providers"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["id"] != "chrome"));
        assert!(ai["systemDictation"]["os"].is_string());
        assert_eq!(ai["local"]["installed"], false);
        let apps = apps_state("");
        assert_eq!(apps["apps"].as_array().unwrap().len(), 4);
        assert!(apps["apps"][0].get("models").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A service that only lists its models (GET …/models), as an OpenAI-compatible one does.
    fn models_server() -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { continue };
                let mut buf = [0u8; 2048];
                let _ = s.read(&mut buf);
                let body = r#"{"object":"list","data":[{"id":"modele-essai","object":"model"}]}"#;
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
            }
        });
        format!("http://127.0.0.1:{port}")
    }

    fn fresh_dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("nemos-ai-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn provider<'a>(ai: &'a Value, id: &str) -> &'a Value {
        ai["providers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == id)
            .unwrap()
    }

    #[test]
    fn a_compatible_service_keeps_its_address_and_its_own_key() {
        let d = fresh_dir("custom");
        let base = format!("{}/v1", models_server());
        let body =
            json!({ "id": "custom", "key": "cle-essai-0123456789", "baseUrl": format!("{base}/") });
        let r = futures_lite_block(add_provider(&d, &body));
        assert_eq!(r["ok"], true, "{r}");
        let instances = provider(&r, "custom")["instances"].as_array().unwrap();
        assert_eq!(instances.len(), 1, "the service is listed: {instances:?}");
        assert_eq!(instances[0]["baseUrl"], base);
        assert_eq!(instances[0]["keyState"], "ok");
        // its models can be picked in the lists
        assert!(r["compatible"]["chat"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["provider"] == "custom"
                && m["model"] == "modele-essai"
                && m["baseUrl"] == base));
        // the key belongs to this address: a second service has its own (#284)
        let keys = read_keys(&d);
        assert_eq!(
            keys.get(&chain::custom_key_name(&base)).map(String::as_str),
            Some("cle-essai-0123456789")
        );
        assert!(!keys.contains_key("CUSTOM_API_KEY"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_second_compatible_service_does_not_replace_the_first() {
        let d = fresh_dir("custom2");
        let (a, b) = (
            format!("{}/v1", models_server()),
            format!("{}/v1", models_server()),
        );
        for base in [&a, &b] {
            let r = futures_lite_block(add_provider(
                &d,
                &json!({ "id": "custom", "baseUrl": base }),
            ));
            assert_eq!(r["ok"], true, "{r}");
        }
        let st = read_settings(&d);
        assert_eq!(st["endpoints"]["custom"], json!([a, b]));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_compatible_service_without_address_is_refused() {
        let d = fresh_dir("custom-no-url");
        let r = futures_lite_block(add_provider(
            &d,
            &json!({ "id": "custom", "key": "cle-essai-0123456789" }),
        ));
        assert!(
            string(r.get("error")).starts_with("Indique l'adresse du service"),
            "{r}"
        );
        assert!(read_keys(&d).is_empty(), "nothing is saved");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_local_server_at_its_own_address_is_kept() {
        let d = fresh_dir("local-url");
        // LM Studio, llama.cpp, Jan… answer under /v1 (#279)
        let root = models_server();
        let r = futures_lite_block(add_provider(
            &d,
            &json!({ "id": "ollama", "baseUrl": root }),
        ));
        assert_eq!(r["ok"], true, "{r}");
        let base = format!("{root}/v1");
        assert!(provider(&r, "ollama")["instances"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["baseUrl"] == base));
        assert!(r["compatible"]["chat"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["provider"] == "ollama"
                && m["model"] == "modele-essai"
                && m["baseUrl"] == base));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_removed_compatible_service_is_gone_with_its_key() {
        let d = fresh_dir("custom-remove");
        let (a, b) = (
            format!("{}/v1", models_server()),
            format!("{}/v1", models_server()),
        );
        for base in [&a, &b] {
            let body = json!({ "id": "custom", "key": "cle-essai-0123456789", "baseUrl": base });
            assert_eq!(futures_lite_block(add_provider(&d, &body))["ok"], true);
        }
        // the last one added goes: the other stays, with its key
        let r = futures_lite_block(remove_provider(&d, "custom", &b, 0));
        let left: Vec<String> = provider(&r, "custom")["instances"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| string(i.get("baseUrl")))
            .collect();
        assert_eq!(left, vec![a.clone()]);
        let keys = read_keys(&d);
        assert!(keys.contains_key(&chain::custom_key_name(&a)));
        assert!(!keys.contains_key(&chain::custom_key_name(&b)));
        // then the whole provider
        let r = futures_lite_block(remove_provider(&d, "custom", "", 0));
        assert_eq!(provider(&r, "custom")["instances"], json!([]));
        assert!(read_keys(&d).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_old_single_key_follows_its_address() {
        let d = fresh_dir("custom-migrate");
        let (a, b) = (
            format!("{}/v1", models_server()),
            format!("{}/v1", models_server()),
        );
        crate::keys::save_key(&d, "CUSTOM_API_KEY", "ancienne-cle-0123456789").unwrap();
        crate::settings::save_settings(&d, &json!({ "providerUrls": { "custom": a } }));
        let body = json!({ "id": "custom", "key": "cle-essai-0123456789", "baseUrl": b });
        assert_eq!(futures_lite_block(add_provider(&d, &body))["ok"], true);
        let keys = read_keys(&d);
        assert_eq!(
            keys.get(&chain::custom_key_name(&a)).map(String::as_str),
            Some("ancienne-cle-0123456789")
        );
        assert_eq!(
            keys.get(&chain::custom_key_name(&b)).map(String::as_str),
            Some("cle-essai-0123456789")
        );
        assert!(!keys.contains_key("CUSTOM_API_KEY"));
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
