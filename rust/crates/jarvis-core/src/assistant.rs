// Screen captures and photos sent to the AI (#163, #304): which models read an image, which windows
// are private, and the launcher's capture checked. Port of assistant.js (without the in-memory shot
// store, which belongs to the desktop host, #607).

use regex::Regex;
use serde_json::{json, Value};

use crate::chain;

pub const NO_IMAGE_MODEL: &str = "Aucune IA de ta liste « Conversation et synthèses » ne sait lire les images : ajoute un modèle qui les accepte (Gemini, par exemple) dans les réglages (Intelligence artificielle).";
pub const PRIVATE_WINDOW: &str = "Cette fenêtre semble privée (gestionnaire de mots de passe ou navigation privée) : Jarvis ne l'envoie pas à l'IA.";

fn re(pattern: &str) -> &'static Regex {
    crate::regex_once::optional_regex(pattern).unwrap()
}

/// true, false, or None when unknown (the model is then tried; the service says if it refuses the image).
pub fn accepts_images(provider: &str, model: &str) -> Option<bool> {
    let m = if model.is_empty() {
        chain::chat_defaults(provider)
            .first()
            .copied()
            .unwrap_or("")
            .to_lowercase()
    } else {
        model.to_lowercase()
    };
    match provider {
        "gemini" => Some(!re(r"gemma-3-1b|embedding|tts|audio").is_match(&m)),
        "anthropic" => Some(true),
        "openai" => {
            if m.is_empty() {
                Some(true)
            } else {
                // "o1-mini" is refused, "o1-preview" is not: a lookahead would say it, Rust's regex has none.
                Some(
                    re(r"^(gpt-4o|gpt-4\.1|gpt-4\.5|gpt-5|o3|o4|chatgpt-4o)").is_match(&m)
                        || (m.starts_with("o1") && !m.starts_with("o1-mini")),
                )
            }
        }
        "groq" => Some(re(r"llama-4|vision|scout|maverick").is_match(&m)),
        "mistral" => {
            if m.is_empty() {
                Some(true)
            } else {
                Some(
                    !re(r"codestral|devstral|magistral|nemo|tiny|voxtral|ministral-(3b|8b)")
                        .is_match(&m),
                )
            }
        }
        "ollama" | "openrouter" | "custom" => {
            if m.is_empty() {
                return None;
            }
            if re(r"vision|llava|-vl\b|vl-|pixtral|gemma-?3|gemini|claude|gpt-4o|gpt-4\.1|gpt-5|llama-4|llama3\.2-vision|minicpm-v|moondream|qwen2\.5-vl|qwen3-vl").is_match(&m)
            {
                Some(true)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// The chat list without the models known to refuse images.
pub fn image_chain(items: &[Value]) -> Vec<Value> {
    items
        .iter()
        .filter(|it| {
            accepts_images(
                it.get("provider").and_then(Value::as_str).unwrap_or(""),
                it.get("model").and_then(Value::as_str).unwrap_or(""),
            ) != Some(false)
        })
        .cloned()
        .collect()
}

fn private_apps() -> &'static Regex {
    re(
        r"(?i)^(keepass(xc)?|bitwarden|1password|lastpass|dashlane|enpass|nordpass|roboform|keeper(password)?|protonpass|proton pass)$",
    )
}

fn private_titles() -> &'static Regex {
    re(
        r"(?i)inprivate|incognito|navigation privée|private browsing|fenêtre privée|keepass|bitwarden|1password",
    )
}

pub fn private_window(title: &str, app: &str) -> bool {
    private_apps().is_match(app.trim()) || private_titles().is_match(title)
}

/// The launcher's answer, checked: the capture, or the reason it cannot be used.
pub fn shot_from(b: &Value) -> Value {
    let image = b.get("image").and_then(Value::as_str).unwrap_or("");
    let error = b.get("error").and_then(Value::as_str).unwrap_or("");
    if !error.is_empty() || image.is_empty() {
        let message = if error.is_empty() {
            "La capture d'écran a échoué."
        } else {
            error
        };
        return json!({ "error": message });
    }
    if !re(r"^[A-Za-z0-9+/=]{100,}$").is_match(image) {
        return json!({ "error": "La capture d'écran est illisible." });
    }
    let title = b.get("title").and_then(Value::as_str).unwrap_or("");
    let app = b.get("app").and_then(Value::as_str).unwrap_or("");
    if private_window(title, app) {
        return json!({ "error": PRIVATE_WINDOW });
    }
    json!({ "image": image, "title": title, "app": app })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_which_models_read_an_image() {
        assert_eq!(accepts_images("anthropic", ""), Some(true));
        assert_eq!(accepts_images("gemini", "gemini-flash-latest"), Some(true));
        assert_eq!(accepts_images("gemini", "gemma-3-1b-it"), Some(false));
        assert_eq!(accepts_images("openai", "o1-mini"), Some(false));
        assert_eq!(accepts_images("openai", "o1-preview"), Some(true));
        assert_eq!(accepts_images("openai", "gpt-4o-mini"), Some(true));
        assert_eq!(accepts_images("groq", "openai/gpt-oss-120b"), Some(false));
        assert_eq!(accepts_images("ollama", "llava:13b"), Some(true));
        assert_eq!(accepts_images("ollama", "mistral:7b"), None);
        assert_eq!(accepts_images("inconnu", "x"), None);
    }

    #[test]
    fn keeps_the_models_that_may_read_images() {
        let items = vec![
            json!({ "provider": "groq", "model": "openai/gpt-oss-120b" }),
            json!({ "provider": "gemini", "model": "gemini-flash-latest" }),
        ];
        let kept = image_chain(&items);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0]["provider"], "gemini");
    }

    #[test]
    fn refuses_a_private_window() {
        assert!(private_window("", "Bitwarden"));
        assert!(private_window(
            "Nouvelle fenêtre de navigation privée",
            "Firefox"
        ));
        assert!(!private_window("Documentation — Firefox", "Firefox"));
    }

    #[test]
    fn checks_the_capture() {
        assert!(shot_from(&json!({ "error": "raté" }))["error"]
            .as_str()
            .unwrap()
            .contains("raté"));
        assert!(shot_from(&json!({ "image": "court" }))["error"]
            .as_str()
            .unwrap()
            .contains("illisible"));
        let long = "a".repeat(120);
        let shot = shot_from(&json!({ "image": long, "title": "Notes", "app": "Notes" }));
        assert_eq!(shot["app"], "Notes");
        assert!(
            shot_from(&json!({ "image": long, "app": "1Password" }))["error"]
                .as_str()
                .unwrap()
                .contains("privée")
        );
    }
}
