// A picture asked for in the Dialogue: the model writes one `[[CREER_IMAGE: description | format]]` tag, and a
// service whose key is already saved draws it (OpenAI first, else Gemini). It costs money and sends the
// description outside: it waits for a card like the user's tools, and only full access goes without one, never
// after outside content (dialogue.rs). The file joins the conversation's documents (documents.rs).

use std::path::Path;
use std::time::Duration;

use base64::Engine;
use serde_json::{json, Value};

use crate::documents;
use crate::js::string;
use crate::keys::read_keys;
use crate::regex_once::optional_regex;

/// The tool of the card (`/api/tools/run`).
pub const TOOL: &str = "image";

/// The cheapest reasonable model of each service (checked on 2026-12-28).
const OPENAI_MODEL: &str = "gpt-image-2.5-flare";
const OPENAI_QUALITY: &str = "medium";
const GEMINI_MODEL: &str = "gemini-3.1-flash-lite-image";

const TIMEOUT: Duration = Duration::from_secs(180);
const MAX_PROMPT: usize = 4_000;
const MAX_IMAGE: usize = 25 * 1024 * 1024;
/// The picture comes in base64, inside JSON.
const MAX_ANSWER: usize = MAX_IMAGE / 3 * 4 + 1024 * 1024;

pub const NO_KEY: &str = "Pour créer une image, ajoute une clé OpenAI ou Gemini dans Réglages > Intelligence artificielle.";
const BAD_KEY: &str =
    "Le service d'images refuse la clé. Vérifie-la dans Réglages > Intelligence artificielle.";
const LIMIT: &str =
    "Le service d'images a atteint sa limite, ou ton crédit est épuisé. Créer des images demande souvent un compte payant.";
const REFUSED: &str = "Le service d'images refuse cette demande. Décris l'image autrement.";
const VERIFY: &str =
    "OpenAI demande de vérifier ton organisation avant de créer des images : platform.openai.com, Settings > Organization.";
const DOWN: &str = "Le service d'images ne répond pas. Réessaie dans un instant.";
const NO_IMAGE: &str =
    "Le service d'images n'a pas renvoyé d'image utilisable. Réessaie, ou décris-la autrement.";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Provider {
    OpenAi,
    Gemini,
}

/// The service that draws, from the keys already saved.
pub struct Service {
    provider: Provider,
    key: String,
}

impl Service {
    pub fn name(&self) -> &'static str {
        match self.provider {
            Provider::OpenAi => "OpenAI",
            Provider::Gemini => "Gemini",
        }
    }

    fn model(&self) -> &'static str {
        match self.provider {
            Provider::OpenAi => OPENAI_MODEL,
            Provider::Gemini => GEMINI_MODEL,
        }
    }

    /// The name of the card and of the activity log.
    pub fn label(&self) -> String {
        format!("Image · {}", self.name())
    }

    fn base(&self) -> String {
        // NEMOS_IMAGES_API is for tests only
        std::env::var("NEMOS_IMAGES_API").unwrap_or_else(|_| {
            match self.provider {
                Provider::OpenAi => "https://api.openai.com/v1",
                Provider::Gemini => "https://generativelanguage.googleapis.com/v1beta",
            }
            .to_owned()
        })
    }
}

pub fn service(data_dir: &Path) -> Option<Service> {
    let mut keys = read_keys(data_dir);
    [
        (Provider::OpenAi, "OPENAI_API_KEY"),
        (Provider::Gemini, "GEMINI_API_KEY"),
    ]
    .into_iter()
    .find_map(|(provider, name)| keys.remove(name).map(|key| Service { provider, key }))
}

/// What the model asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub prompt: String,
    /// Width to height: "1:1", "3:2" or "2:3".
    pub format: &'static str,
}

impl Request {
    fn new(prompt: &str, format: &str) -> Option<Self> {
        let prompt: String = prompt.trim().chars().take(MAX_PROMPT).collect();
        (!prompt.is_empty()).then(|| Self {
            prompt,
            format: ratio(format).unwrap_or("1:1"),
        })
    }

    pub fn args(&self) -> Value {
        json!({ "prompt": self.prompt, "format": self.format })
    }
}

fn ratio(raw: &str) -> Option<&'static str> {
    match raw.trim().to_lowercase().as_str() {
        "1:1" | "carré" | "carre" => Some("1:1"),
        "3:2" | "paysage" => Some("3:2"),
        "2:3" | "portrait" => Some("2:3"),
        _ => None,
    }
}

/// Added to the orders of the Dialogue, where files can be made.
pub fn orders(data_dir: &Path) -> String {
    let Some(s) = service(data_dir) else {
        return "\n\nIMAGES : tu ne peux pas créer d'image pour l'instant. Si l'utilisateur en demande une, dis-lui d'ajouter une clé OpenAI ou Gemini dans Réglages > Intelligence artificielle.".to_owned();
    };
    format!(
        "\n\nIMAGES : tu peux créer une image (photo, dessin, illustration, affiche) avec {}. Seulement si l'utilisateur en demande une clairement, et une seule par réponse : [[CREER_IMAGE: description complète et précise de l'image | format]], format : carré, paysage ou portrait. L'image s'affiche sous ta réponse, le plus souvent après son accord : présente-la en une phrase, sans dire qu'elle est déjà faite. Tu ne peux pas retoucher une image : décris la nouvelle en entier.",
        s.name()
    )
}

/// Takes the tags out of an answer; only the first one counts.
pub fn take(raw: &str) -> (String, Option<Request>) {
    let Some(re) = optional_regex(r"\[\[\s*CR[EÉ]ER[_ -]IMAGE\s*:([\s\S]*?)\]\]") else {
        return (raw.to_owned(), None);
    };
    let request = re.captures_iter(raw).find_map(|c| {
        let all = c.get(1).map_or("", |m| m.as_str());
        match all.rsplit_once('|') {
            Some((prompt, format)) if ratio(format).is_some() => Request::new(prompt, format),
            _ => Request::new(all, ""),
        }
    });
    (re.replace_all(raw, "").trim().to_owned(), request)
}

/// The confirmed card. -> `{ ok, documents }` or `{ error }`.
pub async fn run(data_dir: &Path, session: &str, args: &Value, untrusted: bool) -> Value {
    let Some(request) = Request::new(&string(args.get("prompt")), &string(args.get("format")))
    else {
        return json!({ "error": REFUSED });
    };
    match create(data_dir, session, &request, untrusted).await {
        Ok(name) => json!({ "ok": true, "documents": [name] }),
        Err(e) => json!({ "error": e }),
    }
}

/// Draws the picture and keeps it with the conversation. -> its file name.
pub async fn create(
    data_dir: &Path,
    session: &str,
    request: &Request,
    untrusted: bool,
) -> Result<String, String> {
    let service = service(data_dir).ok_or(NO_KEY)?;
    // before anything is paid for
    documents::room(data_dir, session)?;
    let (bytes, ext) = draw(&service, &service.base(), request).await?;
    documents::add_image(
        data_dir,
        session,
        &request.prompt,
        (&bytes, ext),
        &format!("{} · {}", service.name(), service.model()),
        untrusted,
    )
}

/// One call, never tried again: each one may be paid for.
async fn draw(
    service: &Service,
    base: &str,
    request: &Request,
) -> Result<(Vec<u8>, &'static str), String> {
    let client = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .connect_timeout(Duration::from_secs(15))
        // the key and the description go to this address only
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| DOWN)?;
    let call = match service.provider {
        Provider::OpenAi => client
            .post(format!("{base}/images/generations"))
            .bearer_auth(&service.key)
            .json(&json!({
                "model": service.model(),
                "prompt": request.prompt,
                "n": 1,
                "quality": OPENAI_QUALITY,
                "size": match request.format {
                    "3:2" => "1536x1024",
                    "2:3" => "1024x1536",
                    _ => "1024x1024",
                },
            })),
        Provider::Gemini => client
            .post(format!("{base}/interactions"))
            .header("x-goog-api-key", &service.key)
            .header("Api-Revision", "2026-05-20")
            .json(&json!({
                "model": service.model(),
                "input": [{ "type": "text", "text": request.prompt }],
                "response_format": { "type": "image", "aspect_ratio": request.format },
                "store": false,
            })),
    };
    let mut res = call.send().await.map_err(|_| DOWN)?;
    let status = res.status().as_u16();
    let mut body: Vec<u8> = Vec::new();
    while let Some(part) = res.chunk().await.map_err(|_| DOWN)? {
        if body.len() + part.len() > MAX_ANSWER {
            return Err(NO_IMAGE.to_owned());
        }
        body.extend_from_slice(&part);
    }
    let answer: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    if status != 200 {
        return Err(refusal(status, &answer).to_owned());
    }
    let data = match service.provider {
        Provider::OpenAi => answer["data"][0]["b64_json"].as_str(),
        Provider::Gemini => gemini_image(&answer),
    };
    let bytes = data
        .and_then(|d| base64::engine::general_purpose::STANDARD.decode(d).ok())
        .filter(|b| b.len() <= MAX_IMAGE)
        .ok_or(NO_IMAGE)?;
    // what the bytes are, not what the service says
    let ext = kind_of(&bytes).ok_or(NO_IMAGE)?;
    Ok((bytes, ext))
}

/// The last picture of the model's own steps.
fn gemini_image(answer: &Value) -> Option<&str> {
    answer["steps"]
        .as_array()?
        .iter()
        .filter(|s| s["type"] == "model_output")
        .filter_map(|s| s["content"].as_array())
        .flatten()
        .filter(|c| c["type"] == "image")
        .filter_map(|c| c["data"].as_str())
        .next_back()
}

fn kind_of(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if b.len() > 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// A refusal of the service, as a sentence for the user.
fn refusal(status: u16, answer: &Value) -> &'static str {
    // Gemini may wrap its error in a list
    let e = if answer.is_array() {
        &answer[0]["error"]
    } else {
        &answer["error"]
    };
    let said = e.to_string().to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| said.contains(w));
    match status {
        403 if has(&["must be verified", "verify organization"]) => VERIFY,
        _ if has(&["insufficient_quota", "billing", "resource_exhausted"]) => LIMIT,
        401 | 403 => BAD_KEY,
        _ if has(&["api_key_invalid", "api key not valid", "invalid_api_key"]) => BAD_KEY,
        402 | 429 => LIMIT,
        _ if has(&["moderation_blocked", "image_generation_user_error"]) => REFUSED,
        400 if has(&["safety", "prohibited", "blocked"]) => REFUSED,
        408 | 500.. => DOWN,
        _ => NO_IMAGE,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::sync::{Arc, Mutex};

    const S: &str = "2026-01-01-101010-abcd";
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nessai";
    const JPEG: &[u8] = b"\xFF\xD8\xFF\xE0essai";

    fn b64(b: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(b)
    }

    pub(crate) fn openai_answer() -> String {
        json!({ "data": [{ "b64_json": b64(PNG) }] }).to_string()
    }

    /// An HTTP server on this computer that gives `answer(request)`. -> (address, the requests received)
    pub(crate) fn fake(
        answer: impl Fn(&str) -> (u16, String) + Send + 'static,
    ) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { continue };
                let (mut got, mut buf) = (Vec::new(), [0u8; 8192]);
                loop {
                    let n = s.read(&mut buf).unwrap_or(0);
                    got.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&got).into_owned();
                    let whole = text.split_once("\r\n\r\n").is_some_and(|(head, _)| {
                        let len = head
                            .lines()
                            .find_map(|l| {
                                l.to_lowercase()
                                    .strip_prefix("content-length:")?
                                    .trim()
                                    .parse()
                                    .ok()
                            })
                            .unwrap_or(0usize);
                        got.len() >= head.len() + 4 + len
                    });
                    if n == 0 || whole {
                        break;
                    }
                }
                let request = String::from_utf8_lossy(&got).into_owned();
                let (status, body) = answer(&request);
                log.lock().unwrap().push(request);
                let _ = write!(
                    s,
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        (base, seen)
    }

    fn cat(format: &str) -> Request {
        Request::new("un chat roux", format).unwrap()
    }

    fn with(provider: Provider) -> Service {
        Service {
            provider,
            key: "cle-essai".to_owned(),
        }
    }

    async fn drawn(
        provider: Provider,
        status: u16,
        body: String,
    ) -> Result<(Vec<u8>, &'static str), String> {
        let (base, _) = fake(move |_| (status, body.clone()));
        draw(&with(provider), &base, &cat("")).await
    }

    #[test]
    fn takes_one_request_out_of_an_answer() {
        let (text, r) =
            take("Voici.\n[[CREER_IMAGE: un chat | roux | paysage]] [[CREER_IMAGE: un chien]]");
        assert_eq!(text, "Voici.");
        let r = r.unwrap();
        assert_eq!((r.prompt.as_str(), r.format), ("un chat | roux", "3:2"));
        assert_eq!(
            take("[[CREER_IMAGE: un chat]]").1,
            Some(Request::new("un chat", "carré").unwrap())
        );
        assert_eq!(take("[[CREER_IMAGE: ]]"), (String::new(), None));
        // the wiki mark of a picture is only text
        assert_eq!(take("[[Image:chat.png]]").1, None);
    }

    #[test]
    fn picks_the_service_from_the_saved_keys() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert!(service(d).is_none());
        assert!(orders(d).contains("ajouter une clé OpenAI ou Gemini"));
        crate::keys::save_key(d, "GEMINI_API_KEY", "g");
        assert_eq!(service(d).unwrap().name(), "Gemini");
        crate::keys::save_key(d, "OPENAI_API_KEY", "o");
        assert_eq!(service(d).unwrap().name(), "OpenAI");
        assert!(orders(d).contains("CREER_IMAGE"));
    }

    #[tokio::test]
    async fn asks_openai_for_one_picture() {
        let (base, seen) = fake(|_| (200, openai_answer()));
        let r = draw(&with(Provider::OpenAi), &base, &cat("portrait")).await;
        assert_eq!(r, Ok((PNG.to_vec(), "png")));
        let sent = seen.lock().unwrap().join("");
        assert!(sent.starts_with("POST /images/generations "), "{sent}");
        assert!(sent
            .to_lowercase()
            .contains("authorization: bearer cle-essai"));
        let body: Value = serde_json::from_str(sent.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(body["model"], OPENAI_MODEL);
        assert_eq!(body["size"], "1024x1536");
        assert_eq!(body["n"], 1);
        assert_eq!(body["prompt"], "un chat roux");
    }

    #[tokio::test]
    async fn asks_gemini_and_trusts_the_bytes_only() {
        let answer = json!({ "status": "completed", "steps": [
            { "type": "thought", "content": [{ "type": "image", "data": b64(b"brouillon") }] },
            { "type": "model_output", "content": [
                { "type": "text", "text": "Voici" },
                { "type": "image", "mime_type": "image/png", "data": b64(JPEG) },
            ] },
        ] });
        let (base, seen) = fake(move |_| (200, answer.to_string()));
        let r = draw(&with(Provider::Gemini), &base, &cat("paysage")).await;
        assert_eq!(r, Ok((JPEG.to_vec(), "jpg")));
        let sent = seen.lock().unwrap().join("");
        assert!(sent.starts_with("POST /interactions "), "{sent}");
        assert!(sent.to_lowercase().contains("x-goog-api-key: cle-essai"));
        let body: Value = serde_json::from_str(sent.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(body["model"], GEMINI_MODEL);
        assert_eq!(body["response_format"]["aspect_ratio"], "3:2");
    }

    #[tokio::test]
    async fn says_clearly_why_there_is_no_picture() {
        use Provider::{Gemini, OpenAi};
        for (provider, status, body, said) in [
            (
                OpenAi,
                401,
                r#"{"error":{"code":"invalid_api_key"}}"#,
                BAD_KEY,
            ),
            (
                OpenAi,
                429,
                r#"{"error":{"code":"insufficient_quota"}}"#,
                LIMIT,
            ),
            (
                OpenAi,
                400,
                r#"{"error":{"code":"billing_hard_limit_reached"}}"#,
                LIMIT,
            ),
            (
                OpenAi,
                400,
                r#"{"error":{"type":"image_generation_user_error","code":"moderation_blocked"}}"#,
                REFUSED,
            ),
            (
                OpenAi,
                403,
                r#"{"error":{"message":"Your organization must be verified to use the model"}}"#,
                VERIFY,
            ),
            (OpenAi, 503, "", DOWN),
            (OpenAi, 302, "", NO_IMAGE),
            (
                Gemini,
                400,
                r#"[{"error":{"message":"API key not valid. Please pass a valid API key."}}]"#,
                BAD_KEY,
            ),
            (
                Gemini,
                429,
                r#"{"error":{"status":"RESOURCE_EXHAUSTED"}}"#,
                LIMIT,
            ),
            (
                Gemini,
                400,
                r#"{"error":{"message":"Blocked by safety settings"}}"#,
                REFUSED,
            ),
            (Gemini, 200, r#"{"status":"failed","steps":[]}"#, NO_IMAGE),
        ] {
            let r = drawn(provider, status, body.to_owned()).await;
            assert_eq!(r, Err(said.to_owned()), "{provider:?} {status} {body}");
        }
        let gone = draw(&with(OpenAi), "http://127.0.0.1:1", &cat("")).await;
        assert_eq!(gone, Err(DOWN.to_owned()));
    }

    #[tokio::test]
    async fn refuses_what_is_not_a_picture() {
        for bad in [
            b64(b"<svg onload=alert(1)>"),
            b64(b"<!doctype html>"),
            b64(b"RIFF1234WAVEfmt "),
            "pas du base64 !".to_owned(),
            String::new(),
        ] {
            let body = json!({ "data": [{ "b64_json": bad }] }).to_string();
            let r = drawn(Provider::OpenAi, 200, body).await;
            assert_eq!(r, Err(NO_IMAGE.to_owned()));
        }
        let huge = drawn(Provider::OpenAi, 200, " ".repeat(MAX_ANSWER + 1)).await;
        assert_eq!(huge, Err(NO_IMAGE.to_owned()));
        assert_eq!(kind_of(b"RIFF1234WEBPVP8 "), Some("webp"));
    }

    #[tokio::test]
    async fn without_a_key_says_what_to_add() {
        let dir = tempfile::tempdir().unwrap();
        let r = run(dir.path(), S, &cat("").args(), false).await;
        assert_eq!(r["error"], NO_KEY);
    }
}
