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
    regex::Regex::new(pattern)
        .map(|re| re.is_match(model))
        .unwrap_or(false)
}

pub fn cli_models(id: &str) -> Vec<&'static str> {
    match id {
        "claude-sub" => vec!["opus", "sonnet"],
        _ => Vec::new(),
    }
}
