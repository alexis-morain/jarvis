//! Conversations of ChatGPT and Claude.ai brought into the Dialogue's history, from the export file those services
//! give (the ZIP as received, or a `conversations.json` taken out of it). Nothing leaves the computer.
//! Each conversation keeps its title and its dates. Importing a newer export again adds what is new, and never
//! touches a conversation that went on in Nemos.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::{Duration, SystemTime};

use chrono::{DateTime, SecondsFormat, Utc};
use serde::de::{DeserializeSeed, SeqAccess, Visitor};
use serde_json::value::RawValue;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::js::string;
use crate::sessions;

/// The file sent by the page: an export with its images can be big.
pub const MAX_BYTES: usize = 2_000_000_000;
/// What is read of the conversations once unpacked.
const MAX_JSON: u64 = 2_000_000_000;
const TITLE: usize = 120;
const CUT: &str = "\n\n[… coupé à l'import]";

const UNREADABLE: &str = "Ce fichier n'est pas un export de ChatGPT ou de Claude : choisis le ZIP reçu par mail, ou le fichier conversations.json qu'il contient.";

#[derive(Default)]
struct Report {
    added: usize,
    updated: usize,
    unchanged: usize,
    /// went on in Nemos since: left as they are
    kept: usize,
    /// nothing to show (no text)
    empty: usize,
    /// messages longer than what a conversation keeps
    cut: usize,
    failed: usize,
}

struct Conversation {
    source: &'static str,
    key: String,
    title: String,
    started: Option<DateTime<Utc>>,
    updated: Option<DateTime<Utc>>,
    messages: Vec<Message>,
}

struct Message {
    user: bool,
    text: String,
    at: Option<DateTime<Utc>>,
    via: String,
}

fn iso(d: DateTime<Utc>) -> String {
    d.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn seconds(v: Option<&Value>) -> Option<DateTime<Utc>> {
    let s = v?.as_f64().filter(|s| *s > 0.0)?;
    DateTime::from_timestamp_millis((s * 1000.0) as i64)
}

fn stamp(v: Option<&Value>) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(v?.as_str()?)
        .ok()
        .map(|d| d.with_timezone(&Utc))
}

/// ChatGPT frames its sources with private characters (`\u{e200}cite\u{e202}turn0search1\u{e201}`), unreadable elsewhere.
fn without_marks(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut inside = false;
    // an opening mark that is never closed must not take the rest of the text with it
    let closed = text.matches('\u{e200}').count() == text.matches('\u{e201}').count();
    for c in text.chars() {
        match c {
            '\u{e200}' => inside = closed,
            '\u{e201}' => inside = false,
            '\u{e202}'..='\u{e2ff}' => {}
            _ if inside => {}
            _ => out.push(c),
        }
    }
    out.trim().to_owned()
}

fn files_line(names: Vec<String>) -> String {
    if names.is_empty() {
        return String::new();
    }
    format!("[Fichiers joints, non importés : {}]", names.join(", "))
}

fn names(list: Option<&Value>, key: &str) -> Vec<String> {
    list.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|f| f.get(key)?.as_str())
        .filter(|n| !n.is_empty())
        .map(str::to_owned)
        .collect()
}

fn join(parts: Vec<String>) -> String {
    parts
        .into_iter()
        .filter(|p| !p.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// One conversation of ChatGPT: a tree of messages, of which the branch shown last is kept.
fn from_chatgpt(c: &Value) -> Option<Conversation> {
    let mapping = c.get("mapping")?.as_object()?;
    let parent = |id: &str| -> Option<String> {
        mapping.get(id)?.get("parent")?.as_str().map(str::to_owned)
    };
    let mut at = c
        .get("current_node")
        .and_then(Value::as_str)
        .filter(|id| mapping.contains_key(*id))
        .map(str::to_owned)
        .or_else(|| {
            // without it: the last leaf written
            mapping
                .iter()
                .filter(|(_, n)| {
                    n.get("children")
                        .and_then(Value::as_array)
                        .is_none_or(Vec::is_empty)
                })
                .max_by_key(|(_, n)| seconds(n.pointer("/message/create_time")))
                .map(|(id, _)| id.clone())
        });
    let mut path = Vec::new();
    let mut seen = HashSet::new();
    while let Some(id) = at {
        if !seen.insert(id.clone()) {
            break;
        }
        at = parent(&id);
        path.push(id);
    }
    path.reverse();

    let mut messages = Vec::new();
    for id in path {
        let Some(m) = mapping.get(&id).and_then(|n| n.get("message")) else {
            continue;
        };
        let role = string(m.pointer("/author/role"));
        if (role != "user" && role != "assistant")
            || m.pointer("/metadata/is_visually_hidden_from_conversation") == Some(&json!(true))
            // what the assistant wrote to one of its tools
            || m.get("recipient")
                .and_then(Value::as_str)
                .is_some_and(|r| r != "all")
        {
            continue;
        }
        let kind = string(m.pointer("/content/content_type"));
        if kind != "text" && kind != "multimodal_text" {
            continue;
        }
        let mut parts: Vec<String> = m
            .pointer("/content/parts")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|p| {
                p.as_str()
                    // a voice message carries its transcription
                    .or_else(|| p.get("text").and_then(Value::as_str))
                    .map(without_marks)
            })
            .collect();
        parts.push(files_line(names(
            m.pointer("/metadata/attachments"),
            "name",
        )));
        let model = string(m.pointer("/metadata/model_slug"));
        messages.push(Message {
            user: role == "user",
            text: join(parts),
            at: seconds(m.get("create_time")),
            via: if model.is_empty() {
                "ChatGPT".to_owned()
            } else {
                format!("ChatGPT · {model}")
            },
        });
    }
    let key = [c.get("conversation_id"), c.get("id")]
        .into_iter()
        .map(string)
        .find(|k| !k.is_empty())?;
    Some(Conversation {
        source: "ChatGPT",
        key,
        title: string(c.get("title")),
        started: seconds(c.get("create_time")),
        updated: seconds(c.get("update_time")),
        messages,
    })
}

/// One conversation of Claude.ai: a list, where an edited question leaves its old branch behind.
fn from_claude(c: &Value) -> Option<Conversation> {
    let all = c.get("chat_messages")?.as_array()?;
    let id_of = |m: &Value| string(m.get("uuid"));
    let parent_of = |m: &Value| string(m.get("parent_message_uuid"));
    let mut list: Vec<&Value> = all.iter().collect();
    if all.iter().all(|m| !parent_of(m).is_empty()) {
        let mut path = Vec::new();
        let mut seen = HashSet::new();
        let mut at = all.last();
        while let Some(m) = at {
            if !seen.insert(id_of(m)) {
                break;
            }
            path.push(m);
            let up = parent_of(m);
            at = all.iter().find(|x| id_of(x) == up);
        }
        path.reverse();
        // every branch starts under the same root: one that hangs from anything else lost the messages above it,
        // and all that was written before it is kept
        if let Some(&start) = path.first() {
            if parent_of(start) != parent_of(&all[0]) {
                let mut whole: Vec<&Value> = all
                    .iter()
                    .take_while(|m| !std::ptr::eq(*m, start))
                    .filter(|m| !seen.contains(&id_of(m)))
                    .collect();
                whole.append(&mut path);
                path = whole;
            }
        }
        list = path;
    }
    let messages = list
        .into_iter()
        .filter_map(|m| {
            let user = match string(m.get("sender")).as_str() {
                "human" => true,
                "assistant" => false,
                _ => return None,
            };
            let written = join(
                m.get("content")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter(|p| string(p.get("type")) == "text")
                    .map(|p| string(p.get("text")))
                    .collect(),
            );
            let text = if written.is_empty() {
                string(m.get("text"))
            } else {
                written
            };
            let mut files = names(m.get("attachments"), "file_name");
            files.extend(names(m.get("files"), "file_name"));
            Some(Message {
                user,
                text: join(vec![text.trim().to_owned(), files_line(files)]),
                at: stamp(m.get("created_at")),
                via: "Claude.ai".to_owned(),
            })
        })
        .collect();
    let key = string(c.get("uuid"));
    if key.is_empty() {
        return None;
    }
    Some(Conversation {
        source: "Claude.ai",
        key,
        title: string(c.get("name")),
        started: stamp(c.get("created_at")),
        updated: stamp(c.get("updated_at")),
        messages,
    })
}

/// The same conversation always gets the same id: a second import finds it again.
fn session_id(source: &str, key: &str) -> String {
    let hash = Sha256::digest(format!("{source}\n{key}").as_bytes());
    let hex: String = hash.iter().take(16).map(|b| format!("{b:02x}")).collect();
    format!("import-{hex}")
}

fn store(data_dir: &Path, c: Conversation, report: &mut Report) {
    let mut messages: Vec<Value> = Vec::new();
    let mut cut = 0;
    // an answer interrupted by the use of a tool comes in several pieces
    let mut merged: Vec<Message> = Vec::new();
    for m in c.messages {
        if m.text.trim().is_empty() {
            continue;
        }
        match merged.last_mut() {
            Some(last) if last.user == m.user => {
                last.text.push_str("\n\n");
                last.text.push_str(&m.text);
            }
            _ => merged.push(m),
        }
    }
    if !merged.iter().any(|m| m.user) {
        report.empty += 1;
        return;
    }
    let started = c
        .started
        .or_else(|| merged.iter().find_map(|m| m.at))
        .unwrap_or_else(Utc::now);
    let updated = c
        .updated
        .or_else(|| merged.iter().rev().find_map(|m| m.at))
        .unwrap_or(started);
    for m in merged {
        let mut text = m.text;
        if text.chars().count() > sessions::MESSAGE_MAX {
            let keep = sessions::MESSAGE_MAX - CUT.chars().count();
            text = text.chars().take(keep).collect::<String>() + CUT;
            cut += 1;
        }
        let at = iso(m.at.unwrap_or(started));
        messages.push(if m.user {
            json!({ "role": "user", "text": text, "at": at })
        } else {
            json!({ "role": "assistant", "text": text, "at": at, "via": m.via })
        });
    }
    let title: String = c.title.split_whitespace().collect::<Vec<_>>().join(" ");
    let title = if title.is_empty() {
        sessions::make_title(&messages)
    } else {
        title.chars().take(TITLE).collect()
    };

    let id = session_id(c.source, &c.key);
    let updated_at = iso(updated);
    let old = sessions::read_session(data_dir, &id);
    if let Some(old) = &old {
        let was = string(old.pointer("/imported/updatedAt"));
        if was != string(old.get("updatedAt")) {
            report.kept += 1;
            return;
        }
        if was >= updated_at {
            report.unchanged += 1;
            return;
        }
    }
    let mut tags = sessions::clean_tags(old.as_ref().and_then(|o| o.get("tags")));
    if old.is_none() {
        tags.push(c.source.to_owned());
    }
    let s = json!({
        "id": id,
        "startedAt": iso(started),
        "updatedAt": updated_at,
        "title": title,
        "imported": { "from": c.source, "updatedAt": updated_at },
        "messages": messages,
        "tags": tags,
    });
    if !sessions::store_imported(data_dir, &id, &s) {
        report.failed += 1;
        return;
    }
    // the search reads the most recent files first: an old conversation must not pass before those of today
    let when =
        SystemTime::UNIX_EPOCH + Duration::from_millis(updated.timestamp_millis().max(0) as u64);
    if let Ok(f) = File::options()
        .write(true)
        .open(sessions::session_file(data_dir, &id))
    {
        let _ = f.set_modified(when);
    }
    report.cut += cut;
    if old.is_some() {
        report.updated += 1;
    } else {
        report.added += 1;
    }
}

/// The conversations one after the other: the whole list of a long-time user does not fit in memory.
/// As text first: one that can't be read must not stop those after it.
struct Each<F>(F);

impl<'de, F: FnMut(&str)> DeserializeSeed<'de> for Each<F> {
    type Value = ();
    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_seq(self)
    }
}

impl<'de, F: FnMut(&str)> Visitor<'de> for Each<F> {
    type Value = ();
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a list of conversations")
    }
    fn visit_seq<A: SeqAccess<'de>>(mut self, mut seq: A) -> Result<(), A::Error> {
        while let Some(v) = seq.next_element::<Box<RawValue>>()? {
            (self.0)(v.get());
        }
        Ok(())
    }
}

/// Half an emoji (`\ud83d` alone), left by a text cut in its middle, is not valid JSON: it becomes `\ufffd`.
fn whole_characters(json: &str) -> String {
    let unit = |at: usize| {
        let hex = json.get(at..at + 6)?.strip_prefix("\\u")?;
        u16::from_str_radix(hex, 16).ok()
    };
    let mut out = String::with_capacity(json.len());
    let (mut at, mut from) = (0, 0);
    while let Some(found) = json[at..].find('\\') {
        at += found;
        at += match unit(at) {
            Some(0xd800..=0xdbff) if matches!(unit(at + 6), Some(0xdc00..=0xdfff)) => 12,
            Some(0xd800..=0xdfff) => {
                out.push_str(&json[from..at]);
                out.push_str("\\ufffd");
                from = at + 6;
                6
            }
            Some(_) => 6,
            // `\\`, `\"`, `\n`…
            None => 2,
        };
    }
    out.push_str(&json[from..]);
    out
}

/// -> false when the text ended or broke before the end of the list, or was not a list.
fn read_list(reader: impl Read, data_dir: &Path, report: &mut Report, known: &mut usize) -> bool {
    let mut de = serde_json::Deserializer::from_reader(BufReader::new(reader.take(MAX_JSON)));
    Each(|text: &str| {
        let read = serde_json::from_str::<Value>(text)
            .or_else(|_| serde_json::from_str(&whole_characters(text)));
        let Ok(v) = read else {
            report.failed += 1;
            return;
        };
        if let Some(c) = from_chatgpt(&v).or_else(|| from_claude(&v)) {
            *known += 1;
            store(data_dir, c, report);
        }
    })
    .deserialize(&mut de)
    .is_ok()
}

/// `conversations.json`, or `conversations-000.json`, `conversations-001.json`… in a big export, in any folder.
fn is_conversations(name: &str) -> bool {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    base.strip_prefix("conversations")
        .and_then(|r| r.strip_suffix(".json"))
        .is_some_and(|n| {
            n.chars()
                .all(|c| c.is_ascii_digit() || c == '-' || c == '_')
        })
}

fn run(data_dir: &Path, file: &Path) -> Result<Value, &'static str> {
    let mut f = File::open(file).map_err(|_| UNREADABLE)?;
    let mut head = [0u8; 2];
    let n = f.read(&mut head).map_err(|_| UNREADABLE)?;
    f.seek(SeekFrom::Start(0)).map_err(|_| UNREADABLE)?;
    let mut report = Report::default();
    let mut known = 0;
    let mut whole = true;
    if n == 2 && &head == b"PK" {
        let mut zip = zip::ZipArchive::new(BufReader::new(f)).map_err(|_| UNREADABLE)?;
        let mut parts: Vec<String> = zip
            .file_names()
            .filter_map(|n| Some(n.ok()?.into_owned()))
            .filter(|n| is_conversations(n))
            .collect();
        parts.sort();
        for p in parts {
            match zip.by_name(&p) {
                Ok(entry) => whole &= read_list(entry, data_dir, &mut report, &mut known),
                Err(_) => whole = false,
            }
        }
    } else {
        whole = read_list(f, data_dir, &mut report, &mut known);
    }
    if known == 0 {
        return Err(UNREADABLE);
    }
    Ok(json!({
        "added": report.added,
        "updated": report.updated,
        "unchanged": report.unchanged,
        "kept": report.kept,
        "empty": report.empty,
        "cut": report.cut,
        "failed": report.failed,
        "whole": whole,
    }))
}

/// Reads the uploaded file, then removes it. -> the counts, or `{ error }`.
pub fn import_file(data_dir: &Path, file: &Path) -> Value {
    let r = run(data_dir, file);
    let _ = fs::remove_file(file);
    r.unwrap_or_else(|e| json!({ "error": e }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn node(parent: Value, message: Value) -> Value {
        json!({ "parent": parent, "children": [], "message": message })
    }
    fn said(role: &str, text: &str, at: f64) -> Value {
        json!({
            "author": { "role": role }, "create_time": at, "recipient": "all",
            "content": { "content_type": "text", "parts": [text] },
            "metadata": { "model_slug": "gpt-5" },
        })
    }
    fn chatgpt(updated: f64) -> Value {
        json!({
            "title": "Voyage  à\nLisbonne", "id": "c1", "conversation_id": "c1",
            "create_time": 1700000000.5, "update_time": updated, "current_node": "d",
            "mapping": {
                "root": node(Value::Null, Value::Null),
                "s": node(json!("root"), said("system", "caché", 1.0)),
                "a": node(json!("s"), said("user", "Quand partir ?", 1700000001.0)),
                "old": node(json!("a"), said("assistant", "Réponse abandonnée", 1700000002.0)),
                "t": node(json!("a"), json!({
                    "author": { "role": "assistant" }, "recipient": "web.run",
                    "content": { "content_type": "code", "text": "search()" } })),
                "b": node(json!("t"), said("assistant", "En mai.\u{e200}cite\u{e202}turn0\u{e201}", 1700000003.0)),
                "d": node(json!("b"), said("assistant", "Ou en juin.", 1700000004.0)),
            }
        })
    }
    fn claude() -> Value {
        let m = |id: &str, up: &str, who: &str, text: &str| {
            json!({
                "uuid": id, "parent_message_uuid": up, "sender": who, "text": "brut",
                "created_at": "2025-03-01T10:00:00.000000Z",
                "content": [{ "type": "thinking", "thinking": "secret" }, { "type": "text", "text": text }],
                "files": if who == "human" { json!([{ "file_name": "a.pdf" }]) } else { json!([]) },
            })
        };
        json!({
            "uuid": "u-1", "name": "", "created_at": "2025-03-01T10:00:00Z", "updated_at": "2025-03-02T10:00:00Z",
            "chat_messages": [
                m("1", "0", "human", "Première version"), m("2", "1", "assistant", "Vieille réponse"),
                m("3", "0", "human", "Question corrigée"), m("4", "3", "assistant", "Bonne réponse"),
            ]
        })
    }
    fn import(data: &Path, bytes: &[u8]) -> Value {
        let f = data.join("up.part");
        fs::write(&f, bytes).unwrap();
        let r = import_file(data, &f);
        assert!(!f.exists(), "the uploaded file goes");
        r
    }
    fn import_json(data: &Path, v: Value) -> Value {
        import(data, v.to_string().as_bytes())
    }
    fn only(data: &Path) -> Value {
        let list = sessions::list_sessions(data);
        assert_eq!(list.as_array().unwrap().len(), 1);
        sessions::read_session(data, list[0]["id"].as_str().unwrap()).unwrap()
    }

    #[test]
    fn keeps_the_shown_branch_of_chatgpt_with_its_dates() {
        let d = tempfile::tempdir().unwrap();
        let r = import_json(d.path(), json!([chatgpt(1700000100.0)]));
        assert_eq!(r["added"], 1);
        assert_eq!(r["whole"], true);
        let s = only(d.path());
        assert_eq!(s["title"], "Voyage à Lisbonne");
        assert_eq!(s["startedAt"], "2023-11-14T22:13:20.500Z");
        assert_eq!(s["updatedAt"], "2023-11-14T22:15:00.000Z");
        assert_eq!(s["tags"], json!(["ChatGPT"]));
        let m = s["messages"].as_array().unwrap();
        assert_eq!(m.len(), 2);
        assert_eq!(m[0]["text"], "Quand partir ?");
        assert_eq!(m[1]["text"], "En mai.\n\nOu en juin.");
        assert_eq!(m[1]["via"], "ChatGPT · gpt-5");
        let file = sessions::session_file(d.path(), s["id"].as_str().unwrap());
        let age = fs::metadata(file).unwrap().modified().unwrap();
        assert_eq!(
            age,
            SystemTime::UNIX_EPOCH + Duration::from_secs(1700000100)
        );
    }

    #[test]
    fn keeps_the_last_branch_of_claude() {
        let d = tempfile::tempdir().unwrap();
        import_json(d.path(), json!([claude()]));
        let s = only(d.path());
        let m = s["messages"].as_array().unwrap();
        assert_eq!(m.len(), 2);
        assert_eq!(
            m[0]["text"],
            "Question corrigée\n\n[Fichiers joints, non importés : a.pdf]"
        );
        assert_eq!(m[1]["text"], "Bonne réponse");
        assert!(s["title"]
            .as_str()
            .unwrap()
            .starts_with("Question corrigée"));
    }

    #[test]
    fn a_second_import_adds_what_is_new_and_spares_what_went_on_here() {
        let d = tempfile::tempdir().unwrap();
        import_json(d.path(), json!([chatgpt(1700000100.0)]));
        let r = import_json(d.path(), json!([chatgpt(1700000100.0)]));
        assert_eq!((&r["added"], &r["unchanged"]), (&json!(0), &json!(1)));

        let id = only(d.path())["id"].as_str().unwrap().to_owned();
        sessions::write_tags(d.path(), &id, Some(&json!(["Voyages"])));
        let r = import_json(d.path(), json!([chatgpt(1700000200.0)]));
        assert_eq!(r["updated"], 1);
        assert_eq!(only(d.path())["tags"], json!(["Voyages"]));

        let mut m = only(d.path())["messages"].clone();
        m.as_array_mut()
            .unwrap()
            .push(json!({ "role": "user", "text": "Et en hiver ?" }));
        assert!(sessions::write_session(d.path(), &id, &m));
        assert_eq!(
            only(d.path())["title"],
            "Voyage à Lisbonne",
            "its title stays"
        );
        let r = import_json(d.path(), json!([chatgpt(1700000300.0)]));
        assert_eq!(r["kept"], 1);
        assert_eq!(only(d.path())["messages"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn reads_every_part_of_a_zip_and_only_them() {
        let d = tempfile::tempdir().unwrap();
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let o = zip::write::SimpleFileOptions::default();
        for (name, v) in [
            (
                "export/conversations-000.json",
                json!([chatgpt(1700000100.0)]),
            ),
            ("export/conversations-001.json", json!([claude()])),
            ("export/shared_conversations.json", json!([{ "id": "x" }])),
            ("../../evil.json", json!([])),
        ] {
            z.start_file(name, o).unwrap();
            z.write_all(v.to_string().as_bytes()).unwrap();
        }
        let r = import(d.path(), &z.finish().unwrap().into_inner());
        assert_eq!(r["added"], 2);
        assert_eq!(
            sessions::list_sessions(d.path()).as_array().unwrap().len(),
            2
        );
    }

    #[test]
    fn says_what_is_missing() {
        let d = tempfile::tempdir().unwrap();
        assert!(import(d.path(), b"bonjour")["error"].is_string());
        assert!(import_json(d.path(), json!([{ "a": 1 }]))["error"].is_string());
        assert!(import(d.path(), b"PK\x03\x04broken")["error"].is_string());
        // a file cut on the way: what was read is there, and it says so
        let text = json!([chatgpt(1700000100.0), claude()]).to_string();
        let r = import(d.path(), &text.as_bytes()[..text.len() - 20]);
        assert_eq!((&r["added"], &r["whole"]), (&json!(1), &json!(false)));

        let mut long = claude();
        long["chat_messages"][3]["content"] =
            json!([{ "type": "text", "text": "é".repeat(sessions::MESSAGE_MAX + 5) }]);
        let r = import_json(d.path(), json!([long]));
        assert_eq!(r["cut"], 1);
        let id = session_id("Claude.ai", "u-1");
        let s = sessions::read_session(d.path(), &id).unwrap();
        let t = s["messages"][1]["text"].as_str().unwrap();
        assert_eq!(t.chars().count(), sessions::MESSAGE_MAX);
        assert!(t.ends_with(CUT));
    }

    #[test]
    fn half_an_emoji_does_not_stop_the_import() {
        let d = tempfile::tempdir().unwrap();
        let with = |id: &str, text: &str| {
            let mut c = claude();
            c["uuid"] = json!(id);
            c.to_string().replace("Bonne réponse", text)
        };
        let list = [
            with("u-1", "un"),
            with("u-2", r"A\\ud83d \ud83d\ude00 \ud83d é\ude00\n\ud83d"),
            with("u-3", r"non \ud83dx \x"),
            with("u-4", "quatre"),
        ];
        let r = import(d.path(), format!("[{}]", list.join(",")).as_bytes());
        // the third one holds an escape that does not exist: the file itself is broken there
        assert_eq!((&r["added"], &r["whole"]), (&json!(2), &json!(false)));
        let r = import(d.path(), format!("[{},{}]", list[1], list[3]).as_bytes());
        assert_eq!((&r["added"], &r["whole"]), (&json!(1), &json!(true)));
        let s = sessions::read_session(d.path(), &session_id("Claude.ai", "u-2")).unwrap();
        assert_eq!(
            s["messages"][1]["text"],
            "A\\ud83d 😀 \u{fffd} é\u{fffd}\n\u{fffd}"
        );
    }

    #[test]
    fn a_missing_message_does_not_take_the_start_of_the_conversation() {
        let d = tempfile::tempdir().unwrap();
        let mut c = claude();
        c["chat_messages"][2]["parent_message_uuid"] = json!("lost");
        import_json(d.path(), json!([c]));
        let s = only(d.path());
        let m = s["messages"].as_array().unwrap();
        assert_eq!(m.len(), 4);
        assert!(m[0]["text"].as_str().unwrap().starts_with("Première"));
        assert_eq!(m[3]["text"], "Bonne réponse");
    }

    #[test]
    fn an_empty_conversation_does_not_stop_the_import() {
        let d = tempfile::tempdir().unwrap();
        let mut empty = claude();
        empty["uuid"] = json!("u-0");
        empty["chat_messages"] = json!([]);
        let r = import_json(d.path(), json!([empty, claude()]));
        assert_eq!((&r["added"], &r["empty"]), (&json!(1), &json!(1)));
        assert_eq!(r["whole"], true);
    }

    #[test]
    fn an_opening_mark_alone_keeps_the_text() {
        assert_eq!(without_marks("a\u{e200}b c"), "ab c");
    }
}
