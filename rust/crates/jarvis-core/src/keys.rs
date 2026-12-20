use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// Reads MES_CLES.txt with the same tolerance as server.js readKeys().
pub fn read_keys(data_dir: &Path) -> HashMap<String, String> {
    let mut keys = HashMap::new();
    let path = data_dir.join("MES_CLES.txt");
    let Ok(text) = fs::read_to_string(path) else {
        return keys;
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    for raw in text.split('\n') {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(i) = line.find('=') else {
            continue;
        };
        let name = line[..i].trim();
        let mut value = line[i + 1..].trim();
        if value.starts_with(['"', '\'']) {
            value = &value[1..];
        }
        if value.ends_with(['"', '\'']) {
            value = &value[..value.len() - 1];
        }
        if !value.is_empty() {
            keys.insert(name.to_owned(), value.to_owned());
        }
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bom_comments_quotes_and_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("MES_CLES.txt"),
            "\u{feff}# private\n\nGEMINI_API_KEY = \"abc\"\r\nEMPTY=\nONE='x'\n# comment=no\nNO_EQUAL\nGEMINI_API_KEY=last\n",
        )
        .unwrap();
        let keys = read_keys(dir.path());
        assert_eq!(keys.get("GEMINI_API_KEY").map(String::as_str), Some("last"));
        assert_eq!(keys.get("ONE").map(String::as_str), Some("x"));
        assert!(!keys.contains_key("EMPTY"));
        assert!(!keys.contains_key("NO_EQUAL"));
    }

    #[test]
    fn missing_file_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read_keys(dir.path()).is_empty());
    }
}
