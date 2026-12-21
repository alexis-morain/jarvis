// Ollama on this computer (ollama.js): is it running, which models it has, what could be installed.
// Only the read side is ported: downloading a model, cancelling and removing are not.

use serde_json::{json, Value};

const ROOT: &str = "http://127.0.0.1:11434";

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
    let present = version.is_empty() && !app_path().is_empty();
    json!({
        "running": !version.is_empty(),
        "version": version,
        "models": models,
        "pulls": [],
        "suggested": suggested,
        "setup": {
            "offered": cfg!(windows) && version.is_empty(),
            "present": present,
            "link": "https://ollama.com/download",
            "step": "",
            "percent": 0,
            "error": "",
        },
    })
}

/// What `/api/local-models` answers (server.js `localModels`).
pub async fn local_models(data_dir: &std::path::Path) -> Value {
    let info = crate::machine::info(data_dir, 0).await;
    json!({
        "ramGb": info.get("ramGb").cloned().unwrap_or(json!(0)),
        "freeDiskGb": info.get("freeDiskGb").cloned().unwrap_or(Value::Null),
        "ollama": state().await,
        "whisper": crate::ai_settings::local_status(),
    })
}
