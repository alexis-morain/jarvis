// Text-to-speech by API (#625): Gemini, Mistral and any OpenAI-compatible service (`/audio/speech`). The system voice
// stays in the page (speechSynthesis). OpenAI itself is left out (its speech models stop on 2027-01-06), and so is
// Groq (English and Arabic only). The request is built and the answer read by pure functions, so both are tested
// without the network.

use std::time::Duration;

use base64::Engine;
use serde_json::{json, Value};

use crate::js::string;

const GEMINI_BASE: &str = "https://generativelanguage.googleapis.com/v1beta";
const MISTRAL_BASE: &str = "https://api.mistral.ai/v1";
pub const GEMINI_MODELS: [&str; 2] = ["gemini-3.8-flash-tts", "gemini-3.8-flash-lite-tts"];
pub const MISTRAL_MODELS: [&str; 1] = ["voxtral-mini-tts-3-0"];
/// Gemini has no default voice: every example of its documentation names one.
const GEMINI_VOICE: &str = "Kore";
/// The voice of the OpenAI speech API, which most compatible services copy.
const COMPAT_VOICE: &str = "alloy";

/// What to say, and with what.
#[derive(Debug, Clone, Default)]
pub struct TtsRequest {
    /// "gemini", "mistral" or "custom" (an OpenAI-compatible service).
    pub provider: String,
    pub model: String,
    pub api_key: String,
    /// The service's address, ".../v1", for "custom" only.
    pub base_url: String,
    pub text: String,
    /// "fr", "en-US"…: picks Mistral's voice; Gemini detects the language itself.
    pub language: String,
    /// Empty: a voice of the provider that fits the language.
    pub voice: String,
}

/// The audio, ready to play.
#[derive(Debug, Clone, PartialEq)]
pub struct Speech {
    pub audio: Vec<u8>,
    pub mime: String,
}

/// A failure, with the HTTP code kept so the list of models can move to the next one (0: no answer).
#[derive(Debug, Clone, PartialEq)]
pub struct TtsError {
    pub code: &'static str,
    pub status: u16,
    pub error: &'static str,
    /// The service's own words, for the log.
    pub detail: String,
}

impl TtsError {
    fn new(code: &'static str, status: u16, detail: impl Into<String>) -> Self {
        Self {
            code,
            status,
            error: message(code),
            detail: detail.into(),
        }
    }

    /// The same shape as the transcription failures (`stt.rs`), for the routes and the chain.
    pub fn to_json(&self) -> Value {
        let missing = matches!(self.code, "noKey" | "noUrl");
        json!({ "error": self.error, "code": self.code, "status": self.status,
                "retry": !missing, "missing": missing, "detail": self.detail })
    }
}

fn message(code: &str) -> &'static str {
    match code {
        "noKey" => "Il manque la clé du service de voix : ajoute-la dans les réglages.",
        "noUrl" => "Adresse du service de voix manquante : complète-la dans les réglages.",
        "noText" => "Il n'y a rien à lire.",
        "badKey" => "Le service de voix refuse la clé. Vérifie-la dans les réglages.",
        "quota" => {
            "Le service de voix a atteint sa limite, ou ton crédit est épuisé. Réessaie plus tard."
        }
        "down" => "Le service de voix ne répond pas pour le moment. Vérifie ta connexion Internet.",
        "refused" => {
            "Le service de voix a refusé le texte. Vérifie le modèle et la voix dans les réglages."
        }
        "unreadable" => {
            "Le service de voix a renvoyé une réponse illisible. Réessaie dans un instant."
        }
        "unknown" => "Ce service ne sait pas lire le texte à voix haute.",
        _ => "La lecture à voix haute a échoué. Réessaie dans un instant.",
    }
}

/// One HTTP request, before it is sent.
#[derive(Debug, Clone, PartialEq)]
struct Built {
    url: String,
    headers: Vec<(&'static str, String)>,
    body: Value,
}

/// A preset voice of Voxtral 3 per language (docs.mistral.ai, Voices); English when the language has none.
fn mistral_voice(language: &str) -> &'static str {
    match base_language(language).as_str() {
        "fr" => "voice_592",
        "es" => "voice_483",
        "de" => "voice_481",
        "it" => "voice_482",
        "pt" => "voice_480",
        "ar" => "voice_479",
        "hi" => "voice_3139",
        "ja" => "voice_3133",
        "ru" => "voice_3132",
        "zh" => "voice_3142",
        _ => "voice_478",
    }
}

/// "fr-FR" -> "fr": Mistral refuses regional codes.
fn base_language(language: &str) -> String {
    language
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .trim()
        .to_lowercase()
}

fn or<'a>(value: &'a str, default: &'a str) -> &'a str {
    if value.trim().is_empty() {
        default
    } else {
        value.trim()
    }
}

fn build(r: &TtsRequest) -> Result<Built, TtsError> {
    if r.text.trim().is_empty() {
        return Err(TtsError::new("noText", 0, ""));
    }
    let key = r.api_key.trim();
    match r.provider.as_str() {
        "gemini" => {
            if key.is_empty() {
                return Err(TtsError::new("noKey", 0, ""));
            }
            let model = or(&r.model, GEMINI_MODELS[0]);
            Ok(Built {
                url: format!("{GEMINI_BASE}/models/{model}:generateContent"),
                headers: vec![("x-goog-api-key", key.to_owned())],
                body: json!({
                    "contents": [{ "role": "user", "parts": [{ "text": r.text }] }],
                    "generationConfig": {
                        "responseModalities": ["AUDIO"],
                        "speechConfig": { "voiceConfig": { "voice": or(&r.voice, GEMINI_VOICE) } },
                    },
                }),
            })
        }
        "mistral" => {
            if key.is_empty() {
                return Err(TtsError::new("noKey", 0, ""));
            }
            let mut body = json!({
                "model": or(&r.model, MISTRAL_MODELS[0]),
                "input": r.text,
                "voice_id": or(&r.voice, mistral_voice(&r.language)),
                "response_format": "mp3",
            });
            let language = base_language(&r.language);
            if !language.is_empty() && language != "auto" {
                body["language"] = json!(language);
            }
            Ok(Built {
                url: format!("{MISTRAL_BASE}/audio/speech"),
                headers: vec![("Authorization", format!("Bearer {key}"))],
                body,
            })
        }
        "custom" => {
            let base = r.base_url.trim().trim_end_matches('/');
            if base.is_empty() {
                return Err(TtsError::new("noUrl", 0, ""));
            }
            // a local service may need no key
            let headers = if key.is_empty() {
                vec![]
            } else {
                vec![("Authorization", format!("Bearer {key}"))]
            };
            Ok(Built {
                url: format!("{base}/audio/speech"),
                headers,
                body: json!({
                    "model": r.model.trim(),
                    "input": r.text,
                    "voice": or(&r.voice, COMPAT_VOICE),
                    "response_format": "mp3",
                }),
            })
        }
        _ => Err(TtsError::new("unknown", 0, r.provider.clone())),
    }
}

/// The failure an HTTP status means. 404 (model gone) and 5xx count as "down", so the chain moves on.
fn failure(status: u16, body: &[u8]) -> TtsError {
    let data: Value = serde_json::from_slice(body).unwrap_or_default();
    let detail = match data.get("error") {
        Some(Value::String(s)) => s.clone(),
        Some(e) => string(e.get("message")),
        None => string(data.get("message")),
    };
    let detail = if detail.is_empty() {
        String::from_utf8_lossy(body).chars().take(300).collect()
    } else {
        detail
    };
    let bad_key = status == 401
        || status == 403
        || (status == 400
            && crate::regex_once::optional_regex(r"(?i)api key")
                .unwrap()
                .is_match(&detail));
    let code = if bad_key {
        "badKey"
    } else if status == 429 || status == 402 {
        "quota"
    } else if status == 0 || status == 404 || status == 408 || status >= 500 {
        "down"
    } else {
        "refused"
    };
    TtsError::new(code, status, detail)
}

/// Headerless 16-bit mono PCM in a WAV file, so the page can play it.
fn wav(pcm: &[u8], rate: u32) -> Vec<u8> {
    let len = pcm.len() as u32;
    let mut out = Vec::with_capacity(pcm.len() + 44);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

/// The MIME of audio bytes, from their first bytes, else from what the service said.
fn sniff(audio: &[u8], said: &str) -> String {
    if audio.starts_with(b"RIFF") {
        "audio/wav".into()
    } else if audio.starts_with(b"ID3") || audio.first() == Some(&0xff) {
        "audio/mpeg".into()
    } else if audio.starts_with(b"OggS") {
        "audio/ogg".into()
    } else if audio.starts_with(b"fLaC") {
        "audio/flac".into()
    } else {
        let s = said.split(';').next().unwrap_or("").trim();
        if s.is_empty() {
            "application/octet-stream".into()
        } else {
            s.to_lowercase()
        }
    }
}

/// Gemini 3.8 sends a WAV file; raw PCM ("audio/l16;rate=24000", older models, or a format asked for) is wrapped.
fn read_gemini(data: &Value) -> Result<Speech, TtsError> {
    let inline = data["candidates"][0]["content"]["parts"]
        .as_array()
        .and_then(|parts| parts.iter().find_map(|p| p.get("inlineData")))
        .ok_or_else(|| TtsError::new("unreadable", 200, "no inlineData"))?;
    let audio = base64::engine::general_purpose::STANDARD
        .decode(string(inline.get("data")))
        .map_err(|e| TtsError::new("unreadable", 200, e.to_string()))?;
    if audio.is_empty() {
        return Err(TtsError::new("unreadable", 200, "empty audio"));
    }
    let mime = string(inline.get("mimeType")).to_lowercase();
    if !audio.starts_with(b"RIFF") && (mime.contains("l16") || mime.contains("pcm")) {
        let rate = crate::regex_once::optional_regex(r"rate=(\d+)")
            .unwrap()
            .captures(&mime)
            .and_then(|c| c[1].parse().ok())
            .unwrap_or(24000);
        return Ok(Speech {
            audio: wav(&audio, rate),
            mime: "audio/wav".into(),
        });
    }
    let mime = sniff(&audio, &mime);
    Ok(Speech { audio, mime })
}

/// Reads a 200 answer: Gemini and Mistral send JSON with base64 audio, the OpenAI-compatible services raw bytes.
fn read(provider: &str, content_type: &str, body: &[u8]) -> Result<Speech, TtsError> {
    match provider {
        "gemini" => {
            let data: Value = serde_json::from_slice(body)
                .map_err(|e| TtsError::new("unreadable", 200, e.to_string()))?;
            read_gemini(&data)
        }
        "mistral" if content_type.contains("json") || body.first() == Some(&b'{') => {
            let data: Value = serde_json::from_slice(body)
                .map_err(|e| TtsError::new("unreadable", 200, e.to_string()))?;
            let audio = base64::engine::general_purpose::STANDARD
                .decode(string(data.get("audio_data")))
                .map_err(|e| TtsError::new("unreadable", 200, e.to_string()))?;
            if audio.is_empty() {
                return Err(TtsError::new("unreadable", 200, "no audio_data"));
            }
            let mime = sniff(&audio, "audio/mpeg");
            Ok(Speech { audio, mime })
        }
        _ => {
            if body.is_empty() || content_type.contains("json") || content_type.starts_with("text/")
            {
                return Err(TtsError::new(
                    "unreadable",
                    200,
                    String::from_utf8_lossy(body)
                        .chars()
                        .take(300)
                        .collect::<String>(),
                ));
            }
            Ok(Speech {
                audio: body.to_vec(),
                mime: sniff(
                    body,
                    if content_type.is_empty() {
                        "audio/mpeg"
                    } else {
                        content_type
                    },
                ),
            })
        }
    }
}

/// Time allowed: the audio of a long answer takes a while to make.
fn timeout_for(text: &str) -> Duration {
    Duration::from_millis((15_000 + text.chars().count() as u64 * 20).min(90_000))
}

/// Says `text` with the chosen model: the audio and its MIME, or a failure whose `status` the chain can read.
pub async fn speak(r: &TtsRequest) -> Result<Speech, TtsError> {
    let built = build(r)?;
    let mut req = reqwest::Client::new()
        .post(&built.url)
        .json(&built.body)
        .timeout(timeout_for(&r.text));
    for (k, v) in &built.headers {
        req = req.header(*k, v);
    }
    let res = req.send().await.map_err(|e| {
        TtsError::new(
            "down",
            0,
            if e.is_timeout() {
                "timeout".to_owned()
            } else {
                e.to_string()
            },
        )
    })?;
    let status = res.status().as_u16();
    let content_type = res
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();
    let body = res
        .bytes()
        .await
        .map_err(|e| TtsError::new("down", status, e.to_string()))?;
    if status != 200 {
        return Err(failure(status, &body));
    }
    read(&r.provider, &content_type, &body)
}

// ---- the `tts` list (#625): the first model that answers ----

/// Longest text read in one request: a long answer is cut rather than refused.
pub const MAX_TEXT: usize = 5000;

/// What the walk of the `tts` list gives.
#[derive(Debug, Clone, PartialEq)]
pub enum Spoken {
    /// The audio, and the label of the model that made it.
    Audio(Speech, String),
    /// The system voice comes next in the list: the page reads the text itself (speechSynthesis).
    System,
    /// No model answered: the first failure, as `TtsError::to_json`, `{ code: "allPaused" }` or `{ code: "noModel" }`.
    Failed(Value),
}

fn cut(text: &str) -> String {
    let t = text.trim();
    if t.chars().count() <= MAX_TEXT {
        return t.to_owned();
    }
    t.chars().take(MAX_TEXT).collect()
}

/// The request for one model of the list.
fn request_for(item: &Value, key: String, text: &str, language: &str, voice: &str) -> TtsRequest {
    TtsRequest {
        provider: string(item.get("provider")),
        model: string(item.get("model")),
        api_key: key,
        base_url: if string(item.get("provider")) == "custom" {
            crate::chain::base_of_item(item)
        } else {
            String::new()
        },
        text: text.to_owned(),
        language: language.to_owned(),
        voice: voice.to_owned(),
    }
}

/// What `chain::settle` reads from one attempt: the model's state and the usage counter follow it.
fn attempt_result(r: &Result<Speech, TtsError>, chars: usize) -> Value {
    match r {
        Ok(_) => {
            json!({ "ok": true, "status": 200, "headers": {}, "usage": { "prompt": 0, "out": 0 }, "characters": chars })
        }
        Err(e) => json!({
            "status": e.status,
            "missing": matches!(e.code, "noKey" | "noUrl" | "unknown"),
            "timedOut": e.status == 0 && e.detail == "timeout",
            "body": { "error": { "message": e.detail } },
            "error": e.error,
            "code": e.code,
        }),
    }
}

/// Walks `list` (the `tts` list, or the one being tried in the settings): each model paused or failing hands over to
/// the next, `system` ends the walk. `say` is the call to the service, replaced in the tests.
pub async fn speak_list<F, Fut>(
    data_dir: &std::path::Path,
    list: &[Value],
    text: &str,
    language: &str,
    voice: &str,
    say: F,
) -> Spoken
where
    F: Fn(TtsRequest) -> Fut,
    Fut: std::future::Future<Output = Result<Speech, TtsError>>,
{
    let text = cut(text);
    if text.is_empty() {
        return Spoken::Failed(TtsError::new("noText", 0, "").to_json());
    }
    let settings = crate::settings::read_settings(data_dir);
    let keys = crate::keys::read_keys(data_dir);
    let states = crate::chain::states_for(data_dir);
    let mut first: Option<Value> = None;
    let mut all_paused = !list.is_empty();
    for item in list {
        if string(item.get("provider")) == "system" {
            return Spoken::System;
        }
        let key = crate::chain::key_for("tts", item, &keys, &settings);
        let key_print = crate::chain::fingerprint(&key);
        if !states.available(item, &key_print) {
            continue;
        }
        all_paused = false;
        let r = say(request_for(item, key, &text, language, voice)).await;
        let result = attempt_result(&r, text.chars().count());
        crate::chain::settle(data_dir, item, &result, &key_print);
        match r {
            Ok(speech) => return Spoken::Audio(speech, crate::chain::label_of(item)),
            Err(e) => {
                if first.is_none() {
                    first = Some(e.to_json());
                }
            }
        }
    }
    if let Some(f) = first {
        return Spoken::Failed(f);
    }
    if all_paused {
        return Spoken::Failed(json!({ "code": "allPaused", "status": 0,
            "error": "Les modèles de voix sont en pause : ils ont atteint leur limite. Jarvis reprend la voix du système." }));
    }
    Spoken::Failed(json!({ "code": "noModel", "status": 0,
        "error": "Aucun modèle de voix n'est choisi. Choisis-en un dans Réglages > Choix des modèles." }))
}

/// The `tts` list of the settings, read with the real services.
pub async fn speak_saved(data_dir: &std::path::Path, text: &str, language: &str) -> Spoken {
    let settings = crate::settings::read_settings(data_dir);
    let list: Vec<Value> = settings["chains"]["tts"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    speak_list(data_dir, &list, text, language, "", |r| async move {
        speak(&r).await
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(provider: &str) -> TtsRequest {
        TtsRequest {
            provider: provider.into(),
            api_key: "k".into(),
            text: "Bonjour".into(),
            language: "fr-FR".into(),
            ..Default::default()
        }
    }

    #[test]
    fn asks_gemini_for_audio_with_a_voice() {
        let b = build(&req("gemini")).unwrap();
        assert_eq!(
            b.url,
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-3.8-flash-tts:generateContent"
        );
        assert_eq!(b.headers, vec![("x-goog-api-key", "k".to_owned())]);
        assert_eq!(
            b.body["generationConfig"]["responseModalities"],
            json!(["AUDIO"])
        );
        assert_eq!(
            b.body["generationConfig"]["speechConfig"]["voiceConfig"]["voice"],
            "Kore"
        );
        assert_eq!(b.body["contents"][0]["parts"][0]["text"], "Bonjour");
        let lite = build(&TtsRequest {
            model: "gemini-3.8-flash-lite-tts".into(),
            voice: "Puck".into(),
            ..req("gemini")
        })
        .unwrap();
        assert!(lite.url.contains("/gemini-3.8-flash-lite-tts:"));
        assert_eq!(
            lite.body["generationConfig"]["speechConfig"]["voiceConfig"]["voice"],
            "Puck"
        );
    }

    #[test]
    fn asks_mistral_with_a_voice_of_the_language() {
        let b = build(&req("mistral")).unwrap();
        assert_eq!(b.url, "https://api.mistral.ai/v1/audio/speech");
        assert_eq!(b.headers, vec![("Authorization", "Bearer k".to_owned())]);
        assert_eq!(
            b.body,
            json!({ "model": "voxtral-mini-tts-3-0", "input": "Bonjour", "voice_id": "voice_592",
                    "response_format": "mp3", "language": "fr" })
        );
        let other = build(&TtsRequest {
            language: "auto".into(),
            ..req("mistral")
        })
        .unwrap();
        assert_eq!(other.body["voice_id"], "voice_478");
        assert!(other.body.get("language").is_none());
    }

    #[test]
    fn asks_a_compatible_service_at_its_address() {
        let r = TtsRequest {
            base_url: "http://localhost:8880/v1/".into(),
            model: "kokoro".into(),
            api_key: String::new(),
            ..req("custom")
        };
        let b = build(&r).unwrap();
        assert_eq!(b.url, "http://localhost:8880/v1/audio/speech");
        assert!(b.headers.is_empty());
        assert_eq!(
            b.body,
            json!({ "model": "kokoro", "input": "Bonjour", "voice": "alloy", "response_format": "mp3" })
        );
    }

    #[test]
    fn says_what_is_missing() {
        let no_key = TtsRequest {
            api_key: " ".into(),
            ..req("gemini")
        };
        assert_eq!(build(&no_key).unwrap_err().code, "noKey");
        assert_eq!(build(&req("custom")).unwrap_err().code, "noUrl");
        assert_eq!(build(&req("openai")).unwrap_err().code, "unknown");
        let empty = TtsRequest {
            text: "  ".into(),
            ..req("mistral")
        };
        assert_eq!(build(&empty).unwrap_err().code, "noText");
        let j = build(&no_key).unwrap_err().to_json();
        assert_eq!(j["missing"], true);
        assert_eq!(j["retry"], false);
    }

    #[test]
    fn reads_the_audio_of_each_service() {
        let wav_bytes = wav(&[0, 0, 1, 0], 24000);
        let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        let gemini = json!({ "candidates": [{ "content": { "parts": [
            { "inlineData": { "mimeType": "audio/wav", "data": b64(&wav_bytes) } } ] } }] });
        let s = read("gemini", "application/json", gemini.to_string().as_bytes()).unwrap();
        assert_eq!(
            s,
            Speech {
                audio: wav_bytes.clone(),
                mime: "audio/wav".into()
            }
        );

        let pcm = json!({ "candidates": [{ "content": { "parts": [
            { "inlineData": { "mimeType": "audio/L16;codec=pcm;rate=48000", "data": b64(&[1, 0, 2, 0]) } } ] } }] });
        let s = read("gemini", "application/json", pcm.to_string().as_bytes()).unwrap();
        assert_eq!(s.mime, "audio/wav");
        assert_eq!(&s.audio[24..28], &48000u32.to_le_bytes());
        assert_eq!(&s.audio[44..], &[1, 0, 2, 0]);

        let mp3 = [b'I', b'D', b'3', 4, 0];
        let mistral = json!({ "audio_data": b64(&mp3) });
        let s = read(
            "mistral",
            "application/json",
            mistral.to_string().as_bytes(),
        )
        .unwrap();
        assert_eq!(
            s,
            Speech {
                audio: mp3.to_vec(),
                mime: "audio/mpeg".into()
            }
        );

        let s = read("custom", "audio/mpeg", &mp3).unwrap();
        assert_eq!(s.mime, "audio/mpeg");
        assert_eq!(
            read("custom", "application/json", b"{}").unwrap_err().code,
            "unreadable"
        );
        assert_eq!(
            read("gemini", "application/json", b"{}").unwrap_err().code,
            "unreadable"
        );
    }

    #[test]
    fn keeps_the_http_code_and_says_it_in_french() {
        let e = failure(401, br#"{"error":{"message":"bad"}}"#);
        assert_eq!(
            (e.code, e.status, e.detail.as_str()),
            ("badKey", 401, "bad")
        );
        assert!(e.error.contains("refuse la clé"));
        let e = failure(400, br#"{"error":{"message":"API key not valid"}}"#);
        assert_eq!(e.code, "badKey");
        let e = failure(429, br#"{"error":{"message":"Quota exceeded"}}"#);
        assert_eq!((e.code, e.status), ("quota", 429));
        assert!(e.error.contains("limite"));
        assert_eq!(failure(503, b"overloaded").code, "down");
        assert_eq!(failure(404, b"").code, "down");
        assert_eq!(
            failure(400, br#"{"message":"voice not found"}"#).detail,
            "voice not found"
        );
        assert_eq!(failure(422, b"").code, "refused");
    }

    #[test]
    fn gives_a_long_text_more_time() {
        assert_eq!(timeout_for("a"), Duration::from_millis(15_020));
        assert_eq!(timeout_for(&"a".repeat(10_000)), Duration::from_secs(90));
    }

    fn speech() -> Speech {
        Speech {
            audio: vec![1, 2, 3],
            mime: "audio/mpeg".into(),
        }
    }

    fn data_with_keys() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("MES_CLES.txt"),
            "GEMINI_API_KEY=g-key\nMISTRAL_API_KEY=m-key\n",
        )
        .unwrap();
        dir
    }

    #[tokio::test]
    async fn moves_to_the_next_model_when_one_fails() {
        let dir = data_with_keys();
        let list = vec![
            json!({ "provider": "gemini", "model": "gemini-3.8-flash-tts" }),
            json!({ "provider": "mistral", "model": "voxtral-mini-tts-3-0" }),
            json!({ "provider": "system", "model": "" }),
        ];
        let asked = std::sync::Mutex::new(Vec::new());
        let got = speak_list(dir.path(), &list, "Bonjour", "fr-FR", "", |r| {
            asked
                .lock()
                .unwrap()
                .push((r.provider.clone(), r.api_key.clone()));
            async move {
                if r.provider == "gemini" {
                    Err(failure(503, b"overloaded"))
                } else {
                    Ok(speech())
                }
            }
        })
        .await;
        assert!(matches!(got, Spoken::Audio(ref s, _) if s.audio == vec![1, 2, 3]));
        assert_eq!(
            *asked.lock().unwrap(),
            vec![
                ("gemini".to_owned(), "g-key".to_owned()),
                ("mistral".to_owned(), "m-key".to_owned())
            ]
        );
        // the overloaded model rests: the next reading starts with Mistral
        asked.lock().unwrap().clear();
        speak_list(dir.path(), &list, "Encore", "fr-FR", "", |r| {
            asked
                .lock()
                .unwrap()
                .push((r.provider.clone(), String::new()));
            async move { Ok(speech()) }
        })
        .await;
        assert_eq!(asked.lock().unwrap()[0].0, "mistral");
        // counted like the other calls
        let usage = std::fs::read_to_string(dir.path().join("consommation-ia.json")).unwrap();
        assert!(usage.contains("voxtral-mini-tts-3-0"), "{usage}");
    }

    #[tokio::test]
    async fn the_system_voice_ends_the_walk() {
        let dir = data_with_keys();
        let list = vec![
            json!({ "provider": "mistral", "model": "voxtral-mini-tts-3-0" }),
            json!({ "provider": "system", "model": "" }),
            json!({ "provider": "gemini", "model": "gemini-3.8-flash-tts" }),
        ];
        let got = speak_list(dir.path(), &list, "Bonjour", "fr", "", |r| async move {
            assert_ne!(r.provider, "gemini");
            Err(failure(429, br#"{"error":{"message":"Quota exceeded"}}"#))
        })
        .await;
        assert_eq!(got, Spoken::System);
        let first = vec![json!({ "provider": "system", "model": "" })];
        let got = speak_list(dir.path(), &first, "Bonjour", "fr", "", |_| async {
            panic!("no service for the system voice")
        })
        .await;
        assert_eq!(got, Spoken::System);
    }

    #[tokio::test]
    async fn says_why_when_no_model_answers() {
        let dir = tempfile::tempdir().unwrap();
        let list = vec![json!({ "provider": "gemini", "model": "gemini-3.8-flash-tts" })];
        let got = speak_list(dir.path(), &list, "Bonjour", "fr", "", |r| async move {
            speak(&r).await
        })
        .await;
        let Spoken::Failed(v) = got else {
            panic!("{got:?}")
        };
        assert_eq!(v["code"], "noKey");
        let got = speak_list(dir.path(), &list, "  ", "fr", "", |_| async {
            Ok(speech())
        })
        .await;
        assert!(matches!(got, Spoken::Failed(ref v) if v["code"] == "noText"));
        let got = speak_list(dir.path(), &[], "Bonjour", "fr", "", |_| async {
            Ok(speech())
        })
        .await;
        assert!(matches!(got, Spoken::Failed(ref v) if v["code"] == "noModel"));
        assert_eq!(cut(&"é".repeat(MAX_TEXT + 10)).chars().count(), MAX_TEXT);
    }

    /// Asks the real services, with the keys of JARVIS_DATA: cargo test real_voice -- --ignored
    #[tokio::test]
    #[ignore]
    async fn real_voice_speaks() {
        let dir = std::path::PathBuf::from(std::env::var("JARVIS_DATA").unwrap());
        let keys = crate::keys::read_keys(&dir);
        for (provider, key) in [("gemini", "GEMINI_API_KEY"), ("mistral", "MISTRAL_API_KEY")] {
            let Some(k) = keys.get(key).filter(|k| !k.is_empty()) else {
                continue;
            };
            let s = speak(&TtsRequest {
                api_key: k.clone(),
                ..req(provider)
            })
            .await
            .unwrap_or_else(|e| panic!("{provider}: {e:?}"));
            assert!(s.audio.len() > 1000, "{provider}");
            assert!(s.mime.starts_with("audio/"), "{provider}: {}", s.mime);
        }
    }
}
