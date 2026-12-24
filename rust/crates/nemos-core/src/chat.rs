// The chat providers: Gemini's own API, the OpenAI-compatible services and Anthropic. Port of the
// HTTP part of providers.js plus `callGemini`/`friendlyError` of server.js. The subscription CLIs
// (#565) and Ollama's own API are not here yet; the prompt orchestration lives in server.js (#603).

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::attachments;
use crate::js::string;
use crate::providers;

pub const GEMINI_API: &str = "https://generativelanguage.googleapis.com/v1beta";

pub const NO_IMAGE_NOTE: &str = "\n\nCe modèle ne lit pas les images : la capture ou l'image jointe a été retirée. Réponds à partir du texte fourni (le texte de la fenêtre, s'il est donné) ; s'il ne suffit pas, dis simplement que tu ne peux pas voir l'image.";

/// Models that refuse the "low thinking" setting (a 400), remembered once.
static NO_THINKING: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn no_thinking() -> &'static Mutex<Option<HashSet<String>>> {
    &NO_THINKING
}

fn re(pattern: &str) -> &'static Regex {
    crate::regex_once::optional_regex(pattern).unwrap()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// A message the user can understand, per HTTP status (providers.js `friendly`).
pub fn friendly(status: u16, msg: &str, name: &str) -> String {
    if status == 401 || status == 403 {
        return format!(
            "{name} refuse la clé. Vérifie-la dans les réglages (Intelligence artificielle)."
        );
    }
    if status == 429 {
        return format!("{name} : limite atteinte ou crédit épuisé. Réessaie plus tard.");
    }
    if status == 404 {
        return format!(
            "{name} ne connaît pas ce modèle. Choisis-en un autre sous la barre de texte."
        );
    }
    if status >= 500 {
        return format!("{name} ne répond pas pour le moment. Réessaie dans un instant.");
    }
    if status == 0 {
        return format!("Impossible de joindre {name}. {msg}")
            .trim()
            .to_owned();
    }
    if msg.is_empty() {
        format!("{name} : erreur {status}")
    } else {
        format!("{name} : {msg}")
    }
}

/// Gemini's own wording (server.js `friendlyError`).
pub fn friendly_error(status: u16, data: &Value) -> String {
    let msg = data
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if status == 400 && msg.contains("API key") {
        return "Ma clé Gemini est refusée. Ouvre les réglages, en haut à droite, pour la remplacer.".to_owned();
    }
    if status == 403 {
        return "Google refuse l'accès avec cette clé. Vérifie qu'elle vient bien de Google AI Studio.".to_owned();
    }
    if status == 429 {
        return "J'ai atteint la limite gratuite de Gemini pour le moment. Réessaie dans une minute.".to_owned();
    }
    if status >= 500 {
        return "Les serveurs de Gemini ne répondent pas. Réessaie dans un instant.".to_owned();
    }
    format!("Je n'ai pas pu joindre Gemini. {msg}")
}

/// The headers of a provider's request.
pub fn headers_for(id: &str, key: &str) -> Vec<(String, String)> {
    if providers::get(id).is_some_and(|p| p.kind == "anthropic") {
        return vec![
            ("Content-Type".to_owned(), "application/json".to_owned()),
            ("x-api-key".to_owned(), key.to_owned()),
            ("anthropic-version".to_owned(), "2026-10-21".to_owned()),
        ];
    }
    let mut out = vec![("Content-Type".to_owned(), "application/json".to_owned())];
    // Google takes a Bearer for an OAuth token and answers 401 to an API key sent that way (#723)
    if id == "gemini" {
        out.push(("x-goog-api-key".to_owned(), key.to_owned()));
        return out;
    }
    if !key.is_empty() {
        out.push(("Authorization".to_owned(), format!("Bearer {key}")));
    }
    if id == "openrouter" {
        out.push(("HTTP-Referer".to_owned(), "http://localhost".to_owned()));
        out.push(("X-Title".to_owned(), "Nemos".to_owned()));
    }
    out
}

fn request(
    c: &reqwest::Client,
    url: &str,
    id: &str,
    key: &str,
    body: &Value,
) -> reqwest::RequestBuilder {
    let mut req = c.post(url);
    for (k, v) in headers_for(id, key) {
        req = req.header(k, v);
    }
    // the body last: before the headers, Content-Type would be sent twice, which Scaleway refuses
    req.json(body)
}

/// The rate-limit headers chain.js reads to pause a model, lowercased.
pub fn rate_headers(headers: &reqwest::header::HeaderMap) -> Value {
    let mut out = Map::new();
    for (k, v) in headers {
        let name = k.as_str().to_lowercase();
        if name.starts_with("retry-after")
            || name.starts_with("x-ratelimit-")
            || name.starts_with("anthropic-ratelimit-")
        {
            if let Ok(text) = v.to_str() {
                out.insert(name, json!(text));
            }
        }
    }
    Value::Object(out)
}

/// A text-only model refusing the images of a request (#304), e.g. "glm-5.3 is not a multimodal model".
pub fn refuses_image(r: &Value) -> bool {
    if r.get("status").and_then(Value::as_u64) != Some(400) {
        return false;
    }
    let body = serde_json::to_string(r.get("body").unwrap_or(&json!({})))
        .unwrap_or_default()
        .chars()
        .take(2000)
        .collect::<String>();
    let error = string(r.get("error"));
    re(r"(?i)multi-?modal|vision|image").is_match(&format!("{error} {body}"))
}

/// The same messages without their images (PDFs and text kept).
pub fn without_images(history: &[Value]) -> Vec<Value> {
    history
        .iter()
        .map(|m| {
            let has = m.get("image").is_some_and(|v| !v.is_null())
                || m.get("files")
                    .and_then(Value::as_array)
                    .is_some_and(|f| !f.is_empty());
            if !has {
                return m.clone();
            }
            let mut out = m.as_object().cloned().unwrap_or_default();
            out.remove("image");
            if let Some(files) = out.get("files").and_then(Value::as_array).cloned() {
                out.insert(
                    "files".to_owned(),
                    Value::Array(
                        files
                            .into_iter()
                            .filter(|f| !string(f.get("mime")).starts_with("image/"))
                            .collect(),
                    ),
                );
            }
            Value::Object(out)
        })
        .collect()
}

pub fn has_images(history: &[Value]) -> bool {
    history.iter().any(|m| {
        attachments::files_of(m)
            .iter()
            .any(|f| string(f.get("mime")).starts_with("image/"))
    })
}

/// The label shown under each answer, e.g. "Groq · openai/gpt-oss-120b".
pub fn label(id: &str, base_url: &str, model: &str) -> String {
    let mut name = providers::get(id)
        .map(|p| p.short.to_owned())
        .unwrap_or_else(|| id.to_owned());
    if id == "ollama" && !base_url.is_empty() {
        let local = providers::local_name(base_url);
        let host = providers::hostname_of(base_url);
        if !local.is_empty() {
            name = local;
        } else if !host.is_empty() {
            name = host;
        }
    }
    if name.is_empty() {
        let base = providers::base_of(id, base_url);
        let host = providers::hostname_of(&base);
        name = if host.is_empty() {
            "?".to_owned()
        } else {
            host
        };
    }
    if model.is_empty() {
        name
    } else {
        format!("{name} · {model}")
    }
}

/// Options of one call.
#[derive(Clone)]
pub struct ChatOpts {
    pub max_tokens: i64,
    pub timeout_ms: u64,
    pub temperature: Option<f64>,
    pub strict: bool,
}

impl Default for ChatOpts {
    fn default() -> Self {
        Self {
            max_tokens: 8192,
            timeout_ms: 120_000,
            temperature: None,
            strict: false,
        }
    }
}

fn client(timeout_ms: u64) -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_millis(timeout_ms))
        .build()
        .ok()
}

/// The answer of Gemini's generateContent API: `{ status, data }` (data holds the candidates or the error).
pub async fn call_gemini(
    key: &str,
    model: &str,
    system: &str,
    history: &[Value],
    timeout_ms: u64,
    with_thinking: bool,
    opts: &ChatOpts,
) -> Value {
    let started = now_ms();
    let mut thinking = with_thinking
        && !no_thinking()
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|s| s.contains(model)))
            .unwrap_or(false);
    let mut retried = false;
    let mut timeout = timeout_ms;
    loop {
        let mut gen = Map::new();
        gen.insert(
            "temperature".to_owned(),
            json!(opts.temperature.unwrap_or(0.8)),
        );
        gen.insert(
            "maxOutputTokens".to_owned(),
            json!(if opts.max_tokens > 0 {
                opts.max_tokens
            } else {
                8192
            }),
        );
        if thinking {
            gen.insert(
                "thinkingConfig".to_owned(),
                json!({ "thinkingLevel": "low" }),
            );
        }
        let contents: Vec<Value> = history
            .iter()
            .map(|m| {
                let mut parts: Vec<Value> = attachments::files_of(m)
                    .iter()
                    .map(|f| {
                        json!({ "inlineData": { "mimeType": string(f.get("mime")), "data": string(f.get("data")) } })
                    })
                    .collect();
                parts.push(json!({ "text": string(m.get("text")) }));
                json!({
                    "role": if m.get("role").and_then(Value::as_str) == Some("assistant") { "model" } else { "user" },
                    "parts": parts,
                })
            })
            .collect();
        let body = json!({
            "systemInstruction": { "parts": [{ "text": system }] },
            "contents": contents,
            "generationConfig": Value::Object(gen),
        });
        let Some(c) = client(timeout) else {
            return json!({ "status": 0, "data": {} });
        };
        let sent = c
            .post(format!("{GEMINI_API}/models/{model}:generateContent"))
            .header("Content-Type", "application/json")
            .header("x-goog-api-key", key)
            .json(&body)
            .send()
            .await;
        let res = match sent {
            Ok(r) => r,
            Err(e) => {
                return json!({ "status": 0, "timedOut": e.is_timeout(), "data": {} });
            }
        };
        let status = res.status().as_u16();
        let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
        let msg = string(data.get("error").and_then(|e| e.get("message")));
        let invalid = data
            .get("error")
            .and_then(|e| e.get("status"))
            .and_then(Value::as_str)
            == Some("INVALID_ARGUMENT");
        if thinking
            && status == 400
            && !msg.contains("API key")
            && (msg.contains("thinking") || invalid)
        {
            // Only blame the setting when the request goes through without it.
            thinking = false;
            retried = true;
            let elapsed = now_ms() - started;
            timeout = std::cmp::max(3000, timeout_ms as i64 - elapsed) as u64;
            continue;
        }
        if retried && status != 400 {
            if let Ok(mut g) = no_thinking().lock() {
                g.get_or_insert_with(HashSet::new).insert(model.to_owned());
            }
        }
        return json!({ "status": status, "data": data });
    }
}

/// One call to an OpenAI-compatible service or to Anthropic (providers.js `chatOnce`).
pub async fn chat_once(
    id: &str,
    base_url: &str,
    key: &str,
    model: &str,
    system: &Value,
    history: &[Value],
    opts: &ChatOpts,
) -> Value {
    let base = providers::base_of(id, base_url);
    let shown = providers::display_name(id, base_url);
    if base.is_empty() {
        return json!({ "status": 0, "error": "Adresse du service manquante : complète-la dans les réglages." });
    }
    let optional = providers::get(id).is_some_and(|p| p.key_optional);
    if key.is_empty() && !optional {
        return json!({ "status": 0, "error": format!("Il me faut ta clé {shown} : ajoute-la dans les réglages (Intelligence artificielle).") });
    }
    if id == "ollama" && crate::ollama::is(&base, key).await {
        let system = match system.as_array() {
            Some(a) => a.iter().map(|x| string(Some(x))).collect(),
            None => string(Some(system)),
        };
        return crate::ollama::chat(&base, key, model, &system, history, opts).await;
    }
    let Some(c) = client(opts.timeout_ms) else {
        return json!({ "status": 0, "error": friendly(0, "", &shown) });
    };
    let anthropic = providers::get(id).is_some_and(|p| p.kind == "anthropic");
    let (url, body) = if anthropic {
        let system_part = if let Some(arr) = system.as_array() {
            Value::Array(
                arr.iter()
                    .filter(|x| !string(Some(x)).is_empty())
                    .map(|x| json!({ "type": "text", "text": string(Some(x)), "cache_control": { "type": "ephemeral" } }))
                    .collect(),
            )
        } else {
            system.clone()
        };
        let messages: Vec<Value> = history
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let files = attachments::files_of(m);
                let text = string(m.get("text"));
                let content = if system.is_array()
                    && i + 2 == history.len()
                    && !text.trim().is_empty()
                    && files.is_empty()
                {
                    json!([{ "type": "text", "text": text, "cache_control": { "type": "ephemeral" } }])
                } else if !files.is_empty() {
                    let mut parts: Vec<Value> = files
                        .iter()
                        .map(|f| {
                            let kind = if string(f.get("mime")) == "application/pdf" {
                                "document"
                            } else {
                                "image"
                            };
                            json!({ "type": kind, "source": { "type": "base64", "media_type": string(f.get("mime")), "data": string(f.get("data")) } })
                        })
                        .collect();
                    parts.push(json!({ "type": "text", "text": text }));
                    Value::Array(parts)
                } else {
                    json!(text)
                };
                json!({
                    "role": if m.get("role").and_then(Value::as_str) == Some("assistant") { "assistant" } else { "user" },
                    "content": content,
                })
            })
            .collect();
        let mut b = json!({
            "model": model,
            "max_tokens": std::cmp::min(opts.max_tokens, 16000),
            "system": system_part,
            "messages": messages,
        });
        if re(r"^claude-(opus-5|sonnet-5-5|fable)").is_match(model) {
            if let Some(o) = b.as_object_mut() {
                o.insert("fallbacks".to_owned(), json!("default"));
            }
        }
        (format!("{base}/messages"), b)
    } else {
        let system_text = if let Some(arr) = system.as_array() {
            arr.iter()
                .map(|x| string(Some(x)))
                .collect::<Vec<_>>()
                .join("")
        } else {
            string(Some(system))
        };
        let mut messages: Vec<Value> = vec![json!({ "role": "system", "content": system_text })];
        for m in history {
            let files = attachments::files_of(m);
            let content = if files.is_empty() {
                json!(string(m.get("text")))
            } else {
                let mut parts: Vec<Value> =
                    vec![json!({ "type": "text", "text": string(m.get("text")) })];
                for f in &files {
                    let mime = string(f.get("mime"));
                    if mime == "application/pdf" {
                        let name = {
                            let n = string(f.get("name"));
                            if n.is_empty() {
                                "document.pdf".to_owned()
                            } else {
                                n
                            }
                        };
                        parts.push(json!({ "type": "file", "file": { "filename": name, "file_data": format!("data:application/pdf;base64,{}", string(f.get("data"))) } }));
                    } else {
                        parts.push(json!({ "type": "image_url", "image_url": { "url": format!("data:{mime};base64,{}", string(f.get("data"))) } }));
                    }
                }
                Value::Array(parts)
            };
            messages.push(json!({
                "role": if m.get("role").and_then(Value::as_str) == Some("assistant") { "assistant" } else { "user" },
                "content": content,
            }));
        }
        (
            format!("{base}/chat/completions"),
            json!({ "model": model, "messages": messages, "max_tokens": opts.max_tokens }),
        )
    };
    let req = request(&c, &url, id, key, &body);
    let res = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            let reason = if e.is_timeout() {
                "(délai dépassé)".to_owned()
            } else {
                e.to_string()
            };
            return json!({
                "status": 0,
                "timedOut": e.is_timeout(),
                "error": friendly(0, &reason, &shown),
            });
        }
    };
    let status = res.status().as_u16();
    let headers = rate_headers(res.headers());
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    if status != 200 {
        let detail = data
            .get("error")
            .map(|e| e.get("message").cloned().unwrap_or_else(|| e.clone()))
            .unwrap_or(Value::Null);
        let detail = match &detail {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        };
        return json!({ "status": status, "error": friendly(status, &detail, &shown), "headers": headers, "body": data });
    }
    if anthropic {
        if data.get("stop_reason").and_then(Value::as_str) == Some("refusal") {
            return json!({ "status": 200, "error": "Claude a refusé de répondre à cette demande." });
        }
        let text: String = data
            .get("content")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                    .map(|b| string(b.get("text")))
                    .collect::<Vec<_>>()
                    .join("")
            })
            .unwrap_or_default();
        let u = data.get("usage").cloned().unwrap_or_else(|| json!({}));
        let cached = u
            .get("cache_read_input_tokens")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        return json!({
            "status": 200,
            "text": text.trim(),
            "headers": headers,
            "usage": {
                "prompt": u.get("input_tokens").and_then(Value::as_i64).unwrap_or(0) + cached + u.get("cache_creation_input_tokens").and_then(Value::as_i64).unwrap_or(0),
                "cached": cached,
                "out": u.get("output_tokens").and_then(Value::as_i64).unwrap_or(0),
            },
        });
    }
    let content = data
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .cloned()
        .unwrap_or(Value::Null);
    let text = re(r"(?s)<think>.*?</think>")
        .replace_all(&string(Some(&content)), "")
        .trim()
        .to_owned();
    let u = data.get("usage").cloned().unwrap_or_else(|| json!({}));
    json!({
        "status": 200,
        "text": text,
        "headers": headers,
        "usage": {
            "prompt": u.get("prompt_tokens").and_then(Value::as_i64).unwrap_or(0),
            "out": u.get("completion_tokens").and_then(Value::as_i64).unwrap_or(0),
            "cached": u.get("prompt_tokens_details").and_then(|d| d.get("cached_tokens")).and_then(Value::as_i64).unwrap_or(0),
        },
    })
}

/// One call, retried once without the images when the model refuses them (providers.js `chat`).
pub async fn chat(
    id: &str,
    base_url: &str,
    key: &str,
    model: &str,
    system: &Value,
    history: &[Value],
    opts: &ChatOpts,
) -> Value {
    let r = chat_once(id, base_url, key, model, system, history, opts).await;
    if !refuses_image(&r) || !has_images(history) {
        return r;
    }
    let sys = if let Some(arr) = system.as_array() {
        let mut parts: Vec<Value> = arr.to_vec();
        let last = parts.len().saturating_sub(1);
        let tail = format!("{}{}", string(parts.get(last)), NO_IMAGE_NOTE);
        if parts.is_empty() {
            parts.push(json!(NO_IMAGE_NOTE));
        } else {
            parts[last] = json!(tail);
        }
        Value::Array(parts)
    } else {
        json!(format!("{}{}", string(Some(system)), NO_IMAGE_NOTE))
    };
    let again = chat_once(
        id,
        base_url,
        key,
        model,
        &sys,
        &without_images(history),
        opts,
    )
    .await;
    let mut out = again.as_object().cloned().unwrap_or_default();
    out.insert("noImage".to_owned(), json!(true));
    out.insert(
        "imageError".to_owned(),
        r.get("error").cloned().unwrap_or_else(|| json!("")),
    );
    Value::Object(out)
}

// ---------- the subscriptions, through the user's own CLI (#565) ----------
// Claude is asked in claude_agent.rs. Codex: one process per question, the conversation goes to stdin,
// the answer comes from stdout. The work happens in a throw-away folder so nothing of the user's is
// touched.

/// The CLI's own name, for the messages.
pub const CLI_NAMED: [(&str, &str); 2] = [("claude-sub", "Claude Code"), ("openai-sub", "Codex")];

fn cli_named(id: &str) -> &'static str {
    CLI_NAMED
        .iter()
        .find(|(i, _)| *i == id)
        .map(|(_, n)| *n)
        .unwrap_or("")
}

/// The command line of the question, per CLI.
pub fn cli_args(id: &str, model: &str) -> Vec<String> {
    match id {
        "claude-sub" => crate::claude_agent::args(model),
        "openai-sub" => {
            let mut args = vec!["exec", "--json", "--skip-git-repo-check"];
            if !model.is_empty() {
                args.extend(["-m", model]);
            }
            args.into_iter().map(str::to_owned).collect()
        }
        _ => Vec::new(),
    }
}

/// The answer read from the CLI's output: `{ text }` or `{ error }`.
pub fn cli_parse(id: &str, stdout: &str) -> Value {
    if id == "openai-sub" {
        let mut text = String::new();
        let mut error = String::new();
        let mut failed = false;
        let mut events = false;
        for line in stdout.split('\n') {
            let s = line.trim();
            if !s.starts_with('{') {
                continue;
            }
            let Ok(e) = serde_json::from_str::<Value>(s) else {
                continue;
            };
            let item = e.get("item").cloned().unwrap_or_else(|| json!({}));
            events = true;
            let kind = e.get("type").and_then(Value::as_str).unwrap_or("");
            if kind == "error" || kind == "turn.failed" {
                let m = string(e.get("message"));
                let m = if m.is_empty() {
                    string(e.get("error").and_then(|x| x.get("message")))
                } else {
                    m
                };
                if !m.is_empty() {
                    error = m;
                }
            }
            if kind == "turn.failed" {
                failed = true;
            }
            if item.get("type").and_then(Value::as_str) == Some("agent_message") {
                let t = string(item.get("text"));
                if !t.is_empty() {
                    text = t;
                }
            } else if kind == "agent_message" {
                let m = string(e.get("message"));
                if !m.is_empty() {
                    text = m;
                }
            }
        }
        if failed || (events && text.is_empty()) {
            return json!({ "error": if error.is_empty() { "erreur inconnue".to_owned() } else { error } });
        }
        let out = if text.is_empty() {
            stdout.trim().to_owned()
        } else {
            text.trim().to_owned()
        };
        return json!({ "text": out });
    }
    match serde_json::from_str::<Value>(stdout.trim()) {
        Ok(j) => {
            let result = string(j.get("result")).trim().to_owned();
            if j.get("is_error").and_then(Value::as_bool) == Some(true) {
                let e = if result.is_empty() {
                    string(j.get("subtype"))
                } else {
                    result
                };
                json!({ "error": if e.is_empty() { "erreur inconnue".to_owned() } else { e } })
            } else {
                json!({ "text": result })
            }
        }
        Err(_) => json!({ "text": stdout.trim() }),
    }
}

/// A readable message for the failures that matter to a subscription: quota, not connected, the rest.
pub fn cli_error(id: &str, stderr: &str, stdout: &str) -> String {
    let Some(p) = providers::get(id) else {
        return String::new();
    };
    let t = format!("{stderr}\n{stdout}");
    if re(r"(?i)usage limit|rate limit|limit reached|hit your .*limit|quota|exceeded").is_match(&t)
    {
        return format!(
            "{} : limite d'utilisation de l'abonnement atteinte. Réessaie plus tard.",
            p.name
        );
    }
    if re(r"(?i)not logged in|please (log|sign) in|login|authentication|credentials|api key")
        .is_match(&t)
    {
        return format!(
            "{} n'est pas connecté. Ouvre « {} » dans un terminal, connecte-toi une fois, puis réessaie.",
            p.name, p.command
        );
    }
    if id == "claude-sub" && re(r"(?i)plan has ended|payment is past due").is_match(&t) {
        return format!(
            "{} : l'abonnement est terminé ou un paiement est en attente. Vérifie-le chez ton fournisseur, puis réessaie.",
            p.name
        );
    }
    let line = t
        .split(['\n', '\r'])
        .map(str::trim)
        .rev()
        .find(|s| !s.is_empty())
        .unwrap_or("erreur inconnue");
    format!(
        "{} ({}) : {}",
        p.name,
        cli_named(id),
        crate::js::truncate_chars(line, 300)
    )
}

pub fn cli_missing(id: &str) -> String {
    let Some(p) = providers::get(id) else {
        return String::new();
    };
    format!(
        "{} : le CLI « {} » n'est pas installé sur cet ordinateur. Installe-le, connecte-toi une fois dans le terminal, puis réessaie.",
        p.name, p.command
    )
}

/// With one of these in the environment the CLIs bill the API instead of using the subscription.
pub fn cli_env(env: &HashMap<String, String>) -> HashMap<String, String> {
    let filter = re(r"(?i)^(ANTHROPIC_API_KEY|ANTHROPIC_AUTH_TOKEN|OPENAI_API_KEY|CODEX_API_KEY)$");
    env.iter()
        .filter(|(k, _)| !filter.is_match(k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// One argument on a CLI's command line: the flags and values come from this file or from a model name
/// chain.js has already checked. The empty string passes (the value of --setting-sources); on cmd.exe
/// it has to be written as "" or the batch file drops it.
pub fn cli_arg(a: &str) -> Option<String> {
    if a.is_empty() {
        return Some("\"\"".to_owned());
    }
    if re(r"(?i)^[a-z0-9._:/@-]+$").is_match(a) {
        Some(a.to_owned())
    } else {
        None
    }
}

/// How to launch the CLI: the program, its arguments, and whether cmd.exe needs the line as it is.
pub struct SpawnSpec {
    pub cmd: String,
    pub args: Vec<String>,
    pub verbatim: bool,
}

/// A .cmd or .bat (what npm installs on Windows) needs cmd.exe: one clean line, the program quoted,
/// the arguments bare (they are only flags and checked values).
pub fn cli_spawn_spec(
    command: &str,
    args: &[String],
    platform: &str,
    env: &HashMap<String, String>,
) -> Option<SpawnSpec> {
    let file = crate::app_code::resolve_in_path(command, platform, env);
    if file.is_empty() {
        return None;
    }
    if platform == "win32" && re(r"(?i)\.(cmd|bat)$").is_match(&file) {
        let mut line = vec![format!("\"{file}\"")];
        for a in args {
            if let Some(s) = cli_arg(a) {
                line.push(s);
            }
        }
        let cmd = env
            .get("ComSpec")
            .or_else(|| env.get("COMSPEC"))
            .cloned()
            .unwrap_or_else(|| "cmd.exe".to_owned());
        return Some(SpawnSpec {
            cmd,
            args: vec![
                "/d".to_owned(),
                "/s".to_owned(),
                "/c".to_owned(),
                format!("\"{}\"", line.join(" ")),
            ],
            verbatim: true,
        });
    }
    Some(SpawnSpec {
        cmd: file,
        args: args.to_vec(),
        verbatim: false,
    })
}

/// The prompt: the system, then the conversation as a transcript. The joints (screens, PDFs) are
/// written to the throw-away folder and given by path: the CLIs read their files from disk.
pub fn cli_prompt(system: &Value, history: &[Value], dir: &std::path::Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    let sys = if let Some(arr) = system.as_array() {
        arr.iter()
            .map(|x| string(Some(x)))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    } else {
        string(Some(system)).trim().to_owned()
    };
    if !sys.is_empty() {
        parts.push(format!("Consignes que tu suis :\n{sys}"));
    }
    for m in history {
        for f in attachments::files_of(m) {
            let mime = string(f.get("mime"));
            let ext = if mime == "application/pdf" {
                ".pdf".to_owned()
            } else {
                let sub = mime.split('/').nth(1).unwrap_or("bin");
                let clean: String = sub.chars().filter(char::is_ascii_alphanumeric).collect();
                format!(".{clean}")
            };
            let file = dir.join(format!("joint-{}{ext}", parts.len()));
            let _ = std::fs::write(&file, crate::base64::decode(&string(f.get("data"))));
            parts.push(format!(
                "Pièce jointe ({mime}), lis-la si la question en a besoin : {}",
                file.to_string_lossy()
            ));
        }
        let text = string(m.get("text")).trim().to_owned();
        if !text.is_empty() {
            let who = if m.get("role").and_then(Value::as_str) == Some("assistant") {
                "Assistant"
            } else {
                "Utilisateur"
            };
            parts.push(format!("{who} :\n{text}"));
        }
    }
    parts.push("Réponds maintenant, en une seule réponse en clair (pas de commande, pas d'écriture de fichier) : ton texte est donné tel quel à l'utilisateur.".to_owned());
    parts.join("\n\n")
}

pub(crate) fn kill_tree(pid: u32) {
    if pid == 0 {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // killing cmd.exe alone would leave the CLI running
        let _ = std::process::Command::new("taskkill")
            .args(["/pid", &pid.to_string(), "/t", "/f"])
            .creation_flags(0x0800_0000)
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("kill")
            .args(["-KILL", &format!("-{pid}")])
            .status();
        let _ = std::process::Command::new("kill")
            .args(["-KILL", &pid.to_string()])
            .status();
    }
}

/// A throw-away folder for a CLI to work in.
pub(crate) fn cli_dir() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "nemos-cli-{}-{}",
        std::process::id(),
        crate::app_code::new_id()
    ));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// The CLI ready to start in `dir`, its three streams held by Nemos.
pub(crate) fn cli_command(
    spec: &SpawnSpec,
    env: &HashMap<String, String>,
    dir: &std::path::Path,
) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(&spec.cmd);
    command
        .current_dir(dir)
        .env_clear()
        .envs(cli_env(env))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.as_std_mut().creation_flags(0x0800_0000);
        if spec.verbatim {
            // cmd.exe needs the whole line as one raw argument, quotes included
            if let Some((last, head)) = spec.args.split_last() {
                command.args(head);
                command.as_std_mut().raw_arg(last);
            }
        } else {
            command.args(&spec.args);
        }
    }
    #[cfg(not(windows))]
    {
        command.args(&spec.args);
    }
    command
}

/// Asks the subscription's CLI.
pub async fn cli_chat(
    id: &str,
    model: &str,
    system: &Value,
    history: &[Value],
    timeout_ms: u64,
) -> Value {
    let Some(p) = providers::get(id) else {
        return json!({ "status": 0, "error": "Fournisseur inconnu." });
    };
    if id == "claude-sub" {
        return crate::claude_agent::ask(p, model, &string(Some(system)), history, timeout_ms)
            .await;
    }
    let platform = crate::updater::platform();
    let env: HashMap<String, String> = std::env::vars().collect();
    let args = cli_args(id, model);
    let Some(spec) = cli_spawn_spec(p.command, &args, platform, &env) else {
        return json!({ "status": 0, "error": cli_missing(id) });
    };
    let dir = cli_dir();
    let prompt = cli_prompt(system, history, &dir);
    let mut command = cli_command(&spec, &env, &dir);
    let mut child = match command.spawn() {
        Ok(c) => c,
        Err(_) => {
            let _ = std::fs::remove_dir_all(&dir);
            return json!({ "status": 0, "error": format!("{} : impossible de lancer « {} ».", p.name, p.command) });
        }
    };
    let pid = child.id().unwrap_or(0);
    if let Some(mut stdin) = child.stdin.take() {
        tokio::spawn(async move {
            use tokio::io::AsyncWriteExt;
            let _ = stdin.write_all(prompt.as_bytes()).await;
            let _ = stdin.shutdown().await;
        });
    }
    let waited =
        tokio::time::timeout(Duration::from_millis(timeout_ms), child.wait_with_output()).await;
    if waited.is_err() {
        kill_tree(pid);
    }
    let _ = std::fs::remove_dir_all(&dir);
    if waited.is_err() {
        return json!({
            "status": 0,
            "timedOut": true,
            "error": format!("{} : délai dépassé ({} s).", p.name, timeout_ms / 1000),
        });
    }
    let output = match waited {
        Ok(Ok(o)) => o,
        _ => {
            return json!({ "status": 0, "error": format!("{} : impossible de lancer « {} ».", p.name, p.command) });
        }
    };
    let out = String::from_utf8_lossy(&output.stdout).to_string();
    let err = String::from_utf8_lossy(&output.stderr).to_string();
    let code = output.status.code().unwrap_or(0);
    if out.trim().is_empty() {
        return json!({ "status": 0, "error": cli_error(id, &err, "") });
    }
    let r = cli_parse(id, &out);
    let text = string(r.get("text"));
    let rerr = string(r.get("error"));
    // an answer needs both a clean exit and a text: anything else lets the next AI of the list answer
    if !rerr.is_empty() || code != 0 || text.is_empty() {
        let (detail, tail) = if rerr.is_empty() {
            (err.as_str(), text.as_str())
        } else {
            ("", rerr.as_str())
        };
        return json!({ "status": 0, "error": cli_error(id, detail, tail) });
    }
    json!({ "status": 200, "text": text })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_one_content_type() {
        for id in ["custom", "anthropic"] {
            let r = request(
                &reqwest::Client::new(),
                "http://x.test",
                id,
                "k",
                &json!({}),
            );
            let sent = r.build().unwrap();
            assert_eq!(sent.headers().get_all("content-type").iter().count(), 1);
        }
    }

    #[test]
    fn explains_a_status_in_french() {
        assert!(friendly(401, "", "Groq").contains("refuse la clé"));
        assert!(friendly(429, "", "Groq").contains("limite atteinte"));
        assert!(friendly(404, "", "Groq").contains("ne connaît pas ce modèle"));
        assert!(friendly(500, "", "Groq").contains("ne répond pas"));
        assert_eq!(friendly(418, "théière", "Groq"), "Groq : théière");
        assert_eq!(friendly(418, "", "Groq"), "Groq : erreur 418");
        assert!(
            friendly_error(400, &json!({ "error": { "message": "API key not valid" } }))
                .contains("refusée")
        );
    }

    #[test]
    fn builds_the_headers() {
        let h = headers_for("anthropic", "k");
        assert!(h.iter().any(|(k, v)| k == "x-api-key" && v == "k"));
        assert!(h.iter().any(|(k, _)| k == "anthropic-version"));
        let h = headers_for("gemini", "k");
        assert!(h.contains(&("x-goog-api-key".to_owned(), "k".to_owned())));
        assert!(!h.iter().any(|(n, _)| n == "Authorization"));
        let h = headers_for("openrouter", "k");
        assert!(h
            .iter()
            .any(|(k, v)| k == "Authorization" && v == "Bearer k"));
        assert!(h.iter().any(|(k, _)| k == "X-Title"));
    }

    #[test]
    fn sees_a_refusal_of_images() {
        assert!(refuses_image(
            &json!({ "status": 400, "error": "glm-5.3 is not a multimodal model" })
        ));
        assert!(!refuses_image(
            &json!({ "status": 401, "error": "multimodal" })
        ));
        assert!(!refuses_image(
            &json!({ "status": 400, "error": "bad request" })
        ));
    }

    #[test]
    fn removes_the_images_but_keeps_the_pdf() {
        let history = vec![json!({
            "role": "user",
            "text": "Regarde",
            "files": [
                { "mime": "image/png", "data": "x" },
                { "mime": "application/pdf", "data": "y" },
            ],
            "image": "z",
        })];
        let out = without_images(&history);
        assert!(out[0].get("image").is_none());
        assert_eq!(out[0]["files"].as_array().unwrap().len(), 1);
        assert_eq!(out[0]["files"][0]["mime"], "application/pdf");
        assert!(has_images(&history));
        assert!(!has_images(&out));
    }

    #[test]
    fn labels_an_answer() {
        assert_eq!(label("groq", "", "m"), "Groq · m");
        assert_eq!(label("groq", "", ""), "Groq");
        assert_eq!(
            label("ollama", "http://localhost:1234/v1", "m"),
            "LM Studio · m"
        );
        assert_eq!(
            label("custom", "https://mon.service/v1", "m"),
            "mon.service · m"
        );
    }

    #[test]
    fn builds_the_cli_command_line() {
        let args = cli_args("claude-sub", "sonnet");
        assert!(args.contains(&"--permission-mode".to_owned()));
        assert!(args.contains(&"--model".to_owned()));
        assert_eq!(args.last().unwrap(), "sonnet");
        let args = cli_args("openai-sub", "");
        assert_eq!(args, vec!["exec", "--json", "--skip-git-repo-check"]);
    }

    #[test]
    fn reads_the_cli_answer() {
        let r = cli_parse("claude-sub", r#"{"result":" Bonjour ","is_error":false}"#);
        assert_eq!(r["text"], "Bonjour");
        let r = cli_parse("claude-sub", r#"{"is_error":true,"result":"usage limit"}"#);
        assert_eq!(r["error"], "usage limit");
        let r = cli_parse("claude-sub", "un bandeau sans JSON");
        assert_eq!(r["text"], "un bandeau sans JSON");
        // codex: JSONL events, the answer is the last agent_message
        let stdout = "{\"type\":\"started\"}\n{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"Salut\"}}\n";
        assert_eq!(cli_parse("openai-sub", stdout)["text"], "Salut");
        let failed = "{\"type\":\"turn.failed\",\"error\":{\"message\":\"quota\"}}\n";
        assert_eq!(cli_parse("openai-sub", failed)["error"], "quota");
    }

    #[test]
    fn explains_a_cli_failure() {
        assert!(cli_error("claude-sub", "", "usage limit reached").contains("limite"));
        assert!(cli_error("claude-sub", "not logged in", "").contains("n'est pas connecté"));
        assert!(
            cli_error("claude-sub", "", "usually because your plan has ended")
                .contains("abonnement est terminé")
        );
        assert!(cli_error("openai-sub", "boom", "").contains("Codex"));
        assert!(cli_missing("claude-sub").contains("n'est pas installé"));
        let mut env = HashMap::new();
        env.insert("OPENAI_API_KEY".to_owned(), "sk".to_owned());
        env.insert("PATH".to_owned(), "/usr/bin".to_owned());
        let clean = cli_env(&env);
        assert!(!clean.contains_key("OPENAI_API_KEY"));
        assert!(clean.contains_key("PATH"));
    }

    #[test]
    fn quotes_a_cli_argument() {
        assert_eq!(cli_arg(""), Some("\"\"".to_owned()));
        assert_eq!(cli_arg("--model"), Some("--model".to_owned()));
        assert_eq!(
            cli_arg("openai/gpt-oss-120b"),
            Some("openai/gpt-oss-120b".to_owned())
        );
        assert_eq!(cli_arg("a b"), None);
        assert_eq!(cli_arg("a;rm"), None);
    }

    #[test]
    fn refuses_a_cli_that_is_not_there() {
        let env = HashMap::new();
        assert!(cli_spawn_spec("claude", &[], "linux", &env).is_none());
    }

    #[test]
    fn writes_the_joints_and_the_transcript() {
        let dir = std::env::temp_dir().join(format!("nemos-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let history = vec![
            json!({ "role": "user", "text": "Bonjour" }),
            json!({ "role": "user", "text": "Regarde", "files": [{ "name": "p.png", "mime": "image/png", "data": crate::base64::encode(b"PNG") }] }),
        ];
        let prompt = cli_prompt(&json!("Tu es Nemos."), &history, &dir);
        assert!(prompt.contains("Consignes que tu suis :\nTu es Nemos."));
        assert!(prompt.contains("Utilisateur :\nBonjour"));
        assert!(prompt.contains("Pièce jointe (image/png)"));
        assert!(prompt.contains("Réponds maintenant"));
        let names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(names.len(), 1);
        assert!(names[0].starts_with("joint-") && names[0].ends_with(".png"));
        assert_eq!(std::fs::read(dir.join(&names[0])).unwrap(), b"PNG");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
