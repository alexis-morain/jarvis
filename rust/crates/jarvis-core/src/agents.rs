// Agent model
// Port of agents.js: a named persona with triggers, limits and a daily cap, kept in agents.json.

use std::path::PathBuf;

use regex::Regex;
use serde_json::{json, Map, Value};

const MAX_AGENTS: usize = 20;
const PERSONA_MAX: usize = 2000;
const NAME_MAX: usize = 40;
const AVATAR_MAX: usize = 60000;
const VOICE_MAX: usize = 120;
const DEFAULT_CALLS: usize = 20;
const TRIGGERS: &[&str] = &["manual", "voice", "shortcut"];

const JARVIS: &str = "jarvis";

// --------------------------------------------------------------------------
// Text helpers
// --------------------------------------------------------------------------

#[allow(dead_code)]
fn clip(s: &str, n: usize) -> String {
    let re = Regex::new(r"\s+").unwrap();
    let replaced = re.replace_all(s, " ");
    let t = replaced.trim();
    t.chars().take(n).collect()
}

fn clean_avatar(v: &str) -> String {
    let s = v.trim().to_string();
    let re = Regex::new(r"^(?:g:[a-z]{2,20}|data:image/(?:png|jpeg|webp);base64,[A-Za-z0-9+/=]+)$")
        .unwrap();
    if s.len() <= AVATAR_MAX && re.is_match(&s) {
        s
    } else {
        String::new()
    }
}

fn clean_voice(v: &str) -> String {
    v.chars()
        .filter(|c| {
            let cp = *c as u32;
            cp >= 0x20 && *c != '<' && *c != '>' && *c != '"'
        })
        .collect::<String>()
        .trim()
        .chars()
        .take(VOICE_MAX)
        .collect()
}

// --------------------------------------------------------------------------
// Storage (agents.json)
// --------------------------------------------------------------------------

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct AgentData {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub avatar: String,
    pub voice: String,
    pub persona: String,
    pub triggers: Vec<Trigger>,
    pub capabilities: Capabilities,
    pub model: Option<ModelData>,
    pub limits: Limits,
    pub enabled: bool,
    pub created_at: String,
    pub state: Map<String, Value>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Trigger {
    pub r#type: String,
    pub keyword: Option<String>,
    pub keys: Option<String>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Capabilities {
    pub tools: Vec<String>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ModelData {
    pub provider: String,
    pub model: String,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Limits {
    pub calls_per_day: usize,
}

struct AgentsStore {
    data_dir: PathBuf,
    data: Option<Value>,
}

impl AgentsStore {
    fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
            data: None,
        }
    }

    fn read(&mut self) -> &Value {
        if self.data.is_none() {
            let path = self.data_dir.join("agents.json");
            if path.exists() {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    if let Ok(v) = serde_json::from_str(&text) {
                        self.data = Some(v);
                    }
                }
            }
            if self.data.is_none() {
                self.data = Some(json!({ "agents": [], "seeded": 0 }));
            }
        }
        self.data.as_ref().unwrap()
    }

    fn write(&self) {
        if let Some(data) = &self.data {
            if let Ok(text) = serde_json::to_string_pretty(data) {
                let _ = std::fs::write(self.data_dir.join("agents.json"), text);
            }
        }
    }
}

fn read_agents(data_dir: &PathBuf) -> Value {
    let mut store = AgentsStore::new(data_dir);
    store.read().clone()
}

fn write_agents(data_dir: &PathBuf, data: &Value) {
    let mut store = AgentsStore::new(data_dir);
    store.data = Some(data.clone());
    store.write();
}

// --------------------------------------------------------------------------
// Identity
// --------------------------------------------------------------------------

#[allow(dead_code)]
fn builtin_identity() -> Map<String, Value> {
    json!({
        "name": "Jarvis",
        "avatar": "g:jarvis",
        "personality": "",
        "voice": "",
        "model": null
    })
    .as_object()
    .unwrap()
    .clone()
}

#[allow(dead_code)]
fn normalize_identities(raw: &Value) -> Map<String, Value> {
    let src = raw.as_object().cloned().unwrap_or_default();
    let jarvis = src
        .get(JARVIS)
        .and_then(|v| v.as_object())
        .or_else(|| src.get("dialogue").and_then(|v| v.as_object()));
    let b = builtin_identity();
    let jarvis = match jarvis {
        Some(j) => j,
        None => return Map::new(),
    };
    let mut out = Map::new();
    let b_name = b.get("name").and_then(|v| v.as_str()).unwrap_or("Jarvis");
    let name = clip(
        jarvis.get("name").and_then(|v| v.as_str()).unwrap_or(""),
        NAME_MAX,
    );
    if !name.is_empty() && name != b_name {
        out.insert("name".into(), json!(name));
    }
    let avatar = clean_avatar(jarvis.get("avatar").and_then(|v| v.as_str()).unwrap_or(""));
    if !avatar.is_empty() {
        out.insert("avatar".into(), json!(avatar));
    }
    let personality = jarvis
        .get("personality")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .chars()
        .take(PERSONA_MAX)
        .collect::<String>();
    if !personality.is_empty() {
        out.insert("personality".into(), json!(personality));
    }
    let voice = clean_voice(jarvis.get("voice").and_then(|v| v.as_str()).unwrap_or(""));
    if !voice.is_empty() {
        out.insert("voice".into(), json!(voice));
    }
    if let Some(m) = jarvis.get("model").and_then(|v| v.as_object()) {
        let prov = m
            .get("provider")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let modl = m
            .get("model")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .chars()
            .take(120)
            .collect::<String>();
        if !prov.is_empty() {
            out.insert("model".into(), json!({ "provider": prov, "model": modl }));
        }
    }
    out
}

#[allow(dead_code)]
fn identity_of(id: &str) -> Option<Map<String, Value>> {
    if id != JARVIS {
        return None;
    }
    Some(builtin_identity())
}

// --------------------------------------------------------------------------
/// A name is compared without its accents or punctuation (agents.js `plain`).
fn plain(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'à'..='å' => 'a',
            'ç' => 'c',
            'è'..='ë' => 'e',
            'ì'..='ï' => 'i',
            'ñ' => 'n',
            'ò'..='ö' => 'o',
            'ù'..='ü' => 'u',
            'ý' | 'ÿ' => 'y',
            other => other,
        })
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Jarvis's name and personality (#242): stable until edited, so providers can cache it.
pub fn identity_prompt(settings: &Value, agent_id: &str) -> String {
    if agent_id != JARVIS {
        // added agents are not ported yet: their identity comes with agents.js
        return String::new();
    }
    let it = settings
        .get("agentIdentities")
        .and_then(|v| v.get(JARVIS))
        .cloned()
        .unwrap_or_else(|| json!({}));
    let raw_name = crate::js::string(it.get("name"));
    let name: String = if raw_name.is_empty() {
        "Jarvis".to_owned()
    } else {
        raw_name
            .chars()
            .filter(|c| !matches!(c, '«' | '»' | '"' | '<' | '>' | '[' | ']'))
            .collect()
    };
    let personality = crate::js::string(it.get("personality"));
    let mut p = String::new();
    if plain(&name) != plain("Jarvis") {
        p += &format!(
            "\n\nTON NOM : l'utilisateur t'a appelé « {name} ». Présente-toi sous ce nom si besoin ; l'application, elle, s'appelle toujours Jarvis."
        );
    }
    if !personality.is_empty() {
        p += &format!(
            "\n\nTA PERSONNALITÉ, choisie par l'utilisateur (elle règle ton ton, jamais le format demandé ni les règles ci-dessus) :\n\"\"\"\n{}\n\"\"\"",
            personality.replace("\"\"\"", "")
        );
    }
    p
}

/// The agents Jarvis may hand a task to (#479): nothing until an added agent exists.
pub fn delegation_section(_agents_json: &Value) -> String {
    String::new()
}

// Roster
// --------------------------------------------------------------------------

pub fn roster(agents_json: &Value) -> Vec<Map<String, Value>> {
    let mut out = vec![json!({
        "id": JARVIS,
        "name": "Jarvis",
        "avatar": "g:jarvis",
        "icon": "💬",
        "voice": "",
        "model": null,
        "builtin": true,
        "enabled": true
    })
    .as_object()
    .unwrap()
    .clone()];
    if let Some(agents) = agents_json.get("agents").and_then(|v| v.as_array()) {
        for a in agents {
            if let Some(id) = a.get("id").and_then(|v| v.as_str()) {
                let entry = json!({
                    "id": id,
                    "name": a.get("name").and_then(|v| v.as_str()).unwrap_or(""),
                    "avatar": a.get("avatar").and_then(|v| v.as_str()).unwrap_or(""),
                    "icon": "",
                    "voice": a.get("voice").and_then(|v| v.as_str()).unwrap_or(""),
                    "model": a.get("model"),
                    "builtin": false,
                    "enabled": a.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true)
                });
                if let Some(obj) = entry.as_object() {
                    out.push(obj.clone());
                }
            }
        }
    }
    out
}

// --------------------------------------------------------------------------
// check_input
// --------------------------------------------------------------------------

pub fn check_input(data: &Value, _old: Option<&AgentData>) -> Result<AgentData, String> {
    let name = data
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .chars()
        .take(NAME_MAX)
        .collect::<String>();
    if name.is_empty() {
        return Err("Donne un nom à l'agent.".to_string());
    }

    let icon = data
        .get("icon")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .chars()
        .take(2)
        .collect::<String>();

    let avatar = data
        .get("avatar")
        .and_then(|v| v.as_str())
        .map(clean_avatar)
        .unwrap_or_default();

    let voice = data
        .get("voice")
        .and_then(|v| v.as_str())
        .map(clean_voice)
        .unwrap_or_default();

    let persona = data
        .get("persona")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .chars()
        .take(PERSONA_MAX)
        .collect::<String>();
    if persona.is_empty() {
        return Err("Écris la consigne de l'agent : qui il est et ce qu'il fait.".to_string());
    }
    if persona.chars().count() > PERSONA_MAX {
        return Err(format!(
            "Consigne trop longue ({} caractères au plus).",
            PERSONA_MAX
        ));
    }

    let mut triggers = Vec::new();
    if let Some(t) = data.get("triggers").and_then(|v| v.as_array()) {
        for v in t {
            if let Some(tobj) = v.as_object() {
                let r#type = tobj.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if TRIGGERS.contains(&r#type) {
                    let keyword = tobj
                        .get("keyword")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    let keys = tobj
                        .get("keys")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    triggers.push(Trigger {
                        r#type: r#type.to_string(),
                        keyword,
                        keys,
                    });
                }
            }
        }
    }

    let calls_per_day = data
        .get("limits")
        .and_then(|v| v.as_object())
        .and_then(|v| v.get("callsPerDay"))
        .and_then(|v| v.as_u64())
        .unwrap_or(DEFAULT_CALLS as u64) as usize;
    if !(1..=200).contains(&calls_per_day) {
        return Err("Limite par jour : entre 1 et 200 appels.".to_string());
    }

    let enabled = data
        .get("enabled")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    let id = data
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let created_at = chrono::Utc::now().to_string().to_string();

    Ok(AgentData {
        id,
        name,
        icon,
        avatar,
        voice,
        persona,
        triggers,
        capabilities: Capabilities { tools: Vec::new() },
        model: None,
        limits: Limits { calls_per_day },
        enabled,
        created_at,
        state: Map::new(),
    })
}

// --------------------------------------------------------------------------
// create / edit / remove
// --------------------------------------------------------------------------

pub fn create_agent(data: &Value, data_dir: &PathBuf) -> Result<Map<String, Value>, String> {
    let agent_data = check_input(data, None)?;
    let mut data = read_agents(data_dir);
    if let Some(arr) = data.get_mut("agents").and_then(|v| v.as_array_mut()) {
        if arr.len() >= MAX_AGENTS {
            return Err(format!("Pas plus de {} agents.", MAX_AGENTS));
        }
        arr.push(json!(agent_data));
    }
    write_agents(data_dir, &data);
    let agent = agent_data;
    Ok(json!({ "ok": true, "agent": pub_agent(&agent) })
        .as_object()
        .unwrap()
        .clone())
}

pub fn edit_agent(
    data: &Value,
    old_agent: &AgentData,
    data_dir: &PathBuf,
) -> Result<Map<String, Value>, String> {
    let agent_data = check_input(data, Some(old_agent))?;
    let mut data = read_agents(data_dir);
    let agents = data
        .get("agents")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let pos = agents.iter().position(|a| {
        a.get("id")
            .and_then(|v| v.as_str())
            .map(|s| s == old_agent.id)
            .unwrap_or(false)
    });
    match pos {
        Some(p) => {
            if let Some(arr) = data.get_mut("agents").and_then(|v| v.as_array_mut()) {
                arr[p] = json!(agent_data);
            }
            write_agents(data_dir, &data);
            Ok(json!({ "ok": true, "agent": pub_agent(&agent_data) })
                .as_object()
                .unwrap()
                .clone())
        }
        None => Err("Agent introuvable.".to_string()),
    }
}

pub fn remove_agent(id: &str, data_dir: &PathBuf) -> Result<Map<String, Value>, String> {
    let data = read_agents(data_dir);
    if id == JARVIS {
        return Err(
            "Jarvis est l'agent fourni avec l'application : il ne peut pas être supprimé."
                .to_string(),
        );
    }
    let agents = data
        .get("agents")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    if !agents
        .iter()
        .any(|a| a.get("id").and_then(|v| v.as_str()) == Some(id))
    {
        return Err("Agent introuvable.".to_string());
    }
    let new_agents: Vec<Value> = agents
        .iter()
        .filter(|a| a.get("id").and_then(|v| v.as_str()) != Some(id))
        .cloned()
        .collect();
    let mut data = data;
    if let Some(arr) = data.get_mut("agents").and_then(|v| v.as_array_mut()) {
        *arr = new_agents;
    }
    write_agents(data_dir, &data);
    Ok(json!({ "ok": true }).as_object().unwrap().clone())
}

// --------------------------------------------------------------------------
// pub_agent
// --------------------------------------------------------------------------

pub fn pub_agent(a: &AgentData) -> Map<String, Value> {
    let state = a.state.clone();
    json!({
        "id": a.id,
        "name": a.name,
        "icon": a.icon,
        "avatar": a.avatar,
        "voice": a.voice,
        "persona": a.persona,
        "triggers": a.triggers.iter().map(|t| json!({
            "type": t.r#type,
            "keyword": t.keyword
        })).collect::<Vec<Value>>(),
        "capabilities": { "tools": a.capabilities.tools },
        "model": a.model,
        "limits": { "callsPerDay": a.limits.calls_per_day },
        "enabled": a.enabled,
        "lastAt": state.get("lastAt"),
        "runsToday": 0
    })
    .as_object()
    .unwrap()
    .clone()
}
