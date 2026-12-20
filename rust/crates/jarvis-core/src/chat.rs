// The chat providers: Gemini's own API, the OpenAI-compatible services and Anthropic. Port of the
// HTTP part of providers.js plus `callGemini`/`friendlyError` of server.js. The subscription CLIs
// (#565) and Ollama's own API are not here yet; the prompt orchestration lives in server.js (#603).

use std::collections::HashSet;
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
    if !key.is_empty() {
        out.push(("Authorization".to_owned(), format!("Bearer {key}")));
    }
    if id == "openrouter" {
        out.push(("HTTP-Referer".to_owned(), "http://localhost".to_owned()));
        out.push(("X-Title".to_owned(), "Jarvis".to_owned()));
    }
    out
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
    let mut req = c.post(&url).json(&body);
    for (k, v) in headers_for(id, key) {
        req = req.header(k, v);
    }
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
