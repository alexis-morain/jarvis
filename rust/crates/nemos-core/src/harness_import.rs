// "Importer depuis Hermes, OpenClaw…": reads what the other assistants of this computer keep in their
// own files (AI keys, agents, skills, MCP servers) and copies into Nemos what the user ticks. Their
// files are only read. A key never leaves this module except into MES_CLES.txt: the page gets a
// masked copy, and an import reads the files again instead of trusting what the page sends.
//
// Locations and formats, from each project's documentation:
//  - Hermes Agent: ~/.hermes (%LOCALAPPDATA%\hermes), or $HERMES_HOME: .env, config.yaml, SOUL.md,
//    profiles/<name>/SOUL.md, skills/**/SKILL.md (those of .bundled_manifest ship with Hermes)
//  - OpenClaw: ~/.openclaw, or $OPENCLAW_STATE_DIR: openclaw.json (JSON5), .env, the workspaces'
//    SOUL.md and skills, skills/, and the older agents/<id>/agent/auth-profiles.json. Newer versions
//    keep sign-ins in SQLite, which is not read
//  - OpenCode: ~/.config/opencode (opencode.json[c], agents/, skills/), ~/.local/share/opencode/auth.json
//  - Goose: ~/.config/goose (%APPDATA%\Block\goose\config): config.yaml, secrets.yaml (when the system
//    keyring is off), custom_providers/*.json
//  - Cline: ~/.cline/data/settings (providers.json, cline_mcp_settings.json), ~/.cline/skills

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::loose_formats::{parse_json5, parse_yaml};
use crate::{agents, casquettes, chain, frontmatter, js, keys, mcp, mcp_import, providers};

const FILE_MAX: u64 = 2_000_000;
const SKILLS_MAX: usize = 100;
const AGENTS_MAX: usize = 20;
const PERSONA_MAX: usize = 2000;
/// What the imports made, so that unticking takes it back.
const RECORDS: &str = "imports-autres-outils.json";

/// Where to look: the home folder and the variables that move these apps' folders.
pub struct Roots {
    pub home: PathBuf,
    pub env: HashMap<String, String>,
    pub windows: bool,
}

impl Roots {
    pub fn system() -> Self {
        let env: HashMap<String, String> = std::env::vars().collect();
        let home = env
            .get(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(PathBuf::from)
            .unwrap_or_default();
        Roots {
            home,
            env,
            windows: cfg!(windows),
        }
    }

    fn var(&self, name: &str) -> Option<PathBuf> {
        self.env
            .get(name)
            .filter(|v| !v.is_empty())
            .map(|v| self.expand_home(v))
    }

    fn expand_home(&self, v: &str) -> PathBuf {
        match v.strip_prefix('~') {
            Some(rest) => self.home.join(rest.trim_start_matches(['/', '\\'])),
            None => PathBuf::from(v),
        }
    }
}

#[derive(Debug)]
pub enum Payload {
    Ai {
        provider: String,
        key: String,
        base: String,
        model: String,
    },
    Agent {
        name: String,
        persona: String,
    },
    Skill {
        name: String,
        about: String,
        body: String,
    },
    Mcp {
        server: Value,
    },
}

pub struct Item {
    pub id: String,
    pub payload: Payload,
}

pub struct Harness {
    pub id: &'static str,
    pub label: &'static str,
    pub items: Vec<Item>,
}

fn read_text(f: &Path) -> Option<String> {
    let st = std::fs::metadata(f).ok()?;
    if !st.is_file() || st.len() > FILE_MAX {
        return None;
    }
    std::fs::read_to_string(f).ok()
}

fn read_json(f: &Path) -> Value {
    read_text(f)
        .and_then(|t| parse_json5(&t))
        .unwrap_or(Value::Null)
}

fn read_yaml(f: &Path) -> Value {
    read_text(f).map(|t| parse_yaml(&t)).unwrap_or(Value::Null)
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

fn entries(v: &Value) -> impl Iterator<Item = (&String, &Value)> {
    v.as_object().into_iter().flatten()
}

/// A `.env` file: `NAME=value` lines, `export` and quotes allowed.
fn read_env(f: &Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in read_text(f).unwrap_or_default().lines() {
        let line = line.trim();
        let line = line.strip_prefix("export ").unwrap_or(line);
        if line.starts_with('#') {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        let value = match value.chars().next() {
            Some(q @ ('"' | '\'')) => value[1..].split(q).next().unwrap_or(""),
            _ => value.split(" #").next().unwrap_or("").trim(),
        };
        if !value.is_empty() {
            out.insert(name.trim().to_owned(), value.to_owned());
        }
    }
    out
}

/// `${VAR}`, `${VAR:-default}`, `{env:VAR}` and `$VAR` alone, from the harness's .env then the system.
fn resolve(value: &str, env: &HashMap<String, String>, roots: &Roots) -> String {
    let get = |n: &str| env.get(n).or_else(|| roots.env.get(n)).cloned();
    if let Some(name) = value.strip_prefix('$') {
        if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return get(name).unwrap_or_default();
        }
    }
    let re = Regex::new(r"(?:\$\{|\{env:)([A-Za-z_][A-Za-z0-9_]*)(?::-([^}]*))?\}").unwrap();
    re.replace_all(value, |c: &regex::Captures| {
        get(&c[1])
            .or_else(|| c.get(2).map(|m| m.as_str().to_owned()))
            .unwrap_or_default()
    })
    .into_owned()
}

fn resolve_all(v: &Value, env: &HashMap<String, String>, roots: &Roots) -> Value {
    match v {
        Value::String(s) => Value::String(resolve(s, env, roots)),
        Value::Array(a) => Value::Array(a.iter().map(|x| resolve_all(x, env, roots)).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, x)| (k.clone(), resolve_all(x, env, roots)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// An API key, not a placeholder nor a subscription sign-in token.
fn usable_key(k: &str) -> bool {
    (8..=500).contains(&k.len())
        && k.chars().all(|c| c.is_ascii_graphic())
        && !k.starts_with("sk-ant-oat")
        && !k.starts_with("your_")
        && !k.starts_with("your-")
        && !k.contains("...")
        && !k.contains("***")
        && !k.contains("${")
}

/// The variables these apps use for a key: `(name, Nemos provider, address for "custom")`.
const ENV_KEYS: &[(&str, &str, &str)] = &[
    ("GEMINI_API_KEY", "gemini", ""),
    ("GOOGLE_API_KEY", "gemini", ""),
    ("GOOGLE_GENERATIVE_AI_API_KEY", "gemini", ""),
    ("GROQ_API_KEY", "groq", ""),
    ("OPENAI_API_KEY", "openai", ""),
    ("ANTHROPIC_API_KEY", "anthropic", ""),
    ("MISTRAL_API_KEY", "mistral", ""),
    ("OPENROUTER_API_KEY", "openrouter", ""),
    ("DEEPSEEK_API_KEY", "custom", "https://api.deepseek.com/v1"),
    ("XAI_API_KEY", "custom", "https://api.x.ai/v1"),
    (
        "NVIDIA_API_KEY",
        "custom",
        "https://integrate.api.nvidia.com/v1",
    ),
    (
        "DEEPINFRA_API_KEY",
        "custom",
        "https://api.deepinfra.com/v1/openai",
    ),
    ("TOGETHER_API_KEY", "custom", "https://api.together.xyz/v1"),
];

/// Nemos's id for a provider name of another app, "" when it has none.
fn provider_of(name: &str) -> &'static str {
    match name.to_ascii_lowercase().as_str() {
        "gemini" | "google" => "gemini",
        "groq" => "groq",
        "openai" | "openai-native" | "openai-api" => "openai",
        "anthropic" => "anthropic",
        "mistral" => "mistral",
        "openrouter" => "openrouter",
        "ollama" => "ollama",
        _ => "",
    }
}

/// The connections found in one app, one per service and address.
#[derive(Default)]
struct Ais(Vec<(String, String, String, String)>);

impl Ais {
    /// `(provider, key, base, model)`; the address says more than the name the app gave.
    fn add(&mut self, provider: &str, key: &str, base: &str, model: &str) {
        let mut base = js::clean_url(base);
        let mut provider = provider.to_owned();
        let same = |a: &str, b: &str| a.trim_end_matches('/') == b.trim_end_matches('/');
        if !base.is_empty() {
            if let Some(p) = providers::PROVIDERS
                .iter()
                .find(|p| !p.base.is_empty() && same(p.base, &base))
            {
                provider = p.id.to_owned();
            } else if base.contains("generativelanguage.googleapis.com") {
                provider = "gemini".to_owned();
            } else if base.contains("localhost:11434") {
                provider = "ollama".to_owned();
            } else {
                provider = "custom".to_owned();
            }
        }
        if provider != "custom" && provider != "ollama" {
            base.clear();
        }
        let key = if usable_key(key) { key } else { "" };
        // a local server needs no key; anything else is nothing without one
        let local = base.starts_with("http://localhost") || base.starts_with("http://127.0.0.1");
        let default_ollama = provider == "ollama"
            && (base.is_empty() || base.contains("localhost") || base.contains("127.0.0.1"));
        if provider.is_empty()
            || (provider == "custom" && base.is_empty())
            || (key.is_empty() && (!local || default_ollama || model.is_empty()))
        {
            return;
        }
        match self.0.iter_mut().find(|a| a.0 == provider && a.2 == base) {
            Some(a) => {
                if a.1.is_empty() {
                    a.1 = key.to_owned();
                }
                if a.3.is_empty() {
                    a.3 = model.to_owned();
                }
            }
            None => self
                .0
                .push((provider, key.to_owned(), base, model.to_owned())),
        }
    }

    /// The keys written as variables (.env, secrets file, "env" block).
    fn add_env(&mut self, env: &HashMap<String, String>) {
        for (name, provider, base) in ENV_KEYS {
            let Some(key) = env.get(*name) else { continue };
            let own = if *provider == "openai" {
                env.get("OPENAI_BASE_URL").map(String::as_str).unwrap_or("")
            } else {
                ""
            };
            self.add(provider, key, if own.is_empty() { base } else { own }, "");
        }
    }

    /// The model the app uses with one of these services.
    fn set_model(&mut self, provider: &str, model: &str) {
        if let Some(a) = self
            .0
            .iter_mut()
            .find(|a| a.0 == provider && a.3.is_empty())
        {
            a.3 = model.to_owned();
        }
    }
}

fn item_id(harness: &str, kind: &str, parts: &[&str]) -> String {
    use sha1::{Digest, Sha1};
    let digest = Sha1::digest(json!(parts).to_string().as_bytes());
    let hex: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("{harness}:{kind}:{hex}")
}

struct Found {
    ais: Ais,
    agents: Vec<(String, String)>,
    skills: Vec<Skill>,
    servers: Vec<Value>,
}

impl Found {
    fn new() -> Self {
        Found {
            ais: Ais::default(),
            agents: Vec::new(),
            skills: Vec::new(),
            servers: Vec::new(),
        }
    }

    fn agent(&mut self, name: &str, persona: &str) {
        // a persona file that only holds its template comments says nothing
        let comments = Regex::new(r"(?s)<!--.*?-->").unwrap();
        let persona = comments.replace_all(persona, "").trim().to_owned();
        let empty = persona
            .lines()
            .all(|l| l.trim().is_empty() || l.trim_start().starts_with('#'));
        let name: String = name.trim().chars().take(40).collect();
        if !empty && !name.is_empty() && self.agents.len() < AGENTS_MAX {
            self.agents.push((name, persona));
        }
    }

    fn skill_file(&mut self, file: &Path, fallback: &str, bundled: &[String]) {
        if self.skills.len() >= SKILLS_MAX {
            return;
        }
        let Some(raw) = read_text(file) else { return };
        let (meta, body) = frontmatter::parse(&raw);
        let name = match text(&meta, "name").trim() {
            "" => fallback,
            n => n,
        };
        if body.is_empty() || bundled.iter().any(|b| b == name || b == fallback) {
            return;
        }
        let name: String = name.chars().take(casquettes::NAME_MAX).collect();
        if self.skills.iter().any(|s| s.0 == name) {
            return;
        }
        let about = frontmatter::one_line(text(&meta, "description"), casquettes::ABOUT_MAX);
        self.skills.push((name, about, body));
    }

    /// Every `SKILL.md` under a skills folder; hidden folders hold the app's own bookkeeping.
    fn skills_dir(&mut self, dir: &Path, depth: usize, bundled: &[String]) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if name.starts_with('.') || !p.is_dir() {
                continue;
            }
            let file = p.join("SKILL.md");
            if file.is_file() {
                self.skill_file(&file, &name, bundled);
            } else if depth < 3 {
                self.skills_dir(&p, depth + 1, bundled);
            }
        }
    }

    /// Markdown agents (OpenCode): the header's description, then the prompt.
    fn agents_dir(&mut self, dir: &Path) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "md"))
            .collect();
        paths.sort();
        for p in paths {
            let Some(raw) = read_text(&p) else { continue };
            let (meta, body) = frontmatter::parse(&raw);
            let name = p
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if !body.is_empty() {
                let persona = format!("{}\n\n{body}", text(&meta, "description"));
                self.agent(&name, &persona);
            }
        }
    }

    /// An MCP entry in the shape mcp_import.rs reads (`command`, `args`, `env`, `url`, `headers`).
    fn server(&mut self, name: &str, entry: &Value, env: &HashMap<String, String>, roots: &Roots) {
        let entry = resolve_all(entry, env, roots);
        let oauth =
            text(&entry, "auth") == "oauth" || entry.get("oauth").is_some_and(Value::is_object);
        let mut s = mcp_import::from_json_entry(name, &entry);
        if s.is_null() {
            return;
        }
        if oauth {
            s = json!({ "name": name, "unsupported": "oauth" });
        }
        let off = entry.get("enabled") == Some(&Value::Bool(false))
            || entry.get("disabled") == Some(&Value::Bool(true));
        s["disabled"] = json!(off);
        self.servers.push(s);
    }

    fn into_harness(self, id: &'static str, label: &'static str) -> Harness {
        let mut items = Vec::new();
        for (provider, key, base, model) in self.ais.0 {
            items.push(Item {
                id: item_id(id, "ai", &[&provider, &base]),
                payload: Payload::Ai {
                    provider,
                    key,
                    base,
                    model,
                },
            });
        }
        for (name, persona) in self.agents {
            items.push(Item {
                id: item_id(id, "agent", &[&name, &persona]),
                payload: Payload::Agent { name, persona },
            });
        }
        for (name, about, body) in self.skills {
            items.push(Item {
                id: item_id(id, "skill", &[&name, &body]),
                payload: Payload::Skill { name, about, body },
            });
        }
        for server in self.servers {
            let parts = [
                text(&server, "name").to_owned(),
                text(&server, "command").to_owned(),
                text(&server, "url").to_owned(),
                server.get("args").map(Value::to_string).unwrap_or_default(),
            ];
            let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
            items.push(Item {
                id: item_id(id, "mcp", &parts),
                payload: Payload::Mcp { server },
            });
        }
        Harness { id, label, items }
    }
}

fn hermes_dir(roots: &Roots) -> PathBuf {
    roots.var("HERMES_HOME").unwrap_or_else(|| {
        if roots.windows {
            roots
                .var("LOCALAPPDATA")
                .unwrap_or_else(|| roots.home.join("AppData").join("Local"))
                .join("hermes")
        } else {
            roots.home.join(".hermes")
        }
    })
}

fn hermes(roots: &Roots) -> Found {
    let dir = hermes_dir(roots);
    let mut f = Found::new();
    let env = read_env(&dir.join(".env"));
    let cfg = read_yaml(&dir.join("config.yaml"));
    let model = cfg.get("model").cloned().unwrap_or(Value::Null);
    let main = match text(&model, "default") {
        "" => text(&model, "model"),
        m => m,
    };
    let secret = |v: &Value| {
        let direct = resolve(text(v, "api_key"), &env, roots);
        if direct.is_empty() {
            env.get(text(v, "key_env")).cloned().unwrap_or_default()
        } else {
            direct
        }
    };
    // the endpoints the user described first: their model goes with them
    let mut custom: Vec<Value> = entries(cfg.get("providers").unwrap_or(&Value::Null))
        .map(|(_, v)| v.clone())
        .collect();
    custom.extend(
        cfg.get("custom_providers")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
    );
    for c in &custom {
        let base = resolve(text(c, "base_url"), &env, roots);
        f.ais.add("custom", &secret(c), &base, text(c, "model"));
    }
    f.ais.add_env(&env);
    let provider = text(&model, "provider");
    // "auto" keeps Hermes's OpenRouter address in the file, whatever key it uses
    let base = if provider == "custom" {
        text(&model, "base_url")
    } else {
        ""
    };
    let id = if provider_of(provider).is_empty() && text(&model, "base_url").contains("openrouter")
    {
        "openrouter"
    } else {
        provider_of(provider)
    };
    let own = secret(&model);
    if !own.is_empty() || !base.is_empty() {
        let id = if id.is_empty() { "custom" } else { id };
        f.ais.add(id, &own, base, main);
    }
    f.ais.set_model(id, main);

    let bundled: Vec<String> = read_text(&dir.join("skills").join(".bundled_manifest"))
        .unwrap_or_default()
        .lines()
        .map(|l| l.split(':').next().unwrap_or("").trim().to_owned())
        .collect();
    f.skills_dir(&dir.join("skills"), 0, &bundled);

    f.agent(
        "Hermes",
        &read_text(&dir.join("SOUL.md")).unwrap_or_default(),
    );
    if let Ok(rd) = std::fs::read_dir(dir.join("profiles")) {
        let mut profiles: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        profiles.sort();
        for p in profiles {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            f.agent(&name, &read_text(&p.join("SOUL.md")).unwrap_or_default());
        }
    }
    for (name, entry) in entries(cfg.get("mcp_servers").unwrap_or(&Value::Null)) {
        f.server(name, entry, &env, roots);
    }
    f
}

fn openclaw_dir(roots: &Roots) -> PathBuf {
    let home = roots
        .var("OPENCLAW_HOME")
        .unwrap_or_else(|| roots.home.clone());
    roots
        .var("OPENCLAW_STATE_DIR")
        .unwrap_or_else(|| home.join(".openclaw"))
}

fn openclaw(roots: &Roots) -> Found {
    let state = openclaw_dir(roots);
    let cfg = read_json(
        &roots
            .var("OPENCLAW_CONFIG_PATH")
            .unwrap_or_else(|| state.join("openclaw.json")),
    );
    let mut env = HashMap::new();
    let block = cfg.get("env").cloned().unwrap_or(Value::Null);
    for (k, v) in entries(block.get("vars").unwrap_or(&Value::Null)).chain(entries(&block)) {
        if let Some(v) = v.as_str() {
            env.insert(k.clone(), v.to_owned());
        }
    }
    env.extend(read_env(&state.join(".env")));
    let mut f = Found::new();

    let defaults = &cfg["agents"]["defaults"];
    let primary = defaults["model"]
        .as_str()
        .unwrap_or_else(|| text(&defaults["model"], "primary"));
    let (main_provider, main_model) = primary.split_once('/').unwrap_or(("", ""));
    for (id, p) in entries(&cfg["models"]["providers"]) {
        let base = resolve(text(p, "baseUrl"), &env, roots);
        // an object is a reference to a secret kept elsewhere: not read
        let key = resolve(text(p, "apiKey"), &env, roots);
        let model = if id == main_provider {
            main_model
        } else {
            p["models"][0]["id"].as_str().unwrap_or("")
        };
        let provider = match provider_of(id) {
            "" => "custom",
            known => known,
        };
        f.ais.add(provider, &key, &base, model);
    }
    f.ais.add_env(&env);

    let ids: Vec<String> = entries(&cfg["agents"]["entries"])
        .map(|(k, _)| k.clone())
        .collect();
    let agent_dirs = if ids.is_empty() {
        vec!["main".to_owned()]
    } else {
        ids
    };
    // sign-ins of older versions; only plain API keys, never a subscription token
    for id in &agent_dirs {
        let store = read_json(
            &state
                .join("agents")
                .join(id)
                .join("agent")
                .join("auth-profiles.json"),
        );
        for (_, p) in entries(&store["profiles"]) {
            if matches!(text(p, "type"), "api_key" | "apiKey") {
                let key = match text(p, "key") {
                    "" => text(p, "apiKey"),
                    k => k,
                };
                f.ais.add(provider_of(text(p, "provider")), key, "", "");
            }
        }
    }
    f.ais.set_model(provider_of(main_provider), main_model);

    let default_ws = roots
        .var("OPENCLAW_WORKSPACE_DIR")
        .or_else(|| {
            Some(text(defaults, "workspace"))
                .filter(|w| !w.is_empty())
                .map(|w| roots.expand_home(w))
        })
        .unwrap_or_else(|| state.join("workspace"));
    let mut roster: Vec<(String, Value)> = entries(&cfg["agents"]["entries"])
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    // the older form: agents.list[{id, ...}]
    roster.extend(
        cfg["agents"]["list"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|v| (text(v, "id").to_owned(), v.clone())),
    );
    if roster.is_empty() {
        roster.push(("main".to_owned(), Value::Null));
    }
    let mut seen: Vec<PathBuf> = Vec::new();
    for (id, a) in roster {
        let ws = match text(&a, "workspace") {
            "" if id == "main" => default_ws.clone(),
            "" => state.join(format!("workspace-{id}")),
            w => roots.expand_home(w),
        };
        if seen.contains(&ws) {
            continue;
        }
        let name = [text(&a["identity"], "name"), text(&a, "name")]
            .into_iter()
            .find(|n| !n.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                if id == "main" {
                    "OpenClaw".to_owned()
                } else {
                    id.clone()
                }
            });
        f.agent(&name, &read_text(&ws.join("SOUL.md")).unwrap_or_default());
        f.skills_dir(&ws.join("skills"), 0, &[]);
        seen.push(ws);
    }
    f.skills_dir(&state.join("skills"), 0, &[]);

    for (name, entry) in entries(&cfg["mcp"]["servers"]) {
        f.server(name, entry, &env, roots);
    }
    f
}

fn opencode(roots: &Roots) -> Found {
    let config = roots
        .var("XDG_CONFIG_HOME")
        .unwrap_or_else(|| roots.home.join(".config"))
        .join("opencode");
    let data = roots
        .var("XDG_DATA_HOME")
        .unwrap_or_else(|| roots.home.join(".local").join("share"))
        .join("opencode");
    let mut f = Found::new();
    let env = HashMap::new();
    for name in ["opencode.json", "opencode.jsonc"] {
        let cfg = read_json(&config.join(name));
        let (main_provider, main_model) = text(&cfg, "model").split_once('/').unwrap_or(("", ""));
        // "provider"/"options" up to version 1, "providers"/"settings" since
        for (id, p) in entries(&cfg["provider"]).chain(entries(&cfg["providers"])) {
            let options = if p["settings"].is_object() {
                &p["settings"]
            } else {
                &p["options"]
            };
            let key = resolve(text(options, "apiKey"), &env, roots);
            let base = resolve(text(options, "baseURL"), &env, roots);
            let model = if id == main_provider {
                main_model
            } else {
                entries(&p["models"])
                    .next()
                    .map(|m| m.0.as_str())
                    .unwrap_or("")
            };
            let provider = match provider_of(id) {
                "" => "custom",
                known => known,
            };
            f.ais.add(provider, &key, &base, model);
        }
        let servers = if cfg["mcp"]["servers"].is_object() {
            &cfg["mcp"]["servers"]
        } else {
            &cfg["mcp"]
        };
        for (name, e) in entries(servers) {
            let mut e = e.clone();
            // their "command" is the program and its arguments in one list
            if let Some(cmd) = e["command"].as_array().cloned() {
                e["command"] = cmd.first().cloned().unwrap_or(Value::Null);
                e["args"] = json!(cmd.iter().skip(1).collect::<Vec<_>>());
                e["env"] = e["environment"].clone();
            }
            if let Some(o) = e.as_object_mut() {
                o.remove("type");
            }
            f.server(name, &e, &env, roots);
        }
    }
    for (id, p) in entries(&read_json(&data.join("auth.json"))) {
        if text(p, "type") == "api" {
            f.ais.add(provider_of(id), text(p, "key"), "", "");
        }
    }
    for name in ["agents", "agent"] {
        f.agents_dir(&config.join(name));
    }
    for name in ["skills", "skill"] {
        f.skills_dir(&config.join(name), 0, &[]);
    }
    f
}

fn goose_dir(roots: &Roots) -> PathBuf {
    if roots.windows {
        roots
            .var("APPDATA")
            .unwrap_or_else(|| roots.home.join("AppData").join("Roaming"))
            .join("Block")
            .join("goose")
            .join("config")
    } else {
        roots
            .var("XDG_CONFIG_HOME")
            .unwrap_or_else(|| roots.home.join(".config"))
            .join("goose")
    }
}

fn goose(roots: &Roots) -> Found {
    let dir = goose_dir(roots);
    let mut f = Found::new();
    let env: HashMap<String, String> = entries(&read_yaml(&dir.join("secrets.yaml")))
        .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_owned())))
        .collect();
    if let Ok(rd) = std::fs::read_dir(dir.join("custom_providers")) {
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        files.sort();
        for file in files {
            let p = read_json(&file);
            // the full path of the call is written; Nemos keeps the address before it
            let base = text(&p, "base_url")
                .trim_end_matches('/')
                .trim_end_matches("/chat/completions")
                .to_owned();
            let key = env
                .get(text(&p, "api_key_env"))
                .cloned()
                .unwrap_or_default();
            let model = p["models"][0]["name"].as_str().unwrap_or("");
            f.ais.add("custom", &key, &base, model);
        }
    }
    f.ais.add_env(&env);
    let cfg = read_yaml(&dir.join("config.yaml"));
    let active = match text(&cfg, "active_provider") {
        "" => text(&cfg, "GOOSE_PROVIDER"),
        p => p,
    };
    let model = match cfg["providers"][active]["model"].as_str() {
        Some(m) => m,
        None => text(&cfg, "GOOSE_MODEL"),
    };
    f.ais.set_model(provider_of(active), model);
    for (id, e) in entries(&cfg["extensions"]) {
        let server = match text(e, "type") {
            "stdio" => {
                json!({ "command": e["cmd"], "args": e["args"], "env": e["envs"], "enabled": e["enabled"] })
            }
            "streamable_http" => {
                json!({ "url": e["uri"], "headers": e["headers"], "enabled": e["enabled"] })
            }
            _ => continue,
        };
        let name = match text(e, "name") {
            "" => id.as_str(),
            n => n,
        };
        f.server(name, &server, &env, roots);
    }
    f
}

fn cline_dir(roots: &Roots) -> PathBuf {
    roots
        .var("CLINE_DIR")
        .unwrap_or_else(|| roots.home.join(".cline"))
}

fn cline(roots: &Roots) -> Found {
    let dir = cline_dir(roots);
    let settings = roots
        .var("CLINE_DATA_DIR")
        .unwrap_or_else(|| dir.join("data"))
        .join("settings");
    let mut f = Found::new();
    let env = HashMap::new();
    let store = read_json(&settings.join("providers.json"));
    for (id, p) in entries(&store["providers"]) {
        if text(p, "tokenSource") == "oauth" {
            continue;
        }
        let s = &p["settings"];
        let base = text(s, "baseUrl");
        let provider = match provider_of(id) {
            "" if id == "deepseek" && base.is_empty() => "",
            "" => "custom",
            known => known,
        };
        f.ais
            .add(provider, text(s, "apiKey"), base, text(s, "model"));
    }
    let mcp = read_json(&settings.join("cline_mcp_settings.json"));
    for (name, e) in entries(&mcp["mcpServers"]) {
        f.server(name, e, &env, roots);
    }
    f.skills_dir(&dir.join("skills"), 0, &[]);
    f
}

/// Every app that has something to import.
pub fn scan(roots: &Roots) -> Vec<Harness> {
    [
        hermes(roots).into_harness("hermes", "Hermes Agent"),
        openclaw(roots).into_harness("openclaw", "OpenClaw"),
        opencode(roots).into_harness("opencode", "OpenCode"),
        goose(roots).into_harness("goose", "Goose"),
        cline(roots).into_harness("cline", "Cline"),
    ]
    .into_iter()
    .filter(|h| !h.items.is_empty())
    .collect()
}

// ---- the skills left where they are (#731) ----

/// `(name, about, body)`
pub type Skill = (String, String, String);

/// One assistant or code tool of this computer, with the skills the user keeps in it.
pub struct Tool {
    pub id: &'static str,
    pub label: &'static str,
    pub dir: PathBuf,
    pub skills: Vec<Skill>,
}

fn skills_in(dirs: &[PathBuf]) -> Vec<Skill> {
    let mut f = Found::new();
    for d in dirs {
        f.skills_dir(d, 0, &[]);
    }
    f.skills
}

/// The skills of a folder the user gathered: `<folder>/<name>/SKILL.md` or `<folder>/skills/…`. The
/// rest of the folder is not searched, it may hold a whole tool.
pub fn folder_skills(dir: &Path) -> Vec<Skill> {
    let mut f = Found::new();
    f.skills_dir(dir, 3, &[]);
    f.skills_dir(&dir.join("skills"), 0, &[]);
    f.skills
}

/// Every tool present on this computer, those Nemos can point at a common folder first.
pub fn tools(harnais: &Value, roots: &Roots) -> Vec<Tool> {
    let mut env = roots.env.clone();
    env.insert("HOME".to_owned(), roots.home.to_string_lossy().into_owned());
    let mut out: Vec<Tool> = crate::harnais::HARNESS
        .iter()
        .map(|(id, label, _)| {
            let dir = PathBuf::from(crate::harnais::source_of(harnais, id, &env));
            // Antigravity keeps its skills apart from its settings
            let skills = if *id == "antigravity" {
                roots
                    .home
                    .join(".gemini")
                    .join("antigravity")
                    .join("skills")
            } else {
                dir.join("skills")
            };
            Tool {
                id,
                label,
                skills: skills_in(&[skills]),
                dir,
            }
        })
        .collect();
    let codex = roots
        .var("CODEX_HOME")
        .unwrap_or_else(|| roots.home.join(".codex"));
    let shared = roots.home.join(".agents").join("skills");
    out.push(Tool {
        id: "codex",
        label: "Codex",
        skills: skills_in(&[codex.join("skills"), shared]),
        dir: codex,
    });
    type Read = fn(&Roots) -> Found;
    for (id, label, dir, read) in [
        ("hermes", "Hermes Agent", hermes_dir(roots), hermes as Read),
        ("openclaw", "OpenClaw", openclaw_dir(roots), openclaw),
        ("goose", "Goose", goose_dir(roots), goose),
        ("cline", "Cline", cline_dir(roots), cline),
    ] {
        if dir.is_dir() {
            let skills = read(roots).skills;
            out.push(Tool {
                id,
                label,
                dir,
                skills,
            });
        }
    }
    out.retain(|t| t.dir.is_dir());
    out
}

/// What the page lists: `[{ id, label, dir, skills }]`, `skills` being a number.
pub fn tools_view(harnais: &Value, roots: &Roots) -> Vec<Value> {
    tools(harnais, roots)
        .iter()
        .map(|t| json!({ "id": t.id, "label": t.label, "dir": t.dir.to_string_lossy(), "skills": t.skills.len() }))
        .collect()
}

// ---- what the page sees ----

/// The end of a key, enough to tell which one it is.
pub fn mask(key: &str) -> String {
    let n = key.chars().count();
    if n == 0 {
        return String::new();
    }
    let tail: String = key.chars().skip(if n >= 16 { n - 4 } else { n }).collect();
    format!("••••{tail}")
}

/// Hides what looks like a secret in an address or a command line.
fn mask_secrets(line: &str) -> String {
    let re = Regex::new(r"[A-Za-z0-9_+\-]{20,}").unwrap();
    let flag = Regex::new(r"(?i)((?:key|token|secret|password|pwd|auth)[\w-]*(?:=|\s+)|Bearer\s+|://[^/\s:@]+:)([^\s&@]+)").unwrap();
    let line = flag.replace_all(line, "${1}••••");
    re.replace_all(&line, |c: &regex::Captures| {
        let s = &c[0];
        let digits = s.chars().filter(char::is_ascii_digit).count();
        if digits >= 4 && s.chars().any(|c| c.is_ascii_alphabetic()) {
            "••••".to_owned()
        } else {
            s.to_owned()
        }
    })
    .into_owned()
}

/// The name under which a key is kept, "" for a service without one.
fn key_name(provider: &str, base: &str) -> String {
    if provider == "custom" {
        return chain::custom_key_name(base);
    }
    providers::get(provider)
        .map(|p| p.key_name.to_owned())
        .unwrap_or_default()
}

fn chat_list(data_dir: &Path) -> Vec<Value> {
    crate::settings::read_settings(data_dir)["chains"]["chat"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// Why an item can't be imported again: it, or something of the same name, is in Nemos.
struct Mine {
    keys: HashMap<String, String>,
    chat: Vec<Value>,
    agents: Vec<String>,
    skills: Vec<String>,
    servers: Vec<Map<String, Value>>,
    records: Map<String, Value>,
    data_dir: PathBuf,
}

impl Mine {
    fn read(data_dir: &Path) -> Self {
        let lower = |s: &str| s.trim().to_lowercase();
        Mine {
            keys: keys::read_keys(data_dir),
            chat: chat_list(data_dir),
            agents: agents::all(data_dir)
                .iter()
                .filter_map(|a| a.get("name").and_then(Value::as_str))
                .map(lower)
                .collect(),
            skills: casquettes::all(data_dir)
                .iter()
                .map(|c| lower(text(c, "name")))
                .collect(),
            servers: mcp::list(data_dir),
            records: records(data_dir),
            data_dir: data_dir.to_path_buf(),
        }
    }

    /// This very item came from an import, and what it made is still as the import left it.
    fn imported(&self, item: &Item) -> bool {
        let Some(r) = self.records.get(&item.id) else {
            return false;
        };
        match &item.payload {
            Payload::Ai {
                provider,
                key,
                base,
                ..
            } => key.is_empty() || self.keys.get(&key_name(provider, base)) == Some(key),
            p => mark(&self.data_dir, p, text(r, "ref")).is_some_and(|m| m == text(r, "mark")),
        }
    }

    fn has(&self, p: &Payload) -> bool {
        match p {
            Payload::Ai {
                provider,
                key,
                base,
                ..
            } => {
                if key.is_empty() {
                    self.chat
                        .iter()
                        .any(|i| text(i, "provider") == provider && text(i, "baseUrl") == base)
                } else {
                    self.keys.contains_key(&key_name(provider, base))
                }
            }
            Payload::Agent { name, .. } => self.agents.contains(&name.to_lowercase()),
            Payload::Skill { name, .. } => self.skills.contains(&name.to_lowercase()),
            Payload::Mcp { server } => {
                server.get("unsupported").is_none()
                    && self.servers.iter().any(|m| {
                        let of = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or("");
                        of("command") == text(server, "command")
                            && of("url") == text(server, "url")
                            && m.get("args").cloned().unwrap_or_else(|| json!([]))
                                == server.get("args").cloned().unwrap_or_else(|| json!([]))
                    })
            }
        }
    }
}

fn names(v: &Value) -> Vec<String> {
    entries(v).map(|(k, _)| k.clone()).collect()
}

fn shown(item: &Item, mine: &Mine) -> Value {
    let mut out = match &item.payload {
        Payload::Ai {
            provider,
            key,
            base,
            model,
        } => json!({
            "kind": "ai",
            "name": providers::display_name(provider, base),
            "key": mask(key),
            "url": mask_secrets(base),
            "model": model,
        }),
        Payload::Agent { name, persona } => json!({
            "kind": "agent",
            "name": name,
            "about": mask_secrets(&frontmatter::one_line(persona, 120)),
            "cut": persona.chars().count() > PERSONA_MAX,
        }),
        Payload::Skill { name, about, .. } => json!({
            "kind": "skill",
            "name": name,
            "about": mask_secrets(about),
        }),
        Payload::Mcp { server } => {
            let mut line = vec![text(server, "command").to_owned()];
            line.extend(
                server["args"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|a| a.as_str().map(str::to_owned)),
            );
            let url = text(server, "url");
            let command = line.join(" ");
            let secrets = [names(&server["env"]), names(&server["headers"])].concat();
            json!({
                "kind": "mcp",
                "name": text(server, "name"),
                "about": mask_secrets(if url.is_empty() { &command } else { url }),
                "secrets": secrets,
                "unsupported": text(server, "unsupported"),
                "disabled": server["disabled"],
            })
        }
    };
    out["id"] = json!(item.id);
    let already = mine.has(&item.payload);
    out["already"] = json!(already);
    // only what the import brought, and only while the user has not made it their own
    out["removable"] = json!(already && mine.imported(item));
    out
}

/// `{ harnesses: [{ id, label, items }] }`, keys masked.
pub fn view(data_dir: &Path, roots: &Roots) -> Value {
    let mine = Mine::read(data_dir);
    let list: Vec<Value> = scan(roots)
        .iter()
        .map(|h| {
            json!({
                "id": h.id,
                "label": h.label,
                "items": h.items.iter().map(|i| shown(i, &mine)).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({ "harnesses": list })
}

// ---- what the imports made ----

/// One import or removal at a time: each reads the record, then writes it.
static LOCK: Mutex<()> = Mutex::new(());

/// `{ "<item id>": { ref, mark } }`, or `{ items }` for an AI: what to undo when the item is unticked. No key in it.
fn records(data_dir: &Path) -> Map<String, Value> {
    read_json(&data_dir.join(RECORDS))
        .as_object()
        .cloned()
        .unwrap_or_default()
}

fn save_records(data_dir: &Path, all: &Map<String, Value>) {
    let _ = std::fs::create_dir_all(data_dir);
    let _ = std::fs::write(
        data_dir.join(RECORDS),
        serde_json::to_string_pretty(all).unwrap_or_default(),
    );
}

/// What the user can edit in an agent, a skill or a connector, as one fingerprint. None: it is no longer there.
fn mark(data_dir: &Path, payload: &Payload, id: &str) -> Option<String> {
    let (list, fields): (Vec<Value>, &[&str]) = match payload {
        Payload::Ai { .. } => return None,
        Payload::Agent { .. } => (
            agents::all(data_dir)
                .into_iter()
                .map(Value::Object)
                .collect(),
            &[
                "name",
                "persona",
                "icon",
                "avatar",
                "voice",
                "triggers",
                "capabilities",
                "model",
                "folder",
            ],
        ),
        Payload::Skill { .. } => (casquettes::all(data_dir), &["name", "about", "consigne"]),
        Payload::Mcp { .. } => (
            mcp::read(data_dir).into_iter().map(Value::Object).collect(),
            &[
                "name",
                "transport",
                "command",
                "args",
                "url",
                "env",
                "headers",
            ],
        ),
    };
    let it = list.iter().find(|x| text(x, "id") == id)?;
    let kept: Vec<&Value> = fields.iter().map(|f| &it[*f]).collect();
    Some(item_id("", "", &[&json!(kept).to_string()]))
}

/// Takes back what an import made.
fn undo(data_dir: &Path, payload: &Payload, record: &Value) -> Result<(), String> {
    let id = text(record, "ref");
    match payload {
        Payload::Ai {
            provider,
            key,
            base,
            ..
        } => {
            if !key.is_empty() {
                keys::remove_key(data_dir, &key_name(provider, base))?;
            }
            let made = record["items"].as_array().cloned().unwrap_or_default();
            let list: Vec<Value> = chat_list(data_dir)
                .into_iter()
                .filter(|i| !made.contains(i))
                .collect();
            crate::settings::try_save_settings(data_dir, &json!({ "chains": { "chat": list } }))
                .map(|_| ())
        }
        Payload::Agent { .. } => agents::remove_agent(id, data_dir).map(|_| ()),
        Payload::Skill { .. } => match casquettes::remove(data_dir, id)["error"].as_str() {
            Some(e) => Err(e.to_owned()),
            None => Ok(()),
        },
        Payload::Mcp { .. } => mcp::remove(data_dir, id).map(|_| ()),
    }
}

/// Unticked items: `{ removed, errors }`. Never something the user had before, or has changed since.
pub fn remove(data_dir: &Path, roots: &Roots, ids: &Value) -> Value {
    let _one = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let want = wanted(ids);
    let mut removed = 0;
    let mut errors: Vec<String> = Vec::new();
    for h in scan(roots) {
        for item in h.items.iter().filter(|i| want.contains(&i.id.as_str())) {
            let mine = Mine::read(data_dir);
            if !mine.imported(item) {
                continue;
            }
            match undo(data_dir, &item.payload, &mine.records[&item.id]) {
                Ok(()) => {
                    let mut all = mine.records;
                    all.remove(&item.id);
                    save_records(data_dir, &all);
                    removed += 1;
                }
                Err(e) => errors.push(e),
            }
        }
    }
    json!({ "ok": true, "removed": removed, "errors": errors })
}

fn wanted(ids: &Value) -> Vec<&str> {
    ids.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

// ---- import ----

/// Saves the key and puts the model at the end of the conversation list: nothing moves before it.
fn import_ai(
    data_dir: &Path,
    provider: &str,
    key: &str,
    base: &str,
    model: &str,
) -> Result<Value, String> {
    if !key.is_empty() {
        keys::save_key(data_dir, &key_name(provider, base), key)?;
        chain::states_for(data_dir).clear_provider(provider);
    }
    let mut models: Vec<&str> = if model.is_empty() {
        chain::chat_defaults(provider).to_vec()
    } else {
        vec![model]
    };
    if models.is_empty() {
        let def = providers::get(provider).map(|p| p.def).unwrap_or("");
        if !def.is_empty() || provider == "custom" {
            models.push(def);
        }
    }
    let items: Vec<Value> = models
        .iter()
        .filter_map(|m| {
            chain::normalize_item(
                "chat",
                &json!({ "provider": provider, "model": m, "baseUrl": base }),
            )
        })
        .collect();
    if !items.is_empty() {
        let before = chat_list(data_dir);
        let list = chain::with_items(&before, &items);
        crate::settings::try_save_settings(data_dir, &json!({ "chains": { "chat": list } }))?;
        // read back: the settings may have written them in another way
        let made: Vec<Value> = chat_list(data_dir)
            .into_iter()
            .filter(|i| !before.contains(i))
            .collect();
        return Ok(json!({ "items": made }));
    }
    Ok(json!({ "items": [] }))
}

fn pairs(v: &Value) -> Vec<Value> {
    entries(v)
        .map(|(k, x)| json!({ "name": k, "value": x.as_str().unwrap_or("") }))
        .collect()
}

/// -> what to write in the record.
fn import_one(data_dir: &Path, harness: &str, payload: &Payload) -> Result<Value, String> {
    let id = match payload {
        Payload::Ai {
            provider,
            key,
            base,
            model,
        } => {
            return import_ai(data_dir, provider, key, base, model);
        }
        // no tool and no shortcut: an imported agent does nothing until the user gives it more
        Payload::Agent { name, persona } => agents::create_agent(
            &json!({ "name": name, "persona": persona.chars().take(PERSONA_MAX).collect::<String>() }),
            data_dir,
        )
        .map(|r| text(&r["agent"], "id").to_owned()),
        Payload::Skill { name, about, body } => {
            let r = casquettes::create(
                data_dir,
                &json!({ "name": name, "about": about, "consigne": body }),
            );
            match r.get("error").and_then(Value::as_str) {
                Some(e) => Err(e.to_owned()),
                None => Ok(text(&r["casquette"], "id").to_owned()),
            }
        }
        // as the other imports do (mcp.rs import_selected)
        Payload::Mcp { server } => mcp::create(
            data_dir,
            &json!({
                "name": server["name"],
                "transport": server["transport"],
                "command": server.get("command").cloned().unwrap_or(json!("")),
                "args": server.get("args").cloned().unwrap_or(json!([])),
                "url": server.get("url").cloned().unwrap_or(json!("")),
                "source": harness,
                "env": pairs(&server["env"]),
                "headers": pairs(&server["headers"]),
            }),
        )
        .map(|r| text(&r["server"], "id").to_owned()),
    }?;
    Ok(json!({ "ref": id, "mark": mark(data_dir, payload, &id) }))
}

/// Imports the ticked items: `{ added, errors }`. The files are read again here.
pub fn import(data_dir: &Path, roots: &Roots, ids: &Value) -> Value {
    let _one = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let want = wanted(ids);
    let mut added = 0;
    let mut errors: Vec<String> = Vec::new();
    for h in scan(roots) {
        for item in h.items.iter().filter(|i| want.contains(&i.id.as_str())) {
            // read again for each: the item before may have added the same thing
            let skipped = Mine::read(data_dir).has(&item.payload)
                || matches!(&item.payload, Payload::Mcp { server } if server.get("unsupported").is_some());
            if skipped {
                continue;
            }
            match import_one(data_dir, h.id, &item.payload) {
                Ok(record) => {
                    let mut all = records(data_dir);
                    all.insert(item.id.clone(), record);
                    save_records(data_dir, &all);
                    added += 1;
                }
                Err(e) => {
                    let name = text(&shown(item, &Mine::read(data_dir)), "name").to_owned();
                    errors.push(format!("{name} : {e}"));
                }
            }
        }
    }
    json!({ "ok": true, "added": added, "errors": errors })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots(home: &Path) -> Roots {
        Roots {
            home: home.to_path_buf(),
            env: HashMap::new(),
            windows: false,
        }
    }

    fn write(home: &Path, file: &str, content: &str) {
        let f = home.join(file);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, content).unwrap();
    }

    fn hermes_home() -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        write(h, ".hermes/.env", "# x\nOPENROUTER_API_KEY=fake-router-key-0001\nANTHROPIC_API_KEY=sk-ant-oat-not-reused\n"); // ci-secret-ignore
        write(h, ".hermes/config.yaml", "model:\n  default: \"a/model\"\n  provider: auto\n  base_url: https://openrouter.ai/api/v1\nmcp_servers:\n  time:\n    command: uvx\n    args: [\"mcp-server-time\"]\n");
        write(h, ".hermes/skills/.bundled_manifest", "shipped:abc\n");
        write(
            h,
            ".hermes/skills/cat/shipped/SKILL.md",
            "---\nname: shipped\n---\nBody\n",
        );
        write(
            h,
            ".hermes/skills/cat/mine/SKILL.md",
            "---\nname: mine\ndescription: Mine\n---\nDo it.\n",
        );
        write(h, ".hermes/SOUL.md", "<!-- template -->\n# Soul\n");
        write(h, ".hermes/profiles/coder/SOUL.md", "You write code.\n");
        home
    }

    #[test]
    fn lists_the_tools_and_nemos_reads_their_skills_only_when_asked() {
        let home = hermes_home();
        let h = home.path();
        write(
            h,
            ".claude/skills/relire/SKILL.md",
            "---\nname: relire\ndescription: Relit\n---\nRelis le texte.\n",
        );
        let data = h.join("data");
        let r = roots(h);
        let ids = |v: Vec<Value>| -> Vec<(String, u64)> {
            v.iter()
                .map(|t| (text(t, "id").to_owned(), t["skills"].as_u64().unwrap()))
                .collect()
        };
        assert_eq!(
            ids(tools_view(&json!({}), &r)),
            [("claude-code".to_owned(), 1), ("hermes".to_owned(), 1)]
        );
        assert!(casquettes::outside(&data, &r).is_empty());
        crate::harnais::set_read_skills(&data, true);
        let names: Vec<String> = casquettes::outside(&data, &r)
            .iter()
            .map(|c| text(c, "name").to_owned())
            .collect();
        assert_eq!(names, ["relire", "mine"]);
        // Nemos's own skill of the same name wins, and nothing is written in its list
        casquettes::create(
            &data,
            &json!({ "name": "relire", "consigne": "La mienne." }),
        );
        assert_eq!(casquettes::outside(&data, &r).len(), 1);
        assert_eq!(casquettes::all(&data).len(), 1);
    }

    #[test]
    fn reads_hermes_and_never_shows_a_key() {
        let home = hermes_home();
        let data = tempfile::tempdir().unwrap();
        let v = view(data.path(), &roots(home.path()));
        let items = v["harnesses"][0]["items"].as_array().unwrap();
        let kinds: Vec<&str> = items.iter().map(|i| text(i, "kind")).collect();
        assert_eq!(kinds, ["ai", "agent", "skill", "mcp"]);
        assert_eq!(items[0]["model"], "a/model");
        assert_eq!(items[0]["key"], "••••0001");
        assert_eq!(items[1]["name"], "coder");
        assert_eq!(items[2]["name"], "mine");
        assert!(!v.to_string().contains("fake-router-key"));
    }

    #[test]
    fn imports_what_is_ticked_and_overwrites_nothing() {
        let home = hermes_home();
        let data = tempfile::tempdir().unwrap();
        keys::save_key(data.path(), "OPENROUTER_API_KEY", "mine-stays-here").unwrap(); // ci-secret-ignore
        let r = roots(home.path());
        let v = view(data.path(), &r);
        let ids: Vec<Value> = v["harnesses"][0]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["id"].clone())
            .collect();
        assert_eq!(v["harnesses"][0]["items"][0]["already"], true);
        let done = import(data.path(), &r, &json!(ids));
        assert_eq!(done["added"], 3, "{done}");
        assert_eq!(
            keys::read_keys(data.path())["OPENROUTER_API_KEY"],
            "mine-stays-here"
        );
        assert_eq!(import(data.path(), &r, &json!(ids))["added"], 0);
        // unticking takes back the import, never the key that was there before
        assert_eq!(remove(data.path(), &r, &json!(ids))["removed"], 3);
        assert_eq!(
            keys::read_keys(data.path())["OPENROUTER_API_KEY"],
            "mine-stays-here"
        );
        let v = view(data.path(), &r);
        let left: Vec<bool> = v["harnesses"][0]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["already"] == true)
            .collect();
        assert_eq!(left, [true, false, false, false]);
    }

    #[test]
    fn unticking_an_ai_removes_its_key_and_its_models_only() {
        let home = hermes_home();
        let data = tempfile::tempdir().unwrap();
        let (d, r) = (data.path(), roots(home.path()));
        let before = chat_list(d);
        let id = view(d, &r)["harnesses"][0]["items"][0]["id"].clone();
        import(d, &r, &json!([id]));
        assert!(keys::read_keys(d).contains_key("OPENROUTER_API_KEY"));
        let router = |l: &[Value]| l.iter().any(|i| text(i, "provider") == "openrouter");
        assert!(!router(&before) && router(&chat_list(d)));
        assert!(!std::fs::read_to_string(d.join(RECORDS))
            .unwrap()
            .contains("fake-router-key"));
        assert_eq!(remove(d, &r, &json!([id]))["removed"], 1);
        assert!(!keys::read_keys(d).contains_key("OPENROUTER_API_KEY"));
        assert!(!router(&chat_list(d)));
    }

    #[test]
    fn a_skill_changed_since_its_import_is_the_users() {
        let home = hermes_home();
        let data = tempfile::tempdir().unwrap();
        let (d, r) = (data.path(), roots(home.path()));
        let id = view(d, &r)["harnesses"][0]["items"][2]["id"].clone();
        import(d, &r, &json!([id]));
        assert_eq!(
            view(d, &r)["harnesses"][0]["items"][2]["removable"],
            json!(true)
        );
        let skill = text(&casquettes::all(d)[0], "id").to_owned();
        casquettes::rewrite(d, &skill, "Ma version.");
        assert_eq!(
            view(d, &r)["harnesses"][0]["items"][2]["removable"],
            json!(false)
        );
        assert_eq!(remove(d, &r, &json!([id]))["removed"], 0);
        assert_eq!(casquettes::all(d).len(), 1);
    }

    #[test]
    fn reads_openclaw_json5_and_its_env() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        write(h, ".openclaw/openclaw.json", "// c\n{ models: { providers: { studio: { baseUrl: 'https://studio.example/v1', apiKey: '${STUDIO}', models: [{ id: 'q' }] } } }, mcp: { servers: { docs: { url: 'https://d.example/mcp', transport: 'streamable-http' } } } }");
        write(h, ".openclaw/.env", "STUDIO=\"fake-studio-key-9\"\n"); // ci-secret-ignore
        write(h, ".openclaw/workspace/SOUL.md", "Calm and short.");
        let found = scan(&roots(h));
        assert_eq!(found[0].id, "openclaw");
        assert!(found[0].items.iter().any(|i| matches!(&i.payload,
            Payload::Ai { provider, key, base, model } if provider == "custom" && key == "fake-studio-key-9" && base == "https://studio.example/v1" && model == "q")));
        assert!(found[0]
            .items
            .iter()
            .any(|i| matches!(&i.payload, Payload::Agent { name, .. } if name == "OpenClaw")));
        assert!(found[0]
            .items
            .iter()
            .any(|i| matches!(&i.payload, Payload::Mcp { .. })));
    }

    #[test]
    fn reads_the_api_keys_of_opencode_goose_and_cline_only() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        write(
            h,
            ".local/share/opencode/auth.json",
            r#"{"groq":{"type":"api","key":"fake-groq-0001"},"anthropic":{"type":"oauth","access":"fake-oauth-0001"}}"#,
        ); // ci-secret-ignore
        write(
            h,
            ".config/opencode/opencode.json",
            r#"{"mcp":{"e":{"type":"local","command":["npx","-y","pkg"]}}}"#,
        );
        write(
            h,
            ".config/goose/secrets.yaml",
            "OPENAI_API_KEY: fake-openai-0001\n",
        ); // ci-secret-ignore
        write(
            h,
            ".cline/data/settings/providers.json",
            r#"{"version":1,"providers":{"mistral":{"settings":{"apiKey":"fake-mistral-01"},"tokenSource":"manual"}}}"#,
        ); // ci-secret-ignore
        let found = scan(&roots(h));
        let ais: Vec<String> = found
            .iter()
            .flat_map(|x| &x.items)
            .filter_map(|i| match &i.payload {
                Payload::Ai { provider, .. } => Some(provider.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(ais, ["groq", "openai", "mistral"]);
        assert!(found[0].items.iter().any(|i| matches!(&i.payload,
            Payload::Mcp { server } if server["command"] == "npx" && server["args"][1] == "pkg")));
    }

    #[test]
    fn masks_secrets_in_commands_and_addresses() {
        assert_eq!(mask("short-key"), "••••");
        let line = mask_secrets(
            "npx srv --api-key=abc123 https://u:pw@x.test/mcp?token=zz9 a1b2c3d4e5f6a7b8c9d0e1",
        );
        for secret in ["abc123", "pw@", "zz9", "a1b2c3d4"] {
            assert!(!line.contains(secret), "{line}");
        }
        assert!(
            mask_secrets("npx -y @modelcontextprotocol/server-filesystem")
                .contains("server-filesystem")
        );
    }
}
