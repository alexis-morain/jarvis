use regex::Regex;
use serde_json::Value;

/// JavaScript's String(value) for the JSON shapes found in Jarvis settings and files.
pub fn string(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(true)) => "true".to_owned(),
        Some(Value::Bool(false)) => String::new(),
        Some(Value::Number(n)) => {
            if n.as_f64() == Some(0.0) {
                "0".to_owned()
            } else {
                n.to_string()
            }
        }
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| match item {
                Value::Null => String::new(),
                other => string(Some(other)),
            })
            .collect::<Vec<_>>()
            .join(","),
        Some(Value::Object(_)) => "[object Object]".to_owned(),
    }
}

pub fn number(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().unwrap_or(0.0)
            }
        }
        Some(Value::Bool(true)) => 1.0,
        _ => 0.0,
    }
}

pub fn number_or(value: &Value, fallback: f64) -> f64 {
    let n = number(Some(value));
    if n.is_nan() {
        fallback
    } else {
        n
    }
}

pub fn truncate_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

pub fn truncate_bytes(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

pub fn slice_chars(text: &str, start: usize, len: usize) -> String {
    text.chars().skip(start).take(len).collect()
}

pub fn collapse_spaces(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Same normal form as Node in memory.js / history-search.js: lower case, accents removed, punctuation to spaces.
pub fn norm_text(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    let lowered = text.to_lowercase();
    let plain: String = lowered
        .nfd()
        .filter(|c| {
            use unicode_general_category::{get_general_category, GeneralCategory};
            !matches!(
                get_general_category(*c),
                GeneralCategory::NonspacingMark
                    | GeneralCategory::SpacingMark
                    | GeneralCategory::EnclosingMark
            )
        })
        .collect();
    let mut out = String::new();
    let mut last_space = true;
    for c in plain.chars() {
        use unicode_general_category::{get_general_category, GeneralCategory};
        let cat = get_general_category(c);
        let keep = matches!(
            cat,
            GeneralCategory::UppercaseLetter
                | GeneralCategory::LowercaseLetter
                | GeneralCategory::TitlecaseLetter
                | GeneralCategory::ModifierLetter
                | GeneralCategory::OtherLetter
                | GeneralCategory::DecimalNumber
                | GeneralCategory::LetterNumber
                | GeneralCategory::OtherNumber
                | GeneralCategory::NonspacingMark
                | GeneralCategory::SpacingMark
                | GeneralCategory::EnclosingMark
        );
        if keep {
            out.push(c);
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_owned()
}

pub fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid static regex")
}

pub fn valid_model(value: &str) -> bool {
    Regex::new(r"(?i)^[a-z0-9][a-z0-9._:/@-]{1,120}$")
        .expect("valid model regex")
        .is_match(value)
}

pub fn valid_url(value: &str) -> bool {
    let trimmed = value.trim();
    Regex::new(r#"(?i)^https?://[^\s"'<>]{3,300}$"#)
        .expect("valid url regex")
        .is_match(trimmed)
}

pub fn clean_url(value: &str) -> String {
    let trimmed = value.trim();
    if valid_url(trimmed) {
        trimmed.trim_end_matches('/').to_owned()
    } else {
        String::new()
    }
}

pub fn is_plain_object(value: &Value) -> bool {
    value.is_object()
}
