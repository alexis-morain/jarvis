// The home's design charter (`charte.json`) and pinned artefacts (`artefacts.json`): copies of documents of the
// Dialogue, or files imported from elsewhere. An artefact is untrusted content: it only ever runs enclosed.

use std::fs;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::documents;
use crate::js::string;
use crate::office;
use crate::regex_once::optional_regex;

const ITEMS: &str = "artefacts.json";
const CHARTER: &str = "charte.json";
const MAX_SOURCE: usize = 400_000;
const MAX_ITEMS: usize = 60;
const MAX_COLORS: usize = 8;
const CHARTER_FIELDS: [(&str, &str, usize); 4] = [
    ("titleFont", "Police des titres", 100),
    ("textFont", "Police du texte", 100),
    ("tone", "Ton des textes", 500),
    ("notes", "Logo et remarques", 2000),
];

const LINK: &str = "Nemos ne peut pas lire ce lien (il faut ton compte) : ouvre l'artefact dans Claude, télécharge-le ou copie son code, puis importe le fichier ou colle le code ici.";
const REACT: &str = "Nemos ne sait pas afficher un artefact React (.jsx) : demande à Claude « la même chose en une seule page HTML », puis importe ce fichier.";
const KIND: &str = "Nemos importe des fichiers .html, .svg ou .md.";
const UNREADABLE: &str = "Le fichier des artefacts est illisible.";
const NOT_SAVED: &str = "Impossible d'enregistrer.";

/// What an installed app may do: its own inline code, nothing from or to the network. It covers the frame
/// inside too, and `frame-src` keeps that frame from being sent to another address.
const RUN_POLICY: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:; connect-src 'none'; frame-src 'none'; form-action 'none'; base-uri 'none'; webrtc 'block'";

// An enclosed page has no storage and would stop at the first use: a memory that lasts as long as it is open.
// WebRTC is not covered by the policy above in every webview.
const RUN_SHIM: &str = "<script>for(const k of['localStorage','sessionStorage']){const m=new Map();Object.defineProperty(window,k,{value:{getItem:n=>m.has(String(n))?m.get(String(n)):null,setItem:(n,v)=>{m.set(String(n),String(v))},removeItem:n=>{m.delete(String(n))},clear:()=>m.clear(),key:i=>[...m.keys()][i]??null,get length(){return m.size}}})}for(const k of['RTCPeerConnection','webkitRTCPeerConnection'])Object.defineProperty(window,k,{value:undefined});</script>";

static LOCK: Mutex<()> = Mutex::new(());

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// A file that can't be read is never written over.
fn load(data_dir: &Path) -> Result<Vec<Value>, String> {
    let Ok(text) = fs::read_to_string(data_dir.join(ITEMS)) else {
        return Ok(Vec::new());
    };
    serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|v| v.get("items").and_then(Value::as_array).cloned())
        .ok_or_else(|| UNREADABLE.to_owned())
}

fn store(data_dir: &Path, items: &[Value]) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&json!({ "items": items })).unwrap_or_default();
    fs::write(data_dir.join(ITEMS), text).map_err(|_| NOT_SAVED.to_owned())
}

fn find(data_dir: &Path, id: &str) -> Option<Value> {
    load(data_dir)
        .ok()?
        .into_iter()
        .find(|a| string(a.get("id")) == id)
}

/// The list of the home, without the sources.
pub fn list(data_dir: &Path) -> Value {
    let items: Vec<Value> = load(data_dir)
        .unwrap_or_default()
        .iter()
        .map(|a| json!({ "id": a.get("id"), "name": a.get("name"), "kind": a.get("kind"), "app": a.get("app"), "at": a.get("at") }))
        .collect();
    json!({ "items": items })
}

/// One artefact with what the page draws; `run` is the enclosed page of a mock-up.
pub fn read(data_dir: &Path, id: &str) -> Option<Value> {
    let a = find(data_dir, id)?;
    let (kind, source) = (string(a.get("kind")), string(a.get("source")));
    let run = (kind == "html").then(|| run_page(&source));
    Some(json!({
        "id": a.get("id"),
        "name": a.get("name"),
        "kind": kind,
        "app": a.get("app"),
        "source": source,
        "preview": office::preview(&kind, &source),
        "run": run,
    }))
}

/// -> (file name, bytes), to download it.
pub fn file(data_dir: &Path, id: &str) -> Option<(String, Vec<u8>)> {
    let a = find(data_dir, id)?;
    let kind = string(a.get("kind"));
    let bytes = office::build(&kind, &string(a.get("source"))).ok()?;
    Some((format!("{}.{kind}", string(a.get("name"))), bytes))
}

/// Adds an artefact, or refreshes the one pinned from the same document. -> its id.
fn put(
    data_dir: &Path,
    name: &str,
    kind: &str,
    source: &str,
    from: &str,
    untrusted: bool,
) -> Result<String, String> {
    if source.chars().count() > MAX_SOURCE {
        return Err("Ce fichier est trop long.".to_owned());
    }
    let _guard = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let mut items = load(data_dir)?;
    let same = (!from.is_empty())
        .then(|| items.iter().position(|a| string(a.get("from")) == from))
        .flatten();
    if let Some(i) = same {
        items[i]["source"] = json!(source);
        items[i]["untrusted"] = json!(untrusted);
        let id = string(items[i].get("id"));
        store(data_dir, &items)?;
        return Ok(id);
    }
    if items.len() >= MAX_ITEMS {
        return Err("Tu as déjà trop d'artefacts : supprimes-en un.".to_owned());
    }
    let taken = |n: &str| items.iter().any(|a| string(a.get("name")) == n);
    let name = if taken(name) {
        (2..)
            .map(|n| format!("{name} ({n})"))
            .find(|n| !taken(n))
            .unwrap_or_else(|| name.to_owned())
    } else {
        name.to_owned()
    };
    let at = now_ms();
    let id = (at..)
        .map(|n| format!("a{n:x}"))
        .find(|id| !items.iter().any(|a| string(a.get("id")) == *id))
        .unwrap_or_default();
    items.insert(
        0,
        json!({ "id": id, "name": name, "kind": kind, "source": source, "from": from, "untrusted": untrusted, "app": false, "at": at }),
    );
    store(data_dir, &items)?;
    Ok(id)
}

/// Keeps a copy of a document of a conversation.
pub fn pin(data_dir: &Path, session: &str, name: &str) -> Result<String, String> {
    let (name, source, untrusted) =
        documents::source_of(data_dir, session, name).ok_or("Document introuvable.")?;
    let (stem, kind) = name.rsplit_once('.').ok_or("Document introuvable.")?;
    let from = format!("{session}/{name}");
    put(data_dir, stem, kind, &source, &from, untrusted)
}

/// An SVG drawing shown as a page.
fn svg_page(svg: &str) -> String {
    format!("<!doctype html>\n<meta charset=\"utf-8\">\n<style>body{{margin:0}}svg{{max-width:100%;height:auto}}</style>\n{svg}")
}

/// What an imported file or pasted text is. -> (kind, source).
fn recognise(file_name: &str, content: &str) -> Result<(&'static str, String), &'static str> {
    let text = content.trim();
    let low = text.to_lowercase();
    if (low.starts_with("http://") || low.starts_with("https://"))
        && !text.contains(char::is_whitespace)
    {
        return Err(LINK);
    }
    let ext = file_name
        .rsplit_once('.')
        .map_or(String::new(), |x| x.1.to_lowercase());
    let markup = low.starts_with('<');
    let react = !markup
        && optional_regex(r#"(?m)^\s*(import\s[^\n]*from\s+['"]react['"]|export\s+default\s)"#)
            .is_some_and(|re| re.is_match(text));
    let svg = low.starts_with("<svg") || (low.starts_with("<?xml") && low.contains("<svg"));
    match ext.as_str() {
        "jsx" | "tsx" => Err(REACT),
        "svg" => Ok(("html", svg_page(text))),
        "html" | "htm" => Ok(("html", text.to_owned())),
        "md" | "markdown" | "txt" => Ok(("md", text.to_owned())),
        "" if react => Err(REACT),
        "" if svg => Ok(("html", svg_page(text))),
        "" if markup => Ok(("html", text.to_owned())),
        "" => Ok(("md", text.to_owned())),
        _ => Err(KIND),
    }
}

/// A file or pasted code brought in by the user. `name`: the file's, empty for pasted code.
pub fn import(data_dir: &Path, name: &str, content: &str) -> Result<String, String> {
    if content.trim().is_empty() {
        return Err("Choisis un fichier ou colle du code.".to_owned());
    }
    let (kind, source) = recognise(name, content)?;
    let stem = name.rsplit_once('.').map_or(name, |x| x.0).trim();
    // the same rules as a document's name, so that it can be written again as one
    let stem = (!stem.is_empty())
        .then(|| documents::safe_name(&format!("{stem}.{kind}")))
        .flatten()
        .and_then(|n| n.rsplit_once('.').map(|x| x.0.to_owned()))
        .unwrap_or_else(|| "Artefact".to_owned());
    put(data_dir, &stem, kind, &source, "", true)
}

fn change(data_dir: &Path, id: &str, edit: impl Fn(&mut Vec<Value>, usize)) -> Result<(), String> {
    let _guard = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let mut items = load(data_dir)?;
    let i = items
        .iter()
        .position(|a| string(a.get("id")) == id)
        .ok_or("Artefact introuvable.")?;
    edit(&mut items, i);
    store(data_dir, &items)
}

/// Shown among the apps of the home, or not.
pub fn set_app(data_dir: &Path, id: &str, on: bool) -> Result<(), String> {
    change(data_dir, id, |items, i| items[i]["app"] = json!(on))
}

pub fn remove(data_dir: &Path, id: &str) -> Result<(), String> {
    change(data_dir, id, |items, i| {
        items.remove(i);
    })
}

/// Puts a copy in a conversation, as one of its documents. -> the document's name.
pub fn remix(data_dir: &Path, id: &str, session: &str) -> Result<String, String> {
    let a = find(data_dir, id).ok_or("Artefact introuvable.")?;
    documents::write(
        data_dir,
        session,
        &format!("{}.{}", string(a.get("name")), string(a.get("kind"))),
        &string(a.get("source")),
        a.get("untrusted") != Some(&json!(false)),
    )
}

/// The page that shows a mock-up: a wrapper carrying the policy, the artefact in a frame inside it.
pub fn run_page(source: &str) -> String {
    let rest = optional_regex(r"(?i)^\s*<!doctype[^>]*>\s*")
        .map(|re| re.replace(source, "").into_owned())
        .unwrap_or_else(|| source.to_owned());
    let inner = format!("<!doctype html>\n<meta charset=\"utf-8\">\n{RUN_SHIM}\n{rest}")
        .replace('&', "&amp;")
        .replace('"', "&quot;");
    format!("<!doctype html>\n<meta charset=\"utf-8\">\n<meta http-equiv=\"Content-Security-Policy\" content=\"{RUN_POLICY}\">\n<style>html,body{{margin:0;height:100%}}iframe{{border:0;width:100%;height:100%;display:block;background:#fff}}</style>\n<iframe sandbox=\"allow-scripts\" srcdoc=\"{inner}\"></iframe>\n")
}

// ---------- the design charter ----------

fn hex_color(c: &str) -> bool {
    c.strip_prefix('#')
        .is_some_and(|h| h.len() == 6 && h.chars().all(|x| x.is_ascii_hexdigit()))
}

fn clean_charter(raw: &Value) -> Value {
    let colors: Vec<String> = raw
        .get("colors")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|c| hex_color(c))
        .take(MAX_COLORS)
        .map(str::to_lowercase)
        .collect();
    let mut out = json!({ "colors": colors });
    for (key, _, max) in CHARTER_FIELDS {
        let text: String = string(raw.get(key)).trim().chars().take(max).collect();
        out[key] = json!(text);
    }
    out
}

pub fn charter(data_dir: &Path) -> Value {
    let raw = fs::read_to_string(data_dir.join(CHARTER))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .unwrap_or(Value::Null);
    clean_charter(&raw)
}

pub fn save_charter(data_dir: &Path, raw: &Value) -> Result<Value, String> {
    let clean = clean_charter(raw);
    let text = serde_json::to_string_pretty(&clean).unwrap_or_default();
    fs::write(data_dir.join(CHARTER), text).map_err(|_| NOT_SAVED.to_owned())?;
    Ok(clean)
}

/// Added to the orders when the Dialogue may make documents; empty without a charter.
pub fn charter_orders(data_dir: &Path) -> String {
    let c = charter(data_dir);
    let mut lines = Vec::new();
    let colors: Vec<&str> = c["colors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if !colors.is_empty() {
        lines.push(format!(
            "Couleurs (la première est la principale) : {}",
            colors.join(", ")
        ));
    }
    for (key, label, _) in CHARTER_FIELDS {
        let text = string(c.get(key));
        if !text.is_empty() {
            lines.push(format!("{label} : {text}"));
        }
    }
    if lines.is_empty() {
        return String::new();
    }
    format!(
        "\n\nCHARTE GRAPHIQUE de l'utilisateur, à suivre dans les documents et les maquettes que tu fabriques, sauf demande contraire (les polices doivent déjà être sur l'ordinateur, avec une police de secours) :\n{}",
        lines.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: &str = "2026-01-01-101010-abcd";

    #[test]
    fn recognises_what_is_imported() {
        assert_eq!(recognise("", "https://claude.ai/public/x"), Err(LINK));
        assert_eq!(recognise("a.jsx", "<div/>"), Err(REACT));
        assert_eq!(
            recognise("", "import React from 'react';\nexport default 1"),
            Err(REACT)
        );
        assert_eq!(recognise("a.pdf", "%PDF"), Err(KIND));
        assert_eq!(recognise("", "<h1>a</h1>").map(|x| x.0), Ok("html"));
        assert_eq!(recognise("", "# Titre").map(|x| x.0), Ok("md"));
        assert!(
            recognise("a.svg", "<svg/>").is_ok_and(|x| x.0 == "html" && x.1.ends_with("<svg/>"))
        );
    }

    #[test]
    fn pins_installs_and_remixes() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        documents::write(d, S, "Page.html", "<p>un</p>", false).unwrap();
        let id = pin(d, S, "Page.html").unwrap();
        documents::write(d, S, "Page.html", "<p>deux</p>", false).unwrap();
        assert_eq!(pin(d, S, "Page.html").unwrap(), id);
        assert_eq!(read(d, &id).unwrap()["source"], "<p>deux</p>");
        set_app(d, &id, true).unwrap();
        assert_eq!(list(d)["items"][0]["app"], true);
        let other = import(d, "Page.html", "<p>x</p>").unwrap();
        assert_eq!(read(d, &other).unwrap()["name"], "Page (2)");
        let pasted = import(d, "", "<p>y</p>").unwrap();
        assert_eq!(read(d, &pasted).unwrap()["name"], "Artefact");
        let session = "2026-01-02-101010-abcd";
        assert_eq!(remix(d, &other, session).unwrap(), "Page (2).html");
        // what was imported stays outside data once in a conversation
        assert!(documents::read_context(d, session, "Page (2).html").1);
        remove(d, &id).unwrap();
        assert!(read(d, &id).is_none() && remove(d, &id).is_err());
        fs::write(d.join(ITEMS), "{").unwrap();
        assert!(import(d, "", "<p>z</p>").is_err());
        assert_eq!(fs::read_to_string(d.join(ITEMS)).unwrap(), "{");
    }

    #[test]
    fn an_installed_app_stays_enclosed() {
        let page = run_page("<!DOCTYPE html><p title=\"a&b\">\"></iframe><script>x()</script>");
        assert!(page.contains("connect-src 'none'; frame-src 'none'"));
        assert!(page.contains("sandbox=\"allow-scripts\""));
        assert!(!page.contains("allow-same-origin"));
        // nothing of the artefact leaves the attribute it sits in
        assert_eq!(page.matches("</iframe>").count(), 2);
        assert!(page.contains("title=&quot;a&amp;b&quot;>&quot;></iframe>"));
    }

    #[test]
    fn keeps_the_charter_short_and_clean() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert_eq!(charter_orders(d), "");
        let saved = save_charter(
            d,
            &json!({ "colors": ["#AA00ff", "red", "#12"], "tone": "  simple  ", "x": 1 }),
        )
        .unwrap();
        assert_eq!(saved["colors"], json!(["#aa00ff"]));
        assert_eq!(saved["tone"], "simple");
        assert!(saved.get("x").is_none());
        let orders = charter_orders(d);
        assert!(orders.contains("#aa00ff") && orders.contains("Ton des textes : simple"));
    }
}
