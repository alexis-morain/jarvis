use serde_json::{json, Value};

#[derive(Clone, Copy, Debug)]
pub struct ProviderDef {
    pub id: &'static str,
    pub name: &'static str,
    pub short: &'static str,
    pub key_name: &'static str,
    pub base: &'static str,
    pub kind: &'static str,
    pub def: &'static str,
    pub key_help: &'static str,
    pub free: bool,
    pub key_optional: bool,
    pub needs_url: bool,
    pub command: &'static str,
}

pub const PROVIDERS: [ProviderDef; 10] = [
    ProviderDef {
        id: "gemini",
        name: "Gemini (Google, gratuit)",
        short: "Gemini",
        key_name: "GEMINI_API_KEY",
        base: "",
        kind: "gemini",
        def: "",
        key_help: "https://aistudio.google.com/apikey",
        free: true,
        key_optional: false,
        needs_url: false,
        command: "",
    },
    ProviderDef {
        id: "groq",
        name: "Groq (gratuit, très rapide)",
        short: "Groq",
        key_name: "GROQ_API_KEY",
        base: "https://api.groq.com/openai/v1",
        kind: "openai",
        def: "",
        key_help: "https://console.groq.com/keys",
        free: true,
        key_optional: false,
        needs_url: false,
        command: "",
    },
    ProviderDef {
        id: "openai",
        name: "OpenAI",
        short: "OpenAI",
        key_name: "OPENAI_API_KEY",
        base: "https://api.openai.com/v1",
        kind: "openai",
        def: "",
        key_help: "https://platform.openai.com/api-keys",
        free: false,
        key_optional: false,
        needs_url: false,
        command: "",
    },
    ProviderDef {
        id: "anthropic",
        name: "Claude (Anthropic)",
        short: "Claude",
        key_name: "ANTHROPIC_API_KEY",
        base: "https://api.anthropic.com/v1",
        kind: "anthropic",
        def: "claude-opus-5-5",
        key_help: "https://platform.claude.com/settings/keys",
        free: false,
        key_optional: false,
        needs_url: false,
        command: "",
    },
    ProviderDef {
        id: "mistral",
        name: "Mistral AI",
        short: "Mistral",
        key_name: "MISTRAL_API_KEY",
        base: "https://api.mistral.ai/v1",
        kind: "openai",
        def: "mistral-large-latest",
        key_help: "https://console.mistral.ai/api-keys",
        free: false,
        key_optional: false,
        needs_url: false,
        command: "",
    },
    ProviderDef {
        id: "openrouter",
        name: "OpenRouter (des centaines de modèles)",
        short: "OpenRouter",
        key_name: "OPENROUTER_API_KEY",
        base: "https://openrouter.ai/api/v1",
        kind: "openai",
        def: "",
        key_help: "https://openrouter.ai/keys",
        free: true,
        key_optional: false,
        needs_url: false,
        command: "",
    },
    ProviderDef {
        id: "ollama",
        name: "Ollama (IA locale, sur ce PC)",
        short: "Ollama",
        key_name: "OLLAMA_API_KEY",
        base: "http://127.0.0.1:11434/v1",
        kind: "openai",
        def: "",
        key_help: "",
        free: true,
        key_optional: true,
        needs_url: false,
        command: "",
    },
    ProviderDef {
        id: "custom",
        name: "Autre service compatible OpenAI",
        short: "",
        key_name: "CUSTOM_API_KEY",
        base: "",
        kind: "openai",
        def: "",
        key_help: "",
        free: false,
        key_optional: true,
        needs_url: true,
        command: "",
    },
    ProviderDef {
        id: "claude-sub",
        name: "Claude (abonnement)",
        short: "Claude",
        key_name: "",
        base: "",
        kind: "cli",
        def: "",
        key_help: "",
        free: true,
        key_optional: true,
        needs_url: false,
        command: "claude",
    },
    ProviderDef {
        id: "openai-sub",
        name: "ChatGPT (abonnement)",
        short: "ChatGPT",
        key_name: "",
        base: "",
        kind: "cli",
        def: "",
        key_help: "",
        free: true,
        key_optional: true,
        needs_url: false,
        command: "codex",
    },
];

pub const LOCAL_INFERERS: [(&str, &str, &str, u16); 6] = [
    ("ollama", "Ollama", "http://127.0.0.1:11434/v1", 11434),
    ("lmstudio", "LM Studio", "http://localhost:1234/v1", 1234),
    ("llamacpp", "llama.cpp", "http://localhost:8080/v1", 8080),
    ("jan", "Jan", "http://localhost:1337/v1", 1337),
    ("strata", "Strata", "", 0),
    ("other", "Autre (URL compatible OpenAI)", "", 0),
];

pub fn get(id: &str) -> Option<&'static ProviderDef> {
    PROVIDERS.iter().find(|p| p.id == id)
}

pub fn public_list() -> Value {
    Value::Array(
        PROVIDERS
            .iter()
            .map(|p| {
                json!({
                    "id": p.id,
                    "name": p.name,
                    "needsUrl": p.needs_url,
                    "keyOptional": p.key_optional,
                    "keyHelp": p.key_help,
                    "defaultUrl": p.base,
                    "free": p.free,
                })
            })
            .collect(),
    )
}

pub fn local_name(url: &str) -> String {
    let Ok(parsed) = url::Url::parse(url) else {
        return String::new();
    };
    let Some(port) = parsed.port() else {
        return String::new();
    };
    LOCAL_INFERERS
        .iter()
        .find(|(_, _, _, p)| *p == port)
        .map(|(_, name, _, _)| (*name).to_owned())
        .unwrap_or_default()
}

pub fn hostname_of(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_default()
}

/// These servers answer under /v1: "http://localhost:1234" is completed, any other path is kept.
pub fn normalize_local_url(url: &str) -> String {
    let u = url.trim().trim_end_matches('/');
    match url::Url::parse(u) {
        Ok(parsed) if parsed.path() == "/" => format!("{u}/v1"),
        _ => u.to_owned(),
    }
}

pub fn display_name(id: &str, base_url: &str) -> String {
    if id == "ollama" {
        if !base_url.is_empty() {
            let local = local_name(base_url);
            if !local.is_empty() {
                return local;
            }
            return "Serveur local".to_owned();
        }
        return "Ollama".to_owned();
    }
    get(id).map(|p| p.name.to_owned()).unwrap_or_default()
}

pub fn base_of(id: &str, base_url: &str) -> String {
    let Some(p) = get(id) else {
        return String::new();
    };
    if p.needs_url || (id == "ollama" && !base_url.is_empty()) {
        let chosen = if base_url.is_empty() {
            p.base
        } else {
            base_url
        };
        chosen.trim_end_matches('/').to_owned()
    } else if id == "gemini" {
        "https://generativelanguage.googleapis.com/v1beta".to_owned()
    } else {
        p.base.to_owned()
    }
}

pub fn paid_only(id: &str, model: &str) -> bool {
    let pattern = match id {
        "gemini" => {
            r"(?i)(^|[-/])pro([-.]|$)|image|nano-banana|omni|^gemini-4-(carbon|neon|argon)|^genie|^lyria"
        }
        "groq" => {
            r"(?i)^(llama-3\.1-8b-instant|llama-3\.3-70b-versatile|meta-models/muse-spark-open|minimaxai/minimax-m2\.7)$"
        }
        _ => return false,
    };
    crate::regex_once::optional_regex(pattern).is_some_and(|re| re.is_match(model))
}

pub fn cli_models(id: &str) -> Vec<&'static str> {
    match id {
        "claude-sub" => vec!["opus", "sonnet"],
        _ => Vec::new(),
    }
}

fn url_re() -> &'static regex::Regex {
    crate::regex_once::optional_regex(r"^https?://").unwrap()
}

fn audio_re() -> &'static regex::Regex {
    crate::regex_once::optional_regex(r"(?i)whisper|voxtral|transcribe").unwrap()
}

/// The Gemini chat models (server.js `listChatModels`), cached for an hour.
pub async fn gemini_models(api_key: &str) -> Vec<Value> {
    use std::sync::Mutex;
    use std::sync::OnceLock;
    static CACHE: OnceLock<Mutex<(i64, Vec<Value>)>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new((0, Vec::new())));
    let now = crate::code_sessions::now_ms();
    if let Ok(g) = cache.lock() {
        if now - g.0 < 3_600_000 && !g.1.is_empty() {
            return g.1.clone();
        }
    }
    let url = "https://generativelanguage.googleapis.com/v1beta/models?pageSize=200";
    let client = reqwest::Client::new();
    let Ok(res) = client
        .get(url)
        .header("x-goog-api-key", api_key)
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
    else {
        return Vec::new();
    };
    if !res.status().is_success() {
        return Vec::new();
    }
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let keep = crate::regex_once::optional_regex(r"^models/gemini-.*(flash|pro)").unwrap();
    let drop = crate::regex_once::optional_regex(
        r"image|tts|audio|live|thinking|exp|omni|embedding|computer|robotics",
    )
    .unwrap();
    let mut list: Vec<Value> = data
        .get("models")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|m| {
            m.get("supportedGenerationMethods")
                .and_then(Value::as_array)
                .map(|a| a.iter().any(|x| x.as_str() == Some("generateContent")))
                .unwrap_or(false)
        })
        .filter(|m| {
            let name = crate::js::string(m.get("name"));
            keep.is_match(&name) && !drop.is_match(&name)
        })
        .map(|m| {
            let name = crate::js::string(m.get("name"));
            let id = name.strip_prefix("models/").unwrap_or(&name).to_owned();
            let display = crate::js::string(m.get("displayName"));
            let name = if display.is_empty() {
                id.clone()
            } else {
                display
            };
            json!({ "id": id, "name": name })
        })
        .collect();
    let rank = |n: &str| -> f64 {
        (if n.ends_with("-latest") { -1.0 } else { 0.0 })
            + (if n.contains("preview") { 2.0 } else { 0.0 })
            + (if n.contains("lite") { 1.0 } else { 0.0 })
            + (if n.contains("pro") { 0.5 } else { 0.0 })
    };
    list.sort_by(|a, b| {
        let (ai, bi) = (
            crate::js::string(a.get("id")),
            crate::js::string(b.get("id")),
        );
        rank(&ai)
            .partial_cmp(&rank(&bi))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| bi.cmp(&ai))
    });
    if let Ok(mut g) = cache.lock() {
        *g = (now, list.clone());
    }
    list
}

/// The models a service offers (providers.js `listModels`). `audio`: only the ones that transcribe.
pub async fn list_models(
    id: &str,
    base_url: &str,
    key: &str,
    audio: bool,
) -> Result<Vec<Value>, String> {
    let Some(p) = get(id) else {
        return Ok(Vec::new());
    };
    if p.kind == "cli" {
        return Ok(cli_models(id)
            .into_iter()
            .map(|m| json!({ "id": m, "name": m }))
            .collect());
    }
    let base = base_of(id, base_url);
    if base.is_empty() {
        return Ok(Vec::new());
    }
    let url = format!(
        "{base}/models{}",
        if p.kind == "anthropic" {
            "?limit=100"
        } else {
            ""
        }
    );
    let client = reqwest::Client::new();
    let mut req = client.get(&url).timeout(std::time::Duration::from_secs(15));
    for (k, v) in crate::chat::headers_for(id, key) {
        req = req.header(k, v);
    }
    let res = req.send().await.map_err(|e| {
        if id == "ollama" {
            let detail = if e.is_timeout() {
                "(délai dépassé)"
            } else {
                "Vérifie qu'il est lancé et que son serveur local est démarré."
            };
            crate::chat::friendly(0, detail, &display_name(id, base_url))
        } else {
            e.to_string()
        }
    })?;
    let status = res.status().as_u16();
    if !res.status().is_success() {
        let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
        let msg = match data.get("error") {
            Some(Value::String(s)) => s.clone(),
            Some(e) => {
                let m = crate::js::string(e.get("message"));
                if m.is_empty() {
                    crate::js::string(Some(e))
                } else {
                    m
                }
            }
            None => String::new(),
        };
        if id == "gemini" {
            return Err(crate::chat::friendly_error(status, &data));
        }
        return Err(crate::chat::friendly(
            status,
            &msg,
            &display_name(id, base_url),
        ));
    }
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let raw = data
        .get("data")
        .or_else(|| data.get("models"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut list: Vec<Value> = raw
        .iter()
        .map(|m| {
            let id = {
                let i = crate::js::string(m.get("id"));
                if i.is_empty() {
                    crate::js::string(m.get("name"))
                } else {
                    i
                }
            };
            let name = {
                let d = crate::js::string(m.get("display_name"));
                if !d.is_empty() {
                    d
                } else {
                    let n = crate::js::string(m.get("name"));
                    if n.is_empty() {
                        id.clone()
                    } else {
                        n
                    }
                }
            };
            json!({ "id": id, "name": name })
        })
        .filter(|m| !crate::js::string(m.get("id")).is_empty())
        .collect();
    let id_of = |m: &Value| crate::js::string(m.get("id"));
    if audio {
        list.retain(|m| {
            let i = id_of(m);
            audio_re().is_match(&i)
                && !crate::regex_once::optional_regex(r"realtime|tts|diarize")
                    .unwrap()
                    .is_match(&i)
        });
    } else if id == "openai" {
        let keep = crate::regex_once::optional_regex(r"^(gpt|o\d|chatgpt)").unwrap();
        let drop = crate::regex_once::optional_regex(
            r"audio|realtime|tts|transcribe|image|search|embedding|instruct",
        )
        .unwrap();
        list.retain(|m| {
            let i = id_of(m);
            keep.is_match(&i) && !drop.is_match(&i)
        });
    }
    if id == "mistral" && !audio {
        let drop = crate::regex_once::optional_regex(r"embed|moderation|ocr|voxtral").unwrap();
        list.retain(|m| !drop.is_match(&id_of(m)));
    }
    if !audio && id == "groq" {
        let drop = crate::regex_once::optional_regex(r"guard|orpheus|tts|playai").unwrap();
        list.retain(|m| {
            let i = id_of(m);
            !audio_re().is_match(&i) && !drop.is_match(&i)
        });
    }
    if id == "anthropic" {
        // kept in the order the service gives
    } else {
        list.sort_by_key(id_of);
    }
    if id == "openrouter" {
        let free = crate::regex_once::optional_regex(r":free$").unwrap();
        list.sort_by_key(|m| if free.is_match(&id_of(m)) { 0 } else { 1 });
    }
    Ok(list)
}

/// The models and defaults of one service (server.js `chainModels`).
pub async fn chain_models(
    kind: &str,
    id: &str,
    base_url: &str,
    keys: &std::collections::HashMap<String, String>,
) -> Value {
    if id == "gemini" {
        let key = keys.get("GEMINI_API_KEY").cloned().unwrap_or_default();
        let models = if key.is_empty() {
            Vec::new()
        } else {
            gemini_models(&key).await
        };
        let mut out = json!({
            "models": models,
            "defaults": crate::chain::stt_defaults("gemini"),
        });
        if key.is_empty() {
            out["error"] = json!("Il manque la clé Gemini : ajoute-la dans les réglages.");
        }
        return out;
    }
    if kind == "transcription" && id == "local" {
        return json!({ "models": [], "defaults": [] });
    }
    let known = ["gemini", "groq", "openai", "mistral", "custom", "local"];
    let Some(p) = get(id) else {
        return json!({ "models": [], "defaults": [], "error": "Fournisseur inconnu." });
    };
    if kind == "transcription" && !known.contains(&id) {
        return json!({ "models": [], "defaults": [], "error": "Fournisseur inconnu." });
    }
    let base = if url_re().is_match(base_url) {
        base_url.trim_end_matches('/').to_owned()
    } else {
        String::new()
    };
    let key = if kind == "transcription" && id == "custom" {
        keys.get("TRANSCRIPTION_API_KEY")
            .cloned()
            .unwrap_or_default()
    } else {
        keys.get(p.key_name).cloned().unwrap_or_default()
    };
    match list_models(id, &base, &key, kind == "transcription").await {
        Ok(models) => {
            let defaults: Vec<&str> = if kind == "transcription" {
                crate::chain::stt_defaults(id).to_vec()
            } else {
                crate::chain::chat_defaults(id).to_vec()
            };
            json!({ "models": models, "defaults": defaults })
        }
        Err(e) => {
            let defaults: Vec<&str> = if kind == "transcription" {
                crate::chain::stt_defaults(id).to_vec()
            } else {
                crate::chain::chat_defaults(id).to_vec()
            };
            json!({ "models": [], "defaults": defaults, "error": e })
        }
    }
}
