use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use unicode_general_category::{get_general_category, GeneralCategory};
use unicode_normalization::UnicodeNormalization;

pub const MAX_WORDS: usize = 300;
pub const MAX_SNIPPETS: usize = 100;
pub const MAX_WORD: usize = 60;
pub const MAX_TRIGGER: usize = 60;
pub const MAX_TEXT: usize = 5000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dictionary {
    pub words: Vec<String>,
    pub snippets: Vec<Snippet>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    pub trigger: String,
    pub text: String,
}

fn js_string(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(false)) => String::new(),
        Some(Value::Bool(true)) => "true".to_owned(),
        Some(Value::Number(n)) => {
            if n.as_f64() == Some(0.0) {
                String::new()
            } else {
                n.to_string()
            }
        }
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| match item {
                Value::Null => String::new(),
                other => js_string(Some(other)),
            })
            .collect::<Vec<_>>()
            .join(","),
        Some(Value::Object(_)) => "[object Object]".to_owned(),
    }
}

fn collapse_spaces(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn is_mark(c: char) -> bool {
    matches!(
        get_general_category(c),
        GeneralCategory::NonspacingMark
            | GeneralCategory::SpacingMark
            | GeneralCategory::EnclosingMark
    )
}

fn is_letter_or_number(c: char) -> bool {
    use GeneralCategory::*;
    matches!(
        get_general_category(c),
        UppercaseLetter
            | LowercaseLetter
            | TitlecaseLetter
            | ModifierLetter
            | OtherLetter
            | DecimalNumber
            | LetterNumber
            | OtherNumber
    )
}

/// Same normal form as public/dictionary.js: NFD, marks removed, lower case, letters and digits only.
pub fn norm(text: &str) -> Vec<String> {
    let without_marks: String = text.nfd().filter(|c| !is_mark(*c)).collect();
    let lower = without_marks.to_lowercase();
    let mut out = Vec::new();
    let mut current = String::new();
    for c in lower.chars() {
        if is_letter_or_number(c) {
            current.push(c);
        } else if !current.is_empty() {
            out.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

pub fn sanitize(raw: &Value) -> Dictionary {
    let object = raw.as_object();
    let words_raw = object
        .and_then(|o| o.get("words"))
        .and_then(Value::as_array);
    let mut words = Vec::new();
    let mut seen_words = HashSet::new();
    for item in words_raw.into_iter().flatten() {
        let text = collapse_spaces(&js_string(Some(item)));
        let text = truncate_chars(&text, MAX_WORD);
        if text.is_empty() || !seen_words.insert(text.to_lowercase()) {
            continue;
        }
        words.push(text);
        if words.len() >= MAX_WORDS {
            break;
        }
    }

    let snippets_raw = object
        .and_then(|o| o.get("snippets"))
        .and_then(Value::as_array);
    let mut snippets = Vec::new();
    let mut seen_snippets = HashSet::new();
    for item in snippets_raw.into_iter().flatten() {
        let trigger = collapse_spaces(&js_string(item.get("trigger")));
        let trigger = truncate_chars(&trigger, MAX_TRIGGER);
        let text = truncate_chars(&js_string(item.get("text")), MAX_TEXT);
        let key = norm(&trigger).join(" ");
        if key.is_empty() || text.trim().is_empty() || !seen_snippets.insert(key) {
            continue;
        }
        snippets.push(Snippet { trigger, text });
        if snippets.len() >= MAX_SNIPPETS {
            break;
        }
    }

    Dictionary { words, snippets }
}

impl Dictionary {
    pub fn read(data_dir: &Path) -> Self {
        let path = data_dir.join("dictionnaire.json");
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        match serde_json::from_str::<Value>(&text) {
            Ok(raw) => sanitize(&raw),
            Err(_) => Self::default(),
        }
    }

    pub fn save(data_dir: &Path, raw: &Value) -> io::Result<Self> {
        let clean = sanitize(raw);
        fs::create_dir_all(data_dir)?;
        let text = serde_json::to_string_pretty(&clean).map_err(io::Error::other)?;
        fs::write(data_dir.join("dictionnaire.json"), text)?;
        Ok(clean)
    }

    pub fn words_hint(&self) -> String {
        if self.words.is_empty() {
            String::new()
        } else {
            format!(
                "Mots, noms et sigles à orthographier exactement ainsi quand tu les entends : {}.",
                self.words.join(", ")
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sanitizes_words_and_snippets_like_node() {
        let raw = json!({
            "words": [" Notion ", "notion", "", "RGPD"],
            "snippets": [
                { "trigger": "Mon  Lien", "text": "x" },
                { "trigger": "mon lien", "text": "dup" },
                { "trigger": "?!", "text": "no word" },
                { "trigger": "vide", "text": "  " }
            ]
        });
        let saved = sanitize(&raw);
        assert_eq!(saved.words, vec!["Notion", "RGPD"]);
        assert_eq!(
            saved.snippets,
            vec![Snippet {
                trigger: "Mon Lien".to_owned(),
                text: "x".to_owned()
            }]
        );
    }

    #[test]
    fn normalizes_accents_case_and_punctuation() {
        assert_eq!(norm("Voici MON LIEN."), vec!["voici", "mon", "lien"]);
        assert_eq!(norm("Ça va"), vec!["ca", "va"]);
        assert_eq!(norm("Été 2026 !"), vec!["ete", "2026"]);
    }

    #[test]
    fn enforces_limits_and_keeps_order() {
        let words: Vec<String> = (0..(MAX_WORDS + 5)).map(|i| format!("w{i}")).collect();
        let saved = sanitize(&json!({ "words": words }));
        assert_eq!(saved.words.len(), MAX_WORDS);

        let many = "x".repeat(MAX_TEXT + 10);
        let saved = sanitize(&json!({ "snippets": [{ "trigger": "t", "text": many }] }));
        assert_eq!(saved.snippets[0].text.len(), MAX_TEXT);

        let long_word = "a".repeat(MAX_WORD + 10);
        let saved = sanitize(&json!({ "words": [long_word] }));
        assert_eq!(saved.words[0].len(), MAX_WORD);
    }

    #[test]
    fn read_and_save_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Dictionary::read(dir.path()), Dictionary::default());
        let clean = Dictionary::save(
            dir.path(),
            &json!({ "words": [" Notion ", "notion"], "snippets": [{ "trigger": "Sig", "text": "Cordialement" }] }),
        )
        .unwrap();
        assert_eq!(Dictionary::read(dir.path()), clean);
        let file = fs::read_to_string(dir.path().join("dictionnaire.json")).unwrap();
        assert_eq!(
            file,
            "{\n  \"words\": [\n    \"Notion\"\n  ],\n  \"snippets\": [\n    {\n      \"trigger\": \"Sig\",\n      \"text\": \"Cordialement\"\n    }\n  ]\n}"
        );
        assert!(clean.words_hint().contains("Notion"));
    }

    #[test]
    fn invalid_file_reads_as_empty() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("dictionnaire.json"), "{not json").unwrap();
        assert_eq!(Dictionary::read(dir.path()), Dictionary::default());
        fs::write(dir.path().join("dictionnaire.json"), "[1,2]").unwrap();
        assert_eq!(Dictionary::read(dir.path()), Dictionary::default());
    }

    #[test]
    fn non_object_body_is_empty() {
        assert_eq!(sanitize(&json!(null)), Dictionary::default());
        assert_eq!(sanitize(&json!([])), Dictionary::default());
        assert_eq!(sanitize(&json!("text")), Dictionary::default());
    }
}
