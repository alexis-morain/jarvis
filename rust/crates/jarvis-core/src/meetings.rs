// Meeting notes: the notes folder and the read-only listing (meetings.js). Recording, transcription,
// the live stream and the AI summary are not here yet (#604).

use std::path::{Path, PathBuf};

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::js::string;

fn id_re() -> &'static Regex {
    crate::regex_once::optional_regex(r"^[0-9A-Za-z-]{5,60}$").unwrap()
}

/// The folder chosen by the user ("" = the default one), kept in dossier-notes.json.
pub fn custom_dir(data_dir: &Path) -> String {
    std::fs::read_to_string(data_dir.join("dossier-notes.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.get("dir").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_default()
}

/// The folder actually used: the chosen one when it exists, else <data>/reunions. Returns it with the
/// raw chosen folder (kept even when it is missing, so the page can say so).
pub fn folder(data_dir: &Path) -> (PathBuf, String) {
    let default = data_dir.join("reunions");
    let custom = custom_dir(data_dir);
    if !custom.is_empty() {
        let p = PathBuf::from(&custom);
        if p.is_absolute() && p.is_dir() {
            return (p, custom);
        }
    }
    (default, custom)
}

/// The notes folder as the page shows it (meetings.js `folderInfo`).
pub fn folder_info(data_dir: &Path) -> Value {
    let (dir, custom) = folder(data_dir);
    let default = data_dir.join("reunions");
    let mut count = 0usize;
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if id_re().is_match(&name) && dir.join(&name).join("reunion.json").exists() {
                count += 1;
            }
        }
    }
    let is_default = dir == default;
    // The chosen folder is kept even when it is missing, so the page can say so.
    let missing = !custom.is_empty() && dir.as_os_str() != std::ffi::OsStr::new(custom.as_str());
    json!({
        "dir": dir.to_string_lossy(),
        "defaultDir": default.to_string_lossy(),
        "custom": custom,
        "isDefault": is_default,
        "missing": missing,
        "count": count,
    })
}

/// One note, or nothing when the id or the file is bad.
pub fn read(data_dir: &Path, id: &str) -> Option<Value> {
    if !id_re().is_match(id) {
        return None;
    }
    let (dir, _) = folder(data_dir);
    let text = std::fs::read_to_string(dir.join(id).join("reunion.json")).ok()?;
    serde_json::from_str::<Value>(&text).ok()
}

/// A JavaScript falsy value: undefined, null, "", 0 or false.
fn truthy(v: Option<&Value>) -> Option<&Value> {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => None,
        Some(Value::String(s)) if s.is_empty() => None,
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => None,
        Some(v) => Some(v),
    }
}

/// A key is written only when the value is not undefined, like JSON.stringify does.
fn put(out: &mut Map<String, Value>, key: &str, value: Option<&Value>) {
    if let Some(v) = value {
        out.insert(key.to_owned(), v.clone());
    }
}

/// The short form the list shows.
fn summary(m: &Value) -> Value {
    let mut out = Map::new();
    put(&mut out, "id", m.get("id"));
    put(&mut out, "title", m.get("title"));
    put(&mut out, "eventId", m.get("eventId"));
    put(
        &mut out,
        "createdAt",
        truthy(m.get("createdAt")).or_else(|| truthy(m.get("startedAt"))),
    );
    put(&mut out, "startedAt", m.get("startedAt"));
    put(&mut out, "endedAt", m.get("endedAt"));
    put(&mut out, "status", m.get("status"));
    out.insert(
        "engines".to_owned(),
        truthy(m.get("engines"))
            .cloned()
            .unwrap_or_else(|| json!([])),
    );
    out.insert(
        "engineHosts".to_owned(),
        truthy(m.get("engineHosts"))
            .cloned()
            .unwrap_or_else(|| json!([])),
    );
    out.insert(
        "chunks".to_owned(),
        json!(m
            .get("chunks")
            .and_then(Value::as_array)
            .map_or(0, Vec::len)),
    );
    out.insert(
        "hasSummary".to_owned(),
        json!(truthy(m.get("summary")).is_some()),
    );
    out.insert(
        "attendees".to_owned(),
        truthy(m.get("attendees"))
            .cloned()
            .unwrap_or_else(|| json!([])),
    );
    put(&mut out, "eventStart", m.get("eventStart"));
    let notes = string(m.get("notes"));
    let marks = crate::regex_once::optional_regex(r"[#*`>_-]+").unwrap();
    let spaces = crate::regex_once::optional_regex(r"\s+").unwrap();
    let cleaned = marks.replace_all(&notes, " ");
    let flat = spaces.replace_all(&cleaned, " ");
    out.insert(
        "preview".to_owned(),
        json!(flat.trim().chars().take(120).collect::<String>()),
    );
    Value::Object(out)
}

/// Every note, newest first (meetings.js `list`).
pub fn list(data_dir: &Path) -> Value {
    let (dir, _) = folder(data_dir);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return json!([]);
    };
    let mut out: Vec<Value> = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if let Some(m) = read(data_dir, &name) {
            out.push(summary(&m));
        }
    }
    let mut keyed: Vec<(String, Value)> = out
        .into_iter()
        .map(|v| (string(v.get("createdAt")), v))
        .collect();
    keyed.sort_by(|a, b| b.0.cmp(&a.0));
    Value::Array(keyed.into_iter().map(|(_, v)| v).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("jarvis-meet-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn seed(d: &Path, id: &str, created: &str) {
        let m = json!({
            "id": id,
            "title": "Point équipe",
            "createdAt": created,
            "status": "note",
            "engines": ["gemini"],
            "chunks": [{ "index": 0 }, { "index": 1 }],
            "attendees": [],
            "notes": "# Compte rendu\n\nOn a parlé du **budget**.",
        });
        let p = d.join("reunions").join(id);
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(
            p.join("reunion.json"),
            serde_json::to_string_pretty(&m).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn lists_the_notes_newest_first() {
        let d = dir("list");
        seed(&d, "note-aaaaa", "2026-01-01T10:00:00.000Z");
        seed(&d, "note-bbbbb", "2026-02-01T10:00:00.000Z");
        let l = list(&d);
        assert_eq!(l.as_array().unwrap().len(), 2);
        assert_eq!(l[0]["id"], "note-bbbbb");
        assert_eq!(l[0]["chunks"], 2);
        assert_eq!(l[0]["hasSummary"], false);
        assert_eq!(l[0]["preview"], "Compte rendu On a parlé du budget .");
        assert_eq!(l[1]["createdAt"], "2026-01-01T10:00:00.000Z");
        assert_eq!(folder_info(&d)["count"], 2);
        assert_eq!(folder_info(&d)["isDefault"], true);
    }

    #[test]
    fn refuses_a_bad_id() {
        let d = dir("bad");
        assert!(read(&d, "a!b").is_none());
        assert!(read(&d, "ab").is_none());
    }

    #[test]
    fn keeps_a_chosen_folder_that_is_missing() {
        let d = dir("missing");
        let absent = std::env::temp_dir().join("jarvis-absent-xyz-12345");
        let _ = std::fs::remove_dir_all(&absent);
        std::fs::write(
            d.join("dossier-notes.json"),
            serde_json::to_string(&json!({ "dir": absent.to_string_lossy() })).unwrap(),
        )
        .unwrap();
        let i = folder_info(&d);
        assert_eq!(i["isDefault"], true);
        assert_eq!(i["missing"], true);
        assert_eq!(i["custom"], absent.to_string_lossy().as_ref());
    }
}
