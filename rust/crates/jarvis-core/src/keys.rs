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

/// Writes one key in MES_CLES.txt, the same way server.js saveKey() does: an existing line is
/// replaced in place, an empty file gets the header, and anything else is appended.
pub fn save_key(data_dir: &Path, name: &str, value: &str) {
    let path = data_dir.join("MES_CLES.txt");
    let _ = fs::create_dir_all(data_dir);
    let text = fs::read_to_string(&path)
        .map(|t| t.strip_prefix('\u{feff}').unwrap_or(&t).to_owned())
        .unwrap_or_default();
    let prefix = format!("{name}=");
    let mut replaced = false;
    let mut out: Vec<String> = text
        .lines()
        .map(|line| {
            if line.starts_with(&prefix) {
                replaced = true;
                format!("{name}={value}")
            } else {
                line.to_owned()
            }
        })
        .collect();
    if !replaced {
        if text.trim().is_empty() {
            out = vec![
                "# Clés de Jarvis — fichier privé".to_owned(),
                format!("{name}={value}"),
            ];
        } else {
            out.push(format!("{name}={value}"));
        }
    }
    let mut body = out.join("\n");
    body.push('\n');
    let _ = fs::write(&path, body);
}

/// Removes one key from MES_CLES.txt, like server.js removeKey().
pub fn remove_key(data_dir: &Path, name: &str) {
    let path = data_dir.join("MES_CLES.txt");
    let Ok(text) = fs::read_to_string(&path) else {
        return;
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let prefix = format!("{name}=");
    let kept: Vec<&str> = text.lines().filter(|l| !l.starts_with(&prefix)).collect();
    let mut body = kept.join("\n");
    if !body.is_empty() {
        body.push('\n');
    }
    let _ = fs::write(&path, body);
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

    #[test]
    fn saves_replaces_and_removes_a_key() {
        let dir = tempfile::tempdir().unwrap();
        save_key(dir.path(), "GEMINI_API_KEY", "one");
        assert_eq!(
            read_keys(dir.path())
                .get("GEMINI_API_KEY")
                .map(String::as_str),
            Some("one")
        );
        save_key(dir.path(), "GEMINI_API_KEY", "two");
        assert_eq!(
            read_keys(dir.path())
                .get("GEMINI_API_KEY")
                .map(String::as_str),
            Some("two")
        );
        save_key(dir.path(), "OTHER", "x");
        assert_eq!(read_keys(dir.path()).len(), 2);
        remove_key(dir.path(), "GEMINI_API_KEY");
        let keys = read_keys(dir.path());
        assert!(!keys.contains_key("GEMINI_API_KEY"));
        assert_eq!(keys.get("OTHER").map(String::as_str), Some("x"));
    }

    #[test]
    fn removing_a_missing_file_or_key_is_harmless() {
        let dir = tempfile::tempdir().unwrap();
        remove_key(dir.path(), "NOPE");
        save_key(dir.path(), "A", "1");
        remove_key(dir.path(), "MISSING");
        assert_eq!(
            read_keys(dir.path()).get("A").map(String::as_str),
            Some("1")
        );
    }
}
