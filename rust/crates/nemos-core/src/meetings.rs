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

fn same_dir(a: &Path, b: &Path) -> bool {
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    real(a) == real(b)
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let dest = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &dest)?;
        } else {
            std::fs::copy(e.path(), &dest)?;
        }
    }
    Ok(())
}

/// One note to another folder. On another drive it is copied, then deleted: a copy that fails
/// leaves the note whole where it was.
pub(crate) fn move_note(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    if let Err(e) = copy_dir(from, to) {
        let _ = std::fs::remove_dir_all(to);
        return Err(e);
    }
    std::fs::remove_dir_all(from)
}

/// Chooses the notes folder ("" = back to the default one) and, when asked, brings the existing
/// notes along (meetings.js `setFolder`). The answer is the folder as the page shows it, with what
/// moved and what stayed (a note of the same name was already there, or could not be moved).
pub fn set_folder(data_dir: &Path, dir: &str, move_notes: bool) -> Value {
    let default = data_dir.join("reunions");
    let target = dir.trim();
    // a path pasted from the file manager comes in quotes
    let target = target
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .unwrap_or(target);
    if !target.is_empty() && !Path::new(target).is_absolute() {
        return json!({ "error": "Indique le chemin complet du dossier." });
    }
    let dest = if target.is_empty() {
        default.clone()
    } else {
        PathBuf::from(target)
    };
    // a folder that exists is not enough: the notes must be writable there
    let probe = dest.join(format!(".nemos-test-{}", std::process::id()));
    if std::fs::create_dir_all(&dest).is_err() || std::fs::write(&probe, "ok").is_err() {
        return json!({ "error": "Nemos ne peut pas écrire dans ce dossier. Choisis-en un autre." });
    }
    let _ = std::fs::remove_file(&probe);

    // a Markdown copy looks for the note in the chosen folder: none is made until every note is there
    let _copying = crate::notes_markdown::writing();
    // an edit begun in a folder ends there; then one note at a time, a copy to another drive is long
    let editing_note = editing();
    let (from, _) = folder(data_dir);
    // the choice is kept first: notes moved to a folder Nemos does not look at would vanish from the list
    let conf = data_dir.join("dossier-notes.json");
    let saved = if target.is_empty() || same_dir(&dest, &default) {
        std::fs::remove_file(&conf).is_ok() || !conf.exists()
    } else {
        std::fs::write(&conf, json!({ "dir": target }).to_string()).is_ok()
    };
    drop(editing_note);
    if !saved {
        return json!({ "error": "Impossible d'enregistrer ce réglage." });
    }
    let (mut moved, mut skipped) = (0u64, 0u64);
    if move_notes && !same_dir(&from, &dest) {
        let ids: Vec<String> = std::fs::read_dir(&from)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .filter(|id| {
                        id_re().is_match(id) && from.join(id).join("reunion.json").exists()
                    })
                    .collect()
            })
            .unwrap_or_default();
        for id in ids {
            let _editing = editing();
            let to = dest.join(&id);
            if !to.exists() && move_note(&from.join(&id), &to).is_ok() {
                moved += 1;
            } else {
                skipped += 1;
            }
        }
    }

    let mut out = folder_info(data_dir);
    out["ok"] = json!(true);
    out["moved"] = json!(moved);
    out["skipped"] = json!(skipped);
    out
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
    let _ = write_note(data_dir, m);
}

/// What the page is told when the note did not reach the disk.
pub const CANNOT_WRITE: &str = "Nemos ne peut pas écrire dans ce dossier. Choisis-en un autre.";

/// Held from the reading of a note to its writing, by all that edit it: the last chunk of a recording,
/// its end, the page saving what is typed… each wrote back what it had read, undoing the other.
/// Not reentrant: never taken twice, nor while the recorder's own lock is held, nor across an `await`.
/// The Markdown copies of what was written meanwhile are made once it is released: a slow export folder must
/// not hold every note's writing.
pub fn editing() -> Editing {
    static EDITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let lock = EDITING.lock().unwrap_or_else(|e| e.into_inner());
    COPIES.with(|c| *c.borrow_mut() = Some(Vec::new()));
    Editing { lock: Some(lock) }
}

/// A Markdown copy to make: the data folder, the note.
type Copy = (PathBuf, String);

thread_local! {
    /// The copies waiting for the end of the edit made by this thread; none without an edit.
    static COPIES: std::cell::RefCell<Option<Vec<Copy>>> = const { std::cell::RefCell::new(None) };
}

/// See `editing`. It stays on its thread, as the lock it holds.
#[must_use]
pub struct Editing {
    lock: Option<std::sync::MutexGuard<'static, ()>>,
}

impl Drop for Editing {
    fn drop(&mut self) {
        let copies = COPIES.with(|c| c.borrow_mut().take());
        self.lock = None;
        for (data_dir, id) in copies.unwrap_or_default() {
            crate::notes_markdown::export(&data_dir, &id);
        }
    }
}

/// Writes the note, and says when it did not reach the disk (read-only folder, full disk, drive
/// unplugged): what the user typed must not be announced saved.
pub(crate) fn write_note(data_dir: &Path, m: &Value) -> std::io::Result<()> {
    // one write at a time: two threads filling the same reunion.json.tmp left a note nobody could read
    static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let (dir, _) = folder(data_dir);
    let d = dir.join(string(m.get("id")));
    {
        let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::create_dir_all(&d)?;
        let file = d.join("reunion.json");
        let tmp = d.join("reunion.json.tmp");
        let text = serde_json::to_string_pretty(m)?;
        if let Err(e) = std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, &file)) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    }
    let id = string(m.get("id"));
    let later = COPIES.with(|c| match c.borrow_mut().as_mut() {
        Some(copies) => {
            copies.push((data_dir.to_path_buf(), id.clone()));
            true
        }
        None => false,
    });
    if !later {
        crate::notes_markdown::export(data_dir, &id);
    }
    Ok(())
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
    let _ = write_note(data_dir, &m);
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
    let _editing = editing();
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
    if write_note(data_dir, &m).is_err() {
        return json!({ "error": CANNOT_WRITE });
    }
    json!({ "ok": true, "updatedAt": m["updatedAt"] })
}

/// Removes one block of the transcript, matched on its position and its time (meetings.js
/// `removeSegment`): a concurrent change cannot remove the wrong block.
pub fn remove_segment(data_dir: &Path, id: &str, index: i64, at: &str) -> Value {
    let _editing = editing();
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
    if write_note(data_dir, &m).is_err() {
        return json!({ "error": CANNOT_WRITE });
    }
    json!({ "ok": true, "transcript": list })
}

/// Removes a note and its folder (meetings.js `remove`).
pub fn remove(data_dir: &Path, id: &str) -> Value {
    if read(data_dir, id).is_none() {
        return json!({ "error": "Note introuvable." });
    }
    crate::recorder::discard(id);
    // an edit in progress would write the note back once it is deleted
    let _editing = editing();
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
pub(crate) mod tests {
    use super::*;

    /// While another thread edits the note, `edit` waits for it: both changes are kept. -> the note
    pub(crate) fn waits_its_turn(
        data_dir: &Path,
        id: &str,
        edit: impl FnOnce() + Send,
    ) -> Option<Value> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            let held = editing();
            let mut m = read(data_dir, id).unwrap();
            s.spawn(move || {
                edit();
                let _ = tx.send(());
            });
            // without the lock, `edit` ends here and what it wrote is undone just below
            let _ = rx.recv_timeout(std::time::Duration::from_millis(300));
            m["other"] = json!("kept");
            write(data_dir, &m);
            drop(held);
        });
        let m = read(data_dir, id)?;
        assert_eq!(m["other"], "kept");
        Some(m)
    }

    #[test]
    fn the_markdown_copy_waits_for_the_end_of_the_edit() {
        let dir = tempfile::tempdir().unwrap();
        let (d, out) = (dir.path().join("data"), dir.path().join("vault"));
        let id = string(create(&d, &json!({ "title": "Point" })).get("id"));
        crate::notes_markdown::set_dir(&d, out.to_str().unwrap()).unwrap();
        let copies = || std::fs::read_dir(&out).unwrap().count();
        let edit = editing();
        let mut m = read(&d, &id).unwrap();
        m["notes"] = json!("un");
        write(&d, &m);
        m["notes"] = json!("deux");
        write(&d, &m);
        assert_eq!(copies(), 0);
        drop(edit);
        assert_eq!(copies(), 1);
        let file = std::fs::read_dir(&out).unwrap().flatten().next().unwrap();
        assert!(std::fs::read_to_string(file.path())
            .unwrap()
            .contains("deux"));
        // without an edit, at once
        write(
            &d,
            &json!({ "id": "2026-12-28-1000-seul", "title": "Seul", "notes": "x" }),
        );
        assert_eq!(copies(), 2);
    }

    #[test]
    fn a_copy_that_waited_follows_the_note_moved_or_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let (d, out) = (dir.path().join("data"), dir.path().join("vault"));
        let id = string(create(&d, &json!({ "title": "Point" })).get("id"));
        crate::notes_markdown::set_dir(&d, out.to_str().unwrap()).unwrap();
        save(&d, &id, &json!({ "notes": "un" }));
        let copies = || std::fs::read_dir(&out).unwrap().count();
        assert_eq!(copies(), 1);
        let edit = editing();
        let mut m = read(&d, &id).unwrap();
        m["notes"] = json!("deux");
        write(&d, &m);
        let to = dir.path().join("ailleurs");
        std::fs::create_dir_all(&to).unwrap();
        move_note(&d.join("reunions").join(&id), &to.join(&id)).unwrap();
        std::fs::write(
            d.join("dossier-notes.json"),
            json!({ "dir": to }).to_string(),
        )
        .unwrap();
        drop(edit);
        let file = std::fs::read_dir(&out).unwrap().flatten().next().unwrap();
        let text = std::fs::read_to_string(file.path()).unwrap();
        assert!(copies() == 1 && text.contains("deux"), "{text}");
        let edit = editing();
        m["notes"] = json!("trois");
        write(&d, &m);
        std::fs::remove_dir_all(to.join(&id)).unwrap();
        drop(edit);
        assert_eq!(copies(), 1);
        assert!(!to.join(&id).exists());
    }

    #[test]
    fn a_change_of_folder_waits_for_the_copy_being_written() {
        let dir = tempfile::tempdir().unwrap();
        let (d, to) = (dir.path().join("data"), dir.path().join("ailleurs"));
        let id = string(create(&d, &json!({ "title": "Point" })).get("id"));
        std::thread::scope(|s| {
            let copying = crate::notes_markdown::writing();
            let moving = s.spawn(|| set_folder(&d, to.to_str().unwrap(), true));
            std::thread::sleep(std::time::Duration::from_millis(300));
            // nothing has moved yet, and the note is still found
            assert!(!to.join(&id).exists() && folder(&d).0 != to);
            assert!(read(&d, &id).is_some());
            drop(copying);
            assert_eq!(moving.join().unwrap()["moved"], 1);
        });
        assert!(read(&d, &id).is_some());
    }

    #[test]
    fn a_change_of_folder_waits_for_the_other_edits() {
        let dir = tempfile::tempdir().unwrap();
        let (d, to) = (dir.path().join("data"), dir.path().join("ailleurs"));
        let id = string(create(&d, &json!({ "title": "Point" })).get("id"));
        std::thread::scope(|s| {
            let edit = editing();
            let m = read(&d, &id).unwrap();
            let moving = s.spawn(|| set_folder(&d, to.to_str().unwrap(), true));
            std::thread::sleep(std::time::Duration::from_millis(300));
            // written in the new folder, it would keep its audio in the old one
            assert!(d.join("reunions").join(&id).exists());
            assert_eq!(folder(&d).0, d.join("reunions"));
            write(&d, &m);
            drop(edit);
            assert_eq!(moving.join().unwrap()["moved"], 1);
        });
        assert!(!d.join("reunions").join(&id).exists());
    }

    #[test]
    fn the_page_does_not_undo_another_edit_nor_the_other_way_round() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let id = string(create(d, &json!({ "title": "Point" })).get("id"));
        let m = waits_its_turn(d, &id, || {
            save(d, &id, &json!({ "notes": "tapé" }));
        });
        assert_eq!(m.unwrap()["notes"], "tapé");
        let mut m = read(d, &id).unwrap();
        m["transcript"] = json!([{ "at": "a", "text": "un" }, { "at": "b", "text": "deux" }]);
        write(d, &m);
        let m = waits_its_turn(d, &id, || {
            remove_segment(d, &id, 0, "a");
        });
        assert_eq!(m.unwrap()["transcript"].as_array().unwrap().len(), 1);
        let gone = waits_its_turn(d, &id, || {
            remove(d, &id);
        });
        assert!(gone.is_none(), "a deleted note does not come back");
    }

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
    fn choosing_a_folder_brings_the_notes_along() {
        let d = dir("move");
        seed(&d, "note-aaaaa", "2026-01-01T10:00:00.000Z");
        seed(&d, "note-bbbbb", "2026-02-01T10:00:00.000Z");
        std::fs::write(d.join("reunions/note-aaaaa/audio-0.wav"), b"son").unwrap();
        // not a note: it stays where it is
        std::fs::create_dir_all(d.join("reunions/autre")).unwrap();
        let to = d.join("ailleurs");

        let r = set_folder(&d, to.to_str().unwrap(), true);
        assert_eq!(r["ok"], true);
        assert_eq!(r["moved"], 2);
        assert_eq!(r["skipped"], 0);
        assert_eq!(r["dir"], to.to_string_lossy().as_ref());
        assert_eq!(r["count"], 2);
        assert_eq!(r["isDefault"], false);
        assert_eq!(
            std::fs::read(to.join("note-aaaaa/audio-0.wav")).unwrap(),
            b"son"
        );
        assert!(!d.join("reunions/note-aaaaa").exists());
        assert!(d.join("reunions/autre").is_dir());
        assert_eq!(list(&d).as_array().unwrap().len(), 2);

        // back to the default folder: "" is enough, and the file of the setting says so
        let r = set_folder(&d, "", true);
        assert_eq!(r["moved"], 2);
        assert_eq!(r["isDefault"], true);
        assert_eq!(r["custom"], "");
        assert!(d.join("reunions/note-bbbbb/reunion.json").is_file());
        assert!(!to.join("note-bbbbb").exists());
    }

    #[test]
    fn a_note_already_there_is_left_behind_and_counted() {
        let d = dir("skip");
        seed(&d, "note-aaaaa", "2026-01-01T10:00:00.000Z");
        seed(&d, "note-bbbbb", "2026-02-01T10:00:00.000Z");
        let to = d.join("ailleurs");
        std::fs::create_dir_all(to.join("note-aaaaa")).unwrap();
        std::fs::write(to.join("note-aaaaa/reunion.json"), "{}").unwrap();

        let r = set_folder(&d, to.to_str().unwrap(), true);
        assert_eq!(r["moved"], 1);
        assert_eq!(r["skipped"], 1);
        assert_eq!(
            std::fs::read_to_string(to.join("note-aaaaa/reunion.json")).unwrap(),
            "{}"
        );
        assert!(d.join("reunions/note-aaaaa/reunion.json").is_file());
    }

    #[test]
    fn the_notes_stay_when_asked() {
        let d = dir("stay");
        seed(&d, "note-aaaaa", "2026-01-01T10:00:00.000Z");
        let to = d.join("ailleurs");
        let r = set_folder(&d, &format!("\"{}\"", to.display()), false);
        assert_eq!(r["ok"], true);
        assert_eq!(r["moved"], 0);
        assert_eq!(r["count"], 0);
        assert_eq!(r["dir"], to.to_string_lossy().as_ref());
        assert!(d.join("reunions/note-aaaaa/reunion.json").is_file());
        // the default folder given in full is the default folder
        let r = set_folder(&d, d.join("reunions").to_str().unwrap(), false);
        assert_eq!(r["custom"], "");
        assert_eq!(r["count"], 1);
    }

    #[cfg(unix)]
    #[test]
    fn the_notes_stay_when_the_choice_cannot_be_kept() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir("setting");
        seed(&d, "note-aaaaa", "2026-01-01T10:00:00.000Z");
        let to = std::env::temp_dir().join(format!("nemos-meet-{}-setting-to", std::process::id()));
        let _ = std::fs::remove_dir_all(&to);
        // the data folder refuses the file of the setting; the notes themselves could still leave
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o555)).unwrap();
        let r = set_folder(&d, to.to_str().unwrap(), true);
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(r["error"], "Impossible d'enregistrer ce réglage.");
        // notes moved to a folder Nemos does not look at would vanish from the list
        assert!(d.join("reunions/note-aaaaa/reunion.json").is_file());
        assert!(!to.join("note-aaaaa").exists());
        assert_eq!(list(&d).as_array().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&to);
    }

    #[test]
    fn refuses_a_folder_it_cannot_use() {
        let d = dir("refuse");
        seed(&d, "note-aaaaa", "2026-01-01T10:00:00.000Z");
        let r = set_folder(&d, "notes/ici", true);
        assert_eq!(r["error"], "Indique le chemin complet du dossier.");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let locked = d.join("lecture-seule");
            std::fs::create_dir_all(&locked).unwrap();
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
            let r = set_folder(&d, locked.to_str().unwrap(), true);
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(
                r["error"],
                "Nemos ne peut pas écrire dans ce dossier. Choisis-en un autre."
            );
        }
        // nothing changed
        assert_eq!(custom_dir(&d), "");
        assert!(d.join("reunions/note-aaaaa/reunion.json").is_file());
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
