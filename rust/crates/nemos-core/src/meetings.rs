// Meeting notes: the notes folder and the read-only listing (meetings.js). Recording, transcription,
// the live stream and the AI summary are not here yet (#604).

use std::path::{Path, PathBuf};

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::js::{string, truncate_chars};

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
    put(&mut out, "agentId", m.get("agentId"));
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

pub fn now_iso() -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0),
    )
    .unwrap_or_else(|| chrono::DateTime::<chrono::Utc>::from_timestamp(0, 0).unwrap())
    .format("%Y-%m-%dT%H:%M:%S%.3fZ")
    .to_string()
}

/// A new note id: local date and time, then four random characters (meetings.js `newId`).
fn new_id() -> String {
    let mut buf = [0u8; 4];
    let _ = getrandom::getrandom(&mut buf);
    const ABC: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let suffix: String = buf.iter().map(|b| ABC[*b as usize % 36] as char).collect();
    format!(
        "{}-{}",
        chrono::Local::now().format("%Y-%m-%d-%H%M"),
        suffix
    )
}

/// Writes a note back to disk (reunion.json), like meetings.js's `write`.
pub fn write(data_dir: &Path, m: &Value) {
    write_note(data_dir, m);
}

/// Held from the reading of a note to its writing, by those that edit it from two threads at once:
/// the last chunk of a recording and its end arrive together, and each wrote back what it had read,
/// undoing the other. Never taken while the recorder's own lock is held.
pub fn editing() -> std::sync::MutexGuard<'static, ()> {
    static EDITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    EDITING.lock().unwrap_or_else(|e| e.into_inner())
}

fn write_note(data_dir: &Path, m: &Value) {
    // one write at a time: two threads filling the same reunion.json.tmp left a note nobody could read
    static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let (dir, _) = folder(data_dir);
    let d = dir.join(string(m.get("id")));
    {
        let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let _ = std::fs::create_dir_all(&d);
        let file = d.join("reunion.json");
        let tmp = d.join("reunion.json.tmp");
        if let Ok(text) = serde_json::to_string_pretty(m) {
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(&tmp, &file);
            }
        }
    }
    // the Markdown copy has its own lock: a slow export folder must not hold every note's writing
    crate::notes_markdown::export(data_dir, &d, m);
}

/// Chunks whose audio is kept but not transcribed yet.
fn missing_chunks(chunks: &[Value]) -> Vec<Value> {
    chunks
        .iter()
        .filter(|c| truthy(c.get("audio")).is_some() && truthy(c.get("transcribed")).is_none())
        .map(|c| {
            let mut out = Map::new();
            out.insert(
                "rec".to_owned(),
                truthy(c.get("rec")).cloned().unwrap_or_else(|| json!(1)),
            );
            put(&mut out, "index", c.get("index"));
            out.insert(
                "offset".to_owned(),
                truthy(c.get("offset")).cloned().unwrap_or_else(|| json!(0)),
            );
            out.insert(
                "duration".to_owned(),
                truthy(c.get("duration"))
                    .cloned()
                    .unwrap_or_else(|| json!(30)),
            );
            Value::Object(out)
        })
        .collect()
}

/// A new note (meetings.js `create`).
pub fn create(data_dir: &Path, b: &Value) -> Value {
    let meet = string(b.get("meetLink"));
    let attendees: Vec<Value> = b
        .get("attendees")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .take(50)
                .map(|x| {
                    json!({
                        "name": string(x.get("name")),
                        "email": string(x.get("email")),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    // the agent whose project the meeting belongs to; a note without one is Nemos's
    let agent = string(b.get("agentId"));
    let agent = crate::agents::find_agent(data_dir, &agent).map(|a| a.id);
    let now = now_iso();
    let m = json!({
        "id": new_id(),
        "agentId": agent,
        "title": truncate_chars(&string(b.get("title")), 200),
        "eventId": if truthy(b.get("eventId")).is_some() {
            json!(truncate_chars(&string(b.get("eventId")), 300))
        } else {
            Value::Null
        },
        "eventStart": truthy(b.get("eventStart")).cloned().unwrap_or(Value::Null),
        "eventEnd": truthy(b.get("eventEnd")).cloned().unwrap_or(Value::Null),
        "meetLink": if crate::regex_once::optional_regex(r#"(?i)^https://[^\s"'<>]{4,500}$"#)
            .unwrap()
            .is_match(&meet)
        {
            json!(meet)
        } else {
            Value::Null
        },
        "attendees": attendees,
        "createdAt": now,
        "updatedAt": now,
        "startedAt": Value::Null,
        "endedAt": Value::Null,
        "status": "note",
        "recordings": [],
        "chunks": [],
        "transcript": [],
        "notes": "",
    });
    write_note(data_dir, &m);
    m
}

/// One note for the page: the chunks replaced by their counts (meetings.js `get`).
pub fn get(data_dir: &Path, id: &str) -> Value {
    let Some(m) = read(data_dir, id) else {
        return Value::Null;
    };
    let chunks = m
        .get("chunks")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = m.as_object().cloned().unwrap_or_default();
    out.remove("chunks");
    out.insert("chunks".to_owned(), json!(chunks.len()));
    out.insert("pending".to_owned(), json!(missing_chunks(&chunks).len()));
    out.insert("missing".to_owned(), json!(missing_chunks(&chunks)));
    out.insert("recording".to_owned(), json!(false));
    Value::Object(out)
}

/// Saves the title and the notes of a note (meetings.js `save`).
pub fn save(data_dir: &Path, id: &str, b: &Value) -> Value {
    let Some(mut m) = read(data_dir, id) else {
        return json!({ "error": "Note introuvable." });
    };
    if let Some(t) = b.get("title").and_then(Value::as_str) {
        m["title"] = json!(t.chars().take(200).collect::<String>());
    }
    if let Some(n) = b.get("notes").and_then(Value::as_str) {
        m["notes"] = json!(n.chars().take(500000).collect::<String>());
    }
    m["updatedAt"] = json!(now_iso());
    write_note(data_dir, &m);
    json!({ "ok": true, "updatedAt": m["updatedAt"] })
}

/// Removes one block of the transcript, matched on its position and its time (meetings.js
/// `removeSegment`): a concurrent change cannot remove the wrong block.
pub fn remove_segment(data_dir: &Path, id: &str, index: i64, at: &str) -> Value {
    let Some(mut m) = read(data_dir, id) else {
        return json!({ "error": "Note introuvable." });
    };
    let mut list: Vec<Value> = m
        .get("transcript")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut i = index.max(0) as usize;
    if !list
        .get(i)
        .map(|x| string(x.get("at")) == at)
        .unwrap_or(false)
    {
        match list.iter().position(|x| string(x.get("at")) == at) {
            Some(p) => i = p,
            None => return json!({ "error": "Ce bloc n'existe plus." }),
        }
    }
    if i < list.len() {
        list.remove(i);
    }
    m["transcript"] = Value::Array(list.clone());
    write_note(data_dir, &m);
    json!({ "ok": true, "transcript": list })
}

/// Removes a note and its folder (meetings.js `remove`).
pub fn remove(data_dir: &Path, id: &str) -> Value {
    if read(data_dir, id).is_none() {
        return json!({ "error": "Note introuvable." });
    }
    crate::recorder::discard(id);
    let (dir, _) = folder(data_dir);
    let _ = std::fs::remove_dir_all(dir.join(id));
    json!({ "ok": true })
}

/// "12 décembre 2026 à 14:30" (fr-FR, long date, short time, Paris).
pub fn fr_long_datetime(iso: &str) -> String {
    let Ok(d) = chrono::DateTime::parse_from_rfc3339(iso) else {
        return iso.to_owned();
    };
    let d = d.with_timezone(&chrono_tz::Europe::Paris);
    format!("{} à {}", crate::memory::fr_date(iso), d.format("%H:%M"))
}

/// "[HH:MM:SS]" in Paris time, for the transcript of a meeting.
pub fn speech_time(iso: &str) -> String {
    match chrono::DateTime::parse_from_rfc3339(iso) {
        Ok(d) => d
            .with_timezone(&chrono_tz::Europe::Paris)
            .format("%H:%M:%S")
            .to_string(),
        Err(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nemos-meet-{}-{name}", std::process::id()));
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
    fn creates_and_reads_a_note() {
        let d = dir("create");
        let m = create(
            &d,
            &json!({ "title": "Rendez-vous", "attendees": [{ "name": "Alex" }], "meetLink": "https://meet.example/abc" }),
        );
        let id = m["id"].as_str().unwrap().to_owned();
        assert!(id.len() > 5);
        assert_eq!(m["status"], "note");
        assert_eq!(m["meetLink"], "https://meet.example/abc");
        let g = get(&d, &id);
        assert_eq!(g["title"], "Rendez-vous");
        assert_eq!(g["chunks"], 0);
        assert_eq!(g["pending"], 0);
        assert_eq!(g["missing"], json!([]));
        assert_eq!(g["recording"], false);
        assert_eq!(g["attendees"][0]["name"], "Alex");
        assert_eq!(g["attendees"][0]["email"], "");
        assert!(get(&d, "note-zzzzz").is_null());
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
        let absent = std::env::temp_dir().join("nemos-absent-xyz-12345");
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

    #[test]
    fn a_note_written_by_several_threads_at_once_stays_readable() {
        let d = dir("together");
        seed(&d, "2026-01-01-0900-aaaa", "2026-01-01T09:00:00.000Z");
        let m = read(&d, "2026-01-01-0900-aaaa").unwrap();
        for _ in 0..200 {
            let writers: Vec<_> = (0..8)
                .map(|n| {
                    let (d, mut m) = (d.clone(), m.clone());
                    std::thread::spawn(move || {
                        // notes of different lengths: a short one written over a long one shows
                        m["notes"] = json!("x".repeat(n * 3000));
                        write(&d, &m);
                    })
                })
                .collect();
            for w in writers {
                w.join().unwrap();
            }
            assert!(read(&d, "2026-01-01-0900-aaaa").is_some());
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
