// A one-way copy of each meeting note as a Markdown file in a folder the user picks (Obsidian,
// Logseq, a synced folder). Nemos never reads that folder back: what it wrote last is kept in the
// note's own folder (markdown.json).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{DateTime, Local};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::js::string;

/// The chosen folder, in the data folder ("" or no file = off).
pub const CONFIG: &str = "notes-markdown.json";
/// What was written last for one note, in that note's folder.
const SIDECAR: &str = "markdown.json";
const MAX_TITLE_CHARS: usize = 80;
const MAX_TITLE_BYTES: usize = 180;
const UNTITLED: &str = "Sans titre";

static WRITING: Mutex<()> = Mutex::new(());

/// Held while a copy is written. Taken before `meetings::editing()`, never while it is held.
pub(crate) fn writing() -> std::sync::MutexGuard<'static, ()> {
    WRITING.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn chosen_dir(data_dir: &Path) -> String {
    std::fs::read_to_string(data_dir.join(CONFIG))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .map(|v| string(v.get("dir")))
        .unwrap_or_default()
}

/// Turns the copy on in `dir` (created if needed), or off when `dir` is empty.
pub fn set_dir(data_dir: &Path, dir: &str) -> Result<(), String> {
    let dir = dir.trim();
    let conf = data_dir.join(CONFIG);
    if dir.is_empty() {
        let _ = std::fs::remove_file(&conf);
        return Ok(());
    }
    if !Path::new(dir).is_absolute() {
        return Err("Indique le chemin complet du dossier.".to_owned());
    }
    if std::fs::create_dir_all(dir).is_err() {
        return Err("Nemos ne peut pas écrire dans ce dossier. Choisis-en un autre.".to_owned());
    }
    let _ = std::fs::create_dir_all(data_dir);
    std::fs::write(&conf, json!({ "dir": dir }).to_string())
        .map_err(|_| "Nemos ne peut pas enregistrer ce réglage.".to_owned())
}

/// Moves a block's headings down so the highest one sits at `top` (### under a ## section), at most
/// ######, like `NoteExport.nestHeadings` of the page.
pub fn nest_headings(md: &str, top: usize) -> String {
    let re = crate::regex_once::optional_regex(r"(?m)^(#{1,6})(\s)").unwrap();
    let Some(highest) = re.captures_iter(md).map(|c| c[1].len()).min() else {
        return md.to_owned();
    };
    let shift = top.saturating_sub(highest);
    if shift == 0 {
        return md.to_owned();
    }
    re.replace_all(md, |c: &regex::Captures| {
        format!("{}{}", "#".repeat((c[1].len() + shift).min(6)), &c[2])
    })
    .into_owned()
}

/// Text that must stay text in Markdown (a speaker's name, a transcribed sentence, the title): no tag,
/// no emphasis, no heading, like `NoteExport.mdText` of the page.
pub fn md_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if "\\`*_[]<>#".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Where the folder picker opens: the Markdown folder when it exists, else the notes folder.
pub fn picker_start(markdown_dir: &str, notes_dir: &str) -> String {
    let p = Path::new(markdown_dir);
    if !markdown_dir.is_empty() && p.is_absolute() && p.is_dir() {
        markdown_dir.to_owned()
    } else {
        notes_dir.to_owned()
    }
}

/// A YAML double-quoted scalar: always quoted, so `: `, `#`, `[` or a leading `-` stay text.
pub fn yaml_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            // YAML refuses these raw (C0, DEL, C1, BOM, non-characters) or reads them as line breaks
            c if c.is_control()
                || matches!(
                    c,
                    '\u{2028}' | '\u{2029}' | '\u{feff}' | '\u{fffe}' | '\u{ffff}'
                ) =>
            {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn local_time(iso: &str) -> Option<DateTime<Local>> {
    DateTime::parse_from_rfc3339(iso)
        .ok()
        .map(|d| d.with_timezone(&Local))
}

fn title(m: &Value) -> String {
    let t = string(m.get("title"));
    let t = t.trim();
    if t.is_empty() {
        UNTITLED.to_owned()
    } else {
        t.to_owned()
    }
}

/// The local day of the meeting: its calendar start, else when it was recorded or created.
fn day(m: &Value) -> String {
    ["eventStart", "startedAt", "createdAt"]
        .iter()
        .find_map(|k| local_time(&string(m.get(*k))))
        .unwrap_or_else(Local::now)
        .format("%Y-%m-%d")
        .to_string()
}

/// "<YYYY-MM-DD> <title>": no character Windows, macOS or Obsidian links refuse, bounded length.
/// The date in front also keeps a title like "CON" from being a reserved Windows name.
pub fn file_stem(m: &Value) -> String {
    let raw = string(m.get("title"));
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*#^[]".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let mut t: String = cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_TITLE_CHARS)
        .collect();
    while t.len() > MAX_TITLE_BYTES {
        t.pop();
    }
    let t = t.trim_end_matches(['.', ' ']).trim_start();
    let t = if t.is_empty() { UNTITLED } else { t };
    format!("{} {t}", day(m))
}

fn participants(m: &Value) -> Vec<String> {
    m.get("attendees")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|x| {
                    let name = string(x.get("name")).trim().to_owned();
                    if name.is_empty() {
                        string(x.get("email")).trim().to_owned()
                    } else {
                        name
                    }
                })
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// Recorded minutes: the sum of the recordings, else the note's start to end.
fn minutes(m: &Value) -> i64 {
    let span = |v: &Value| -> i64 {
        match (
            local_time(&string(v.get("startedAt"))),
            local_time(&string(v.get("endedAt"))),
        ) {
            (Some(a), Some(b)) => (b - a).num_seconds().max(0),
            _ => 0,
        }
    };
    let mut secs: i64 = m
        .get("recordings")
        .and_then(Value::as_array)
        .map(|r| r.iter().map(span).sum())
        .unwrap_or(0);
    if secs == 0 {
        secs = span(m);
    }
    if secs == 0 {
        0
    } else {
        ((secs + 30) / 60).max(1)
    }
}

fn transcript(m: &Value) -> Vec<String> {
    m.get("transcript")
        .and_then(Value::as_array)
        .map(|t| {
            t.iter()
                .map(|s| {
                    let who = md_text(&string(s.get("speaker")));
                    let text = md_text(&string(s.get("text")));
                    match local_time(&string(s.get("at"))) {
                        Some(at) => format!("**{who}** ({}) : {text}", at.format("%H:%M")),
                        None => format!("**{who}** : {text}"),
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn summary_text(m: &Value) -> String {
    let marks = crate::regex_once::optional_regex(r"◆\s?").unwrap();
    marks
        .replace_all(&string(m.get("summary")), "")
        .trim()
        .to_owned()
}

fn has_content(m: &Value) -> bool {
    !summary_text(m).is_empty()
        || !string(m.get("notes")).trim().is_empty()
        || !transcript(m).is_empty()
}

/// The note as Markdown: YAML properties, then the sections of "Copy all" in the notes page.
pub fn render(m: &Value) -> String {
    let m = &crate::speakers::named(m);
    let title = title(m);
    let mut out = String::from("---\n");
    out.push_str(&format!("title: {}\n", yaml_quote(&title)));
    out.push_str(&format!("date: {}\n", day(m)));
    let people = participants(m);
    if people.is_empty() {
        out.push_str("participants: []\n");
    } else {
        out.push_str("participants:\n");
        for p in &people {
            out.push_str(&format!("  - {}\n", yaml_quote(p)));
        }
    }
    let mins = minutes(m);
    if mins > 0 {
        out.push_str(&format!("duree: {mins}\n"));
    }
    let engines: Vec<String> = m
        .get("engines")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|e| string(Some(e)))
                .filter(|e| !e.is_empty())
                .collect()
        })
        .unwrap_or_default();
    if !engines.is_empty() {
        out.push_str(&format!("moteur: {}\n", yaml_quote(&engines.join(", "))));
    }
    out.push_str(&format!("nemos_id: {}\n", yaml_quote(&string(m.get("id")))));
    out.push_str("---\n\n");
    out.push_str(&format!(
        "# {}",
        md_text(&title.split_whitespace().collect::<Vec<_>>().join(" "))
    ));

    let mut parts: Vec<String> = Vec::new();
    let enh = summary_text(m);
    if !enh.is_empty() {
        parts.push(format!("## Notes améliorées\n\n{}", nest_headings(&enh, 3)));
    }
    let notes = string(m.get("notes"));
    let notes = notes.trim();
    if !notes.is_empty() {
        parts.push(format!("## Mes notes\n\n{}", nest_headings(notes, 3)));
    }
    let lines = transcript(m);
    if !lines.is_empty() {
        parts.push(format!("## Transcription\n\n{}", lines.join("\n\n")));
    }
    for p in parts {
        out.push_str("\n\n");
        out.push_str(&p);
    }
    out.push('\n');
    out
}

/// `file` is `<stem>.md` or `<stem> (n).md`: the note keeps the name it already has.
fn keeps_name(file: &str, stem: &str) -> bool {
    if file == format!("{stem}.md") {
        return true;
    }
    file.strip_prefix(&format!("{stem} ("))
        .and_then(|r| r.strip_suffix(").md"))
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// The first name not taken in `out`. The note's own previous file counts as free, so a title
/// that only changes case still renames on a case-insensitive disk.
fn free_name(out: &Path, stem: &str, previous: &str) -> String {
    let previous = previous.to_lowercase();
    for n in 1..1000 {
        let name = if n == 1 {
            format!("{stem}.md")
        } else {
            format!("{stem} ({n}).md")
        };
        if !out.join(&name).exists() || name.to_lowercase() == previous {
            return name;
        }
    }
    format!(
        "{stem} {}.md",
        crate::meetings::now_iso().replace([':', '.'], "")
    )
}

fn write_atomic(path: &Path, text: &str) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    // A leading dot: Obsidian and most sync tools skip it while it is half written.
    let tmp = path.with_file_name(format!(".{name}.nemos-tmp"));
    if std::fs::write(&tmp, text).is_ok() && std::fs::rename(&tmp, path).is_ok() {
        return true;
    }
    let _ = std::fs::remove_file(&tmp);
    false
}

/// Writes the note's Markdown copy when the copy is on and the text changed. Called on every save
/// of reunion.json: a chunk transcribed or a few keystrokes rewrite the file only if its text moved.
/// Never deletes, never reads the folder's files, never overwrites a file it did not write.
/// The note is read when its turn comes: written again, moved or deleted while a slow folder kept this copy
/// waiting, its last text is copied, or nothing.
pub fn export(data_dir: &Path, id: &str) {
    let dir = chosen_dir(data_dir);
    let out = PathBuf::from(&dir);
    // a vault on an unplugged disk: wait for it rather than recreate it elsewhere
    if dir.is_empty() || !out.is_absolute() || !out.is_dir() {
        return;
    }
    let _guard = writing();
    let side = || crate::meetings::folder(data_dir).0.join(id).join(SIDECAR);
    let (m, prev) = {
        // not between the files of a note being deleted
        let _editing = crate::meetings::editing();
        let Some(m) = crate::meetings::read(data_dir, id) else {
            return;
        };
        let prev: Value = std::fs::read_to_string(side())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null);
        (m, prev)
    };
    let m = &m;
    let previous = if string(prev.get("dir")) == dir {
        string(prev.get("file"))
    } else {
        String::new()
    };
    if previous.is_empty() && !has_content(m) {
        return;
    }
    let text = render(m);
    let hash: String = Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if !previous.is_empty() && string(prev.get("hash")) == hash {
        return;
    }
    let stem = file_stem(m);
    let mut name = if !previous.is_empty() && keeps_name(&previous, &stem) {
        previous.clone()
    } else {
        free_name(&out, &stem, &previous)
    };
    if !previous.is_empty() && name != previous {
        let old = out.join(&previous);
        // a file held open elsewhere keeps its old name rather than leave two copies
        if old.is_file() && std::fs::rename(&old, out.join(&name)).is_err() {
            name = previous.clone();
        }
    }
    if !write_atomic(&out.join(&name), &text) {
        return;
    }
    // deleted meanwhile, its folder does not come back
    let _editing = crate::meetings::editing();
    let _ = std::fs::write(
        side(),
        json!({ "dir": dir, "file": name, "hash": hash }).to_string(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "nemos-md-{name}-{}-{}",
            std::process::id(),
            crate::meetings::now_iso().replace([':', '.'], "")
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn local(iso: &str, fmt: &str) -> String {
        chrono::DateTime::parse_from_rfc3339(iso)
            .unwrap()
            .with_timezone(&chrono::Local)
            .format(fmt)
            .to_string()
    }

    fn export(data: &Path, note_dir: &Path, m: &Value) {
        std::fs::write(note_dir.join("reunion.json"), m.to_string()).unwrap();
        super::export(data, &string(m.get("id")));
    }

    fn note() -> Value {
        json!({
            "id": "2026-12-22-1430-abcd",
            "title": "Point \"budget\" : Q1",
            "createdAt": "2026-12-22T13:25:00.000Z",
            "startedAt": "2026-12-22T13:30:00.000Z",
            "endedAt": "2026-12-22T14:15:00.000Z",
            "recordings": [
                { "rec": 1, "startedAt": "2026-12-22T13:30:00.000Z", "endedAt": "2026-12-22T14:00:00.000Z" },
                { "rec": 2, "startedAt": "2026-12-22T14:05:00.000Z", "endedAt": "2026-12-22T14:15:00.000Z" }
            ],
            "attendees": [{ "name": "Alice Martin", "email": "alice@example.com" }, { "name": "", "email": "bob@example.com" }],
            "engines": ["gemini", "groq"],
            "summary": "## Décisions\n\n- ◆ Budget validé",
            "notes": "Penser au devis",
            "transcript": [
                { "speaker": "Moi", "at": "2026-12-22T13:31:00.000Z", "text": "Bonjour" },
                { "speaker": "Les autres", "at": "2026-12-22T13:32:00.000Z", "text": "Salut" }
            ]
        })
    }

    fn enable(data: &Path, out: &Path) {
        set_dir(data, &out.to_string_lossy()).unwrap();
    }

    fn md_files(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.ends_with(".md"))
            .collect();
        v.sort();
        v
    }

    #[test]
    fn renders_front_matter_then_the_sections() {
        let md = render(&note());
        let date = local("2026-12-22T13:30:00.000Z", "%Y-%m-%d");
        let expected_head = format!(
            "---\ntitle: \"Point \\\"budget\\\" : Q1\"\ndate: {date}\nparticipants:\n  - \"Alice Martin\"\n  - \"bob@example.com\"\nduree: 40\nmoteur: \"gemini, groq\"\nnemos_id: \"2026-12-22-1430-abcd\"\n---\n\n"
        );
        assert!(md.starts_with(&expected_head), "{md}");
        let body = format!(
            "# Point \"budget\" : Q1\n\n## Notes améliorées\n\n### Décisions\n\n- Budget validé\n\n## Mes notes\n\nPenser au devis\n\n## Transcription\n\n**Moi** ({}) : Bonjour\n\n**Les autres** ({}) : Salut\n",
            local("2026-12-22T13:31:00.000Z", "%H:%M"),
            local("2026-12-22T13:32:00.000Z", "%H:%M")
        );
        assert!(md.ends_with(&body), "{md}");
    }

    #[test]
    fn writes_the_names_chosen_for_the_speakers() {
        let mut m = note();
        m["speakerNames"] = json!({ "Les autres": "Claire" });
        let md = render(&m);
        assert!(md.contains("**Claire** ("), "{md}");
        assert!(!md.contains("Les autres"), "{md}");
    }

    #[test]
    fn nests_headings_under_their_section() {
        assert_eq!(
            nest_headings("## Décisions\n- x\n### Détail", 3),
            "### Décisions\n- x\n#### Détail"
        );
        assert_eq!(nest_headings("# A\ntexte\n## B", 3), "### A\ntexte\n#### B");
        assert_eq!(
            nest_headings("### Déjà\n#### Plus bas", 3),
            "### Déjà\n#### Plus bas"
        );
        assert_eq!(nest_headings("- rien\nde titre", 3), "- rien\nde titre");
        assert_eq!(nest_headings("##### Cinq\n# Un", 3), "###### Cinq\n### Un");
        assert_eq!(
            nest_headings("#tag pas un titre\n## Vrai", 3),
            "#tag pas un titre\n### Vrai"
        );
    }

    #[test]
    fn escapes_names_text_and_title() {
        assert_eq!(
            md_text("<b>Al*ce</b> _x_ [l](u) #1 `c` \\"),
            "\\<b\\>Al\\*ce\\</b\\> \\_x\\_ \\[l\\](u) \\#1 \\`c\\` \\\\"
        );
        let mut m = note();
        m["title"] = json!("Point <script> #1");
        m["notes"] = json!("# Mon titre\n**gras** gardé");
        m["transcript"] = json!([{ "speaker": "<img src=x>", "at": "2026-12-22T13:31:00.000Z", "text": "# pas un titre *ni gras*" }]);
        let md = render(&m);
        assert!(md.contains("title: \"Point <script> #1\"\n"), "{md}");
        assert!(md.contains("\n# Point \\<script\\> \\#1\n"), "{md}");
        assert!(
            md.contains("## Mes notes\n\n### Mon titre\n**gras** gardé"),
            "{md}"
        );
        assert!(
            md.contains(&format!(
                "**\\<img src=x\\>** ({}) : \\# pas un titre \\*ni gras\\*",
                local("2026-12-22T13:31:00.000Z", "%H:%M")
            )),
            "{md}"
        );
    }

    #[test]
    fn opens_the_picker_on_the_markdown_folder_when_it_exists() {
        let out = tmp("pick");
        let notes = tmp("pick-notes");
        let n = notes.to_string_lossy().to_string();
        assert_eq!(
            picker_start(&out.to_string_lossy(), &n),
            out.to_string_lossy()
        );
        assert_eq!(picker_start("", &n), n);
        assert_eq!(picker_start("relatif", &n), n);
        assert_eq!(picker_start(&out.join("absent").to_string_lossy(), &n), n);
    }

    #[test]
    fn renders_an_empty_note_with_empty_lists() {
        let md = render(
            &json!({ "id": "2026-12-22-0900-zzzz", "createdAt": "2026-12-22T09:00:00.000Z" }),
        );
        assert!(md.contains("title: \"Sans titre\"\n"), "{md}");
        assert!(md.contains("participants: []\n"), "{md}");
        assert!(!md.contains("duree:"), "{md}");
        assert!(!md.contains("moteur:"), "{md}");
        assert!(md.ends_with("---\n\n# Sans titre\n"), "{md}");
    }

    #[test]
    fn quotes_yaml_strings_safely() {
        assert_eq!(yaml_quote("a: b"), "\"a: b\"");
        assert_eq!(yaml_quote("say \"hi\" \\o/"), "\"say \\\"hi\\\" \\\\o/\"");
        assert_eq!(yaml_quote("l1\nl2\tx"), "\"l1\\nl2\\tx\"");
        assert_eq!(
            yaml_quote("\u{7}\u{85}\u{2028}\u{feff}"),
            "\"\\u0007\\u0085\\u2028\\ufeff\""
        );
        assert_eq!(yaml_quote("- [x] #tag {a}"), "\"- [x] #tag {a}\"");
        assert_eq!(yaml_quote("Émile 日本"), "\"Émile 日本\"");
    }

    #[test]
    fn makes_file_names_safe_everywhere() {
        let date = local("2026-12-22T13:30:00.000Z", "%Y-%m-%d");
        let named = |t: &str| {
            let mut m = note();
            m["title"] = json!(t);
            file_stem(&m)
        };
        assert_eq!(
            named("Point \"budget\" : Q1"),
            format!("{date} Point budget Q1")
        );
        assert_eq!(named("a/b\\c<d>e|f?g*h"), format!("{date} a b c d e f g h"));
        assert_eq!(named("[[lien]] #tag ^x"), format!("{date} lien tag x"));
        assert_eq!(named("  fin. . "), format!("{date} fin"));
        assert_eq!(named("ligne\u{0}\nsuite"), format!("{date} ligne suite"));
        assert_eq!(named(""), format!("{date} Sans titre"));
        assert_eq!(named("???"), format!("{date} Sans titre"));
        // a reserved Windows name is only reserved alone; the date in front keeps it safe
        assert_eq!(named("CON"), format!("{date} CON"));
        let long = named(&"é".repeat(300));
        assert!(long.chars().count() <= 11 + 80, "{long}");
        assert!(long.len() <= 200);
    }

    #[test]
    fn writes_renames_and_never_duplicates() {
        let data = tmp("data");
        let out = tmp("out");
        let note_dir = data.join("reunions").join("2026-12-22-1430-abcd");
        std::fs::create_dir_all(&note_dir).unwrap();
        enable(&data, &out);
        let mut m = note();

        export(&data, &note_dir, &m);
        assert_eq!(md_files(&out).len(), 1);
        let first = md_files(&out)[0].clone();
        assert_eq!(first, format!("{}.md", file_stem(&m)));
        assert_eq!(
            std::fs::read_to_string(out.join(&first)).unwrap(),
            render(&m)
        );

        m["notes"] = json!("Autre chose");
        export(&data, &note_dir, &m);
        assert_eq!(md_files(&out), vec![first.clone()]);
        assert!(std::fs::read_to_string(out.join(&first))
            .unwrap()
            .contains("Autre chose"));

        m["title"] = json!("Nouveau titre");
        export(&data, &note_dir, &m);
        assert_eq!(md_files(&out), vec![format!("{}.md", file_stem(&m))]);

        // another note with the same title and day gets its own file
        let other_dir = data.join("reunions").join("2026-12-22-1500-wxyz");
        std::fs::create_dir_all(&other_dir).unwrap();
        let mut other = m.clone();
        other["id"] = json!("2026-12-22-1500-wxyz");
        export(&data, &other_dir, &other);
        let stem = file_stem(&m);
        assert_eq!(
            md_files(&out),
            vec![format!("{stem} (2).md"), format!("{stem}.md")]
        );

        // the second one keeps its name on the next write
        other["notes"] = json!("encore");
        export(&data, &other_dir, &other);
        assert_eq!(
            md_files(&out),
            vec![format!("{stem} (2).md"), format!("{stem}.md")]
        );
        assert!(std::fs::read_to_string(out.join(format!("{stem} (2).md")))
            .unwrap()
            .contains("encore"));
        assert!(!std::fs::read_to_string(out.join(format!("{stem}.md")))
            .unwrap()
            .contains("encore"));
    }

    #[test]
    fn writes_nothing_when_off_or_empty_or_unchanged() {
        let data = tmp("off");
        let out = tmp("off-out");
        let note_dir = data.join("reunions").join("2026-12-22-1430-abcd");
        std::fs::create_dir_all(&note_dir).unwrap();
        export(&data, &note_dir, &note());
        assert!(md_files(&out).is_empty());

        enable(&data, &out);
        export(
            &data,
            &note_dir,
            &json!({ "id": "2026-12-22-1430-abcd", "title": "Vide", "notes": "", "transcript": [] }),
        );
        assert!(md_files(&out).is_empty());

        let m = note();
        export(&data, &note_dir, &m);
        let name = md_files(&out)[0].clone();
        // a file the user edited is left alone while the note itself does not change
        std::fs::write(out.join(&name), "mine").unwrap();
        export(&data, &note_dir, &m);
        assert_eq!(std::fs::read_to_string(out.join(&name)).unwrap(), "mine");
    }

    #[test]
    fn skips_a_folder_that_is_gone() {
        let data = tmp("gone");
        let out = tmp("gone-out");
        enable(&data, &out);
        std::fs::remove_dir_all(&out).unwrap();
        let note_dir = data.join("reunions").join("2026-12-22-1430-abcd");
        std::fs::create_dir_all(&note_dir).unwrap();
        export(&data, &note_dir, &note());
        assert!(!out.exists());
    }

    #[test]
    fn follows_the_notes_saved_by_the_page() {
        let data = tmp("save");
        let out = tmp("save-out");
        enable(&data, &out);
        let m = crate::meetings::create(&data, &json!({ "title": "Kickoff" }));
        let id = string(m.get("id"));
        assert!(md_files(&out).is_empty());
        crate::meetings::save(&data, &id, &json!({ "notes": "Premier point" }));
        assert_eq!(md_files(&out), vec![format!("{}.md", file_stem(&m))]);
        crate::meetings::save(&data, &id, &json!({ "title": "Kickoff client" }));
        let renamed = crate::meetings::read(&data, &id).unwrap();
        let files = md_files(&out);
        assert_eq!(files, vec![format!("{}.md", file_stem(&renamed))]);
        assert!(std::fs::read_to_string(out.join(&files[0]))
            .unwrap()
            .contains("Premier point"));
    }

    #[test]
    fn keeps_the_choice_in_its_own_file() {
        let data = tmp("conf").join("not-yet");
        assert_eq!(chosen_dir(&data), "");
        assert!(set_dir(&data, "relatif/dossier").is_err());
        let out = tmp("conf-out").join("coffre");
        set_dir(&data, &out.to_string_lossy()).unwrap();
        assert!(out.is_dir());
        assert_eq!(chosen_dir(&data), out.to_string_lossy());
        set_dir(&data, "").unwrap();
        assert_eq!(chosen_dir(&data), "");
        assert!(!data.join(CONFIG).exists());
    }
}
