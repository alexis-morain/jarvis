// Ollama on this computer (ollama.js): is it running, which models it has, what could be installed.
// Also their download, Ollama's own installer on Windows, and the chat through its own API.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::chain;
use crate::js::string;

const ROOT: &str = "http://127.0.0.1:11434";
const NOT_ANSWERING: &str = "Ollama ne répond pas : ouvre-le, puis réessaie.";

fn re(p: &str) -> &'static regex::Regex {
    crate::regex_once::optional_regex(p).unwrap()
}

const SUGGESTED: [(&str, &str, u64, u64, &str); 5] = [
    (
        "gemma3:1b",
        "Gemma 3 · 1B",
        806,
        4,
        "Très léger, pour un petit ordinateur",
    ),
    (
        "ministral-3:3b",
        "Ministral 3 · 3B",
        2954,
        8,
        "Français (Mistral AI), rapide",
    ),
    (
        "hf.co/OpenLLM-France/Lucie-7B-Instruct-v1.1-gguf",
        "Lucie · 7B",
        4069,
        12,
        "Français, entièrement open source (OpenLLM France)",
    ),
    (
        "ministral-3:8b",
        "Ministral 3 · 8B",
        6022,
        16,
        "Français (Mistral AI), bon équilibre",
    ),
    (
        "gpt-oss:20b",
        "gpt-oss · 20B",
        13793,
        32,
        "Les réponses les plus fines, pour un ordinateur puissant",
    ),
];

fn same_model(a: &str, b: &str) -> bool {
    let n = |x: &str| x.to_lowercase().trim_end_matches(":latest").to_owned();
    n(a) == n(b)
}

async fn get_json(url: &str, timeout_ms: u64) -> Option<Value> {
    let client = reqwest::Client::new();
    let res = client
        .get(url)
        .timeout(std::time::Duration::from_millis(timeout_ms))
        .send()
        .await
        .ok()?;
    if !res.status().is_success() {
        return None;
    }
    res.json().await.ok()
}

/// The version string when Ollama answers, "" when it does not (ollama.js `running`).
pub async fn running() -> String {
    match get_json(&format!("{ROOT}/api/version"), 1500).await {
        Some(d) => {
            let v = crate::js::string(d.get("version"));
            if v.is_empty() {
                "?".to_owned()
            } else {
                v
            }
        }
        None => String::new(),
    }
}

fn app_path() -> String {
    if !cfg!(windows) {
        return String::new();
    }
    let Ok(local) = std::env::var("LOCALAPPDATA") else {
        return String::new();
    };
    let p = std::path::Path::new(&local)
        .join("Programs")
        .join("Ollama")
        .join("ollama app.exe");
    if p.exists() {
        p.to_string_lossy().to_string()
    } else {
        String::new()
    }
}

/// What the local-models screen shows (ollama.js `state`).
pub async fn state() -> Value {
    let version = running().await;
    let mut models: Vec<Value> = Vec::new();
    if !version.is_empty() {
        if let Some(d) = get_json(&format!("{ROOT}/api/tags"), 5000).await {
            models = d
                .get("models")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|m| {
                    json!({
                        "name": crate::js::string(m.get("name")),
                        "sizeMb": (m.get("size").and_then(Value::as_f64).unwrap_or(0.0) / 1e6).round() as u64,
                        "params": crate::js::string(m.get("details").and_then(|x| x.get("parameter_size"))),
                    })
                })
                .filter(|m| !crate::js::string(m.get("name")).is_empty())
                .collect();
        }
    }
    let ram = crate::machine::total_memory_gb();
    let fits: Vec<&str> = SUGGESTED
        .iter()
        .filter(|(_, _, _, min, _)| *min as f64 <= ram + 1.0)
        .map(|(id, _, _, _, _)| *id)
        .collect();
    let last_fit = fits.last().copied();
    let suggested: Vec<Value> = SUGGESTED
        .iter()
        .map(|(id, name, size, min, about)| {
            json!({
                "id": id,
                "name": name,
                "sizeMb": size,
                "minRamGb": min,
                "about": about,
                "fits": fits.contains(id),
                "best": last_fit == Some(*id),
                "installed": models.iter().any(|m| same_model(&crate::js::string(m.get("name")), id)),
            })
        })
        .collect();
    let pulls: Vec<Value> = PULLS
        .lock()
        .unwrap()
        .iter()
        .map(|(name, p)| {
            json!({
                "name": name, "received": p.received, "total": p.total, "error": p.error,
                "percent": p.received * 100 / p.total.max(1),
            })
        })
        .collect();
    let (step, percent, error) = *SETUP.lock().unwrap();
    let present = version.is_empty() && !app_path().is_empty();
    json!({
        "running": !version.is_empty(),
        "version": version,
        "models": models,
        "pulls": pulls,
        "suggested": suggested,
        "setup": {
            "offered": cfg!(windows) && version.is_empty(),
            "present": present,
            "link": "https://ollama.com/download",
            "step": step,
            "percent": percent,
            "error": error,
        },
    })
}

/// What `/api/local-models` answers (server.js `localModels`).
pub async fn local_models(data_dir: &std::path::Path) -> Value {
    let info = crate::machine::info(data_dir, crate::local_engine::pid()).await;
    json!({
        "ramGb": info.get("ramGb").cloned().unwrap_or(json!(0)),
        "freeDiskGb": info.get("freeDiskGb").cloned().unwrap_or(Value::Null),
        "ollama": state().await,
        "whisper": crate::local_engine::status(data_dir),
    })
}

// ---- the models of this computer: download, delete (#516) ----

struct Pull {
    received: u64,
    total: u64,
    error: String,
    /// Changes when the download is stopped or started again: the task of the old one gives up.
    turn: u64,
}

static PULLS: Mutex<BTreeMap<String, Pull>> = Mutex::new(BTreeMap::new());

/// What the user may type: a name of Ollama's library, or a Hugging Face address (the page of a model, or one
/// .gguf file of it). "" when it is neither.
pub fn model_name(input: &str) -> String {
    let s = re(r"(?i)^ollama\s+(run|pull)\s+")
        .replace(input.trim(), "")
        .into_owned();
    if let Some(c) = re(r"(?i)^(?:https?://)?(?:www\.)?(?:huggingface\.co|hf\.co)/([\w.-]+)/([\w.-]+)(:[\w.-]+)?(?:/(?:blob|resolve)/[^/]+/([^?#]+))?").captures(&s) {
        let (owner, repo) = (&c[1], &c[2]);
        if re(r"(?i)^(datasets|spaces|docs|models|collections)$").is_match(owner) {
            return String::new();
        }
        let file = c.get(4).map_or("", |m| m.as_str());
        if !file.is_empty() && !re(r"(?i)^[\w.-]+\.gguf$").is_match(file) {
            return String::new();
        }
        let tag = match file {
            "" => c.get(3).map_or(String::new(), |m| m.as_str().to_owned()),
            f => format!(":{f}"),
        };
        return format!("hf.co/{owner}/{repo}{tag}");
    }
    let s = re(r"(?i)^https?://(www\.)?ollama\.com/(library/)?")
        .replace(&s, "")
        .into_owned();
    let ok = s.len() <= 120 && re(r"^\w[\w.-]*(/\w[\w.-]*)?(:[\w.-]+)?$").is_match(&s);
    if ok {
        s
    } else {
        String::new()
    }
}

fn why_not(message: &str) -> &'static str {
    let says = |p: &str| re(p).is_match(message);
    if says(r"(?i)not exist|not found|file does not|manifest|400|invalid") {
        "Ollama ne trouve pas ce modèle. Vérifie son nom ou son adresse."
    } else if says(r"(?i)space|disk") {
        "Il n'y a plus assez de place sur le disque."
    } else if says(r"(?i)not compatible|gguf|unsupported|newer version|requires") {
        "Ollama ne sait pas lire ce modèle : choisis-en un au format GGUF, ou mets Ollama à jour."
    } else {
        "Le téléchargement s'est interrompu. Réessaie : il reprendra où il en était."
    }
}

/// Downloads a model in the background. Ollama keeps what it already has: a stopped download goes on from there.
pub async fn pull(data_dir: &Path, input: &str) -> Value {
    static TURN: AtomicU64 = AtomicU64::new(1);
    let name = model_name(input);
    if name.is_empty() {
        return json!({ "error": "Je ne reconnais pas ce modèle. Donne son nom chez Ollama (par exemple ministral-3:3b) ou l'adresse de sa page Hugging Face." });
    }
    if running().await.is_empty() {
        return json!({ "error": NOT_ANSWERING });
    }
    let turn = TURN.fetch_add(1, Ordering::Relaxed);
    {
        let mut pulls = PULLS.lock().unwrap();
        if pulls.get(&name).is_some_and(|p| p.error.is_empty()) {
            return json!({ "ok": true, "name": name });
        }
        let fresh = Pull {
            received: 0,
            total: 0,
            error: String::new(),
            turn,
        };
        pulls.insert(name.clone(), fresh);
    }
    let (data_dir, model) = (data_dir.to_path_buf(), name.clone());
    tokio::spawn(async move {
        let done = follow_pull(&model, turn).await;
        let mut pulls = PULLS.lock().unwrap();
        let Some(p) = pulls.get_mut(&model).filter(|p| p.turn == turn) else {
            return;
        };
        match done {
            Ok(()) => {
                pulls.remove(&model);
                drop(pulls);
                add_model(&data_dir, &model, false);
            }
            Err(e) => {
                let short: String = e.chars().take(200).collect();
                let line = format!("Ollama : téléchargement de {model} échoué ({short})");
                crate::wake_log::wake_log(&data_dir, &line);
                p.error = why_not(&e).to_owned();
            }
        }
    });
    json!({ "ok": true, "name": name })
}

/// Reads the progress, one JSON line at a time. Ok also when the user stopped it.
async fn follow_pull(name: &str, turn: u64) -> Result<(), String> {
    let mut res = reqwest::Client::new()
        .post(format!("{ROOT}/api/pull"))
        .timeout(Duration::from_secs(6 * 3600))
        .json(&json!({ "model": name }))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let mut layers: HashMap<String, (u64, u64)> = HashMap::new();
    let (mut buf, mut ok) = (Vec::new(), false);
    loop {
        let chunk = res.chunk().await.map_err(|e| e.to_string())?;
        let last = chunk.is_none();
        buf.extend(chunk.unwrap_or_default());
        if last {
            buf.push(b'\n');
        }
        while let Some(i) = buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buf.drain(..=i).collect();
            let Ok(d) = serde_json::from_slice::<Value>(&line) else {
                continue;
            };
            if d.get("error").is_some() {
                return Err(string(d.get("error")));
            }
            ok = ok || d["status"] == "success";
            let digest = string(d.get("digest"));
            if !digest.is_empty() {
                let n = |k: &str| d[k].as_u64().unwrap_or(0);
                layers.insert(digest, (n("completed"), n("total")));
            }
            let mut pulls = PULLS.lock().unwrap();
            let Some(p) = pulls.get_mut(name).filter(|p| p.turn == turn) else {
                // dropping the request stops Ollama's download
                return Ok(());
            };
            p.received = layers.values().map(|l| l.0).sum();
            p.total = layers.values().map(|l| l.1).sum();
        }
        if last {
            return if ok {
                Ok(())
            } else {
                Err("interrupted".to_owned())
            };
        }
    }
}

pub fn cancel_pull(name: &str) -> Value {
    PULLS.lock().unwrap().remove(name);
    json!({ "ok": true })
}

/// A model just downloaded joins every app's list; `first`: it answers first in the Dialogue.
pub fn add_model(data_dir: &Path, name: &str, first: bool) -> Value {
    let st = crate::settings::read_settings(data_dir);
    let mut chains = serde_json::Map::new();
    for app in chain::APP_IDS {
        let item = json!([{ "provider": "ollama", "model": name }]);
        let item = chain::normalize_list(app, Some(&item));
        let Some(head) = item.first() else {
            return json!({ "error": "Ce nom de modèle n'est pas valide." });
        };
        let list = st["chains"][app].as_array().cloned().unwrap_or_default();
        let list = if first && app == "dialogue" {
            chain::with_head(&list, head)
        } else {
            chain::with_items(&list, &item)
        };
        chains.insert(app.to_owned(), json!(list));
    }
    chain::states_for(data_dir).clear_provider("ollama");
    let base = crate::providers::get("ollama").map_or("", |p| p.base);
    let mut endpoints = st["endpoints"].as_object().cloned().unwrap_or_default();
    let mut urls = endpoints
        .get("ollama")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if !urls.contains(&json!(base)) {
        urls.push(json!(base));
    }
    endpoints.insert("ollama".to_owned(), json!(urls));
    let patch = json!({ "chains": chains, "endpoints": endpoints });
    crate::settings::save_settings(data_dir, &patch);
    json!({ "ok": true })
}

/// Deletes a model from the disk, then from every list.
pub async fn remove_model(data_dir: &Path, name: &str) -> Value {
    let sent = reqwest::Client::new()
        .delete(format!("{ROOT}/api/delete"))
        .timeout(Duration::from_secs(30))
        .json(&json!({ "model": name }))
        .send()
        .await;
    match sent.map(|r| r.status().as_u16()) {
        Ok(200 | 404) => {}
        Ok(_) => return json!({ "error": "Ollama n'a pas pu supprimer ce modèle." }),
        Err(_) => return json!({ "error": NOT_ANSWERING }),
    }
    let st = crate::settings::read_settings(data_dir);
    let mut chains = serde_json::Map::new();
    for list in chain::LISTS {
        let mut items = st["chains"][list].as_array().cloned().unwrap_or_default();
        items.retain(|i| {
            !(i["provider"] == "ollama"
                && string(i.get("baseUrl")).is_empty()
                && same_model(&string(i.get("model")), name))
        });
        chains.insert(list.to_owned(), json!(items));
    }
    crate::settings::save_settings(data_dir, &json!({ "chains": chains }));
    json!({ "ok": true })
}

// ---- installing Ollama on Windows (#517) ----
// Its official installer, run only when Windows finds its signature valid and it is Ollama's. The user goes
// through its window.

/// (step, percent, error): step is "" when nothing is going on.
static SETUP: Mutex<(&str, u64, &str)> = Mutex::new(("", 0, ""));

fn set_setup(step: &'static str, percent: u64, error: &'static str) {
    *SETUP.lock().unwrap() = (step, percent, error);
}

/// Takes the place of the setup in progress; false when there is one already.
fn begin_setup(step: &'static str) -> bool {
    let mut s = SETUP.lock().unwrap();
    let free = s.0.is_empty();
    if free {
        *s = (step, 0, "");
    }
    free
}

fn signed_by_ollama(out: &str) -> bool {
    let mut lines = out.trim().lines();
    lines.next().is_some_and(|l| l.trim() == "Valid")
        && re(r#"(^|,\s*)O="?Ollama Inc\.?"?\s*(,|$)"#).is_match(lines.next().unwrap_or("").trim())
}

async fn started(wait: Duration) {
    let until = Instant::now() + wait;
    while Instant::now() < until {
        if !running().await.is_empty() {
            return set_setup("", 0, "");
        }
        tokio::time::sleep(Duration::from_millis(1500)).await;
    }
    set_setup(
        "",
        0,
        "Ollama ne répond pas encore. Ouvre-le depuis le menu Démarrer.",
    );
}

/// Already there but closed: opening it is enough.
pub fn open() -> Value {
    let path = app_path();
    if path.is_empty() || !begin_setup("start") {
        return json!({ "error": "Ollama n'est pas installé sur cet ordinateur." });
    }
    if std::process::Command::new(path).spawn().is_err() {
        set_setup("", 0, "");
        return json!({ "error": "Ollama ne s'est pas ouvert." });
    }
    tokio::spawn(started(Duration::from_secs(60)));
    json!({ "ok": true })
}

pub fn install(data_dir: &Path) -> Value {
    if !cfg!(windows) {
        return json!({ "error": "Sur cet ordinateur, installe Ollama depuis son site : ollama.com/download." });
    }
    if !begin_setup("download") {
        return json!({ "ok": true });
    }
    let data_dir = data_dir.to_path_buf();
    tokio::spawn(async move {
        let mut buf = [0u8; 4];
        let _ = getrandom::getrandom(&mut buf);
        let id: String = buf.iter().map(|b| format!("{b:02x}")).collect();
        let dir = data_dir.join(format!("ollama-setup-{id}"));
        let done = run_setup(&dir.join("OllamaSetup.exe")).await;
        let _ = std::fs::remove_dir_all(&dir);
        match done {
            Ok(()) => {
                set_setup("start", 100, "");
                started(Duration::from_secs(120)).await;
            }
            Err(e) => {
                crate::wake_log::wake_log(&data_dir, &format!("Installation d'Ollama : {e}"));
                set_setup("", 0, e);
            }
        }
    });
    json!({ "ok": true })
}

async fn run_setup(file: &Path) -> Result<(), &'static str> {
    use crate::local_engine::{download, quiet};
    download(
        "https://ollama.com/download/OllamaSetup.exe",
        file,
        None,
        |got, total| set_setup("download", got * 100 / total.max(1), ""),
    )
    .await
    .map_err(|code| match code {
        "installFailed" => "Il n'y a plus assez de place sur le disque.",
        _ => "Le téléchargement d'Ollama a échoué. Vérifie ta connexion, puis réessaie.",
    })?;
    set_setup("check", 100, "");
    let check = quiet("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg("$s = Get-AuthenticodeSignature -LiteralPath $env:JARVIS_CHECK; $s.Status; $s.SignerCertificate.Subject")
        .env("JARVIS_CHECK", file)
        .kill_on_drop(true)
        .output();
    let signed = match tokio::time::timeout(Duration::from_secs(180), check).await {
        Ok(Ok(o)) => o.status.success() && signed_by_ollama(&String::from_utf8_lossy(&o.stdout)),
        _ => false,
    };
    if !signed {
        return Err("Le fichier téléchargé n'est pas signé par Ollama : Jarvis ne l'a pas ouvert.");
    }
    set_setup("window", 100, "");
    tokio::process::Command::new(file)
        .status()
        .await
        .map(|_| ())
        .map_err(|_| "L'installateur d'Ollama ne s'est pas ouvert.")
}

// ---- the chat, through Ollama's own API ----
// Its OpenAI-compatible one cannot set the context size, and Ollama then cuts a long text without a word (#515).

const GB: f64 = 1e9;
const MIN_CTX: i64 = 4096;
const MAX_CTX: i64 = 131_072;
/// Ollama on another computer: its memory is unknown.
const REMOTE_CTX: i64 = 16_384;
/// Changing the size reloads the model: a smaller question keeps the size in use.
const STICKY: Duration = Duration::from_secs(600);

fn root_of(base: &str) -> &str {
    let b = base.trim_end_matches('/');
    b.strip_suffix("/v1").unwrap_or(b)
}

async fn ask(
    method: reqwest::Method,
    url: String,
    key: &str,
    body: Value,
    timeout: Duration,
) -> Result<(u16, Value), reqwest::Error> {
    let mut req = reqwest::Client::new()
        .request(method, url)
        .timeout(timeout.max(Duration::from_secs(1)));
    if !key.is_empty() {
        req = req.header("Authorization", format!("Bearer {key}"));
    }
    if !body.is_null() {
        req = req.json(&body);
    }
    let res = req.send().await?;
    let status = res.status().as_u16();
    Ok((status, res.json().await.unwrap_or_default()))
}

/// Is this address a real Ollama? LM Studio, llama.cpp… share the same entry of the settings but not this API.
pub async fn is(base: &str, key: &str) -> bool {
    static KNOWN: Mutex<BTreeMap<String, (Instant, bool)>> = Mutex::new(BTreeMap::new());
    let root = root_of(base).to_owned();
    if let Some((at, yes)) = KNOWN.lock().unwrap().get(&root) {
        if at.elapsed() < Duration::from_secs(300) {
            return *yes;
        }
    }
    let url = format!("{root}/api/version");
    let wait = Duration::from_secs(2);
    let Ok((status, d)) = ask(reqwest::Method::GET, url, key, Value::Null, wait).await else {
        return false;
    };
    let yes = status == 200 && d["version"].is_string();
    KNOWN.lock().unwrap().insert(root, (Instant::now(), yes));
    yes
}

/// Rough on purpose, a little high: about 3 characters a token in our languages, one in the scripts without
/// spaces or with few merges.
fn tokens(text: &str) -> i64 {
    let wide = |c: &char| matches!(*c, '\u{400}'..='\u{1FFF}' | '\u{2E80}'..='\u{FFFF}');
    let (all, wide) = (text.chars().count(), text.chars().filter(wide).count());
    ((all - wide) as f64 / 3.0 + wide as f64 / 1.3).ceil() as i64
}

/// What a model is: its own longest context, the bytes a token costs, its size, and whether it runs elsewhere.
#[derive(Clone, Copy)]
struct Info {
    max: i64,
    per_token: f64,
    bytes: f64,
    cloud: bool,
}

async fn info_of(root: &str, model: &str, key: &str) -> Info {
    static INFOS: Mutex<BTreeMap<String, (Instant, Info)>> = Mutex::new(BTreeMap::new());
    let id = format!("{root} {model}");
    if let Some((at, info)) = INFOS.lock().unwrap().get(&id) {
        if at.elapsed() < Duration::from_secs(600) {
            return *info;
        }
    }
    let mut out = Info {
        max: 0,
        per_token: 131_072.0,
        bytes: 5.0 * GB,
        cloud: false,
    };
    let wait = Duration::from_secs(5);
    let show = format!("{root}/api/show");
    let body = json!({ "model": model });
    if let Ok((_, d)) = ask(reqwest::Method::POST, show, key, body, wait).await {
        let mi = &d["model_info"];
        let arch = string(mi.get("general.architecture"));
        let n = |f: &str| mi[format!("{arch}.{f}")].as_f64().unwrap_or(0.0);
        out.max = n("context_length") as i64;
        let or = |a: f64, b: f64| if a > 0.0 { a } else { b };
        let heads = n("attention.head_count");
        let kv = or(n("attention.head_count_kv"), heads);
        let head = or(
            n("attention.key_length"),
            n("embedding_length") / heads.max(1.0),
        );
        let cost = 2.0 * n("block_count") * kv * head * 2.0; // keys and values, 2 bytes each
        out.per_token = or(cost, out.per_token);
    }
    let tags = format!("{root}/api/tags");
    if let Ok((_, d)) = ask(reqwest::Method::GET, tags, key, Value::Null, wait).await {
        let list = d["models"].as_array().cloned().unwrap_or_default();
        if let Some(m) = list
            .iter()
            .find(|m| same_model(&string(m.get("name")), model))
        {
            out.bytes = m["size"].as_f64().filter(|b| *b > 0.0).unwrap_or(out.bytes);
            out.cloud = !string(m.get("remote_model")).is_empty();
        }
    }
    INFOS.lock().unwrap().insert(id, (Instant::now(), out));
    out
}

/// The most tokens this model can hold: its own maximum, and what `ram` (0: another computer) leaves once the
/// model is loaded.
fn room(info: Info, ram: f64) -> i64 {
    let mut most = match (info.cloud, ram > 0.0) {
        (true, _) => MAX_CTX,
        (_, true) => ((ram * 0.7 - info.bytes) / info.per_token) as i64,
        _ => REMOTE_CTX,
    };
    let own = if info.max > 0 { info.max } else { MAX_CTX };
    most = most.min(own).max(MIN_CTX.min(own)).min(MAX_CTX);
    if most >= 1024 {
        most / 1024 * 1024
    } else {
        most
    }
}

const CUT: &str = "\n[… passage retiré : trop long pour ce modèle …]\n";

fn cut_middle(text: &str, max: i64) -> String {
    let all = tokens(text);
    if all <= max {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let keep = (chars.len() as f64 * max as f64 / all as f64) as usize;
    let half = (keep.saturating_sub(CUT.chars().count()).max(200) / 2).min(chars.len() / 2);
    let (a, b) = (&chars[..half], &chars[chars.len() - half..]);
    a.iter().collect::<String>() + CUT + &b.iter().collect::<String>()
}

/// A conversation that does not fit: its oldest messages go first, then the middle of what is left.
fn shrink(system: &str, history: &[Value], max: i64) -> (String, Vec<Value>) {
    let system = cut_middle(system, max * 6 / 10);
    let left = max - tokens(&system);
    let mut h = history.to_vec();
    let size = |h: &[Value]| -> i64 { h.iter().map(|m| tokens(&string(m.get("text")))).sum() };
    while h.len() > 1 && (size(&h) > left || h[0]["role"] == "assistant") {
        h.remove(0);
    }
    if let Some(last) = h.last_mut() {
        last["text"] = json!(cut_middle(&string(last.get("text")), left));
    }
    (system, h)
}

fn images_of(m: &Value) -> Vec<Value> {
    crate::attachments::files_of(m)
        .iter()
        .filter(|f| string(f.get("mime")).starts_with("image/"))
        .map(|f| json!(string(f.get("data"))))
        .collect()
}

/// The size a model runs with and since when, and the most it took when the memory was short.
#[derive(Clone, Copy, Default)]
struct Size {
    ctx: i64,
    at: Option<Instant>,
    cap: i64,
}
static SIZES: Mutex<BTreeMap<String, Size>> = Mutex::new(BTreeMap::new());

/// Same answer as chat.rs's `chat_once`. `strict`: a task that must not lose a word fails with tooLong and room
/// (tokens) rather than being cut; otherwise the answer carries cut: true.
pub async fn chat(
    base: &str,
    key: &str,
    model: &str,
    system: &str,
    history: &[Value],
    opts: &crate::chat::ChatOpts,
) -> Value {
    let root = root_of(base);
    let id = format!("{root} {model}");
    let until = Instant::now() + Duration::from_millis(opts.timeout_ms);
    let info = info_of(root, model, key).await;
    let host = crate::providers::hostname_of(root);
    let here = re(r"^(127\.|localhost$|\[?::1\]?$)").is_match(&host);
    let ram = if here {
        crate::machine::total_memory_gb() * GB
    } else {
        0.0
    };
    for _ in 0..5 {
        let used = SIZES.lock().unwrap().get(&id).copied().unwrap_or_default();
        let max = room(info, ram).min(if used.cap > 0 { used.cap } else { MAX_CTX });
        // the answer takes its place in the same size
        let reserve = opts.max_tokens.min(4096).min(max / 3);
        let most = max - reserve;
        let images = history
            .iter()
            .map(|m| images_of(m).len() as i64)
            .sum::<i64>()
            * 1000;
        let said = |m: &Value| tokens(&string(m.get("text"))) + 8;
        let mut need = tokens(system) + history.iter().map(said).sum::<i64>() + images;
        let (mut s, mut h, mut cut) = (system.to_owned(), history.to_vec(), false);
        if need > most {
            if opts.strict {
                return json!({
                    "status": 400, "tooLong": true, "room": most,
                    "body": { "error": { "message": "context length exceeded" } },
                    "error": format!("Ce texte est trop long pour {model} sur cet ordinateur."),
                });
            }
            (s, h) = shrink(system, history, most - images);
            (need, cut) = (most, true);
        }
        let mut ctx = MIN_CTX;
        while ctx < need + reserve {
            ctx *= 2;
        }
        if used.at.is_some_and(|t| t.elapsed() < STICKY) {
            ctx = ctx.max(used.ctx);
        }
        ctx = ctx.min(max);
        let mut messages = Vec::new();
        if !s.is_empty() {
            messages.push(json!({ "role": "system", "content": s }));
        }
        for m in &h {
            let role = if m["role"] == "assistant" {
                "assistant"
            } else {
                "user"
            };
            let mut o = json!({ "role": role, "content": string(m.get("text")) });
            let pics = images_of(m);
            if !pics.is_empty() {
                o["images"] = json!(pics);
            }
            messages.push(o);
        }
        let mut options =
            json!({ "num_ctx": ctx, "num_predict": reserve.max(opts.max_tokens.min(ctx - need)) });
        if let Some(t) = opts.temperature {
            options["temperature"] = json!(t);
        }
        let body =
            json!({ "model": model, "stream": false, "options": options, "messages": messages });
        let left = until.saturating_duration_since(Instant::now());
        let sent = ask(
            reqwest::Method::POST,
            format!("{root}/api/chat"),
            key,
            body,
            left,
        )
        .await;
        let (status, d) = match sent {
            Ok(x) => x,
            Err(e) => {
                return json!({ "status": 0, "timedOut": e.is_timeout(), "error": NOT_ANSWERING })
            }
        };
        let e = match string(d["error"].get("message")) {
            m if m.is_empty() => string(d.get("error")),
            m => m,
        };
        // not enough memory for this size after all: half of it
        if status >= 500 && re(r"(?i)memory|alloc").is_match(&e) && ctx > MIN_CTX {
            let cap = (ctx / 2).max(MIN_CTX);
            SIZES.lock().unwrap().insert(
                id.clone(),
                Size {
                    cap,
                    ..Default::default()
                },
            );
            continue;
        }
        if status != 200 {
            let shown = if e.is_empty() { NOT_ANSWERING } else { &e };
            return json!({ "status": status, "error": shown, "body": { "error": { "message": e } } });
        }
        let at = Some(Instant::now());
        SIZES.lock().unwrap().insert(
            id,
            Size {
                ctx,
                at,
                cap: used.cap,
            },
        );
        let text = re(r"(?s)<think>.*?</think>")
            .replace_all(&string(d["message"].get("content")), "")
            .trim()
            .to_owned();
        let n = |k: &str| d[k].as_u64().unwrap_or(0);
        let mut out = json!({
            "status": 200, "text": text,
            "usage": { "prompt": n("prompt_eval_count"), "out": n("eval_count"), "cached": 0 },
        });
        if cut {
            out["cut"] = json!(true);
        }
        return out;
    }
    json!({ "status": 500, "error": "Il n'y a pas assez de mémoire pour ce modèle sur cet ordinateur." })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_model_name_or_its_address() {
        for (said, name) in [
            ("ollama run ministral-3:3b", "ministral-3:3b"),
            ("https://ollama.com/library/gemma3", "gemma3"),
            ("https://huggingface.co/a/b-gguf", "hf.co/a/b-gguf"),
            (
                "hf.co/a/b/blob/main/x.Q4.gguf?download=true",
                "hf.co/a/b:x.Q4.gguf",
            ),
            ("hf.co/a/b/blob/main/readme.md", ""),
            ("https://huggingface.co/datasets/x", ""),
            ("rm -rf /", ""),
            ("../../x", ""),
        ] {
            assert_eq!(model_name(said), name, "{said}");
        }
    }

    #[test]
    fn only_runs_what_ollama_signed() {
        assert!(signed_by_ollama(
            "Valid\r\nCN=Ollama Inc., O=Ollama Inc., L=Toronto"
        ));
        assert!(!signed_by_ollama("NotSigned\r\n"));
        assert!(!signed_by_ollama("Valid\r\nCN=Ollama Inc., O=Someone, L=X"));
        assert!(!signed_by_ollama("Valid\r\nO=Ollama Inc. Fake"));
    }

    #[test]
    fn cuts_the_oldest_messages_to_fit() {
        let m = |role: &str, n: usize| json!({ "role": role, "text": "a".repeat(n) });
        let (s, h) = shrink(
            "règles",
            &[m("user", 9000), m("assistant", 30), m("user", 300)],
            1000,
        );
        assert_eq!((s.as_str(), h.len()), ("règles", 1));
        let (_, h) = shrink("", &[m("user", 9000)], 1000);
        let text = string(h[0].get("text"));
        assert!(text.contains(CUT) && tokens(&text) <= 1000);
        let info = Info {
            max: 32_768,
            per_token: 131_072.0,
            bytes: 5.0 * GB,
            cloud: false,
        };
        assert_eq!(room(info, 16.0 * GB), 32_768);
        assert_eq!(room(info, 8.0 * GB), MIN_CTX);
        assert_eq!(room(info, 0.0), REMOTE_CTX);
    }

    #[test]
    fn a_new_model_joins_the_lists() {
        let d = std::env::temp_dir().join(format!("jarvis-ollama-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(add_model(&d, "gemma3:1b", true)["ok"], true);
        let st = crate::settings::read_settings(&d);
        assert_eq!(st["chains"]["dialogue"][0]["model"], "gemma3:1b");
        assert!(st["chains"]["focus"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["model"] == "gemma3:1b"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
