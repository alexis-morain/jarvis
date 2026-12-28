// The speech engines (stt.js): transcribing a meeting chunk or a short dictation clip. Gemini,
// the OpenAI-compatible services (OpenAI, Groq, Mistral, Scaleway…) and whisper.cpp on this computer
// (local_engine.rs). The live stream is in stt_live.rs.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::js::string;

const GEMINI_BASE: &str = "https://generativelanguage.googleapis.com/v1beta";

/// The user-facing message of each failure (stt.js `MSG`).
pub(crate) fn msg(code: &str) -> &'static str {
    match code {
        "noGeminiKey" => "Il manque la clé Gemini : ajoute-la dans les réglages.",
        "geminiQuota" => "Limite gratuite de Gemini atteinte : la transcription reprendra toute seule.",
        "geminiDown" => "Gemini ne répond pas pour le moment. Vérifie ta connexion Internet.",
        "noUrl" => "Adresse du service de transcription manquante : complète-la dans les réglages.",
        "down" => "Le service de transcription ne répond pas pour le moment. Vérifie ta connexion Internet.",
        "badKey" => "Le service de transcription refuse la clé. Vérifie-la dans les réglages.",
        "quota" => "Le service de transcription a atteint sa limite, ou ton crédit est épuisé. Réessaie plus tard.",
        "refused" => "Le service de transcription a refusé l'audio. Vérifie l'adresse et le modèle dans les réglages.",
        "unreadable" => "Le service de transcription a renvoyé une réponse illisible. Réessaie dans un instant.",
        "localDown" => "La transcription sur ce PC ne répond pas pour le moment. Réessaie dans un instant.",
        "localMissing" => "La transcription sur ce PC n'est pas encore installée : ouvre les réglages pour l'installer.",
        "allPaused" => "Toutes les IA de transcription sont en pause pour le moment : la transcription reprendra toute seule.",
        "localStart" => "La transcription sur ce PC n'a pas pu démarrer. Essaie un modèle plus léger dans les réglages.",
        "noKey" => "Il manque la clé du service de transcription : ajoute-la dans les réglages.",
        "noModel" => "Aucune IA n'est choisie pour la transcription : ajoute-en une dans les réglages.",
        "keptOnDevice" => "La reconnaissance vocale du système n'a pas marché. Vérifie le micro et réessaie.",
        "noClipEngine" => "Aucune IA n'est choisie pour la dictée sur le serveur : ajoute-en une dans les réglages.",
        "tooSlow" => "La dictée a mis trop de temps à répondre. Réessaie dans un instant.",
        _ => "La transcription a échoué. Réessaie dans un instant.",
    }
}

fn fail(code: &str, info: Value) -> Value {
    let mut o = json!({ "retry": true, "error": msg(code), "code": code });
    if let (Some(t), Some(i)) = (o.as_object_mut(), info.as_object()) {
        for (k, v) in i {
            t.insert(k.clone(), v.clone());
        }
    }
    o
}

/// Failures that need the user (no key, no address, engine not installed).
fn is_missing(code: &str) -> bool {
    matches!(code, "noGeminiKey" | "noUrl" | "noKey" | "localMissing")
}

fn as_step(mut r: Value) -> Value {
    let missing = is_missing(&string(r.get("code")));
    if let Some(o) = r.as_object_mut() {
        o.insert("missing".to_owned(), json!(missing));
    }
    r
}

fn schema() -> Value {
    json!({
        "type": "OBJECT",
        "properties": {
            "segments": {
                "type": "ARRAY",
                "items": {
                    "type": "OBJECT",
                    "properties": {
                        "track": { "type": "STRING", "enum": ["micro", "pc"] },
                        "speaker": { "type": "STRING" },
                        "start": { "type": "NUMBER" },
                        "end": { "type": "NUMBER" },
                        "text": { "type": "STRING" }
                    },
                    "required": ["track", "start", "text"]
                }
            }
        },
        "required": ["segments"]
    })
}

fn thinking_steps(model: &str) -> Vec<Option<Value>> {
    if crate::regex_once::optional_regex(r"^gemini-(1\.|2\.0)")
        .unwrap()
        .is_match(model)
    {
        return vec![None];
    }
    if crate::regex_once::optional_regex(r"^gemini-2\.5-flash")
        .unwrap()
        .is_match(model)
    {
        return vec![Some(json!({ "thinkingBudget": 0 })), None];
    }
    if crate::regex_once::optional_regex(r"^gemini-2\.5-pro")
        .unwrap()
        .is_match(model)
    {
        return vec![Some(json!({ "thinkingBudget": 128 })), None];
    }
    vec![
        Some(json!({ "thinkingLevel": "minimal" })),
        Some(json!({ "thinkingLevel": "low" })),
        None,
    ]
}

fn thinking_step() -> &'static Mutex<HashMap<String, usize>> {
    static T: std::sync::OnceLock<Mutex<HashMap<String, usize>>> = std::sync::OnceLock::new();
    T.get_or_init(|| Mutex::new(HashMap::new()))
}

fn step_of(model: &str) -> usize {
    thinking_step()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(model)
        .copied()
        .unwrap_or(0)
}

fn set_step(model: &str, step: usize) {
    thinking_step()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(model.to_owned(), step);
}

/// One Gemini call, walking the thinking levels it accepts (stt.js `callGemini`).
async fn call_gemini(
    api_key: &str,
    model: &str,
    parts: &[Value],
    generation_config: &Value,
    timeout_ms: u64,
) -> Value {
    if api_key.is_empty() {
        return fail("noGeminiKey", json!({}));
    }
    let steps = thinking_steps(model);
    let first = step_of(model).min(steps.len().saturating_sub(1));
    let started = crate::code_sessions::now_ms();
    let client = reqwest::Client::new();
    let mut step = first;
    let (status, data, headers) = loop {
        let thinking = steps.get(step).cloned().flatten();
        let config = match &thinking {
            Some(t) => {
                let mut c = generation_config.clone();
                if let Some(o) = c.as_object_mut() {
                    o.insert("thinkingConfig".to_owned(), t.clone());
                }
                c
            }
            None => generation_config.clone(),
        };
        let remaining =
            (timeout_ms as i64 - (crate::code_sessions::now_ms() - started)).max(3000) as u64;
        let req = client
            .post(format!("{GEMINI_BASE}/models/{model}:generateContent"))
            .header("Content-Type", "application/json")
            .header("x-goog-api-key", api_key)
            .json(&json!({
                "contents": [{ "role": "user", "parts": parts }],
                "generationConfig": config
            }))
            .timeout(std::time::Duration::from_millis(remaining));
        let res = match req.send().await {
            Ok(r) => r,
            Err(e) => {
                return fail(
                    "geminiDown",
                    json!({ "status": 0, "timedOut": e.is_timeout() }),
                )
            }
        };
        let status = res.status().as_u16();
        let headers = crate::chat::rate_headers(res.headers());
        let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
        let refused = status == 400
            && !crate::regex_once::optional_regex(r"API key")
                .unwrap()
                .is_match(&string(data.get("error").and_then(|e| e.get("message"))))
            && (crate::regex_once::optional_regex(r"thinking")
                .unwrap()
                .is_match(&string(data.get("error").and_then(|e| e.get("message"))))
                || string(data.get("error").and_then(|e| e.get("status"))) == "INVALID_ARGUMENT");
        if thinking.is_some() && step < steps.len() - 1 && refused {
            step += 1;
            continue;
        }
        break (status, data, headers);
    };
    if step != first && status != 400 {
        set_step(model, step);
    }
    if status == 200 {
        let text: String = data
            .get("candidates")
            .and_then(Value::as_array)
            .and_then(|c| c.first())
            .and_then(|c| c.get("content"))
            .and_then(|c| c.get("parts"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|p| p.get("thought").and_then(Value::as_bool) != Some(true))
            .map(|p| string(p.get("text")))
            .collect();
        return json!({ "text": text, "headers": headers });
    }
    let detail = string(data.get("error").and_then(|e| e.get("message")));
    let info = json!({ "status": status, "headers": headers, "body": data });
    if status == 429 {
        return fail("geminiQuota", info);
    }
    if status == 404 || status >= 500 {
        return fail("geminiDown", info);
    }
    let bad_key = (status == 400
        && crate::regex_once::optional_regex(r"API key")
            .unwrap()
            .is_match(&detail))
        || status == 403;
    fail(if bad_key { "badKey" } else { "refused" }, info)
}

fn gemini_prompt(
    language: &str,
    attendees: &[Value],
    has_mic: bool,
    has_pc: bool,
    words_hint: &str,
) -> String {
    let who: Vec<String> = attendees
        .iter()
        .map(|a| {
            if a.is_string() {
                string(Some(a))
            } else {
                let n = string(a.get("name"));
                if n.is_empty() {
                    string(a.get("email"))
                } else {
                    n
                }
            }
        })
        .filter(|s| !s.is_empty())
        .collect();
    let mut lines: Vec<String> = Vec::new();
    lines.push(if language == "auto" {
        "Tu transcris un extrait d'une réunion. Transcris chaque phrase dans la langue où elle est dite.".to_owned()
    } else {
        format!(
            "Tu transcris un extrait d'une réunion (le plus souvent en {} ; transcris chaque phrase dans la langue où elle est dite).",
            crate::languages::language_name(if language.is_empty() { "fr" } else { language })
        )
    });
    lines.push(if has_mic && has_pc {
        "Tu reçois deux pistes audio du même extrait, synchronisées : la piste 1 « micro » est le micro de l'utilisateur (c'est lui, « Moi ») ; la piste 2 « pc » est le son de son ordinateur (les autres participants de la visio).".to_owned()
    } else if has_mic {
        "Tu reçois une seule piste audio : « micro », le micro de l'utilisateur (« Moi »). Le son de l'ordinateur était muet.".to_owned()
    } else {
        "Tu reçois une seule piste audio : « pc », le son de l'ordinateur de l'utilisateur (les autres participants). Son micro était muet.".to_owned()
    });
    lines.push("Transcris fidèlement, mot à mot, en ponctuant correctement. N'invente rien, ne résume pas, ne traduis pas.".to_owned());
    lines.push("Découpe en phrases ou groupes de phrases (un segment toutes les 5 à 20 secondes environ), avec start et end en secondes depuis le début de l'extrait.".to_owned());
    lines.push("track = la piste où la parole est enregistrée. Le micro capte parfois aussi le haut-parleur : si une même phrase s'entend sur les deux pistes, garde-la une seule fois, dans la piste où elle est la plus nette (en général « pc » pour les autres).".to_owned());
    let mut speaker = "speaker : pour la piste micro, mets « Moi ». Pour la piste pc, distingue les voix : « Interlocuteur 1 », « Interlocuteur 2 »… (garde le même numéro pour une même voix)".to_owned();
    if !who.is_empty() {
        speaker += &format!(
            ". Participants prévus : {} ; utilise un prénom seulement si la personne est clairement identifiable (elle se présente ou on l'appelle par son nom).",
            who.join(", ")
        );
    } else {
        speaker += ".";
    }
    lines.push(speaker);
    lines.push(
        "Ignore les silences, bruits, musiques. S'il n'y a aucune parole, renvoie une liste vide."
            .to_owned(),
    );
    if !words_hint.is_empty() {
        lines.push(words_hint.to_owned());
    }
    lines.join("\n")
}

fn gemini_model(item: &Value) -> String {
    let m = string(item.get("model"));
    if m.is_empty() {
        crate::chain::stt_defaults("gemini")
            .first()
            .copied()
            .unwrap_or("")
            .to_owned()
    } else {
        m
    }
}

#[allow(clippy::too_many_arguments)]
async fn gemini_chunk(
    mic: Option<&[u8]>,
    pc: Option<&[u8]>,
    language: &str,
    attendees: &[Value],
    api_key: &str,
    model: &str,
    words_hint: &str,
) -> Value {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD;
    let mut parts = vec![
        json!({ "text": gemini_prompt(language, attendees, mic.is_some(), pc.is_some(), words_hint) }),
    ];
    if let Some(m) = mic {
        parts.push(json!({ "text": "Piste « micro » :" }));
        parts.push(json!({ "inlineData": { "mimeType": "audio/wav", "data": b64.encode(m) } }));
    }
    if let Some(p) = pc {
        parts.push(json!({ "text": "Piste « pc » :" }));
        parts.push(json!({ "inlineData": { "mimeType": "audio/wav", "data": b64.encode(p) } }));
    }
    let config = json!({
        "temperature": 0,
        "maxOutputTokens": 16384,
        "responseMimeType": "application/json",
        "responseSchema": schema()
    });
    let r = call_gemini(api_key, model, &parts, &config, 120_000).await;
    if r.get("retry").is_some() {
        return r;
    }
    let parsed: Value = serde_json::from_str(&string(r.get("text"))).unwrap_or_else(|_| json!({}));
    let segments: Vec<Value> = parsed
        .get("segments")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|s| {
            let start = crate::js::number(s.get("start"));
            let end = crate::js::number(s.get("end"));
            json!({
                "track": if string(s.get("track")) == "micro" { "mic" } else { "pc" },
                "speaker": string(s.get("speaker")),
                "start_time": start,
                "end_time": if end == 0.0 { start } else { end },
                "text": string(s.get("text"))
            })
        })
        .collect();
    json!({ "ok": true, "segments": segments, "headers": r.get("headers").cloned().unwrap_or(json!({})) })
}

const EXT: [(&str, &str); 7] = [
    ("audio/wav", "wav"),
    ("audio/x-wav", "wav"),
    ("audio/webm", "webm"),
    ("audio/ogg", "ogg"),
    ("audio/mpeg", "mp3"),
    ("audio/mp4", "m4a"),
    ("audio/flac", "flac"),
];

fn ext_for(mime: &str) -> &'static str {
    let t = mime.split(';').next().unwrap_or("").trim();
    EXT.iter()
        .find(|(k, _)| *k == t)
        .map(|(_, v)| *v)
        .unwrap_or("wav")
}

/// One OpenAI-compatible `/audio/transcriptions` call (stt.js `openaiTranscribe`).
#[allow(clippy::too_many_arguments)]
async fn openai_transcribe(
    buf: &[u8],
    base_url: &str,
    model: &str,
    api_key: &str,
    mime: &str,
    language: &str,
    is_local: bool,
    verbose: bool,
    timeout_ms: u64,
) -> Value {
    let base = base_url.trim_end_matches('/');
    if base.is_empty() {
        return fail("noUrl", json!({}));
    }
    let type_ = mime.split(';').next().unwrap_or("").trim().to_owned();
    let mut form = reqwest::multipart::Form::new()
        .part(
            "file",
            reqwest::multipart::Part::bytes(buf.to_vec())
                .file_name(format!("audio.{}", ext_for(mime)))
                .mime_str(if type_.is_empty() {
                    "audio/wav"
                } else {
                    &type_
                })
                .unwrap(),
        )
        .text(
            "model",
            if model.is_empty() {
                "whisper-1".to_owned()
            } else {
                model.to_owned()
            },
        )
        .text("temperature", "0");
    if language == "auto" {
        if is_local {
            form = form.text("language", "auto");
        }
    } else if !language.is_empty() {
        let code: String = language.chars().take(2).collect();
        form = form.text("language", code);
    } else if is_local {
        form = form.text("language", "auto");
    }
    if verbose {
        form = form
            .text("response_format", "verbose_json")
            .text("timestamp_granularities[]", "segment");
    }
    let client = reqwest::Client::new();
    let mut req = client
        .post(format!("{base}/audio/transcriptions"))
        .multipart(form)
        .timeout(std::time::Duration::from_millis(timeout_ms));
    if !api_key.is_empty() {
        req = req.header("Authorization", format!("Bearer {api_key}"));
    }
    let res = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            return fail(
                if is_local { "localDown" } else { "down" },
                json!({ "status": 0, "timedOut": e.is_timeout() }),
            )
        }
    };
    let status = res.status().as_u16();
    let headers = crate::chat::rate_headers(res.headers());
    let raw = res.text().await.unwrap_or_default();
    let data: Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({ "text": raw }));
    if status == 200 {
        return json!({ "data": data, "headers": headers });
    }
    let detail = {
        let e = data.get("error");
        let m = string(e.and_then(|x| x.get("message")));
        if m.is_empty() {
            string(e)
        } else {
            m
        }
    };
    if verbose
        && status == 400
        && crate::regex_once::optional_regex(r"response_format|verbose|timestamp")
            .unwrap()
            .is_match(&detail)
    {
        // the request is not retried here (the caller may); the plain-text answer still works
        return fail(
            "refused",
            json!({ "status": status, "headers": headers, "body": data }),
        );
    }
    let info = json!({ "status": status, "headers": headers, "body": data });
    if status == 401 || status == 403 {
        return fail("badKey", info);
    }
    if status == 429 {
        return fail("quota", info);
    }
    fail(
        if status >= 500 {
            if is_local {
                "localDown"
            } else {
                "down"
            }
        } else {
            "refused"
        },
        info,
    )
}

fn lang_names(code: &str) -> Option<&'static str> {
    let t = code.trim().to_lowercase();
    if crate::regex_once::optional_regex(r"^[a-z]{2}$")
        .unwrap()
        .is_match(&t)
    {
        return None; // already a code, returned below
    }
    Some(match t.as_str() {
        "english" => "en",
        "french" => "fr",
        "spanish" => "es",
        "german" => "de",
        "italian" => "it",
        "portuguese" => "pt",
        "russian" => "ru",
        "chinese" => "zh",
        "japanese" => "ja",
        "hindi" => "hi",
        "bengali" => "bn",
        "arabic" => "ar",
        "dutch" => "nl",
        "polish" => "pl",
        "turkish" => "tr",
        "ukrainian" => "uk",
        "korean" => "ko",
        "catalan" => "ca",
        "swedish" => "sv",
        _ => "",
    })
}

fn lang_code(v: &str) -> String {
    let t = v.trim().to_lowercase();
    if crate::regex_once::optional_regex(r"^[a-z]{2}$")
        .unwrap()
        .is_match(&t)
    {
        return t;
    }
    lang_names(&t).unwrap_or("").to_owned()
}

/// Whisper invents these on silence or music (stt.js `isHallucination`).
pub(crate) fn is_hallucination(text: &str) -> bool {
    let t = text.trim();
    let hallucinations = crate::regex_once::optional_regex(
        r"(?i)^(\[.*\]|\(.*\)|\*.*\*$|♪+|sous-titr|merci d'avoir regardé|merci d'avoir suivi|n'oubliez pas de (vous )?abonner|abonnez-vous|thanks for watching|thank you for watching|please subscribe|like and subscribe|subtitles by|amara\.org|untertitel)",
    )
    .unwrap();
    let repeated = repeated_phrase(t);
    hallucinations.is_match(t) || repeated || !t.chars().any(|c| c.is_alphanumeric())
}

/// A short phrase said again and again ("merci. merci. merci.") is a loop, not speech (#225). The
/// original regex uses a backreference, which the regex crate does not support: split instead.
fn repeated_phrase(t: &str) -> bool {
    let sep = crate::regex_once::optional_regex(r"[\s.,;:!?…-]+").unwrap();
    let parts: Vec<&str> = sep.split(t).filter(|s| !s.is_empty()).collect();
    parts.len() >= 3 && parts.iter().all(|p| *p == parts[0]) && parts[0].chars().count() <= 40
}

fn segments_from(data: &Value, duration: f64) -> Vec<Value> {
    let segs = data.get("segments").and_then(Value::as_array);
    let list: Vec<Value> = match segs {
        Some(s) if !s.is_empty() => s.clone(),
        _ => {
            let text = string(data.get("text")).trim().to_owned();
            if text.is_empty() {
                Vec::new()
            } else {
                vec![json!({ "start": 0, "end": duration, "text": text })]
            }
        }
    };
    list.into_iter()
        .map(|s| {
            let start = crate::js::number(s.get("start"));
            let end = crate::js::number(s.get("end"));
            json!({
                "start_time": start,
                "end_time": if end == 0.0 { start } else { end },
                "text": string(s.get("text")).trim().to_owned()
            })
        })
        .filter(|s| {
            let t = string(s.get("text"));
            !t.is_empty() && !is_hallucination(&t)
        })
        .collect()
}

fn words(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let stripped = crate::regex_once::optional_regex(r"[^a-z0-9 ]")
        .unwrap()
        .replace_all(&lower, " ")
        .to_string();
    stripped
        .split_whitespace()
        .filter(|w| w.len() > 2)
        .map(str::to_owned)
        .collect()
}

/// The mic hears the speakers too: drop a "Moi" segment repeating the PC track (stt.js `dropEcho`).
fn drop_echo(mic: Vec<Value>, pc: &[Value]) -> Vec<Value> {
    mic.into_iter()
        .filter(|m| {
            let mw = words(&string(m.get("text")));
            if mw.is_empty() {
                return false;
            }
            let m_start = crate::js::number(m.get("start_time"));
            let m_end = crate::js::number(m.get("end_time"));
            !pc.iter().any(|p| {
                let p_start = crate::js::number(p.get("start_time"));
                let p_end = crate::js::number(p.get("end_time"));
                if p_end < m_start - 2.0 || p_start > m_end + 2.0 {
                    return false;
                }
                let pw: std::collections::HashSet<String> =
                    words(&string(p.get("text"))).into_iter().collect();
                let shared = mw.iter().filter(|w| pw.contains(*w)).count();
                shared as f64 / mw.len() as f64 >= 0.6
            })
        })
        .collect()
}

/// Seconds of audio in a WAV buffer, 0 for anything else (stt.js `wavSeconds`).
pub fn wav_seconds(buf: &[u8]) -> f64 {
    if buf.len() < 44 || &buf[0..4] != b"RIFF" || &buf[8..12] != b"WAVE" {
        return 0.0;
    }
    let byte_rate = u32::from_le_bytes([buf[28], buf[29], buf[30], buf[31]]);
    if byte_rate > 0 {
        ((buf.len() - 44) as f64 / byte_rate as f64 * 10.0).round() / 10.0
    } else {
        0.0
    }
}

/// One request per track, then the echo dropped (stt.js `perTrack`, for the OpenAI-compatible path).
#[allow(clippy::too_many_arguments)]
async fn openai_per_track(
    mic: Option<&[u8]>,
    pc: Option<&[u8]>,
    base_url: &str,
    model: &str,
    api_key: &str,
    language: &str,
    is_local: bool,
    duration: f64,
) -> Value {
    let mut out_mic: Vec<Value> = Vec::new();
    let mut out_pc: Vec<Value> = Vec::new();
    let mut headers = json!({});
    let mut requests = 0u64;
    let mut audio_seconds = 0.0f64;
    let mut lang = String::new();
    for (buf, track) in [(mic, "mic"), (pc, "pc")] {
        let Some(buf) = buf else {
            continue;
        };
        let x = openai_transcribe(
            buf,
            base_url,
            model,
            api_key,
            "audio/wav",
            language,
            is_local,
            true,
            180_000,
        )
        .await;
        requests += 1;
        audio_seconds += wav_seconds(buf);
        if x.get("retry").is_some() {
            let mut o = x.as_object().cloned().unwrap_or_default();
            o.insert("requests".to_owned(), json!(requests));
            o.insert("audioSeconds".to_owned(), json!(audio_seconds));
            return Value::Object(o);
        }
        let data = x.get("data").cloned().unwrap_or_else(|| json!({}));
        let segs = segments_from(&data, duration);
        if lang.is_empty() && !segs.is_empty() {
            lang = lang_code(&string(data.get("language")));
        }
        if track == "mic" {
            out_mic = segs;
        } else {
            out_pc = segs;
        }
        headers = x.get("headers").cloned().unwrap_or_else(|| json!({}));
    }
    let pc_segs: Vec<Value> = out_pc
        .into_iter()
        .map(|mut s| {
            s["track"] = json!("pc");
            s["speaker"] = json!("Les autres");
            s
        })
        .collect();
    let mic_segs: Vec<Value> = drop_echo(out_mic, &pc_segs)
        .into_iter()
        .map(|mut s| {
            s["track"] = json!("mic");
            s["speaker"] = json!("Moi");
            s
        })
        .collect();
    let mut segments: Vec<Value> = mic_segs.into_iter().chain(pc_segs).collect();
    segments.sort_by(|a, b| {
        crate::js::number(a.get("start_time"))
            .partial_cmp(&crate::js::number(b.get("start_time")))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    json!({
        "ok": true,
        "segments": segments,
        "headers": headers,
        "requests": requests,
        "audioSeconds": audio_seconds,
        "language": lang
    })
}

/// One model of the transcription list (stt.js `chunkWith`).
#[allow(clippy::too_many_arguments)]
async fn chunk_with(
    data_dir: &Path,
    item: &Value,
    mic: Option<&[u8]>,
    pc: Option<&[u8]>,
    settings: &Value,
    keys: &HashMap<String, String>,
    language: &str,
    attendees: &[Value],
    words_hint: &str,
    duration: f64,
) -> Value {
    let provider = string(item.get("provider"));
    if provider == "gemini" {
        let model = gemini_model(item);
        let api_key = crate::chain::key_for("transcription", item, keys, settings);
        let r = gemini_chunk(mic, pc, language, attendees, &api_key, &model, words_hint).await;
        return if r.get("retry").is_some() {
            as_step(r)
        } else {
            r
        };
    }
    if provider == "local" {
        let url = match crate::local_engine::ensure_running(data_dir).await {
            Ok(url) => url,
            Err(code) => return as_step(fail(code, json!({}))),
        };
        let r = openai_per_track(mic, pc, &url, "", "", language, true, duration).await;
        return if r.get("retry").is_some() {
            as_step(r)
        } else {
            r
        };
    }
    let base_url = crate::chain::base_of_item(item);
    if base_url.is_empty() {
        return as_step(fail("noUrl", json!({})));
    }
    let api_key = crate::chain::key_for("transcription", item, keys, settings);
    let is_local = crate::chain::is_local(item);
    if api_key.is_empty() && !is_local {
        return as_step(fail("noKey", json!({})));
    }
    let model = {
        let m = string(item.get("model"));
        if m.is_empty() {
            crate::chain::stt_defaults(&provider)
                .first()
                .copied()
                .unwrap_or("")
                .to_owned()
        } else {
            m
        }
    };
    let r = openai_per_track(
        mic, pc, &base_url, &model, &api_key, language, is_local, duration,
    )
    .await;
    if r.get("retry").is_some() {
        as_step(r)
    } else {
        r
    }
}

fn used_by(item: &Value) -> Value {
    let provider = string(item.get("provider"));
    if provider == "gemini" || provider == "local" {
        json!({ "engine": provider, "host": "" })
    } else {
        json!({ "engine": "openai", "host": crate::chain::host_of(item) })
    }
}

/// The transcription list, the model picked for the meeting first.
fn transcription_list(settings: &Value, chosen: Option<&Value>) -> Vec<Value> {
    let list: Vec<Value> = settings
        .get("chains")
        .and_then(|c| c.get("transcription"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    crate::chain::chosen_first(list, chosen)
}

/// The engine and host a chunk sent to nobody keeps for the privacy badge: those of the first model of the list
/// (stt.js `currentEngine` and `transcriptionHost`), Gemini when the list is empty.
pub fn first_place(data_dir: &Path, chosen: Option<&Value>) -> Value {
    let settings = crate::settings::read_settings(data_dir);
    transcription_list(&settings, chosen)
        .first()
        .map(used_by)
        .unwrap_or_else(|| json!({ "engine": "gemini", "host": "" }))
}

/// The transcription of a chunk, walking the transcription list (stt.js `transcribeChunk`).
/// `chosen`: the model picked for this meeting, tried first. Returns
/// `{ segments, used, via, item, fallback }` (`fallback`: the first model did not do it), or `{ retry: true, error, code }` when no model could do it.
#[allow(clippy::too_many_arguments)]
pub async fn transcribe_chunk(
    data_dir: &Path,
    mic: Option<&[u8]>,
    pc: Option<&[u8]>,
    language: &str,
    attendees: &[Value],
    duration: f64,
    chosen: Option<&Value>,
) -> Value {
    if mic.is_none() && pc.is_none() {
        return json!({ "segments": [] });
    }
    let settings = crate::settings::read_settings(data_dir);
    let keys = crate::keys::read_keys(data_dir);
    let words_hint = crate::dictionary::Dictionary::read(data_dir).words_hint();
    let list = transcription_list(&settings, chosen);
    if list.is_empty() {
        return json!({ "retry": true, "error": msg("noModel"), "code": "noModel" });
    }
    let states = crate::chain::states_for(data_dir);
    let mut first: Option<Value> = None;
    let mut all_paused = true;
    for (rank, item) in list.iter().enumerate() {
        let key_print = crate::chain::fingerprint(&crate::chain::key_for(
            "transcription",
            item,
            &keys,
            &settings,
        ));
        let state = states.get(item, &key_print);
        if string(state.get("state")) != "ok" {
            continue;
        }
        all_paused = false;
        let r = chunk_with(
            data_dir,
            item,
            mic,
            pc,
            &settings,
            &keys,
            language,
            attendees,
            &words_hint,
            duration,
        )
        .await;
        let kind = crate::chain::settle(data_dir, item, &r, &key_print);
        if kind.is_empty() {
            return json!({
                "segments": r.get("segments").cloned().unwrap_or_else(|| json!([])),
                "used": used_by(item),
                "via": crate::chain::label_of(item),
                "item": item,
                "fallback": rank > 0,
                "language": r.get("language").cloned().unwrap_or_else(|| json!(""))
            });
        }
        if first.is_none() {
            first = Some(r.clone());
        }
    }
    if let Some(r) = first {
        return json!({ "retry": true, "error": r.get("error").cloned().unwrap_or(json!("")), "code": r.get("code").cloned().unwrap_or(json!("")) });
    }
    if all_paused {
        return json!({ "retry": true, "error": msg("allPaused"), "code": "allPaused" });
    }
    json!({ "retry": true, "error": msg("noModel"), "code": "noModel" })
}

/// A short clip for dictation (stt.js `transcribeClip`), sent when Chrome's recognition is not first.
pub async fn transcribe_clip(data_dir: &Path, buf: &[u8], mime: &str) -> Value {
    if buf.is_empty() {
        return json!({ "text": "" });
    }
    let settings = crate::settings::read_settings(data_dir);
    // whatever the page believed: this voice goes to no model (#846)
    if crate::native_speech::clips_stay_here(&settings) {
        return json!({ "error": msg("keptOnDevice"), "code": "keptOnDevice" });
    }
    let keys = crate::keys::read_keys(data_dir);
    let language = string(settings.get("meetingLanguage"));
    let language = if language.is_empty() {
        "auto".to_owned()
    } else {
        language
    };
    let words_hint = crate::dictionary::Dictionary::read(data_dir).words_hint();
    let mime = if mime.is_empty() { "audio/webm" } else { mime };
    let list: Vec<Value> = settings
        .get("chains")
        .and_then(|c| c.get("dictation"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        // the systems' own tools listen to the microphone, they read no file
        .filter(|i| {
            !matches!(
                string(i.get("provider")).as_str(),
                "chrome" | "windows" | "apple"
            )
        })
        .collect();
    if list.is_empty() {
        return json!({ "error": msg("noClipEngine"), "code": "noClipEngine" });
    }
    let timeout = (8000 + buf.len() / 20).min(30_000) as u64;
    let states = crate::chain::states_for(data_dir);
    let mut first: Option<Value> = None;
    let mut all_paused = true;
    for item in &list {
        let key_print =
            crate::chain::fingerprint(&crate::chain::key_for("dictation", item, &keys, &settings));
        let state = states.get(item, &key_print);
        if string(state.get("state")) != "ok" {
            continue;
        }
        all_paused = false;
        let r = clip_with(
            data_dir,
            item,
            buf,
            &settings,
            &keys,
            &language,
            mime,
            &words_hint,
            timeout,
        )
        .await;
        let kind = crate::chain::settle(data_dir, item, &r, &key_print);
        if kind.is_empty() {
            return json!({ "text": string(r.get("text")), "via": crate::chain::label_of(item) });
        }
        if first.is_none() {
            first = Some(r.clone());
        }
    }
    if let Some(r) = first {
        return json!({
            "error": r.get("error").cloned().unwrap_or_else(|| json!(msg("noClipEngine"))),
            "code": r.get("code").cloned().unwrap_or_else(|| json!("noClipEngine"))
        });
    }
    if all_paused {
        return json!({ "error": msg("allPaused"), "code": "allPaused" });
    }
    json!({ "error": msg("noClipEngine"), "code": "noClipEngine" })
}

#[allow(clippy::too_many_arguments)]
async fn clip_with(
    data_dir: &Path,
    item: &Value,
    buf: &[u8],
    settings: &Value,
    keys: &HashMap<String, String>,
    language: &str,
    mime: &str,
    words_hint: &str,
    timeout_ms: u64,
) -> Value {
    let provider = string(item.get("provider"));
    if provider == "gemini" {
        use base64::Engine;
        let api_key = crate::chain::key_for("dictation", item, keys, settings);
        if api_key.is_empty() {
            return as_step(fail("noGeminiKey", json!({})));
        }
        let model = gemini_model(item);
        let prompt = format!(
            "Transcris mot à mot ce que dit la personne (le plus souvent en {}), avec la ponctuation. Renvoie seulement le texte, sans commentaire. S'il n'y a aucune parole, renvoie un texte vide. {}",
            crate::languages::language_name(if language.is_empty() { "fr" } else { language }),
            words_hint
        )
        .trim()
        .to_owned();
        let parts = vec![
            json!({ "text": prompt }),
            json!({ "inlineData": { "mimeType": if mime.is_empty() { "audio/webm" } else { mime }, "data": base64::engine::general_purpose::STANDARD.encode(buf) } }),
        ];
        let config = json!({ "temperature": 0, "maxOutputTokens": 4096 });
        let r = call_gemini(&api_key, &model, &parts, &config, timeout_ms).await;
        if r.get("retry").is_some() {
            let timed_out = r.get("timedOut").and_then(Value::as_bool) == Some(true);
            return as_step(if timed_out {
                let mut f = r;
                f["error"] = json!(msg("tooSlow"));
                f["code"] = json!("tooSlow");
                f
            } else {
                r
            });
        }
        return json!({ "ok": true, "text": string(r.get("text")).trim().to_owned(), "headers": r.get("headers").cloned().unwrap_or(json!({})), "audioSeconds": 0 });
    }
    let base_url = if provider == "local" {
        match crate::local_engine::ensure_running(data_dir).await {
            Ok(url) => url,
            Err(code) => return as_step(fail(code, json!({}))),
        }
    } else {
        crate::chain::base_of_item(item)
    };
    if base_url.is_empty() {
        return as_step(fail("noUrl", json!({})));
    }
    let api_key = crate::chain::key_for("dictation", item, keys, settings);
    let is_local = crate::chain::is_local(item);
    if api_key.is_empty() && !is_local {
        return as_step(fail("noKey", json!({})));
    }
    let model = {
        let m = string(item.get("model"));
        if m.is_empty() {
            crate::chain::stt_defaults(&provider)
                .first()
                .copied()
                .unwrap_or("")
                .to_owned()
        } else {
            m
        }
    };
    let r = openai_transcribe(
        buf, &base_url, &model, &api_key, mime, language, is_local, false, timeout_ms,
    )
    .await;
    if r.get("retry").is_some() {
        let timed_out = r.get("timedOut").and_then(Value::as_bool) == Some(true);
        return as_step(if timed_out {
            let mut f = r;
            f["error"] = json!(msg("tooSlow"));
            f["code"] = json!("tooSlow");
            f
        } else {
            r
        });
    }
    let text = {
        let t = string(r.get("data").and_then(|d| d.get("text")));
        if t.is_empty() {
            string(r.get("text"))
        } else {
            t
        }
    };
    json!({ "ok": true, "text": text.trim().to_owned(), "headers": r.get("headers").cloned().unwrap_or(json!({})), "audioSeconds": if provider == "gemini" { 0.0 } else { wav_seconds(buf) } })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spots_the_hallucinations() {
        assert!(is_hallucination("[Musique]"));
        assert!(is_hallucination("Sous-titres réalisés par"));
        assert!(is_hallucination("merci. merci. merci."));
        assert!(is_hallucination("..."));
        assert!(!is_hallucination("Bonjour tout le monde."));
    }

    /// The voice kept on this Mac (#846) reaches no model, even if a page sends its clip.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_clip_stays_on_the_mac() {
        let dir = std::env::temp_dir().join(format!("nemos-clip-here-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let code = |on: bool| {
            crate::settings::save_settings(
                &dir,
                &json!({ "language": "fr", "dictationSystem": on, "dictationOnDevice": on, "chains": { "transcription": [] } }),
            );
            let dir = dir.clone();
            async move { string(transcribe_clip(&dir, b"x", "").await.get("code")) }
        };
        let kept = code(true).await;
        let free = code(false).await;
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            (kept.as_str(), free.as_str()),
            ("keptOnDevice", "noClipEngine")
        );
    }

    #[test]
    fn reads_the_wav_length() {
        let mut wav = vec![0u8; 44 + 32000];
        wav[0..4].copy_from_slice(b"RIFF");
        wav[8..12].copy_from_slice(b"WAVE");
        // 16000 Hz, 16-bit, mono -> 32000 bytes/s
        wav[28..32].copy_from_slice(&32000u32.to_le_bytes());
        assert_eq!(wav_seconds(&wav), 1.0);
        assert_eq!(wav_seconds(b"nope"), 0.0);
    }

    #[test]
    fn drops_the_microphone_echo() {
        let mic = vec![
            json!({ "start_time": 0.0, "end_time": 3.0, "text": "Bonjour à tous les amis" }),
            json!({ "start_time": 5.0, "end_time": 7.0, "text": "Je dis quelque chose de différent" }),
        ];
        let pc =
            vec![json!({ "start_time": 0.0, "end_time": 3.0, "text": "Bonjour à tous les amis" })];
        let kept = drop_echo(mic, &pc);
        assert_eq!(kept.len(), 1);
        assert_eq!(
            string(kept[0].get("text")),
            "Je dis quelque chose de différent"
        );
    }
}
