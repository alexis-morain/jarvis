// The documents of a Dialogue conversation, kept next to its session: `sessions/<id>.docs/`.
// The model writes them with `[[DOCUMENT: name.ext]] … [[FIN_DOCUMENT]]`; Nemos builds the file (office.rs),
// keeps its source so it can be written again, and the versions before. Attached files are copied there too.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::design::with_logo;
use crate::js::string;
use crate::office;
use crate::regex_once::optional_regex;
use crate::sessions;
use crate::studios;

const MAX_SOURCE: usize = 400_000;
const MAX_DOCS: usize = 100;
const KEPT_VERSIONS: usize = 10;
/// What the model is given back of one document.
const MAX_READ: usize = 40_000;

const PROMPT: &str = "DOCUMENTS : tu peux fabriquer des fichiers, qui s'ouvrent à droite de la conversation. Écris le fichier entier entre deux balises, chacune sur sa ligne :
[[DOCUMENT: nom-du-fichier.ext]]
contenu
[[FIN_DOCUMENT]]
L'extension choisit le type :";

/// What to write for each kind, given only when its studio is on (studios.rs).
const KIND_PROMPTS: [(&str, &str); 4] = [
    ("documents", "- .docx et .md : Markdown (titres #, **gras**, *italique*, listes, tableaux | a | b |)."),
    ("presentations", "- .pptx : « # Titre » pour la page de titre (la ligne dessous est le sous-titre), puis « ## Titre » pour chaque diapo avec ses puces « - ». Peu de texte par diapo."),
    ("tableurs", "- .xlsx : « ## Nom de la feuille » puis une ligne par rangée, cellules séparées par « ; », la première rangée en en-tête. Nombres sans unité (12,5), ou avec % ou € ; dates en AAAA-MM-JJ ; formules en anglais avec la virgule entre les arguments (=SUM(B2:B9), =IF(C2>0,\"oui\",\"non\"))."),
    ("maquettes", "- .html : une maquette (page, écran d'application, schéma, petit outil) en UN seul fichier autonome, affichée sous ta réponse : CSS dans <style>, images en SVG dans la page, aucune ressource extérieure, lisible dès 360 px de large. Elle peut être interactive avec un court <script> dans la page : boutons, onglets, interrupteurs, calculs. Le réseau et le stockage n'y marchent pas."),
];

const PROMPT_END: &str = "Fais un fichier seulement quand l'utilisateur en veut un. Hors des balises, dis en une ou deux phrases ce que tu as fait, sans répéter le contenu.
Pour modifier un fichier existant : [[LIRE_DOCUMENT: nom.ext]] seul, à la fin de ta réponse, et Nemos te donne son contenu ; réécris-le ensuite EN ENTIER sous le même nom.";

pub fn folder(data_dir: &Path, session: &str) -> Option<PathBuf> {
    sessions::valid_id(session).then(|| data_dir.join("sessions").join(format!("{session}.docs")))
}

/// A file name that stays in its folder and that Windows, macOS and Linux all accept.
fn clean_name(raw: &str) -> String {
    let cut: String = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|' | '[' | ']')
                // invisible and direction marks could disguise an extension
                && !matches!(*c as u32, 0x200B..=0x200F | 0x202A..=0x202E | 0x2066..=0x2069 | 0xFEFF)
        })
        .collect();
    let cut = cut.split_whitespace().collect::<Vec<_>>().join(" ");
    cut.trim_matches(['.', ' ']).to_owned()
}

fn split_ext(name: &str) -> (&str, String) {
    match name.rsplit_once('.') {
        Some((stem, ext)) => (stem, ext.to_lowercase()),
        None => (name, String::new()),
    }
}

fn join_name(stem: &str, ext: &str) -> String {
    let stem: String = stem.chars().take(80).collect();
    let mut stem = stem.trim_matches(['.', ' ']).to_owned();
    if stem.is_empty() {
        stem = "Document".to_owned();
    }
    // names Windows keeps for itself
    let low = stem.to_lowercase();
    let first = low.split('.').next().unwrap_or("");
    let device = ["con", "prn", "aux", "nul"].contains(&first)
        || (first.len() == 4
            && (first.starts_with("com") || first.starts_with("lpt"))
            && first.ends_with(|c: char| c.is_ascii_digit()));
    if device {
        stem = format!("_{stem}");
    }
    if ext.is_empty() {
        stem
    } else {
        format!("{stem}.{ext}")
    }
}

/// The name of a document the model writes; None when the extension is not one Nemos builds.
pub fn safe_name(raw: &str) -> Option<String> {
    let name = clean_name(raw);
    let (stem, ext) = split_ext(&name);
    let ext = if ext == "htm" { "html".to_owned() } else { ext };
    office::KINDS
        .contains(&ext.as_str())
        .then(|| join_name(stem, &ext))
}

/// The pictures Nemos makes (images.rs).
fn is_picture(ext: &str) -> bool {
    ["png", "jpg", "webp"].contains(&ext)
}

/// The name of a file an answer made: a document, or a picture.
pub fn made_name(raw: &str) -> Option<String> {
    let name = clean_name(raw);
    let (stem, ext) = split_ext(&name);
    if is_picture(&ext) {
        return Some(join_name(stem, &ext));
    }
    safe_name(raw)
}

fn import_name(raw: &str) -> String {
    let name = clean_name(raw);
    let (stem, ext) = split_ext(&name);
    let ext: String = ext
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(10)
        .collect();
    join_name(stem, &ext)
}

fn read_index(dir: &Path) -> Vec<Value> {
    fs::read_to_string(dir.join("index.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.get("docs").and_then(Value::as_array).cloned())
        .unwrap_or_default()
}

fn write_index(dir: &Path, docs: &[Value]) -> bool {
    let text = serde_json::to_string_pretty(&json!({ "docs": docs })).unwrap_or_default();
    fs::write(dir.join("index.json"), text).is_ok()
}

/// The entry of a name, whatever its case (one file on Windows and macOS).
fn entry(dir: &Path, name: &str) -> Option<Value> {
    let low = name.to_lowercase();
    read_index(dir)
        .into_iter()
        .find(|d| string(d.get("name")).to_lowercase() == low)
}

fn source_file(dir: &Path, name: &str) -> PathBuf {
    dir.join("sources").join(format!("{name}.txt"))
}

/// The numbers of the kept versions, oldest first.
fn versions(dir: &Path, name: &str) -> Vec<u64> {
    let prefix = format!("{name}.");
    let mut out: Vec<u64> = fs::read_dir(dir.join("versions"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_str()?
                .strip_prefix(&prefix)?
                .strip_suffix(".txt")?
                .parse()
                .ok()
        })
        .collect();
    out.sort_unstable();
    out
}

fn version_file(dir: &Path, name: &str, n: u64) -> PathBuf {
    dir.join("versions").join(format!("{name}.{n}.txt"))
}

fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A file the user changed in their own app since Nemos wrote it is kept aside, never overwritten.
fn keep_user_edit(dir: &Path, name: &str, known: &str) {
    let Ok(now) = fs::read(dir.join(name)) else {
        return;
    };
    if known.is_empty() || hash(&now) == known {
        return;
    }
    let (stem, ext) = split_ext(name);
    for n in 1..100 {
        let other = dir.join(format!("{stem} (ta version {n}).{ext}"));
        if !other.exists() {
            let _ = fs::write(other, &now);
            return;
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// One file recorded at a time: two pictures done together must not take the same name, nor lose a line of the list.
fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Builds the file and records it. `keep`: the source it replaces becomes a version.
fn save(
    data_dir: &Path,
    dir: &Path,
    name: &str,
    source: &str,
    untrusted: bool,
    keep: bool,
) -> Result<(), String> {
    let (_, kind) = split_ext(name);
    // the source keeps the short mark of the logo, the file gets the picture
    let bytes = office::build(&kind, &with_logo(data_dir, &kind, source))?;
    let failed = |_: std::io::Error| "Le fichier n'a pas pu être enregistré.".to_owned();
    fs::create_dir_all(dir.join("sources")).map_err(failed)?;
    fs::create_dir_all(dir.join("versions")).map_err(failed)?;
    let _lock = one_at_a_time();
    let mut docs = read_index(dir);
    let at = docs.iter().position(|d| string(d.get("name")) == name);
    if at.is_none() && docs.len() >= MAX_DOCS {
        return Err("Cette conversation a déjà trop de documents.".to_owned());
    }
    let old = at.map(|i| docs.remove(i)).unwrap_or(Value::Null);
    if let Ok(before) = fs::read_to_string(source_file(dir, name)) {
        if keep && before != source {
            let n = versions(dir, name).last().map_or(1, |n| n + 1);
            fs::write(version_file(dir, name, n), before).map_err(failed)?;
            let all = versions(dir, name);
            for n in all.iter().take(all.len().saturating_sub(KEPT_VERSIONS)) {
                let _ = fs::remove_file(version_file(dir, name, *n));
            }
        }
    }
    keep_user_edit(dir, name, &string(old.get("sha")));
    fs::write(source_file(dir, name), source).map_err(failed)?;
    fs::write(dir.join(name), &bytes).map_err(failed)?;
    docs.insert(
        0,
        json!({ "name": name, "updated": now_ms(), "untrusted": untrusted, "sha": hash(&bytes) }),
    );
    if write_index(dir, &docs) {
        Ok(())
    } else {
        Err("Le fichier n'a pas pu être enregistré.".to_owned())
    }
}

/// Creates or rewrites a document. -> its real name.
pub fn write(
    data_dir: &Path,
    session: &str,
    raw_name: &str,
    source: &str,
    untrusted: bool,
) -> Result<String, String> {
    let dir = folder(data_dir, session).ok_or("Conversation inconnue.")?;
    let name = safe_name(raw_name).ok_or_else(|| {
        format!(
            "« {} » : Nemos fabrique des .docx, .xlsx, .pptx, .md et .html.",
            clean_name(raw_name)
        )
    })?;
    if let Some(studio) = off_studio(data_dir, &name) {
        return Err(studios::off_message(studio));
    }
    if source.chars().count() > MAX_SOURCE {
        return Err(format!("« {name} » est trop long."));
    }
    let name = entry(&dir, &name).map_or(name, |e| string(e.get("name")));
    save(data_dir, &dir, &name, source, untrusted, true)?;
    Ok(name)
}

/// The folder of a conversation that can still take a document.
pub fn room(data_dir: &Path, session: &str) -> Result<PathBuf, String> {
    let dir = folder(data_dir, session).ok_or("Conversation inconnue.")?;
    if read_index(&dir).len() >= MAX_DOCS {
        return Err("Cette conversation a déjà trop de documents.".to_owned());
    }
    Ok(dir)
}

/// Keeps a picture made for the user (images.rs), always as a new file. Its source is what was asked for, `by` the
/// service that drew it. -> its name.
pub fn add_image(
    data_dir: &Path,
    session: &str,
    prompt: &str,
    (bytes, ext): (&[u8], &str),
    by: &str,
    untrusted: bool,
) -> Result<String, String> {
    let _lock = one_at_a_time();
    let dir = room(data_dir, session)?;
    let failed = |_: std::io::Error| "Le fichier n'a pas pu être enregistré.".to_owned();
    fs::create_dir_all(dir.join("sources")).map_err(failed)?;
    // a short name, cut between two words
    let mut stem = String::new();
    for word in clean_name(&prompt.replace(['/', '\\', '.'], " ")).split(' ') {
        if !stem.is_empty() && stem.chars().count() + word.chars().count() > 40 {
            break;
        }
        stem = format!("{stem} {word}").trim().to_owned();
    }
    let stem = stem.trim_end_matches(|c: char| !c.is_alphanumeric());
    let name = (1..=2 * MAX_DOCS)
        .map(|n| match n {
            1 => join_name(stem, ext),
            _ => join_name(
                &format!("{} ({n})", stem.chars().take(60).collect::<String>()),
                ext,
            ),
        })
        .find(|n| entry(&dir, n).is_none() && !dir.join(n).exists())
        .ok_or("Le fichier n'a pas pu être enregistré.")?;
    fs::write(source_file(&dir, &name), prompt).map_err(failed)?;
    fs::write(dir.join(&name), bytes).map_err(failed)?;
    let mut docs = read_index(&dir);
    docs.insert(
        0,
        json!({ "name": name, "updated": now_ms(), "untrusted": untrusted, "sha": hash(bytes), "by": by }),
    );
    if write_index(&dir, &docs) {
        Ok(name)
    } else {
        Err("Le fichier n'a pas pu être enregistré.".to_owned())
    }
}

/// Back to the version before.
pub fn undo(data_dir: &Path, session: &str, name: &str) -> Result<(), String> {
    let dir = folder(data_dir, session).ok_or("Conversation inconnue.")?;
    let e = entry(&dir, name).ok_or("Document introuvable.")?;
    let name = string(e.get("name"));
    let n = versions(&dir, &name)
        .last()
        .copied()
        .ok_or("Il n'y a pas de version plus ancienne.")?;
    let file = version_file(&dir, &name, n);
    let source = fs::read_to_string(&file).map_err(|_| "Version illisible.")?;
    let untrusted = e.get("untrusted") == Some(&json!(true));
    save(data_dir, &dir, &name, &source, untrusted, false)?;
    let _ = fs::remove_file(file);
    Ok(())
}

/// One document for the page: its source and what it needs to draw it.
pub fn read(data_dir: &Path, session: &str, name: &str) -> Option<Value> {
    let dir = folder(data_dir, session)?;
    let e = entry(&dir, name)?;
    let name = string(e.get("name"));
    let (_, kind) = split_ext(&name);
    let source = fs::read_to_string(source_file(&dir, &name)).ok()?;
    let shown = with_logo(data_dir, &kind, &source);
    // a mock-up, in the enclosed page that lets its scripts run without reaching Nemos nor the network
    let run = (kind == "html").then(|| crate::artefacts::run_page(&shown));
    Some(json!({
        "run": run,
        "untrusted": e.get("untrusted") == Some(&json!(true)),
        "name": name,
        "kind": kind,
        "by": e.get("by"),
        "source": source,
        "preview": office::preview(&kind, &shown),
        "versions": versions(&dir, &name).len(),
    }))
}

/// -> (real name, source, written from outside data).
pub fn source_of(data_dir: &Path, session: &str, name: &str) -> Option<(String, String, bool)> {
    let dir = folder(data_dir, session)?;
    let e = entry(&dir, name)?;
    let name = string(e.get("name"));
    let source = fs::read_to_string(source_file(&dir, &name)).ok()?;
    Some((name, source, e.get("untrusted") == Some(&json!(true))))
}

/// The documents and the attached files of a conversation.
pub fn list(data_dir: &Path, session: &str) -> Value {
    let Some(dir) = folder(data_dir, session) else {
        return json!({ "docs": [], "imports": [] });
    };
    let docs: Vec<Value> = read_index(&dir)
        .iter()
        .map(|d| json!({ "name": d.get("name"), "updated": d.get("updated") }))
        .collect();
    let mut imports: Vec<String> = fs::read_dir(dir.join("imports"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    imports.sort();
    json!({ "docs": docs, "imports": imports })
}

/// The path of a document or of an attached file, only one that is listed.
pub fn path_of(data_dir: &Path, session: &str, name: &str, import: bool) -> Option<PathBuf> {
    let dir = folder(data_dir, session)?;
    if import {
        let found = list(data_dir, session)["imports"]
            .as_array()?
            .iter()
            .any(|x| x.as_str() == Some(name));
        return found.then(|| dir.join("imports").join(name));
    }
    let e = entry(&dir, name)?;
    Some(dir.join(string(e.get("name"))))
}

/// Copies the files of a question into the conversation's folder.
pub fn keep_imports(data_dir: &Path, session: &str, attachments: &Value) {
    let Some(dir) = folder(data_dir, session).map(|d| d.join("imports")) else {
        return;
    };
    for a in attachments.as_array().into_iter().flatten() {
        let bytes = match a.get("data").and_then(Value::as_str) {
            Some(data) => base64::engine::general_purpose::STANDARD.decode(data).ok(),
            None => a
                .get("text")
                .and_then(Value::as_str)
                .map(|t| t.as_bytes().to_vec()),
        };
        let Some(bytes) = bytes else { continue };
        if fs::create_dir_all(&dir).is_err() {
            return;
        }
        let name = import_name(&string(a.get("name")));
        let (stem, ext) = split_ext(&name);
        // the same file again is not copied twice; another one with the same name gets a number
        for n in 1..100 {
            let next = if n == 1 {
                name.clone()
            } else {
                join_name(&format!("{stem} ({n})"), &ext)
            };
            let file = dir.join(next);
            match fs::read(&file) {
                Ok(old) if old == bytes => break,
                Ok(_) => continue,
                Err(_) => {
                    let _ = fs::write(file, &bytes);
                    break;
                }
            }
        }
    }
}

/// With the conversation.
pub fn delete_all(data_dir: &Path, session: &str) {
    if let Some(dir) = folder(data_dir, session) {
        let _ = fs::remove_dir_all(dir);
    }
}

/// Opens a document with its default app, or shows it in its folder. An attached file of another kind
/// (a script, a program…) is only ever shown.
pub fn open(path: &Path, reveal: bool) -> bool {
    const OPENABLE: [&str; 12] = [
        "docx", "xlsx", "pptx", "md", "pdf", "txt", "csv", "png", "jpg", "jpeg", "gif", "webp",
    ];
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let (_, ext) = split_ext(name);
    let imported = path
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|n| n == "imports");
    let openable = !reveal && (OPENABLE.contains(&ext.as_str()) || (ext == "html" && !imported));
    let (cmd, args) = crate::code_side::open_command(path, openable, std::env::consts::OS);
    std::process::Command::new(cmd)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .is_ok()
}

// ---------- what the model writes and reads ----------

/// Added to the orders of the Dialogue; empty when every documents studio is off.
pub fn prompt(data_dir: &Path) -> String {
    let kinds: Vec<&str> = KIND_PROMPTS
        .iter()
        .filter(|(studio, _)| studios::is_on(data_dir, studio))
        .map(|(_, text)| *text)
        .collect();
    if kinds.is_empty() {
        return String::new();
    }
    format!("\n\n{PROMPT}\n{}\n{PROMPT_END}", kinds.join("\n"))
}

/// The studio this file needs, when it is off.
pub fn off_studio(data_dir: &Path, name: &str) -> Option<&'static str> {
    let studio = studios::of_kind(&split_ext(&safe_name(name)?).1);
    (!studios::is_on(data_dir, studio)).then_some(studio)
}

/// One `[[DOCUMENT: …]]` block of an answer; `cut` when the answer stopped before its end.
pub struct Written {
    pub name: String,
    pub content: String,
    pub cut: bool,
}

/// A code fence around the whole content is not part of the file.
fn unfenced(content: &str) -> &str {
    let t = content.trim_matches(['\n', '\r']);
    let s = t.trim();
    if s.starts_with("```") && s.ends_with("```") && s.len() > 6 {
        if let Some((_, rest)) = s.split_once('\n') {
            return rest.trim_end_matches('`').trim_end_matches(['\n', '\r']);
        }
    }
    t
}

/// Takes the document blocks out of an answer. This runs before any other tag is read: what a
/// document contains is never an order.
pub fn take(raw: &str) -> (String, Vec<Written>) {
    let (Some(start), Some(end)) = (
        optional_regex(r"(?i)\[\[[ \t]*DOCUMENT[ \t]*:[ \t]*([^\n]*?)[ \t]*\]\][ \t]*\r?\n?"),
        optional_regex(r"(?i)\[\[\s*FIN[_ ]DOCUMENT\s*\]\]"),
    ) else {
        return (raw.to_owned(), Vec::new());
    };
    let mut text = String::new();
    let mut out = Vec::new();
    let mut rest = raw;
    while let Some(c) = start.captures(rest) {
        let Some(head) = c.get(0) else { break };
        text.push_str(&rest[..head.start()]);
        let after = &rest[head.end()..];
        let (content, next, cut) = match end.find(after) {
            Some(m) => (&after[..m.start()], &after[m.end()..], false),
            None => (after, "", true),
        };
        out.push(Written {
            name: c[1].to_owned(),
            content: unfenced(content).to_owned(),
            cut,
        });
        rest = next;
    }
    text.push_str(rest);
    (text.trim().to_owned(), out)
}

/// `[[LIRE_DOCUMENT: name]]`: what the model wants to read before changing it.
pub fn take_reads(raw: &str) -> (String, Vec<String>) {
    let Some(re) = optional_regex(r"(?i)\[\[\s*LIRE[_ ]DOCUMENT\s*:\s*([^\n]*?)\s*\]\]") else {
        return (raw.to_owned(), Vec::new());
    };
    let names = re.captures_iter(raw).map(|c| c[1].to_owned()).collect();
    (re.replace_all(raw, "").trim().to_owned(), names)
}

/// The list given with each question, so the model knows what it can change.
pub fn context(data_dir: &Path, session: &str) -> String {
    let docs = list(data_dir, session)["docs"].clone();
    let names: Vec<String> = docs
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| format!("- {}", string(d.get("name"))))
        .collect();
    if names.is_empty() {
        return String::new();
    }
    format!(
        "\n\nDOCUMENTS DE CETTE CONVERSATION (le plus récent d'abord) :\n{}",
        names.join("\n")
    )
}

/// The source of a document for the model, framed as data. -> (context, written from outside data).
pub fn read_context(data_dir: &Path, session: &str, name: &str) -> (String, bool) {
    let found = source_of(data_dir, session, name);
    let Some((name, source, untrusted)) = found else {
        return (
            format!("\n\nDOCUMENT INTROUVABLE : « {} ».", clean_name(name)),
            false,
        );
    };
    let safe: String = source
        .replace("<<<", "« ")
        .replace(">>>", " »")
        .chars()
        .take(MAX_READ)
        .collect();
    let cut = if source.chars().count() > MAX_READ {
        "\n(fin coupée : trop long, ne réécris pas ce fichier, propose plutôt une nouvelle version sous un autre nom)"
    } else {
        ""
    };
    (
        format!(
            "\n\nCONTENU ACTUEL DE « {name} » :\n<<<DOCUMENT>>>\n{safe}\n<<<FIN_DOCUMENT>>>{cut}"
        ),
        untrusted,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: &str = "2026-01-01-101010-abcd";

    #[test]
    fn keeps_a_picture_with_the_conversation() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let prompt = "../../Un chat roux qui dort sur un canapé vert, façon aquarelle.exe";
        let add = || add_image(d, S, prompt, (b"octets", "png"), "OpenAI · m", true).unwrap();
        let (one, two) = (add(), add());
        assert_eq!(one, "Un chat roux qui dort sur un canapé vert.png");
        assert_eq!(two, "Un chat roux qui dort sur un canapé vert (2).png");
        let path = path_of(d, S, &one, false).unwrap();
        assert_eq!(path.parent(), folder(d, S).as_deref());
        assert_eq!(fs::read(path).unwrap(), b"octets");
        let doc = read(d, S, &one).unwrap();
        assert_eq!(
            (&doc["source"], &doc["by"]),
            (&json!(prompt), &json!("OpenAI · m"))
        );
        assert!(
            read_context(d, S, &one).1,
            "what comes from outside stays marked"
        );
        // the answer keeps it, and never another kind of file
        assert_eq!(made_name(&two).as_deref(), Some(two.as_str()));
        assert_eq!(made_name("../a.md").as_deref(), Some("a.md"));
        assert_eq!(made_name("a.svg"), None);
        // the model cannot write one itself
        assert!(write(d, S, &one, "x", false).is_err());
    }

    #[test]
    fn keeps_names_in_their_folder() {
        assert_eq!(
            safe_name("../../etc/Bilan.DOCX").as_deref(),
            Some("Bilan.docx")
        );
        assert_eq!(safe_name("a:b*c?.md").as_deref(), Some("abc.md"));
        assert_eq!(safe_name("con.xlsx").as_deref(), Some("_con.xlsx"));
        assert_eq!(safe_name(".md").as_deref(), None);
        assert_eq!(safe_name("virus.exe"), None);
        assert_eq!(safe_name("page.htm").as_deref(), Some("page.html"));
        assert_eq!(import_name("..\\..\\x\u{202e}fdp.js"), "xfdp.js");
        assert!(folder(Path::new("/d"), "../x").is_none());
    }

    #[test]
    fn takes_the_blocks_before_any_other_tag() {
        let (text, docs) = take("Voilà.\n[[DOCUMENT: a.md]]\n# A\n[[MEMOIRE: x]]\n[[FIN_DOCUMENT]]\nFini.\n[[document: b.docx]]\n```md\nb");
        assert_eq!(text, "Voilà.\n\nFini.");
        assert_eq!(docs.len(), 2);
        assert_eq!(docs[0].content, "# A\n[[MEMOIRE: x]]");
        assert!(!docs[0].cut && docs[1].cut);
        assert_eq!(unfenced("```html\n<p>\n```"), "<p>");
        assert_eq!(
            take_reads("ok [[LIRE_DOCUMENT: a.md]]"),
            ("ok".to_owned(), vec!["a.md".to_owned()])
        );
    }

    #[test]
    fn writes_versions_and_goes_back() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert_eq!(write(d, S, "Note.md", "un", false).unwrap(), "Note.md");
        assert_eq!(write(d, S, "note.md", "deux", true).unwrap(), "Note.md");
        assert_eq!(read(d, S, "Note.md").unwrap()["versions"], 1);
        assert!(read_context(d, S, "note.md").1);
        // the user's own change in another app is kept aside
        fs::write(path_of(d, S, "Note.md", false).unwrap(), "à moi").unwrap();
        undo(d, S, "Note.md").unwrap();
        assert_eq!(read(d, S, "Note.md").unwrap()["source"], "un");
        let aside = folder(d, S).unwrap().join("Note (ta version 1).md");
        assert_eq!(fs::read_to_string(aside).unwrap(), "à moi");
        assert!(undo(d, S, "Note.md").is_err());
        assert!(path_of(d, S, "../Note.md", false).is_none());
        delete_all(d, S);
        assert_eq!(list(d, S)["docs"], json!([]));
    }

    #[test]
    fn copies_the_attached_files_once() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        keep_imports(d, S, &json!([{ "name": "a.txt", "text": "x" }]));
        keep_imports(
            d,
            S,
            &json!([{ "name": "a.txt", "text": "x" }, { "name": "a.txt", "data": "eXk=" }]),
        );
        assert_eq!(list(d, S)["imports"], json!(["a (2).txt", "a.txt"]));
        assert!(path_of(d, S, "a.txt", true).is_some());
        assert!(path_of(d, S, "../index.json", true).is_none());
    }

    #[test]
    fn pictures_done_together_are_all_kept() {
        let d = tempfile::tempdir().unwrap();
        let add = |n: u8| add_image(d.path(), "s-12345", "un chat", (&[n], "png"), "x", false);
        let mut names: Vec<String> = std::thread::scope(|s| {
            let all: Vec<_> = (0..8).map(|n| s.spawn(move || add(n).unwrap())).collect();
            all.into_iter().map(|t| t.join().unwrap()).collect()
        });
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 8);
        assert_eq!(
            list(d.path(), "s-12345")["docs"].as_array().unwrap().len(),
            8
        );
    }
}
