use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Mutex;

use crate::safe_file::{self, NOT_SAVED};

/// One change of MES_CLES.txt at a time.
static WRITING: Mutex<()> = Mutex::new(());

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

/// Reads the lines, lets `edit` change them, writes them back. `None`: nothing to write.
fn change(data_dir: &Path, edit: impl FnOnce(&str) -> Option<String>) -> Result<(), String> {
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let path = data_dir.join("MES_CLES.txt");
    let old = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(failed(&e)),
    };
    // a damaged file is put aside by the write: the new one starts empty
    let text = text_of(&old).unwrap_or_default();
    let Some(body) = edit(text) else {
        return Ok(());
    };
    safe_file::write(&path, body.as_bytes(), |old| text_of(old).is_some()).map_err(|e| failed(&e))
}

fn failed(e: &std::io::Error) -> String {
    eprintln!("[Nemos] Clés : enregistrement impossible ({e})");
    NOT_SAVED.to_owned()
}

/// `None` when it is not text: a power cut can leave a file full of zeros.
fn text_of(bytes: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(bytes).ok()?;
    (!text.contains('\0')).then(|| text.strip_prefix('\u{feff}').unwrap_or(text))
}

/// Writes one key in MES_CLES.txt, the same way server.js saveKey() does: an existing line is
/// replaced in place, an empty file gets the header, and anything else is appended.
pub fn save_key(data_dir: &Path, name: &str, value: &str) -> Result<(), String> {
    change(data_dir, |text| {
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
                    "# Clés de Nemos — fichier privé".to_owned(),
                    format!("{name}={value}"),
                ];
            } else {
                out.push(format!("{name}={value}"));
            }
        }
        Some(out.join("\n") + "\n")
    })
}

/// Removes one key from MES_CLES.txt, like server.js removeKey().
pub fn remove_key(data_dir: &Path, name: &str) -> Result<(), String> {
    change(data_dir, |text| {
        let prefix = format!("{name}=");
        let kept: Vec<&str> = text.lines().filter(|l| !l.starts_with(&prefix)).collect();
        if kept.len() == text.lines().count() {
            return None;
        }
        let mut body = kept.join("\n");
        if !body.is_empty() {
            body.push('\n');
        }
        Some(body)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::safe_file::testing::*;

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
        save_key(dir.path(), "GEMINI_API_KEY", "one").unwrap();
        assert_eq!(
            read_keys(dir.path())
                .get("GEMINI_API_KEY")
                .map(String::as_str),
            Some("one")
        );
        save_key(dir.path(), "GEMINI_API_KEY", "two").unwrap();
        assert_eq!(
            read_keys(dir.path())
                .get("GEMINI_API_KEY")
                .map(String::as_str),
            Some("two")
        );
        save_key(dir.path(), "OTHER", "x").unwrap();
        assert_eq!(read_keys(dir.path()).len(), 2);
        remove_key(dir.path(), "GEMINI_API_KEY").unwrap();
        let keys = read_keys(dir.path());
        assert!(!keys.contains_key("GEMINI_API_KEY"));
        assert_eq!(keys.get("OTHER").map(String::as_str), Some("x"));
    }

    #[test]
    fn removing_a_missing_file_or_key_is_harmless() {
        let dir = tempfile::tempdir().unwrap();
        remove_key(dir.path(), "NOPE").unwrap();
        save_key(dir.path(), "A", "1").unwrap();
        remove_key(dir.path(), "MISSING").unwrap();
        assert_eq!(
            read_keys(dir.path()).get("A").map(String::as_str),
            Some("1")
        );
    }

    #[test]
    fn a_damaged_file_is_kept_beside_the_new_one() {
        for bad in [&b"# Cl\xe9s\nGEMINI_API_KEY=one\n"[..], &[0u8; 64][..]] {
            let dir = tempfile::tempdir().unwrap();
            fs::write(dir.path().join("MES_CLES.txt"), bad).unwrap();
            let _ = save_key(dir.path(), "OTHER", "x");
            assert_eq!(read_keys(dir.path())["OTHER"], "x");
            let kept = asides(dir.path(), "MES_CLES");
            assert_eq!(kept, [String::from_utf8_lossy(bad)]);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_read_is_not_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let old = "GEMINI_API_KEY=one\n";
        let left = unreadable(&dir.path().join("MES_CLES.txt"), old, || {
            let _ = save_key(dir.path(), "OTHER", "x");
        });
        assert_eq!(left, old);
    }

    #[test]
    fn two_keys_saved_at_once_are_both_kept() {
        let dir = tempfile::tempdir().unwrap();
        std::thread::scope(|s| {
            for t in 0..4 {
                let d = dir.path();
                s.spawn(move || {
                    for i in 0..15 {
                        let _ = save_key(d, &format!("K{t}_{i}"), "x");
                    }
                });
            }
        });
        assert_eq!(read_keys(dir.path()).len(), 60);
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_write_is_told() {
        let dir = tempfile::tempdir().unwrap();
        save_key(dir.path(), "A", "1").unwrap();
        locked(dir.path(), || {
            assert_eq!(save_key(dir.path(), "B", "2"), Err(NOT_SAVED.to_owned()));
            assert_eq!(remove_key(dir.path(), "A"), Err(NOT_SAVED.to_owned()));
        });
        assert_eq!(read_keys(dir.path()).len(), 1);
    }
}
