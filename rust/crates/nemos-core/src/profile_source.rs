use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

pub const MAX_RAW: usize = 2 * 1024 * 1024;
pub const PREVIEW_CHARS: usize = 600;
const TTL_MS: i64 = 15 * 60 * 1000;
const TIMEOUT_MS: u64 = 10000;
const MAX_CHARS: usize = 20000;

pub fn html_to_text(html: &str) -> String {
    let re_comment = regex::Regex::new(r"(?s)<!--.*?-->").unwrap();
    let re_blocks = regex::Regex::new(r"(?is)<script[^>]*>.*?</script>|<style[^>]*>.*?</style>|<noscript[^>]*>.*?</noscript>|<head[^>]*>.*?</head>|<svg[^>]*>.*?</svg>").unwrap();
    let re_break = regex::Regex::new(r"(?is)</?(p|div|br|li|ul|ol|h[1-6]|tr|table|section|article|header|footer|pre|blockquote)\b[^>]*>").unwrap();
    let re_tag = regex::Regex::new(r"(?s)<[^>]+>").unwrap();
    let re_ent = regex::Regex::new(r"(?i)&(#x?[0-9a-f]+|[a-z]+);").unwrap();
    let text = re_comment.replace_all(html, " ");
    let text = re_blocks.replace_all(&text, " ");
    let text = re_break.replace_all(&text, "\n");
    let text = re_tag.replace_all(&text, " ");
    let text = re_ent.replace_all(&text, |caps: &regex::Captures| {
        let e = &caps[1];
        if let Some(rest) = e.strip_prefix('#') {
            let n = if let Some(hex) = rest.strip_prefix(['x', 'X']) {
                u32::from_str_radix(hex, 16).ok()
            } else {
                rest.parse::<u32>().ok()
            };
            return match n {
                Some(n) if n > 0 && n < 0x110000 => char::from_u32(n)
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| " ".to_owned()),
                _ => " ".to_owned(),
            };
        }
        match e.to_ascii_lowercase().as_str() {
            "amp" => "&".to_owned(),
            "lt" => "<".to_owned(),
            "gt" => ">".to_owned(),
            "quot" => "\"".to_owned(),
            "apos" => "'".to_owned(),
            "nbsp" => " ".to_owned(),
            _ => " ".to_owned(),
        }
    });
    let re_spaces = regex::Regex::new(r"[ \t\f\v\u{a0}]+").unwrap();
    let re_line = regex::Regex::new(r" *\n *").unwrap();
    let re_blank = regex::Regex::new(r"\n{2,}").unwrap();
    let text = re_spaces.replace_all(&text, " ");
    let text = re_line.replace_all(&text, "\n");
    let text = re_blank.replace_all(&text, "\n");
    text.trim().to_owned()
}

pub struct ProfileSource {
    data_dir: PathBuf,
    max_chars: usize,
}

impl ProfileSource {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
            max_chars: MAX_CHARS,
        }
    }

    fn cache_file(&self) -> PathBuf {
        self.data_dir.join("profil-source.json")
    }

    fn finish(&self, text: &str) -> Value {
        let t = text.replace("\r\n", "\n");
        let t = t.trim();
        if t.is_empty() {
            return json!({ "ok": false, "error": "Le contenu est vide." });
        }
        let chars: Vec<char> = t.chars().collect();
        let truncated = chars.len() > self.max_chars;
        let kept: String = if truncated {
            chars.into_iter().take(self.max_chars).collect()
        } else {
            t.to_owned()
        };
        json!({
            "ok": true,
            "text": kept,
            "size": kept.encode_utf16().count(),
            "truncated": truncated,
            "readAt": now_iso(),
        })
    }

    pub fn read_file(&self, raw_path: &str) -> Value {
        let mut file = raw_path.trim().to_owned();
        if file.is_empty() {
            return json!({ "ok": false, "error": "Aucun chemin de fichier renseigné." });
        }
        if file.contains('\0') {
            return json!({ "ok": false, "error": "Chemin de fichier invalide." });
        }
        if file == "~" || file.starts_with("~/") || file.starts_with("~\\") {
            if let Ok(home) = std::env::var("HOME") {
                file = format!("{home}{}", &file[1..]);
            }
        }
        let lower = file.to_ascii_lowercase();
        if !(lower.ends_with(".md")
            || lower.ends_with(".markdown")
            || lower.ends_with(".txt")
            || lower.ends_with(".text"))
        {
            return json!({ "ok": false, "error": "Le fichier doit être un .md ou un .txt." });
        }
        let path = Path::new(&file);
        let Ok(meta) = fs::metadata(path) else {
            return json!({ "ok": false, "error": "Fichier introuvable." });
        };
        if !meta.is_file() {
            return json!({ "ok": false, "error": "Ce chemin n'est pas un fichier." });
        }
        if meta.len() as usize > MAX_RAW {
            return json!({ "ok": false, "error": "Fichier trop volumineux." });
        }
        match fs::read_to_string(path) {
            Ok(raw) => self.finish(&raw),
            Err(_) => json!({ "ok": false, "error": "Impossible de lire le fichier." }),
        }
    }

    fn load_disk(&self, url: &str) -> Option<Value> {
        let text = fs::read_to_string(self.cache_file()).ok()?;
        let value: Value = serde_json::from_str(&text).ok()?;
        if value.get("url").and_then(Value::as_str) == Some(url)
            && value
                .get("text")
                .and_then(Value::as_str)
                .is_some_and(|t| !t.is_empty())
        {
            Some(value)
        } else {
            None
        }
    }

    pub async fn download(&self, url: &str) -> Value {
        let valid = regex::Regex::new(r"(?i)^https?://[^\s]{3,}$")
            .map(|re| re.is_match(url))
            .unwrap_or(false);
        if !valid {
            return json!({ "ok": false, "error": "Adresse invalide : seules les adresses http et https sont acceptées." });
        }
        let client = match reqwest::Client::builder()
            .timeout(Duration::from_millis(TIMEOUT_MS))
            .build()
        {
            Ok(c) => c,
            Err(_) => return json!({ "ok": false, "error": "Adresse injoignable." }),
        };
        let res = match client
            .get(url)
            .header(
                "Accept",
                "text/markdown, text/plain, text/html;q=0.8, */*;q=0.5",
            )
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                if e.is_timeout() {
                    return json!({ "ok": false, "error": "Délai dépassé : l'adresse ne répond pas." });
                }
                return json!({ "ok": false, "error": "Adresse injoignable." });
            }
        };
        if !res.status().is_success() {
            return json!({ "ok": false, "error": format!("Erreur HTTP {}", res.status().as_u16()) });
        }
        let header = |res: &reqwest::Response, name: &str| -> String {
            res.headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_owned()
        };
        let content_length = header(&res, "content-length");
        let content_type = header(&res, "content-type").to_ascii_lowercase();
        if content_length.parse::<usize>().unwrap_or(0) > MAX_RAW {
            return json!({ "ok": false, "error": "Page trop volumineuse." });
        }
        let body = match res.text().await {
            Ok(t) => t.chars().take(MAX_RAW).collect::<String>(),
            Err(_) => return json!({ "ok": false, "error": "Adresse injoignable." }),
        };
        let looks_html = content_type.contains("html")
            || (!(content_type.contains("text/plain") || content_type.contains("text/markdown"))
                && regex::Regex::new(r"(?i)^\s*(<!doctype html|<html)")
                    .map(|re| re.is_match(&body))
                    .unwrap_or(false));
        if looks_html {
            self.finish(&html_to_text(&body))
        } else {
            self.finish(&body)
        }
    }

    pub async fn read_url(&self, url: &str, force: bool) -> Value {
        let url = url.trim();
        if url.is_empty() {
            return json!({ "ok": false, "error": "Aucune adresse renseignée." });
        }
        let cached = self.load_disk(url);
        let now = now_ms();
        if let Some(c) = &cached {
            let at = c.get("at").and_then(Value::as_i64).unwrap_or(0);
            if !force && now - at < TTL_MS {
                let text = c.get("text").and_then(Value::as_str).unwrap_or("");
                return json!({
                    "ok": true,
                    "text": text,
                    "size": text.encode_utf16().count(),
                    "truncated": false,
                    "readAt": c.get("readAt").cloned().unwrap_or(Value::String(String::new())),
                });
            }
        }
        let r = self.download(url).await;
        if r.get("ok") == Some(&Value::Bool(true)) {
            let text = r.get("text").and_then(Value::as_str).unwrap_or("");
            let read_at = r.get("readAt").and_then(Value::as_str).unwrap_or("");
            let _ = fs::create_dir_all(&self.data_dir);
            let _ = fs::write(
                self.cache_file(),
                json!({ "url": url, "text": text, "readAt": read_at, "at": now }).to_string(),
            );
            return r;
        }
        if let Some(c) = cached {
            let text = c.get("text").and_then(Value::as_str).unwrap_or("");
            let mut out = json!({
                "ok": true,
                "stale": true,
                "error": r.get("error").cloned().unwrap_or(Value::String(String::new())),
                "text": text,
                "size": text.encode_utf16().count(),
                "truncated": false,
                "readAt": c.get("readAt").cloned().unwrap_or(Value::String(String::new())),
            });
            out["at"] = json!(now);
            return out;
        }
        r
    }

    pub async fn read(&self, st: &Value, force: bool) -> Value {
        match st
            .get("profileSource")
            .and_then(Value::as_str)
            .unwrap_or("text")
        {
            "file" => self.read_file(st.get("profileFile").and_then(Value::as_str).unwrap_or("")),
            "url" => {
                self.read_url(
                    st.get("profileUrl").and_then(Value::as_str).unwrap_or(""),
                    force,
                )
                .await
            }
            _ => json!({ "ok": false, "error": "Aucune source externe choisie." }),
        }
    }

    pub fn prompt_text(&self, st: &Value) -> String {
        match st
            .get("profileSource")
            .and_then(Value::as_str)
            .unwrap_or("text")
        {
            "file" => {
                let r = self.read_file(st.get("profileFile").and_then(Value::as_str).unwrap_or(""));
                if r.get("ok") == Some(&Value::Bool(true)) {
                    r.get("text")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned()
                } else {
                    String::new()
                }
            }
            "url" => {
                let url = st
                    .get("profileUrl")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if url.is_empty() {
                    return String::new();
                }
                let c = self.load_disk(url);
                match c {
                    Some(c) => c
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    None => String::new(),
                }
            }
            _ => String::new(),
        }
    }

    pub fn preview(&self, r: &Value) -> Value {
        let ok = r.get("ok") == Some(&Value::Bool(true));
        let text = r.get("text").and_then(Value::as_str).unwrap_or("");
        json!({
            "ok": ok,
            "error": r.get("error").and_then(Value::as_str).unwrap_or(""),
            "stale": r.get("stale") == Some(&Value::Bool(true)),
            "size": r.get("size").and_then(Value::as_u64).unwrap_or(0),
            "truncated": r.get("truncated") == Some(&Value::Bool(true)),
            "readAt": r.get("readAt").and_then(Value::as_str).unwrap_or(""),
            "preview": if ok { text.chars().take(PREVIEW_CHARS).collect::<String>() } else { String::new() },
        })
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}
